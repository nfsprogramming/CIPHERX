# CIPHERX JSON Output

Any command that supports `--json` emits exactly one JSON document on stdout —
valid JSON with no decorative output, progress text, or ANSI escapes (Phase 2
§24). Diagnostics, when enabled, go to stderr.

## Envelope

Success:

```json
{
  "status": "ok",
  "data": { }
}
```

Failure:

```json
{
  "status": "error",
  "error": {
    "code": 4,
    "category": "TOOL_NOT_FOUND",
    "message": "Tool 'nmap' is not registered.\n\nTry:\n    cipherx search nmap"
  }
}
```

- `error.code` mirrors the process exit code (see `docs/EXIT-CODES.md`).
- `error.category` is the machine category from the core error model (e.g.
  `TOOL_NOT_FOUND`, `VALIDATION_ERROR`, `CONFIGURATION_ERROR`).

## Per-command `data`

| Command            | `data` fields                                                                                          |
|--------------------|--------------------------------------------------------------------------------------------------------|
| `version`          | `name`, `version`, `platform`, `architecture`, `environment` (`termux` / `non-termux`)                  |
| `status`           | `version`, `platform`, `environment`, `architecture`, `config`, `storage`, `registry.registered`, `database`, `tools.installed`, `system` |
| `doctor`           | `checks[]` (`id`, `label`, `status` `PASS`/`WARN`/`FAIL`/`SKIPPED`, `category`, optional `detail`), `summary` (`pass`, `warn`, `fail`, `skipped`) |
| `list`             | `total`, `tools[]` (`id`, `name`, `version`, `description`, `categories`)                               |
| `search <query>`   | `query`, `results[]` (same shape as `tools[]`)                                                          |
| `info <tool>`      | `tool` (`id`, `name`, `version`, `description`, `homepage`, `license`, `categories`, `platforms`, `dependencies`) |
| `install --dry-run`| `dry_run: true`, `tool`, `plan`                                                                         |
| `update all`       | `updated[]`, `message`                                                                                  |
| `labs`             | `labs[]` (empty while the lab engine is phase-gated)                                                    |
| `report`           | `reports` (empty while the report engine is phase-gated)                                                |
| `config`           | `path`, `config` (masked configuration tree)                                                            |
| `config get <key>` | `key`, `value`                                                                                          |

## Secret masking (§21)

Configuration is rendered through a single masking gate for every output mode
—including `--json` and `--verbose`. Any key whose name ends with `key`,
`token`, `secret`, or `password` has its non-empty string value replaced with
`********` before serialization. Empty sensitive values stay empty (nothing to
leak). CIPHERX therefore never prints secret configuration values, and there
is no flag combination that bypasses the mask.

## Interaction with other flags

- `--quiet` does not suppress the JSON document: the JSON payload *is* the
  command's primary output.
- `--verbose` diagnostics are written to stderr and never interleave with the
  JSON document on stdout.
- In JSON mode all human decorations (✓/! markers, tables) are suppressed.
