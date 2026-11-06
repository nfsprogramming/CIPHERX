//! Registry loading (Phase 3 §34).
//!
//! The canonical registry is authored as YAML files in the repository
//! (`registry/`) and embedded into the binary at compile time. Loading is:
//! parse manifest → verify schema version → parse categories → parse every
//! tool file → semantic validation → typed registry. Any failure is a hard
//! error: CIPHERX never continues with silently incomplete metadata.
//!
//! There are no network requests and no filesystem lookups at load time, so
//! loading stays lightweight and deterministic (§47).

use crate::category::{canonical_categories, Category};
use crate::definition::ToolDefinition;
use crate::validation::{validate_definitions, validate_versions, Severity, ValidationReport};
use crate::InMemoryRegistry;
use cipherx_core::error::CipherxError;
use serde::{Deserialize, Serialize};

/// Schema versions this loader understands (§32). Unsupported versions are
/// rejected with a clear message so future migrations are explicit.
pub const SUPPORTED_SCHEMA_VERSIONS: [&str; 1] = ["1"];

/// The registry manifest, separating schema version from catalog version
/// (§32, §33).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct RegistryManifest {
    pub schema_version: String,
    pub registry_version: String,
}

/// Canonical manifest (§32, §33).
const MANIFEST_YAML: &str = include_str!("../../../registry/registry.yaml");
/// Canonical frozen category descriptions (§12).
const CATEGORIES_YAML: &str = include_str!("../../../registry/categories.yaml");
/// Canonical tool definitions, one file per tool (§28).
const TOOL_FILES: &[(&str, &str)] = &[
    (
        "binwalk",
        include_str!("../../../registry/tools/binwalk.yaml"),
    ),
    (
        "exiftool",
        include_str!("../../../registry/tools/exiftool.yaml"),
    ),
    ("ffuf", include_str!("../../../registry/tools/ffuf.yaml")),
    ("gdb", include_str!("../../../registry/tools/gdb.yaml")),
    ("jadx", include_str!("../../../registry/tools/jadx.yaml")),
    ("lynis", include_str!("../../../registry/tools/lynis.yaml")),
    ("nmap", include_str!("../../../registry/tools/nmap.yaml")),
    (
        "nuclei",
        include_str!("../../../registry/tools/nuclei.yaml"),
    ),
    (
        "radare2",
        include_str!("../../../registry/tools/radare2.yaml"),
    ),
    ("trivy", include_str!("../../../registry/tools/trivy.yaml")),
    ("yara", include_str!("../../../registry/tools/yara.yaml")),
    (
        "apktool",
        include_str!("../../../registry/tools/apktool.yaml"),
    ),
];

/// Parses the registry manifest.
pub fn parse_manifest(yaml: &str) -> Result<RegistryManifest, CipherxError> {
    serde_yaml::from_str(yaml)
        .map_err(|e| CipherxError::registry(format!("malformed registry manifest: {e}")))
}

/// Parses a single tool definition file.
pub fn parse_tool_definition(yaml: &str) -> Result<ToolDefinition, CipherxError> {
    serde_yaml::from_str(yaml)
        .map_err(|e| CipherxError::registry(format!("malformed tool definition: {e}")))
}

/// Parses the category file and enforces the frozen category set (§12).
pub fn parse_categories(yaml: &str) -> Result<Vec<Category>, CipherxError> {
    #[derive(serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    struct CategoriesFile {
        categories: Vec<Category>,
    }
    let file: CategoriesFile = serde_yaml::from_str(yaml)
        .map_err(|e| CipherxError::registry(format!("malformed categories file: {e}")))?;

    let canonical = canonical_categories();
    if file.categories.len() != canonical.len() {
        return Err(CipherxError::registry(format!(
            "categories file defines {} categories but exactly {} are required",
            file.categories.len(),
            canonical.len()
        )));
    }
    for category in &file.categories {
        if !crate::category::CATEGORY_IDS.contains(&category.id.as_str()) {
            return Err(CipherxError::registry(format!(
                "categories file defines unknown category id '{}'",
                category.id
            )));
        }
    }
    let mut loaded_ids: Vec<&str> = file.categories.iter().map(|c| c.id.as_str()).collect();
    let mut canonical_ids: Vec<&str> = canonical.iter().map(|c| c.id.as_str()).collect();
    loaded_ids.sort_unstable();
    canonical_ids.sort_unstable();
    if loaded_ids != canonical_ids {
        return Err(CipherxError::registry(
            "categories file does not match the frozen category set exactly",
        ));
    }
    Ok(file.categories)
}

/// Validates the embedded catalog without failing fast, producing a full
/// report for `cipherx registry validate` (§30).
pub fn validate_embedded() -> ValidationReport {
    match parse_embedded_parts() {
        Ok((_, categories, definitions)) => validate_definitions(&definitions, &categories),
        Err(error) => ValidationReport {
            tool_count: 0,
            category_count: 0,
            issues: vec![crate::ValidationIssue {
                severity: Severity::Error,
                code: "LOAD_FAILED".to_string(),
                tool: None,
                message: error.to_string(),
            }],
        },
    }
}

type EmbeddedParts = (RegistryManifest, Vec<Category>, Vec<ToolDefinition>);

fn parse_embedded_parts() -> Result<EmbeddedParts, CipherxError> {
    let manifest = parse_manifest(MANIFEST_YAML)?;
    let categories = parse_categories(CATEGORIES_YAML)?;

    let mut definitions = Vec::new();
    for (name, yaml) in TOOL_FILES {
        definitions.push(
            parse_tool_definition(yaml)
                .map_err(|e| CipherxError::registry(format!("tool file '{name}': {}", e)))?,
        );
    }
    Ok((manifest, categories, definitions))
}

/// Loads the canonical embedded registry, failing closed on any validation
/// error (§31, §34).
pub fn load_embedded() -> Result<InMemoryRegistry, CipherxError> {
    let (manifest, categories, definitions) = parse_embedded_parts()?;

    let version_issues: Vec<_> =
        validate_versions(&manifest.schema_version, &SUPPORTED_SCHEMA_VERSIONS).collect();
    if !version_issues.is_empty() {
        return Err(CipherxError::registry(
            version_issues
                .iter()
                .map(|issue| issue.message.clone())
                .collect::<Vec<_>>()
                .join("; "),
        ));
    }

    let report = validate_definitions(&definitions, &categories);
    if !report.is_valid() {
        let details: Vec<String> = report
            .issues
            .iter()
            .filter(|issue| issue.severity == Severity::Error)
            .take(5)
            .map(|issue| format!("[{}] {}", issue.code, issue.message))
            .collect();
        return Err(CipherxError::registry(format!(
            "registry validation failed with {} error(s); refusing to load. First issues: {}",
            report.error_count(),
            details.join("; ")
        )));
    }

    let mut registry = InMemoryRegistry::new();
    registry.set_metadata(categories, manifest.registry_version);
    for definition in definitions {
        registry.insert(definition)?;
    }
    Ok(registry)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use super::*;
    use crate::ToolRegistry;

    #[test]
    fn embedded_registry_is_valid_and_complete() {
        let registry = load_embedded().unwrap();
        assert!(
            registry.count() >= 10,
            "expected a substantial initial catalog"
        );
        assert_eq!(registry.categories().len(), 14);
        assert!(!registry.registry_version().is_empty());
        // Every summary is derivable and sorted listing works.
        assert_eq!(registry.list().unwrap().len(), registry.count());
    }

    #[test]
    fn embedded_registry_validate_command_data() {
        let report = validate_embedded();
        assert!(report.is_valid(), "issues: {:?}", report.issues);
        assert_eq!(report.tool_count, TOOL_FILES.len());
        assert_eq!(report.category_count, 14);
    }

    #[test]
    fn malformed_yaml_is_rejected() {
        assert!(parse_tool_definition("id: [unclosed").is_err());
    }

    #[test]
    fn unknown_schema_field_is_rejected() {
        let yaml = "---\nid: nmap\nname: Nmap\ndescription: Scanner\ncategory: network\nlicense:\n  spdx: GPL-2.0-only\nsource:\n  type: termux-package\ninstalled: true\n";
        let error = parse_tool_definition(yaml).unwrap_err();
        assert!(error.to_string().contains("unknown field"), "{error}");
    }

    #[test]
    fn invalid_tool_id_in_yaml_is_rejected() {
        let yaml = "---\nid: ../evil\nname: Evil\ndescription: x\ncategory: network\nlicense:\n  spdx: MIT\nsource:\n  type: termux-package\n";
        assert!(parse_tool_definition(yaml).is_err());
    }

    #[test]
    fn unsupported_schema_version_is_rejected() {
        let manifest =
            parse_manifest("schema_version: \"99\"\nregistry_version: \"0.1.0\"").unwrap();
        assert_eq!(manifest.schema_version, "99");
        assert!(!SUPPORTED_SCHEMA_VERSIONS.contains(&manifest.schema_version.as_str()));
    }

    #[test]
    fn categories_file_must_match_frozen_set() {
        parse_categories(CATEGORIES_YAML).unwrap();
        let mutated = CATEGORIES_YAML.replacen("id: network", "id: hacking", 1);
        assert!(parse_categories(&mutated).is_err());
    }
}
