//! `cipherx compatibility` (Phase 4 §27-§31).
//!
//! Evaluates registry requirements against the current environment. One
//! snapshot is detected per invocation and reused for batch evaluation (§45).
//! The command only evaluates — nothing is installed and no privileges are
//! touched (§39, §46).

use super::{open_registry, CmdResult, Ctx};
use crate::exit_codes::ExitCode;
use crate::output::{format_table, OutputMode};
use cipherx_compatibility::{
    CompatibilityEngine, CompatibilityResult, CompatibilityStatus, EnvironmentSnapshot,
};
use cipherx_registry::ToolRegistry;

fn recommendation(status: CompatibilityStatus) -> &'static str {
    match status {
        CompatibilityStatus::Ready => "Ready for this environment.",
        CompatibilityStatus::Limited => {
            "Partially usable: review the reasons above for what is limited."
        }
        CompatibilityStatus::PatchRequired => {
            "Requires a Termux-compatible patch/build; installation is a later phase."
        }
        CompatibilityStatus::RootRequired => {
            "This tool requires privileged access that is unavailable. CIPHERX never escalates privileges."
        }
        CompatibilityStatus::HardwareRequired => {
            "Connect the required hardware; CIPHERX only detects and reports it."
        }
        CompatibilityStatus::Unsupported => {
            "Use a supported environment."
        }
        CompatibilityStatus::LicenseReviewRequired => {
            "Licensing must be verified before this tool can be used."
        }
    }
}

fn result_to_json(result: &CompatibilityResult) -> serde_json::Value {
    serde_json::json!({
        "tool_id": result.tool_id,
        "status": result.status.as_str(),
        "reasons": result.reasons,
        "missing_dependencies": result.missing_dependencies,
        "missing_hardware": result.missing_hardware,
        "required_root": result.required_root,
        "required_patches": result.required_patches,
        "detected_environment": result.detected_environment,
    })
}

/// Human rendering of a single result (§27, §28).
fn render_single(_ctx: &Ctx, result: &CompatibilityResult, name: &str) -> Vec<String> {
    let mut lines = vec![
        name.to_string(),
        "────────────────────────────".to_string(),
        "".to_string(),
        format!("Compatibility: {}", result.status.as_str()),
        "".to_string(),
        "Environment".to_string(),
        format!("  OS            {}", env_os(result)),
        format!(
            "  Environment   {}",
            if result.detected_environment.termux_present {
                "Termux"
            } else {
                "non-Termux"
            }
        ),
        format!(
            "  Architecture  {}",
            result.detected_environment.architecture.as_str()
        ),
        format!("  Root          {}", root_text(result)),
        "".to_string(),
        "Requirements".to_string(),
        format!("  Root          {}", requirement_root(result)),
        format!(
            "  Hardware      {}",
            if result.missing_hardware.is_empty() {
                "None".to_string()
            } else {
                result.missing_hardware.join(", ")
            }
        ),
        format!(
            "  Dependencies  {}",
            if result.missing_dependencies.is_empty() {
                "None".to_string()
            } else {
                result.missing_dependencies.join(", ")
            }
        ),
    ];

    if !result.reasons.is_empty() {
        lines.push("".to_string());
        lines.push("Reasons:".to_string());
        for reason in &result.reasons {
            lines.push(format!("  ✗ {}", reason.message));
        }
    }
    if !result.required_patches.is_empty() {
        lines.push("".to_string());
        lines.push(format!(
            "Required patches: {}",
            result.required_patches.join(", ")
        ));
    }
    lines.push("".to_string());
    lines.push(format!("Result: {}", recommendation(result.status)));
    lines
}

fn env_os(result: &CompatibilityResult) -> String {
    match result.detected_environment.operating_system {
        cipherx_compatibility::OsKind::Android => "Android".to_string(),
        cipherx_compatibility::OsKind::Linux => "Linux".to_string(),
        cipherx_compatibility::OsKind::Windows => "Windows".to_string(),
        cipherx_compatibility::OsKind::MacOs => "macOS".to_string(),
        cipherx_compatibility::OsKind::Unknown => "Unknown".to_string(),
    }
}

fn root_text(result: &CompatibilityResult) -> String {
    match result.detected_environment.root_available {
        cipherx_compatibility::RootAvailability::Available => "Yes".to_string(),
        cipherx_compatibility::RootAvailability::Unavailable => "No".to_string(),
        cipherx_compatibility::RootAvailability::Unknown => "Unknown".to_string(),
    }
}

fn requirement_root(result: &CompatibilityResult) -> String {
    match result.required_root {
        cipherx_registry::RootRequirement::No => "No".to_string(),
        cipherx_registry::RootRequirement::Yes => "Yes".to_string(),
        cipherx_registry::RootRequirement::Conditional => "Conditional".to_string(),
    }
}

/// Runs the compatibility command for one tool or `all` (§27, §30, §31).
pub fn run(ctx: &Ctx, target: &str, category: Option<&str>) -> CmdResult {
    let registry = open_registry()?;
    let engine = CompatibilityEngine;

    if target == "all" {
        let snapshot = EnvironmentSnapshot::detect();
        let definitions: Vec<cipherx_registry::ToolDefinition> = registry
            .list_definitions()?
            .into_iter()
            .filter(|definition| {
                category
                    .map(|want| definition.category == want.to_lowercase())
                    .unwrap_or(true)
            })
            .cloned()
            .collect();
        let results = engine.evaluate_all(&snapshot, &definitions);

        if ctx.output.config().mode == OutputMode::Json {
            let items: Vec<serde_json::Value> = results.iter().map(result_to_json).collect();
            let data = serde_json::json!({
                "environment": snapshot.summary(),
                "total": items.len(),
                "tools": items,
            });
            ctx.output.print_json(&crate::context::ok_envelope(data));
            return Ok(ExitCode::Success);
        }

        ctx.output.println("CIPHERX COMPATIBILITY");
        ctx.output.println("");
        let rows: Vec<Vec<String>> = results
            .iter()
            .map(|result| {
                let reason = result
                    .reasons
                    .first()
                    .map(|reason| reason.message.clone())
                    .unwrap_or_else(|| "All requirements satisfied".to_string());
                vec![
                    result.tool_id.clone(),
                    result.status.as_str().to_string(),
                    reason,
                ]
            })
            .collect();
        ctx.output
            .println(format_table(&["TOOL", "STATUS", "REASON"], &rows).trim_end());
        return Ok(ExitCode::Success);
    }

    let id = crate::util::validate_tool_id(target)?;
    let definition = registry.get_definition(&id)?.clone();

    // One detection per invocation (§45).
    let snapshot = EnvironmentSnapshot::detect();
    let result = engine.evaluate(&snapshot, &definition);

    if ctx.output.config().mode == OutputMode::Json {
        let data = result_to_json(&result);
        ctx.output.print_json(&crate::context::ok_envelope(data));
        return Ok(ExitCode::Success);
    }

    for line in render_single(ctx, &result, &definition.name) {
        ctx.output.println(&line);
    }
    Ok(ExitCode::Success)
}
