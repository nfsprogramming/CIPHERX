# Compatibility Rules

The exact rules the engine evaluates, in order, and what each produces
(Phase 4 §17-§25). Rules are generic — they read registry requirements and
never branch on tool identity (§36).

## Rule order and effects

| # | Rule | Registry input | Snapshot input | On failure |
|---|------|----------------|----------------|------------|
| 1 | License | `license.spdx` missing | — | Reason `license`; candidate `LICENSE_REVIEW_REQUIRED` (§22) |
| 2 | Operating system | `platform.android/linux/windows` | `operating_system` | Reason `platform`; candidate `UNSUPPORTED` (§19, §38) |
| 3 | Termux support | `platform.termux` | `termux.present` | see mapping below (§20) — evaluated **only inside Termux** |
| 4 | Architecture | `platform.architecture` | `architecture` | mismatch → `UNSUPPORTED`; undeclared → `LIMITED` (§18) |
| 5 | Root | `requirements.root` | `root_available` | `root: yes` without root → `ROOT_REQUIRED` (§17) |
| 6 | Hardware | `requirements.hardware[]` | `hardware` map | not-available/unknown → `HARDWARE_REQUIRED` (§15, §16) |
| 7 | Dependencies | `dependencies.runtime/tools` | `dependencies` map | missing → `LIMITED` (§23) |
| 8 | Network | `requirements.network: true` | `network` | unavailable → `LIMITED` (§12) |

## Termux support mapping (§20)

| Registry value | Decision |
|----------------|----------|
| `native` | potentially READY |
| `patched` | `PATCH_REQUIRED` |
| `source-build` | `PATCH_REQUIRED` (needs a Termux source build; no native package path) |
| `limited` | `LIMITED` |
| `unsupported` | `UNSUPPORTED` |
| undeclared | `LIMITED` (conservative — never turned into READY) |

The Termux rule is skipped outside Termux: on Linux/Windows/macOS
development environments the OS/architecture/dependency rules decide.

## Root handling (§17, §39)

- `root: no` → never blocks.
- `root: yes` → blocks with `ROOT_REQUIRED` unless the snapshot reports root
  **available** for the current process.
- `root: conditional` → **informational**: the registry documents the
  condition (e.g. nmap raw-packet scans), so the tool is reported READY with
  `required_root: "conditional"` shown in output. CIPHERX never attempts to
  gain root; detection never executes `su`/`sudo`.

## Hardware handling (§15, §16)

The hardware framework knows the stable IDs (`rtl-sdr`, `hackrf`, `sdr`,
`bluetooth`, `wifi-monitor`, `usb`, `android-device-usb`, `external-storage`,
`camera`). Phase 4 reports `Unknown` for all of them — a package being
installed never implies hardware being present — and `Unknown` counts as
**not available**, so hardware-dependent tools are `HARDWARE_REQUIRED` until
a real detector ships. Detection never touches the hardware.

## Dependencies (§13, §14, §23)

Only the compiled-in allowlist is probed (`git`, `python`, `java`, `go`,
`rust`, `adb`, `perl`, `node`, `php`, `ruby`, `pkg`, `apt`) via the shared
PATH lookup — registry metadata cannot add probes. Missing runtime
dependencies yield `LIMITED` plus a reason naming the dependency. Tool-on-tool
dependencies require installed state from storage; with no installation
records yet they are conservatively reported as missing.

Version comparison is semantic and fully tested (`3.10 > 3.9`), ready for a
future schema version that declares `minimum_version`; schema v1 declares
none, so no version probe runs today.

## Multiple failures (§24)

All rules always run. Reasons are collected in rule order and preserved; the
primary status is chosen by priority, but no secondary reason is ever lost:

```json
{
  "status": "ROOT_REQUIRED",
  "reasons": [
    { "type": "root",     "message": "..." },
    { "type": "hardware", "message": "..." }
  ]
}
```

## Priority (§25)

`LICENSE_REVIEW_REQUIRED > UNSUPPORTED > ROOT_REQUIRED > HARDWARE_REQUIRED >
PATCH_REQUIRED > LIMITED > READY` (encoded in the enum's ordering and asserted
by tests).
