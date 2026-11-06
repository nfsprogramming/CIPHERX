# CIPHERX PHASE 3 TEST REPORT

## Test Suite Execution
- **Registry unit tests**: 28 — schema parsing (unknown fields, malformed
  YAML, unsafe tool IDs), category-set enforcement, search ranking/tiers,
  validation rules (duplicates, license policy, URLs, root conditions,
  execution safety, dependency graph incl. cycles and self-references),
  loader behaviour (valid load, schema-version rejection).
- **CLI integration tests**: 47 — now include Phase 3 cases: real catalog in
  `list` (human + JSON), category filtering by stable ID, ranked `search`
  (exact-id / tag tiers), `info nmap` full metadata (human + JSON with
  license/source/platform/requirements/installation/execution/provenance),
  and `registry validate` (human + JSON, exit semantics).
- **Foundation suites**: all Phase 1 (core, doctor, storage, compatibility,
  installer, launcher, updater, labs, reports, ai) and remaining Phase 2
  (output, exit codes, context, util, config) tests pass unchanged.

**Total: 129 passed, 0 failed.**

## Security Tests (§44)
The suites feed malicious registry data through the loader, validator, and
CLI: tool IDs containing `../` and shell syntax (`nmap;rm`), `$PATH`,
Unicode, 200-character IDs; unsafe binary names; shell metacharacters in
execution args; duplicate IDs and aliases; dependency cycles, missing
references, and self-references; malformed YAML; unknown schema fields;
unsupported schema versions; non-https URLs. All are rejected — nothing
executes registry content, and `run` still never spawns a shell.

## Static Analysis
- **Clippy**: `cargo clippy --all-targets --all-features -- -D warnings` — PASS.
- **Formatting**: `cargo fmt --all -- --check` — PASS.

## Acceptance Matrix (§53)
Executed against a fresh build in a clean `CIPHERX_HOME`:

```text
cipherx list                        → 12 tools, sorted table        PASS
cipherx list --category network     → Nmap only                     PASS
cipherx search nmap                 → exact-id match                PASS
cipherx search scanner              → tag matches, tier shown       PASS
cipherx info nmap                   → real metadata                 PASS
cipherx info nonexistent-tool       → TOOL_NOT_FOUND (exit 4)       PASS
cipherx registry validate           → VALID, 12 tools, 14 cats      PASS
cipherx --json info/list/search     → valid JSON envelopes          PASS
```

No fake installation state anywhere: `Tools 0 installed`, status
`NOT INSTALLED` comes from the absence of storage records (§13, §53).

## Environment Notes
- Verified on Windows x86_64 (development/CI target).
- **Termux: NOT TESTED** — no Android device in this environment. All
  registry entries carry honest Termux support levels, and the CLI paths are
  platform-independent.

## Known Limitations
- Password category is empty: no candidate could be verified with full
  confidence (§28: accuracy over size).
- `license` SPDX checking is format-level, not a full SPDX database lookup.
- Registry is embedded at compile time; catalog updates require a rebuild by
  design (no network trust decisions are made at runtime, §37).

## Deferred
- Local registry overrides (`~/.cipherx/registry/`, opt-in) — §35/§36.
- Signed registry metadata — §37 (no fake signature system).
- Upstream catalog sync / network discovery.
- Compatibility decisioning from registry requirements — Phase 4.
