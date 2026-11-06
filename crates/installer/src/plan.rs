//! Installation planning (Phase 5 §6, §41, §58).
//!
//! The plan is created and inspectable before anything modifies the system.
//! Registry values that become process arguments (the package name) are
//! strictly validated here — they can never become shell syntax.

use cipherx_compatibility::EnvironmentSnapshot;
use cipherx_core::error::CipherxError;
use cipherx_registry::{InstallMethod, RootRequirement, ToolDefinition, ToolId};

/// Maximum accepted length for a package name.
pub const MAX_PACKAGE_NAME_LEN: usize = 100;

/// Validates a package name from registry metadata before it may become a
/// process argument (§58: registry values must never become shell syntax).
///
/// Accepts lowercase ASCII letters/digits and `+`, `.`, `-` after the first
/// character — the Termux package-name alphabet. Everything else (whitespace,
/// shell metacharacters, traversal, Unicode) is rejected.
pub fn validate_package_name(raw: &str) -> Result<(), CipherxError> {
    let reject =
        |reason: &str| CipherxError::validation(format!("Invalid package name '{raw}': {reason}"));
    if raw.is_empty() {
        return Err(reject("must not be empty"));
    }
    if raw.len() > MAX_PACKAGE_NAME_LEN {
        return Err(reject(&format!(
            "must be at most {MAX_PACKAGE_NAME_LEN} characters"
        )));
    }
    let first = raw.chars().next().unwrap_or_default();
    if !first.is_ascii_lowercase() && !first.is_ascii_digit() {
        return Err(reject("must start with a lowercase letter or digit"));
    }
    if !raw
        .chars()
        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '+' || c == '.' || c == '-')
    {
        return Err(reject(
            "only lowercase letters, digits, '+', '.' and '-' are allowed",
        ));
    }
    Ok(())
}

/// An inspectable installation plan (§6). Created before any system change;
/// `--dry-run` stops here.
#[derive(Debug, Clone, serde::Serialize)]
pub struct InstallPlan {
    /// Correlation id for logs and history (§71).
    pub installation_id: String,
    pub tool_id: String,
    pub tool_name: String,
    /// Registry v1 catalog entries are repository-managed; version selection
    /// is deferred to the package manager (§41).
    pub version: String,
    pub method: InstallMethod,
    pub architecture: String,
    pub dependencies: Vec<String>,
    pub root_required: RootRequirement,
    /// Human-readable trusted source description (§8, §20).
    pub source: String,
    /// Validated package name for `termux-package` (§11).
    pub package: Option<String>,
    /// Executables the tool provides (verification targets, §49).
    pub binaries: Vec<String>,
    /// The numbered actions this plan will perform.
    pub actions: Vec<String>,
}

/// Builds plans from registry definitions plus the live compatibility result.
pub struct Planner;

impl Planner {
    /// Constructs a plan. Fails on invalid registry metadata rather than
    /// sanitizing it silently.
    pub fn plan(
        definition: &ToolDefinition,
        snapshot: &EnvironmentSnapshot,
        installation_id: String,
    ) -> Result<InstallPlan, CipherxError> {
        let package = match definition.installation.method {
            InstallMethod::TermuxPackage => {
                let package = definition.installation.package.clone().ok_or_else(|| {
                    CipherxError::installation(
                        "registry entry declares method termux-package without a package name",
                    )
                })?;
                validate_package_name(&package)?;
                Some(package)
            }
            _ => definition.installation.package.clone(),
        };

        let mut dependencies = definition.dependencies.runtime.clone();
        dependencies.extend(definition.dependencies.tools.iter().map(|t| t.to_string()));

        let source = match definition.installation.method {
            InstallMethod::TermuxPackage => {
                format!(
                    "Termux package repository ({})",
                    definition
                        .source
                        .repository
                        .clone()
                        .unwrap_or_else(|| "termux-packages".to_string())
                )
            }
            InstallMethod::OfficialRelease => "official upstream release".to_string(),
            InstallMethod::SourceBuild | InstallMethod::PatchedSource => {
                "official upstream source".to_string()
            }
            InstallMethod::SystemPackage => "system package repository".to_string(),
            InstallMethod::LabBundle => "CIPHERX lab bundle".to_string(),
            InstallMethod::ManualReview | InstallMethod::Unsupported => {
                "not available (method not supported)".to_string()
            }
        };

        Ok(InstallPlan {
            installation_id,
            tool_id: definition.id.0.clone(),
            tool_name: definition.name.clone(),
            version: "repository-managed".to_string(),
            method: definition.installation.method,
            architecture: snapshot.architecture.as_str().to_string(),
            dependencies,
            root_required: definition.requirements.root,
            source,
            package,
            binaries: definition.execution.binaries.clone(),
            actions: vec![
                "Check compatibility".to_string(),
                "Verify license".to_string(),
                "Resolve dependencies".to_string(),
                "Resolve source and method".to_string(),
                "Install".to_string(),
                "Verify binary".to_string(),
                "Record installation".to_string(),
            ],
        })
    }
}

/// Correlation id for one installation attempt (§71):
/// `install_<tool>_<unix-seconds>`.
pub fn installation_id(tool: &ToolId, unix_seconds: i64) -> String {
    format!("install_{}_{unix_seconds}", tool)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use super::*;

    #[test]
    fn package_name_validation_rules() {
        for name in ["nmap", "ffuf", "lib2", "some-pkg", "pkg.name", "c++-tool"] {
            assert!(
                validate_package_name(name).is_ok(),
                "{name} should be valid"
            );
        }
        for name in [
            "", "Nmap", "pkg name", "pkg;rm", "pkg$", "../etc", "pkg`id`", "$(id)", "pkg|cat", "✓",
        ] {
            assert!(
                validate_package_name(name).is_err(),
                "{name:?} should be rejected"
            );
        }
        let long = "a".repeat(MAX_PACKAGE_NAME_LEN + 1);
        assert!(validate_package_name(&long).is_err());
    }

    #[test]
    fn installation_id_is_deterministic_and_safe() {
        let id = ToolId::from_validated("nmap").unwrap();
        assert_eq!(
            installation_id(&id, 1_700_000_000),
            "install_nmap_1700000000"
        );
    }
}
