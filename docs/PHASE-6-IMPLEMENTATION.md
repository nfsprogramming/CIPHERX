# CIPHERX PHASE 6 IMPLEMENTATION

## Overview
Phase 6 made CIPHERX capable of launching **real, previously installed,
verified tools** from the terminal. `cipherx run` resolves a tool through the
registry, gates on the installed state, resolves and verifies the canonical
binary, spawns it as a direct child process (argv — never a shell), streams
stdout/stderr live to the terminal, preserves the child's exit code, and
records a metadata-only execution row in SQLite. `cipherx which` reports an
installation's executable and verification state without executing anything.

## Core Features Implemented
- **Launch pipeline** (`crates/launcher`): registry resolution →
  installed-state gate → binary resolution → binary verification → spawn →
  stream → wait → record. Every stage fails closed with a typed,
  user-facing state.
- **Installed-state gate (§6)**: only `verified` installations with a
  verification timestamp may run; `NOT_INSTALLED`, `INVALID_STATE`,
  `INSTALLATION_CORRUPTED` (binary missing after external removal, §33–§34)
  and `INSTALLATION_MISMATCH` (architecture or checksum deviation, §35–§36)
  are reported exactly, with remediation advice.
- **PATH-hijack defense (§8, §60)**: binaries resolve from the recorded
  installation location inside the environment's trusted prefix (discovered
  via the Phase 4 abstraction — never hard-coded, §9). `$PATH` is never
  consulted.
- **Argument passthrough (§4)**: `trailing_var_arg` + `allow_hyphen_values`
  — everything after the tool ID belongs to the tool; CIPHERX options
  (`--dry-run`, `--timeout`) live before it.
- **No-shell execution (§2, §13)**: `Command::new(executable).args(...)`
  only; the OS receives program and argv separately.
- **Live streaming (§14–§16, §45, §65)**: piped stdout/stderr with dedicated
  pump threads — both streams reach the terminal live, unbuffered and
  unmodified; stdin is inherited for interactive tools and password prompts,
  which CIPHERX never sees (§17–§19).
- **Signals (§20–§24)**: `ctrlc` handler forwards Ctrl+C to the child's
  process group (`process_group(0)` on Unix via std; `nix` for group
  signalling); outcome recorded as `INTERRUPTED`, CIPHERX exits 130.
- **Timeout (§28–§29)**: `--timeout 90|90s|10m|2h`, default none; graceful
  `SIGTERM` → 3 s grace → `SIGKILL`, scoped to the child's group; exit 124.
- **Exit-code preservation (§55)**: child codes pass through verbatim
  (including 42/255); CIPHERX's own failures use the Phase 2 table.
- **Execution history (§25–§27, §64)**: migrations v4/v5 add
  `execution_history` (execution_id UUIDv7, tool, timing, exit, signal,
  status, cwd, canonical path). Arguments, stdin, and output are never
  stored — schema has nowhere to put them.
- **Environment policy (§11–§12)**: inherited environment plus validated
  extras; `PATH`, `LD_PRELOAD`, `LD_LIBRARY_PATH`, `HOME`, `TMPDIR` can
  never be overridden from tool metadata (`DENIED_ENV_VARS`).
- **`cipherx which` (§41)**: `Tool` / `Installed` / `Executable` /
  `Verification` (PASS/MISSING/MISMATCH) — never executes the tool.
- **Dry-run (§42)**: resolves the full pipeline, prints the plan and
  `No process started.`, records nothing, starts nothing.
- **JSON mode (§43–§44)**: tool streams stay raw; CIPHERX emits one metadata
  document on **stderr** after completion (`EXECUTION-SPEC.md` documents the
  split-stream architecture); dry-run and failures use the Phase 2 envelope
  with an added `state` field.
- **Test fixture (§56)**: `cipherx-test-tool` — a harmless controlled
  executable (`--success/--fail/--exit-code/--sleep/--stdout/--stderr/
  --print-args/--print-env/--print-cwd/--path/--exit-if-arg-equals/
  --exit-if-env`) enabling full process-management tests without any real
  security tool.

## Files
- `crates/launcher/src/lib.rs` — `ExecutionId`, `ExecutionPlan`,
  `ExecutionResult`, `ExecutionStatus`, `PlanFailure` (+ `message()`/
  `state()` single source of truth), `DENIED_ENV_VARS`.
- `crates/launcher/src/engine.rs` — `LauncherEngine` (plan/inspect/launch),
  binary resolution & verification (`BinaryProblem`), wait loop,
  `terminate_and_reap`, interrupt forwarding, history recording; 11 unit
  tests.
- `crates/launcher/src/bin/cipherx-test-tool.rs` — test fixture (§56).
- `crates/launcher/tests/launcher_engine.rs` — 22 end-to-end engine tests
  (lifecycle, exit codes, metacharacter literal-passing, PATH hijack,
  corruption/mismatch, timeout, Ctrl+C forwarding, dry-run, env policy,
  launch-failure history, inspect).
- `crates/storage/src/lib.rs` — migrations v4/v5 (`execution_history`),
  `record_execution`, `list_executions`, `ExecutionHistoryRow`; roundtrip
  test.
- `crates/cli/src/cli.rs` — `run` gains `--timeout`; `which` command.
- `crates/cli/src/commands/run.rs` — §53 header, §54 state blocks, dry-run,
  JSON split-stream, exit-code preservation (raw child codes via
  `std::process::exit` after flush).
- `crates/cli/src/commands/which.rs` — §41 output, human + JSON.
- `crates/cli/src/util.rs` — `resolve_tool` (alias resolution, §40),
  `parse_timeout_ms`; unit tests.
- `crates/core/src/error.rs` — `launch_with_source` constructor.
- `docs/` — `EXECUTION-SPEC.md`, `PROCESS-MANAGEMENT.md`,
  `ARGUMENT-SAFETY.md`, `EXECUTION-HISTORY.md`, `TERMUX-EXECUTION.md`, this
  file, and the test report.

## Safety posture
- No shell anywhere; no arbitrary code execution from registry metadata.
- No PATH resolution for binaries; no automatic root; no `su`/`sudo`.
- No output rewriting; no buffering of tool output; no capture of stdin.
- Only the execution-owned process group is ever signalled (§21, §30).
- Foreground-only: no daemons, no orphans, no background jobs (§46).
- CIPHERX launching a tool never implies target authorization (§50).

## Known limitations
- Windows: no portable process groups — only the direct child is terminated
  on timeout; descendant cleanup is best-effort (documented).
- Streaming behavior in tests is verified for deadlock-freedom and
  correctness of outcomes; pixel-identical terminal rendering is verified
  manually, not automatically.
- Checksum-based mismatch detection activates only when an installation
  record carries a checksum (Phase 5 does not yet record one).
- A CIPHERX crash mid-run leaves the child running (as the terminal's
  foreground process) and the execution absent from history — never
  falsely recorded (§48).

## Deferred
- Output capture (opt-in) and execution `report` views.
- Background execution / job control (§46: future phase).
- `--cwd`/`--env` CLI options (engine supports both via `ExecutionPlan`).
- `cipherx repair` for corrupted installations.
- Per-tool `ExecutionPolicy` resource limits (§37: interface exists via
  plan fields and the protected-variable denylist).
