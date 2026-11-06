//! CIPHERX Tool Launcher (Phase 6).
//!
//! Launches real, previously installed, verified tools as direct child
//! processes — never through a shell. The engine owns the full execution
//! lifecycle: resolve the tool from the registry, gate on the installed
//! state, resolve and verify the canonical binary, spawn it with an argv
//! vector, stream stdout/stderr to the terminal, and record the execution
//! in SQLite history.
//!
//! # Security posture
//!
//! - No `sh -c` / `bash -c` ever: the OS receives the executable and the
//!   argument vector separately (Phase 6 §2).
//! - Binary resolution uses the canonical installation location recorded at
//!   install time — never a `PATH` search (§8), which prevents PATH-hijack
//!   by a same-named executable earlier in `PATH`.
//! - An installation whose binary is missing (`INSTALLATION_CORRUPTED`) or
//!   no longer matches its recorded identity (`INSTALLATION_MISMATCH`) is
//!   never executed (§33, §35).
//! - Security-sensitive environment variables (`PATH`, `LD_PRELOAD`,
//!   `LD_LIBRARY_PATH`, `HOME`, `TMPDIR`) are never overridden from tool
//!   metadata (§11).
//! - Execution history stores metadata only — never arguments, stdin, or
//!   output, which may contain credentials or sensitive target data
//!   (§25, §27, §19).

use cipherx_core::error::CipherxError;
use cipherx_registry::ToolId;
use std::path::PathBuf;
use uuid::Uuid;

pub mod engine;

/// Unique execution identifier (UUID v7, time-ordered).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct ExecutionId(pub Uuid);

impl ExecutionId {
    pub fn new() -> Self {
        Self(Uuid::now_v7())
    }
}

impl Default for ExecutionId {
    fn default() -> Self {
        Self::new()
    }
}

impl std::fmt::Display for ExecutionId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// Execution completion status (Phase 6 §24).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum ExecutionStatus {
    Success,
    Failed,
    Interrupted,
    TimedOut,
    LaunchFailed,
}

impl ExecutionStatus {
    /// The string recorded in execution history.
    pub fn as_str(&self) -> &'static str {
        match self {
            ExecutionStatus::Success => "SUCCESS",
            ExecutionStatus::Failed => "FAILED",
            ExecutionStatus::Interrupted => "INTERRUPTED",
            ExecutionStatus::TimedOut => "TIMED_OUT",
            ExecutionStatus::LaunchFailed => "LAUNCH_FAILED",
        }
    }
}

impl std::fmt::Display for ExecutionStatus {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Full execution plan with all context needed for safe execution (Phase 6 §10).
///
/// Only fields supported by the current architecture are included. `env_vars`
/// is always validated against [`DENIED_ENV_VARS`] before use.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExecutionPlan {
    pub execution_id: ExecutionId,
    pub tool_id: ToolId,
    pub executable: PathBuf,
    pub args: Vec<String>,
    pub cwd: Option<PathBuf>,
    pub env_vars: Vec<(String, String)>,
    pub timeout_ms: Option<u64>,
    pub dry_run: bool,
    /// The canonical, installation-recorded location the executable was
    /// resolved from. Always the path that is spawned — `PATH` is never
    /// consulted (§8).
    pub canonical_path: PathBuf,
}

impl ExecutionPlan {
    /// One-line summary of the command, for dry-run display only. Never
    /// persisted (arguments may contain secrets, §27).
    pub fn command_line_display(&self) -> String {
        let mut line = self.executable.display().to_string();
        for arg in &self.args {
            line.push(' ');
            line.push_str(arg);
        }
        line
    }
}

/// Execution result with full lifecycle metadata (Phase 6 §24).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExecutionResult {
    pub execution_id: ExecutionId,
    pub exit_status: Option<i32>,
    pub signal: Option<i32>,
    pub status: ExecutionStatus,
    pub duration_ms: i64,
}

/// Environment variables the launcher never allows tool metadata to override
/// (Phase 6 §11). Everything else is inherited by default.
pub const DENIED_ENV_VARS: [&str; 5] = ["PATH", "LD_PRELOAD", "LD_LIBRARY_PATH", "HOME", "TMPDIR"];

/// Shared output buffers for UI-embedded execution (Phase 7 §25, §97).
///
/// When supplied to [`crate::engine::LauncherEngine::launch_with`], the
/// child's stdout/stderr are pumped into these buffers (streaming chunks,
/// never buffered wholesale) instead of the process's own terminal streams,
/// so a front-end can render real output while the engine still owns the
/// process lifecycle and history.
#[derive(Debug, Clone, Default)]
pub struct OutputSinks {
    pub stdout: std::sync::Arc<std::sync::Mutex<Vec<u8>>>,
    pub stderr: std::sync::Arc<std::sync::Mutex<Vec<u8>>>,
}

/// Cooperative stop request for an in-flight execution (Phase 7 §31).
///
/// Setting the flag asks the engine to terminate the execution-owned process
/// tree (graceful first, then forced) — never any other process.
pub type StopFlag = std::sync::Arc<std::sync::atomic::AtomicBool>;

/// Creates a new unset [`StopFlag`].
pub fn stop_flag() -> StopFlag {
    std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false))
}

/// Why a tool cannot be launched. Each variant maps to a user-facing state
/// block (Phase 6 §54) and an exit code in the CLI layer.
#[derive(Debug)]
pub enum PlanFailure {
    /// No installation record for this tool.
    NotInstalled { tool_id: String },
    /// A record exists but its status is not a verified installation.
    InvalidState { tool_id: String, status: String },
    /// The record claims an installation, but the recorded executable is
    /// gone or unusable (§33, §34 — never trust stale database state).
    Corrupted {
        tool_id: String,
        expected: Option<PathBuf>,
        reason: String,
    },
    /// The binary exists but no longer matches the recorded installation
    /// identity (§35): architecture or checksum deviation.
    Mismatch { tool_id: String, reason: String },
    /// Unstructured infrastructure failure (storage, environment).
    Error(CipherxError),
}

impl PlanFailure {
    /// The exact user-facing message; single source of truth shared with the
    /// `From<PlanFailure> for CipherxError` conversion.
    pub fn message(&self) -> String {
        match self {
            PlanFailure::NotInstalled { tool_id } => {
                format!("Tool '{tool_id}' is not installed. Install the tool before running it.")
            }
            PlanFailure::InvalidState { tool_id, status } => format!(
                "Tool '{tool_id}' installation is in state '{status}' and cannot be launched."
            ),
            PlanFailure::Corrupted {
                tool_id,
                expected,
                reason,
            } => {
                let at = expected
                    .as_ref()
                    .map(|path| format!(" (expected at {})", path.display()))
                    .unwrap_or_default();
                format!(
                    "INSTALLATION_CORRUPTED: the recorded executable for '{tool_id}' \
                     is missing or unusable{at}: {reason}"
                )
            }
            PlanFailure::Mismatch { tool_id, reason } => format!(
                "INSTALLATION_MISMATCH: the binary for '{tool_id}' no longer matches \
                 its recorded installation: {reason}"
            ),
            PlanFailure::Error(error) => error.to_string(),
        }
    }

    /// Short machine-readable state label used by the CLI output contract
    /// (Phase 6 §54) and JSON mode.
    pub fn state(&self) -> &'static str {
        match self {
            PlanFailure::NotInstalled { .. } => "NOT_INSTALLED",
            PlanFailure::InvalidState { .. } => "INVALID_STATE",
            PlanFailure::Corrupted { .. } => "INSTALLATION_CORRUPTED",
            PlanFailure::Mismatch { .. } => "INSTALLATION_MISMATCH",
            PlanFailure::Error(_) => "LAUNCH_FAILED",
        }
    }
}

impl From<PlanFailure> for CipherxError {
    fn from(failure: PlanFailure) -> Self {
        match failure {
            // Preserve the original infrastructure error (with its source).
            PlanFailure::Error(error) => error,
            other => CipherxError::launch(other.message()),
        }
    }
}

/// Trait for tool launching operations.
pub trait ToolLauncher: Send + Sync {
    /// Resolves the executable and builds an execution plan.
    fn plan(&self, tool_id: &ToolId, args: &[String]) -> Result<ExecutionPlan, CipherxError>;

    /// Launches a tool based on the execution plan.
    fn launch(&self, plan: &ExecutionPlan) -> Result<ExecutionResult, CipherxError>;
}

/// Unimplemented launcher (Phase 1 contract stub, kept for the trait contract).
pub struct UnimplementedLauncher;

impl ToolLauncher for UnimplementedLauncher {
    fn plan(&self, tool_id: &ToolId, _args: &[String]) -> Result<ExecutionPlan, CipherxError> {
        Err(CipherxError::launch(format!(
            "Tool resolution not implemented in this phase: {}",
            tool_id
        )))
    }

    fn launch(&self, _plan: &ExecutionPlan) -> Result<ExecutionResult, CipherxError> {
        Err(CipherxError::launch(
            "Tool launch not implemented in this phase".to_string(),
        ))
    }
}
