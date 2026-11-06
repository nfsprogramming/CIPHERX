# TERMINAL-UI

The in-app execution interface (Phase 7 §25–§33, §93, §97).

## Principle

The terminal screen is a real execution interface, not an animation. Every
command goes through the Phase 6 engine: the engine plans, gates, verifies,
spawns the real binary with an argv vector (never a shell), streams output,
owns the process tree, and records history. The UI only renders what the
engine reports (§26, §94).

## Command model (§27)

```text
Tool:       nmap            ← resolved from registry + verified record
Arguments:  ["--version"]   ← typed into the args line, split into argv
```

The args line is split by whitespace with double-quote grouping — a
splitter, not a shell. No expansion, no substitution, no interpretation:
`$`, backticks, `;`, `|` arrive as inert data. The UI never constructs a
command string for a shell (§2, §27).

## Event model (§97)

The UI polls structured state each frame — it never parses tool output to
determine state:

| Event | Source |
|---|---|
| `ProcessStarted` | engine accepted the spawn (session active, footer shows Running) |
| `StdoutChunk` | pump thread appended to the shared stdout buffer |
| `StderrChunk` | pump thread appended to the shared stderr buffer |
| `ProcessExited` | engine returned `ExecutionResult` |
| `ProcessFailed` | engine returned spawn failure → `Launch failed` (§93: never a fake "Running…") |
| `ProcessInterrupted` | stop flag / Ctrl+C outcome recorded as `INTERRUPTED` |

## Output presentation (§29)

- stdout renders in normal text; stderr renders in the error tone **and**
  with a `! ` line marker — distinct without relying on color (§58).
- Output bytes are rendered verbatim — CIPHERX never rewrites tool output
  (§16, §29).
- Streaming: chunks appear as they arrive (100 ms frame tick); nothing is
  buffered wholesale (§45, §65).

## Controls (§30–§33)

| Control | Key | Notes |
|---|---|---|
| Run | Enter on args line | starts the Phase 6 execution |
| **Stop** | `s` | sets the engine's stop flag; the engine terminates **only the execution-owned process tree** (graceful → forced). Never a system-wide `killall`/`pkill` (§31) |
| Clear view | `x` | clears the local view buffers; the engine's history record is untouched |
| Auto-scroll | default ON | scrolling up freezes the view (§33); the frozen footer shows how many lines are above; scrolling back down resumes the tail |
| Copy | — | not implemented: the TUI has no OS clipboard binding; copying is done by the terminal emulator itself. No control is faked (§30) |
| Text size | — | follows the terminal's own font settings; no fake in-app setting (§30, §81) |

## After completion

The footer shows the real outcome (`Exited with code 0`, `Exited with code
N`, `Interrupted`, `Timed out`, `Launch failed`). Completion records a
recent-tool entry (§40) and the execution row written by the engine appears
in History (§37) — the UI never writes history itself.
