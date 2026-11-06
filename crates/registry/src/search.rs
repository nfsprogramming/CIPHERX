//! Deterministic ranked search over the registry (Phase 3 §41).
//!
//! Ranking rules, in strict priority order:
//!
//! 1. exact ID match
//! 2. exact name match (case-insensitive)
//! 3. exact alias match (case-insensitive)
//! 4. category ID contains the query
//! 5. tag contains the query
//! 6. description contains the query
//!
//! A tool is placed in the highest tier it matches. Results are ordered by
//! tier, then by tool ID — the same query always produces the same order.
//! Empty or whitespace-only queries return no results. No fuzzy matching and
//! no network access.

use crate::definition::ToolDefinition;

/// Search match tiers in priority order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum MatchTier {
    ExactId,
    ExactName,
    Alias,
    Category,
    Tag,
    Description,
}

impl MatchTier {
    /// Stable machine-readable name used in JSON output.
    pub fn as_str(self) -> &'static str {
        match self {
            MatchTier::ExactId => "exact-id",
            MatchTier::ExactName => "exact-name",
            MatchTier::Alias => "alias",
            MatchTier::Category => "category",
            MatchTier::Tag => "tag",
            MatchTier::Description => "description",
        }
    }
}

/// A single search result.
#[derive(Debug, Clone)]
pub struct SearchHit<'a> {
    /// The highest tier the tool matched.
    pub tier: MatchTier,
    /// The matching tool definition.
    pub definition: &'a ToolDefinition,
}

/// Runs the ranked search over the given definitions.
pub fn search<'a>(
    definitions: impl IntoIterator<Item = &'a ToolDefinition>,
    query: &str,
) -> Vec<SearchHit<'a>> {
    let needle = query.trim().to_lowercase();
    if needle.is_empty() {
        return Vec::new();
    }

    let mut hits: Vec<SearchHit> = Vec::new();
    for definition in definitions {
        let id = definition.id.0.to_lowercase();
        let name = definition.name.to_lowercase();
        let aliases = definition
            .aliases
            .iter()
            .map(|a| a.to_lowercase())
            .collect::<Vec<_>>();
        let category = definition.category.to_lowercase();
        let tags = definition
            .tags
            .iter()
            .map(|t| t.to_lowercase())
            .collect::<Vec<_>>();
        let description = definition.description.to_lowercase();

        let tier = if id == needle {
            Some(MatchTier::ExactId)
        } else if name == needle {
            Some(MatchTier::ExactName)
        } else if aliases.contains(&needle) {
            Some(MatchTier::Alias)
        } else if category.contains(&needle) {
            Some(MatchTier::Category)
        } else if tags.iter().any(|t| t.contains(&needle)) {
            Some(MatchTier::Tag)
        } else if description.contains(&needle) {
            Some(MatchTier::Description)
        } else {
            None
        };

        if let Some(tier) = tier {
            hits.push(SearchHit { tier, definition });
        }
    }

    hits.sort_by(|a, b| {
        a.tier
            .cmp(&b.tier)
            .then_with(|| a.definition.id.0.cmp(&b.definition.id.0))
    });
    hits
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use super::*;
    use crate::definition::{
        Dependencies, Execution, InstallMethod, Installation, License, Source, SourceType,
        ToolDefinition,
    };
    use crate::ToolId;

    fn definition(
        id: &str,
        name: &str,
        category: &str,
        tags: &[&str],
        description: &str,
    ) -> ToolDefinition {
        ToolDefinition {
            id: ToolId::from_validated(id).unwrap(),
            name: name.to_string(),
            description: description.to_string(),
            category: category.to_string(),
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
            update: crate::UpdateModel {
                method: crate::UpdateMethod::TermuxPackage,
            },
            verification: None,
            integrity: None,
            security: Default::default(),
            usage: Default::default(),
            compatibility: Default::default(),
            aliases: Vec::new(),
            tags: tags.iter().map(|t| t.to_string()).collect(),
            provenance: None,
        }
    }

    #[test]
    fn exact_id_beats_everything() {
        let nmap = definition("nmap", "Nmap", "network", &["scanner"], "Network scanner");
        let netcat = definition("netcat", "Netcat", "network", &["relay"], "Relay tool");
        let hits = search([&nmap, &netcat], "nmap");
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].tier, MatchTier::ExactId);
        assert_eq!(hits[0].definition.id.0, "nmap");
    }

    #[test]
    fn tiers_are_ordered_deterministically() {
        let by_tag = definition("zebra-tool", "Zebra", "network", &["scanner"], "Nothing");
        let by_description = definition(
            "alpha-tool",
            "Alpha",
            "web",
            &["other"],
            "A scanner for tests",
        );
        let by_name = definition("beta-tool", "Scanner", "web", &["other"], "Nothing");
        let hits = search([&by_tag, &by_description, &by_name], "scanner");
        let tiers: Vec<MatchTier> = hits.iter().map(|h| h.tier).collect();
        assert_eq!(
            tiers,
            vec![MatchTier::ExactName, MatchTier::Tag, MatchTier::Description]
        );
    }

    #[test]
    fn alias_match_is_recognized() {
        let mut nmap = definition("nmap", "Nmap", "network", &[], "Scanner");
        nmap.aliases = vec!["network-mapper".to_string()];
        let hits = search([&nmap], "network-mapper");
        assert_eq!(hits[0].tier, MatchTier::Alias);
    }

    #[test]
    fn empty_and_unknown_queries_return_nothing() {
        let nmap = definition("nmap", "Nmap", "network", &[], "Scanner");
        assert!(search([&nmap], "").is_empty());
        assert!(search([&nmap], "   ").is_empty());
        assert!(search([&nmap], "zzz-no-such-thing").is_empty());
    }
}
