//! Deterministic compatibility rule engine (Phase 4 §5, §17-§26, §36).
//!
//! Generic rules evaluate registry requirements against an environment
//! snapshot — tools are never special-cased by ID (§36). All failing rules
//! run and every reason is collected (§24); the primary status is the
//! highest-priority candidate (§25). The engine is a pure function of
//! (snapshot, definition): same inputs, same output, forever (§43).

use cipherx_registry::{RootRequirement, TermuxSupport, ToolDefinition};
use serde::Serialize;

use crate::snapshot::{
    EnvironmentSnapshot, EnvironmentSummary, HardwareState, NetworkState, RootAvailability,
};

/// Compatibility states (§2). No additional states were needed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum CompatibilityStatus {
    LicenseReviewRequired,
    Unsupported,
    RootRequired,
    HardwareRequired,
    PatchRequired,
    Limited,
    Ready,
}

impl CompatibilityStatus {
    /// Stable machine-readable name (§29).
    pub fn as_str(self) -> &'static str {
        match self {
            CompatibilityStatus::LicenseReviewRequired => "LICENSE_REVIEW_REQUIRED",
            CompatibilityStatus::Unsupported => "UNSUPPORTED",
            CompatibilityStatus::RootRequired => "ROOT_REQUIRED",
            CompatibilityStatus::HardwareRequired => "HARDWARE_REQUIRED",
            CompatibilityStatus::PatchRequired => "PATCH_REQUIRED",
            CompatibilityStatus::Limited => "LIMITED",
            CompatibilityStatus::Ready => "READY",
        }
    }
}

/// Why a rule failed (§24). `kind` is the stable machine-readable type.
#[derive(Debug, Clone, Serialize)]
pub struct Reason {
    #[serde(rename = "type")]
    pub kind: ReasonKind,
    pub message: String,
}

/// Reason categories, in evaluation order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ReasonKind {
    License,
    Platform,
    Architecture,
    Termux,
    Root,
    Hardware,
    Dependency,
    Network,
}

impl Reason {
    fn new(kind: ReasonKind, message: impl Into<String>) -> Reason {
        Reason {
            kind,
            message: message.into(),
        }
    }
}

/// Structured compatibility result (§26). There is deliberately no numeric
/// score: an ordinal status is clearer and avoids misleading precision.
#[derive(Debug, Clone, Serialize)]
pub struct CompatibilityResult {
    pub tool_id: String,
    pub status: CompatibilityStatus,
    /// Every failure reason, in fixed evaluation order (§24).
    pub reasons: Vec<Reason>,
    pub missing_dependencies: Vec<String>,
    pub missing_hardware: Vec<String>,
    /// Root requirement as declared by the registry; `conditional` is
    /// informational and does not block by itself.
    pub required_root: RootRequirement,
    /// Patches/builds the tool needs on this platform (§21).
    pub required_patches: Vec<String>,
    pub detected_environment: EnvironmentSummary,
}

/// The rule engine.
#[derive(Debug, Default, Clone, Copy)]
pub struct CompatibilityEngine;

impl CompatibilityEngine {
    /// Evaluates one tool against the snapshot (§5).
    pub fn evaluate(
        &self,
        snapshot: &EnvironmentSnapshot,
        definition: &ToolDefinition,
    ) -> CompatibilityResult {
        let mut reasons = Vec::new();
        let mut missing_dependencies = Vec::new();
        let mut missing_hardware = Vec::new();
        let mut required_patches = Vec::new();
        let mut candidates: Vec<CompatibilityStatus> = Vec::new();

        // Rule 1 — license (§22): unknown licensing blocks everything else.
        if definition.license.spdx.is_none() {
            candidates.push(CompatibilityStatus::LicenseReviewRequired);
            reasons.push(Reason::new(
                ReasonKind::License,
                "License is declared unknown; review is required before use.",
            ));
        }

        // Rule 2 — operating system (§19, §38): the tool must declare the
        // running OS. Linux compatibility never implies Android compatibility.
        let os_supported = match snapshot.operating_system {
            crate::snapshot::OsKind::Android => definition.platform.android,
            crate::snapshot::OsKind::Linux => definition.platform.linux,
            crate::snapshot::OsKind::Windows => definition.platform.windows,
            crate::snapshot::OsKind::MacOs | crate::snapshot::OsKind::Unknown => false,
        };
        if !os_supported {
            candidates.push(CompatibilityStatus::Unsupported);
            reasons.push(Reason::new(
                ReasonKind::Platform,
                format!(
                    "The tool does not declare support for the current platform ({}).",
                    platform_name(snapshot)
                ),
            ));
        }

        // Rule 3 — Termux support level (§20), only meaningful inside Termux.
        // `unknown` is treated conservatively and never becomes READY (§20).
        if snapshot.termux.present {
            match definition.platform.termux {
                Some(TermuxSupport::Native) => {}
                Some(TermuxSupport::Patched) => {
                    candidates.push(CompatibilityStatus::PatchRequired);
                    required_patches.push("Termux-compatible patch".to_string());
                    reasons.push(Reason::new(
                        ReasonKind::Termux,
                        "Upstream does not provide native Termux support; a Termux patch is required.",
                    ));
                }
                Some(TermuxSupport::SourceBuild) => {
                    candidates.push(CompatibilityStatus::PatchRequired);
                    required_patches.push("Termux source build".to_string());
                    reasons.push(Reason::new(
                        ReasonKind::Termux,
                        "The tool must be built from source for Termux; no native package path.",
                    ));
                }
                Some(TermuxSupport::Limited) => {
                    candidates.push(CompatibilityStatus::Limited);
                    reasons.push(Reason::new(
                        ReasonKind::Termux,
                        "Termux support is declared limited.",
                    ));
                }
                Some(TermuxSupport::Unsupported) => {
                    candidates.push(CompatibilityStatus::Unsupported);
                    reasons.push(Reason::new(
                        ReasonKind::Termux,
                        "The tool is declared unsupported on Termux.",
                    ));
                }
                None => {
                    candidates.push(CompatibilityStatus::Limited);
                    reasons.push(Reason::new(
                        ReasonKind::Termux,
                        "Termux support level is undeclared; deciding conservatively.",
                    ));
                }
            }
        }

        // Rule 4 — architecture (§18): only declared architectures count, and
        // no compatibility is inferred between unrelated architectures.
        if definition.platform.architecture.is_empty() {
            candidates.push(CompatibilityStatus::Limited);
            reasons.push(Reason::new(
                ReasonKind::Architecture,
                "Supported architectures are undeclared in the registry.",
            ));
        } else if !definition
            .platform
            .architecture
            .iter()
            .any(|a| a.as_str() == snapshot.architecture.as_str())
        {
            candidates.push(CompatibilityStatus::Unsupported);
            let required = definition
                .platform
                .architecture
                .iter()
                .map(|a| a.as_str())
                .collect::<Vec<_>>()
                .join(", ");
            reasons.push(Reason::new(
                ReasonKind::Architecture,
                format!(
                    "Required architecture(s): {required}. Detected: {}.",
                    snapshot.architecture.as_str()
                ),
            ));
        }

        // Rule 5 — root (§17): a hard root requirement blocks when root is
        // unavailable; a conditional requirement is informational (the
        // registry declares the tool's primary use runs unprivileged) and is
        // reported through `required_root` instead.
        if definition.requirements.root == RootRequirement::Yes
            && snapshot.root_available != RootAvailability::Available
        {
            candidates.push(CompatibilityStatus::RootRequired);
            reasons.push(Reason::new(
                ReasonKind::Root,
                "This tool requires privileged access that is unavailable in the current environment.",
            ));
        }

        // Rule 6 — hardware (§16): every declared item must be detected as
        // available; `Unknown` counts as not available (§15). Detection is
        // read-only and never attempts to access hardware.
        for item in &definition.requirements.hardware {
            let state = snapshot
                .hardware
                .get(item)
                .copied()
                .unwrap_or(HardwareState::Unknown);
            if state != HardwareState::Available {
                missing_hardware.push(item.clone());
                candidates.push(CompatibilityStatus::HardwareRequired);
                reasons.push(Reason::new(
                    ReasonKind::Hardware,
                    format!(
                        "Required hardware '{item}' is not available (detected: not available)."
                    ),
                ));
            }
        }

        // Rule 7 — dependencies (§13, §23): missing runtime dependencies limit
        // the tool but never trigger installation here.
        for dependency in &definition.dependencies.runtime {
            let installed = snapshot
                .dependencies
                .get(dependency)
                .map(|info| info.installed)
                .unwrap_or(false);
            if !installed {
                missing_dependencies.push(dependency.clone());
                candidates.push(CompatibilityStatus::Limited);
                reasons.push(Reason::new(
                    ReasonKind::Dependency,
                    format!("Runtime dependency '{dependency}' is not installed."),
                ));
            }
        }
        // Tool-on-tool dependencies require installed state (storage); no
        // installation records can exist yet, so they are conservatively
        // reported as missing.
        for tool_dependency in &definition.dependencies.tools {
            missing_dependencies.push(format!("tool:{}", tool_dependency));
            candidates.push(CompatibilityStatus::Limited);
            reasons.push(Reason::new(
                ReasonKind::Dependency,
                format!(
                    "Requires installed tool '{}' (no installation records exist yet).",
                    tool_dependency
                ),
            ));
        }

        // Rule 8 — network (§12): a tool needing network is limited when the
        // controlled connectivity check fails. This is a runtime condition,
        // not a platform property.
        if definition.requirements.network == Some(true)
            && snapshot.network == NetworkState::Unavailable
        {
            candidates.push(CompatibilityStatus::Limited);
            reasons.push(Reason::new(
                ReasonKind::Network,
                "The tool declares it needs network access; the network check failed.",
            ));
        }

        let status = candidates
            .into_iter()
            .min()
            .unwrap_or(CompatibilityStatus::Ready);

        CompatibilityResult {
            tool_id: definition.id.0.clone(),
            status,
            reasons,
            missing_dependencies,
            missing_hardware,
            required_root: definition.requirements.root,
            required_patches,
            detected_environment: snapshot.summary(),
        }
    }

    /// Evaluates many tools against one snapshot (§30, §45: detect once,
    /// evaluate many). Results are ordered by tool ID for determinism.
    pub fn evaluate_all(
        &self,
        snapshot: &EnvironmentSnapshot,
        definitions: &[ToolDefinition],
    ) -> Vec<CompatibilityResult> {
        let mut definitions: Vec<&ToolDefinition> = definitions.iter().collect();
        definitions.sort_by(|a, b| a.id.0.cmp(&b.id.0));
        definitions
            .iter()
            .map(|definition| self.evaluate(snapshot, definition))
            .collect()
    }
}

fn platform_name(snapshot: &EnvironmentSnapshot) -> String {
    match snapshot.operating_system {
        crate::snapshot::OsKind::Android => {
            if snapshot.termux.present {
                "Android (Termux)".to_string()
            } else {
                "Android".to_string()
            }
        }
        crate::snapshot::OsKind::Linux => "Linux".to_string(),
        crate::snapshot::OsKind::Windows => "Windows".to_string(),
        crate::snapshot::OsKind::MacOs => "macOS".to_string(),
        crate::snapshot::OsKind::Unknown => "unknown".to_string(),
    }
}
