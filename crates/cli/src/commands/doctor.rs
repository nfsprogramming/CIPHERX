//! `cipherx doctor` (Phase 2 §11).
//!
//! Reuses the Phase 1 doctor crate for its core/environment/package/storage
//! groups and appends the Phase 2 checks (Python, Java, network availability,
//! permissions) from the CLI side via the `DoctorCheck` contract. Output is
//! human by default, JSON with `--json`; any FAIL exits non-zero.

use super::{CmdResult, Ctx};
use crate::exit_codes::ExitCode;
use crate::output::OutputMode;
use cipherx_doctor::checks::{
    CheckResult, CheckStatus, CoreChecks, DoctorCheck, DoctorContext, DoctorReport,
    EnvironmentChecks, PackageManagerChecks, StorageChecks,
};
use std::net::{SocketAddr, TcpStream};
use std::time::Duration;

/// Python availability check (WARN when missing: optional for many tools).
struct PythonCheck;

impl DoctorCheck for PythonCheck {
    fn id(&self) -> &'static str {
        "python"
    }
    fn category(&self) -> &'static str {
        "Environment"
    }
    fn label(&self) -> &'static str {
        "Python"
    }
    fn run(&self, ctx: &DoctorContext) -> CheckResult {
        if ctx.environment.tools.python {
            CheckResult::pass(self.id(), self.label(), self.category())
        } else {
            CheckResult::warn(
                self.id(),
                self.label(),
                "python/python3 not found in PATH (needed by some tools)",
                self.category(),
            )
        }
    }
}

/// Java availability check (WARN when missing).
struct JavaCheck;

impl DoctorCheck for JavaCheck {
    fn id(&self) -> &'static str {
        "java"
    }
    fn category(&self) -> &'static str {
        "Environment"
    }
    fn label(&self) -> &'static str {
        "Java"
    }
    fn run(&self, ctx: &DoctorContext) -> CheckResult {
        if ctx.environment.tools.java {
            CheckResult::pass(self.id(), self.label(), self.category())
        } else {
            CheckResult::warn(
                self.id(),
                self.label(),
                "java not found in PATH (needed by some tools)",
                self.category(),
            )
        }
    }
}

/// Outbound network availability check (WARN when offline: offline use is valid).
struct NetworkCheck {
    timeout_secs: u64,
}

impl DoctorCheck for NetworkCheck {
    fn id(&self) -> &'static str {
        "network"
    }
    fn category(&self) -> &'static str {
        "Network"
    }
    fn label(&self) -> &'static str {
        "Network availability"
    }
    fn run(&self, _ctx: &DoctorContext) -> CheckResult {
        let address = SocketAddr::from(([1, 1, 1, 1], 80));
        let timeout = Duration::from_secs(self.timeout_secs.max(1));
        if TcpStream::connect_timeout(&address, timeout).is_ok() {
            CheckResult::pass(self.id(), self.label(), self.category())
        } else {
            CheckResult::warn(
                self.id(),
                self.label(),
                format!("no outbound connection within {timeout:?} (offline use is supported)"),
                self.category(),
            )
        }
    }
}

/// CIPHERX directory writability check (FAIL when not writable).
struct PermissionsCheck;

impl DoctorCheck for PermissionsCheck {
    fn id(&self) -> &'static str {
        "permissions"
    }
    fn category(&self) -> &'static str {
        "Storage"
    }
    fn label(&self) -> &'static str {
        "Permissions"
    }
    fn run(&self, ctx: &DoctorContext) -> CheckResult {
        match &ctx.cipherx_home {
            Ok(home) => {
                let probe = home.join(".cipherx-write-probe");
                match std::fs::write(&probe, b"ok").and_then(|_| std::fs::remove_file(&probe)) {
                    Ok(()) => CheckResult::pass(self.id(), self.label(), self.category()),
                    Err(e) => CheckResult::fail(
                        self.id(),
                        self.label(),
                        format!("cannot write to {}: {e}", home.display()),
                        self.category(),
                    ),
                }
            }
            Err(e) => CheckResult::fail(self.id(), self.label(), e.to_string(), self.category()),
        }
    }
}

fn status_text(status: CheckStatus) -> &'static str {
    match status {
        CheckStatus::Pass => "PASS",
        CheckStatus::Warn => "WARN",
        CheckStatus::Fail => "FAIL",
        CheckStatus::Skipped => "SKIPPED",
    }
}

/// Environment snapshot check (Phase 4 §34): detection must produce a usable
/// snapshot for the running host.
struct EnvironmentDetectorCheck;

impl DoctorCheck for EnvironmentDetectorCheck {
    fn id(&self) -> &'static str {
        "environment-detector"
    }
    fn category(&self) -> &'static str {
        "Compatibility"
    }
    fn label(&self) -> &'static str {
        "Environment detector"
    }
    fn run(&self, _ctx: &DoctorContext) -> CheckResult {
        let snapshot = cipherx_compatibility::EnvironmentSnapshot::detect();
        if snapshot.operating_system == cipherx_compat_unknown_os() {
            CheckResult::warn(
                self.id(),
                self.label(),
                "operating system could not be identified",
                self.category(),
            )
        } else {
            CheckResult::pass(self.id(), self.label(), self.category())
        }
    }
}

fn cipherx_compat_unknown_os() -> cipherx_compatibility::OsKind {
    cipherx_compatibility::OsKind::Unknown
}

/// Registry loader check: the canonical registry must load cleanly.
struct RegistryLoaderCheck;

impl DoctorCheck for RegistryLoaderCheck {
    fn id(&self) -> &'static str {
        "registry-loader"
    }
    fn category(&self) -> &'static str {
        "Compatibility"
    }
    fn label(&self) -> &'static str {
        "Registry loader"
    }
    fn run(&self, _ctx: &DoctorContext) -> CheckResult {
        use cipherx_registry::ToolRegistry;
        match cipherx_registry::load_embedded() {
            Ok(registry) => CheckResult::pass(
                self.id(),
                format!("{} ({} tools)", self.label(), registry.count()),
                self.category(),
            ),
            Err(e) => CheckResult::fail(self.id(), self.label(), e.to_string(), self.category()),
        }
    }
}

/// Compatibility engine smoke check: evaluation must produce a valid status.
struct CompatibilityEngineCheck;

impl DoctorCheck for CompatibilityEngineCheck {
    fn id(&self) -> &'static str {
        "compatibility-engine"
    }
    fn category(&self) -> &'static str {
        "Compatibility"
    }
    fn label(&self) -> &'static str {
        "Compatibility engine"
    }
    fn run(&self, _ctx: &DoctorContext) -> CheckResult {
        let snapshot = cipherx_compatibility::EnvironmentSnapshot::detect();
        let result = cipherx_compatibility::CompatibilityEngine
            .evaluate(&snapshot, &doctor_probe_definition());
        let status = result.status.as_str();
        let valid = [
            "READY",
            "PATCH_REQUIRED",
            "LIMITED",
            "ROOT_REQUIRED",
            "HARDWARE_REQUIRED",
            "UNSUPPORTED",
            "LICENSE_REVIEW_REQUIRED",
        ]
        .contains(&status);
        if valid {
            CheckResult::pass(
                self.id(),
                format!("{} (probe: {status})", self.label()),
                self.category(),
            )
        } else {
            CheckResult::fail(
                self.id(),
                self.label(),
                format!("engine produced unknown status '{status}'"),
                self.category(),
            )
        }
    }
}

/// Minimal built-in definition used to smoke-test the engine without touching
/// the registry.
fn doctor_probe_definition() -> cipherx_registry::ToolDefinition {
    cipherx_registry::ToolDefinition {
        id: cipherx_registry::ToolId::from_validated("doctor-probe")
            .unwrap_or_else(|_| cipherx_registry::ToolId("doctor-probe".to_string())),
        name: "Doctor probe".to_string(),
        description: "Built-in compatibility smoke test".to_string(),
        category: "core".to_string(),
        license: cipherx_registry::License {
            spdx: Some("MIT".to_string()),
            status: None,
        },
        source: cipherx_registry::Source {
            kind: cipherx_registry::SourceType::BundledLab,
            repository: None,
            homepage: None,
            documentation: None,
            release: None,
        },
        platform: cipherx_registry::Platform {
            android: true,
            termux: Some(cipherx_registry::TermuxSupport::Native),
            linux: true,
            windows: true,
            architecture: Vec::new(),
        },
        requirements: Default::default(),
        dependencies: Default::default(),
        installation: cipherx_registry::Installation {
            method: cipherx_registry::InstallMethod::Unsupported,
            package: None,
            release: None,
            notes: None,
        },
        execution: Default::default(),
        update: cipherx_registry::UpdateModel {
            method: cipherx_registry::UpdateMethod::None,
        },
        verification: None,
        integrity: None,
        security: Default::default(),
        usage: Default::default(),
        compatibility: Default::default(),
        aliases: Vec::new(),
        tags: Vec::new(),
        provenance: None,
    }
}

fn build_report(ctx: &Ctx) -> DoctorReport {
    let doctor_ctx = DoctorContext {
        environment: ctx.environment.clone(),
        cipherx_home: cipherx_core::paths::cipherx_home(),
        config_exists: matches!(ctx.config_origin, crate::context::ConfigOrigin::File(_)),
        database_exists: cipherx_core::paths::database_path()
            .map(|p| p.exists())
            .unwrap_or(false),
    };

    let mut checks = Vec::new();
    checks.extend(CoreChecks::run(&doctor_ctx));
    checks.extend(EnvironmentChecks::run(&doctor_ctx));
    checks.extend(PackageManagerChecks::run(&doctor_ctx));
    checks.extend(StorageChecks::run(&doctor_ctx));
    checks.push(PythonCheck.run(&doctor_ctx));
    checks.push(JavaCheck.run(&doctor_ctx));
    checks.push(
        NetworkCheck {
            timeout_secs: ctx.config.network.timeout_secs,
        }
        .run(&doctor_ctx),
    );
    checks.push(PermissionsCheck.run(&doctor_ctx));
    checks.push(EnvironmentDetectorCheck.run(&doctor_ctx));
    checks.push(RegistryLoaderCheck.run(&doctor_ctx));
    checks.push(CompatibilityEngineCheck.run(&doctor_ctx));
    DoctorReport::new(checks)
}

/// Runs the doctor command.
/// Evaluates all registered tools (Phase 4 §34 `doctor --tools`).
fn evaluate_all_tools() -> Result<Vec<cipherx_compatibility::CompatibilityResult>, String> {
    use cipherx_registry::ToolRegistry;
    let mut registry = cipherx_registry::InMemoryRegistry::new();
    registry
        .load()
        .map_err(|e| format!("registry load failed: {e}"))?;
    let definitions: Vec<_> = registry
        .list_definitions()
        .map_err(|e| format!("registry listing failed: {e}"))?
        .into_iter()
        .cloned()
        .collect();
    let snapshot = cipherx_compatibility::EnvironmentSnapshot::detect();
    Ok(cipherx_compatibility::CompatibilityEngine.evaluate_all(&snapshot, &definitions))
}

/// Runs the doctor command. `include_tools` performs tool-level compatibility
/// checks (§34: optional — off by default so doctor stays cheap).
pub fn run(ctx: &Ctx, include_tools: bool) -> CmdResult {
    let report = build_report(ctx);
    let tool_results = if include_tools {
        Some(evaluate_all_tools())
    } else {
        None
    };

    if ctx.output.config().mode == OutputMode::Json {
        let checks: Vec<serde_json::Value> = report
            .checks
            .iter()
            .map(|check| {
                let mut entry = serde_json::json!({
                    "id": check.id,
                    "label": check.label,
                    "status": status_text(check.status),
                    "category": check.category,
                });
                if let Some(detail) = &check.detail {
                    entry["detail"] = serde_json::Value::String(detail.clone());
                }
                entry
            })
            .collect();
        let count = |want: CheckStatus| report.checks.iter().filter(|c| c.status == want).count();
        let mut data = serde_json::json!({
            "checks": checks,
            "summary": {
                "pass": count(CheckStatus::Pass),
                "warn": count(CheckStatus::Warn),
                "fail": count(CheckStatus::Fail),
                "skipped": count(CheckStatus::Skipped),
            }
        });
        if let Some(results) = &tool_results {
            match results {
                Ok(results) => {
                    let tools: Vec<serde_json::Value> = results
                        .iter()
                        .map(|result| {
                            serde_json::json!({
                                "tool_id": result.tool_id,
                                "status": result.status.as_str(),
                            })
                        })
                        .collect();
                    data["tools"] = serde_json::Value::Array(tools);
                }
                Err(error) => {
                    data["tools_error"] = serde_json::Value::String(error.clone());
                }
            }
        }
        ctx.output.print_json(&crate::context::ok_envelope(data));
    } else {
        let rendered = cipherx_doctor::checks::render_report(&report);
        ctx.output.println(rendered.trim_end());
        if let Some(results) = &tool_results {
            match results {
                Ok(results) => {
                    ctx.output.println("Tool compatibility");
                    for result in results {
                        ctx.output.println(&format!(
                            "  {} {}",
                            result.tool_id,
                            result.status.as_str()
                        ));
                    }
                    ctx.output.println("");
                }
                Err(error) => {
                    ctx.output.println("Tool compatibility");
                    ctx.output.println(&format!("  ✗ {error}"));
                    ctx.output.println("");
                }
            }
        }
    }

    if report.has_failures() {
        // The report itself already shows which checks failed; the exit code
        // carries the failure signal for automation (documented, §11).
        Ok(ExitCode::GeneralError)
    } else {
        Ok(ExitCode::Success)
    }
}
