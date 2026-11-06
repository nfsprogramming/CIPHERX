//! Launch engine (Phase 6 §5–§30).
//!
//! Owns the whole execution lifecycle for one `cipherx run` invocation:
//!
//! ```text
//! resolve tool record → installed-state gate → binary resolution
//!   → binary verification → spawn (argv, no shell) → stream stdout/stderr
//!   → wait (timeout / Ctrl+C) → record execution history
//! ```
//!
//! The engine never consults `PATH` for binaries, never runs a shell, never
//! escalates privileges, and only ever controls the child process it started
//! (its own process group on Unix).

use crate::{
    ExecutionId, ExecutionPlan, ExecutionResult, ExecutionStatus, PlanFailure, ToolLauncher,
    DENIED_ENV_VARS,
};
use cipherx_core::env::{Environment, EnvironmentProvider};
use cipherx_core::error::CipherxError;
use cipherx_registry::ToolId;
use cipherx_storage::{ExecutionHistoryRow, InstalledTool, SqliteStorage};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// How long a graceful (`SIGTERM`) termination may take before escalation to
/// `SIGKILL` on timeout (Phase 6 §28). Only the launched child's process
/// group is ever signalled (§30).
const TERMINATION_GRACE_MS: u64 = 3_000;

/// Poll interval while waiting on the child. Output is never buffered here —
/// it streams through dedicated pipe threads (§65); this loop only waits.
const WAIT_POLL_MS: u64 = 50;

/// The real launcher engine (Phase 6).
pub struct LauncherEngine {
    storage: Arc<Mutex<SqliteStorage>>,
    env_provider: Box<dyn EnvironmentProvider>,
}

/// Result of the non-executing `inspect` check used by `cipherx which`
/// (Phase 6 §41). `verification` is `Some` only for recorded installations:
/// `PASS`, `MISSING` (binary gone, §33/§34) or `MISMATCH` (identity
/// deviation, §35/§36).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolInspection {
    pub installed: bool,
    pub state: &'static str,
    pub executable: Option<PathBuf>,
    pub verification: Option<&'static str>,
}

impl LauncherEngine {
    pub fn new(storage: SqliteStorage, env_provider: Box<dyn EnvironmentProvider>) -> Self {
        Self {
            storage: Arc::new(Mutex::new(storage)),
            env_provider,
        }
    }

    fn storage(&self) -> Result<MutexGuard<'_, SqliteStorage>, CipherxError> {
        // A poisoned lock means a previous write panicked mid-transaction;
        // SQLite itself is atomic, so recover instead of refusing to work.
        self.storage
            .lock()
            .map_err(|poisoned| CipherxError::storage(format!("storage lock poisoned: {poisoned}")))
    }

    /// Builds the execution plan for `tool_id` with typed, user-facing
    /// failure states (Phase 6 §5–§9, §33–§36).
    pub fn plan_tool(
        &self,
        tool_id: &ToolId,
        args: &[String],
    ) -> Result<ExecutionPlan, PlanFailure> {
        let record = {
            let storage = self.storage().map_err(PlanFailure::Error)?;
            storage
                .get_installed(tool_id.as_str())
                .map_err(PlanFailure::Error)?
        };

        // Installed-state gate (§6). Phase 5 only commits rows after binary
        // verification passed, so anything else is an invalid launch state.
        let record = match record {
            None => {
                return Err(PlanFailure::NotInstalled {
                    tool_id: tool_id.to_string(),
                })
            }
            Some(record) => record,
        };
        if record.status != "verified" || record.verified_at.is_none() {
            return Err(PlanFailure::InvalidState {
                tool_id: tool_id.to_string(),
                status: record.status.clone(),
            });
        }

        let environment = self.env_provider.environment();

        // Binary resolution (§7): canonical installation location, never a
        // PATH search (§8).
        let Some(executable) =
            resolve_recorded_binary(&record, &environment).map_err(PlanFailure::Error)?
        else {
            return Err(PlanFailure::Corrupted {
                tool_id: tool_id.to_string(),
                expected: None,
                reason: "the installation record contains no executable".to_string(),
            });
        };

        // Binary verification (§7, §33–§36): exists, regular executable,
        // architecture identity, checksum identity where recorded.
        verify_binary(&record, &executable).map_err(|problem| match problem {
            BinaryProblem::Missing(reason) => PlanFailure::Corrupted {
                tool_id: tool_id.to_string(),
                expected: Some(executable.clone()),
                reason,
            },
            BinaryProblem::Identity(reason) => PlanFailure::Mismatch {
                tool_id: tool_id.to_string(),
                reason,
            },
        })?;

        Ok(ExecutionPlan {
            execution_id: ExecutionId::new(),
            tool_id: tool_id.clone(),
            executable: executable.clone(),
            args: args.to_vec(),
            cwd: None,
            env_vars: Vec::new(),
            timeout_ms: None,
            dry_run: false,
            canonical_path: executable,
        })
    }

    /// Non-executing inspection for `cipherx which` (Phase 6 §41): reports
    /// the installed state, the canonical executable location, and a
    /// verification verdict — without ever spawning the tool.
    pub fn inspect(&self, tool_id: &ToolId) -> ToolInspection {
        let record = match self.storage() {
            Ok(storage) => match storage.get_installed(tool_id.as_str()) {
                Ok(record) => record,
                Err(_) => {
                    return ToolInspection {
                        installed: false,
                        state: "STORAGE_ERROR",
                        executable: None,
                        verification: None,
                    }
                }
            },
            Err(_) => {
                return ToolInspection {
                    installed: false,
                    state: "STORAGE_ERROR",
                    executable: None,
                    verification: None,
                }
            }
        };

        let Some(record) = record else {
            return ToolInspection {
                installed: false,
                state: "NOT_INSTALLED",
                executable: None,
                verification: None,
            };
        };

        if record.status != "verified" || record.verified_at.is_none() {
            return ToolInspection {
                installed: true,
                state: "INVALID_STATE",
                executable: None,
                verification: None,
            };
        }

        let environment = self.env_provider.environment();
        let executable = resolve_recorded_binary(&record, &environment)
            .ok()
            .flatten();
        match &executable {
            None => ToolInspection {
                installed: true,
                state: "INSTALLATION_CORRUPTED",
                executable: None,
                verification: Some("MISSING"),
            },
            Some(path) => {
                let verdict = match verify_binary(&record, path) {
                    Ok(()) => Some("PASS"),
                    Err(BinaryProblem::Missing(_)) => Some("MISSING"),
                    Err(BinaryProblem::Identity(_)) => Some("MISMATCH"),
                };
                let state = match verdict {
                    Some("PASS") => "VERIFIED",
                    Some("MISSING") => "INSTALLATION_CORRUPTED",
                    _ => "INSTALLATION_MISMATCH",
                };
                ToolInspection {
                    installed: true,
                    state,
                    executable: Some(path.clone()),
                    verification: verdict,
                }
            }
        }
    }

    /// Records one execution outcome. History is metadata-only (§25, §27):
    /// no arguments, no stdin, no output — these may carry credentials or
    /// sensitive target data. Recording failures are logged, not fatal; the
    /// tool ran (or failed) regardless.
    fn record(
        &self,
        plan: &ExecutionPlan,
        started_at: i64,
        duration_ms: i64,
        status: ExecutionStatus,
        exit_status: Option<i32>,
        signal: Option<i32>,
    ) {
        let row = ExecutionHistoryRow {
            id: 0,
            execution_id: plan.execution_id.to_string(),
            tool_id: plan.tool_id.to_string(),
            started_at,
            duration_ms,
            exit_status,
            signal,
            status: status.as_str().to_string(),
            working_directory: plan.cwd.as_ref().map(|path| path.display().to_string()),
            canonical_path: Some(plan.canonical_path.display().to_string()),
        };
        match self.storage() {
            Ok(storage) => {
                if let Err(error) = storage.record_execution(&row) {
                    tracing::warn!("failed to record execution history: {error}");
                }
            }
            Err(error) => tracing::warn!("failed to record execution history: {error}"),
        }
    }
}

impl ToolLauncher for LauncherEngine {
    fn plan(&self, tool_id: &ToolId, args: &[String]) -> Result<ExecutionPlan, CipherxError> {
        self.plan_tool(tool_id, args).map_err(CipherxError::from)
    }

    /// Spawns the planned executable and owns it to completion (§13–§24).
    ///
    /// stdout/stderr stream through pipes to the real terminal streams so
    /// long-running tools stay live (§14, §15, §45); stdin is inherited so
    /// interactive tools and password prompts work without CIPHERX ever
    /// seeing the input (§17, §18, §19).
    fn launch(&self, plan: &ExecutionPlan) -> Result<ExecutionResult, CipherxError> {
        self.launch_with(plan, None, None)
    }
}

impl LauncherEngine {
    /// Extended launch used by UI front-ends (Phase 7 §25, §31, §97).
    ///
    /// - `sinks`: when supplied, stdout/stderr chunks are pumped into the
    ///   shared buffers instead of the process's terminal streams (the
    ///   distinction between the two streams is preserved; output is streamed
    ///   chunk-by-chunk, never buffered wholesale, §65).
    /// - `stop`: when supplied, setting the flag terminates the
    ///   execution-owned process tree (graceful first, then forced) and the
    ///   outcome is recorded as `INTERRUPTED` (§31 — never a generic
    ///   system-wide kill).
    ///
    /// Everything else — gates, spawn, signal forwarding, timeout, history —
    /// is identical to [`ToolLauncher::launch`].
    pub fn launch_with(
        &self,
        plan: &ExecutionPlan,
        sinks: Option<&crate::OutputSinks>,
        stop: Option<&crate::StopFlag>,
    ) -> Result<ExecutionResult, CipherxError> {
        if plan.dry_run {
            // Defense in depth: the CLI implements dry-run without ever
            // reaching this point; the engine also refuses.
            return Err(CipherxError::launch(
                "refusing to execute a dry-run plan (no process started)",
            ));
        }

        let started_at = epoch_secs();
        let start = Instant::now();

        let mut command = Command::new(&plan.executable);
        command
            .args(&plan.args)
            .stdin(Stdio::inherit())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());

        // Working directory (§12): only used when explicitly set; the user's
        // current directory is the default and registry metadata can never
        // silently change it.
        if let Some(cwd) = &plan.cwd {
            command.current_dir(cwd);
        }

        // Environment policy (§11): inherit by default; validated extra
        // variables only. Protected variables are never overridden.
        for (key, value) in &plan.env_vars {
            if DENIED_ENV_VARS
                .iter()
                .any(|denied| denied.eq_ignore_ascii_case(key))
            {
                tracing::warn!("refusing to override protected environment variable '{key}'");
                continue;
            }
            command.env(key, value);
        }

        // Process group (§22): the child leads its own group on Unix, so all
        // of its descendants are inside the execution-owned tree and signal
        // control stays scoped to it (§21, §30).
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            command.process_group(0);
        }

        let interrupt = install_interrupt_handler();

        let mut child = match command.spawn() {
            Ok(child) => child,
            Err(error) => {
                // §64: launch failures are recorded too.
                self.record(
                    plan,
                    started_at,
                    0,
                    ExecutionStatus::LaunchFailed,
                    None,
                    None,
                );
                return Err(CipherxError::launch_with_source(
                    format!(
                        "unable to start the installed executable {}",
                        plan.executable.display()
                    ),
                    error,
                ));
            }
        };

        // On Unix the child's process-group id equals its pid; the interrupt
        // handler forwards Ctrl+C to exactly that group and nothing else.
        interrupt.register_child(child.id());

        // Output streaming (§14, §15, §65): dedicated pump threads stream
        // each pipe to its target — the real terminal streams, or the
        // UI-supplied shared buffers — preserving the stdout / stderr
        // distinction without buffering the whole output.
        let mut stdout_pipe = child.stdout.take();
        let mut stderr_pipe = child.stderr.take();
        let stdout_sink = sinks.map(|sinks| std::sync::Arc::clone(&sinks.stdout));
        let stderr_sink = sinks.map(|sinks| std::sync::Arc::clone(&sinks.stderr));
        let stdout_thread = std::thread::spawn(move || {
            if let Some(pipe) = stdout_pipe.as_mut() {
                match stdout_sink {
                    Some(buffer) => {
                        let _ = std::io::copy(pipe, &mut SinkWriter(buffer));
                    }
                    None => {
                        let _ = std::io::copy(pipe, &mut std::io::stdout());
                        let _ = std::io::stdout().flush();
                    }
                }
            }
        });
        let stderr_thread = std::thread::spawn(move || {
            if let Some(pipe) = stderr_pipe.as_mut() {
                match stderr_sink {
                    Some(buffer) => {
                        let _ = std::io::copy(pipe, &mut SinkWriter(buffer));
                    }
                    None => {
                        let _ = std::io::copy(pipe, &mut std::io::stderr());
                        let _ = std::io::stderr().flush();
                    }
                }
            }
        });

        // Wait loop (§28, §29): no timeout by default — legitimate security
        // tools may run for minutes or hours. A configured timeout first
        // terminates gracefully, then forcefully, scoped to the child tree.
        let deadline = plan
            .timeout_ms
            .map(|ms| Instant::now() + Duration::from_millis(ms));
        let mut timed_out = false;

        let status = loop {
            match child.try_wait() {
                Ok(Some(status)) => break Some(status),
                Ok(None) => {
                    // §20/§21: Ctrl+C was forwarded to the child's group;
                    // give it time to shut down gracefully and record the
                    // outcome once it exits.
                    if deadline.is_some_and(|deadline| Instant::now() >= deadline) {
                        timed_out = true;
                        break terminate_and_reap(&mut child)?;
                    }
                    // §31: cooperative stop from the owning front-end.
                    if stop.is_some_and(|flag| flag.load(Ordering::SeqCst)) {
                        break terminate_and_reap(&mut child)?;
                    }
                    std::thread::sleep(Duration::from_millis(WAIT_POLL_MS));
                }
                Err(error) => {
                    tracing::warn!("failed while waiting on the child process: {error}");
                    return Err(CipherxError::launch_with_source(
                        "failed while waiting on the child process",
                        error,
                    ));
                }
            }
        };

        let _ = stdout_thread.join();
        let _ = stderr_thread.join();

        let duration_ms = start.elapsed().as_millis() as i64;
        let (exit_status, signal) = status.map_or((None, None), |status| exit_parts(&status));

        let stop_activated = stop.is_some_and(|flag| flag.load(Ordering::SeqCst));
        let final_status = if timed_out {
            ExecutionStatus::TimedOut
        } else if stop_activated || interrupt.was_triggered() {
            ExecutionStatus::Interrupted
        } else if exit_status == Some(0) {
            ExecutionStatus::Success
        } else {
            ExecutionStatus::Failed
        };

        self.record(
            plan,
            started_at,
            duration_ms,
            final_status,
            exit_status,
            signal,
        );

        Ok(ExecutionResult {
            execution_id: plan.execution_id,
            exit_status,
            signal,
            status: final_status,
            duration_ms,
        })
    }
}

/// Resolves the recorded binary to a canonical path (Phase 6 §7–§9).
///
/// - Absolute recorded paths are used as-is (validated).
/// - Bare binary names resolve inside the environment's trusted prefix
///   (`$TERMUX_PREFIX/bin` on Termux), mirroring where Phase 5 verifies
///   installations. No `PATH` lookup ever happens (§8).
///
/// Returns `Ok(None)` when the record has no executable at all.
fn resolve_recorded_binary(
    record: &InstalledTool,
    environment: &Environment,
) -> Result<Option<PathBuf>, CipherxError> {
    let Some(name) = record.binary.as_deref().filter(|name| !name.is_empty()) else {
        return Ok(None);
    };

    let path = if name.contains('/') || name.contains('\\') {
        // With separators: only an absolute path is acceptable — a relative
        // path would silently depend on the current directory.
        let candidate = PathBuf::from(name);
        if !candidate.is_absolute() {
            return Err(CipherxError::launch(format!(
                "installation record for '{}' contains an unsafe relative binary path '{name}'",
                record.tool_id
            )));
        }
        candidate
    } else {
        // Bare name: sanitize, then resolve inside the trusted prefix.
        if name.starts_with('.') {
            return Err(CipherxError::launch(format!(
                "refusing unsafe binary name '{name}'"
            )));
        }
        let prefix = environment.termux_prefix.as_ref().ok_or_else(|| {
            CipherxError::launch(format!(
                "no CIPHERX-managed installation prefix is available for '{}' \
                 in this environment",
                record.tool_id
            ))
        })?;
        prefix.join("bin").join(name)
    };

    Ok(Some(path))
}

/// Post-resolution binary verification (Phase 6 §7, §33–§36).
///
/// A missing or unusable file is [`BinaryProblem::Missing`] — the recorded
/// installation is gone or corrupted (§33, §34: never trust stale database
/// state). An existing binary that deviates from its recorded identity is
/// [`BinaryProblem::Identity`] (§35).
fn verify_binary(record: &InstalledTool, executable: &Path) -> Result<(), BinaryProblem> {
    let metadata = std::fs::metadata(executable).map_err(|_| {
        BinaryProblem::Missing(format!(
            "recorded executable not found at {}",
            executable.display()
        ))
    })?;
    if !metadata.is_file() {
        return Err(BinaryProblem::Missing(format!(
            "recorded executable is not a regular file: {}",
            executable.display()
        )));
    }

    // Executable-bit check on Unix (§7: "regular executable").
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if metadata.permissions().mode() & 0o111 == 0 {
            return Err(BinaryProblem::Missing(format!(
                "recorded executable is not executable: {}",
                executable.display()
            )));
        }
    }

    // Architecture identity where both sides are known (§36).
    if let Some(recorded) = record.architecture.as_deref().filter(|s| !s.is_empty()) {
        let env_arch = architecture_str();
        if !recorded.eq_ignore_ascii_case(env_arch) {
            return Err(BinaryProblem::Identity(format!(
                "recorded architecture '{recorded}' does not match this environment ('{env_arch}')"
            )));
        }
    }

    // Checksum identity where recorded (§35). Phase 5 does not yet record
    // checksums, so this only fires for records that opt in.
    if let Some(expected) = record.checksum.as_deref().filter(|c| !c.is_empty()) {
        let actual = sha256_hex(executable).map_err(|error| {
            BinaryProblem::Identity(format!("could not hash recorded executable: {error}"))
        })?;
        if !actual.eq_ignore_ascii_case(expected) {
            return Err(BinaryProblem::Identity(format!(
                "binary checksum no longer matches the recorded installation \
                 (expected {expected}, found {actual})"
            )));
        }
    }

    Ok(())
}

/// Why the recorded binary cannot be launched as-is.
#[derive(Debug)]
enum BinaryProblem {
    /// The executable is gone or unusable (§33, §34).
    Missing(String),
    /// The executable exists but deviates from its recorded identity (§35, §36).
    Identity(String),
}

/// Architecture string of the running CIPHERX binary, matching the values
/// recorded by the Phase 4 snapshot.
fn architecture_str() -> &'static str {
    if cfg!(target_arch = "aarch64") {
        "aarch64"
    } else if cfg!(target_arch = "x86_64") {
        "x86_64"
    } else {
        "other"
    }
}

fn sha256_hex(path: &Path) -> Result<String, CipherxError> {
    use sha2::{Digest, Sha256};
    let bytes = std::fs::read(path).map_err(|error| {
        CipherxError::storage_with_source("cannot read binary for hashing", error)
    })?;
    let digest = Sha256::digest(&bytes);
    let mut out = String::with_capacity(digest.len() * 2);
    for byte in digest {
        out.push_str(&format!("{byte:02x}"));
    }
    Ok(out)
}

fn epoch_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs() as i64)
        .unwrap_or_default()
}

/// Exit code and terminating signal of a finished child. `signal` exists only
/// on Unix; on Windows a Ctrl+C-terminated child reports a specific exit code.
fn exit_parts(status: &ExitStatus) -> (Option<i32>, Option<i32>) {
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt;
        (status.code(), status.signal().map(i32::from))
    }
    #[cfg(not(unix))]
    {
        (status.code(), None)
    }
}

/// Graceful-then-forced termination of the execution-owned process tree
/// (Phase 6 §28, §30): `SIGTERM` to the child's group, a short grace window,
/// then `SIGKILL` — nothing outside the group is ever touched. Returns the
/// reaped exit status, or `None` if the child somehow never exited.
fn terminate_and_reap(child: &mut std::process::Child) -> Result<Option<ExitStatus>, CipherxError> {
    #[cfg(unix)]
    {
        use nix::sys::signal::{killpg, Signal};
        use nix::unistd::Pid;
        let pgid = Pid::from_raw(child.id() as i32);

        let _ = killpg(pgid, Signal::SIGTERM);
        if reap_for(child, Duration::from_millis(TERMINATION_GRACE_MS))? {
            return child.try_wait().map_err(map_wait_error);
        }
        let _ = killpg(pgid, Signal::SIGKILL);
        reap_for(child, Duration::from_millis(TERMINATION_GRACE_MS))?;
        child.try_wait().map_err(map_wait_error)
    }
    #[cfg(not(unix))]
    {
        // Windows: no portable process-group control; terminate the child
        // CIPHERX started. Descendant cleanup is a documented limitation (§30).
        let _ = child.kill();
        reap_for(child, Duration::from_millis(TERMINATION_GRACE_MS))?;
        child.try_wait().map_err(map_wait_error)
    }
}

/// Polls `try_wait` for up to `window`; returns true if the child exited.
fn reap_for(child: &mut std::process::Child, window: Duration) -> Result<bool, CipherxError> {
    let deadline = Instant::now() + window;
    loop {
        match child.try_wait() {
            Ok(Some(_)) => return Ok(true),
            Ok(None) => {
                if Instant::now() >= deadline {
                    return Ok(false);
                }
                std::thread::sleep(Duration::from_millis(WAIT_POLL_MS));
            }
            Err(error) => return Err(map_wait_error(error)),
        }
    }
}

fn map_wait_error(error: std::io::Error) -> CipherxError {
    CipherxError::launch_with_source("failed while waiting on the child process", error)
}

/// Write adapter pumping pipe chunks into a shared UI buffer (Phase 7 §97).
/// Chunks are appended as they arrive — the front-end polls the buffer, so
/// output stays streaming and nothing accumulates inside the engine.
struct SinkWriter(std::sync::Arc<std::sync::Mutex<Vec<u8>>>);

impl std::io::Write for SinkWriter {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        match self.0.lock() {
            Ok(mut buffer) => buffer.extend_from_slice(buf),
            Err(poisoned) => poisoned.into_inner().extend_from_slice(buf),
        }
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// Process-wide Ctrl+C state (Phase 6 §20–§21).
///
/// The `ctrlc` handler is installed once per process. It records that an
/// interrupt happened and forwards `SIGINT` to the *current child's* process
/// group — never to any other process (§21: only the child started by this
/// execution is controlled).
struct InterruptState {
    triggered: AtomicBool,
    child_pgid: AtomicU32,
}

impl InterruptState {
    fn new() -> Self {
        Self {
            triggered: AtomicBool::new(false),
            child_pgid: AtomicU32::new(0),
        }
    }

    fn register_child(&self, pgid: u32) {
        self.triggered.store(false, Ordering::SeqCst);
        self.child_pgid.store(pgid, Ordering::SeqCst);
    }

    fn was_triggered(&self) -> bool {
        self.triggered.load(Ordering::SeqCst)
    }

    /// Forwards the interrupt to the child's process group, if one is
    /// registered. Fails silently when the child already exited.
    fn forward_interrupt(&self) {
        let pgid = self.child_pgid.load(Ordering::SeqCst);
        #[cfg(unix)]
        if pgid != 0 {
            use nix::sys::signal::{killpg, Signal};
            use nix::unistd::Pid;
            let _ = killpg(Pid::from_raw(pgid as i32), Signal::SIGINT);
        }
        #[cfg(not(unix))]
        let _ = pgid; // Windows: the console delivers Ctrl+C to the child itself.
        self.triggered.store(true, Ordering::SeqCst);
    }
}

/// Installs the process-wide interrupt handler once; later launches reuse it.
fn install_interrupt_handler() -> &'static InterruptState {
    static STATE: OnceLock<InterruptState> = OnceLock::new();
    static HANDLER_INSTALLED: OnceLock<()> = OnceLock::new();

    let state = STATE.get_or_init(InterruptState::new);
    HANDLER_INSTALLED.get_or_init(|| {
        let _ = ctrlc::set_handler(|| {
            if let Some(state) = STATE.get() {
                state.forward_interrupt();
            }
        });
    });
    state
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use super::*;
    use cipherx_core::env::{Architecture, EnvironmentKind, ToolAvailability};

    /// Platform-absolute path for tests (Windows requires a drive prefix).
    fn absolute_test_path(name: &str) -> PathBuf {
        std::env::current_dir()
            .expect("current dir")
            .join("test-root")
            .join(name)
    }

    /// Architecture string that does NOT match this host.
    fn foreign_arch() -> String {
        if architecture_str() == "aarch64" {
            "x86_64".to_string()
        } else {
            "aarch64".to_string()
        }
    }

    fn fake_environment(prefix: Option<PathBuf>) -> Environment {
        Environment {
            os: "linux",
            architecture: Architecture::Aarch64,
            environment_kind: EnvironmentKind::Termux,
            termux_prefix: prefix,
            home: None,
            user: None,
            path_configured: true,
            is_root: false,
            tools: ToolAvailability::default(),
        }
    }

    fn record(binary: Option<&str>) -> InstalledTool {
        InstalledTool {
            tool_id: "nmap".to_string(),
            version: Some("7.94".to_string()),
            source: Some("termux-packages".to_string()),
            method: "termux-package".to_string(),
            binary: binary.map(str::to_string),
            architecture: Some(architecture_str().to_string()),
            installed_at: 1_700_000_000,
            verified_at: Some(1_700_000_005),
            status: "verified".to_string(),
            registry_version: Some("0.3.0".to_string()),
            checksum: None,
        }
    }

    #[test]
    fn bare_name_resolves_inside_trusted_prefix() {
        let prefix = PathBuf::from("/data/data/com.termux/files/usr");
        let resolved = resolve_recorded_binary(
            &record(Some("nmap")),
            &fake_environment(Some(prefix.clone())),
        )
        .unwrap();
        assert_eq!(resolved, Some(prefix.join("bin").join("nmap")));
    }

    #[test]
    fn absolute_recorded_path_is_used_directly() {
        let absolute = absolute_test_path("tool");
        let resolved = resolve_recorded_binary(
            &record(Some(absolute.to_string_lossy().as_ref())),
            &fake_environment(None),
        )
        .unwrap();
        assert_eq!(resolved, Some(absolute));
    }

    #[test]
    fn relative_recorded_path_is_refused() {
        let error = resolve_recorded_binary(&record(Some("sub/dir/tool")), &fake_environment(None))
            .unwrap_err();
        assert!(error.to_string().contains("unsafe relative binary path"));
    }

    #[test]
    fn traversal_style_names_are_refused() {
        let error = resolve_recorded_binary(
            &record(Some("..evil")),
            &fake_environment(Some(PathBuf::from("/prefix"))),
        )
        .unwrap_err();
        assert!(error.to_string().contains("unsafe binary name"));
    }

    #[test]
    fn missing_prefix_for_bare_name_is_an_error() {
        let error =
            resolve_recorded_binary(&record(Some("nmap")), &fake_environment(None)).unwrap_err();
        assert!(error
            .to_string()
            .contains("no CIPHERX-managed installation prefix"));
    }

    #[test]
    fn record_without_binary_resolves_to_none() {
        let resolved =
            resolve_recorded_binary(&record(None), &fake_environment(Some(PathBuf::from("/p"))))
                .unwrap();
        assert_eq!(resolved, None);
    }

    #[test]
    fn architecture_mismatch_is_detected() {
        let mut rec = record(Some("nmap"));
        rec.architecture = Some(foreign_arch());
        let existing = std::env::current_exe().unwrap();
        match verify_binary(&rec, &existing) {
            Err(BinaryProblem::Identity(reason)) => {
                assert!(reason.contains("architecture"), "got: {reason}");
            }
            other => panic!("expected identity problem, got: {other:?}"),
        }
    }

    #[test]
    fn checksum_mismatch_is_detected() {
        let mut rec = record(Some("nmap"));
        rec.checksum = Some("deadbeef".to_string());
        let existing = std::env::current_exe().unwrap();
        match verify_binary(&rec, &existing) {
            Err(BinaryProblem::Identity(reason)) => {
                assert!(reason.contains("checksum"), "got: {reason}");
            }
            other => panic!("expected identity problem, got: {other:?}"),
        }
    }

    #[test]
    fn checksum_match_passes() {
        let existing = std::env::current_exe().unwrap();
        let actual = sha256_hex(&existing).unwrap();
        let mut rec = record(Some("nmap"));
        rec.checksum = Some(actual);
        verify_binary(&rec, &existing).unwrap();
    }

    #[test]
    fn missing_binary_is_reported() {
        let rec = record(Some("nmap"));
        assert!(matches!(
            verify_binary(&rec, Path::new("/definitely/not/here")),
            Err(BinaryProblem::Missing(_))
        ));
    }

    #[test]
    fn denied_env_list_is_case_insensitive() {
        assert!(DENIED_ENV_VARS
            .iter()
            .any(|denied| denied.eq_ignore_ascii_case("path")));
    }
}
