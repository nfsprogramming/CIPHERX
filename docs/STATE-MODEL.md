# STATE-MODEL

UI state management (Phase 7 §56, §67, §86–§88, §91–§93).

## Screen state

```rust
enum Screen {
    Home,
    Explore { category: Option<String> },
    Search,
    Installed { filter: InstalledFilter },
    ToolDetails { tool_id },
    Install { tool_id },
    Terminal { tool_id },
    History,
    Settings,
}
```

`App` owns the active screen, a back-navigation stack (§43: Enter pushes,
Esc pops, Home when empty), list-selection states, text-input modes
(search, terminal args), and per-screen data caches. Screens are
self-contained: `enter(screen)` loads that screen's real data, so every
screen resolves to loading/loaded/empty/error — no blank screens (§86).

## Data caches

Caches (`dashboard`, `tool_rows`, `history_rows`, `details`) are plain
snapshots rebuilt on entry and after state changes (§67: installation
success/failure, uninstall, corruption detection, and registry refresh all
flow through re-entry or `tick()` — no application restart required). There
is no global mutable singleton state; `AppServices` holds immutable
context (environment, snapshot, registry) plus short-lived storage
connections.

## Background sessions

Long-running work lives in shared state polled by `App::tick()` each frame:

```rust
InstallSession  { tool_id, progress: Arc<Mutex<InstallProgress>> }
TerminalSession { tool_id, args, stdout/stderr buffers, stop flag,
                  finished: Arc<Mutex<Option<Result<ExecutionResult, String>>>> }
```

- **Installation** (§19–§22, §98): the Phase 5 engine runs on a thread and
  pushes real events (`Step`, `StagePass`, `StageFail`, `Info`) which map to
  `InstallationStarted` → stage labels → `InstallationCompleted` /
  `InstallationFailed`. No invented percentages — only real stage labels
  and `Installing…` while indeterminate (§22). Success is shown only when
  `outcome.verified` is true (§92).
- **Execution** (§25, §97): the Phase 6 engine runs on a thread with
  captured stdout/stderr buffers and a stop flag. The UI surfaces
  `ProcessStarted`/`StdoutChunk`/`StderrChunk`/`ProcessExited`/
  `ProcessFailed`/`ProcessInterrupted` from structured state, never from
  parsing tool output.
- One installation at a time (§73); many executions could stream, but the
  terminal screen attaches to one session.

## UI-facing models (§55)

```text
ToolCard            id, name, description, category, license, status
ToolCardStatus      Available … Corrupted (§13)
ToolDetailsView     full detail projection (§15)
CategorySummary     id, name, description, computed tool_count (§47)
Dashboard           registered/compatible/installed/verified/corrupted/
                    failed_installations, recent executions, recent tools (§6)
ExecutionHistoryRow  storage row (metadata only)
```

Registry schemas are not duplicated — models are projections created by the
service layer.

## Error model (§57)

Backend errors are converted to human messages at the service boundary
(`UiError`). Failure popups show reason text (e.g. why an installation was
blocked) without stack traces; advanced detail stays in `--verbose` CLI
logs.

## Truthfulness invariants (§91–§93)

1. No fake counts — every number on the dashboard/category screens is
   computed from the registry or database at render time.
2. No fake installation state — `Available → Installed` only after Phase 5
   verification succeeds.
3. No fake running state — `Running…` only while the engine owns a live
   child; spawn failure immediately renders `Launch failed`.

## Loading / empty / error (§86–§88)

Every screen has an explicit empty state ("No installed tools — Explore the
catalog…", "No executions yet") and degrades honestly on storage errors
("Dashboard unavailable — catalog still browsable"). Errors keep locally
available state usable (§87).
