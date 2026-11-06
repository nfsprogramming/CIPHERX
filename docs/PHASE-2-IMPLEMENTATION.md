# CIPHERX PHASE 2 IMPLEMENTATION

## Overview
Phase 2 transformed the Phase 1 foundation into the production CLI
architecture. The `cipherx` binary now exposes the complete command tree with
stable contracts: real argument parsing and validation, centralized human/JSON
output, a documented exit-code model, and command-level tests. All Phase 1
functionality is preserved and consumed — the CLI does not duplicate any
foundation logic.

## Core Features Implemented
- **Command tree**: `version`, `status`, `doctor`, `search`, `list` (`ls`),
  `info`, `install`, `remove` (`rm`), `update`, `run`, `labs`, `report`,
  `config [get]`.
- **Global options**: `--json`, `--quiet` (conflicts with `--verbose`),
  `--verbose`, `--no-color` (plus `NO_COLOR` and TTY auto-detection),
  `--config <PATH>` (overrides `CIPHERX_CONFIG`).
- **Output system**: one shared abstraction (`output.rs`) for primary data,
  success confirmations, warnings (stderr), verbose diagnostics (stderr), and
  pretty-printed JSON. Table rendering for registry listings.
- **JSON contract**: every command emits a single valid JSON document with
  `status`/`data`/`error` envelopes when `--json` is set
  (`docs/JSON-OUTPUT.md`).
- **Exit codes**: 14 documented codes mapped from core error categories
  (`docs/EXIT-CODES.md`); clap usage errors exit `2`.
- **Doctor extension**: Phase 1 check groups plus CLI-side Python, Java,
  network-availability, and permission checks via the `DoctorCheck` contract;
  PASS/WARN/FAIL/SKIPPED statuses; JSON summaries; exit `1` on any FAIL.
- **Service layer**: handlers hold no business logic — CLI → handler →
  `CommandContext` → registry/compatibility/installer/launcher/updater/labs/
  reports/storage services. The CLI keeps no tool database of its own.
- **Security**: strict tool-ID validation (lowercase letters, digits, `.`-`-`
  `_`; ≤64 chars) before any lookup; `run` passes arguments as an argv vector,
  never through a shell; configuration is masked (keys ending
  `key`/`token`/`secret`/`password`) in every output mode.
- **Interactive vs non-interactive**: TTY and `CI` detection; `remove` requires
  `--yes` outside interactive terminals.

## Files
- `crates/cli/src/` — `main.rs` (entry/dispatch), `cli.rs` (clap tree),
  `output.rs`, `exit_codes.rs`, `context.rs`, `util.rs`,
  `commands/` (13 handlers).
- `crates/cli/tests/cli.rs` — 36 integration tests.
- `docs/CLI-SPEC.md`, `docs/CLI-USAGE.md`, `docs/EXIT-CODES.md`,
  `docs/JSON-OUTPUT.md` — Phase 2 contract documentation.

## Deferred by design (per Phase 2 scope)
- The tool catalog itself (Phase 3 registry metadata ecosystem).
- Installation/launch/update engines (interfaces are wired and phase-gated).
- Lab and report engines (contracts established).
- Configuration setters, snapshot (golden) test harness.
