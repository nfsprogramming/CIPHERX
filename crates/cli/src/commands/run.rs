//! `cipherx run` (Phase 6 §3, §42–§43, §52–§55).
//!
//! Streams the real installed tool: the pipeline is registry resolution →
//! installed-state gate → binary verification → spawn (argv, no shell) →
//! live stdout/stderr streaming → exit-code preservation → execution history.
//! Everything after the tool identifier belongs to the tool (§4); CIPHERX
//! options like `--dry-run`/`--timeout` must appear *before* the tool ID.
//!
//! JSON architecture (§43): tool stdout/stderr are raw and can never be made
//! valid JSON, so with `--json` the tool's own streams stay untouched and the
//! CIPHERX execution metadata is emitted as a single JSON document on
//! **stderr** after the process finishes. Dry-run (no process started) still
//! uses the normal stdout envelope.

use super::{open_registry, CmdResult, Ctx};
use crate::exit_codes::ExitCode;
use crate::util::{parse_timeout_ms, resolve_tool, validate_tool_id};
use cipherx_core::env::SystemEnvironmentProvider;
use cipherx_core::error::CipherxError;
use cipherx_launcher::{
    engine::LauncherEngine, ExecutionPlan, ExecutionStatus, PlanFailure, ToolLauncher,
};
use cipherx_storage::SqliteStorage;
use std::io::Write;

/// Exit code when CIPHERX forwards an interrupt (128 + SIGINT, conventional
/// shell semantics, Phase 6 §23/§55).
const EXIT_INTERRUPTED: i32 = 130;

/// Exit code when a configured timeout fired (GNU `timeout` convention).
const EXIT_TIMED_OUT: i32 = 124;

pub fn run(
    ctx: &Ctx,
    tool: &str,
    dry_run: bool,
    timeout: Option<&str>,
    args: &[String],
) -> CmdResult {
    let id = validate_tool_id(tool)?;
    let timeout_ms = match timeout {
        Some(raw) => Some(parse_timeout_ms(raw)?),
        None => None,
    };

    // Tool resolution (§5) + alias resolution (§40). Unknown tools fail
    // before any storage access.
    let registry = open_registry()?;
    let entry = resolve_tool(&registry, &id)?;

    // Installed-state gate (§6). No database at all means nothing is
    // installed; a read-only `run` never creates the database.
    let db_path = cipherx_core::paths::database_path()?;
    if !db_path.exists() {
        return render_plan_failure(
            ctx,
            &PlanFailure::NotInstalled {
                tool_id: id.to_string(),
            },
        );
    }
    let storage = SqliteStorage::open(&db_path)?;
    let engine = LauncherEngine::new(storage, Box::new(SystemEnvironmentProvider));

    match engine.plan_tool(&id, args) {
        Ok(mut plan) => {
            plan.timeout_ms = timeout_ms;
            if dry_run {
                return render_dry_run(ctx, &plan);
            }
            execute(ctx, &engine, &entry.name, &plan)
        }
        // Infrastructure errors (storage, environment) use the standard
        // error path with their original source intact.
        Err(PlanFailure::Error(error)) => Err(error),
        Err(failure) => render_plan_failure(ctx, &failure),
    }
}

/// Spawns the verified binary and streams it to the terminal (§13–§24).
fn execute(
    ctx: &Ctx,
    engine: &LauncherEngine,
    display_name: &str,
    plan: &ExecutionPlan,
) -> CmdResult {
    if !ctx.output.is_json() {
        // §53: minimal header; the tool's real output follows untouched.
        ctx.output.info("CIPHERX");
        ctx.output.info(&format!("Tool: {display_name}"));
        ctx.output.info("Status: VERIFIED");
        ctx.output.info("");
        ctx.output.info("Executable:");
        ctx.output.info(&plan.executable.display().to_string());
        ctx.output.info("");
        ctx.output.info("Starting...");
    }

    let result = match engine.launch(plan) {
        Ok(result) => result,
        Err(error) => {
            // The engine already recorded the LAUNCH_FAILED history row.
            return render_launch_failed(ctx, &error);
        }
    };

    if ctx.output.is_json() {
        // §43: metadata on the separate metadata stream; tool output was raw.
        let envelope = serde_json::json!({
            "status": "ok",
            "data": {
                "execution_id": result.execution_id.to_string(),
                "tool": plan.tool_id.to_string(),
                "exit_code": result.exit_status,
                "signal": result.signal,
                "status": result.status.as_str(),
                "duration_ms": result.duration_ms,
            }
        });
        let rendered = serde_json::to_string(&envelope).unwrap_or_default();
        let mut stderr = std::io::stderr().lock();
        let _ = writeln!(stderr, "{rendered}");
        let _ = stderr.flush();
    } else {
        match result.status {
            ExecutionStatus::Success => ctx.output.println("Process exited with code 0"),
            ExecutionStatus::Failed => {
                let code = result.exit_status.unwrap_or(1);
                ctx.output
                    .println(&format!("Process exited with code {code}"));
            }
            ExecutionStatus::Interrupted => ctx.output.println("Process interrupted (SIGINT)"),
            ExecutionStatus::TimedOut => ctx
                .output
                .println("Process exceeded the configured timeout and was terminated"),
            ExecutionStatus::LaunchFailed => ctx.output.println("Status: LAUNCH_FAILED"),
        }
    }

    // §55: preserve the meaningful child exit status. Raw codes (including
    // values outside the CIPHERX table, e.g. 42) bypass the enum on purpose.
    let raw = match result.status {
        ExecutionStatus::Success => 0,
        ExecutionStatus::Failed => result.exit_status.unwrap_or(1),
        ExecutionStatus::Interrupted => EXIT_INTERRUPTED,
        ExecutionStatus::TimedOut => EXIT_TIMED_OUT,
        ExecutionStatus::LaunchFailed => i32::from(ExitCode::LaunchError),
    };
    std::process::exit(raw);
}

/// `cipherx run --dry-run` (§42): print the resolved plan, start nothing.
fn render_dry_run(ctx: &Ctx, plan: &ExecutionPlan) -> CmdResult {
    if ctx.output.is_json() {
        ctx.output.print_json(&serde_json::json!({
            "status": "ok",
            "data": {
                "tool": plan.tool_id.to_string(),
                "executable": plan.executable.display().to_string(),
                "arguments": plan.args,
                "timeout_ms": plan.timeout_ms,
                "dry_run": true,
            }
        }));
    } else {
        ctx.output.println("Executable:");
        ctx.output.println(&plan.executable.display().to_string());
        ctx.output.println("");
        ctx.output.println("Arguments:");
        if plan.args.is_empty() {
            ctx.output.println("  (none)");
        } else {
            for arg in &plan.args {
                ctx.output.println(&format!("  {arg}"));
            }
        }
        ctx.output.println("");
        ctx.output.println("No process started.");
    }
    Ok(ExitCode::Success)
}

/// One rendered view of a launch-blocking failure (§54): state label, exit
/// code, tool line, and remediation advice.
struct FailureView {
    exit_code: ExitCode,
    tool: String,
    state: &'static str,
    advice: String,
    message: String,
}

/// Only the four launch-blocking states produce a §54 block; infrastructure
/// errors never reach this function (handled by the caller).
fn failure_view(failure: &PlanFailure) -> Option<FailureView> {
    let tool_id = match failure {
        PlanFailure::NotInstalled { tool_id }
        | PlanFailure::InvalidState { tool_id, .. }
        | PlanFailure::Corrupted { tool_id, .. }
        | PlanFailure::Mismatch { tool_id, .. } => tool_id.clone(),
        PlanFailure::Error(_) => return None,
    };

    let (state, advice) = match failure {
        PlanFailure::NotInstalled { .. } => (
            "NOT_INSTALLED",
            format!("Install the tool before running it:\n    cipherx install {tool_id}"),
        ),
        PlanFailure::InvalidState { status, .. } => (
            "INVALID_STATE",
            format!(
                "The installation is in state '{status}' and cannot be launched.\n\
                 Reinstall the tool:\n    cipherx install {tool_id}"
            ),
        ),
        PlanFailure::Corrupted { .. } => (
            "INSTALLATION_CORRUPTED",
            format!(
                "The registered executable is missing.\n\
                 Reinstall the tool:\n    cipherx install {tool_id}"
            ),
        ),
        PlanFailure::Mismatch { reason, .. } => (
            "INSTALLATION_MISMATCH",
            format!(
                "{reason}\n\
                 Reinstall the tool:\n    cipherx install {tool_id}"
            ),
        ),
        PlanFailure::Error(_) => return None,
    };

    // All launch-blocking states are launch failures in the Phase 2
    // exit-code model (docs/EXIT-CODES.md); `state` disambiguates in JSON.
    Some(FailureView {
        exit_code: ExitCode::LaunchError,
        tool: tool_id,
        state,
        advice,
        message: failure.message(),
    })
}

/// Installed-state / verification failures (§54): a clear status block with
/// the exact state, remediation, and the documented exit code.
fn render_plan_failure(ctx: &Ctx, failure: &PlanFailure) -> CmdResult {
    let Some(view) = failure_view(failure) else {
        // Infrastructure error: use the standard error path.
        return match failure {
            PlanFailure::Error(error) => Err(CipherxError::launch(error.to_string())),
            _ => Ok(ExitCode::GeneralError),
        };
    };

    if ctx.output.is_json() {
        let envelope = serde_json::json!({
            "status": "error",
            "error": {
                "code": i32::from(view.exit_code),
                "category": "LAUNCH_ERROR",
                "state": view.state,
                "message": view.message,
            }
        });
        ctx.output.print_json(&envelope);
    } else {
        ctx.output.println(&format!("Tool: {}", view.tool));
        ctx.output.println("");
        ctx.output.println(&format!("Status: {}", view.state));
        ctx.output.println("");
        ctx.output.println(&view.advice);
    }

    Ok(view.exit_code)
}

/// Spawn-time failure (§54 LAUNCH_FAILED). The engine already recorded the
/// history row; CIPHERX renders the failure block and exits 8.
fn render_launch_failed(ctx: &Ctx, error: &CipherxError) -> CmdResult {
    if ctx.output.is_json() {
        ctx.render_error(error);
    } else {
        ctx.output.println("Status: LAUNCH_FAILED");
        ctx.output.println("");
        ctx.output
            .println("Unable to start the installed executable.");
        ctx.output.println("");
        ctx.output.println(&error.to_string());
    }
    Ok(ExitCode::LaunchError)
}
