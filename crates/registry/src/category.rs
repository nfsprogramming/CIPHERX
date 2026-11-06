//! The frozen CIPHERX category model (Phase 3 §12).
//!
//! Categories are fixed in code so arbitrary categories cannot proliferate;
//! `registry/categories.yaml` must mirror this list exactly and the loader
//! enforces that.

use serde::{Deserialize, Serialize};

/// Stable category IDs in canonical order (§12).
pub const CATEGORY_IDS: [&str; 14] = [
    "recon",
    "network",
    "web",
    "android",
    "reverse",
    "forensics",
    "password",
    "wireless",
    "defensive",
    "labs",
    "awareness",
    "ai-security",
    "auditing",
    "core",
];

/// A registry category: stable ID plus human-readable metadata.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Category {
    /// Stable ID, one of [`CATEGORY_IDS`].
    pub id: String,
    /// Display name, e.g. `Network Security`.
    pub name: String,
    /// Short description of the category's scope.
    pub description: String,
}

/// The canonical category set with display names (§12).
pub fn canonical_categories() -> Vec<Category> {
    const DEFINITIONS: [(&str, &str, &str); 14] = [
        (
            "recon",
            "Recon & OSINT",
            "Information gathering and open-source intelligence",
        ),
        (
            "network",
            "Network Security",
            "Network scanning, enumeration and traffic analysis",
        ),
        (
            "web",
            "Web Security",
            "Web application and API security testing",
        ),
        (
            "android",
            "Android Security",
            "Android application and device security analysis",
        ),
        (
            "reverse",
            "Reverse Engineering",
            "Binary analysis and reverse engineering",
        ),
        (
            "forensics",
            "Digital Forensics",
            "File, memory and artifact forensics",
        ),
        (
            "password",
            "Password & Authentication Security",
            "Password auditing and authentication testing",
        ),
        (
            "wireless",
            "Wireless / Bluetooth / SDR",
            "Wireless, Bluetooth and software-defined radio analysis",
        ),
        (
            "defensive",
            "Defensive Security",
            "Detection, hardening and vulnerability management",
        ),
        (
            "labs",
            "Cybersecurity Labs",
            "Intentionally vulnerable environments for training",
        ),
        (
            "awareness",
            "Security Awareness / Social Engineering Simulation",
            "Controlled awareness and phishing simulation",
        ),
        (
            "ai-security",
            "AI Security",
            "Security of AI/ML systems and models",
        ),
        (
            "auditing",
            "System / Security Auditing",
            "Host and configuration auditing",
        ),
        ("core", "CIPHERX Core", "Core platform capabilities"),
    ];
    DEFINITIONS
        .into_iter()
        .map(|(id, name, description)| Category {
            id: id.to_string(),
            name: name.to_string(),
            description: description.to_string(),
        })
        .collect()
}

/// Display name for a category ID, if it belongs to the frozen set.
pub fn display_name(id: &str) -> Option<&'static str> {
    match id {
        "recon" => Some("Recon & OSINT"),
        "network" => Some("Network Security"),
        "web" => Some("Web Security"),
        "android" => Some("Android Security"),
        "reverse" => Some("Reverse Engineering"),
        "forensics" => Some("Digital Forensics"),
        "password" => Some("Password & Authentication Security"),
        "wireless" => Some("Wireless / Bluetooth / SDR"),
        "defensive" => Some("Defensive Security"),
        "labs" => Some("Cybersecurity Labs"),
        "awareness" => Some("Security Awareness / Social Engineering Simulation"),
        "ai-security" => Some("AI Security"),
        "auditing" => Some("System / Security Auditing"),
        "core" => Some("CIPHERX Core"),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frozen_set_has_fourteen_unique_ids() {
        assert_eq!(CATEGORY_IDS.len(), 14);
        let mut sorted = CATEGORY_IDS;
        sorted.sort_unstable();
        sorted.windows(2).for_each(|w| assert_ne!(w[0], w[1]));
        assert_eq!(canonical_categories().len(), 14);
    }

    #[test]
    fn display_name_covers_all_ids() {
        for id in CATEGORY_IDS {
            assert!(display_name(id).is_some(), "missing display name for {id}");
        }
        assert!(display_name("nope").is_none());
    }
}
