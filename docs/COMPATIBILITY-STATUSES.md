# Compatibility Statuses

Reference for the seven compatibility states, their meaning, and how they are
produced (Phase 4 §2, §17-§26).

## The states

| Status | Meaning | Produced by |
|--------|---------|-------------|
| `READY` | Declared technical requirements appear satisfied by this environment | all rules pass |
| `LIMITED` | Usable, but something is missing or undeclared: missing runtime dependency, limited Termux support, undeclared architectures, network unavailable | dependency/termux/architecture/network rules |
| `PATCH_REQUIRED` | Needs a Termux-compatible patch or source build before it can work | `termux: patched` / `termux: source-build` |
| `ROOT_REQUIRED` | Requires privileged access that is unavailable in this environment | `root: yes` + no usable root |
| `HARDWARE_REQUIRED` | Declared hardware is not detected | hardware rule (unknown counts as missing) |
| `UNSUPPORTED` | The platform/OS combination is not declared, or the tool is declared unsupported here | OS rule, architecture mismatch, `termux: unsupported` |
| `LICENSE_REVIEW_REQUIRED` | Licensing is declared unknown and blocks use until reviewed | missing `license.spdx` (§22) |

No additional states were introduced in Phase 4.

## Priority (§25)

When several rules fail, one primary status is reported and **all** reasons
are preserved:

```text
LICENSE_REVIEW_REQUIRED  (highest)
UNSUPPORTED
ROOT_REQUIRED
HARDWARE_REQUIRED
PATCH_REQUIRED
LIMITED
READY                    (lowest — only when nothing failed)
```

Same environment + same registry metadata = same result (§43, tested).

## What READY does and does not mean (§40)

`READY` means the tool's *declared technical requirements* appear compatible
with this environment. It does not authorize use against any target, does not
promise installability (the installer arrives in a later phase), and does not
assert license clearance beyond the registry's SPDX declaration.

## Output contract

Human (§27):

```text
Nmap
────────────────────────────

Compatibility: READY

Environment
  OS            Windows
  Environment   non-Termux
  Architecture  x86_64
  Root          No

Requirements
  Root          Conditional
  Hardware      None
  Dependencies  None

Result: Ready for this environment.
```

Failures list every reason (§28); recommendations never suggest bypassing
security controls. JSON (§29) uses the Phase 2 envelope with the full
structured result — no ANSI colors, no progress text.

## Exit codes

Compatibility evaluation is informational: `cipherx compatibility` exits `0`
for any evaluated status (including non-READY). Unknown tools exit `4`;
malformed IDs exit `2` — see `docs/EXIT-CODES.md`.
