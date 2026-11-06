# TERMUX-EXECUTION

Phase 6 behavior on Android/Termux — CIPHERX's primary target.

## Discovering the environment (§9)

The launcher never hard-codes `/data/data/com.termux/files/usr`. The Termux
prefix is discovered through the Phase 4 environment abstraction
(`Environment.termux_prefix`, populated from the Termux prefix path and
`getprop`-based detection). Every Android installation is treated as
potentially different; when no managed prefix exists, `run` refuses with a
clear error instead of guessing.

## Binary resolution

Installation records store bare binary names; the launcher resolves them
inside `<discovered prefix>/bin` — the same trusted location Phase 5
verifies against. `$PATH` is never searched (§8), so a hostile same-named
binary planted anywhere on `PATH` cannot shadow the verified installation.

## Shell-free spawn

`pkg`-installed tools are ordinary ELF executables. The launcher spawns them
with `Command::new(<absolute path>).args([...])` — no `sh`, no `bash -c`,
no quoting layer. Tool arguments arrive byte-exact (verified by the
metacharacter test suite).

## Signals and interactivity

- The child runs in its own process group; Ctrl+C is forwarded to that group
  only, so long scans stop cleanly and cleanly-owned descendants are
  terminated with the tree (§22, §30).
- stdin is inherited: interactive tools, menus, and password prompts behave
  as if run directly from the Termux shell, and CIPHERX never sees or stores
  the input (§17–§19).
- stdout/stderr stream live to the terminal — essential for long-running
  scans on mobile (§45).

## Performance (§65)

Output is streamed through pipes by dedicated pump threads; nothing
accumulates in memory. A tool producing gigabytes of output does not grow
CIPHERX's footprint.

## Real-device checklist (§66)

On a physical ARM64 Termux device, after installing a tool via Phase 5:

```bash
cipherx status
cipherx list --installed
cipherx which nmap          # Installed / Executable / Verification — no execution
cipherx run nmap --version  # real binary, real output, real exit code
cipherx run nmap --help     # streaming confirmation
```

Expected: real output, preserved exit codes, one `SUCCESS` row in execution
history per run. This checklist requires a physical device and is reported
as NOT TESTED until actually performed (see `PHASE-6-TEST-REPORT.md`).
