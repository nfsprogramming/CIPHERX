# Compatibility Spec

The CIPHERX Compatibility Engine decides whether a registered tool can
realistically operate in the current environment (Phase 4).

```text
CURRENT ENVIRONMENT  +  TOOL REQUIREMENTS  →  COMPATIBILITY DECISION
```

The engine answers: *Can this tool run here? If not, why? If partially, what
is limited? What would be required?* It never guesses — unknowns are treated
conservatively — and it only evaluates: it never installs, downloads, patches,
or escalates privileges.

## Facts vs decisions (§3)

The **registry describes requirements** (`root: conditional`,
`architecture: [aarch64]`, `termux: native`). The **engine evaluates them**
against the actual device and produces a decision. Registry metadata never
contains a computed status, and the engine never hard-codes tool IDs (§36).

## Architecture

```text
Compatibility CLI (cipherx compatibility)
        │
Compatibility Engine (rule evaluation)
        │
Environment Snapshot   +   Registry Definitions
        │
CompatibilityResult { status, reasons, ... }
```

- `crates/compatibility/src/snapshot.rs` — environment snapshot
- `crates/compatibility/src/engine.rs` — rule engine
- `crates/compatibility/src/version.rs` — semantic version comparator

## Determinism (§25, §43)

Same environment + same registry metadata = same result, always. Every rule
runs in fixed order, all reasons are collected (§24), and the primary status
is the highest-priority candidate:

```text
LICENSE_REVIEW_REQUIRED → UNSUPPORTED → ROOT_REQUIRED → HARDWARE_REQUIRED
                        → PATCH_REQUIRED → LIMITED → READY
```

## API shape (§26)

`CompatibilityResult { tool_id, status, reasons, missing_dependencies,
missing_hardware, required_root, required_patches, detected_environment }`.
There is deliberately **no numeric score** — an ordinal status avoids
misleading precision (§26).

## CLI (§27-§31)

```bash
cipherx compatibility nmap            # human report
cipherx compatibility nmap --json     # machine-readable (§29)
cipherx compatibility all             # batch over the whole catalog
cipherx compatibility all --category network
```

Evaluation is informational: exit code `0` even for non-READY results (the
command succeeded at evaluating). Unknown tools exit `4`, malformed IDs `2`.

## Integration

- **doctor** (§34): infrastructure checks (`environment-detector`,
  `registry-loader`, `compatibility-engine`) always run; `doctor --tools`
  optionally evaluates every tool.
- **status** (§35): a live `Compatibility` line / JSON object with per-status
  counts computed from the real registry + snapshot.

## Caching and fingerprint (§32, §33)

No persistent compatibility cache exists in Phase 4 — every invocation
recalculates, so staleness is impossible. The snapshot carries a
deterministic fingerprint function (fields hashed via a non-cryptographic
FNV-1a over OS/architecture/kernel/Termux/root/dependency state) intended for
a future cache keyed on environment identity. No secrets are ever included.

## Performance (§45)

The environment snapshot is detected **once per invocation**; batch
evaluation reuses it. Expensive checks are bounded (2 s network timeout) and
skipped entirely when offline detection is unnecessary.

## Boundaries

- No installation, dependency installation, patch download, compilation
  (§46).
- No automatic root: `su`/`sudo` are never executed (§8, §39).
- No arbitrary external scanning: one controlled connectivity check (§12).
- READY is not authorization (§40): it means *declared technical requirements
  appear compatible with this environment*, nothing more.

Related docs: `COMPATIBILITY-RULES.md`, `COMPATIBILITY-STATUSES.md`,
`ENVIRONMENT-DETECTION.md`, `ANDROID-TERMUX-COMPATIBILITY.md`.
