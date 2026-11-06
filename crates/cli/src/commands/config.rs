//! `cipherx config` (Phase 2 §21).
//!
//! Configuration inspection with secret masking. Sensitive-looking keys are
//! masked through one shared gate in every output mode, including `--json` and
//! `--verbose`. Setters are not part of the Phase 2 contract.

use super::{CmdResult, Ctx};
use crate::exit_codes::ExitCode;
use crate::output::OutputMode;
use crate::util::{config_to_masked_json, config_value_at, render_config_value};
use cipherx_core::error::CipherxError;

/// Renders the masked configuration as TOML-style human output.
fn render_human(config_json: &serde_json::Value, origin_text: &str) -> Vec<String> {
    let mut lines = vec![
        "CIPHERX CONFIG".to_string(),
        "".to_string(),
        format!("Source        {origin_text}"),
        "".to_string(),
    ];
    let Some(map) = config_json.as_object() else {
        return lines;
    };
    for (section, values) in map {
        lines.push(format!("[{section}]"));
        if let Some(fields) = values.as_object() {
            for (key, value) in fields {
                lines.push(format!("{key} = {}", render_config_value(value)));
            }
        }
        lines.push("".to_string());
    }
    lines
}

/// Runs the config command.
pub fn run(ctx: &Ctx, action: Option<&crate::cli::ConfigAction>) -> CmdResult {
    let config_json = config_to_masked_json(&ctx.config)?;
    let origin_text = ctx.config_origin.display_path();

    if let Some(crate::cli::ConfigAction::Get { key }) = action {
        let value = config_value_at(&config_json, key).ok_or_else(|| {
            CipherxError::validation(format!(
                "Unknown configuration key '{key}'. Try one of: general.auto_update, \
                 logging.level, logging.color, network.timeout_secs, updates.check_on_start, \
                 updates.channel"
            ))
        })?;
        if ctx.output.config().mode == OutputMode::Json {
            let data = serde_json::json!({
                "key": key,
                "value": value,
            });
            ctx.output.print_json(&crate::context::ok_envelope(data));
        } else {
            ctx.output.println(&render_config_value(value));
        }
        return Ok(ExitCode::Success);
    }

    if ctx.output.config().mode == OutputMode::Json {
        let data = serde_json::json!({
            "path": origin_text,
            "config": config_json,
        });
        ctx.output.print_json(&crate::context::ok_envelope(data));
        return Ok(ExitCode::Success);
    }

    for line in render_human(&config_json, &origin_text) {
        ctx.output.println(&line);
    }
    Ok(ExitCode::Success)
}
