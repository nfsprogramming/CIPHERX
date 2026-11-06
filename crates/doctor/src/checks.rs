use cipherx_core::env::{Environment, EnvironmentKind, EnvironmentProvider, PackageManager};
use cipherx_core::paths;

/// Status of a single doctor check.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CheckStatus {
    Pass,
    Warn,
    Fail,
    Skipped,
}

/// Result of a single doctor check.
#[derive(Debug, Clone)]
pub struct CheckResult {
    pub id: &'static str,
    pub label: String,
    pub status: CheckStatus,
    pub detail: Option<String>,
    pub category: &'static str,
}

impl CheckResult {
    pub fn pass(id: &'static str, label: impl Into<String>, category: &'static str) -> Self {
        Self {
            id,
            label: label.into(),
            status: CheckStatus::Pass,
            detail: None,
            category,
        }
    }
    pub fn warn(
        id: &'static str,
        label: impl Into<String>,
        detail: impl Into<String>,
        category: &'static str,
    ) -> Self {
        Self {
            id,
            label: label.into(),
            status: CheckStatus::Warn,
            detail: Some(detail.into()),
            category,
        }
    }
    pub fn fail(
        id: &'static str,
        label: impl Into<String>,
        detail: impl Into<String>,
        category: &'static str,
    ) -> Self {
        Self {
            id,
            label: label.into(),
            status: CheckStatus::Fail,
            detail: Some(detail.into()),
            category,
        }
    }
    pub fn skipped(
        id: &'static str,
        label: impl Into<String>,
        reason: impl Into<String>,
        category: &'static str,
    ) -> Self {
        Self {
            id,
            label: label.into(),
            status: CheckStatus::Skipped,
            detail: Some(reason.into()),
            category,
        }
    }
}

/// Context passed to doctor checks.
#[derive(Debug)]
pub struct DoctorContext {
    pub environment: Environment,
    pub cipherx_home: Result<std::path::PathBuf, cipherx_core::error::CipherxError>,
    pub config_exists: bool,
    pub database_exists: bool,
}

impl DoctorContext {
    pub fn new(provider: &dyn EnvironmentProvider) -> Self {
        let environment = provider.environment();
        let cipherx_home = paths::cipherx_home();
        let config_exists = paths::config_path().map(|p| p.exists()).unwrap_or(false);
        let database_exists = paths::database_path().map(|p| p.exists()).unwrap_or(false);
        Self {
            environment,
            cipherx_home,
            config_exists,
            database_exists,
        }
    }
}

/// Trait for a single doctor check.
pub trait DoctorCheck: Send + Sync {
    fn id(&self) -> &'static str;
    fn category(&self) -> &'static str;
    fn label(&self) -> &'static str;
    fn run(&self, ctx: &DoctorContext) -> CheckResult;
}

/// Doctor report containing all check results.
#[derive(Debug, Clone)]
pub struct DoctorReport {
    pub checks: Vec<CheckResult>,
}

impl DoctorReport {
    pub fn new(checks: Vec<CheckResult>) -> Self {
        Self { checks }
    }

    pub fn by_category(&self) -> std::collections::HashMap<&'static str, Vec<&CheckResult>> {
        let mut map = std::collections::HashMap::new();
        for check in &self.checks {
            map.entry(check.id).or_insert_with(Vec::new).push(check);
        }
        map
    }

    pub fn has_failures(&self) -> bool {
        self.checks.iter().any(|c| c.status == CheckStatus::Fail)
    }
}

/// Renders a doctor report to a human-readable string.
pub fn render_report(report: &DoctorReport) -> String {
    use std::fmt::Write;
    let mut out = String::new();
    writeln!(out, "CIPHERX DOCTOR\n").unwrap();

    let mut categories: std::collections::BTreeMap<&'static str, Vec<&CheckResult>> =
        std::collections::BTreeMap::new();
    for check in &report.checks {
        categories.entry(check.category).or_default().push(check);
    }

    for (category, checks) in categories {
        writeln!(out, "{category}").unwrap();
        for check in checks {
            let symbol = match check.status {
                CheckStatus::Pass => "✓",
                CheckStatus::Warn => "!",
                CheckStatus::Fail => "✗",
                CheckStatus::Skipped => "-",
            };
            if let Some(detail) = &check.detail {
                writeln!(out, "  {symbol} {} ({})", check.label, detail).unwrap();
            } else {
                writeln!(out, "  {symbol} {}", check.label).unwrap();
            }
        }
        writeln!(out).unwrap();
    }
    out
}

/// Core checks that run on every doctor invocation.
pub struct CoreChecks;

impl CoreChecks {
    pub fn run(ctx: &DoctorContext) -> Vec<CheckResult> {
        let mut results = Vec::new();

        // CIPHERX executable
        results.push(CheckResult::pass(
            "executable",
            "CIPHERX executable",
            "Core",
        ));

        // Configuration
        if ctx.config_exists {
            results.push(CheckResult::pass("config", "Configuration", "Core"));
        } else {
            results.push(CheckResult::warn(
                "config",
                "Configuration",
                "using defaults (config.toml not found)",
                "Core",
            ));
        }

        // Logging (always pass if we're running)
        results.push(CheckResult::pass("logging", "Logging", "Core"));

        results
    }
}

/// Environment checks.
pub struct EnvironmentChecks;

impl EnvironmentChecks {
    pub fn run(ctx: &DoctorContext) -> Vec<CheckResult> {
        let mut results = Vec::new();
        let env = &ctx.environment;

        // Termux detection
        match env.environment_kind {
            EnvironmentKind::Termux => results.push(CheckResult::pass(
                "termux",
                "Termux detected",
                "Environment",
            )),
            EnvironmentKind::Standard => results.push(CheckResult::warn(
                "termux",
                "Termux not detected",
                format!("Running on {}", env.os),
                "Environment",
            )),
        }

        // Architecture
        results.push(CheckResult::pass(
            "architecture",
            format!("Architecture detected: {}", env.architecture),
            "Environment",
        ));

        // PATH
        if env.path_configured {
            results.push(CheckResult::pass("path", "PATH available", "Environment"));
        } else {
            results.push(CheckResult::fail(
                "path",
                "PATH not configured",
                "PATH environment variable not set",
                "Environment",
            ));
        }

        // Git
        if env.tools.git {
            results.push(CheckResult::pass("git", "Git available", "Environment"));
        } else {
            results.push(CheckResult::fail(
                "git",
                "Git not available",
                "git executable not found in PATH",
                "Environment",
            ));
        }

        results
    }
}

/// Package manager checks.
pub struct PackageManagerChecks;

impl PackageManagerChecks {
    pub fn run(ctx: &DoctorContext) -> Vec<CheckResult> {
        let mut results = Vec::new();
        let env = &ctx.environment;

        match env.tools.pkg_manager {
            PackageManager::Pkg => {
                results.push(CheckResult::pass("pkg", "pkg available", "Package Manager"))
            }
            PackageManager::Apt => {
                results.push(CheckResult::pass("pkg", "apt available", "Package Manager"))
            }
            PackageManager::Dnf => {
                results.push(CheckResult::pass("pkg", "dnf available", "Package Manager"))
            }
            PackageManager::Pacman => results.push(CheckResult::pass(
                "pkg",
                "pacman available",
                "Package Manager",
            )),
            PackageManager::Brew => results.push(CheckResult::pass(
                "pkg",
                "brew available",
                "Package Manager",
            )),
            PackageManager::Other(ref name) => results.push(CheckResult::warn(
                "pkg",
                format!("Package manager: {name}"),
                "non-standard manager",
                "Package Manager",
            )),
            PackageManager::None => results.push(CheckResult::fail(
                "pkg",
                "No package manager available",
                "no known package manager found in PATH",
                "Package Manager",
            )),
        }

        results
    }
}

/// Storage checks.
pub struct StorageChecks;

impl StorageChecks {
    pub fn run(ctx: &DoctorContext) -> Vec<CheckResult> {
        let mut results = Vec::new();

        match &ctx.cipherx_home {
            Ok(home) => {
                results.push(CheckResult::pass("home", "Home directory", "Storage"));
                if home.exists() && home.is_dir() {
                    results.push(CheckResult::pass(
                        "dir",
                        "Writable CIPHERX directory",
                        "Storage",
                    ));
                } else {
                    results.push(CheckResult::warn(
                        "dir",
                        "CIPHERX directory not yet created",
                        "will be created on first run",
                        "Storage",
                    ));
                }
            }
            Err(e) => {
                results.push(CheckResult::fail(
                    "home",
                    "Home directory unavailable",
                    e.to_string(),
                    "Storage",
                ));
                results.push(CheckResult::fail(
                    "dir",
                    "CIPHERX directory unavailable",
                    e.to_string(),
                    "Storage",
                ));
            }
        }

        results
    }
}

/// Runs all doctor checks and returns a report.
pub fn run_doctor_checks(provider: &dyn EnvironmentProvider) -> DoctorReport {
    let ctx = DoctorContext::new(provider);
    let mut all_checks = Vec::new();

    all_checks.extend(CoreChecks::run(&ctx));
    all_checks.extend(EnvironmentChecks::run(&ctx));
    all_checks.extend(PackageManagerChecks::run(&ctx));
    all_checks.extend(StorageChecks::run(&ctx));

    DoctorReport::new(all_checks)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use super::*;
    use cipherx_core::env::SystemEnvironmentProvider;

    #[test]
    fn test_render_report() {
        let provider = SystemEnvironmentProvider;
        let report = run_doctor_checks(&provider);
        let rendered = render_report(&report);
        assert!(rendered.starts_with("CIPHERX DOCTOR"));
        assert!(rendered.contains("Core"));
        assert!(rendered.contains("Environment"));
        assert!(rendered.contains("Package Manager"));
        assert!(rendered.contains("Storage"));
    }

    #[test]
    fn test_check_result_helpers() {
        let pass = CheckResult::pass("id", "label", "Test");
        assert_eq!(pass.status, CheckStatus::Pass);
        let warn = CheckResult::warn("id", "label", "detail", "Test");
        assert_eq!(warn.status, CheckStatus::Warn);
        assert!(warn.detail.is_some());
        let fail = CheckResult::fail("id", "label", "detail", "Test");
        assert_eq!(fail.status, CheckStatus::Fail);
    }

    #[test]
    fn test_doctor_context_creation() {
        let provider = SystemEnvironmentProvider;
        let ctx = DoctorContext::new(&provider);
        assert!(!ctx.environment.os.is_empty());
    }
}
