# CIPHERX PHASE 7 TEST REPORT

## Summary
- **Total tests**: 266 passed, 0 failed (`cargo test --workspace`)
- **New in Phase 7**: 4 TUI unit tests + 16 TUI integration tests +
  2 launcher integration tests + 2 storage tests
- **Formatting**: `cargo fmt --all -- --check` — PASS
- **Clippy**: `cargo clippy --workspace --all-targets --all-features` —
  zero warnings
- **Regression**: Phases 0–6 suites all green (CLI, registry, compatibility,
  installer, launcher, storage untouched in behavior; launcher/storage
  changes are additive APIs)

## Test strategy (§99)

Tests run against **real data**: the embedded registry (12 verified tools),
a real SQLite database in a temp `CIPHERX_HOME`, real engines, and ratatui
`TestBackend` frame rendering. No permanent mock data exists. Environment
mutations are serialized with a lock; pure-logic tests run in parallel.

## Coverage

### Catalog (§100)
| Test | Verifies |
|---|---|
| `dashboard_counts_come_from_real_state` | real registry counts; categories with computed, non-zero counts (§47, §91) |
| `catalog_and_search_use_real_registry` | cards from registry + storage; real category filtering |
| `explore_lists_categories_then_tools` | categories render; network category lists real tools |
| `large_catalog_renders_within_budget` | §102 render-latency sanity bound |

### Search (§7–§9)
`search_shows_results_and_no_results_state` — live results ("nmap" →
"Nmap"), no-results guidance state.

### Tool details (§14–§18)
`details_show_real_metadata_and_actions` — real Phase 4 status (on the
x86_64 dev machine aarch64-declared tools are honestly `Unsupported`),
license display, requirements.

### Status system (§13, §34)
`status_mapping_refuses_stale_database_state` — verified+present →
`Verified`; binary removed outside CIPHERX → `Corrupted`; no managed prefix
→ `Corrupted`; never-verified record → `Failed`.
`status_markers_are_not_color_only` — labels + markers for every state.

### Installation (§19–§22, §92)
`install_screen_never_shows_fake_success` — no success rendering without an
engine outcome. Real pipeline behavior (gates, verification, history) is
covered by the Phase 5 suite, which the TUI session calls unchanged.

### Execution (§25–§33, §93, §97)
`terminal_renders_real_captured_output` — real stdout bytes rendered,
stderr distinct with `!` marker, exit status shown from the engine result.
Phase 6 suite covers spawn/stream/stop/history; Phase 7 additions:
`launch_with_sinks_captures_output_streams` and
`stop_flag_terminates_owned_execution_and_records`.

### History, settings, privacy (§37–§42, §80–§85)
`clear_history_leaves_installed_tools_alone` — §85: history cleared,
installation records untouched. `favorites_and_recent_persist_in_meta` —
§39/§40: favorites toggle, recent list capped at 10 and persisted in the
meta table. `history_and_settings_render` — §88 empty states, §84/§85
settings entries.

### Navigation (§43)
`keyboard_navigation_walks_the_catalog` — Home → Explore → category → back
→ back → Home; `q` quits. `installed_empty_state_then_verified_tool` — §88
empty state then real records with live status.

## Manual E2E verification (Windows x86_64 debug binary)

| Command | Expected | Observed |
|---|---|---|
| `cipherx --version` | `cipherx 0.1.0` | ✓ (TUI integration didn't change CLI) |
| `cipherx run nmap --version` | §54 NOT_INSTALLED block | ✓ |
| `cipherx` (no args) | opens interactive catalog | ✓ code path (TestBackend renders all screens; interactive session requires a TTY) |

## Mobile / physical device testing (§101, §106): NOT TESTED
Real Android/Termux validation (small/large screens, portrait/landscape,
soft keyboard, long output) requires a physical device; no CI Android
environment exists. The full validation flow (§106) is documented in
`docs/TERMUX-EXECUTION.md` and must be executed manually before claiming
it. Not claimed as passing.

## Performance (§64–§65, §102)
- Search: in-memory tiered scan over the embedded catalog, per keystroke —
  sub-millisecond at the current 12-tool scale; results capped and lazily
  rendered.
- Compatibility: evaluated once per detail open and once per dashboard load
  (`evaluate_all` batched over one snapshot) — never per keystroke (§8).
- Rendering: list widgets render only visible rows (lazy lists); the
  render-latency sanity test guards regressions.

## Accessibility (§58, §103)
Status is always icon + text + semantic tone (tested:
`status_markers_are_not_color_only`); footer hints document every screen's
keys; no color-only meaning anywhere in the interface. Screen-reader
integration is not applicable to the raw-TUI interface and is documented as
a limitation rather than claimed.
