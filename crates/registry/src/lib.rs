//! CIPHERX Tool Registry (Phase 3).
//!
//! The registry is the declarative source of truth describing every tool
//! CIPHERX can potentially manage. It knows what a tool *is* — identity,
//! provenance, license, requirements, installation strategy. Mutable
//! installation state lives in storage, never here (§13).
//!
//! The registry knows nothing about terminals, prompts, process spawning,
//! installation execution, or AI (§42).

pub mod category;
pub mod definition;
pub mod loader;
pub mod search;
pub mod validation;

pub use category::{canonical_categories, Category, CATEGORY_IDS};
pub use definition::{
    Architecture, CompatibilityNotes, Dependencies, Execution, InstallMethod, Installation,
    Integrity, License, Platform, Provenance, Requirements, RootRequirement, Security, Source,
    SourceType, TermuxSupport, ToolDefinition, UpdateMethod, UpdateModel, Usage, UsageMode,
    Verification,
};
pub use loader::{load_embedded, validate_embedded, RegistryManifest, SUPPORTED_SCHEMA_VERSIONS};
pub use search::{MatchTier, SearchHit};
pub use validation::{Severity, ValidationIssue, ValidationReport};

use cipherx_core::error::CipherxError;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Maximum accepted length for a tool identifier (§6).
pub const MAX_TOOL_ID_LEN: usize = 64;

/// Unique stable identifier for a tool (§6): lowercase ASCII, no spaces, no
/// path separators, no shell syntax, no embedded version.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ToolId(pub String);

impl ToolId {
    /// Constructs a validated `ToolId`, rejecting anything unsafe (§44).
    pub fn from_validated(raw: &str) -> Result<Self, CipherxError> {
        let reject =
            |reason: &str| CipherxError::validation(format!("Invalid tool id '{raw}': {reason}"));

        if raw.is_empty() {
            return Err(reject("must not be empty"));
        }
        if raw.len() > MAX_TOOL_ID_LEN {
            return Err(reject(&format!(
                "must be at most {MAX_TOOL_ID_LEN} characters"
            )));
        }
        let first = raw.chars().next().unwrap_or_default();
        if !first.is_ascii_lowercase() && !first.is_ascii_digit() {
            return Err(reject("must start with a lowercase letter or digit"));
        }
        if !raw.chars().all(|c| {
            c.is_ascii_lowercase() || c.is_ascii_digit() || c == '.' || c == '-' || c == '_'
        }) {
            return Err(reject(
                "only lowercase letters, digits, '.', '-' and '_' are allowed",
            ));
        }
        Ok(ToolId(raw.to_string()))
    }

    /// The identifier as a plain string.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Display for ToolId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl Serialize for ToolId {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.0)
    }
}

impl<'de> Deserialize<'de> for ToolId {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = String::deserialize(deserializer)?;
        ToolId::from_validated(&raw).map_err(serde::de::Error::custom)
    }
}

impl std::str::FromStr for ToolId {
    type Err = CipherxError;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        ToolId::from_validated(s)
    }
}

/// Summary projection of a tool, kept for the Phase 1/2 service contracts.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolEntry {
    pub id: ToolId,
    pub name: String,
    /// The registry describes tools, not releases; installed versions live in
    /// storage (§13).
    pub version: String,
    pub description: String,
    pub homepage: Option<String>,
    pub license: String,
    pub categories: Vec<String>,
    pub platforms: Vec<String>,
    pub dependencies: Vec<ToolId>,
}

impl From<&ToolDefinition> for ToolEntry {
    fn from(definition: &ToolDefinition) -> Self {
        Self {
            id: definition.id.clone(),
            name: definition.name.clone(),
            version: "unspecified".to_string(),
            description: definition.description.clone(),
            homepage: definition.source.homepage.clone(),
            license: definition
                .license
                .spdx
                .clone()
                .unwrap_or_else(|| "unknown".to_string()),
            categories: vec![definition.category.clone()],
            platforms: definition
                .platform
                .architecture
                .iter()
                .map(|a| a.as_str().to_string())
                .collect(),
            dependencies: definition.dependencies.tools.clone(),
        }
    }
}

/// Trait for tool registry operations (§4).
pub trait ToolRegistry {
    /// Loads the registry from its source, failing closed (§34).
    fn load(&mut self) -> Result<(), CipherxError>;

    /// Returns a tool summary by ID.
    fn get(&self, id: &ToolId) -> Result<&ToolEntry, CipherxError>;

    /// Lists all tool summaries.
    fn list(&self) -> Result<Vec<&ToolEntry>, CipherxError>;

    /// Returns the number of registered tools.
    fn count(&self) -> usize;

    /// Returns the full tool definition by ID.
    fn get_definition(&self, id: &ToolId) -> Result<&ToolDefinition, CipherxError>;

    /// Lists all full tool definitions, ordered by ID.
    fn list_definitions(&self) -> Result<Vec<&ToolDefinition>, CipherxError>;

    /// Deterministic ranked search (§41).
    fn search(&self, query: &str) -> Result<Vec<SearchHit<'_>>, CipherxError>;

    /// The frozen category set.
    fn categories(&self) -> &[Category];

    /// Registry catalog version (§33), separate from the schema version.
    fn registry_version(&self) -> &str;
}

/// In-memory registry backed by the canonical embedded catalog.
#[derive(Debug, Default)]
pub struct InMemoryRegistry {
    definitions: HashMap<ToolId, ToolDefinition>,
    summaries: HashMap<ToolId, ToolEntry>,
    categories: Vec<Category>,
    registry_version: String,
    loaded: bool,
}

impl InMemoryRegistry {
    /// Creates an empty registry; call [`ToolRegistry::load`] to populate it.
    pub fn new() -> Self {
        Self::default()
    }

    /// Inserts a validated definition (used by the loader and tests).
    /// Does not run semantic validation — that is the validator's job.
    pub fn insert(&mut self, definition: ToolDefinition) -> Result<(), CipherxError> {
        if self.definitions.contains_key(&definition.id) {
            return Err(CipherxError::registry(format!(
                "duplicate tool id '{}'",
                definition.id
            )));
        }
        self.summaries
            .insert(definition.id.clone(), ToolEntry::from(&definition));
        self.definitions.insert(definition.id.clone(), definition);
        Ok(())
    }

    /// Records the frozen category set and registry version.
    pub fn set_metadata(&mut self, categories: Vec<Category>, registry_version: String) {
        self.categories = categories;
        self.registry_version = registry_version;
    }

    /// Whether the registry has been loaded.
    pub fn is_loaded(&self) -> bool {
        self.loaded
    }
}

impl ToolRegistry for InMemoryRegistry {
    fn load(&mut self) -> Result<(), CipherxError> {
        let loaded = loader::load_embedded()?;
        *self = loaded;
        Ok(())
    }

    fn get(&self, id: &ToolId) -> Result<&ToolEntry, CipherxError> {
        self.summaries
            .get(id)
            .ok_or_else(|| CipherxError::tool_not_found(id.to_string()))
    }

    fn list(&self) -> Result<Vec<&ToolEntry>, CipherxError> {
        let mut entries: Vec<&ToolEntry> = self.summaries.values().collect();
        entries.sort_by(|a, b| a.id.0.cmp(&b.id.0));
        Ok(entries)
    }

    fn count(&self) -> usize {
        self.definitions.len()
    }

    fn get_definition(&self, id: &ToolId) -> Result<&ToolDefinition, CipherxError> {
        self.definitions
            .get(id)
            .ok_or_else(|| CipherxError::tool_not_found(id.to_string()))
    }

    fn list_definitions(&self) -> Result<Vec<&ToolDefinition>, CipherxError> {
        let mut definitions: Vec<&ToolDefinition> = self.definitions.values().collect();
        definitions.sort_by(|a, b| a.id.0.cmp(&b.id.0));
        Ok(definitions)
    }

    fn search(&self, query: &str) -> Result<Vec<SearchHit<'_>>, CipherxError> {
        Ok(search::search(self.definitions.values(), query))
    }

    fn categories(&self) -> &[Category] {
        &self.categories
    }

    fn registry_version(&self) -> &str {
        &self.registry_version
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use super::*;

    #[test]
    fn tool_id_validation_rules() {
        for id in [
            "nmap",
            "ffuf",
            "a1",
            "my-tool",
            "tool_v2",
            "ghidra.headless",
        ] {
            assert!(ToolId::from_validated(id).is_ok(), "{id} should be valid");
        }
        for id in [
            "",
            ".hidden",
            "-flag",
            "../etc/passwd",
            "a/b",
            "a b",
            "nmap;rm",
            "$PATH",
            "Nmap",
            "nmap✓",
        ] {
            assert!(
                ToolId::from_validated(id).is_err(),
                "{id:?} should be rejected"
            );
        }
        let long = "a".repeat(MAX_TOOL_ID_LEN + 1);
        assert!(ToolId::from_validated(&long).is_err());
    }

    #[test]
    fn tool_id_serde_roundtrip_and_rejection() {
        let id = ToolId::from_validated("nmap").unwrap();
        let json = serde_json::to_string(&id).unwrap();
        assert_eq!(json, "\"nmap\"");
        let parsed: ToolId = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed, id);
        assert!(serde_json::from_str::<ToolId>("\"../bad\"").is_err());
    }

    #[test]
    fn summary_projection_preserves_identity() {
        let yaml = "---\nid: nmap\nname: Nmap\ndescription: Scanner\ncategory: network\nlicense:\n  spdx: GPL-2.0-only\nsource:\n  type: termux-package\n";
        let definition: ToolDefinition = serde_yaml::from_str(yaml).unwrap();
        let summary = ToolEntry::from(&definition);
        assert_eq!(summary.id, definition.id);
        assert_eq!(summary.license, "GPL-2.0-only");
        assert_eq!(summary.categories, vec!["network"]);
    }

    #[test]
    fn empty_registry_reports_zero() {
        let registry = InMemoryRegistry::new();
        assert_eq!(registry.count(), 0);
        assert!(!registry.is_loaded());
        assert!(registry.list().unwrap().is_empty());
    }

    #[test]
    fn get_missing_tool_is_tool_not_found() {
        let registry = InMemoryRegistry::new();
        let result = registry.get(&ToolId::from_validated("nope").unwrap());
        assert!(matches!(
            result.unwrap_err(),
            CipherxError::ToolNotFound { .. }
        ));
    }
}
