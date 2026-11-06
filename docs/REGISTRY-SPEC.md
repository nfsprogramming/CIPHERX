# Registry Spec

The CIPHERX Tool Registry is the declarative, versioned, validated source of
truth describing every tool CIPHERX can potentially manage (Phase 3).

## Core principle

> The registry describes tools. It does not implement, replace, or emulate
> them. Upstream projects remain the actual tools.

```text
Registry
   ↓ (describes)
Compatibility → Installer → Launcher → Updater
   (decide what actually works and how)
```

Registry presence means **CIPHERX knows about the tool**. It does not mean
CIPHERX can currently install or execute it.

## Properties

- **Declarative** — YAML files, human-editable, reviewed like code.
- **Validated** — schema-level and semantic validation; fails closed.
- **Versioned** — `schema_version` (format) separate from `registry_version`
  (catalog release).
- **Auditable** — one file per tool, provenance and review dates recorded.
- **Deterministic** — same input, same output; documented search ranking.
- **Safe** — strict ID rules; no executable metadata; no shell strings.
- **Extensible** — add tools by adding reviewed files.
- **Independent** — no CLI rendering, prompts, process spawning, or AI here.

## Layout

```text
registry/
├── registry.yaml        # schema_version + registry_version
├── categories.yaml      # the frozen 14-category model
└── tools/
    ├── nmap.yaml
    ├── ffuf.yaml
    └── ...              # one file per tool
```

The canonical files are embedded into the `cipherx` binary at compile time;
loading performs no network or filesystem access, so `cipherx --version` and
`cipherx status` stay fast and lazy (§47).

## Registry vs database (§13, §43)

| Concern | Lives in | Example |
|---------|----------|---------|
| What the tool IS | Registry (YAML) | `nmap`, category `network`, license `GPL-2.0-only` |
| What is currently installed | SQLite storage | installed=true, version 7.x, installed_at |

Installation state is never written into registry metadata, and registry
metadata is never duplicated into the database — the stable tool ID is the
join key.

## Consumed by the CLI (§38)

- `cipherx list` / `ls` — real catalog, `--category <id>` filtering by stable
  category ID
- `cipherx search <query>` — deterministic ranked search
- `cipherx info <tool>` — full definition; `--json` returns structured data
- `cipherx registry validate` — full validation report

## Schema versioning (§32) and registry versioning (§33)

`registry.yaml`:

```yaml
schema_version: "1"
registry_version: "0.3.0"
```

The loader rejects unsupported schema versions with a clear message. Future
format changes must ship a migration and bump `schema_version`; catalog
updates bump `registry_version`.

## Merging and overrides (§35, §36)

Phase 3 ships exactly one canonical registry (embedded). Local overrides are
not enabled; if introduced later they will live under `~/.cipherx/registry/`,
load only with an explicit opt-in, and follow the precedence
built-in → official registry → explicit local override. No file in the
current directory can ever silently override canonical metadata.

Related docs: `REGISTRY-SCHEMA.md`, `REGISTRY-GOVERNANCE.md`,
`REGISTRY-VALIDATION.md`, `TOOL-ONBOARDING.md`.
