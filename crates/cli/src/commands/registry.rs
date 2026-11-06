//! `cipherx registry validate` (Phase 3 §30, §31).
//!
//! Validates the canonical embedded registry — schema version, category set,
//! per-tool field constraints, dependency graph — and reports every issue.
//! Errors make the command exit non-zero (fail closed); warnings do not.

use super::{CmdResult, Ctx};
use crate::exit_codes::ExitCode;
use crate::output::OutputMode;
use cipherx_registry::{Severity, ToolRegistry, ValidationReport};

fn report_to_json(report: &ValidationReport) -> serde_json::Value {
    serde_json::json!({
        "valid": report.is_valid(),
        "tool_count": report.tool_count,
        "category_count": report.category_count,
        "errors": report.error_count(),
        "warnings": report.warning_count(),
        "issues": report.issues,
    })
}

fn render_human(report: &ValidationReport, registry_version: &str) -> Vec<String> {
    let mut lines = vec![
        "CIPHERX REGISTRY VALIDATION".to_string(),
        "".to_string(),
        format!("Registry version  {registry_version}"),
        format!("Tools             {}", report.tool_count),
        format!("Categories        {}", report.category_count),
        format!(
            "Status            {}",
            if report.is_valid() {
                "VALID"
            } else {
                "INVALID"
            }
        ),
        "".to_string(),
    ];

    if report.issues.is_empty() {
        lines.push("No issues found.".to_string());
        return lines;
    }

    for severity in [Severity::Error, Severity::Warning] {
        let issues: Vec<&cipherx_registry::ValidationIssue> = report
            .issues
            .iter()
            .filter(|issue| issue.severity == severity)
            .collect();
        if issues.is_empty() {
            continue;
        }
        let label = match severity {
            Severity::Error => "ERRORS",
            Severity::Warning => "WARNINGS",
        };
        lines.push(format!("{label} ({})", issues.len()));
        for issue in issues {
            let tool = issue
                .tool
                .as_deref()
                .map(|t| format!("{t}: "))
                .unwrap_or_default();
            lines.push(format!("  [{}] {}{}", issue.code, tool, issue.message));
        }
        lines.push("".to_string());
    }
    lines
}

/// Runs the registry validate command.
pub fn run(ctx: &Ctx) -> CmdResult {
    let report = cipherx_registry::validate_embedded();
    let registry_version = {
        // The registry version comes from the manifest; loading a valid
        // registry is the cheapest way to surface it for display.
        match cipherx_registry::load_embedded() {
            Ok(registry) => registry.registry_version().to_string(),
            Err(_) => "unknown".to_string(),
        }
    };

    if ctx.output.config().mode == OutputMode::Json {
        let mut envelope = crate::context::ok_envelope(report_to_json(&report));
        envelope["data"]["registry_version"] = serde_json::Value::String(registry_version.clone());
        ctx.output.print_json(&envelope);
    } else {
        for line in render_human(&report, &registry_version) {
            ctx.output.println(&line);
        }
    }

    if report.is_valid() {
        Ok(ExitCode::Success)
    } else {
        Ok(ExitCode::GeneralError)
    }
}
