# Environment Detection

What the Phase 4 environment snapshot detects, how, and what stays unknown
(Phase 4 §6-§15). The snapshot extends the Phase 1 detector
(`cipherx_core::env::Environment`) — it does not replace it.

## Snapshot fields

| Field | Detection | When unknown |
|-------|-----------|--------------|
| `operating_system` | `std::env::consts::OS`; Termux presence upgrades a `linux` report to Android (Termux only runs on Android — evidence, not assumption) | `unknown` |
| `architecture` | `std::env::consts::ARCH` mapped to `aarch64`/`armv7`/`x86_64`/`x86` | `unknown` |
| `kernel` | `/proc/sys/kernel/osrelease` (Android/Linux) | `null` elsewhere |
| `android_version` | `getprop ro.build.version.release` — a controlled, read-only platform tool, Android only | `null` |
| `termux` | `$PREFIX` containing `com.termux`, `$TERMUX_VERSION`, prefix path | `present: false` / `null` version |
| `root_available` | current process uid (§8) — informational only | `unknown` |
| `user`, `home_directory`, `path` | Phase 1 environment model | `null` |
| `cpu` | architecture, `available_parallelism()` core count; model name from `/proc/cpuinfo` when present (§9) | `null` fields |
| `memory` | `/proc/meminfo` `MemTotal`/`MemAvailable` in bytes (§10) | `null` — never fabricated |
| `storage` | free bytes on the CIPHERX-home filesystem via the platform `df -k` (read-only, filesystem-level, §11) | `null` |
| `network` | one controlled TCP connect to `1.1.1.1:80` with a 2 s timeout (§12) | `unavailable` on failure |
| `dependencies` | allowlisted executables resolved via the shared PATH lookup (§13) | `installed: false` |
| `hardware` | known-ID framework; all `unknown` in Phase 4 (§15) | `unknown` |

## Principles

- **Only detectable truth.** Anything the platform does not expose stays
  `unknown`/`null` — no fake values, no guesses (§6).
- **Android ≠ Termux.** They are separate layers and separate snapshot fields
  (§7). The OS rule in the engine keys off both.
- **No privilege escalation.** Root detection answers "am I root right now",
  never "can I become root", and never executes `su`/`sudo` (§8).
- **Cheap first.** Architecture matters more than CPU naming (§9); every probe
  is a small file read or a single bounded network check.
- **No arbitrary execution.** Dependency probes use a compiled-in allowlist
  (`git`, `python`, `java`, `go`, `rust`, `adb`, `perl`, `node`, `php`,
  `ruby`, `pkg`, `apt`); registry metadata cannot extend it (§13).
- **No external scanning.** The network check answers *is there basic access*,
  not *what can we reach* (§12).

## Fingerprint (§33)

`EnvironmentSnapshot` supports a deterministic, non-cryptographic fingerprint
(FNV-1a over OS, architecture, kernel, Android/Termux versions, root state,
and dependency states) intended as a cache key for a future compatibility
cache. It contains no secrets and no user identifiers.

## Version comparison (§14)

`compatibility::Version` implements semantic, version-aware comparison
(numeric segments numeric, missing segments zero, pre-release text ordering).
Schema v1 declares no `minimum_version` fields, so the comparator ships
tested but unused — no naive string comparison can ever sneak in later.
