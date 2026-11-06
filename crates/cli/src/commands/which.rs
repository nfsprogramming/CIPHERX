//! `cipherx which` (Phase 6 §41): shows where an installed tool's executable
//! lives and whether the installation still verifies — **without executing
//! the tool**.

use super::{open_registry, CmdResult, Ctx};
use crate::exit_codes::ExitCode;
use crate::util::{resolve_tool, validate_tool_id};
use cipherx_core::env::SystemEnvironmentProvider;
use cipherx_launcher::engine::{LauncherEngine, ToolInspection};
use cipherx_storage::SqliteStorage;

pub fn run(ctx: &Ctx, tool: &str) -> CmdResult {
    let id = validate_tool_id(tool)?;

    // Unknown tools (including unknown aliases) fail before any storage
    // access, reusing the shared registry resolution.
    let registry = open_registry()?;
    let entry = resolve_tool(&registry, &id)?;

    // Inspection never executes the tool and never creates the database.
    let inspection = if cipherx_core::paths::database_path()?.exists() {
        let db_path = cipherx_core::paths::database_path()?;
        let storage = SqliteStorage::open(&db_path)?;
        let engine = LauncherEngine::new(storage, Box::new(SystemEnvironmentProvider));
        engine.inspect(&id)
    } else {
        ToolInspection {
            installed: false,
            state: "NOT_INSTALLED",
            executable: None,
            verification: None,
        }
    };

    if ctx.output.is_json() {
        ctx.output.print_json(&serde_json::json!({
            "status": "ok",
            "data": {
                "tool": entry.id.to_string(),
                "name": entry.name,
                "installed": inspection.installed,
                "state": inspection.state,
                "executable": inspection
                    .executable
                    .as_ref()
                    .map(|path| path.display().to_string()),
                "verification": inspection.verification,
            }
        }));
    } else {
        ctx.output.println(&format!("Tool: {}", entry.id));
        ctx.output.println("");
        ctx.output.println("Installed:");
        ctx.output
            .println(if inspection.installed { "Yes" } else { "No" });
        ctx.output.println("");
        ctx.output.println("Executable:");
        match &inspection.executable {
            Some(path) => ctx.output.println(&path.display().to_string()),
            None => ctx.output.println("-"),
        };
        if let Some(verification) = inspection.verification {
            ctx.output.println("");
            ctx.output.println("Verification:");
            ctx.output.println(verification);
        }
    }

    Ok(ExitCode::Success)
}
