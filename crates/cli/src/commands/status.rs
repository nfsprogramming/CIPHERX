//! `cipherx status` (Phase 2 §10).
//!
//! Reports only state that the foundation actually confirms: configuration
//! loading, storage layout, registry contents, and the SQLite database probe.
//! It never claims tools are installed unless a storage record says so.

use super::version::environment_label;
use super::{open_registry, CmdResult, Ctx};
use crate::exit_codes::ExitCode;
use crate::output::OutputMode;
use cipherx_core::env::EnvironmentKind;
use cipherx_registry::ToolRegistry;
use cipherx_storage::{probe_database, DatabaseStatus};

/// Runs the status command.
pub fn run(ctx: &Ctx) -> CmdResult {
    let registry = open_registry()?;
    let registered = registry.count();

    let database_path = cipherx_core::paths::database_path().unwrap_or_default();
    let database = probe_database(&database_path);
    let database_text = match &database {
        DatabaseStatus::Missing => "Not initialized".to_string(),
        DatabaseStatus::Exists { schema_version } => {
            format!("Initialized (schema v{schema_version})")
        }
        DatabaseStatus::Error(e) => format!("Error: {e}"),
    };

    // Installed count from real database state (Phase 5 §54). A missing or
    // unreadable database counts as zero rather than fabricating numbers.
    let tools_installed = super::install::open_storage()
        .ok()
        .flatten()
        .and_then(|storage| storage.count_installed().ok())
        .unwrap_or(0);

    // Compatibility health (Phase 4 §35): computed from the real registry and
    // a single environment snapshot (§45: detect once, evaluate many).
    let compatibility_counts = {
        let snapshot = cipherx_compatibility::EnvironmentSnapshot::detect();
        let definitions: Vec<_> = registry
            .list_definitions()
            .map(|defs| defs.into_iter().cloned().collect())
            .unwrap_or_default();
        let results =
            cipherx_compatibility::CompatibilityEngine.evaluate_all(&snapshot, &definitions);
        let mut counts = std::collections::BTreeMap::new();
        for result in results {
            *counts
                .entry(result.status.as_str().to_string())
                .or_insert(0u64) += 1;
        }
        counts
    };
    let compatibility_summary = {
        let parts: Vec<String> = compatibility_counts
            .iter()
            .map(|(status, count)| format!("{count} {status}"))
            .collect();
        if parts.is_empty() {
            "unknown".to_string()
        } else {
            parts.join(", ")
        }
    };

    let config_ok = true; // a broken config would have exited before dispatch
    let storage_ok = cipherx_core::paths::cipherx_home().is_ok();
    let system = if config_ok && storage_ok {
        "HEALTHY"
    } else {
        "DEGRADED"
    };

    if ctx.output.config().mode == OutputMode::Json {
        let data = serde_json::json!({
            "version": crate::cli::CIPHERX_VERSION,
            "platform": ctx.environment.os,
            "environment": match ctx.environment.environment_kind {
                EnvironmentKind::Termux => "termux",
                EnvironmentKind::Standard => "non-termux",
            },
            "architecture": ctx.environment.architecture.to_string(),
            "config": if config_ok { "ready" } else { "error" },
            "storage": if storage_ok { "ready" } else { "error" },
            "registry": { "registered": registered },
            "database": database_text,
            "tools": { "installed": tools_installed },
            "compatibility": compatibility_counts,
            "system": system.to_lowercase(),
        });
        ctx.output.print_json(&crate::context::ok_envelope(data));
        return Ok(ExitCode::Success);
    }

    ctx.output.println("CIPHERX STATUS");
    ctx.output.println("");
    ctx.output
        .println(&format!("Version       {}", crate::cli::CIPHERX_VERSION));
    ctx.output
        .println(&format!("Platform      {}", ctx.environment.os));
    ctx.output
        .println(&format!("Environment   {}", environment_label(ctx)));
    ctx.output
        .println(&format!("Architecture  {}", ctx.environment.architecture));
    ctx.output.println("");
    ctx.output.println(&format!(
        "Config        {}",
        if config_ok { "READY" } else { "ERROR" }
    ));
    ctx.output.println(&format!(
        "Storage       {}",
        if storage_ok { "READY" } else { "ERROR" }
    ));
    ctx.output.println(&format!(
        "Registry      {}",
        if registered == 0 {
            "EMPTY".to_string()
        } else {
            format!("{registered} registered")
        }
    ));
    ctx.output
        .println(&format!("Database      {database_text}"));
    ctx.output
        .println(&format!("Tools         {tools_installed} installed"));
    ctx.output.println("");
    ctx.output
        .println(&format!("Compatibility {compatibility_summary}"));
    ctx.output.println("");
    ctx.output.println(&format!("System        {system}"));
    Ok(ExitCode::Success)
}
