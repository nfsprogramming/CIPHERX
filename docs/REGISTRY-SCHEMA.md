# Registry Schema

Reference for the tool definition schema, version **1** (`schema_version: "1"`).

Every tool lives in its own YAML file under `registry/tools/` and maps to the
typed Rust model in `crates/registry/src/definition.rs`. Unknown fields are
rejected (`deny_unknown_fields`) — malformed entries fail validation instead
of being silently ignored.

## Full example

```yaml
id: nmap
name: Nmap
description: >
  Network discovery, port scanning and security auditing.
category: network
license:
  spdx: GPL-2.0-only
source:
  type: termux-package
  repository: termux-packages
  homepage: https://nmap.org
  documentation: https://nmap.org/book/
platform:
  android: true
  termux: native
  linux: true
  windows: true
  architecture: [aarch64, armv7, x86_64, x86]
requirements:
  root: conditional
  root_condition: >
    Raw-packet scan types require root; the default TCP connect scan does not.
  network: true
dependencies:
  runtime: []
  build: []
  packages: []
  tools: []
installation:
  method: termux-package
  package: nmap
execution:
  binaries: [nmap]
  args: []
update:
  method: termux-package
verification:
  binary: nmap
  version_flag: --version
integrity:
  algorithm: sha256
  checksum: null
security:
  requires_target: true
  safe_default: true
usage:
  mode: general
compatibility:
  notes: []
aliases: []
tags: [scanner, recon, network]
provenance:
  upstream_project: Nmap
  upstream_repository: https://github.com/nmap/nmap
  maintained_by: upstream
  record_reviewed: "2026-10-04"
```

## Field reference

| Field | Type | Rules |
|-------|------|-------|
| `id` | string | Stable tool ID (§6): lowercase ASCII `[a-z0-9._-]`, starts alphanumeric, ≤64 chars, no spaces/separators/shell syntax, no embedded version. Uniqueness enforced. |
| `name` | string | Display name; required. |
| `description` | string | Short factual description from upstream; required (searchable). |
| `category` | string | Exactly one ID from the frozen 14-category set (§12). |
| `license` | object | `spdx` (SPDX expression) and/or `status`. Missing entirely is an ERROR; declared-unknown triggers `LICENSE_REVIEW_REQUIRED` (§10, §31). SPDX is format-checked, not guessed. |
| `source.type` | enum | `termux-package`, `official-release`, `official-source`, `termux-patched-source`, `system-package`, `bundled-lab`, `unsupported` (§8). |
| `source.*` URLs | string | `homepage`, `documentation`, `release`, `provenance.upstream_repository`: **https only**, no whitespace (§9). |
| `platform.termux` | enum | `native`, `patched`, `source-build`, `limited`, `unsupported` — never overstates support (§16, §29). |
| `platform.architecture` | enum list | `aarch64`, `armv7`, `x86_64`, `x86` (§15). Only evidence-backed values. |
| `requirements.root` | bool/"conditional" | `conditional` requires `root_condition` (§17). CIPHERX is no-root-by-default. |
| `requirements.hardware` | string list | Explicit hardware, e.g. `rtl-sdr`, `android-device-usb` (§18). |
| `dependencies` | object | `runtime`, `build`, `packages`, `tools`. `tools` entries must reference existing registry tools; cycles/self-references are ERRORs (§20, §45). |
| `installation.method` | enum | `termux-package`, `official-release`, `source-build`, `patched-source`, `system-package`, `lab-bundle`, `manual-review`, `unsupported` (§19). `termux-package` requires `package`. |
| `execution` | object | `binaries` + fixed safe `args` only. There is **no `command` field**: registry metadata can never become an arbitrary shell string (§21). Installable tools must declare at least one binary; binary names are `[a-z0-9._-]` and cannot start with `.`. |
| `update.method` | enum | `termux-package`, `upstream-release`, `source-build`, `manual-review`, `none` (§22). |
| `verification` | object | `binary` (must be listed in `execution.binaries`) + single safe `version_flag` like `--version` (§23). |
| `integrity` | object | `algorithm` (`sha256` only) + `checksum` (64-hex digest or null — never fabricated) (§24). |
| `security` | object | `requires_target`, `safe_default` — advisory safe-handling hints only (§26). |
| `usage.mode` | enum | `general`, `lab`, `awareness-simulation`, `defensive` (§27). |
| `compatibility.notes` | string list | Declared limitations as facts. Computed statuses (READY/LIMITED/…) belong to the Phase 4 compatibility engine (§14). |
| `aliases` | string list | `[a-z0-9_-]`, globally unique (§25, §30). |
| `tags` | string list | Free-form lowercase search tags (§25). |
| `provenance` | object | `upstream_project`, `upstream_repository`, `maintained_by`, `record_reviewed` (`YYYY-MM-DD`) (§11). |

## Serialization notes

- `requirements.root: false/true/"conditional"` — a YAML boolean or the
  literal string `conditional`; anything else is a parse error.
- Tool IDs are validated during YAML deserialization: a file with an unsafe ID
  cannot even be parsed.
- `checksum: null` is the honest "not yet available" state.
