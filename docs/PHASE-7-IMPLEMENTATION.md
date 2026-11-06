# CIPHERX PHASE 7 IMPLEMENTATION

## Overview
Phase 7 turned the Phase 1–6 engines into the actual CIPHERX experience: an
interactive, mobile-first TUI catalog built on the existing
`ratatui`/`crossterm` interface (§4 — no second UI framework). Running
`cipherx` with no subcommand opens the workbench: browse categories, search,
inspect real tool details, install through the real Phase 5 engine, and run
tools through the real Phase 6 engine with live terminal output — all inside
one interface, with every displayed value computed from real state.

## Core Features Implemented
- **Screen architecture** (`crates/tui/src/app.rs`): nine screens (Home,
  Explore, Search, Installed, Tool Details, Install, Terminal, History,
  Settings) with a back-navigation stack; per-screen data loading so no
  screen is blank (§86); explicit empty and error states (§87–§88).
- **Services layer** (`crates/tui/src/services.rs`, §54, §95): UI-facing
  projections (`ToolCard`, `ToolCardStatus`, `ToolDetailsView`,
  `CategorySummary`, `Dashboard`) over the real registry, storage, and
  engines. UI code never calls `pkg`, never calls `Command::new`, never
  parses the registry (§94).
- **Home dashboard** (§5–§6): registered/compatible/installed/verified/
  corrupted/failed-install counts and recently used tools — all computed
  from the registry, compatibility engine, and SQLite at render time (§91).
- **Explore & categories** (§10–§12, §44, §47): registry-defined categories
  with computed counts; real cards with live installation state.
- **Search** (§7–§9, §66): the Phase 3 tiered matcher reused verbatim;
  live per-keystroke results over the embedded catalog; explicit no-results
  guidance; capped, lazily rendered lists.
- **Tool details** (§14–§18): real status, verification verdict,
  requirements, dependencies, install method, registered source, license
  (or `Not specified` — never guessed), upstream links as text, and verbatim
  Phase 4 compatibility reasons. Safety disclaimer kept informative, not
  obstructive (§17, §79).
- **Installation UI** (§19–§22, §68, §73): confirmation dialog carrying real
  plan metadata (method, architecture, dependencies) → Phase 5 engine on a
  background thread → real stage labels only (`Preparing` → … →
  `Verifying` → `Complete`), no invented percentages; failure shows the
  real reason with retry — success is displayed only after verification.
  One installation at a time (§73).
- **Terminal UI** (§25–§33, §97): args line split into argv (a splitter,
  not a shell); real output streamed into distinct stdout/stderr buffers;
  structured events polled per frame (never parsing output for state);
  `Stop` terminates only the execution-owned process tree via the engine's
  stop flag (§31); auto-scroll with freeze-on-scroll and tail-pinning (§33);
  clear-view control. Copy/text-size controls are absent rather than faked
  (§30).
- **Installed screen** (§34–§35): storage records only — verified tools
  healthy, corrupted ones flagged `⚠ Corrupted` and visible, never hidden;
  All/Healthy/Needs-attention filters.
- **History** (§36–§38): Phase 6 execution rows (tool, status, exit code,
  duration, time-ago); detail popup shows metadata and states plainly
  `Output: Not stored`. Recent tools (max 10, metadata-only, §40).
- **Favorites** (§39): local preference toggles stored in the SQLite `meta`
  table; the registry is never modified.
- **Settings** (§80–§85): only entries with real backend effects — clear
  execution history (history only, §85), clear CIPHERX cache (§84),
  favorites overview, registry info (real version/count), About with the
  security disclaimer (§79).
- **Engine extensions** (additive, Phase 5/6 intact): the launcher gained
  `launch_with(plan, sinks, stop)` — shared output buffers for UI-embedded
  streaming (§97 chunks) and a cooperative stop flag; storage gained
  `recent_executions`, `clear_executions`, and installation-history
  queries.

## Files
- `crates/tui/src/lib.rs` — terminal lifecycle + poll-based event loop
  (streamed output appears live; Ctrl+C tears down cleanly).
- `crates/tui/src/app.rs` — screens, navigation, key handling, install and
  execution session orchestration; unit tests.
- `crates/tui/src/services.rs` — AppServices, status projections, settings
  store, session types.
- `crates/tui/src/ui/mod.rs` — semantic theme tokens (§62), all screen
  renderers, popups, non-color status markers.
- `crates/tui/tests/tui_tests.rs` — 16 integration tests over real data +
  `TestBackend` renders.
- `crates/launcher/src/{lib,engine}.rs` — `OutputSinks`, `StopFlag`,
  `launch_with` (Phase 7 §25/§31/§97); 2 new integration tests.
- `crates/storage/src/lib.rs` — `recent_executions`, `clear_executions`,
  `recent_installation_history`; new tests.
- `crates/cli/src/main.rs` — no-subcommand now opens the interactive
  catalog directly (install/run happen inside the interface).
- `docs/` — `UX-ARCHITECTURE.md`, `TOOL-CATALOG.md`,
  `SEARCH-ARCHITECTURE.md`, `TERMINAL-UI.md`, `STATE-MODEL.md`, this file,
  and the test report.

## Truthfulness invariants (§91–§93, enforced and tested)
1. **No fake counts** — every displayed number is computed from real state.
2. **No fake installation state** — status changes only after Phase 5
   verification.
3. **No fake running state** — `Running…` only while the engine owns a live
   child; spawn failure renders `Launch failed`.

## Known limitations
- Touch/pointer interaction and screen-reader APIs are terminal-era
  concepts; accessibility is served through non-color status markers,
  text labels, and keyboard operation (§58, §103 — documented honestly).
- Terminal `Copy`/`Text size` controls are not implemented (the TUI has no
  OS clipboard binding); the terminal emulator provides both natively (§30).
- No physical-device test was performed in this environment (§101) — the
  Termux checklist is documented for manual execution.
- Offline behavior follows the embedded-registry design: catalog, history,
  installed tools, and execution are fully offline; only installation needs
  the network (§48–§49). Connectivity-specific UI differentiation arrives
  with remote registry sync (§52, deferred).

## Deferred
- Remote registry sync UI (§52–§53 — no remote registry exists yet).
- Installation queue (§73), output capture (§25 opt-in), `repair` action
  (§72) — engines or phases for these do not exist yet, so no UI pretends
  they do.
- Background job control and multi-session terminal (§46/§73 future phase).
