# EXECUTION-HISTORY

What `cipherx run` records, and what it deliberately does not (Phase 6 §25–§27).

## Storage

Execution history lives in the existing SQLite database
(`~/.cipherx/cipherx.db`), tables `execution_history` (migrations v4/v5).
One row is written per execution — successful, failed, interrupted,
timed out, or launch-failed. Nothing is written for dry-runs.

## Schema

```text
execution_history
──────────────────────────────────────────
id                 INTEGER PK  row id
execution_id       TEXT        UUIDv7, one per execution
tool_id            TEXT        canonical registry ID
started_at         INTEGER     Unix seconds
duration_ms        INTEGER     wall-clock duration
exit_status        INTEGER     child exit code, if it exited normally
signal             INTEGER     terminating signal (Unix), if any
status             TEXT        SUCCESS | FAILED | INTERRUPTED |
                               TIMED_OUT | LAUNCH_FAILED
working_directory  TEXT        explicit cwd, when set
canonical_path     TEXT        the resolved executable path
```

## What is never stored

- **Arguments** — may contain tokens, API keys, or target hosts (§27).
- **stdin** — CIPHERX never captures it; password prompts go straight to the
  terminal (§19).
- **stdout/stderr** — tool output may contain credentials, tokens, IP
  addresses, personal data, and sensitive target information (§25). Output
  capture is deliberately not implemented; if a future phase adds it, it
  must be opt-in, explicitly designed, and documented.

## Logging

Lifecycle events (`execution_requested`, `tool_resolved`,
`installation_verified`, `process_started`, `process_finished`,
`process_interrupted`, `process_failed`) are emitted through the structured
`tracing` logger at debug level. Arguments are excluded from every log line;
failures log categories and messages, never command lines.

## Verification notes (§64)

- A successful run creates exactly one `SUCCESS` row with the plan's
  execution ID and canonical path.
- A failed run (non-zero exit) creates a `FAILED` row with the preserved
  exit code.
- A timed-out run creates `TIMED_OUT`; an interrupted run `INTERRUPTED` with
  the signal number.
- A spawn failure creates `LAUNCH_FAILED` — a failed execution still leaves
  an honest record.
- No passwords or raw stdin can exist in any row by construction (the
  schema has nowhere to put them).
