# Android / Termux Compatibility

How CIPHERX treats the Android and Termux layers, and what desktop-Linux
assumptions are explicitly rejected (Phase 4 §7, §19, §38-§40).

## Two layers, checked separately

```text
Android (OS layer)        ← platform.android
Termux (environment layer) ← platform.termux + snapshot.termux
```

Termux implies Android; Android does not imply Termux. The engine evaluates
`platform.android` against the OS layer and `platform.termux` against the
environment layer. A tool that is "Linux-compatible" is **not** automatically
"Android/Termux-compatible" (§19, §38).

## Android limitations the design accounts for (§38)

- Restricted kernel interfaces and missing Linux capabilities (raw sockets,
  monitor mode) — many low-level security tools degrade here.
- SELinux restrictions and filesystem permissions.
- The Termux sandbox: no access to other apps' data; limited USB permissions.
- Background execution limits.

These are why the OS rule never maps `linux: true` onto an Android device,
and why `platform.termux` is a distinct, honest declaration (`native`,
`patched`, `source-build`, `limited`, `unsupported`).

## Rootless by default (§17, §39)

CIPHERX is **no-root-by-default**. Compatibility evaluation never requests
root, invokes `su`/`sudo`, modifies boot state, bypasses Android security,
alters SELinux policy, or touches protected partitions. Root handling:

- `root: no` — normal path.
- `root: conditional` — informational; the documented condition is shown to
  the user (e.g. *nmap: raw-packet scan types require root*).
- `root: yes` — without usable root the tool is `ROOT_REQUIRED`. The output
  never suggests bypassing Android security controls.

## Security tools are not authorized by compatibility (§40)

`READY` means:

> The tool's declared technical requirements appear compatible with this
> environment.

It does **not** mean the tool is authorized for use against arbitrary
targets. Authorization, lab-only targeting, and safe defaults remain the
responsibility of the user and later platform phases; the `security`
metadata (`requires_target`, `safe_default`) and `usage.mode` (`lab`,
`awareness-simulation`, `defensive`) exist to inform those layers.

## Validation on real hardware

Physical ARM64 Termux validation had not been performed at the time of this
phase's completion (no device in the build environment). The test matrix
covers `Android + Termux + aarch64` through mocked snapshots, and the
detection code paths (`$PREFIX`, `$TERMUX_VERSION`, `getprop`,
`/proc/meminfo`) are written for Termux specifically. Per §50, no
physical-device claims are made until that test actually runs.
