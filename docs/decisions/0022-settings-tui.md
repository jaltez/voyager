# ADR 0022: Interactive settings TUI (`vygr settings` / `vygr setup`)

- **Date:** 2026-12-19
- **Status:** Accepted (implemented in 0.11.0)

## Context

Voyager's configuration is TOML spread across the user file
(`~/.config/voyager/config.toml`) and an optional project `.voyager.toml`,
with `VGR_*` env overrides on top and per-field merging. The important
knobs — the provider chain and its order, the fetch backend, research
defaults, and `[llm]` defaults — are easy to mistype by hand: provider ids
have aliases, the chain is a comma string, API keys must stay in env vars,
and SearXNG needs a base URL. `vygr config` prints the effective result
(and must keep its machine contract), so it cannot become an editor.

The goal is a light, clear, keyboard-first settings surface that is also
pleasant with a mouse, without turning voyager into a general-purpose TUI
framework or changing the non-interactive contract.

## Decision

1. **Command surface.** Add `vygr settings` with clap alias `setup` (so
   `vygr setup` works). It is a full-screen TUI that requires stdin and
   stdout to be TTYs; otherwise it exits with a config error (3) pointing
   at `vygr config --format json`. Flags: `--project` edits the nearest
   `.voyager.toml` (walking up from cwd) or creates `./.voyager.toml`; the
   default edits the user config file. `--no-mouse` disables mouse
   capture. No `--format`: this is an interactive command, not a data
   command; `vygr config` stays the machine-readable view.

2. **Four focused tabs.**
   - **Providers**: the chain is rendered in order followed by unused
     built-in providers, with readiness from `vygr_providers::ready`
     (`ready` / `needs BRAVE_API_KEY` / `needs instance URL` /
     `needs donsetch CLI`). Space/Enter or clicking `[x]` includes/removes
     a provider; ←/→ or the row's clickable `↑`/`↓` buttons reorder it.
     Removing the last provider is refused. The SearXNG base URL is an
     editable row.
   - **Fetch**: cycles `auto` / `donsetch` / `builtin` with the same
     explanations as the README, shows whether the DonSeTch CLI is
     available, and warns when `VGR_FETCH_BACKEND` overrides the file.
   - **Research**: depth min/max, breadth, budget (USD; empty = unlimited),
     results per query, pages fetched, language (ISO code) and time range
     (cycles any/day/week/month/year), with validation on apply.
   - **LLM**: backend, model, base URL and the API key env var *name*
     (validated as a variable name; the key value is never stored).
   Values are loaded from the edited layer with built-in defaults; env
   overrides are surfaced as warnings rather than copied into the file.

3. **Persistence.** The target file is read into a `toml::Table`. Edits
   only touch the presented keys and then write the whole table back,
   creating parent directories as needed. Unknown keys/sections and
   provider flags such as `enabled` are preserved; comments and formatting
   are normalized (inherent to the `toml` writer). Save validates the
   chain, depth ordering, positive counts and budget, http(s) URLs and
   env-var names before writing; a failed save keeps the TUI open with the
   error in the status line. Dirty state is tracked; quitting prompts
   save / discard / cancel.

4. **Rendering and input.** Use `ratatui 0.30` with its crossterm 0.29
   re-export (`Cargo.toml` feature `crossterm_0_29`): mouse capture,
   alternate screen, raw mode, panic-safe restore through `try_init` /
   `try_restore` plus an RAII restore guard and mouse guard. The layout
   has a header (scope, path, unsaved marker), tabs, one bordered body
   panel with scroll-to-selection, a status/edit line, and a footer with
   clickable `[Save] [Help] [Quit]`. A minimum 64x18 size shows a resize
   hint instead of a squeezed UI. Editing uses an inline prompt with
   cursor movement/Home/End/Backspace/Delete/Ctrl+U and Enter/Esc.
   `?` opens a keyboard/mouse help modal; clicking anywhere closes it.
   **Hit regions are rebuilt every frame from the exact coordinates used
   to draw tabs, rows, checkboxes, arrow buttons and modal buttons**, so
   mouse targets cannot drift; wheel up/down moves the selection.

5. **State/rendering split and verification.** `model.rs` holds the pure
   app state, actions, validation, TOML patch and hit-test dispatch;
   `ui.rs` only draws and records hit regions; `store.rs` handles TOML
   read/write. Unit tests cover parsing, chain toggle/reorder, cycles,
   edit validation, cursor keys, quit flow, mouse dispatch, save
   preservation and failure cases. `TestBackend` tests render every tab,
   assert key labels and exercise mouse hit regions and modals. A PTY
   smoke test drives the real binary with keyboard + an SGR mouse click,
   saves a config file and verifies its contents.

## Consequences

- The CLI binary gains `ratatui`/`crossterm` transitive dependencies; the
  TUI is isolated under `crates/cli/src/commands/settings/` and has no
  effect on library crates or non-interactive commands.
- `vygr settings` edits one layer at a time (user by default, project
  with `--project`); it does not show a merged view across layers, and
  env overrides are informational. Saving normalizes TOML formatting and
  drops comments, while preserving unknown keys.
- Mouse support relies on terminal mouse reporting (SGR/legacy capture);
  `--no-mouse` offers a keyboard-only escape hatch. The UI is designed
  for keyboard use first.
- The settings surface is intentionally limited to the common defaults;
  advanced keys (`cache`, `politeness`, domain filters, run-dir) remain
  TOML-edited, and a separate first-run wizard is left as a possible
  future layer over the same state/actions.
