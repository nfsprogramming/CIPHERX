//! `cipherx report` (Phase 2 §20).
//!
//! Establishes the command architecture and output contracts. The Phase 1
//! report generator is phase-gated, so the command never pretends reports
//! exist; generation arrives with a later phase.

use super::{CmdResult, Ctx};
use crate::exit_codes::ExitCode;
use crate::output::OutputMode;
use cipherx_reports::{ReportGenerator, UnimplementedReportGenerator};

/// Runs the report command.
pub fn run(ctx: &Ctx) -> CmdResult {
    let generator = UnimplementedReportGenerator;
    let reports = generator.generate("list")?;

    if ctx.output.config().mode == OutputMode::Json {
        let data = serde_json::json!({ "reports": reports });
        ctx.output.print_json(&crate::context::ok_envelope(data));
        return Ok(ExitCode::Success);
    }

    ctx.output.println("CIPHERX REPORTS");
    ctx.output.println("");
    ctx.output.println(&reports);
    Ok(ExitCode::Success)
}
