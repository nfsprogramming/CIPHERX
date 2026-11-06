# CIPHERX Phase 1 Architecture Decisions

## 1. Workspace & Crate Naming
**Decision**: Use `cipherx-*` prefix for all crates (`cipherx-core`, `cipherx-cli`, etc.)
**Reasoning**: Consistent product branding, clear crate identity, avoids conflicts with generic names.
All crates inherit `version.workspace = true` for single source of truth.

## 2. Directories Crate for Path Resolution
**Decision**: Use `directories` crate (v5) via `UserDirs::home_dir()` for home directory.
**Reasoning**: Cross-platform, no `dirs` crate needed, integrates with XDG on Linux, 
`LOCALAPPDATA` on Windows, respects `HOME` env. Avoids hardcoded `~/.cipherx` resolution bugs.

## 3. Clap Derive API
**Decision**: Use `clap` derive macros (`#[derive(Parser)]`, `#[derive(Subcommand)]`).
**Reasoning**: Type-safe, readable, scales to 12+ commands, single version source via `#[command(version)]`.
Builder pattern would be verbose and less maintainable.

## 4. Tracing over Log Crate
**Decision**: Use `tracing` + `tracing-subscriber` (not `log`/`env_logger`).
**Reasoning**: Structured spans/fields enable future diagnostics DB integration; `EnvFilter` for 
runtime level control; `with_writer(stderr)` keeps stdout clean for CLI output.

## 5. Error Model: Structured with Category + Remediation
**Decision**: `thiserror` enum with named fields, `ErrorCategory` enum, `machine_category()`, `remediation()`.
**Reasoning**: Matches spec: `ERROR [CATEGORY]\n\nMessage\n\nTry:\n    hint`. 
Categories are machine-readable; remediation guides users; `#[source]` preserves cause chain.
No `unwrap`/`expect`/`panic!` in production paths.

## 6. Configuration: Forward-Compatible TOML
**Decision**: Serde deserialize without `deny_unknown_fields`; validation only for known critical fields.
**Reasoning**: "Support future settings without breaking existing configurations" — unknown keys ignored.
Malformed TOML or type mismatches produce useful errors with location.

## 7. Environment Detection: Provider Trait for Testability
**Decision**: `EnvironmentProvider` trait + `SystemEnvironmentProvider`; `Environment::detect()` as convenience.
**Reasoning**: Enables DI in tests (inject `TestEnvironmentProvider`), avoids global env mutation in parallel tests.
Real detection reads `PREFIX`, `PATH`, `/proc/self`, tool availability via `find_executable_in`.

## 8. Paths: Safe Executable Discovery
**Decision**: `find_executable_in(dirs, name)` pure function; no shell invocation; Windows `.exe/.bat/.cmd`.
**Reasoning**: Avoids shell injection; distinguishes not-found from permission errors (future); 
testable with temp directories; no `std::process::Command` in resolution.

## 9. Storage: SQLite with Migration Framework
**Decision**: `rusqlite` (bundled), `PRAGMA user_version` for schema version, transactional migrations.
**Reasoning**: Zero-config embedded DB; migrations over destructive recreate; baseline v1 creates `meta` table
for future key/value needs; `probe_database` for read-only status checks.

## 10. Contract Traits for Future Phases
**Decision**: Each future-phase crate defines its trait + `UnimplementedX` stub returning 
"Not implemented in this phase." errors.
**Reasoning**: Prevents tight coupling; establishes stable interfaces per spec Section 24:
`ToolRegistry`, `ToolInstaller`, `ToolLauncher`, `ToolUpdater`, `CompatibilityChecker`,
`DoctorCheck`, `Storage`, `LabManager`, `ReportGenerator`, `AiAssistant`.

## 11. CI: Modern Actions, Matrix, No Fake Android
**Decision**: `actions/checkout@v4`, `dtolnay/rust-toolchain@stable`, `Swatinem/rust-cache@v2`,
matrix over ubuntu/windows/macos. No Android target in CI.
**Reasoning**: Reliable caching, components for fmt/clippy, honest about Termux testing requiring
physical device (spec Section 21/26).

## 12. Security: No-Root-By-Default, No Shell Execution
**Decision**: Never `std::process::Command::new("sh")`; no root escalation; no secret logging.
**Reasoning**: Spec Section 17; mobile-first threat model; `find_executable_in` avoids PATH shell
expansion; tracing fields exclude secrets.

## 13. Version Single Source of Truth
**Decision**: `workspace.package.version = "0.1.0"` + `#[command(version)]` in CLI + 
`pub const VERSION = env!("CARGO_PKG_VERSION")` in core.
**Reasoning**: Single definition; `cipherx --version`, `cipherx version`, programmatic access all consistent.
Registry/tool versions remain separate concepts (Phase 2).

## 14. Doctor: Trait-Based Extensible Checks
**Decision**: `DoctorCheck` trait with id/label/category/status; render groups by category.
**Reasoning**: New checks added without modifying renderer; testable with injected context;
exit code reflects failures; output matches spec format (✓/!/✗/-).

## 15. Placeholder Commands: Explicit Exit Code 1
**Decision**: Unimplemented subcommands print message and return `ExitCode::FAILURE` (1).
**Reasoning**: Clear signal to scripts; distinguishes from clap errors (exit 2); matches spec.
No fake output or simulated success.

## 16. Development Profile & Release Profile
**Decision**: Workspace profiles: dev `opt-level=0`, release `opt-level=3, lto=thin, strip, panic=abort`.
**Reasoning**: Fast dev iteration; small fast release binary for mobile/Termux.

## 17. Lints: Deny Unwrap/Expect/Panic in Production
**Decision**: `clippy::unwrap_used = "deny"`, `expect_used = "deny"`, `panic = "deny"` in workspace.
Test modules `#![allow(...)]` for pragmatic testing.
**Reasoning**: Enforces structured error handling; catches accidental panics early.

## 18. Dependency Footprint
**Decision**: Only approved stack in `workspace.dependencies`; unused deps (reqwest, ratatui, crossterm)
declared but not compiled until used.
**Reasoning**: Spec: "Keep initial dependency footprint small"; future phases enable as needed.

## 19. Root Directory Structure
**Decision**: Created `registry/`, `integrations/`, `patches/`, `scripts/`, `tests/`, 
`licenses/`, `third-party-notices/` with `.gitkeep`.
**Reasoning**: Matches Phase 0 approved structure; `scripts/` holds scaffold generators;
empty dirs reserved for Phase 2+ content.

## 20. Scaffold Scripts Moved
**Decision**: Moved `scaffold.py`, `generate_docs.py` → `scripts/`.
**Reasoning**: Clean root; preserves history; aligns with approved `scripts/` directory.

## Deferred Decisions (Phase 2+)
- Registry data format (YAML vs TOML vs JSON) and source hierarchy
- Tool installation methods (pkg, source, binary, script)
- Compatibility rule DSL
- Lab execution sandbox
- Report templates
- AI backend integration
- TUI (ratatui) interactive mode