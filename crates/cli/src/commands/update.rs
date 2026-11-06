//! `cipherx update` (Phase 2 §17).
//!
//! Routes through the updater service. Upstream release resolution belongs to
//! a later phase; the Phase 2 updater reports a truthful phase-status error.
//! `cipherx update all` over an empty installed set is a successful no-op.

use super::{open_registry, CmdResult, Ctx};
use crate::exit_codes::ExitCode;
use crate::output::OutputMode;
use crate::util::validate_tool_id;
use cipherx_registry::ToolRegistry;
use cipherx_updater::{ToolUpdater, UnimplementedUpdater};

/// Runs the update command.
pub fn run(ctx: &Ctx, target: &str) -> CmdResult {
    if target == "all" {
        // No installation records can exist yet (phase-gated installer).
        let installed: Vec<String> = Vec::new();
        if installed.is_empty() {
            if ctx.output.config().mode == OutputMode::Json {
                let data = serde_json::json!({
                    "updated": [],
                    "message": "No tools are installed."
                });
                ctx.output.print_json(&crate::context::ok_envelope(data));
            } else {
                ctx.output.println("No tools are installed.");
            }
            return Ok(ExitCode::Success);
        }
        let updater = UnimplementedUpdater;
        for tool in &installed {
            updater.apply_update(&validate_tool_id(tool)?)?;
        }
        return Ok(ExitCode::Success);
    }

    let id = validate_tool_id(target)?;
    let registry = open_registry()?;
    let entry = registry.get(&id)?.clone();

    // Nothing is installed yet, so updates have nothing to act on; mirror the
    // idempotent `remove` behaviour with a warning and a successful exit.
    let installed = false;
    if !installed {
        ctx.output.warning(&format!(
            "Tool '{}' is not installed; nothing to update.",
            entry.id
        ));
        return Ok(ExitCode::Success);
    }

    let updater = UnimplementedUpdater;
    updater.apply_update(&id)?;
    Ok(ExitCode::Success)
}
