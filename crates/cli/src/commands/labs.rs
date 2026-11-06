//! `cipherx labs` (Phase 2 §19).
//!
//! Establishes the command contract only. The Phase 1 lab manager is
//! phase-gated, so the command reports a truthful phase-status message; no
//! containers or lab environments are started here.

use super::{CmdResult, Ctx};
use crate::exit_codes::ExitCode;
use crate::output::OutputMode;
use cipherx_labs::{LabManager, UnimplementedLabManager};

/// Runs the labs command.
pub fn run(ctx: &Ctx) -> CmdResult {
    let manager = UnimplementedLabManager;
    let labs = manager.list()?;

    if ctx.output.config().mode == OutputMode::Json {
        let data = serde_json::json!({ "labs": labs });
        ctx.output.print_json(&crate::context::ok_envelope(data));
        return Ok(ExitCode::Success);
    }

    if labs.is_empty() {
        ctx.output.println("No labs are currently registered.");
        return Ok(ExitCode::Success);
    }

    ctx.output.println("CIPHERX LABS");
    ctx.output.println("");
    for lab in labs {
        ctx.output.println(&format!("  {lab}"));
    }
    Ok(ExitCode::Success)
}
