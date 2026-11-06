# TOOL-CATALOG

How the catalog, categories, and tool cards work (Phase 7 §10–§18, §44–§47).

## Source of truth

The registry is the catalog. `Explore` renders `registry.categories()` with
tool counts computed from the real entries at render time (§47 — no
hard-coded counts, §91). Category screens list `AppServices::tool_cards(id)`,
which joins registry entries with real installation records.

## Tool cards (§12)

Every card shows: status marker + tool name + truncated description +
status label. Optional detail (version, architecture, source) appears on the
detail screen, not the card, to avoid overcrowding small screens.

## Status system (§13)

| Status | Marker | Derived from |
|---|---|---|
| `Available` | ○ | registry entry, no record, license known |
| `Compatible` | ◐ | Phase 4 `READY`/`LIMITED` with no record |
| `Installing` | ◔ | a live Phase 5 session for the tool |
| `Installed` | ● | verified record (non-canonical alias state) |
| `Verified` | ● | record `verified` + binary present in managed prefix |
| `Incompatible` | ✗ | Phase 4 evaluation |
| `Root required` | ⚠ | Phase 4 `ROOT_REQUIRED` or registry `root: yes` |
| `Hardware required` | ⚠ | Phase 4 `HARDWARE_REQUIRED` |
| `Unsupported` | ✗ | Phase 4 `UNSUPPORTED`/`PATCH_REQUIRED` |
| `Failed` | ⚠ | record that never passed verification |
| `Corrupted` | ⚠ | verified record whose binary is gone (§34) |

`UPDATE_AVAILABLE` is defined but never emitted: the updater engine is
phase-gated, so CIPHERX cannot truthfully know about updates yet.

Every status is rendered with **icon + text + tone** — never color alone
(§58). Stale database state is never trusted: a record's binary is checked
against the managed prefix every projection (§34).

## Tool details (§14–§15)

The detail screen shows exactly what the backend can prove:

- description, categories, registry version
- live status + verification verdict (§14)
- requirements: platform, Termux, architectures, root, hardware (§15, §18)
- dependencies, as declared by the registry plan (§74)
- installation method and registered source (§75 — never presented as more
  official than it is)
- license, or `Not specified` — never guessed (§76)
- upstream homepage/documentation URLs from the registry, as plain text
  (§78 — no URL construction)
- compatibility notes, verbatim from Phase 4 reasons (§18)

## Actions (§14, §19, §23)

- **Install / Reinstall** — gated: unsupported tools show why instead of a
  button (§71); the confirmation dialog carries real plan metadata (§68);
  the button starts the real Phase 5 engine (§19). Root- and
  hardware-blocked tools display the warning states (§69, §70) — CIPHERX
  never escalates privileges.
- **Run** — enabled only for `Verified` installations; enters the terminal
  screen and invokes the Phase 6 engine (§23). No duplicated launch logic in
  the UI (§94).
- **Favorite** — toggles a local preference (§39); the registry is never
  modified.

## Safety information (§17, §79)

Security-tool detail screens and the About dialog carry the concise,
informative disclaimer: *use only on systems you own or are explicitly
authorized to test* — never an obstructive wall of warnings.
