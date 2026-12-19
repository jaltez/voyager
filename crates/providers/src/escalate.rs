//! Fetch escalation ladder (T1, Web Forager lesson): plain HTTP first;
//! when the result fails or comes back too thin to be real content
//! (JS-rendered page, bot wall), retry through the Jina reader
//! (`https://r.jina.ai/<url>`), which renders pages server-side and
//! answers with markdown. The reader works keyless under rate limits;
//! `JINA_API_KEY` raises them.
//!
//! ADR-0021 adds an optional DonSeTch rung: `[fetch] backend = "auto"`
//! (default) tries the `donsetch` CLI first when it is installed and
//! falls back to the builtin ladder; `"donsetch"` requires it and fetches
//! only through it; `"builtin"` keeps the original ladder.

use async_trait::async_trait;
use vygr_core::config::{FetchConf, FetchMode};
use vygr_core::provider::FetchProvider;
use vygr_core::types::{truncate_chars, FetchPage};
use vygr_core::VygrError;

use crate::donsetch::{self, DonsetchFetch};
use crate::fetch::HttpFetch;

const READER_BASE: &str = "https://r.jina.ai/";
const ENV: &str = "JINA_API_KEY";

/// Below this many extracted characters an HTML page is considered thin
/// and worth a reader retry.
const THIN_HTML_CHARS: usize = 400;

pub struct EscalatingFetch {
    inner: HttpFetch,
    http: reqwest::Client,
    donsetch: Option<DonsetchFetch>,
    mode: FetchMode,
    /// Set to false to disable the reader retry entirely.
    pub escalate: bool,
    /// Try the headless-browser rung after the reader fails (ADR-0019).
    /// On by default when compiled with `--features browser`.
    pub browser: bool,
}

impl EscalatingFetch {
    /// Builtin ladder only (plain HTTP, Jina reader, browser).
    pub fn new(inner: HttpFetch, http: reqwest::Client) -> Self {
        Self::from_parts(inner, http, None, FetchMode::Builtin)
    }

    /// Build the configured ladder (`[fetch] backend`, ADR-0021).
    pub fn from_conf(
        inner: HttpFetch,
        http: reqwest::Client,
        conf: &FetchConf,
    ) -> Result<Self, VygrError> {
        let mode = conf.mode()?;
        match mode {
            FetchMode::Builtin => Ok(Self::from_parts(inner, http, None, mode)),
            FetchMode::Auto => {
                let donsetch = donsetch::available().then(DonsetchFetch::new);
                Ok(Self::from_parts(inner, http, donsetch, mode))
            }
            FetchMode::Donsetch => {
                if !donsetch::available() {
                    return Err(VygrError::Config(
                        "fetch backend 'donsetch' requires the donsetch binary; \
                         install donsetch or set DONSETCH_BINARY"
                            .to_string(),
                    ));
                }
                Ok(Self::from_parts(
                    inner,
                    http,
                    Some(DonsetchFetch::new()),
                    mode,
                ))
            }
        }
    }

    fn from_parts(
        inner: HttpFetch,
        http: reqwest::Client,
        donsetch: Option<DonsetchFetch>,
        mode: FetchMode,
    ) -> Self {
        Self {
            inner,
            http,
            donsetch,
            mode,
            escalate: true,
            browser: cfg!(feature = "browser"),
        }
    }
}

/// Whether a plain-fetch result warrants a reader retry: hard failures,
/// thin HTML, or empty text.
pub fn needs_escalation(page: Option<&FetchPage>) -> bool {
    match page {
        None => true,
        Some(p) => {
            (p.content_type.contains("html") && p.text.trim().len() < THIN_HTML_CHARS)
                || p.text.trim().is_empty()
        }
    }
}

#[async_trait]
impl FetchProvider for EscalatingFetch {
    async fn fetch(&self, url: &str, max_chars: usize) -> Result<FetchPage, VygrError> {
        match self.mode {
            FetchMode::Donsetch => {
                let fetcher = self.donsetch.as_ref().ok_or_else(|| {
                    VygrError::Config(
                        "fetch backend 'donsetch' is not configured (missing binary)".to_string(),
                    )
                })?;
                return fetcher.fetch(url, max_chars).await;
            }
            FetchMode::Auto => {
                if let Some(fetcher) = &self.donsetch {
                    match fetcher.fetch(url, max_chars).await {
                        Ok(page) => return Ok(page),
                        Err(e) => {
                            tracing::debug!(
                                "donsetch fetch {url} failed; using builtin ladder: {e}"
                            );
                        }
                    }
                }
            }
            FetchMode::Builtin => {}
        }

        let plain = self.inner.fetch(url, max_chars).await;
        if !self.escalate || !needs_escalation(plain.as_ref().ok()) {
            return plain;
        }

        let mut request = self
            .http
            .get(format!("{READER_BASE}{url}"))
            .header(reqwest::header::ACCEPT, "text/plain")
            .timeout(std::time::Duration::from_secs(60));
        if let Ok(key) = std::env::var(ENV) {
            if !key.trim().is_empty() {
                request = request.bearer_auth(key.trim());
            }
        }
        let reader = match request.send().await {
            Ok(resp) if resp.status().is_success() => match resp.text().await {
                Ok(text) if !text.trim().is_empty() => {
                    // The reader answers markdown: the first heading is a
                    // reasonable title when present.
                    let title = text
                        .lines()
                        .find(|l| l.starts_with("# "))
                        .map(|l| l.trim_start_matches("# ").trim().to_string());
                    Some(FetchPage {
                        url: url.to_string(),
                        final_url: url.to_string(),
                        title,
                        text: truncate_chars(text.trim(), max_chars),
                        content_type: "text/markdown".to_string(),
                    })
                }
                _ => None,
            },
            _ => None,
        };
        if let Some(page) = reader {
            return Ok(page);
        }
        // Reader failed too: last rung is a headless browser (when built
        // with the feature and a chrome binary exists); otherwise surface
        // the original plain result.
        if self.browser {
            if let Ok(page) = crate::browser::BrowserFetch::new()
                .fetch(url, max_chars)
                .await
            {
                if !page.text.trim().is_empty() {
                    return Ok(page);
                }
            }
        }
        plain
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(content_type: &str, text: &str) -> FetchPage {
        FetchPage {
            url: "https://a.io".into(),
            final_url: "https://a.io".into(),
            title: None,
            text: text.to_string(),
            content_type: content_type.to_string(),
        }
    }

    #[test]
    fn escalation_heuristic() {
        // Failures escalate.
        assert!(needs_escalation(None));
        // Thin HTML escalates.
        assert!(needs_escalation(Some(&page("text/html", "loading..."))));
        // Substantial HTML does not.
        assert!(!needs_escalation(Some(&page(
            "text/html",
            &"word ".repeat(200)
        ))));
        // Short non-HTML (plain text endpoints) is left alone.
        assert!(!needs_escalation(Some(&page("application/json", "{}"))));
        // Empty anything escalates.
        assert!(needs_escalation(Some(&page("text/html", "   "))));
    }

    #[cfg(unix)]
    fn fake_donsetch(dir: &std::path::Path, body: &str) -> String {
        use std::os::unix::fs::PermissionsExt;
        let path = dir.join("fake-donsetch");
        std::fs::write(&path, body).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        path.to_string_lossy().to_string()
    }

    #[cfg(unix)]
    async fn plain_server(body: &'static str) -> u16 {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move {
            if let Ok((mut sock, _)) = listener.accept().await {
                let mut buf = [0u8; 1024];
                let _ = sock.read(&mut buf).await;
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                let _ = sock.write_all(resp.as_bytes()).await;
            }
        });
        port
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn donsetch_mode_fetches_through_the_binary() {
        let tmp = tempfile::tempdir().unwrap();
        let binary = fake_donsetch(
            tmp.path(),
            r##"#!/bin/sh
cat <<'EOF'
{"ok":true,"content":"# Fake Page\nhttps://example.invalid/\n\ncontent from donsetch","meta":{"ok":true,"url":"https://example.invalid/","content_ok":true}}
EOF
"##,
        );
        let http = reqwest::Client::new();
        let fetcher = EscalatingFetch::from_parts(
            HttpFetch::new(http.clone()),
            http,
            Some(DonsetchFetch::with_binary(binary)),
            FetchMode::Donsetch,
        );
        let page = fetcher
            .fetch("https://unreachable.invalid/", 8000)
            .await
            .unwrap();
        assert_eq!(page.title.as_deref(), Some("Fake Page"));
        assert_eq!(page.final_url, "https://example.invalid/");
        assert!(page.text.contains("content from donsetch"));
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn auto_mode_falls_back_to_plain_http_when_donsetch_fails() {
        let tmp = tempfile::tempdir().unwrap();
        let binary = fake_donsetch(
            tmp.path(),
            r#"#!/bin/sh
echo '{"ok":false,"error":{"kind":"transient","message":"down"}}'
exit 2
"#,
        );
        let port = plain_server("plain fallback body").await;
        let http = reqwest::Client::new();
        let donsetch = Some(DonsetchFetch::with_binary(binary));
        let fetcher = EscalatingFetch::from_parts(
            HttpFetch::new(http.clone()),
            http.clone(),
            donsetch.clone(),
            FetchMode::Auto,
        );
        let page = fetcher
            .fetch(&format!("http://127.0.0.1:{port}/"), 8000)
            .await
            .unwrap();
        assert!(page.text.contains("plain fallback body"));

        // Strict donsetch mode does not fall back to plain HTTP.
        let strict = EscalatingFetch::from_parts(
            HttpFetch::new(http),
            reqwest::Client::new(),
            donsetch,
            FetchMode::Donsetch,
        );
        let err = strict
            .fetch(&format!("http://127.0.0.1:{port}/"), 8000)
            .await
            .unwrap_err();
        assert!(err.is_retriable(), "{err}");
    }
}
