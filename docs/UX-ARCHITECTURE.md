# UX-ARCHITECTURE

How the Phase 7 user experience is structured (§1–§4, §54, §95).

## One application

```text
CIPHERX (one binary, one interface)
     │
     ├── Tool Registry        (Phase 3 — embedded, validated catalog)
     ├── Compatibility Engine (Phase 4 — environment vs requirements)
     ├── Installation Engine  (Phase 5 — gated pipeline)
     ├── Execution Engine     (Phase 6 — owned child processes)
     ├── Search / Categories / Tool Details
     └── Terminal Interface   (ratatui, mobile-first)
```

CIPHERX is a unified layer over independently maintained upstream tools —
never a bundle of copied repositories. The interface is the existing
`ratatui`/`crossterm` TUI (§4: no second UI framework), which is the native
interface model for Termux.

## Data flow (§54, §94)

```text
UI (crates/tui/src/ui)          rendering only — no backend calls
 ↓
App state machine (app.rs)      screens, key handling, navigation
 ↓
AppServices (services.rs)       UI-facing projections + settings
 ↓
Registry / Compatibility / Installer / Launcher engines
 ↓
SQLite storage / OS
```

UI code never calls `pkg`, never calls `Command::new`, never parses the
registry YAML (§54, §94). Background work (installation, execution) runs on
threads that own their own SQLite connections and engine instances; the UI
polls shared state each frame (`App::tick`, §67: no restart needed after
state changes).

## Screens

| Screen | Backed by |
|---|---|
| **Home** | live dashboard: real counts + recent executions (§5–§6) |
| **Explore** | registry categories → tool cards (§10–§12, §44) |
| **Search** | Phase 3 ranked search over the real catalog (§7–§9) |
| **Installed** | storage records only, incl. corrupted (§34–§35) |
| **Tool Details** | registry definition + compatibility + installation state (§14–§18) |
| **Install** | Phase 5 engine events, one install at a time (§19–§22, §73) |
| **Terminal** | Phase 6 engine with captured output, stop, auto-scroll (§25–§33) |
| **History** | Phase 6 execution history, metadata only (§37–§38) |
| **Settings** | real effects only: clear history / cache, favorites, registry info, about (§80–§85) |

## Mobile-first layout (§3, §59, §60)

- Single-column layout: one-line header, body, one-line hint footer — no
  multi-pane desktop layouts to squeeze onto a phone.
- Lists render one tool per row with icon + name + status — readable at
  5"–7" widths; text truncates instead of overflowing.
- Primary actions have full-row targets (Enter on a list row), not tiny
  hotspots; dialog buttons are whole-key actions (Enter/Esc).
- Keyboard-first interaction (Termux soft keyboard / physical keys):
  arrows/`j`/`k`, Enter, Esc, and per-screen mnemonics (`i`, `r`, `f`, `s`,
  `x`), documented in each screen's footer.

## Aesthetic (§61–§63)

Dark graphite on near-black, restrained cyan accent, muted secondary text.
Semantic color tokens only (§62); status is never color-only (§58). Motion
is minimal: state changes appear on the next frame — CIPHERX must feel fast
(§63, §64).

## First run (§89–§90)

On first launch the header shows the actually detected environment
(`Termux · aarch64` or `Standard · x86_64`), the dashboard shows the real
registry count, and empty states guide the user to Explore (§88). Nothing is
fabricated while the environment is being evaluated.
