//! Phase 5 installer pipeline tests (§67-§69).
//!
//! All process execution is mocked (§67: CI must never install real
//! packages); the Termux prefix, base directory, and SQLite database are real
//! temp dirs, so the pipeline, transaction, locks, and state recording run
//! for real.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use cipherx_compatibility::{
    known_hardware_states, CompatibilityEngine, CompatibilityStatus, DependencyInfo,
    EnvironmentSnapshot, NetworkState, OsKind, RootAvailability, TermuxInfo,
};
use cipherx_installer::{
    fake_output, FakeRunner, InstallEngine, InstallError, InstallEvent, InstallOptions,
};
use cipherx_registry::{ToolId, ToolRegistry};
use cipherx_storage::SqliteStorage;
use std::collections::BTreeMap;

fn registry() -> cipherx_registry::InMemoryRegistry {
    let mut registry = cipherx_registry::InMemoryRegistry::new();
    registry.load().unwrap();
    registry
}

fn definition(
    registry: &cipherx_registry::InMemoryRegistry,
    id: &str,
) -> cipherx_registry::ToolDefinition {
    registry
        .get_definition(&ToolId::from_validated(id).unwrap())
        .unwrap()
        .clone()
}

/// Android/Termux/aarch64 snapshot with the given prefix and dependencies.
fn termux_snapshot(prefix: &std::path::Path, java_installed: bool) -> EnvironmentSnapshot {
    let mut snapshot = EnvironmentSnapshot {
        operating_system: OsKind::Android,
        architecture: cipherx_compatibility::Arch::Aarch64,
        kernel: Some("5.15".to_string()),
        android_version: Some("14".to_string()),
        termux: TermuxInfo {
            present: true,
            version: Some("0.118".to_string()),
            prefix: Some(prefix.display().to_string()),
        },
        root_available: RootAvailability::Unavailable,
        user: Some("u".to_string()),
        home_directory: None,
        path_configured: true,
        cpu: Default::default(),
        memory: None,
        storage: None,
        network: NetworkState::Available,
        dependencies: BTreeMap::new(),
        hardware: known_hardware_states(),
    };
    for name in cipherx_compatibility::dependency_allowlist() {
        snapshot.dependencies.insert(
            name.to_string(),
            DependencyInfo {
                installed: *name != "java" || java_installed,
                version: None,
                path: None,
            },
        );
    }
    snapshot
}

fn windows_snapshot() -> EnvironmentSnapshot {
    let mut snapshot = EnvironmentSnapshot {
        operating_system: OsKind::Windows,
        architecture: cipherx_compatibility::Arch::X86_64,
        kernel: None,
        android_version: None,
        termux: TermuxInfo::default(),
        root_available: RootAvailability::Unavailable,
        user: None,
        home_directory: None,
        path_configured: true,
        cpu: Default::default(),
        memory: None,
        storage: None,
        network: NetworkState::Available,
        dependencies: BTreeMap::new(),
        hardware: known_hardware_states(),
    };
    for name in cipherx_compatibility::dependency_allowlist() {
        snapshot.dependencies.insert(
            name.to_string(),
            DependencyInfo {
                installed: true,
                version: None,
                path: None,
            },
        );
    }
    snapshot
}

/// End-to-end success: plan → gates → pkg (mocked) → verification → SQLite.
#[test]
fn full_pipeline_success_with_fake_package_manager() {
    let base = tempfile::tempdir().unwrap();
    let prefix_dir = tempfile::tempdir().unwrap();
    let prefix = prefix_dir.path().to_path_buf();

    // Fake Termux environment: pkg exists; the binary appears when pkg runs.
    std::fs::create_dir_all(prefix.join("bin")).unwrap();
    std::fs::write(prefix.join("bin").join("pkg"), b"script").unwrap();
    let nmap_target = prefix.join("bin").join("nmap");
    std::fs::write(&nmap_target, b"binary").unwrap();
    let ndiff_target = prefix.join("bin").join("ndiff");
    std::fs::write(&ndiff_target, b"binary").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&nmap_target, std::fs::Permissions::from_mode(0o755)).unwrap();
        std::fs::set_permissions(&ndiff_target, std::fs::Permissions::from_mode(0o755)).unwrap();
    }

    let runner = FakeRunner::default();
    runner.respond_to("pkg", fake_output(0, "Reading package lists... Done", ""));
    runner.respond_to("nmap", fake_output(0, "Nmap version 7.94", ""));

    let reg = registry();
    let definition = definition(&reg, "nmap");
    let snapshot = termux_snapshot(&prefix, true);
    let compatibility = CompatibilityEngine.evaluate(&snapshot, &definition);
    assert_eq!(compatibility.status, CompatibilityStatus::Ready);

    let storage = SqliteStorage::open(&base.path().join("cipherx.db")).unwrap();
    let engine = InstallEngine {
        runner: &runner,
        base: base.path(),
        registry_version: "0.3.0",
        storage: Some(&storage),
        clock: || 1_700_000_000,
    };

    let mut events = Vec::new();
    let outcome = engine
        .install(
            &definition,
            &compatibility,
            &snapshot,
            &InstallOptions::default(),
            &mut |event| events.push(event),
        )
        .unwrap();

    assert_eq!(outcome.status, "success");
    assert!(outcome.verified);
    assert_eq!(outcome.method, "termux-package");
    assert_eq!(outcome.binary.as_deref(), Some("nmap"));
    assert_eq!(outcome.version.as_deref(), Some("Nmap version 7.94"));
    assert_eq!(outcome.installation_id, "install_nmap_1700000000");

    // The package manager ran with a clean argv (§58): program + args, no shell.
    let invocations = runner.invocations.lock().expect("mutex").clone();
    assert!(invocations
        .iter()
        .any(|(program, args)| program.ends_with("pkg")
            && args == &vec!["install".to_string(), "-y".to_string(), "nmap".to_string()]));

    // Verification executed the prefix-qualified binary (§50), not a PATH hit.
    assert!(invocations.iter().any(
        |(program, args)| program == &prefix.join("bin").join("nmap")
            && args == &vec!["--version".to_string()]
    ));

    // Installed state committed (§33) with provenance (§32); history recorded.
    assert_eq!(storage.count_installed().unwrap(), 1);
    let installed = storage.get_installed("nmap").unwrap().unwrap();
    assert_eq!(installed.status, "verified");
    assert_eq!(installed.registry_version.as_deref(), Some("0.3.0"));
    assert_eq!(installed.version.as_deref(), Some("Nmap version 7.94"));
    assert!(installed.verified_at.is_some());

    // Stage pass marks were emitted for the CLI (§36).
    assert!(events.iter().any(
        |event| matches!(event, InstallEvent::StagePass { label } if label == "Verification")
    ));
}

/// Incompatible tools are blocked with no package-manager invocation (§9, §76).
#[test]
fn incompatible_tool_is_blocked_without_touching_the_system() {
    let base = tempfile::tempdir().unwrap();
    let runner = FakeRunner::default();

    let reg = registry();
    let definition = definition(&reg, "lynis"); // linux/android only
    let snapshot = windows_snapshot();
    let compatibility = CompatibilityEngine.evaluate(&snapshot, &definition);
    assert_eq!(compatibility.status, CompatibilityStatus::Unsupported);

    let storage = SqliteStorage::open(&base.path().join("cipherx.db")).unwrap();
    let engine = InstallEngine {
        runner: &runner,
        base: base.path(),
        registry_version: "0.3.0",
        storage: Some(&storage),
        clock: || 1_700_000_000,
    };
    let error = engine
        .install(
            &definition,
            &compatibility,
            &snapshot,
            &InstallOptions::default(),
            &mut |_| {},
        )
        .unwrap_err();

    match error {
        InstallError::Blocked(blocked) => {
            assert_eq!(blocked.code, "COMPATIBILITY_BLOCKED");
            assert!(!blocked.reasons.is_empty());
        }
        other => panic!("expected a block, got {other:?}"),
    }
    assert!(runner.invocations.lock().expect("mutex").is_empty());
    assert_eq!(storage.count_installed().unwrap(), 0);
}

/// Dry run resolves everything and changes nothing (§7).
#[test]
fn dry_run_resolves_but_never_modifies() {
    let base = tempfile::tempdir().unwrap();
    let prefix_dir = tempfile::tempdir().unwrap();
    let prefix = prefix_dir.path().to_path_buf();
    std::fs::create_dir_all(prefix.join("bin")).unwrap();
    std::fs::write(prefix.join("bin").join("pkg"), b"script").unwrap();

    let runner = FakeRunner::default();
    let reg = registry();
    let definition = definition(&reg, "nmap");
    let snapshot = termux_snapshot(&prefix, true);
    let compatibility = CompatibilityEngine.evaluate(&snapshot, &definition);

    let engine = InstallEngine {
        runner: &runner,
        base: base.path(),
        registry_version: "0.3.0",
        storage: None, // dry run touches no storage
        clock: || 1_700_000_000,
    };
    let outcome = engine
        .install(
            &definition,
            &compatibility,
            &snapshot,
            &InstallOptions {
                dry_run: true,
                assume_yes: false,
            },
            &mut |_| {},
        )
        .unwrap();

    assert_eq!(outcome.status, "dry-run");
    assert!(!outcome.verified);
    assert_eq!(outcome.plan.package.as_deref(), Some("nmap"));
    assert!(!outcome.plan.actions.is_empty());
    // No package manager invocation, no database, no lock leftovers (§7).
    assert!(runner.invocations.lock().expect("mutex").is_empty());
    assert!(!base.path().join("cipherx.db").exists());
    assert!(!base.path().join("locks").exists());
}

/// Missing runtime dependencies block the installation (§14, §23).
#[test]
fn missing_dependencies_block_installation() {
    let base = tempfile::tempdir().unwrap();
    let runner = FakeRunner::default();
    let reg = registry();
    let definition = definition(&reg, "jadx"); // requires java
    let prefix = std::path::Path::new("/data/data/com.termux/files/usr");
    let snapshot = termux_snapshot(prefix, false); // java NOT installed
    let compatibility = CompatibilityEngine.evaluate(&snapshot, &definition);

    let storage = SqliteStorage::open(&base.path().join("cipherx.db")).unwrap();
    let engine = InstallEngine {
        runner: &runner,
        base: base.path(),
        registry_version: "0.3.0",
        storage: Some(&storage),
        clock: || 1_700_000_000,
    };
    let error = engine
        .install(
            &definition,
            &compatibility,
            &snapshot,
            &InstallOptions::default(),
            &mut |_| {},
        )
        .unwrap_err();
    match error {
        InstallError::Blocked(blocked) => {
            assert_eq!(blocked.code, "MISSING_DEPENDENCIES");
            assert!(blocked.message.contains("java"));
        }
        other => panic!("expected a dependency block, got {other:?}"),
    }
}

/// Failed verification never commits installed state (§17, §52).
#[test]
fn failed_verification_does_not_record_installation() {
    let base = tempfile::tempdir().unwrap();
    let prefix_dir = tempfile::tempdir().unwrap();
    let prefix = prefix_dir.path().to_path_buf();
    std::fs::create_dir_all(prefix.join("bin")).unwrap();
    // pkg exists but the tool binary never appears.
    std::fs::write(prefix.join("bin").join("pkg"), b"script").unwrap();

    let runner = FakeRunner::default();
    runner.respond_to("pkg", fake_output(0, "ok", ""));

    let reg = registry();
    let definition = definition(&reg, "nmap");
    let snapshot = termux_snapshot(&prefix, true);
    let compatibility = CompatibilityEngine.evaluate(&snapshot, &definition);

    let storage = SqliteStorage::open(&base.path().join("cipherx.db")).unwrap();
    let engine = InstallEngine {
        runner: &runner,
        base: base.path(),
        registry_version: "0.3.0",
        storage: Some(&storage),
        clock: || 1_700_000_000,
    };
    let error = engine
        .install(
            &definition,
            &compatibility,
            &snapshot,
            &InstallOptions::default(),
            &mut |_| {},
        )
        .unwrap_err();
    match error {
        InstallError::Failed(failed) => {
            assert_eq!(failed.code, "VERIFICATION_FAILED");
            assert!(failed.message.contains("verification"));
        }
        other => panic!("expected verification failure, got {other:?}"),
    }
    assert_eq!(storage.count_installed().unwrap(), 0);
}

/// Already-installed tools are not reinstalled (§43).
#[test]
fn already_installed_tool_is_not_reinstalled() {
    let base = tempfile::tempdir().unwrap();
    let prefix_dir = tempfile::tempdir().unwrap();
    let prefix = prefix_dir.path().to_path_buf();
    std::fs::create_dir_all(prefix.join("bin")).unwrap();
    std::fs::write(prefix.join("bin").join("pkg"), b"script").unwrap();

    let runner = FakeRunner::default();
    let reg = registry();
    let definition = definition(&reg, "nmap");
    let snapshot = termux_snapshot(&prefix, true);
    let compatibility = CompatibilityEngine.evaluate(&snapshot, &definition);

    let storage = SqliteStorage::open(&base.path().join("cipherx.db")).unwrap();
    // Seed a verified installation.
    storage
        .record_installed(&cipherx_storage::InstalledTool {
            tool_id: "nmap".to_string(),
            version: Some("7.94".to_string()),
            source: Some("termux-packages".to_string()),
            method: "termux-package".to_string(),
            binary: Some("nmap".to_string()),
            architecture: Some("aarch64".to_string()),
            installed_at: 1_699_999_000,
            verified_at: Some(1_699_999_005),
            status: "verified".to_string(),
            registry_version: Some("0.3.0".to_string()),
            checksum: None,
        })
        .unwrap();

    let engine = InstallEngine {
        runner: &runner,
        base: base.path(),
        registry_version: "0.3.0",
        storage: Some(&storage),
        clock: || 1_700_000_000,
    };
    let outcome = engine
        .install(
            &definition,
            &compatibility,
            &snapshot,
            &InstallOptions::default(),
            &mut |_| {},
        )
        .unwrap();

    assert_eq!(outcome.status, "already-installed");
    assert_eq!(outcome.version.as_deref(), Some("7.94"));
    // The package manager was not invoked again (§43).
    assert!(runner.invocations.lock().expect("mutex").is_empty());
}

/// Unimplemented methods refuse truthfully (§5).
#[test]
fn unimplemented_method_refuses() {
    let base = tempfile::tempdir().unwrap();
    let runner = FakeRunner::default();
    let reg = registry();
    // All 12 registry tools use termux-package; synthesize an official-release
    // entry to exercise the truthful refusal path.
    let mut definition = definition(&reg, "nmap");
    definition.installation.method = cipherx_registry::InstallMethod::OfficialRelease;

    let snapshot = windows_snapshot();
    let compatibility = CompatibilityEngine.evaluate(&snapshot, &definition);
    assert_eq!(compatibility.status, CompatibilityStatus::Ready);

    let storage = SqliteStorage::open(&base.path().join("cipherx.db")).unwrap();
    let engine = InstallEngine {
        runner: &runner,
        base: base.path(),
        registry_version: "0.3.0",
        storage: Some(&storage),
        clock: || 1_700_000_000,
    };
    let error = engine
        .install(
            &definition,
            &compatibility,
            &snapshot,
            &InstallOptions::default(),
            &mut |_| {},
        )
        .unwrap_err();
    match error {
        InstallError::Failed(failed) => {
            assert!(failed
                .message
                .contains("INSTALLATION_METHOD_NOT_IMPLEMENTED"));
        }
        other => panic!("expected method-not-implemented, got {other:?}"),
    }
}
