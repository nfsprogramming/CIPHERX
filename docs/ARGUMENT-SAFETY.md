# ARGUMENT-SAFETY

How CIPHERX handles tool arguments (Phase 6 §2, §4, §26–§27, §59).

## The rule

User input is **never** converted into a shell command. There is no
`sh -c "..."`, no `bash -c "..."`, no string concatenation into a command
line, anywhere in the launcher. The executable and the argument vector are
passed to the operating system separately:

```text
program    = /data/data/com.termux/files/usr/bin/nmap
arguments  = ["--version"]
```

Each element of `arguments` is delivered to the tool as exactly one
argument, byte for byte. Shell metacharacters are inert data:

| Input argument | What the tool receives |
|---|---|
| `--version` | `--version` |
| `; rm -rf /` | `; rm -rf /` (one literal argument) |
| `$(touch /tmp/x)` | `$(touch /tmp/x)` — **not executed** |
| `` `cmd` `` , `a && b`, `a | b`, `a > b` | literal text |
| multi-line strings, quotes, globs | literal text |

This is enforced structurally: the engine builds a `Command` with
`.args(...)`, and no code path in the workspace constructs a shell string.
The test suite proves it by passing hostile payloads and asserting both the
exact literal arrival (exit-code probe) and that no side-effect file was
created.

## Passthrough boundary (§4)

Everything after the tool identifier belongs to the tool. The CLI parser
(`trailing_var_arg` + `allow_hyphen_values`) stops interpreting at the tool
ID, so:

```bash
cipherx run nmap --version        # --version is nmap's flag, not CIPHERX's
cipherx run ffuf --help           # same
```

CIPHERX's own options (`--dry-run`, `--timeout`, global flags) must appear
**before** the tool ID.

## Tool-ID validation (§31)

Before any lookup, the tool ID is validated by the registry's canonical
rules: lowercase ASCII letters, digits, `.`, `-`, `_`; must start with a
letter or digit; bounded length. Path separators, shell metacharacters, and
Unicode are rejected as invalid arguments (exit 2) before any process or
storage access. A malformed ID can therefore never reach the spawn stage.

## Recorded binary names

Installation records store bare binary names (no separators, no leading
`.`), validated at both install time (Phase 5 verifier) and launch time.
Absolute recorded paths are used only when absolute; relative paths with
separators are refused. This blocks path-traversal through the database.

## Argument privacy (§26–§27)

Arguments may contain secrets (`--token`, `--api-key`, target hosts). The
launcher therefore:

- never persists arguments (history stores tool ID, timestamps, duration,
  exit status, signal, state, and paths only);
- never logs arguments at any level;
- renders arguments only in the human/JSON **dry-run** view, which is
  explicitly requested by the user and stores nothing.
