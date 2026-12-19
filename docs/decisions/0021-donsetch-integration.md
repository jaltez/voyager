# ADR 0021: DonSeTch integration (search provider and fetch backend)

- **Date:** 2026-12-19
- **Status:** Accepted (implemented in 0.10.0)

## Context

DonSeTch is a separate CLI/MCP web tool (`donsetch`) with its own
configured engine: search providers, API keys, proxy pool, browser tier,
caches, site adapters and politeness rules. It exposes the same engine
over CLI commands (`donsetch search`, `donsetch fetch`) and an MCP
server; `--json` returns a stable `{ok, content, meta, error}` envelope
and exit codes classify failures (`0` ok, `1` permanent, `2` transient,
`3` walled).

voyager already has two provider seams in `vygr-core`: `SearchProvider`
and `FetchProvider`. A user with `donsetch` installed and configured
should be able to route voyager's search and page fetching through that
engine without duplicating its keys/proxies/browser settings or adding a
new Rust dependency.

## Decision

1. **Shell out to the installed CLI; no MCP client and no new crates.**
   Both backends spawn `donsetch` on PATH (or `DONSETCH_BINARY` when set,
   matching donsetch's own override) with `--json -q` and parse stdout
   as `serde_json::Value`. Stdin is `/dev/null`, stderr is captured for
   diagnostics, each call has a 120s guard, and `kill_on_drop` prevents
   runaway children. donsetch shares one engine between its CLI and MCP
   server, so the CLI path inherits every configured provider/key/proxy
   with no daemon lifecycle to manage.

2. **`donsetch` is an optional `SearchProvider`.** `DonsetchSearch`
   calls `donsetch search --max-results <min(max_results, 12)> [--lang
   <language>] -- <query>` and maps `meta.results[]` (`title`, `url`,
   `snippet`) into `SearchResult`s, skipping non-http entries and
   truncating to the requested count. It is registered in `BUILTIN`
   (alias `ds`), joins `--all` only when ready, and appears in
   `vygr providers`/`vygr doctor`. Readiness is executable-binary
   discovery (`DONSETCH_BINARY` or PATH), centralized in
   `vygr_providers::ready(id, cfg)` so `--all`, `providers` and
   `doctor` cannot drift. Time-range/domain filters that donsetch has no
   CLI flag for are left to voyager's uniform client-side domain filter,
   like other providers without native support.

3. **`DonsetchFetch` is a fetch rung controlled by `[fetch] backend`.**
   `FetchConf` grows `backend: auto|donsetch|builtin` (default `auto`,
   env `VGR_FETCH_BACKEND`). `EscalatingFetch::from_conf` resolves it:

   - `auto` (default): try `donsetch fetch --max-chars <clamped> -- <url>`
     first when the binary is available; on any donsetch failure fall
     back to the builtin plain-HTTP -> Jina -> browser ladder.
   - `donsetch`: require the binary (config error exit 3 if missing) and
     fetch only through it; no direct HTTP fallback.
   - `builtin`: original ladder only; never invoke donsetch.

   `donsetch fetch` content is markdown; `DonsetchFetch` takes
   `content` as the page text (truncated to the caller's `max_chars`,
   with `--max-chars` clamped to donsetch's 200..=1,048,576 range),
   `meta.url` as `final_url`, and the first markdown heading (or
   `meta.title`) as the page title. All fetch call sites (`vygr extract`,
   `search --extract-top`, research/followup/monitor, MCP `extract`) use
   `EscalatingFetch::from_conf`; `ResearchRequest` carries the resolved
   `FetchConf` so tests and library callers can force `builtin` and stay
   hermetic even when donsetch is installed. `EscalatingFetch::new` keeps
   its builtin-only meaning.

4. **Envelope and error mapping.** A `{ok:false}` envelope becomes
   `VygrError::Provider` with the provider id `donsetch`; failure `kind`
   (or exit class) `transient`/exit 2 maps to a 503-shaped provider error
   so the throttle retries and the circuit breaker records it; permanent
   and walled failures are non-retriable. Invalid/absent JSON is parse
   failure on exit 0 and a stderr-tail provider error on nonzero exit.
   `meta.code` and `meta.next_action` are appended to the message when
   not already present. A missing binary is a config error (exit 3).

## Consequences

- With donsetch installed, `vygr search --provider donsetch` (or
  `--provider "donsetch,ddgs"`) and page fetches use its configured
  engine; without it, behavior is unchanged (`auto` finds no binary and
  `vygr providers` shows `donsetch` not ready).
- `[fetch] backend = builtin` restores the pre-integration fetch ladder
  for hermetic tests or deployments that must not call an external CLI.
- Search result count is capped at donsetch's 12; servers that need more
  per query should fan out across queries or providers.
- Fixture-based parser tests plus fake-CLI shell-out tests cover the JSON
  contract, flag order, error/retry mapping and fetch fallback without
  network access; a missed donsetch CLI contract change surfaces as a
  parse/test failure rather than a silent empty result.
