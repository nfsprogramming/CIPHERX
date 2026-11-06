# EXECUTION-SPEC

The execution contract for `cipherx run` (Phase 6). CIPHERX launches **real,
previously installed, verified tools** as direct child processes — it never
simulates execution and never runs a shell.

## Command

```bash
cipherx run <tool> [args...]
cipherx run --dry-run <tool> [args...]
cipherx run --timeout <duration> <tool> [args...]
cipherx which <tool>
```

Everything after the tool identifier belongs to the tool (argument
passthrough, §4). CIPHERX options must appear **before** the tool ID:

```bash
cipherx run nmap --version              # tool receives: [--version]
cipherx run --dry-run nmap --version    # CIPHERX prints the plan, starts nothing
cipherx run --timeout 10m nmap -sV      # CIPHERX kills nmap after 10 minutes
```

A duration is `90` (seconds), `90s`, `10m`, or `2h`. The default is **no
timeout** — legitimate security tools may run for minutes or hours (§29).

## Pipeline

```text
registry resolution → installed-state gate → binary resolution
  → binary verification → spawn (argv, no shell) → live stdout/stderr
  → wait (timeout / Ctrl+C) → execution history
```

1. **Tool resolution (§5, §40).** The tool ID is validated by the registry's
   canonical ID rules, then looked up in the registry. Declared aliases
   resolve to their canonical tool ID; no dynamic aliases are ever created.
2. **Installed-state gate (§6).** Only installations recorded by the Phase 5
   engine with `status = verified` and a verification timestamp may run.
   Everything else stops with an exact state (see below).
3. **Binary resolution (§7–§9).** The recorded binary is resolved to a
   canonical path: absolute recorded paths are used directly; bare names
   resolve inside the environment's trusted prefix
   (`$TERMUX_PREFIX/bin` on Termux, discovered through the Phase 4
   environment abstraction — never hard-coded). `PATH` is **never**
   consulted, which prevents a same-named malicious executable earlier in
   `PATH` from being launched (§8, §60).
4. **Binary verification (§7, §33–§36).** The resolved file must exist, be a
   regular executable (Unix permission bits), match the recorded
   architecture where both are known, and match the recorded checksum when
   the installation record carries one. A missing binary is
   `INSTALLATION_CORRUPTED` (§33, §34); a present-but-deviating binary is
   `INSTALLATION_MISMATCH` (§35). Neither is ever executed.
5. **Spawn (§13).** `Command::new(executable).args(arguments)` — the OS
   receives the executable and argument vector separately. There is no
   `sh -c`, no string concatenation, no shell anywhere (§2).
6. **Streaming (§14–§16, §45).** stdout and stderr stream through dedicated
   pump threads to the real terminal streams, preserving the distinction,
   without buffering. CIPHERX may add a minimal header/footer; upstream tool
   output is never rewritten or faked.
7. **Interaction (§17–§19).** stdin is inherited, so interactive tools and
   password prompts work; CIPHERX never captures or stores stdin, passwords,
   tokens, or credentials.
8. **Completion (§20–§24).** Ctrl+C is forwarded to the child's process
   group; the child's exit status is preserved exactly; timeouts escalate
   gracefully (`SIGTERM`) then forcefully (`SIGKILL`), scoped to the child's
   own process tree.
9. **History (§25–§27).** One metadata-only row is recorded per execution —
   see `EXECUTION-HISTORY.md`. Arguments, stdin, and output are never
   stored.

## Execution states

| State | Meaning | Exit code |
|-------|---------|-----------|
| `VERIFIED` | Installation gate and binary verification passed | — |
| `NOT_INSTALLED` | No installation record | 8 (`LAUNCH_ERROR`) |
| `INVALID_STATE` | Record exists but is not a verified install | 8 |
| `INSTALLATION_CORRUPTED` | Recorded executable missing/unusable | 8 |
| `INSTALLATION_MISMATCH` | Binary deviates from recorded identity | 8 |
| `LAUNCH_FAILED` | Spawn failed; recorded in history | 8 |

Child outcomes: exit code preserved verbatim (0 → 0, 1 → 1, 42 → 42, §55);
interrupted → 130 (128 + SIGINT convention); timed out → 124 (GNU `timeout`
convention).

## JSON mode (§43–§44)

Tool stdout/stderr are raw bytes and can never be valid JSON. Therefore:

```text
CIPHERX metadata  → one JSON document on stderr after completion
tool stdout/stderr → separate raw streams, untouched
```

The metadata document:

```json
{"status":"ok","data":{"execution_id":"…","tool":"nmap","exit_code":0,
 "signal":null,"status":"SUCCESS","duration_ms":1234}}
```

Dry-run (no process started) uses the normal Phase 2 stdout envelope.

## Dry-run (§42)

`cipherx run --dry-run <tool> [args...]` resolves the tool through the full
pipeline, prints `Executable:`, `Arguments:`, and `No process started.`, and
exits 0 — without locking, spawning, or recording anything.

## `cipherx which` (§41)

Shows `Tool`, `Installed: Yes/No`, `Executable`, and `Verification:
PASS/MISSING/MISMATCH` without executing the tool. Unknown tools exit 4.

## Environment policy (§11–§12)

The child inherits the user's environment. Extra variables may be supplied
via the engine API but are validated against a protected denylist — `PATH`,
`LD_PRELOAD`, `LD_LIBRARY_PATH`, `HOME`, `TMPDIR` are never overridden from
tool metadata. The working directory is the user's current directory unless
explicitly set; registry metadata can never silently change it.

## Foreground ownership (§46–§48)

Every execution carries a UUIDv7 `execution_id` (`exec_`-prefixed in
history). Phase 6 is foreground-only: no daemons, no orphans, no background
jobs. If CIPHERX itself crashes mid-run, the child continues as the
terminal's foreground process and the execution is simply absent from
history — it is never falsely recorded as successful.

## Safety boundaries (§49–§51)

CIPHERX is responsible for safe process execution, argument separation,
installation verification, and process ownership. The underlying tool remains
responsible for its own behavior, and a tool being runnable never implies
that any target is authorized. Use only authorized/localhost/lab targets.
