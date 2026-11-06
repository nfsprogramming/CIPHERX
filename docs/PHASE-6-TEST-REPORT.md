# CIPHERX PHASE 6 TEST REPORT

## Summary
- **Total tests**: 243 passed, 0 failed (`cargo test --workspace`)
- **New in Phase 6**: 11 launcher unit tests + 22 launcher integration
  tests + 5 CLI integration tests + 1 storage roundtrip test
- **Formatting**: `cargo fmt --all -- --check` — PASS
- **Clippy**: `cargo clippy --workspace --all-targets --all-features` —
  zero warnings
- **Regression**: Phase 1–5 suites all green; Phase 5 installation engine
  untouched apart from consuming its records

## Test strategy (§56)
Process management is exercised against `cipherx-test-tool`, a harmless
controlled fixture (`--success`, `--fail`, `--exit-code`, `--sleep`,
`--stdout`, `--stderr`, `--print-args`, `--print-env`, `--print-cwd`,
`--path`, `--exit-if-arg-equals`, `--exit-if-env`). Storage, trusted
prefixes, and hostile binaries live in `tempfile::tempdir()` sandboxes. No
real security tool is ever required.

## Coverage by requirement

### Lifecycle (§57)
| Test | Verifies |
|---|---|
| `full_lifecycle_success_records_history` | end-to-end success + one `SUCCESS` history row with execution id, exit code, canonical path |
| `each_execution_gets_a_unique_execution_id` | execution ownership (§47) |
| `child_exit_code_one/42/255_is_preserved` | §63 exit-code preservation 0/1/42/255 |
| `stdout_and_stderr_stream_without_deadlock` | §62/§65 both streams drained concurrently |
| `plan_resolves_canonical_recorded_binary` | §7 canonical resolution |

### Installed-state gate (§6, §31)
`plan_refuses_uninstalled_tool`, `plan_refuses_invalid_state`,
`plan_refuses_unverified_record` — exact states, no side effects.

### Argument security (§59)
| Test | Verifies |
|---|---|
| `shell_metacharacters_pass_through_as_literal_data` | `$(touch …)` arrives as ONE literal argument; sentinel file never created |
| `every_shell_metacharacter_class_passes_through` | `; \| & $() \` ` quotes newlines `$PATH` — all inert |
| `run_rejects_shell_metacharacters` (CLI) | hostile tool IDs rejected with exit 2 before any spawn |
| `run_arguments_after_tool_are_not_cipherx_flags` | §4 passthrough boundary |

### PATH security (§60)
`path_hijack_is_prevented` (Unix) — a hostile same-named executable placed
earlier in `PATH` exits 9; the recorded installation runs and exits 7.
The canonical-path unit tests cover the resolution rule cross-platform.

### Installation integrity (§33–§36, §61)
`removed_binary_is_corruption_and_never_executed` (§34: external
`pkg remove` detected), `architecture_deviation_is_a_mismatch`,
`checksum_deviation_is_a_mismatch` — none execute anything.

### Timeout & signals (§28, §58)
`timeout_terminates_long_running_child_and_records` — 60 s child killed at
300 ms, `TIMED_OUT` row recorded. `ctrl_c_is_forwarded_to_the_child_and_recorded`
(Unix) — real `SIGINT` delivered to CIPHERX; forwarded to the child's
process group; `INTERRUPTED` row with signal 2.

### Environment & dry-run (§11, §42)
`extra_env_vars_are_applied_and_protected_vars_are_never_overridden` —
sentinel var applied; `HOME` override silently refused.
`dry_run_plans_are_never_executed` — engine refuses, no history row.

### History (§64)
`launch_failure_is_recorded` (`LAUNCH_FAILED`), `test_execution_history_roundtrip`
(storage), `inspect_*` — `cipherx which` never executes the tool.

### CLI integration (Phase 2 contract)
5 new `assert_cmd` tests: timeout parse/reject (`not-a-duration`/`0` → 2,
`10m` → NOT_INSTALLED 8), dry-run human output, `which` JSON (`installed:
false`, `state: NOT_INSTALLED`, exit 0), `which` unknown tool (exit 4),
plus the updated `run_registered_tool_fails_if_not_installed` (exit 8,
category `LAUNCH_ERROR`, state `NOT_INSTALLED`).

## Manual E2E verification (Windows x86_64 debug binary)

| Command | Expected | Observed |
|---|---|---|
| `cipherx which nmap` | Installed: No / Executable: - | ✓ |
| `cipherx run nmap --version` | §54 NOT_INSTALLED block, exit 8 | ✓ |
| `cipherx --json run --timeout 10m nmap` | envelope with `state` field, exit 8 | ✓ |

## Termux ARM64 real-device test (§66): NOT TESTED
Requires a physical ARM64 Android/Termux device; no CI Android environment
exists. The checklist in `docs/TERMUX-EXECUTION.md` documents the exact
steps. Not claimed as passing.

## Known gaps
- Unix-only tests (`path_hijack_is_prevented`,
  `ctrl_c_is_forwarded_to_the_child_and_recorded`) compile out on Windows;
  Windows Ctrl+C behavior relies on console semantics and is documented.
- Terminal rendering fidelity of streaming output verified manually.
