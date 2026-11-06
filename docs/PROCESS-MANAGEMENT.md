# PROCESS-MANAGEMENT

How CIPHERX owns the child processes it starts (Phase 6 §13, §20–§24, §28–§31).

## Ownership

Every launched process is started by the engine, tracked by a `execution_id`,
and waited on to completion. CIPHERX never kills arbitrary processes or PIDs
— all process control is scoped to the execution-owned process tree.

## Process groups (Unix)

The child is spawned with `process_group(0)`, making it the leader of its own
process group. All of its descendants belong to that group, so graceful and
forced termination can address the whole tree at once without touching
anything else on the system.

On Windows there is no portable process-group equivalent; the engine
terminates the direct child it started. Descendant cleanup on Windows is a
documented limitation.

## Ctrl+C (§20–§21)

- A `ctrlc` handler is installed once per CIPHERX process. On interrupt it
  forwards `SIGINT` to the current child's process group and records that an
  interrupt happened; CIPHERX itself stays alive until the child exits.
- The child receives `SIGINT` and handles it with its own logic (graceful
  shutdown, partial-results flushing, etc.).
- When the child exits, CIPHERX records an `INTERRUPTED` execution and exits
  with 130. CIPHERX never remains running indefinitely after the child
  terminates.
- On Windows the console delivers Ctrl+C to the child directly; CIPHERX only
  records the outcome.

## Timeout (§28–§29)

- Default: **none**. Security tools legitimately run for minutes or hours.
- `cipherx run --timeout <duration> <tool> ...` places the option before the
  tool ID so tool arguments are never confused with CIPHERX options.
- On expiry the engine first terminates gracefully (`SIGTERM` to the child's
  process group on Unix; `TerminateProcess` on Windows), waits a short grace
  window (3 s), then escalates to `SIGKILL` on Unix if the child is still
  alive. No orphan is left behind within the owned tree.
- The recorded outcome is `TIMED_OUT`; CIPHERX exits 124.

## Crash recovery (§48)

If CIPHERX crashes mid-run, the child keeps running as the terminal's
foreground process (it is not orphan-killed from outside). The execution is
absent from history — CIPHERX never falsely marks an unobserved execution as
successful. Process-group isolation ensures no state or PID bookkeeping is
required to avoid collateral damage.

## Resource limits (§37)

No CPU/memory limits are imposed on tools; legitimate tools may need
significant resources. The engine's plan structure (`ExecutionPlan`) and the
protected-environment denylist are the extension points for a future
`ExecutionPolicy`.
