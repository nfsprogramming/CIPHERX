//! Registry semantic validation (Phase 3 §30, §31, §44, §45).
//!
//! Validation fails closed: any `Error`-severity issue prevents the loader
//! from returning a registry. Warnings (e.g. license review required) do not
//! block loading but are reported by `cipherx registry validate`.

use crate::category::Category;
use crate::category::CATEGORY_IDS;
use crate::definition::{InstallMethod, Requirements, RootRequirement, ToolDefinition};
use serde::Serialize;
use std::collections::HashMap;

/// Issue severity (§31).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum Severity {
    Error,
    Warning,
}

/// A single validation issue.
#[derive(Debug, Clone, Serialize)]
pub struct ValidationIssue {
    pub severity: Severity,
    /// Stable machine-readable issue code, e.g. `DUPLICATE_ID`.
    pub code: String,
    /// Tool the issue belongs to, when attributable.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool: Option<String>,
    pub message: String,
}

/// Result of validating a whole registry.
#[derive(Debug, Clone, Serialize)]
pub struct ValidationReport {
    pub tool_count: usize,
    pub category_count: usize,
    pub issues: Vec<ValidationIssue>,
}

impl ValidationReport {
    /// True when no error-severity issues exist.
    pub fn is_valid(&self) -> bool {
        !self.issues.iter().any(|i| i.severity == Severity::Error)
    }

    /// Number of error-severity issues.
    pub fn error_count(&self) -> usize {
        self.issues
            .iter()
            .filter(|i| i.severity == Severity::Error)
            .count()
    }

    /// Number of warning-severity issues.
    pub fn warning_count(&self) -> usize {
        self.issues
            .iter()
            .filter(|i| i.severity == Severity::Warning)
            .count()
    }
}

struct Collector {
    issues: Vec<ValidationIssue>,
}

impl Collector {
    fn error(&mut self, code: &str, tool: Option<&str>, message: String) {
        self.issues.push(ValidationIssue {
            severity: Severity::Error,
            code: code.to_string(),
            tool: tool.map(str::to_string),
            message,
        });
    }

    fn warning(&mut self, code: &str, tool: Option<&str>, message: String) {
        self.issues.push(ValidationIssue {
            severity: Severity::Warning,
            code: code.to_string(),
            tool: tool.map(str::to_string),
            message,
        });
    }
}

/// Validates the manifest header (§32, §33).
pub(crate) fn validate_versions(
    schema_version: &str,
    supported: &[&str],
) -> impl Iterator<Item = ValidationIssue> {
    let unsupported = !supported.contains(&schema_version);
    unsupported
        .then(|| ValidationIssue {
            severity: Severity::Error,
            code: "SCHEMA_VERSION_UNSUPPORTED".to_string(),
            tool: None,
            message: format!(
                "unsupported schema version '{schema_version}' (supported: {})",
                supported.join(", ")
            ),
        })
        .into_iter()
}

/// Runs all semantic checks over a fully parsed set of definitions (§30).
pub(crate) fn validate_definitions(
    definitions: &[ToolDefinition],
    known_categories: &[Category],
) -> ValidationReport {
    let mut collector = Collector { issues: Vec::new() };

    let category_ids: Vec<&str> = known_categories.iter().map(|c| c.id.as_str()).collect();

    // Per-definition field checks.
    let mut seen_aliases: std::collections::HashMap<String, &str> = HashMap::new();
    for definition in definitions {
        let tool = definition.id.0.as_str();

        // Category (§12, §40).
        if definition.category.trim().is_empty() {
            collector.error(
                "CATEGORY_MISSING",
                Some(tool),
                format!("{tool}: category is missing"),
            );
        } else if !category_ids.contains(&definition.category.as_str()) {
            collector.error(
                "CATEGORY_UNKNOWN",
                Some(tool),
                format!(
                    "{}: unknown category '{}' (frozen set: {})",
                    tool,
                    definition.category,
                    CATEGORY_IDS.join(", ")
                ),
            );
        }

        // Name and description (§30).
        if definition.name.trim().is_empty() {
            collector.error(
                "NAME_MISSING",
                Some(tool),
                format!("{tool}: name is missing"),
            );
        }
        if definition.description.trim().is_empty() {
            collector.error(
                "DESCRIPTION_MISSING",
                Some(tool),
                format!("{tool}: description is missing"),
            );
        }

        // License (§10, §31).
        validate_license(&mut collector, definition);

        // Source URLs (§9).
        validate_source_urls(&mut collector, definition);

        // Root conditions (§17).
        validate_root(&mut collector, definition);

        // Installation and execution (§19, §21).
        validate_installation_and_execution(&mut collector, definition);

        // Verification (§23).
        if let Some(verification) = &definition.verification {
            if let Some(binary) = &verification.binary {
                if !definition.execution.binaries.contains(binary) {
                    collector.warning(
                        "VERIFICATION_BINARY_UNKNOWN",
                        Some(tool),
                        format!(
                            "{tool}: verification binary '{binary}' is not listed in execution.binaries"
                        ),
                    );
                }
            }
            if let Some(flag) = &verification.version_flag {
                if !is_safe_flag(flag) {
                    collector.error(
                        "VERSION_FLAG_INVALID",
                        Some(tool),
                        format!("{tool}: version flag '{flag}' is not a single safe flag"),
                    );
                }
            }
        }

        // Integrity (§24).
        if let Some(integrity) = &definition.integrity {
            if integrity.algorithm != "sha256" {
                collector.error(
                    "INTEGRITY_ALGORITHM",
                    Some(tool),
                    format!(
                        "{}: unsupported integrity algorithm '{}' (only sha256 is supported)",
                        tool, integrity.algorithm
                    ),
                );
            }
            if let Some(checksum) = &integrity.checksum {
                let valid = checksum.len() == 64 && checksum.chars().all(|c| c.is_ascii_hexdigit());
                if !valid {
                    collector.error(
                        "CHECKSUM_FORMAT",
                        Some(tool),
                        format!("{tool}: checksum must be a 64-character hex digest or null"),
                    );
                }
            }
        }

        // Aliases (§25, §30).
        for alias in &definition.aliases {
            let lower = alias.to_lowercase();
            if alias.is_empty()
                || !alias
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
            {
                collector.error(
                    "ALIAS_INVALID",
                    Some(tool),
                    format!("{tool}: alias '{alias}' contains characters outside [a-z0-9_-]"),
                );
                continue;
            }
            if let Some(previous) = seen_aliases.get(&lower) {
                collector.error(
                    "ALIAS_DUPLICATE",
                    Some(tool),
                    format!("{tool}: alias '{alias}' is already used by '{previous}'"),
                );
            } else {
                seen_aliases.insert(lower, tool);
            }
        }

        // Provenance review date (§11).
        if let Some(provenance) = &definition.provenance {
            if let Some(date) = &provenance.record_reviewed {
                if !is_plausible_date(date) {
                    collector.warning(
                        "REVIEW_DATE_FORMAT",
                        Some(tool),
                        format!("{tool}: record_reviewed '{date}' is not a YYYY-MM-DD date"),
                    );
                }
            }
        }
    }

    // Dependency graph (§45): missing references, self-reference, cycles.
    validate_dependency_graph(&mut collector, definitions);

    let tool_count = definitions.len();
    ValidationReport {
        tool_count,
        category_count: known_categories.len(),
        issues: collector.issues,
    }
}

fn validate_license(collector: &mut Collector, definition: &ToolDefinition) {
    let tool = definition.id.0.as_str();
    match (&definition.license.spdx, &definition.license.status) {
        (None, None) => collector.error(
            "LICENSE_MISSING",
            Some(tool),
            format!("{tool}: no license information (declare spdx or status)"),
        ),
        (None, Some(_status)) => collector.warning(
            "LICENSE_REVIEW_REQUIRED",
            Some(tool),
            format!("{tool}: license has no verified SPDX identifier; review required"),
        ),
        (Some(spdx), _) => {
            let valid = !spdx.trim().is_empty()
                && spdx.chars().all(|c| {
                    c.is_ascii_alphanumeric()
                        || matches!(c, '.' | '-' | '+' | ' ' | '(' | ')' | ':')
                })
                && spdx
                    .split_whitespace()
                    .all(|token| token != "|" && !token.contains(';'));
            if !valid {
                collector.error(
                    "LICENSE_FORMAT",
                    Some(tool),
                    format!("{tool}: SPDX expression '{spdx}' is malformed"),
                );
            }
        }
    }
}

fn validate_source_urls(collector: &mut Collector, definition: &ToolDefinition) {
    let tool = definition.id.0.as_str();
    let source = &definition.source;
    let url_fields = [
        ("homepage", &source.homepage),
        ("documentation", &source.documentation),
        ("release", &source.release),
    ];
    for (field, value) in url_fields {
        if let Some(url) = value {
            if let Err(error) = crate::definition::validate_url(field, url) {
                collector.error("URL_INVALID", Some(tool), format!("{tool}: {error}"));
            }
        }
    }
    if let Some(provenance) = &definition.provenance {
        if let Some(url) = &provenance.upstream_repository {
            if let Err(error) = crate::definition::validate_url("upstream_repository", url) {
                collector.error("URL_INVALID", Some(tool), format!("{tool}: {error}"));
            }
        }
    }
}

fn validate_root(collector: &mut Collector, definition: &ToolDefinition) {
    let Requirements {
        root,
        root_condition,
        ..
    } = &definition.requirements;
    if *root == RootRequirement::Conditional && root_condition.is_none() {
        collector.error(
            "ROOT_CONDITION_MISSING",
            Some(definition.id.0.as_str()),
            format!(
                "{}: root is conditional but requirements.root_condition is not documented",
                definition.id
            ),
        );
    }
}

/// Installation methods for which a real installation path can exist; these
/// require an execution definition (§21).
const INSTALLABLE_METHODS: [InstallMethod; 6] = [
    InstallMethod::TermuxPackage,
    InstallMethod::OfficialRelease,
    InstallMethod::SourceBuild,
    InstallMethod::PatchedSource,
    InstallMethod::SystemPackage,
    InstallMethod::LabBundle,
];

fn validate_installation_and_execution(collector: &mut Collector, definition: &ToolDefinition) {
    let tool = definition.id.0.as_str();
    let method = definition.installation.method;

    if method == InstallMethod::TermuxPackage && definition.installation.package.is_none() {
        collector.error(
            "INSTALL_PACKAGE_MISSING",
            Some(tool),
            format!(
                "{tool}: installation.method is termux-package but installation.package is missing"
            ),
        );
    }

    if INSTALLABLE_METHODS.contains(&method) {
        if definition.execution.binaries.is_empty() {
            collector.error(
                "EXECUTION_EMPTY",
                Some(tool),
                format!("{tool}: installable tool declares no execution.binaries"),
            );
        }
        for binary in &definition.execution.binaries {
            if binary.is_empty()
                || !binary.chars().all(|c| {
                    c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '.' | '-' | '_')
                })
                || binary.starts_with('.')
            {
                collector.error(
                    "BINARY_INVALID",
                    Some(tool),
                    format!(
                        "{tool}: binary '{binary}' contains characters outside [a-z0-9._-] or starts with '.'"
                    ),
                );
            }
        }
    }

    // Static safe args must look like plain flags/values, never shell (§21, §44).
    for arg in &definition.execution.args {
        if arg.contains(char::is_whitespace) && !arg.starts_with('"')
            || arg.contains(';')
            || arg.contains('&')
            || arg.contains('|')
            || arg.contains('`')
            || arg.contains('$')
        {
            collector.error(
                "EXECUTION_ARG_INVALID",
                Some(tool),
                format!("{tool}: execution arg '{arg}' contains shell metacharacters"),
            );
        }
    }
}

fn is_safe_flag(flag: &str) -> bool {
    let body = flag
        .strip_prefix("--")
        .or_else(|| flag.strip_prefix('-'))
        .unwrap_or_default();
    !body.is_empty()
        && body
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '='))
}

fn is_plausible_date(date: &str) -> bool {
    let bytes = date.as_bytes();
    bytes.len() == 10
        && bytes[4] == b'-'
        && bytes[7] == b'-'
        && date.chars().enumerate().all(|(i, c)| {
            if i == 4 || i == 7 {
                c == '-'
            } else {
                c.is_ascii_digit()
            }
        })
}

fn validate_dependency_graph(collector: &mut Collector, definitions: &[ToolDefinition]) {
    let ids: std::collections::HashSet<&str> =
        definitions.iter().map(|d| d.id.0.as_str()).collect();

    let mut edges: HashMap<&str, Vec<&str>> = HashMap::new();
    for definition in definitions {
        let tool = definition.id.0.as_str();
        let mut deps = Vec::new();
        for dependency in &definition.dependencies.tools {
            if dependency.0.as_str() == tool {
                collector.error(
                    "DEP_SELF_REFERENCE",
                    Some(tool),
                    format!("{tool}: depends on itself"),
                );
                continue;
            }
            if !ids.contains(dependency.0.as_str()) {
                collector.error(
                    "DEP_MISSING",
                    Some(tool),
                    format!(
                        "{}: dependency '{}' is not present in the registry",
                        tool, dependency
                    ),
                );
                continue;
            }
            deps.push(dependency.0.as_str());
        }
        edges.insert(tool, deps);
    }

    // Cycle detection via iterative DFS with enter/exit markers: hitting an
    // in-progress node through an edge means a cycle (§45).
    #[derive(Clone, Copy, PartialEq)]
    enum Visit {
        InProgress,
        Done,
    }
    let mut state: HashMap<&str, Visit> = HashMap::new();
    for id in ids.iter() {
        if state.contains_key(id) {
            continue;
        }
        // Stack entries are (node, is_exit_marker).
        let mut stack = vec![(*id, false)];
        while let Some((node, exiting)) = stack.pop() {
            if exiting {
                state.insert(node, Visit::Done);
                continue;
            }
            match state.get(node) {
                Some(Visit::Done) => continue,
                Some(Visit::InProgress) => {
                    collector.error(
                        "DEP_CYCLE",
                        Some(node),
                        format!("{node}: circular dependency detected"),
                    );
                    continue;
                }
                None => {}
            }
            state.insert(node, Visit::InProgress);
            stack.push((node, true));
            if let Some(deps) = edges.get(node) {
                for dependency in deps.iter().rev() {
                    match state.get(dependency) {
                        // Back-edge to a node still on the stack: cycle (§45).
                        Some(Visit::InProgress) => collector.error(
                            "DEP_CYCLE",
                            Some(dependency),
                            format!("{dependency}: circular dependency detected"),
                        ),
                        Some(Visit::Done) => {}
                        None => stack.push((dependency, false)),
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use super::*;
    use crate::category::canonical_categories;
    use crate::definition::{
        Dependencies, Execution, InstallMethod, Installation, License, Source, SourceType,
        UpdateMethod, UpdateModel,
    };
    use crate::ToolId;

    fn base_definition(id: &str) -> ToolDefinition {
        ToolDefinition {
            id: ToolId::from_validated(id).unwrap(),
            name: format!("Tool {id}"),
            description: "A test tool".to_string(),
            category: "network".to_string(),
            license: License {
                spdx: Some("MIT".to_string()),
                status: None,
            },
            source: Source {
                kind: SourceType::TermuxPackage,
                repository: Some("termux-packages".to_string()),
                homepage: None,
                documentation: None,
                release: None,
            },
            platform: Default::default(),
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

    fn report_of(definitions: Vec<ToolDefinition>) -> ValidationReport {
        validate_definitions(&definitions, &canonical_categories())
    }

    #[test]
    fn valid_definitions_pass() {
        let report = report_of(vec![base_definition("nmap"), base_definition("ffuf")]);
        assert!(report.is_valid(), "issues: {:?}", report.issues);
        assert_eq!(report.tool_count, 2);
    }

    #[test]
    fn unknown_category_is_error() {
        let mut tool = base_definition("nmap");
        tool.category = "hacking".to_string();
        let report = report_of(vec![tool]);
        assert!(!report.is_valid());
        assert!(report.issues.iter().any(|i| i.code == "CATEGORY_UNKNOWN"));
    }

    #[test]
    fn duplicate_alias_is_error() {
        let mut first = base_definition("tool-one");
        first.aliases = vec!["shared-name".to_string()];
        let mut second = base_definition("tool-two");
        second.aliases = vec!["shared-name".to_string()];
        let report = report_of(vec![first, second]);
        assert!(!report.is_valid());
        assert!(report.issues.iter().any(|i| i.code == "ALIAS_DUPLICATE"));
    }

    #[test]
    fn missing_license_is_error_and_unknown_license_warns() {
        let mut no_license = base_definition("tool-a");
        no_license.license = License {
            spdx: None,
            status: None,
        };
        let report = report_of(vec![no_license]);
        assert!(report.issues.iter().any(|i| i.code == "LICENSE_MISSING"));

        let mut unknown = base_definition("tool-b");
        unknown.license = License {
            spdx: None,
            status: Some("unknown".to_string()),
        };
        let report = report_of(vec![unknown]);
        assert!(report.is_valid());
        assert!(report
            .issues
            .iter()
            .any(|i| i.code == "LICENSE_REVIEW_REQUIRED"));
    }

    #[test]
    fn http_urls_are_rejected() {
        let mut tool = base_definition("nmap");
        tool.source.homepage = Some("http://nmap.org".to_string());
        let report = report_of(vec![tool]);
        assert!(!report.is_valid());
        assert!(report.issues.iter().any(|i| i.code == "URL_INVALID"));
    }

    #[test]
    fn conditional_root_requires_documented_condition() {
        let mut tool = base_definition("nmap");
        tool.requirements.root = RootRequirement::Conditional;
        tool.requirements.root_condition = None;
        let report = report_of(vec![tool.clone()]);
        assert!(report
            .issues
            .iter()
            .any(|i| i.code == "ROOT_CONDITION_MISSING"));

        tool.requirements.root_condition = Some("raw-packet scan types require root".to_string());
        let report = report_of(vec![tool]);
        assert!(report.is_valid());
    }

    #[test]
    fn shell_command_in_execution_args_is_error() {
        let mut tool = base_definition("nmap");
        tool.execution.args = vec!["sh -c 'evil'".to_string()];
        let report = report_of(vec![tool]);
        assert!(!report.is_valid());
        assert!(report
            .issues
            .iter()
            .any(|i| i.code == "EXECUTION_ARG_INVALID"));
    }

    #[test]
    fn missing_and_self_dependencies_are_errors() {
        let mut tool = base_definition("nmap");
        tool.dependencies.tools = vec![ToolId::from_validated("ghost-tool").unwrap()];
        let report = report_of(vec![tool]);
        assert!(report.issues.iter().any(|i| i.code == "DEP_MISSING"));

        let mut self_ref = base_definition("loop");
        self_ref.dependencies.tools = vec![ToolId::from_validated("loop").unwrap()];
        let report = report_of(vec![self_ref]);
        assert!(report.issues.iter().any(|i| i.code == "DEP_SELF_REFERENCE"));
    }

    #[test]
    fn dependency_cycles_are_detected() {
        let mut first = base_definition("tool-a");
        first.dependencies.tools = vec![ToolId::from_validated("tool-b").unwrap()];
        let mut second = base_definition("tool-b");
        second.dependencies.tools = vec![ToolId::from_validated("tool-a").unwrap()];
        let report = report_of(vec![first, second]);
        assert!(report.issues.iter().any(|i| i.code == "DEP_CYCLE"));
    }

    #[test]
    fn unsupported_schema_version_is_reported() {
        let issues: Vec<ValidationIssue> = validate_versions("99", &["1"]).collect();
        assert_eq!(issues.len(), 1);
        assert_eq!(issues[0].code, "SCHEMA_VERSION_UNSUPPORTED");
    }
}
