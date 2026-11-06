# CIPHERX PHASE 4 IMPLEMENTATION

## Overview
Phase 4 built the Compatibility Engine: a deterministic, generic rule engine
that evaluates registry requirements against a structured environment
snapshot and produces an ordinal decision (`READY` … `LICENSE_REVIEW_REQUIRED`)
with complete reasons. The engine only evaluates — it never installs,
downloads, or escalates privileges — and it is a pure function of
(snapshot, definition): same inputs, same output.

## Core Features Implemented
- **Environment snapshot** (`snapshot.rs`, §6-§15): OS layer, architecture,
  kernel, Android version (`getprop`), Termux presence/version/prefix,
  root availability (uid-based, informational — `su`/`sudo` are never
  executed), user/home/PATH, CPU (arch, cores, optional model), memory
  (`/proc/meminfo`), storage (free bytes on the CIPHERX-home filesystem via
  `df -k`), network (one controlled 2 s connectivity check), the allowlisted
  dependency table (git/python/java/go/rust/adb/perl/node/php/ruby/pkg/apt),
  and the hardware framework (known IDs, conservatively `unknown`). Unknown
  values are `null`/`unknown` — never fabricated. The snapshot extends the
  Phase 1 environment detector; nothing was duplicated (§4).
- **Rule engine** (`engine.rs`, §36): eight generic rules — license, OS,
  Termux support, architecture, root, hardware, dependencies, network — that
  never branch on tool IDs. All rules run; every reason is collected (§24);
  the primary status follows the documented priority (§25). `unknown` Termux
  support and undeclared architectures are decided conservatively (never
  READY, §20). Conditional root is informational, reported through
  `required_root` with the registry-documented condition.
- **Version comparator** (`version.rs`, §14): semantic, version-aware
  comparison (`3.10 > 3.9`), fully tested and ready for a future schema
  revision that declares `minimum_version`; schema v1 declares none, so no
  version probes run today.
- **Batch evaluation** (§30-§31, §45): one snapshot per invocation; tools
  evaluated many times over it, sorted by ID.
- **CLI** (§27-§29): `cipherx compatibility <tool|all> [--category <id>]` with
  the §27/§28 human report (environment, requirements, reasons, safe
  recommendation) and §29 JSON (Phase 2 envelope, no colors, no progress
  text). Exit `0` for any evaluated status; `4` unknown tool; `2` malformed ID.
- **Install-path upgrade**: `cipherx install` now gates on the real engine —
  only `READY` tools reach the (still phase-gated) installer; non-READY
  yields `COMPATIBILITY_ERROR` (exit 6) with the full reason list.
- **Doctor integration** (§34): `environment-detector`, `registry-loader`,
  and `compatibility-engine` checks (Compatibility category); optional
  `doctor --tools` evaluates every tool (off by default to keep doctor cheap).
- **Status integration** (§35): live `Compatibility` summary line and JSON
  `compatibility` object with per-status counts, computed from the real
  registry + snapshot.
- **Fingerprint groundwork** (§32-§33): no persistent cache exists (nothing
  can go stale); the snapshot is designed to carry a deterministic,
  non-cryptographic fingerprint for a future cache keyed on environment
  identity. No secrets are involved.

## Files
- `crates/compatibility/src/` — `snapshot.rs`, `engine.rs`, `version.rs`,
  `lib.rs` (rewritten from the Phase 1 stub; the old `Unknown` checker was
  replaced by the real engine).
- `crates/cli/src/` — new `commands/compatibility.rs`; updates to `cli.rs`,
  `main.rs`, `install.rs`, `doctor.rs`, `status.rs`.
- `docs/` — `COMPATIBILITY-SPEC.md`, `COMPATIBILITY-RULES.md`,
  `COMPATIBILITY-STATUSES.md`, `ENVIRONMENT-DETECTION.md`,
  `ANDROID-TERMUX-COMPATIBILITY.md`, this file, and the test report.

## Safety posture
- No installation, dependency installation, patch download, or compilation
  (§46).
- No automatic root, no `su`/`sudo`, no SELinux/boot/protected-partition
  changes (§39).
- No arbitrary external scanning; offline evaluation works (§47).
- `READY` is documented as *technical compatibility*, never authorization
  (§40).
- No arbitrary code execution from registry metadata; the dependency allowlist
  is compiled in (§13, §37). Tool-specific exceptions remain a declarative/
  reviewed-adapter concern for the future.

## Deferred
- Persistent compatibility cache keyed on the environment fingerprint (§32).
- Real hardware detectors (SDR/USB/Bluetooth) — framework ships, detectors
  need device integration (§15).
- `minimum_version` adoption in the registry schema (the comparator is ready).
- Typed, reviewed compatibility adapters for tools that need custom logic
  (§37).
