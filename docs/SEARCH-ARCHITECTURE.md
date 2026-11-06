# SEARCH-ARCHITECTURE

Global tool search (Phase 7 §7–§9, §66).

## What is searched

Only the registry — never filesystem contents. The Phase 3 deterministic
six-tier ranking is reused unchanged:

```text
1. exact tool ID
2. exact name
3. alias
4. category
5. tag (capabilities)
6. description
```

Results are ordered by tier, then ID — same query, same order, always. The
TUI adds no ranking of its own, so `cipherx search "nmap"` (CLI) and the
Search screen agree.

## UX flow (§8)

- Typing updates results immediately: the registry is embedded and local,
  so a "search" is an in-memory scan — there is nothing to debounce against
  a network (§66: local search is sufficient; no external search service).
- Expensive work is never triggered per keystroke: compatibility evaluation
  runs only on tool-detail open and dashboard load, not on search.
- Results are capped (50) and rendered lazily by the list widget, so a
  500-tool registry scrolls smoothly (§65).

## States (§9)

| State | Presentation |
|---|---|
| initial (empty query) | hint: what search covers |
| typing / results | live ranked result cards |
| no results | "No tools found." + Try: another name / a category / a capability or tag |
| error | registry load failure surfaces as an error state, never an empty result set pretending "no matches" |

## Growth path (§66)

The search index is the registry's own tiered matcher over name, aliases,
description, category, and tags. If the catalog grows past in-memory comfort,
the same contract can be served by an indexed layer behind
`ToolRegistry::search` — the UI would not change.
