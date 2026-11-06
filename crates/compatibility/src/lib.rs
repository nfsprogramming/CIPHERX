//! CIPHERX Compatibility Engine (Phase 4).
//!
//! Determines whether a registered tool can realistically operate in the
//! current environment by evaluating registry requirements against an
//! environment snapshot:
//!
//! ```text
//! CURRENT ENVIRONMENT + TOOL REQUIREMENTS → COMPATIBILITY DECISION
//! ```
//!
//! The engine never guesses: unknowns are treated conservatively, statuses are
//! ordinal (no numeric score), and every decision is a pure function of the
//! snapshot and the tool definition. It only evaluates — it never installs,
//! downloads, escalates privileges, or authorises activity against targets
//! (§40, §46).

pub mod engine;
pub mod snapshot;
pub mod version;

pub use engine::{
    CompatibilityEngine, CompatibilityResult, CompatibilityStatus, Reason, ReasonKind,
};
pub use snapshot::{
    dependency_allowlist, known_hardware_states, Arch, CpuInfo, DependencyInfo,
    EnvironmentSnapshot, EnvironmentSummary, HardwareState, MemoryInfo, NetworkState, OsKind,
    RootAvailability, StorageInfo, TermuxInfo,
};
pub use version::Version;

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use super::*;
    use cipherx_registry::RootRequirement;
    use cipherx_registry::{
        Architecture, Dependencies, Execution, InstallMethod, Installation, License, Platform,
        Source, SourceType, ToolDefinition, ToolId, UpdateMethod, UpdateModel,
    };
    use std::collections::BTreeMap;

    /// Builds a tool definition for rule-matrix tests.
    pub(crate) fn definition(
        id: &str,
        os: OsKind,
        termux: Option<cipherx_registry::TermuxSupport>,
        architectures: &[Architecture],
    ) -> ToolDefinition {
        let (android, linux, windows) = match os {
            OsKind::Android => (true, false, false),
            OsKind::Linux => (false, true, false),
            OsKind::Windows => (false, false, true),
            _ => (false, false, false),
        };
        ToolDefinition {
            id: ToolId::from_validated(id).unwrap(),
            name: id.to_string(),
            description: "test tool".to_string(),
            category: "network".to_string(),
            license: License {
                spdx: Some("MIT".to_string()),
                status: None,
            },
            source: Source {
                kind: SourceType::TermuxPackage,
                repository: None,
                homepage: None,
                documentation: None,
                release: None,
            },
            platform: Platform {
                android,
                termux,
                linux,
                windows,
                architecture: architectures.to_vec(),
            },
            requirements: Default::default(),
            dependencies: Dependencies::default(),
            installation: Installation {
                method: InstallMethod::TermuxPackage,
                package: Some(id.to_string()),
                release: None,
                notes: None,
            },
            execution: Execution {
                binaries: vec![id.to_string()],
                args: Vec::new(),
            },
            update: UpdateModel {
                method: UpdateMethod::TermuxPackage,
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

    /// A synthetic snapshot; tests never depend on the real host (§41).
    pub(crate) fn snapshot(
        os: OsKind,
        arch: Arch,
        termux_present: bool,
        root: RootAvailability,
    ) -> EnvironmentSnapshot {
        let mut dependencies = BTreeMap::new();
        for name in dependency_allowlist() {
            dependencies.insert(
                name.to_string(),
                DependencyInfo {
                    installed: true,
                    version: None,
                    path: None,
                },
            );
        }
        let termux = if termux_present {
            TermuxInfo {
                present: true,
                version: Some("0.118".to_string()),
                prefix: Some("/data/data/com.termux/files/usr".to_string()),
            }
        } else {
            TermuxInfo::default()
        };
        EnvironmentSnapshot {
            operating_system: os,
            architecture: arch,
            kernel: Some("5.15.0-test".to_string()),
            android_version: termux_present.then(|| "14".to_string()),
            termux,
            root_available: root,
            user: Some("tester".to_string()),
            home_directory: Some("/home/tester".to_string()),
            path_configured: true,
            cpu: CpuInfo {
                architecture: arch,
                cores: Some(8),
                model: None,
            },
            memory: Some(MemoryInfo {
                total_bytes: Some(8_000_000_000),
                available_bytes: Some(4_000_000_000),
            }),
            storage: Some(StorageInfo {
                cipherx_home_free_bytes: Some(10_000_000_000),
            }),
            network: NetworkState::Available,
            dependencies,
            hardware: known_hardware_states(),
        }
    }

    fn engine() -> CompatibilityEngine {
        CompatibilityEngine
    }

    // ------------------------------------------------------- test matrix --
    // §41: the same registry metadata evaluated across environments.

    #[test]
    fn matrix_android_termux_aarch64_native_tool_is_ready() {
        let snap = snapshot(
            OsKind::Android,
            Arch::Aarch64,
            true,
            RootAvailability::Unavailable,
        );
        let tool = definition(
            "nmap",
            OsKind::Android,
            Some(cipherx_registry::TermuxSupport::Native),
            &[Architecture::Aarch64],
        );
        let result = engine().evaluate(&snap, &tool);
        assert_eq!(result.status, CompatibilityStatus::Ready);
        assert!(result.reasons.is_empty());
    }

    #[test]
    fn matrix_android_termux_x86_64_with_matching_arch_is_ready() {
        let snap = snapshot(
            OsKind::Android,
            Arch::X86_64,
            true,
            RootAvailability::Unavailable,
        );
        let tool = definition(
            "tool",
            OsKind::Android,
            Some(cipherx_registry::TermuxSupport::Native),
            &[Architecture::X86_64],
        );
        let result = engine().evaluate(&snap, &tool);
        assert_eq!(result.status, CompatibilityStatus::Ready);
    }

    #[test]
    fn matrix_linux_without_termux_skips_termux_rule() {
        let snap = snapshot(
            OsKind::Linux,
            Arch::Aarch64,
            false,
            RootAvailability::Unavailable,
        );
        let tool = definition("tool", OsKind::Linux, None, &[Architecture::Aarch64]);
        let result = engine().evaluate(&snap, &tool);
        assert_eq!(result.status, CompatibilityStatus::Ready);
    }

    #[test]
    fn matrix_windows_development_environment() {
        let snap = snapshot(
            OsKind::Windows,
            Arch::X86_64,
            false,
            RootAvailability::Unavailable,
        );
        let windows_tool = definition("tool", OsKind::Windows, None, &[Architecture::X86_64]);
        assert_eq!(
            engine().evaluate(&snap, &windows_tool).status,
            CompatibilityStatus::Ready
        );

        let android_only = definition("tool", OsKind::Android, None, &[Architecture::Aarch64]);
        let result = engine().evaluate(&snap, &android_only);
        assert_eq!(result.status, CompatibilityStatus::Unsupported);
    }

    #[test]
    fn matrix_unknown_environment_is_never_ready() {
        let mut snap = snapshot(
            OsKind::Unknown,
            Arch::Unknown,
            false,
            RootAvailability::Unknown,
        );
        snap.operating_system = OsKind::Unknown;
        let tool = definition("tool", OsKind::Linux, None, &[Architecture::Aarch64]);
        let result = engine().evaluate(&snap, &tool);
        assert_eq!(result.status, CompatibilityStatus::Unsupported);
    }

    // ----------------------------------------------------------- statuses --

    #[test]
    fn termux_support_levels_map_to_statuses() {
        let snap = snapshot(
            OsKind::Android,
            Arch::Aarch64,
            true,
            RootAvailability::Unavailable,
        );
        let cases = [
            (
                cipherx_registry::TermuxSupport::Native,
                CompatibilityStatus::Ready,
            ),
            (
                cipherx_registry::TermuxSupport::Patched,
                CompatibilityStatus::PatchRequired,
            ),
            (
                cipherx_registry::TermuxSupport::SourceBuild,
                CompatibilityStatus::PatchRequired,
            ),
            (
                cipherx_registry::TermuxSupport::Limited,
                CompatibilityStatus::Limited,
            ),
            (
                cipherx_registry::TermuxSupport::Unsupported,
                CompatibilityStatus::Unsupported,
            ),
        ];
        for (support, expected) in cases {
            let tool = definition(
                "tool",
                OsKind::Android,
                Some(support),
                &[Architecture::Aarch64],
            );
            assert_eq!(
                engine().evaluate(&snap, &tool).status,
                expected,
                "{support:?}"
            );
        }
        // Undeclared termux support stays conservative (§20).
        let unknown = definition("tool", OsKind::Android, None, &[Architecture::Aarch64]);
        assert_eq!(
            engine().evaluate(&snap, &unknown).status,
            CompatibilityStatus::Limited
        );
    }

    #[test]
    fn architecture_mismatch_is_unsupported_with_detail() {
        let snap = snapshot(
            OsKind::Android,
            Arch::Armv7,
            true,
            RootAvailability::Unavailable,
        );
        let tool = definition(
            "tool",
            OsKind::Android,
            Some(cipherx_registry::TermuxSupport::Native),
            &[Architecture::Aarch64, Architecture::X86_64],
        );
        let result = engine().evaluate(&snap, &tool);
        assert_eq!(result.status, CompatibilityStatus::Unsupported);
        assert!(result
            .reasons
            .iter()
            .any(|r| r.message.contains("aarch64, x86_64") && r.message.contains("armv7")));
    }

    #[test]
    fn undeclared_architectures_are_limited_not_ready() {
        let snap = snapshot(
            OsKind::Android,
            Arch::Aarch64,
            true,
            RootAvailability::Unavailable,
        );
        let tool = definition(
            "tool",
            OsKind::Android,
            Some(cipherx_registry::TermuxSupport::Native),
            &[],
        );
        assert_eq!(
            engine().evaluate(&snap, &tool).status,
            CompatibilityStatus::Limited
        );
    }

    #[test]
    fn root_requirement_blocks_when_root_unavailable() {
        let snap = snapshot(
            OsKind::Android,
            Arch::Aarch64,
            true,
            RootAvailability::Unavailable,
        );
        let mut tool = definition(
            "tool",
            OsKind::Android,
            Some(cipherx_registry::TermuxSupport::Native),
            &[Architecture::Aarch64],
        );
        tool.requirements.root = RootRequirement::Yes;
        let result = engine().evaluate(&snap, &tool);
        assert_eq!(result.status, CompatibilityStatus::RootRequired);
        assert_eq!(result.required_root, RootRequirement::Yes);

        // Root available satisfies the requirement.
        let snap_rooted = snapshot(
            OsKind::Android,
            Arch::Aarch64,
            true,
            RootAvailability::Available,
        );
        assert_eq!(
            engine().evaluate(&snap_rooted, &tool).status,
            CompatibilityStatus::Ready
        );
    }

    #[test]
    fn conditional_root_is_informational_not_blocking() {
        let snap = snapshot(
            OsKind::Android,
            Arch::Aarch64,
            true,
            RootAvailability::Unavailable,
        );
        let mut tool = definition(
            "tool",
            OsKind::Android,
            Some(cipherx_registry::TermuxSupport::Native),
            &[Architecture::Aarch64],
        );
        tool.requirements.root = RootRequirement::Conditional;
        tool.requirements.root_condition = Some("raw-packet scans need root".to_string());
        let result = engine().evaluate(&snap, &tool);
        assert_eq!(result.status, CompatibilityStatus::Ready);
        assert_eq!(result.required_root, RootRequirement::Conditional);
    }

    #[test]
    fn missing_hardware_blocks_and_is_reported() {
        let snap = snapshot(
            OsKind::Android,
            Arch::Aarch64,
            true,
            RootAvailability::Unavailable,
        );
        let mut tool = definition(
            "tool",
            OsKind::Android,
            Some(cipherx_registry::TermuxSupport::Native),
            &[Architecture::Aarch64],
        );
        tool.requirements.hardware = vec!["rtl-sdr".to_string(), "hackrf".to_string()];
        let result = engine().evaluate(&snap, &tool);
        assert_eq!(result.status, CompatibilityStatus::HardwareRequired);
        assert_eq!(result.missing_hardware, vec!["rtl-sdr", "hackrf"]);
        // Explains what is required and what was detected (§16).
        assert!(result
            .reasons
            .iter()
            .any(|r| r.message.contains("Required hardware 'rtl-sdr'")));
    }

    #[test]
    fn missing_dependencies_limit_the_tool() {
        let mut snap = snapshot(
            OsKind::Android,
            Arch::Aarch64,
            true,
            RootAvailability::Unavailable,
        );
        snap.dependencies.get_mut("python").unwrap().installed = false;
        let mut tool = definition(
            "tool",
            OsKind::Android,
            Some(cipherx_registry::TermuxSupport::Native),
            &[Architecture::Aarch64],
        );
        tool.dependencies.runtime = vec!["python".to_string()];
        let result = engine().evaluate(&snap, &tool);
        assert_eq!(result.status, CompatibilityStatus::Limited);
        assert_eq!(result.missing_dependencies, vec!["python"]);
    }

    #[test]
    fn unknown_license_requires_review() {
        let snap = snapshot(
            OsKind::Android,
            Arch::Aarch64,
            true,
            RootAvailability::Unavailable,
        );
        let mut tool = definition(
            "tool",
            OsKind::Android,
            Some(cipherx_registry::TermuxSupport::Native),
            &[Architecture::Aarch64],
        );
        tool.license = License {
            spdx: None,
            status: Some("unknown".to_string()),
        };
        assert_eq!(
            engine().evaluate(&snap, &tool).status,
            CompatibilityStatus::LicenseReviewRequired
        );
    }

    #[test]
    fn network_dependent_tool_is_limited_when_offline() {
        let mut snap = snapshot(
            OsKind::Android,
            Arch::Aarch64,
            true,
            RootAvailability::Unavailable,
        );
        snap.network = NetworkState::Unavailable;
        let mut tool = definition(
            "tool",
            OsKind::Android,
            Some(cipherx_registry::TermuxSupport::Native),
            &[Architecture::Aarch64],
        );
        tool.requirements.network = Some(true);
        assert_eq!(
            engine().evaluate(&snap, &tool).status,
            CompatibilityStatus::Limited
        );
    }

    #[test]
    fn multiple_failures_are_all_preserved_with_one_primary_status() {
        let mut snap = snapshot(
            OsKind::Android,
            Arch::Armv7,
            true,
            RootAvailability::Unavailable,
        );
        snap.dependencies.get_mut("java").unwrap().installed = false;
        let mut tool = definition(
            "tool",
            OsKind::Windows,
            Some(cipherx_registry::TermuxSupport::Unsupported),
            &[],
        );
        tool.requirements.root = RootRequirement::Yes;
        tool.requirements.hardware = vec!["rtl-sdr".to_string()];
        tool.dependencies.runtime = vec!["java".to_string()];
        tool.license = License {
            spdx: None,
            status: Some("unknown".to_string()),
        };

        let result = engine().evaluate(&snap, &tool);
        // Priority (§25): license > unsupported > root > hardware > ... .
        assert_eq!(result.status, CompatibilityStatus::LicenseReviewRequired);
        let kinds: Vec<ReasonKind> = result.reasons.iter().map(|r| r.kind).collect();
        assert!(kinds.contains(&ReasonKind::License));
        assert!(kinds.contains(&ReasonKind::Platform));
        assert!(kinds.contains(&ReasonKind::Root));
        assert!(kinds.contains(&ReasonKind::Hardware));
        assert!(kinds.contains(&ReasonKind::Dependency));
        assert_eq!(result.missing_hardware, vec!["rtl-sdr"]);
        assert_eq!(result.missing_dependencies, vec!["java"]);
    }

    #[test]
    fn decision_priority_is_total_and_documented() {
        // §25 ordering, highest priority first.
        let ordered = [
            CompatibilityStatus::LicenseReviewRequired,
            CompatibilityStatus::Unsupported,
            CompatibilityStatus::RootRequired,
            CompatibilityStatus::HardwareRequired,
            CompatibilityStatus::PatchRequired,
            CompatibilityStatus::Limited,
            CompatibilityStatus::Ready,
        ];
        for pair in ordered.windows(2) {
            assert!(pair[0] < pair[1], "priority broken: {pair:?}");
        }
    }

    #[test]
    fn determinism_same_input_same_output() {
        let snap = snapshot(
            OsKind::Android,
            Arch::Aarch64,
            true,
            RootAvailability::Unavailable,
        );
        let mut tool = definition(
            "tool",
            OsKind::Android,
            Some(cipherx_registry::TermuxSupport::Native),
            &[Architecture::Aarch64],
        );
        tool.dependencies.runtime = vec!["java".to_string(), "python".to_string()];
        let engine = engine();
        let first = format!("{:?}", engine.evaluate(&snap, &tool));
        for _ in 0..100 {
            assert_eq!(format!("{:?}", engine.evaluate(&snap, &tool)), first);
        }
    }

    #[test]
    fn malformed_metadata_never_panics() {
        let snap = snapshot(
            OsKind::Android,
            Arch::Aarch64,
            true,
            RootAvailability::Unavailable,
        );
        let mut tool = definition(
            "tool",
            OsKind::Android,
            Some(cipherx_registry::TermuxSupport::Native),
            &[Architecture::Aarch64],
        );
        // Empty everything: engine must not panic and must be conservative.
        tool.platform.architecture.clear();
        tool.dependencies.runtime = vec!["ghost".to_string(), String::new(), "π".to_string()];
        let result = engine().evaluate(&snap, &tool);
        assert_ne!(result.status, CompatibilityStatus::Ready);
    }

    #[test]
    fn batch_evaluation_is_sorted_and_detects_once() {
        let snap = snapshot(
            OsKind::Android,
            Arch::Aarch64,
            true,
            RootAvailability::Unavailable,
        );
        let tools = vec![
            definition(
                "zeta",
                OsKind::Android,
                Some(cipherx_registry::TermuxSupport::Native),
                &[Architecture::Aarch64],
            ),
            definition(
                "alpha",
                OsKind::Android,
                Some(cipherx_registry::TermuxSupport::Limited),
                &[Architecture::Aarch64],
            ),
        ];
        let results = engine().evaluate_all(&snap, &tools);
        let ids: Vec<&str> = results.iter().map(|r| r.tool_id.as_str()).collect();
        assert_eq!(ids, vec!["alpha", "zeta"]);
        assert_eq!(results[0].status, CompatibilityStatus::Limited);
    }
}
