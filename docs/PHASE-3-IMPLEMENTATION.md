# CIPHERX PHASE 3 IMPLEMENTATION

## Overview
Phase 3 built the real CIPHERX Tool Registry: a declarative, validated,
versioned metadata system that describes every tool CIPHERX can potentially
manage. The CLI's `list`, `search`, and `info` commands now serve real
registry data, and a new `cipherx registry validate` command exposes the
validation subsystem. No tool is reimplemented, bundled, or emulated —
upstream projects remain the actual tools.

## Core Features Implemented
- **Canonical registry** (`registry/`): `registry.yaml` (schema + registry
  version), `categories.yaml` (frozen 14-category model), and 12 per-tool
  YAML files. Embedded into the binary at compile time — loading is
  deterministic, offline, and fast (§47).
- **Typed Rust model** (`crates/registry/src/definition.rs`): full §7 schema —
  source/provenance, license, platform/architecture/Termux support, root and
  hardware requirements, dependencies, installation/execution/update/
  verification/integrity models, security classification, usage mode,
  compatibility notes, aliases, tags. All structs reject unknown fields.
- **Tool ID rules** (§6): canonical validation moved into the registry crate
  (`ToolId::from_validated`); the CLI delegates to it — single source of
  truth. IDs are validated during YAML deserialization.
- **Registry loader** (`loader.rs`): manifest → schema-version gate →
  categories (enforced against the frozen set) → tool files → semantic
  validation → typed registry. Fails closed with clear messages (§34).
- **Registry validator** (`validation.rs`): all §30 checks — duplicates,
  invalid IDs, missing names/categories, license policy (missing =
  ERROR, unknown = LICENSE_REVIEW_REQUIRED warning), URL policy (https only),
  root conditions, installation/execution safety (no shell strings, ever),
  alias uniqueness, integrity format, dependency graph (missing refs,
  self-reference, cycles) (§45). Errors block loading; warnings do not.
- **Deterministic search** (`search.rs`): documented six-tier ranking — exact
  ID, exact name, alias, category, tag, description — ordered by tier then ID
  (§41).
- **CLI integration** (§38-§40): `list` (real catalog, `--category` by stable
  ID), `search` (ranked, match tier shown), `info` (full definition; `--json`
  returns the complete structured tool record), `registry validate` (human +
  JSON report, exit 1 on errors). Registry stays independent of rendering,
  prompts, processes, and AI (§42).
- **Registry vs storage** (§13, §43): the registry describes what a tool IS;
  installed state remains SQLite's business. `tools.installed` stays
  storage-driven and is still 0 — no fake installation state.

## Initial verified tool set (§28, §29)
`nmap`, `ffuf`, `nuclei` (web/network scanning) · `jadx`, `apktool` (Android)
· `radare2`, `gdb` (reverse engineering) · `exiftool`, `binwalk` (forensics)
· `yara`, `trivy` (defensive) · `lynis` (auditing).

Twelve tools, every one a real Termux package with verified upstream
provenance and license. The password category is intentionally empty: no
candidate could be described with full confidence, and accuracy matters more
than size. Root requirements are explicit — `nmap` and `lynis` are
`conditional` with documented conditions; everything else is no-root.

## Files
- `registry/` — canonical YAML registry (manifest, categories, 12 tools).
- `crates/registry/src/` — `definition.rs`, `category.rs`, `loader.rs`,
  `validation.rs`, `search.rs`, `lib.rs` (ToolId, ToolEntry projection,
  extended `ToolRegistry` trait, `InMemoryRegistry`).
- `crates/cli/src/` — updated `list.rs`, `search.rs`, `info.rs`, `install.rs`
  (dry-run plan from real installation metadata), new `commands/registry.rs`,
  `util.rs` delegation.
- `docs/` — `REGISTRY-SPEC.md`, `REGISTRY-SCHEMA.md`, `REGISTRY-GOVERNANCE.md`,
  `REGISTRY-VALIDATION.md`, `TOOL-ONBOARDING.md`, this file, and the test
  report.
- `third-party-notices/` — reserved, intentionally empty (metadata only).

## Deferred by design
- Local registry overrides under `~/.cipherx/registry/` (§35-§36: optional;
  disabled until explicitly specified).
- Signed registry metadata (§37: no fake signature system).
- Registry content from the network / upstream catalog sync.
- Compatibility decisioning (Phase 4 consumes registry requirements).
