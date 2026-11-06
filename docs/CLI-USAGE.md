# CIPHERX CLI Usage Guide

Phase 2 command reference. Every command supports the global options below;
commands whose backend is not yet built print a truthful phase-status message
instead of pretending to work.

## Global options

```text
-h, --help              Print help (works at every level)
-V, --version           Print version
    --json              Machine-readable JSON output (see docs/JSON-OUTPUT.md)
    --quiet             Suppress non-essential output (conflicts with --verbose)
-v, --verbose           Enable debug-level diagnostics (written to stderr)
    --no-color          Disable ANSI color (NO_COLOR env is also honored;
                        color auto-disables when stdout is not a terminal)
    --config <PATH>     Use a specific configuration file
                        (overrides the CIPHERX_CONFIG environment variable)
```

Global options must appear **before** the subcommand: `cipherx --json status`.
The only exception is `run`, where everything after the tool id belongs to the
tool itself.

## Commands

### `cipherx version`

```text
CIPHERX 0.1.0
Platform: windows
Architecture: x86_64
Environment: non-termux
```

### `cipherx status`

Shows configuration, storage, registry, database, and tool state. Registry
reports `EMPTY` (or `N registered`) and the installed-tool count only reflects
records the storage layer confirms.

### `cipherx doctor`

Runs system diagnostics. Checks include the CIPHERX installation,
configuration, storage, platform, architecture, Termux, PATH, Git, Python,
Java, pkg/apt, network availability, and directory permissions. Each check
reports `PASS`/`WARN`/`FAIL`/`SKIPPED`; any `FAIL` makes the command exit `1`.
Use `--verbose` for extra diagnostics on stderr.

### `cipherx search <query>`

Searches the local tool registry (id, name, description, categories). Prints
`No tools found.` when nothing matches. No network access is performed.

### `cipherx list` (alias: `ls`)

```bash
cipherx list
cipherx list --category network
cipherx list --installed
cipherx list --available
```

`--installed` selects installation records (empty until the installer ships);
`--available` lists the full registered catalog. While the registry is empty
the command prints `No tools are currently registered.`

### `cipherx info <tool>`

Renders registry metadata for a tool. Unknown fields display `Unknown`;
unknown tools exit `4` with a `cipherx search` hint.

### `cipherx install <tool> [--dry-run]`

Lifecycle: validate id → registry → compatibility → installer interface.
`--dry-run` validates and reports the plan without touching the system. The
installation engine is phase-gated; a real install attempt reports
`Installation engine is not implemented in this phase` and exits `7`. Nothing
is ever simulated.

### `cipherx remove <tool> [--yes]` (alias: `rm`)

Removal goes through the tool-management abstraction, never direct directory
deletion. Interactive sessions confirm with `[y/N]`; non-interactive sessions
require `--yes`. Removing a not-installed tool warns and exits `0`.

### `cipherx update <tool|all>`

Routes through the updater service. `update all` over an empty installed set
is a successful no-op. Upstream release resolution arrives in a later phase.

### `cipherx run <tool> [args...]`

Everything after the tool id is preserved exactly and handed to the launcher
abstraction as an argument vector — never interpolated into a shell string:

```bash
cipherx run nmap --version -p 1-1000
```

Tool ids are strictly validated (lowercase letters, digits, `.`, `-`, `_`)
before any lookup, so path traversal and shell metacharacters are rejected as
invalid arguments. The launcher is phase-gated; the command reports a
phase-status message and never fabricates tool output.

### `cipherx labs`

Command contract for the future lab manager. Lists registered labs; reports a
phase-status message until the lab engine exists.

### `cipherx report`

Command contract for the future report generator; never pretends reports
exist.

### `cipherx config` / `cipherx config get <key>`

Prints the effective configuration (file or compiled defaults) with sensitive
values masked. `get` resolves dotted keys such as `network.timeout_secs`.
Unknown keys exit `2`. Setters are not part of the Phase 2 contract.

### `cipherx compatibility <tool|all> [--category <id>]`

Evaluates a tool (or the whole catalog) against this environment using the
registry requirements and a live environment snapshot (Phase 4):

```bash
cipherx compatibility nmap
cipherx compatibility nmap --json
cipherx compatibility all
cipherx compatibility all --category network
```

Human output shows the decision (READY / LIMITED / PATCH_REQUIRED /
ROOT_REQUIRED / HARDWARE_REQUIRED / UNSUPPORTED / LICENSE_REVIEW_REQUIRED),
the detected environment, the tool's requirements, and every failure reason.
Batch mode prints a TOOL/STATUS/REASON table. Evaluation is informational —
exit `0` for any evaluated status; nothing is installed and privileges are
never touched. `cipherx doctor --tools` optionally runs the same evaluation
across the catalog during diagnostics.

## Exit codes

See `docs/EXIT-CODES.md`. Clap-level usage errors exit `2`.
