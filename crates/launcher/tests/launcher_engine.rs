//! Phase 6 launcher engine integration tests (§56–§65).
//!
//! Real process management is exercised against the harmless
//! `cipherx-test-tool` fixture — no security tool is ever needed. Storage is
//! sandboxed in temp directories; each test builds a fake "trusted prefix"
//! containing the fixture binary, records a verified installation, and drives
//! the engine end to end.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use cipherx_core::env::{
    Architecture, Environment, EnvironmentKind, EnvironmentProvider, ToolAvailability,
};
use cipherx_launcher::{
    engine::LauncherEngine, ExecutionId, ExecutionPlan, ExecutionStatus, ToolLauncher,
};
use cipherx_registry::ToolId;
use cipherx_storage::{ExecutionHistoryRow, InstalledTool, SqliteStorage, DATABASE_FILE_NAME};
use std::path::{Path, PathBuf};
#[cfg(unix)]
use std::sync::Mutex;
use tempfile::TempDir;

/// Environment provider returning a fixed snapshot with the test prefix.
struct FixedEnv(Environment);

impl EnvironmentProvider for FixedEnv {
    fn environment(&self) -> Environment {
        self.0.clone()
    }
}

fn host_arch_str() -> &'static str {
    if cfg!(target_arch = "aarch64") {
        "aarch64"
    } else if cfg!(target_arch = "x86_64") {
        "x86_64"
    } else {
        "other"
    }
}

/// One fully wired test environment: trusted prefix + fixture binary +
/// SQLite storage + engine. `tool_name` is the recorded binary name.
struct Rig {
    _root: TempDir,
    engine: LauncherEngine,
    db_path: PathBuf,
    installed_path: PathBuf,
    root_path: PathBuf,
}

fn setup(tool_name: &str) -> Rig {
    let root = TempDir::new().unwrap();
    let prefix = root.path().join("usr");
    let bin_dir = prefix.join("bin");
    std::fs::create_dir_all(&bin_dir).unwrap();

    let file_name = if cfg!(windows) {
        format!("{tool_name}.exe")
    } else {
        tool_name.to_string()
    };
    let installed_path = bin_dir.join(&file_name);
    std::fs::copy(env!("CARGO_BIN_EXE_cipherx-test-tool"), &installed_path).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&installed_path, std::fs::Permissions::from_mode(0o755)).unwrap();
    }

    let db_path = root.path().join(DATABASE_FILE_NAME);
    let storage = SqliteStorage::open(&db_path).unwrap();
    storage
        .record_installed(&InstalledTool {
            tool_id: tool_name.to_string(),
            version: Some("1.0.0 (fixture)".to_string()),
            source: Some("test-fixture".to_string()),
            method: "termux-package".to_string(),
            // The recorded binary is the on-disk name (platform-suffixed on
            // Windows), exactly what a real installation would record.
            binary: Some(file_name.clone()),
            architecture: Some(host_arch_str().to_string()),
            installed_at: 1_700_000_000,
            verified_at: Some(1_700_000_005),
            status: "verified".to_string(),
            registry_version: Some("0.3.0".to_string()),
            checksum: None,
        })
        .unwrap();

    let environment = Environment {
        os: "linux",
        architecture: if host_arch_str() == "aarch64" {
            Architecture::Aarch64
        } else {
            Architecture::X86_64
        },
        environment_kind: EnvironmentKind::Termux,
        termux_prefix: Some(prefix),
        home: None,
        user: None,
        path_configured: true,
        is_root: false,
        tools: ToolAvailability::default(),
    };
    let engine = LauncherEngine::new(storage, Box::new(FixedEnv(environment)));

    Rig {
        root_path: root.path().to_path_buf(),
        _root: root,
        engine,
        db_path,
        installed_path,
    }
}

fn tool_id(name: &str) -> ToolId {
    ToolId::from_validated(name).unwrap()
}

fn plan_of(rig: &Rig, args: &[&str]) -> ExecutionPlan {
    rig.engine
        .plan_tool(
            &tool_id("nmap"),
            &args.iter().map(|s| s.to_string()).collect::<Vec<_>>(),
        )
        .unwrap()
}

fn history(rig: &Rig) -> Vec<ExecutionHistoryRow> {
    // Fresh connection: the engine owns the original one.
    SqliteStorage::open(&rig.db_path)
        .unwrap()
        .list_executions()
        .unwrap()
}

// ------------------------------------------------------------------ plan --

#[test]
fn plan_resolves_canonical_recorded_binary() {
    let rig = setup("nmap");
    let plan = rig.engine.plan_tool(&tool_id("nmap"), &[]).unwrap();
    assert_eq!(plan.executable, rig.installed_path);
    assert_eq!(plan.canonical_path, rig.installed_path);
}

#[test]
fn plan_refuses_uninstalled_tool() {
    let rig = setup("nmap");
    // Overwrite the record with nothing: fresh DB without a record.
    let storage = SqliteStorage::open(&rig.db_path).unwrap();
    storage.remove_installed("nmap").unwrap();
    let failure = rig.engine.plan_tool(&tool_id("nmap"), &[]).unwrap_err();
    assert_eq!(failure.state(), "NOT_INSTALLED");
}

#[test]
fn plan_refuses_invalid_state() {
    let rig = setup("nmap");
    let storage = SqliteStorage::open(&rig.db_path).unwrap();
    let mut record = storage.get_installed("nmap").unwrap().unwrap();
    record.status = "removed".to_string();
    storage.record_installed(&record).unwrap();

    let failure = rig.engine.plan_tool(&tool_id("nmap"), &[]).unwrap_err();
    assert_eq!(failure.state(), "INVALID_STATE");
}

#[test]
fn plan_refuses_unverified_record() {
    let rig = setup("nmap");
    let storage = SqliteStorage::open(&rig.db_path).unwrap();
    let mut record = storage.get_installed("nmap").unwrap().unwrap();
    record.verified_at = None;
    storage.record_installed(&record).unwrap();

    let failure = rig.engine.plan_tool(&tool_id("nmap"), &[]).unwrap_err();
    assert_eq!(failure.state(), "INVALID_STATE");
}

// ------------------------------------------------------- lifecycle (§62) --

#[test]
fn full_lifecycle_success_records_history() {
    let rig = setup("nmap");
    let plan = plan_of(&rig, &["--exit-code", "0"]);
    let result = rig.engine.launch(&plan).unwrap();

    assert_eq!(result.status, ExecutionStatus::Success);
    assert_eq!(result.exit_status, Some(0));
    assert!(result.duration_ms >= 0);

    let rows = history(&rig);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].status, "SUCCESS");
    assert_eq!(rows[0].exit_status, Some(0));
    assert_eq!(rows[0].execution_id, plan.execution_id.to_string());
    assert_eq!(
        Path::new(rows[0].canonical_path.as_deref().unwrap_or_default()),
        rig.installed_path
    );
}

#[test]
fn each_execution_gets_a_unique_execution_id() {
    let rig = setup("nmap");
    for _ in 0..3 {
        let plan = plan_of(&rig, &["--success"]);
        let first = plan.execution_id;
        let result = rig.engine.launch(&plan).unwrap();
        assert_eq!(result.execution_id, first);
        assert_ne!(first, ExecutionId::default());
    }
    let rows = history(&rig);
    assert_eq!(rows.len(), 3);
    let ids: Vec<_> = rows.iter().map(|row| row.execution_id.clone()).collect();
    assert!(ids[0] != ids[1] && ids[1] != ids[2] && ids[0] != ids[2]);
}

// ---------------------------------------------- exit codes (§55, §63) --

#[test]
fn child_exit_code_one_is_preserved() {
    let rig = setup("nmap");
    let plan = plan_of(&rig, &["--exit-code", "1"]);
    let result = rig.engine.launch(&plan).unwrap();
    assert_eq!(result.status, ExecutionStatus::Failed);
    assert_eq!(result.exit_status, Some(1));
}

#[test]
fn child_exit_code_42_is_preserved() {
    let rig = setup("nmap");
    let plan = plan_of(&rig, &["--exit-code", "42"]);
    let result = rig.engine.launch(&plan).unwrap();
    assert_eq!(result.exit_status, Some(42));
    assert_eq!(result.status, ExecutionStatus::Failed);
}

#[test]
fn child_exit_code_255_is_preserved() {
    let rig = setup("nmap");
    let plan = plan_of(&rig, &["--exit-code", "255"]);
    let result = rig.engine.launch(&plan).unwrap();
    assert_eq!(result.exit_status, Some(255));
}

// ------------------------------------------------- streaming (§62, §65) --

#[test]
fn stdout_and_stderr_stream_without_deadlock() {
    let rig = setup("nmap");
    // Both streams produce output; the engine must drain both pipes
    // concurrently or this would deadlock on full pipe buffers.
    let plan = plan_of(&rig, &["--stdout", "out-marker", "--stderr", "err-marker"]);
    let result = rig.engine.launch(&plan).unwrap();
    assert_eq!(result.status, ExecutionStatus::Success);
}

// --------------------------------------- argument security (§4, §59) --

#[test]
fn shell_metacharacters_pass_through_as_literal_data() {
    let rig = setup("nmap");
    let sentinel = std::env::temp_dir().join("cipherx_shell_injection_should_not_exist");
    let _ = std::fs::remove_file(&sentinel);
    let payload = format!("$(touch {})", sentinel.display());

    // The payload must arrive as ONE literal argument. A shell would have
    // executed `touch` and split the argument, failing the exact match.
    let plan = plan_of(&rig, &["--exit-if-arg-equals", &payload, "7", &payload]);
    let result = rig.engine.launch(&plan).unwrap();
    assert_eq!(
        result.exit_status,
        Some(7),
        "payload was not passed literally"
    );
    assert!(
        !sentinel.exists(),
        "shell syntax inside an argument was executed!"
    );
}

#[test]
fn every_shell_metacharacter_class_passes_through() {
    let rig = setup("nmap");
    let payload = "a; b | c & d $(e) `f` \"g\" 'h' \n i $PATH";
    let plan = plan_of(&rig, &["--exit-if-arg-equals", payload, "7", payload]);
    let result = rig.engine.launch(&plan).unwrap();
    assert_eq!(result.exit_status, Some(7));
}

// ---------------------------------------------- PATH security (§60) --

#[cfg(unix)]
#[test]
fn path_hijack_is_prevented() {
    // Serialize: this test mutates the process-wide PATH.
    static PATH_LOCK: Mutex<()> = Mutex::new(());
    let _guard = PATH_LOCK.lock().unwrap();
    let original = std::env::var("PATH").unwrap_or_default();

    let rig = setup("nmap");
    // A hostile same-named executable earlier in PATH would exit 9.
    let hijack_dir = rig.root_path.join("hijack-bin");
    std::fs::create_dir_all(&hijack_dir).unwrap();
    let hijack = hijack_dir.join("nmap");
    std::fs::write(&hijack, "#!/bin/sh\nexit 9\n").unwrap();
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&hijack, std::fs::Permissions::from_mode(0o755)).unwrap();

    std::env::set_var("PATH", format!("{}:{original}", hijack_dir.display()));
    let result = rig.engine.launch(&plan_of(&rig, &["--exit-code", "7"]));
    std::env::set_var("PATH", original);

    let result = result.unwrap();
    assert_eq!(
        result.exit_status,
        Some(7),
        "the engine launched a PATH-resolved binary instead of the recorded installation"
    );
}

// -------------------------------- installation integrity (§33-§36, §61) --

#[test]
fn removed_binary_is_corruption_and_never_executed() {
    let rig = setup("nmap");
    // §34: the user removes the package outside CIPHERX.
    std::fs::remove_file(&rig.installed_path).unwrap();
    let failure = rig.engine.plan_tool(&tool_id("nmap"), &[]).unwrap_err();
    assert_eq!(failure.state(), "INSTALLATION_CORRUPTED");
    assert_eq!(history(&rig).len(), 0, "nothing was executed");
}

#[test]
fn architecture_deviation_is_a_mismatch() {
    let rig = setup("nmap");
    let storage = SqliteStorage::open(&rig.db_path).unwrap();
    let mut record = storage.get_installed("nmap").unwrap().unwrap();
    record.architecture = Some(if host_arch_str() == "aarch64" {
        "x86_64".to_string()
    } else {
        "aarch64".to_string()
    });
    storage.record_installed(&record).unwrap();

    let failure = rig.engine.plan_tool(&tool_id("nmap"), &[]).unwrap_err();
    assert_eq!(failure.state(), "INSTALLATION_MISMATCH");
    assert!(failure.message().contains("architecture"));
}

#[test]
fn checksum_deviation_is_a_mismatch() {
    let rig = setup("nmap");
    let storage = SqliteStorage::open(&rig.db_path).unwrap();
    let mut record = storage.get_installed("nmap").unwrap().unwrap();
    record.checksum = Some("deadbeef".to_string());
    storage.record_installed(&record).unwrap();

    let failure = rig.engine.plan_tool(&tool_id("nmap"), &[]).unwrap_err();
    assert_eq!(failure.state(), "INSTALLATION_MISMATCH");
    assert!(failure.message().contains("checksum"));
}

// ------------------------------------------------------ timeout (§28) --

#[test]
fn timeout_terminates_long_running_child_and_records() {
    let rig = setup("nmap");
    let mut plan = plan_of(&rig, &["--sleep", "60000"]);
    plan.timeout_ms = Some(300);

    let start = std::time::Instant::now();
    let result = rig.engine.launch(&plan).unwrap();
    let elapsed = start.elapsed();

    assert_eq!(result.status, ExecutionStatus::TimedOut);
    assert!(
        elapsed < std::time::Duration::from_secs(30),
        "timeout did not terminate the child promptly"
    );

    let rows = history(&rig);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].status, "TIMED_OUT");
}

// ------------------------------------------------------ signals (§20) --

#[cfg(unix)]
#[test]
fn ctrl_c_is_forwarded_to_the_child_and_recorded() {
    use nix::sys::signal::{kill, Signal};
    use nix::unistd::Pid;

    let rig = setup("nmap");
    let plan = plan_of(&rig, &["--sleep", "60000"]);

    // Simulate the user pressing Ctrl+C: the terminal would deliver SIGINT
    // to CIPHERX's foreground group. The engine's handler must forward it
    // to the child's own process group and record INTERRUPTED.
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(300));
        let _ = kill(Pid::self(), Signal::SIGINT);
    });

    let result = rig.engine.launch(&plan).unwrap();
    assert_eq!(result.status, ExecutionStatus::Interrupted);

    let rows = history(&rig);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].status, "INTERRUPTED");
    assert_eq!(rows[0].signal, Some(2)); // SIGINT
}

// ------------------------------------------------ dry-run (§42) & env (§11) --

#[test]
fn dry_run_plans_are_never_executed() {
    let rig = setup("nmap");
    let mut plan = plan_of(&rig, &["--success"]);
    plan.dry_run = true;

    assert!(rig.engine.launch(&plan).is_err());
    assert_eq!(history(&rig).len(), 0, "dry-run must not record executions");
}

#[test]
fn extra_env_vars_are_applied_and_protected_vars_are_never_overridden() {
    let rig = setup("nmap");
    let mut plan = plan_of(
        &rig,
        &[
            "--exit-if-env",
            "CIPHERX_TEST_SENTINEL",
            "hello",
            "--exit-if-env",
            "HOME",
            "/bogus-cipherx-override",
        ],
    );
    plan.env_vars = vec![
        ("CIPHERX_TEST_SENTINEL".to_string(), "hello".to_string()),
        ("HOME".to_string(), "/bogus-cipherx-override".to_string()),
    ];

    let result = rig.engine.launch(&plan).unwrap();
    // First probe passes (env applied); second probe passes only if HOME was
    // NOT overridden (protected variable kept its inherited value).
    assert_eq!(result.exit_status, Some(0));
}

// ----------------------------------------- launch failure history (§64) --

#[test]
fn launch_failure_is_recorded() {
    let rig = setup("nmap");
    // A plan whose executable vanished after planning (e.g. raced removal).
    let plan = ExecutionPlan {
        execution_id: ExecutionId::new(),
        tool_id: tool_id("nmap"),
        executable: rig.root_path.join("no").join("such").join("binary"),
        args: vec![],
        cwd: None,
        env_vars: Vec::new(),
        timeout_ms: None,
        dry_run: false,
        canonical_path: rig.root_path.join("no").join("such").join("binary"),
    };

    assert!(rig.engine.launch(&plan).is_err());
    let rows = history(&rig);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].status, "LAUNCH_FAILED");
}

// -------------------------------------- UI embedded execution (Phase 7) --

#[test]
fn launch_with_sinks_captures_output_streams() {
    let rig = setup("nmap");
    let sinks = cipherx_launcher::OutputSinks::default();
    let plan = plan_of(&rig, &["--stdout", "out-hello", "--stderr", "err-hello"]);

    let result = rig.engine.launch_with(&plan, Some(&sinks), None).unwrap();
    assert_eq!(result.status, ExecutionStatus::Success);

    let stdout = String::from_utf8(sinks.stdout.lock().unwrap().clone()).unwrap();
    let stderr = String::from_utf8(sinks.stderr.lock().unwrap().clone()).unwrap();
    assert!(stdout.contains("out-hello"), "stdout: {stdout:?}");
    assert!(stderr.contains("err-hello"), "stderr: {stderr:?}");
    // The distinction between the streams is preserved (§29).
    assert!(!stdout.contains("err-hello"));
    assert!(!stderr.contains("out-hello"));
}

#[test]
fn stop_flag_terminates_owned_execution_and_records() {
    let rig = setup("nmap");
    let stop = cipherx_launcher::stop_flag();
    let plan = plan_of(&rig, &["--sleep", "60000"]);

    let stop_handle = std::sync::Arc::clone(&stop);
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(300));
        stop_handle.store(true, std::sync::atomic::Ordering::SeqCst);
    });

    let start = std::time::Instant::now();
    let result = rig.engine.launch_with(&plan, None, Some(&stop)).unwrap();
    assert!(start.elapsed() < std::time::Duration::from_secs(30));
    assert_eq!(result.status, ExecutionStatus::Interrupted);

    let rows = history(&rig);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].status, "INTERRUPTED");
}

// ---------------------------------------------------- inspect (§41) --

#[test]
fn inspect_reports_verified_installation_without_executing() {
    let rig = setup("nmap");
    let inspection = rig.engine.inspect(&tool_id("nmap"));
    assert!(inspection.installed);
    assert_eq!(inspection.state, "VERIFIED");
    assert_eq!(inspection.executable, Some(rig.installed_path.clone()));
    assert_eq!(inspection.verification, Some("PASS"));
    assert_eq!(
        history(&rig).len(),
        0,
        "inspect must never execute the tool"
    );
}

#[test]
fn inspect_reports_corruption() {
    let rig = setup("nmap");
    std::fs::remove_file(&rig.installed_path).unwrap();
    let inspection = rig.engine.inspect(&tool_id("nmap"));
    assert!(inspection.installed);
    assert_eq!(inspection.state, "INSTALLATION_CORRUPTED");
    assert_eq!(inspection.verification, Some("MISSING"));
}

#[test]
fn inspect_reports_not_installed() {
    let rig = setup("nmap");
    let storage = SqliteStorage::open(&rig.db_path).unwrap();
    storage.remove_installed("nmap").unwrap();
    let inspection = rig.engine.inspect(&tool_id("nmap"));
    assert!(!inspection.installed);
    assert_eq!(inspection.state, "NOT_INSTALLED");
}
