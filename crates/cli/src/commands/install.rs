//! `cipherx install` (Phase 5 §42-§43, §72-§73).
//!
//! Connects the Phase 2 command contract to the real installation engine:
//! plan → compatibility/license/dependency gates → strategy → verification →
//! SQLite commit. Dry-run resolves everything and changes nothing; `--yes`
//! covers non-interactive use; JSON mode emits only the final envelope.

use super::{open_registry, CmdResult, Ctx};
use crate::exit_codes::ExitCode;
use crate::output::OutputMode;
use crate::util::validate_tool_id;
use cipherx_compatibility::{CompatibilityEngine, EnvironmentSnapshot};
use cipherx_installer::{InstallEngine, InstallError, InstallEvent, InstallOptions, SystemRunner};
use cipherx_registry::ToolRegistry;
use cipherx_storage::SqliteStorage;
use std::io::IsTerminal;

fn unix_now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// Renders a progress event in human mode (§36, §72). JSON mode never sees
/// these — the closure is a no-op there (§73).
fn render_event(ctx: &Ctx, event: &InstallEvent) {
    if ctx.output.config().mode != OutputMode::Human {
        return;
    }
    match event {
        InstallEvent::Step {
            index,
            total,
            label,
        } => {
            ctx.output.info(&format!("[{index}/{total}] {label}..."));
        }
        InstallEvent::StagePass { label } => {
            let mark = ctx.output.paint("[PASS]", "32");
            ctx.output.println(&format!("{mark} {label}"));
        }
        InstallEvent::StageFail { label } => {
            let mark = ctx.output.paint("[FAIL]", "31");
            ctx.output.println(&format!("{mark} {label}"));
        }
        InstallEvent::Info { message } => {
            ctx.output.info(message);
        }
        InstallEvent::Plan { plan } => render_plan(ctx, plan),
    }
}

/// Renders the inspectable installation plan (§6).
fn render_plan(ctx: &Ctx, plan: &cipherx_installer::InstallPlan) {
    let root_text = match plan.root_required {
        cipherx_registry::RootRequirement::No => "not required",
        cipherx_registry::RootRequirement::Yes => "required",
        cipherx_registry::RootRequirement::Conditional => "conditional",
    };
    ctx.output.println("");
    ctx.output.println("CIPHERX INSTALL PLAN");
    ctx.output.println("");
    ctx.output
        .println(&format!("Tool           {}", plan.tool_name));
    ctx.output
        .println(&format!("Version        {}", plan.version));
    ctx.output.println(&format!(
        "Method         {}",
        cipherx_installer::method_name(plan.method)
    ));
    ctx.output
        .println(&format!("Architecture   {}", plan.architecture));
    ctx.output.println(&format!(
        "Dependencies   {}",
        if plan.dependencies.is_empty() {
            "none".to_string()
        } else {
            plan.dependencies.join(", ")
        }
    ));
    ctx.output.println(&format!("Root           {root_text}"));
    ctx.output
        .println(&format!("Source         {}", plan.source));
    if let Some(package) = &plan.package {
        ctx.output.println(&format!("Package        {package}"));
    }
    ctx.output.println("Actions:");
    for (index, action) in plan.actions.iter().enumerate() {
        ctx.output.println(&format!("  {}. {action}", index + 1));
    }
    ctx.output.println("");
}

/// Outcome rendering for success / dry-run / already-installed (§72).
fn render_outcome(ctx: &Ctx, outcome: &cipherx_installer::InstallOutcome) {
    if ctx.output.config().mode == OutputMode::Json {
        let data = serde_json::json!({
            "status": outcome.status,
            "tool": outcome.tool_id,
            "version": outcome.version,
            "verified": outcome.verified,
            "method": outcome.method,
            "binary": outcome.binary,
            "installation_id": outcome.installation_id,
            "plan": outcome.plan,
        });
        ctx.output.print_json(&crate::context::ok_envelope(data));
        return;
    }

    let name = &outcome.plan.tool_name;
    match outcome.status {
        "success" => {
            ctx.output
                .success(&format!("{name} installed successfully"));
            ctx.output.println("");
            ctx.output.println(&format!(
                "Version: {}",
                outcome.version.as_deref().unwrap_or("unknown")
            ));
            ctx.output.println(&format!("Method:  {}", outcome.method));
            ctx.output.println(&format!(
                "Binary:  {}",
                outcome.binary.as_deref().unwrap_or("unknown")
            ));
            ctx.output
                .println(&format!("ID:      {}", outcome.installation_id));
        }
        "already-installed" => {
            ctx.output.println(&format!("{name} is already installed."));
            ctx.output.println(&format!(
                "Version: {}",
                outcome.version.as_deref().unwrap_or("unknown")
            ));
            ctx.output.println(
                "Use `cipherx update` once the update engine ships; nothing was reinstalled.",
            );
        }
        "dry-run" => {
            ctx.output
                .println("Dry run complete. No changes were made.");
        }
        other => ctx.output.println(&format!("Status: {other}")),
    }
}

/// Blocked/failure rendering (§76) plus the mapped exit code.
fn render_failure(ctx: &Ctx, error: &InstallError) -> ExitCode {
    let (code, message, reasons, exit) = match error {
        InstallError::Blocked(blocked) => {
            let exit = match blocked.code {
                "COMPATIBILITY_BLOCKED" => ExitCode::CompatibilityError,
                _ => ExitCode::InstallationError,
            };
            (
                blocked.code,
                blocked.message.clone(),
                blocked.reasons.clone(),
                exit,
            )
        }
        InstallError::Failed(failed) => (
            failed.code,
            failed.message.clone(),
            Vec::new(),
            ExitCode::InstallationError,
        ),
    };

    if ctx.output.config().mode == OutputMode::Json {
        let envelope = serde_json::json!({
            "status": "error",
            "error": {
                "code": i32::from(exit),
                "category": code,
                "message": message,
                "reasons": reasons,
            }
        });
        ctx.output.print_json(&envelope);
    } else {
        ctx.output.println("");
        let head = format!("ERROR [{code}]\n\n{message}");
        ctx.output.println(&head);
        for reason in &reasons {
            ctx.output.println(&format!("  - {reason}"));
        }
    }
    exit
}

/// Runs the install command (§42).
pub fn run(ctx: &Ctx, tool: &str, dry_run: bool, assume_yes: bool) -> CmdResult {
    let id = validate_tool_id(tool)?;
    let registry = open_registry()?;
    let definition = registry.get_definition(&id)?.clone();

    let snapshot = EnvironmentSnapshot::detect();
    let compatibility = CompatibilityEngine.evaluate(&snapshot, &definition);

    let base = cipherx_core::paths::cipherx_home()?;
    let storage = if dry_run {
        None
    } else {
        Some(SqliteStorage::open(&base.join("cipherx.db"))?)
    };

    // Confirmation (§8): never hang in non-interactive sessions.
    if !dry_run && !assume_yes {
        let interactive = std::io::stdin().is_terminal() && std::env::var_os("CI").is_none();
        if !interactive {
            return Err(cipherx_core::error::CipherxError::validation(
                "refusing to install without --yes in a non-interactive session",
            ));
        }
        ctx.output.println(&format!(
            "Install {} using the {}?",
            definition.name,
            cipherx_installer::method_name(definition.installation.method)
        ));
        ctx.output.println("[y/N]");
        let mut answer = String::new();
        std::io::stdin().read_line(&mut answer).map_err(|e| {
            cipherx_core::error::CipherxError::storage_with_source("failed to read confirmation", e)
        })?;
        let answer = answer.trim().to_lowercase();
        if answer != "y" && answer != "yes" {
            ctx.output.println("Aborted.");
            return Ok(ExitCode::Success);
        }
    }

    let registry_version = registry_registry_version(&registry);
    let engine = InstallEngine {
        runner: &SystemRunner,
        base: &base,
        registry_version: &registry_version,
        storage: storage.as_ref(),
        clock: unix_now,
    };

    match engine.install(
        &definition,
        &compatibility,
        &snapshot,
        &InstallOptions {
            dry_run,
            assume_yes,
        },
        &mut |event| render_event(ctx, &event),
    ) {
        Ok(outcome) => {
            render_outcome(ctx, &outcome);
            Ok(ExitCode::Success)
        }
        Err(error) => Ok(render_failure(ctx, &error)),
    }
}

fn registry_registry_version(registry: &dyn ToolRegistry) -> String {
    registry.registry_version().to_string()
}

/// Opens the installation database for other commands;  when the
/// database does not exist yet (nothing has ever been installed).
pub fn open_storage() -> Result<Option<SqliteStorage>, cipherx_core::error::CipherxError> {
    let path = cipherx_core::paths::database_path()?;
    if !path.exists() {
        return Ok(None);
    }
    SqliteStorage::open(&path).map(Some)
}
