# CIPHERX Exit Codes

Every `cipherx` command terminates with one of the codes below. The mapping is
part of the stable CLI contract (Phase 2 §6); automation should rely on these
values and never on parsing human output.

| Code | Name                 | Raised when                                                        |
|-----:|----------------------|--------------------------------------------------------------------|
| 0    | `SUCCESS`            | The command completed (including truthful "empty" results).        |
| 1    | `GENERAL_ERROR`      | Unspecified failure (registry/storage/dependency errors).          |
| 2    | `INVALID_ARGUMENT`   | Unknown command, bad flag, malformed tool id, unknown config key.  |
| 3    | `COMMAND_NOT_FOUND`  | A requested executable is absent from the system.                  |
| 4    | `TOOL_NOT_FOUND`     | The tool id is not present in the registry.                        |
| 5    | `TOOL_UNAVAILABLE`   | The tool is registered but not usable in the current state.        |
| 6    | `COMPATIBILITY_ERROR`| The tool/platform combination is not supported.                    |
| 7    | `INSTALLATION_ERROR` | Installation or removal could not be performed.                    |
| 8    | `LAUNCH_ERROR`       | Launch could not be performed.                                     |
| 9    | `UPDATE_ERROR`       | Update could not be performed.                                     |
| 10   | `CONFIGURATION_ERROR`| Configuration is unreadable or malformed.                          |
| 11   | `PERMISSION_ERROR`   | The operation lacks required permissions.                          |
| 12   | `NETWORK_ERROR`      | A network operation failed.                                        |
| 13   | `INTERRUPTED`        | The command was interrupted (e.g. Ctrl+C).                         |

## Notes

- Argument-parsing failures raised by clap (unknown subcommand, missing
  argument, unknown option, conflicting flags such as `--quiet --verbose`)
  exit with `2 INVALID_ARGUMENT`.
- `cipherx doctor` exits `0` when no check reports `FAIL`; any `FAIL` check
  results in exit `1`. `WARN` checks never change the exit code.
- Idempotent operations succeed: `remove`/`update` on a not-installed tool
  print a warning and exit `0`; `update all` with nothing installed exits `0`.
- Phase-gated backends surface their subsystem code: `install` → `7`,
  `run` → `8`, `update <tool>` (when an installation exists) → `9`.
  `labs`/`report` currently return the phase-gated backend's own category
  (`2 VALIDATION_ERROR`) until their engines exist.
- With `--json`, failures are additionally described in the machine-readable
  error envelope — see `docs/JSON-OUTPUT.md`.
