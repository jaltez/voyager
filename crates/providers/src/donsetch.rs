//! DonSeTch backend (ADR-0021): shells out to the `donsetch` CLI, which
//! shares its configured web engine (keys, proxies, browser, site
//! adapters) between its CLI and MCP server. The binary is optional and
//! located via `DONSETCH_BINARY` or `donsetch` on PATH; every call reads
//! the `--json` envelope from stdout and maps donsetch's exit codes onto
//! vygr's error taxonomy.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::Duration;

use async_trait::async_trait;
use serde_json::Value;
use tokio::process::Command;
use vygr_core::provider::{FetchProvider, SearchProvider, SearchQuery};
use vygr_core::types::{truncate_chars, FetchPage, SearchResult};
use vygr_core::VygrError;

const ENV_BINARY: &str = "DONSETCH_BINARY";
const DEFAULT_BINARY: &str = "donsetch";
const COMMAND_TIMEOUT: Duration = Duration::from_secs(120);
/// donsetch caps `--max-results` at 12.
const MAX_SEARCH_RESULTS: usize = 12;
/// donsetch clamps `--max-chars` to 200..=1,048,576; callers asking for
/// fewer chars get the response truncated again in [`fetch_page_from_value`].
const MIN_FETCH_CHARS: usize = 200;
const MAX_FETCH_CHARS: usize = 1_048_576;

/// Whether a usable `donsetch` executable is configured or on PATH.
pub(crate) fn available() -> bool {
    resolve_binary(&configured_binary()).is_some()
}

fn configured_binary() -> String {
    std::env::var(ENV_BINARY)
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| DEFAULT_BINARY.to_string())
}

fn resolve_binary(bin: &str) -> Option<PathBuf> {
    let path = Path::new(bin);
    let has_separator = path.components().count() > 1 || path.is_absolute();
    if has_separator {
        return executable(path).then(|| path.to_path_buf());
    }
    let path_var = std::env::var_os("PATH")?;
    std::env::split_paths(&path_var)
        .map(|dir| dir.join(bin))
        .find(|candidate| executable(candidate))
}

#[cfg(unix)]
fn executable(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    path.is_file()
        && std::fs::metadata(path)
            .map(|m| m.permissions().mode() & 0o111 != 0)
            .unwrap_or(false)
}

#[cfg(not(unix))]
fn executable(path: &Path) -> bool {
    path.is_file()
}

#[derive(Clone)]
struct Client {
    binary: String,
}

impl Client {
    fn new() -> Self {
        Self {
            binary: configured_binary(),
        }
    }

    #[cfg(test)]
    fn with_binary(binary: impl Into<String>) -> Self {
        Self {
            binary: binary.into(),
        }
    }

    async fn run_json(&self, label: &str, args: &[OsString]) -> Result<Value, VygrError> {
        let path = resolve_binary(&self.binary).ok_or_else(|| {
            VygrError::Config(format!(
                "donsetch binary '{}' not found or not executable; install donsetch or set {ENV_BINARY}",
                self.binary
            ))
        })?;
        let child = Command::new(&path)
            .args(args)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .map_err(|e| match e.kind() {
                std::io::ErrorKind::NotFound => VygrError::Config(format!(
                    "donsetch binary '{}' not found; install donsetch or set {ENV_BINARY}",
                    self.binary
                )),
                _ => VygrError::Io(e),
            })?;
        let output = match tokio::time::timeout(COMMAND_TIMEOUT, child.wait_with_output()).await {
            Ok(result) => result.map_err(VygrError::Io)?,
            Err(_) => {
                return Err(VygrError::Network(format!(
                    "donsetch {label} timed out after {}s",
                    COMMAND_TIMEOUT.as_secs()
                )))
            }
        };
        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);
        let exit = output.status.code();

        let value = match serde_json::from_str::<Value>(stdout.trim()) {
            Ok(value) => value,
            Err(e) => {
                if output.status.success() {
                    return Err(VygrError::Parse(format!(
                        "donsetch {label}: invalid JSON: {e}: {}",
                        excerpt(stdout.trim())
                    )));
                }
                return Err(process_failure(label, exit, &stderr));
            }
        };
        match value.get("ok").and_then(Value::as_bool) {
            Some(true) => Ok(value),
            Some(false) => Err(failure_from_value(&value, exit, &stderr)),
            None if !output.status.success() => Err(process_failure(label, exit, &stderr)),
            None => Err(VygrError::Parse(format!(
                "donsetch {label}: JSON envelope has no boolean `ok`: {}",
                excerpt(stdout.trim())
            ))),
        }
    }
}

fn excerpt(text: &str) -> String {
    truncate_chars(text, 200)
}

fn stderr_tail(stderr: &str) -> String {
    let lines: Vec<&str> = stderr
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect();
    lines
        .iter()
        .rev()
        .take(3)
        .rev()
        .copied()
        .collect::<Vec<_>>()
        .join(" | ")
}

fn str_field<'a>(value: Option<&'a Value>, key: &str) -> Option<&'a str> {
    value
        .and_then(|obj| obj.get(key))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
}

/// Build the provider error for a donsetch `--json` failure envelope.
/// Exit code 2 (transient) and kind "transient" map to a 503-shaped
/// provider error so the throttle retries and the circuit breaker records
/// it; permanent and walled failures stay non-retriable.
fn failure_from_value(value: &Value, exit: Option<i32>, stderr: &str) -> VygrError {
    let error = value.get("error");
    let meta = value.get("meta");
    let kind = str_field(error, "kind")
        .or_else(|| str_field(meta, "errorKind"))
        .unwrap_or_else(|| {
            if exit == Some(2) {
                "transient"
            } else {
                "permanent"
            }
        });
    let mut message = str_field(error, "message")
        .or_else(|| str_field(meta, "message"))
        .map(str::to_string)
        .unwrap_or_else(|| {
            let status = exit
                .map(|code| code.to_string())
                .unwrap_or_else(|| "signal".to_string());
            let tail = stderr_tail(stderr);
            if tail.is_empty() {
                format!("donsetch exited with status {status}")
            } else {
                format!("donsetch exited with status {status}: {tail}")
            }
        });
    if let Some(code) = str_field(meta, "code").or_else(|| str_field(error, "code")) {
        if !message.contains(code) {
            message.push_str(&format!(" [{code}]"));
        }
    }
    if let Some(next) = str_field(meta, "next_action").or_else(|| str_field(error, "next_action")) {
        if !message.contains(next) {
            message.push_str(&format!(" (next: {next})"));
        }
    }
    let retriable =
        kind == "transient" || exit == Some(2) || str_field(meta, "errorKind") == Some("transient");
    VygrError::Provider {
        provider: "donsetch".to_string(),
        message,
        status: retriable.then_some(503),
    }
}

fn process_failure(label: &str, exit: Option<i32>, stderr: &str) -> VygrError {
    let status = exit
        .map(|code| format!("exit {code}"))
        .unwrap_or_else(|| "signal".to_string());
    let tail = stderr_tail(stderr);
    let message = if tail.is_empty() {
        format!("{label} failed ({status})")
    } else {
        format!("{label} failed ({status}): {tail}")
    };
    VygrError::Provider {
        provider: "donsetch".to_string(),
        message,
        status: (exit == Some(2)).then_some(503),
    }
}

fn search_results_from_value(value: &Value, max_results: usize) -> Vec<SearchResult> {
    let Some(items) = value.pointer("/meta/results").and_then(Value::as_array) else {
        return Vec::new();
    };
    items
        .iter()
        .filter_map(|item| {
            let title = item.get("title").and_then(Value::as_str)?.trim();
            let url = item.get("url").and_then(Value::as_str)?.trim();
            let snippet = item
                .get("snippet")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim();
            if title.is_empty() || !url.starts_with("http") {
                return None;
            }
            Some(SearchResult {
                title: title.to_string(),
                url: url.to_string(),
                snippet: snippet.to_string(),
                provider: "donsetch".into(),
                providers: vec!["donsetch".into()],
                content: None,
            })
        })
        .take(max_results)
        .collect()
}

fn fetch_page_from_value(
    value: &Value,
    url: &str,
    max_chars: usize,
) -> Result<FetchPage, VygrError> {
    let meta = value.get("meta");
    let content = value
        .get("content")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim();
    if meta
        .and_then(|m| m.get("content_ok"))
        .and_then(Value::as_bool)
        == Some(false)
        || content.is_empty()
    {
        return Err(VygrError::Provider {
            provider: "donsetch".to_string(),
            message: "no readable page content returned".to_string(),
            status: None,
        });
    }
    let final_url = meta
        .and_then(|m| m.get("url"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(url);
    let title = meta
        .and_then(|m| m.get("title"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .or_else(|| {
            content.lines().find_map(|line| {
                line.strip_prefix("# ")
                    .map(str::trim)
                    .filter(|heading| !heading.is_empty())
                    .map(str::to_string)
            })
        });
    Ok(FetchPage {
        url: url.to_string(),
        final_url: final_url.to_string(),
        title,
        text: truncate_chars(content, max_chars),
        content_type: "text/markdown".to_string(),
    })
}

pub(crate) struct DonsetchSearch {
    client: Client,
}

impl DonsetchSearch {
    pub(crate) fn new() -> Self {
        Self {
            client: Client::new(),
        }
    }

    #[cfg(test)]
    fn with_binary(binary: impl Into<String>) -> Self {
        Self {
            client: Client::with_binary(binary),
        }
    }
}

#[async_trait]
impl SearchProvider for DonsetchSearch {
    fn id(&self) -> &'static str {
        "donsetch"
    }

    async fn search(&self, q: &SearchQuery) -> Result<Vec<SearchResult>, VygrError> {
        let requested = q.max_results.clamp(1, MAX_SEARCH_RESULTS);
        let mut args: Vec<OsString> = vec![
            "search".into(),
            "--json".into(),
            "-q".into(),
            "--max-results".into(),
            requested.to_string().into(),
        ];
        if let Some(lang) = q
            .language
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            args.push("--lang".into());
            args.push(lang.into());
        }
        args.push("--".into());
        args.push(q.query.clone().into());
        let value = self.client.run_json("search", &args).await?;
        Ok(search_results_from_value(&value, q.max_results))
    }
}

#[derive(Clone)]
pub(crate) struct DonsetchFetch {
    client: Client,
}

impl DonsetchFetch {
    pub(crate) fn new() -> Self {
        Self {
            client: Client::new(),
        }
    }

    #[cfg(test)]
    pub(crate) fn with_binary(binary: impl Into<String>) -> Self {
        Self {
            client: Client::with_binary(binary),
        }
    }
}

#[async_trait]
impl FetchProvider for DonsetchFetch {
    async fn fetch(&self, url: &str, max_chars: usize) -> Result<FetchPage, VygrError> {
        let chars = max_chars.clamp(MIN_FETCH_CHARS, MAX_FETCH_CHARS);
        let args: Vec<OsString> = vec![
            "fetch".into(),
            "--json".into(),
            "-q".into(),
            "--max-chars".into(),
            chars.to_string().into(),
            "--".into(),
            url.into(),
        ];
        let value = self.client.run_json("fetch", &args).await?;
        fetch_page_from_value(&value, url, max_chars)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const SEARCH_FIXTURE: &str = include_str!("../tests/fixtures/donsetch_search.json");
    const FETCH_FIXTURE: &str = include_str!("../tests/fixtures/donsetch_fetch.json");
    const ERROR_FIXTURE: &str = include_str!("../tests/fixtures/donsetch_error.json");

    fn value(fixture: &str) -> Value {
        serde_json::from_str(fixture).expect("fixture is valid JSON")
    }

    #[test]
    fn parses_search_results_and_skips_non_http_entries() {
        let v = value(SEARCH_FIXTURE);
        let results = search_results_from_value(&v, 10);
        assert_eq!(results.len(), 2);
        assert_eq!(results[0].provider, "donsetch");
        assert_eq!(results[0].providers, vec!["donsetch"]);
        assert_eq!(
            results[0].url,
            "https://blog.rust-lang.org/2023/12/21/async-fn-rpit-in-traits/"
        );
        assert!(results[0].title.contains("async fn"));
        assert!(results[0].snippet.contains("Async Working Group"));
        assert_eq!(search_results_from_value(&v, 1).len(), 1);
        assert!(search_results_from_value(&v, 0).is_empty());
    }

    #[test]
    fn parses_fetch_content_title_and_truncation() {
        let v = value(FETCH_FIXTURE);
        let page = fetch_page_from_value(&v, "https://requested.example/", 10_000).unwrap();
        assert_eq!(page.url, "https://requested.example/");
        assert_eq!(page.final_url, "https://example.com/");
        assert_eq!(page.title.as_deref(), Some("Example Domain"));
        assert_eq!(page.content_type, "text/markdown");
        assert!(page.text.contains("illustrative examples"));

        let short = fetch_page_from_value(&v, "https://example.com", 24).unwrap();
        assert!(short.text.ends_with('…'));
        assert!(short.text.len() <= 27);

        let empty = json!({"ok": true, "content": "  ", "meta": {"content_ok": true}});
        assert!(fetch_page_from_value(&empty, "https://x", 1000).is_err());
        let walled = json!({"ok": true, "content": "# x", "meta": {"content_ok": false}});
        assert!(fetch_page_from_value(&walled, "https://x", 1000).is_err());
    }

    #[test]
    fn maps_failure_envelopes_and_retryability() {
        let v = value(ERROR_FIXTURE);
        let permanent = failure_from_value(&v, Some(1), "");
        assert!(!permanent.is_retriable());
        assert_eq!(permanent.exit_code(), 4);
        let text = permanent.to_string();
        assert!(text.contains("host could not be resolved"), "{text}");
        assert!(text.contains("network.dns"), "{text}");

        // Exit code 2 (transient, retry) is treated as retriable even when
        // the envelope carries no kind field.
        let bare = json!({"ok": false, "error": {"message": "rate limited"}});
        let transient = failure_from_value(&bare, Some(2), "");
        assert!(transient.is_retriable());
        let killed = process_failure("search", Some(2), "boom");
        assert!(killed.is_retriable());
        assert!(killed.to_string().contains("boom"));
        let crashed = process_failure("search", None, "");
        assert!(!crashed.is_retriable());
        assert!(crashed.to_string().contains("signal"));
    }

    #[cfg(unix)]
    fn fake_script(dir: &Path, body: &str) -> PathBuf {
        use std::os::unix::fs::PermissionsExt;
        let path = dir.join("fake-donsetch");
        std::fs::write(&path, body).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        path
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn shell_out_parses_search_and_fetch_and_passes_flags() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::write(tmp.path().join("search.json"), SEARCH_FIXTURE).unwrap();
        std::fs::write(tmp.path().join("fetch.json"), FETCH_FIXTURE).unwrap();
        let script = fake_script(
            tmp.path(),
            r#"#!/bin/sh
dir="$(dirname "$0")"
printf '%s\n' "$@" > "$dir/args.txt"
case "$1" in
  search) cat "$dir/search.json" ;;
  fetch) cat "$dir/fetch.json" ;;
  *) echo "unexpected command $1" >&2; exit 64 ;;
esac
"#,
        );
        let binary = script.to_string_lossy().to_string();
        assert!(resolve_binary(&binary).is_some());

        let search = DonsetchSearch::with_binary(binary.clone());
        let q = SearchQuery::new("rust async", 5).with_language(Some("en".into()));
        let results = search.search(&q).await.unwrap();
        assert_eq!(results.len(), 2);
        let args = std::fs::read_to_string(tmp.path().join("args.txt")).unwrap();
        let lines: Vec<&str> = args.lines().collect();
        assert_eq!(
            lines,
            vec![
                "search",
                "--json",
                "-q",
                "--max-results",
                "5",
                "--lang",
                "en",
                "--",
                "rust async"
            ]
        );

        let fetcher = DonsetchFetch::with_binary(binary);
        let page = fetcher.fetch("https://example.com", 1000).await.unwrap();
        assert_eq!(page.title.as_deref(), Some("Example Domain"));
        assert!(page.text.contains("illustrative examples"));
        let args = std::fs::read_to_string(tmp.path().join("args.txt")).unwrap();
        let lines: Vec<&str> = args.lines().collect();
        assert_eq!(
            lines,
            vec![
                "fetch",
                "--json",
                "-q",
                "--max-chars",
                "1000",
                "--",
                "https://example.com"
            ]
        );
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn shell_out_transient_failure_is_retriable() {
        let tmp = tempfile::tempdir().unwrap();
        let script = fake_script(
            tmp.path(),
            &format!("#!/bin/sh\ncat <<'EOF'\n{ERROR_FIXTURE}\nEOF\nexit 2\n"),
        );
        let search = DonsetchSearch::with_binary(script.to_string_lossy().to_string());
        let err = search.search(&SearchQuery::new("q", 1)).await.unwrap_err();
        assert!(err.is_retriable(), "{err}");
        assert_eq!(err.exit_code(), 4);
    }

    #[tokio::test]
    async fn missing_binary_is_a_config_error() {
        let search = DonsetchSearch::with_binary("/nonexistent/vygr-test-donsetch");
        let err = search.search(&SearchQuery::new("q", 1)).await.unwrap_err();
        assert_eq!(err.exit_code(), 3);
        assert!(err.to_string().contains("DONSETCH_BINARY"), "{err}");
    }
}
