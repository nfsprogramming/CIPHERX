//! `cipherx version` (Phase 2 §9).

use super::{CmdResult, Ctx};
use crate::exit_codes::ExitCode;
use crate::output::OutputMode;
use cipherx_core::env::EnvironmentKind;

fn environment_name(ctx: &Ctx) -> &'static str {
    match ctx.environment.environment_kind {
        EnvironmentKind::Termux => "termux",
        EnvironmentKind::Standard => "non-termux",
    }
}

/// Human-readable environment label used by several commands.
pub fn environment_label(ctx: &Ctx) -> &'static str {
    match ctx.environment.environment_kind {
        EnvironmentKind::Termux => "Termux",
        EnvironmentKind::Standard => "non-Termux",
    }
}

/// Runs the version command.
pub fn run(ctx: &Ctx) -> CmdResult {
    let version = crate::cli::CIPHERX_VERSION;
    if ctx.output.config().mode == OutputMode::Json {
        let data = serde_json::json!({
            "name": "cipherx",
            "version": version,
            "platform": ctx.environment.os,
            "architecture": ctx.environment.architecture.to_string(),
            "environment": environment_name(ctx),
        });
        ctx.output.print_json(&crate::context::ok_envelope(data));
    } else {
        ctx.output.println(&format!("CIPHERX {version}"));
        ctx.output
            .println(&format!("Platform: {}", ctx.environment.os));
        ctx.output
            .println(&format!("Architecture: {}", ctx.environment.architecture));
        ctx.output
            .println(&format!("Environment: {}", environment_name(ctx)));
    }
    Ok(ExitCode::Success)
}
