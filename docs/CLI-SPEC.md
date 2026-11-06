# CLI Spec

CIPHERX's command-line interface is the primary control surface for the
platform (Phase 2).

## Command tree

```text
cipherx
├── version
├── status
├── doctor
├── search <query>
├── list            (alias: ls)      [--category <c>] [--installed] [--available]
├── info <tool>
├── install <tool>  [--dry-run]
├── remove <tool>   (alias: rm)      [--yes]
├── update <tool|all>
├── run <tool> [args...]
├── labs
├── report
├── config          [get <key>]
├── registry        validate
└── compatibility   <tool|all> [--category <c>]
```

## Design rules

- **Two modes.** Human-readable by default; `--json` switches every command to
  a single valid JSON document (contract in `docs/JSON-OUTPUT.md`).
- **Global options** (`--json`, `--quiet`, `--verbose`, `--no-color`,
  `--config <PATH>`) are accepted before any subcommand. `--quiet` and
  `--verbose` conflict.
- **Stable exit codes.** The 14-code table lives in `docs/EXIT-CODES.md` and is
  derived from the core error categories; clap usage errors exit `2`.
- **Centralized output.** Commands render through the shared output
  abstraction (`crates/cli/src/output.rs`); no command formats its own
  terminal output. This keeps the door open for TUI/API front-ends.
- **Service layer.** Handlers contain no business logic: CLI → handler →
  application context → service crates (registry, compatibility, installer,
  launcher, updater, labs, reports, storage, doctor).
- **No second tool database.** All tool questions go through the registry
  service; installation state comes from storage.
- **Truthful phase gating.** Backends that do not exist yet report a
  phase-status message with the subsystem's exit code; nothing is simulated.
- **Deterministic compatibility.** `cipherx compatibility` evaluates registry
  requirements against an environment snapshot with generic rules — no
  tool-specific branching, no numeric score, complete reason lists.
- **Terminal safety.** Colors respect `--no-color` / `NO_COLOR` / TTY state,
  diagnostics go to stderr, and tool arguments are passed as argv vectors —
  never through a shell.

Aliases are limited to `ls` → `list` and `rm` → `remove`.

Implementation reference: `crates/cli/`. Usage examples:
`docs/CLI-USAGE.md`.
