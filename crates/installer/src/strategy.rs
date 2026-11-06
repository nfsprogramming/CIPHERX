//! Installation strategies (Phase 5 §4, §5, §11-§13).
//!
//! One strategy per installation method. Only methods actually implemented
//! execute; every other method returns `INSTALLATION_METHOD_NOT_IMPLEMENTED`
//! rather than pretending success (§5). The Termux strategy speaks directly to
//! the package manager — program from the trusted Termux prefix, argument
//! vector, no shell (§11, §12, §58).

use cipherx_core::error::CipherxError;
use cipherx_registry::InstallMethod;
use std::path::{Path, PathBuf};

use crate::plan::InstallPlan;
use crate::runner::CommandRunner;

/// Output of the install stage, consumed by verification and provenance.
#[derive(Debug, Clone, Default)]
pub struct InstallStageOutput {
    /// Package-manager provided version information, when cheaply available.
    pub version_output: Option<String>,
}

/// One installation method.
pub trait InstallationStrategy {
    fn method(&self) -> InstallMethod;
    /// Executes the installation. Must be idempotent-safe: on failure the
    /// package manager's own transaction is authoritative (§16, §46).
    fn install(&self, plan: &InstallPlan) -> Result<InstallStageOutput, CipherxError>;
}

/// `termux-package` strategy (§11): `pkg install -y <package>` executed by
/// direct argv, with the package manager resolved from the trusted Termux
/// prefix — never from an arbitrary PATH entry or registry value (§12).
pub struct TermuxPackageStrategy<'a> {
    runner: &'a dyn CommandRunner,
    prefix: PathBuf,
}

impl<'a> TermuxPackageStrategy<'a> {
    /// Creates the strategy for an environment with the given Termux prefix.
    pub fn new(runner: &'a dyn CommandRunner, prefix: PathBuf) -> Self {
        Self { runner, prefix }
    }

    /// Resolves the package-manager executable from the trusted prefix (§12).
    pub fn package_manager_path(prefix: &Path) -> Result<PathBuf, CipherxError> {
        let path = prefix.join("bin").join("pkg");
        if path.is_file() {
            Ok(path)
        } else {
            Err(CipherxError::installation(
                "Termux package manager is not available in this environment",
            ))
        }
    }
}

impl InstallationStrategy for TermuxPackageStrategy<'_> {
    fn method(&self) -> InstallMethod {
        InstallMethod::TermuxPackage
    }

    fn install(&self, plan: &InstallPlan) -> Result<InstallStageOutput, CipherxError> {
        let package = plan
            .package
            .clone()
            .ok_or_else(|| CipherxError::installation("termux-package plan has no package name"))?;
        let program = Self::package_manager_path(&self.prefix)?;
        // §11: program + arguments, never a constructed shell string.
        // §13: no upgrade, no unrelated system changes — one package.
        let args = vec!["install".to_string(), "-y".to_string(), package.clone()];

        let output = self.runner.run(&program, &args).map_err(|e| {
            CipherxError::installation(format!(
                "package installation failed: could not execute {}: {e}",
                program.display()
            ))
        })?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            let tail: String = stderr
                .lines()
                .last()
                .unwrap_or("package manager returned an error")
                .to_string();
            return Err(CipherxError::installation(format!(
                "package installation failed for '{package}': {tail}"
            )));
        }
        Ok(InstallStageOutput {
            version_output: None,
        })
    }
}

/// Fallback for methods that exist in the registry enum but are not
/// implemented yet (§5): a truthful refusal, never a simulated success.
pub struct NotImplementedStrategy {
    method: InstallMethod,
}

impl NotImplementedStrategy {
    pub fn new(method: InstallMethod) -> Self {
        Self { method }
    }
}

impl InstallationStrategy for NotImplementedStrategy {
    fn method(&self) -> InstallMethod {
        self.method
    }

    fn install(&self, _plan: &InstallPlan) -> Result<InstallStageOutput, CipherxError> {
        Err(CipherxError::installation(format!(
            "INSTALLATION_METHOD_NOT_IMPLEMENTED: '{}' installation is not implemented in this phase; \
             refusing to pretend success",
            method_name(self.method)
        )))
    }
}

/// Human-readable method name for errors and display.
pub fn method_name(method: InstallMethod) -> &'static str {
    match method {
        InstallMethod::TermuxPackage => "termux-package",
        InstallMethod::OfficialRelease => "official-release",
        InstallMethod::SourceBuild => "source-build",
        InstallMethod::PatchedSource => "patched-source",
        InstallMethod::SystemPackage => "system-package",
        InstallMethod::LabBundle => "lab-bundle",
        InstallMethod::ManualReview => "manual-review",
        InstallMethod::Unsupported => "unsupported",
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use super::*;
    use crate::runner::{fake_output, FakeRunner};
    use cipherx_registry::RootRequirement;

    fn plan(package: &str) -> InstallPlan {
        InstallPlan {
            installation_id: "install_test_1".to_string(),
            tool_id: "nmap".to_string(),
            tool_name: "Nmap".to_string(),
            version: "repository-managed".to_string(),
            method: InstallMethod::TermuxPackage,
            architecture: "aarch64".to_string(),
            dependencies: Vec::new(),
            root_required: RootRequirement::No,
            source: "Termux package repository (termux-packages)".to_string(),
            package: Some(package.to_string()),
            binaries: vec!["nmap".to_string()],
            actions: Vec::new(),
        }
    }

    fn fake_prefix() -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let prefix = dir.path().join("prefix");
        std::fs::create_dir_all(prefix.join("bin")).unwrap();
        std::fs::write(prefix.join("bin").join("pkg"), b"script").unwrap();
        (dir, prefix)
    }

    #[test]
    fn package_manager_comes_from_trusted_prefix() {
        let (_dir, prefix) = fake_prefix();
        let path = TermuxPackageStrategy::package_manager_path(&prefix).unwrap();
        assert!(path.starts_with(&prefix));
        assert!(path.ends_with("bin/pkg"));

        // No prefix, no package manager — a structured failure, not a PATH hunt.
        let empty = tempfile::tempdir().unwrap();
        assert!(TermuxPackageStrategy::package_manager_path(empty.path()).is_err());
    }

    #[test]
    fn install_runs_pkg_with_argv_and_no_shell() {
        let (_dir, prefix) = fake_prefix();
        let runner = FakeRunner::default();
        runner.respond_to("pkg", fake_output(0, "done", ""));
        let strategy = TermuxPackageStrategy::new(&runner, prefix.clone());
        strategy.install(&plan("nmap")).unwrap();

        let invocations = runner.invocations.lock().expect("mutex").clone();
        assert_eq!(invocations.len(), 1);
        let (program, args) = &invocations[0];
        assert_eq!(program, &prefix.join("bin").join("pkg"));
        assert_eq!(
            args,
            &vec!["install".to_string(), "-y".to_string(), "nmap".to_string()]
        );
    }

    #[test]
    fn package_manager_failure_is_structured() {
        let (_dir, prefix) = fake_prefix();
        let runner = FakeRunner::default();
        runner.respond_to("pkg", fake_output(100, "", "E: Unable to locate package"));
        let strategy = TermuxPackageStrategy::new(&runner, prefix);
        let error = strategy.install(&plan("no-such-pkg")).unwrap_err();
        assert!(error.to_string().contains("Unable to locate package"));
    }

    #[test]
    fn unimplemented_methods_refuse_truthfully() {
        let strategy = NotImplementedStrategy {
            method: InstallMethod::OfficialRelease,
        };
        let error = strategy.install(&plan("nmap")).unwrap_err();
        assert!(error
            .to_string()
            .contains("INSTALLATION_METHOD_NOT_IMPLEMENTED"));
    }
}
