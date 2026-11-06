//! Typed model of the CIPHERX tool schema (Phase 3 §7).
//!
//! The registry *describes* tools; it never implements them. Every struct
//! rejects unknown fields (`deny_unknown_fields`) so malformed or unexpected
//! metadata fails validation instead of being silently ignored (§30, §31).

use cipherx_core::error::CipherxError;
use serde::{Deserialize, Serialize};

use crate::ToolId;

/// Root of a single tool definition.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct ToolDefinition {
    /// Stable unique identifier (§6).
    pub id: ToolId,
    /// Human-readable display name.
    pub name: String,
    /// Short factual description from the upstream project.
    #[serde(default)]
    pub description: String,
    /// One of the frozen category IDs (§12).
    pub category: String,
    /// License information (§10).
    pub license: License,
    /// Explicit provenance and origin (§8, §9, §11).
    pub source: Source,
    /// Platform and architecture support facts (§15, §16).
    #[serde(default)]
    pub platform: Platform,
    /// Declared requirements — root, hardware, network (§14, §17, §18).
    #[serde(default)]
    pub requirements: Requirements,
    /// Declarative dependency model (§20).
    #[serde(default)]
    pub dependencies: Dependencies,
    /// Installation strategy — described, never executed here (§19).
    #[serde(default = "default_installation")]
    pub installation: Installation,
    /// How the real upstream binary is launched (§21).
    #[serde(default)]
    pub execution: Execution,
    /// How the tool can eventually be updated (§22).
    #[serde(default = "default_update")]
    pub update: UpdateModel,
    /// How an installation can be verified later (§23).
    #[serde(default)]
    pub verification: Option<Verification>,
    /// Prepared slot for future integrity verification (§24).
    #[serde(default)]
    pub integrity: Option<Integrity>,
    /// Safe-handling classification (§26).
    #[serde(default)]
    pub security: Security,
    /// Usage mode — general, lab, awareness simulation, defensive (§27).
    #[serde(default)]
    pub usage: Usage,
    /// Declared compatibility limitations — facts, not computed status (§14).
    #[serde(default)]
    pub compatibility: CompatibilityNotes,
    /// Alternative lookup names (§25).
    #[serde(default)]
    pub aliases: Vec<String>,
    /// Free-form search tags (§25).
    #[serde(default)]
    pub tags: Vec<String>,
    /// Upstream identity preservation (§11).
    #[serde(default)]
    pub provenance: Option<Provenance>,
}

fn default_installation() -> Installation {
    Installation {
        method: InstallMethod::Unsupported,
        package: None,
        release: None,
        notes: None,
    }
}

fn default_update() -> UpdateModel {
    UpdateModel {
        method: UpdateMethod::None,
    }
}

/// License metadata. Unknown licensing must be declared, never guessed (§10).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct License {
    /// SPDX expression when known (e.g. `GPL-2.0-only`).
    #[serde(default)]
    pub spdx: Option<String>,
    /// Declared status when no SPDX identifier can be verified.
    #[serde(default)]
    pub status: Option<String>,
}

/// Origin of the tool (§8). Only official/approved origins are representable.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum SourceType {
    TermuxPackage,
    OfficialRelease,
    OfficialSource,
    TermuxPatchedSource,
    SystemPackage,
    BundledLab,
    Unsupported,
}

/// Where the tool comes from (§8, §9).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Source {
    #[serde(rename = "type")]
    pub kind: SourceType,
    /// Source repository identifier (e.g. `termux-packages`).
    #[serde(default)]
    pub repository: Option<String>,
    /// Official homepage (https only, §9).
    #[serde(default)]
    pub homepage: Option<String>,
    /// Official documentation (https only, §9).
    #[serde(default)]
    pub documentation: Option<String>,
    /// Official release source (https only, §9).
    #[serde(default)]
    pub release: Option<String>,
}

/// Termux compatibility is declared separately from generic Android support
/// and never overstates the level of support (§16, §29).
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum TermuxSupport {
    Native,
    Patched,
    SourceBuild,
    Limited,
    Unsupported,
}

/// Explicit architecture support (§15). Only evidence-backed values.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Architecture {
    Aarch64,
    Armv7,
    X86_64,
    X86,
}

impl Architecture {
    /// Stable string form used in projections and JSON.
    pub fn as_str(self) -> &'static str {
        match self {
            Architecture::Aarch64 => "aarch64",
            Architecture::Armv7 => "armv7",
            Architecture::X86_64 => "x86_64",
            Architecture::X86 => "x86",
        }
    }
}

/// Platform support facts (§15, §16).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(deny_unknown_fields)]
pub struct Platform {
    #[serde(default)]
    pub android: bool,
    #[serde(default)]
    pub termux: Option<TermuxSupport>,
    #[serde(default)]
    pub linux: bool,
    #[serde(default)]
    pub windows: bool,
    #[serde(default)]
    pub architecture: Vec<Architecture>,
}

/// Root requirement. CIPHERX remains no-root-by-default (§17).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RootRequirement {
    #[default]
    No,
    Yes,
    Conditional,
}

impl Serialize for RootRequirement {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            RootRequirement::No => serializer.serialize_bool(false),
            RootRequirement::Yes => serializer.serialize_bool(true),
            RootRequirement::Conditional => serializer.serialize_str("conditional"),
        }
    }
}

impl<'de> Deserialize<'de> for RootRequirement {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Visitor;
        impl serde::de::Visitor<'_> for Visitor {
            type Value = RootRequirement;
            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("false, true, or \"conditional\"")
            }
            fn visit_bool<E: serde::de::Error>(self, v: bool) -> Result<Self::Value, E> {
                Ok(if v {
                    RootRequirement::Yes
                } else {
                    RootRequirement::No
                })
            }
            fn visit_str<E: serde::de::Error>(self, v: &str) -> Result<Self::Value, E> {
                match v {
                    "conditional" => Ok(RootRequirement::Conditional),
                    other => Err(E::custom(format!(
                        "invalid root requirement '{other}' (expected false, true, or \"conditional\")"
                    ))),
                }
            }
        }
        deserializer.deserialize_any(Visitor)
    }
}

/// Declared requirements (§14, §17, §18).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(deny_unknown_fields)]
pub struct Requirements {
    #[serde(default)]
    pub root: RootRequirement,
    /// Mandatory when `root: conditional` — documents the condition (§17).
    #[serde(default)]
    pub root_condition: Option<String>,
    /// Hardware dependencies such as `rtl-sdr` or `android-device-usb` (§18).
    #[serde(default)]
    pub hardware: Vec<String>,
    /// Whether the tool needs network access at runtime.
    #[serde(default)]
    pub network: Option<bool>,
    /// Storage hint, e.g. `~50 MB`.
    #[serde(default)]
    pub storage: Option<String>,
    /// Memory hint.
    #[serde(default)]
    pub memory: Option<String>,
}

/// Declarative dependencies (§20). `tools` entries reference other registry
/// tools and are graph-validated; the rest are names, not executable logic.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(deny_unknown_fields)]
pub struct Dependencies {
    /// Runtime executables required (e.g. `python`, `java`).
    #[serde(default)]
    pub runtime: Vec<String>,
    /// Build-time dependencies.
    #[serde(default)]
    pub build: Vec<String>,
    /// System packages required.
    #[serde(default)]
    pub packages: Vec<String>,
    /// References to other registry tools.
    #[serde(default)]
    pub tools: Vec<ToolId>,
}

/// Installation strategy (§19). The installer consumes this later.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum InstallMethod {
    TermuxPackage,
    OfficialRelease,
    SourceBuild,
    PatchedSource,
    SystemPackage,
    LabBundle,
    ManualReview,
    Unsupported,
}

/// Installation metadata (§19).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Installation {
    pub method: InstallMethod,
    /// Package name for `termux-package`.
    #[serde(default)]
    pub package: Option<String>,
    /// Release locator for `official-release`.
    #[serde(default)]
    pub release: Option<String>,
    #[serde(default)]
    pub notes: Option<String>,
}

impl Default for Installation {
    fn default() -> Self {
        default_installation()
    }
}

/// How the upstream tool is executed (§21). There is deliberately no
/// `command`/shell field: metadata can never become an arbitrary shell string.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(deny_unknown_fields)]
pub struct Execution {
    /// Executable names produced by the tool (e.g. `nmap`).
    #[serde(default)]
    pub binaries: Vec<String>,
    /// Fixed, safe default arguments (no user data).
    #[serde(default)]
    pub args: Vec<String>,
}

/// Update strategy (§22).
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum UpdateMethod {
    TermuxPackage,
    UpstreamRelease,
    SourceBuild,
    ManualReview,
    None,
}

/// Update metadata (§22).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct UpdateModel {
    pub method: UpdateMethod,
}

impl Default for UpdateModel {
    fn default() -> Self {
        default_update()
    }
}

/// Verification strategy (§23). A single version flag — never a shell string.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(deny_unknown_fields)]
pub struct Verification {
    /// Binary to verify; must be one of `execution.binaries`.
    #[serde(default)]
    pub binary: Option<String>,
    /// Version flag such as `--version`.
    #[serde(default)]
    pub version_flag: Option<String>,
}

/// Future integrity slot (§24). Never fabricate checksums.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Integrity {
    /// Only `sha256` is currently supported.
    #[serde(default = "default_integrity_algorithm")]
    pub algorithm: String,
    /// Authoritative checksum when available; null otherwise.
    #[serde(default)]
    pub checksum: Option<String>,
}

fn default_integrity_algorithm() -> String {
    "sha256".to_string()
}

impl Default for Integrity {
    fn default() -> Self {
        Self {
            algorithm: default_integrity_algorithm(),
            checksum: None,
        }
    }
}

/// Safe-handling classification (§26). Advisory only — it never authorizes
/// activity against third-party targets.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(deny_unknown_fields)]
pub struct Security {
    #[serde(default)]
    pub requires_target: bool,
    #[serde(default)]
    pub safe_default: bool,
}

/// Usage mode (§27). Labs default toward localhost / controlled targets.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum UsageMode {
    General,
    Lab,
    AwarenessSimulation,
    Defensive,
}

/// Usage metadata (§27).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Usage {
    #[serde(default = "default_usage_mode")]
    pub mode: UsageMode,
}

fn default_usage_mode() -> UsageMode {
    UsageMode::General
}

impl Default for Usage {
    fn default() -> Self {
        Self {
            mode: default_usage_mode(),
        }
    }
}

/// Declared compatibility limitations (§14). Computed statuses (READY,
/// LIMITED, ...) belong to the Phase 4 compatibility engine, never here.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(deny_unknown_fields)]
pub struct CompatibilityNotes {
    #[serde(default)]
    pub notes: Vec<String>,
}

/// Upstream identity preservation (§11). CIPHERX never represents upstream
/// tools as its own software.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(deny_unknown_fields)]
pub struct Provenance {
    #[serde(default)]
    pub upstream_project: Option<String>,
    #[serde(default)]
    pub upstream_repository: Option<String>,
    #[serde(default)]
    pub maintained_by: Option<String>,
    /// Date the record was last reviewed against upstream sources (YYYY-MM-DD).
    #[serde(default)]
    pub record_reviewed: Option<String>,
}

/// Validates a URL field per the source URL policy (§9): https only, no
/// whitespace.
pub(crate) fn validate_url(field: &str, url: &str) -> Result<(), CipherxError> {
    if url.contains(char::is_whitespace) {
        return Err(CipherxError::validation(format!(
            "invalid URL in '{field}': contains whitespace"
        )));
    }
    if !url.starts_with("https://") {
        return Err(CipherxError::validation(format!(
            "insecure or invalid URL in '{field}': only https:// URLs are permitted"
        )));
    }
    Ok(())
}
