//! `cipherx info` (Phase 2 §14, Phase 3 §38-§39).
//!
//! Renders the full registry definition for a tool. Unknown fields display
//! "Unknown"; nothing is invented. Unknown tools exit with TOOL_NOT_FOUND.
//! With `--json` the complete definition is returned (§39).

use super::{open_registry, CmdResult, Ctx};
use crate::exit_codes::ExitCode;
use crate::output::OutputMode;
use crate::util::validate_tool_id;
use cipherx_registry::{
    InstallMethod, RootRequirement, SourceType, TermuxSupport, ToolRegistry, UpdateMethod,
    UsageMode,
};

fn source_text(kind: SourceType) -> &'static str {
    match kind {
        SourceType::TermuxPackage => "Termux package",
        SourceType::OfficialRelease => "Official release",
        SourceType::OfficialSource => "Official source",
        SourceType::TermuxPatchedSource => "Termux-patched source",
        SourceType::SystemPackage => "System package",
        SourceType::BundledLab => "Bundled lab",
        SourceType::Unsupported => "Unsupported",
    }
}

fn field(value: &Option<String>) -> String {
    value.clone().unwrap_or_else(|| "Unknown".to_string())
}

fn root_text(root: RootRequirement, condition: &Option<String>) -> String {
    match root {
        RootRequirement::No => "No".to_string(),
        RootRequirement::Yes => "Yes".to_string(),
        RootRequirement::Conditional => match condition {
            Some(condition) => format!("Conditional — {condition}"),
            None => "Conditional".to_string(),
        },
    }
}

fn install_text(method: InstallMethod, package: &Option<String>) -> String {
    match (method, package) {
        (InstallMethod::TermuxPackage, Some(package)) => {
            format!("Termux package ({package})")
        }
        (method, _) => match method {
            InstallMethod::OfficialRelease => "Official release".to_string(),
            InstallMethod::SourceBuild => "Source build".to_string(),
            InstallMethod::PatchedSource => "Patched source".to_string(),
            InstallMethod::SystemPackage => "System package".to_string(),
            InstallMethod::LabBundle => "Lab bundle".to_string(),
            InstallMethod::ManualReview => "Manual review".to_string(),
            InstallMethod::Unsupported | InstallMethod::TermuxPackage => "Unsupported".to_string(),
        },
    }
}

fn update_text(method: UpdateMethod) -> &'static str {
    match method {
        UpdateMethod::TermuxPackage => "Termux package",
        UpdateMethod::UpstreamRelease => "Upstream release",
        UpdateMethod::SourceBuild => "Source build",
        UpdateMethod::ManualReview => "Manual review",
        UpdateMethod::None => "None defined",
    }
}

fn usage_text(mode: UsageMode) -> &'static str {
    match mode {
        UsageMode::General => "General",
        UsageMode::Lab => "Lab only",
        UsageMode::AwarenessSimulation => "Awareness simulation",
        UsageMode::Defensive => "Defensive",
    }
}

/// Runs the info command.
pub fn run(ctx: &Ctx, tool: &str) -> CmdResult {
    let id = validate_tool_id(tool)?;
    let registry = open_registry()?;
    let definition = registry.get_definition(&id)?.clone();

    if ctx.output.config().mode == OutputMode::Json {
        let data = serde_json::json!({ "tool": definition });
        ctx.output.print_json(&crate::context::ok_envelope(data));
        return Ok(ExitCode::Success);
    }

    let termux = match definition.platform.termux {
        Some(TermuxSupport::Native) => "Native".to_string(),
        Some(TermuxSupport::Patched) => "Patched".to_string(),
        Some(TermuxSupport::SourceBuild) => "Source build".to_string(),
        Some(TermuxSupport::Limited) => "Limited".to_string(),
        Some(TermuxSupport::Unsupported) => "Unsupported".to_string(),
        None => "Unknown".to_string(),
    };
    let hardware = if definition.requirements.hardware.is_empty() {
        "None".to_string()
    } else {
        definition.requirements.hardware.join(", ")
    };
    let mut dependencies = Vec::new();
    if !definition.dependencies.runtime.is_empty() {
        dependencies.push(format!(
            "runtime: {}",
            definition.dependencies.runtime.join(", ")
        ));
    }
    if !definition.dependencies.packages.is_empty() {
        dependencies.push(format!(
            "packages: {}",
            definition.dependencies.packages.join(", ")
        ));
    }
    if !definition.dependencies.tools.is_empty() {
        dependencies.push(format!(
            "tools: {}",
            definition
                .dependencies
                .tools
                .iter()
                .map(|t| t.to_string())
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }

    ctx.output.println(&definition.name);
    ctx.output.println("────────────────────────────");
    ctx.output.println("");
    ctx.output
        .println(&format!("ID             {}", definition.id));
    ctx.output
        .println(&format!("Category       {}", definition.category));
    ctx.output
        .println(&format!("Description    {}", definition.description));
    ctx.output.println(&format!(
        "License        {}",
        definition
            .license
            .spdx
            .clone()
            .unwrap_or_else(|| field(&definition.license.status))
    ));
    ctx.output.println(&format!(
        "Source         {}",
        source_text(definition.source.kind)
    ));
    ctx.output.println(&format!(
        "Homepage       {}",
        field(&definition.source.homepage)
    ));
    ctx.output.println(&format!(
        "Architectures  {}",
        if definition.platform.architecture.is_empty() {
            "Unknown".to_string()
        } else {
            definition
                .platform
                .architecture
                .iter()
                .map(|a| a.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        }
    ));
    ctx.output.println(&format!("Termux         {termux}"));
    ctx.output.println(&format!(
        "Root Required  {}",
        root_text(
            definition.requirements.root,
            &definition.requirements.root_condition
        )
    ));
    ctx.output.println(&format!("Hardware       {hardware}"));
    if !dependencies.is_empty() {
        ctx.output
            .println(&format!("Dependencies   {}", dependencies.join("; ")));
    }
    ctx.output.println(&format!(
        "Installation   {}",
        install_text(
            definition.installation.method,
            &definition.installation.package
        )
    ));
    ctx.output.println(&format!(
        "Binary         {}",
        if definition.execution.binaries.is_empty() {
            "Unknown".to_string()
        } else {
            definition.execution.binaries.join(", ")
        }
    ));
    ctx.output.println(&format!(
        "Update         {}",
        update_text(definition.update.method)
    ));
    if let Some(notes) = definition.compatibility.notes.first() {
        ctx.output.println(&format!("Limitations    {notes}"));
    }
    ctx.output.println(&format!(
        "Usage          {}",
        usage_text(definition.usage.mode)
    ));
    ctx.output.println(&format!(
        "Upstream       {}",
        definition
            .provenance
            .as_ref()
            .and_then(|p| p.upstream_project.clone())
            .unwrap_or_else(|| "Unknown".to_string())
    ));

    // Installation state from storage (Phase 5 §56). Registry availability is
    // never confused with installation status.
    let record = super::install::open_storage()
        .ok()
        .flatten()
        .and_then(|storage| storage.get_installed(&definition.id.0).ok())
        .flatten();
    match record {
        Some(record) => {
            ctx.output.println("");
            ctx.output.println("Installation");
            ctx.output.println("  Installed    Yes");
            ctx.output.println(&format!(
                "  Version      {}",
                record.version.as_deref().unwrap_or("unknown")
            ));
            ctx.output
                .println(&format!("  Method       {}", record.method));
            ctx.output.println(&format!(
                "  Verified     {}",
                if record.verified_at.is_some() {
                    "Yes"
                } else {
                    "No"
                }
            ));
        }
        None => {
            ctx.output.println("");
            ctx.output.println("Installation");
            ctx.output.println("  Installed    No");
        }
    }
    Ok(ExitCode::Success)
}
