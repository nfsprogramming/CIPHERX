//! Post-installation verification (Phase 5 §49-§52).
//!
//! Verification actually executes the installed binary — from its resolved
//! installation location, never through a PATH search (§50) — and checks that
//! the verification command exits successfully with output. An installation
//! that has not passed verification is never recorded as installed.

use cipherx_core::error::CipherxError;
use cipherx_registry::ToolDefinition;
use std::path::{Path, PathBuf};

use crate::runner::CommandRunner;

/// Result of verifying one installation.
#[derive(Debug, Clone, serde::Serialize)]
pub struct VerificationReport {
    /// The primary binary that was executed.
    pub binary: String,
    /// The resolved installation path it was executed from (§50).
    pub binary_path: String,
    /// First line of the verification command output (usually the version).
    pub version_output: Option<String>,
}

/// Executes the verification stage for a tool installed under `prefix`.
pub struct Verifier<'a> {
    runner: &'a dyn CommandRunner,
    prefix: &'a Path,
}

impl<'a> Verifier<'a> {
    pub fn new(runner: &'a dyn CommandRunner, prefix: &'a Path) -> Self {
        Self { runner, prefix }
    }

    /// The bin directory of the installation environment. Package-manager
    /// ownership is respected — CIPHERX never invents install locations (§27).
    pub fn bin_dir(prefix: &Path) -> PathBuf {
        prefix.join("bin")
    }

    /// Resolves and checks a single binary inside the installation prefix.
    pub fn resolve_binary(prefix: &Path, binary: &str) -> Result<PathBuf, CipherxError> {
        if binary.is_empty()
            || binary.contains('/')
            || binary.contains('\\')
            || binary.starts_with('.')
        {
            return Err(CipherxError::installation(format!(
                "refusing to verify unsafe binary name '{binary}'"
            )));
        }
        let path = Self::bin_dir(prefix).join(binary);
        if !path.is_file() {
            return Err(CipherxError::installation(format!(
                "verification failed: binary '{}' not found at {}",
                binary,
                path.display()
            )));
        }
        // Executability (§49): on Unix check the permission bits; on Windows
        // the file existing in the bin directory is the meaningful check.
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&path)
                .map_err(|e| {
                    CipherxError::installation(format!(
                        "verification failed: cannot stat {}: {e}",
                        path.display()
                    ))
                })?
                .permissions()
                .mode();
            if mode & 0o111 == 0 {
                return Err(CipherxError::installation(format!(
                    "verification failed: binary '{}' is not executable",
                    binary
                )));
            }
        }
        Ok(path)
    }

    /// Runs the full verification stage (§49).
    pub fn verify(&self, definition: &ToolDefinition) -> Result<VerificationReport, CipherxError> {
        let binaries = &definition.execution.binaries;
        if binaries.is_empty() {
            return Err(CipherxError::installation(
                "verification failed: registry entry declares no binaries",
            ));
        }
        let primary = &binaries[0];
        let primary_path = Self::resolve_binary(self.prefix, primary)?;

        // Secondary binaries: existence is sufficient; the primary binary is
        // actually executed (§49: do not verify only by checking a file).
        for binary in binaries.iter().skip(1) {
            Self::resolve_binary(self.prefix, binary)?;
        }

        let version_flag = definition
            .verification
            .as_ref()
            .and_then(|v| v.version_flag.clone())
            .unwrap_or_else(|| "--version".to_string());

        let output = self
            .runner
            .run(&primary_path, std::slice::from_ref(&version_flag))
            .map_err(|e| {
                CipherxError::installation(format!(
                    "verification failed: could not execute {}: {e}",
                    primary_path.display()
                ))
            })?;

        if !output.status.success() {
            return Err(CipherxError::installation(format!(
                "verification failed: '{} {version_flag}' exited with {}",
                primary,
                output
                    .status
                    .code()
                    .map(|c| c.to_string())
                    .unwrap_or_else(|| "signal".to_string())
            )));
        }

        let stdout = String::from_utf8_lossy(&output.stdout);
        let combined = if stdout.trim().is_empty() {
            String::from_utf8_lossy(&output.stderr)
        } else {
            stdout
        };
        let first_line = combined
            .lines()
            .next()
            .map(str::trim)
            .filter(|l| !l.is_empty());
        match first_line {
            Some(line) => Ok(VerificationReport {
                binary: primary.clone(),
                binary_path: primary_path.display().to_string(),
                version_output: Some(line.to_string()),
            }),
            None => Err(CipherxError::installation(
                "verification failed: verification command produced no output",
            )),
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use super::*;
    use crate::plan::validate_package_name;
    use crate::runner::{fake_output, FakeRunner};
    use cipherx_registry::{
        Dependencies, Execution, InstallMethod, Installation, License, Source, SourceType, ToolId,
        UpdateMethod, UpdateModel,
    };

    fn definition(binary: &str, version_flag: Option<&str>) -> ToolDefinition {
        ToolDefinition {
            id: ToolId::from_validated("nmap").unwrap(),
            name: "Nmap".to_string(),
            description: "test".to_string(),
            category: "network".to_string(),
            license: License {
                spdx: Some("GPL-2.0-only".to_string()),
                status: None,
            },
            source: Source {
                kind: SourceType::TermuxPackage,
                repository: None,
                homepage: None,
                documentation: None,
                release: None,
            },
            platform: Default::default(),
            requirements: Default::default(),
            dependencies: Dependencies::default(),
            installation: Installation {
                method: InstallMethod::TermuxPackage,
                package: Some("nmap".to_string()),
                release: None,
                notes: None,
            },
            execution: Execution {
                binaries: vec![binary.to_string()],
                args: Vec::new(),
            },
            update: UpdateModel {
                method: UpdateMethod::TermuxPackage,
            },
            verification: Some(cipherx_registry::Verification {
                binary: Some(binary.to_string()),
                version_flag: version_flag.map(str::to_string),
            }),
            integrity: None,
            security: Default::default(),
            usage: Default::default(),
            compatibility: Default::default(),
            aliases: Vec::new(),
            tags: Vec::new(),
            provenance: None,
        }
    }

    fn prefix_with(binary_name: &str) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let bin = dir.path().join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        let path = bin.join(binary_name);
        std::fs::write(&path, b"#!/bin/sh\n").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        dir
    }

    #[test]
    fn verification_executes_the_resolved_binary() {
        let dir = prefix_with("nmap");
        let runner = FakeRunner::default();
        runner.respond_to("nmap", fake_output(0, "Nmap version 7.94\n", ""));
        let verifier = Verifier::new(&runner, dir.path());
        let report = verifier
            .verify(&definition("nmap", Some("--version")))
            .unwrap();
        assert_eq!(report.binary, "nmap");
        assert!(report.binary_path.contains("bin"));
        assert_eq!(report.version_output.as_deref(), Some("Nmap version 7.94"));

        // The executed program is the prefix-qualified path (§50), not a PATH
        // search result.
        let invocations = runner.invocations.lock().expect("mutex").clone();
        assert_eq!(invocations.len(), 1);
        assert!(invocations[0].0.starts_with(dir.path().join("bin")));
        assert_eq!(invocations[0].1, vec!["--version".to_string()]);
    }

    #[test]
    fn missing_binary_fails_verification() {
        let dir = tempfile::tempdir().unwrap();
        let runner = FakeRunner::default();
        let verifier = Verifier::new(&runner, dir.path());
        let error = verifier.verify(&definition("ghost", None)).unwrap_err();
        assert!(error.to_string().contains("not found"));
    }

    #[test]
    fn failing_verification_command_is_a_failure() {
        let dir = prefix_with("nmap");
        let runner = FakeRunner::default();
        runner.respond_to("nmap", fake_output(2, "", "boom"));
        let verifier = Verifier::new(&runner, dir.path());
        let error = verifier.verify(&definition("nmap", None)).unwrap_err();
        assert!(error.to_string().contains("exited with 2"));
    }

    #[test]
    fn empty_verification_output_is_a_failure() {
        let dir = prefix_with("nmap");
        let runner = FakeRunner::default();
        runner.respond_to("nmap", fake_output(0, "", ""));
        let verifier = Verifier::new(&runner, dir.path());
        let error = verifier.verify(&definition("nmap", None)).unwrap_err();
        assert!(error.to_string().contains("no output"));
    }

    #[test]
    fn unsafe_binary_names_are_rejected() {
        assert!(Verifier::resolve_binary(Path::new("/x"), "../evil").is_err());
        assert!(Verifier::resolve_binary(Path::new("/x"), "a/b").is_err());
        assert!(Verifier::resolve_binary(Path::new("/x"), "").is_err());
        // Package names share the same strictness for argv safety (§58).
        assert!(validate_package_name("pkg;rm").is_err());
    }
}
