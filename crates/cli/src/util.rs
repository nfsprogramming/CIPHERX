//! Shared helpers for command handlers: tool-ID validation (Phase 2 §31,
//! Phase 3 §6), configuration JSON rendering with secret masking (§21), and
//! small display utilities.

use cipherx_core::config::Config;
use cipherx_core::error::CipherxError;
use cipherx_registry::{ToolEntry, ToolId};
use serde_json::Value;

/// Validates a tool identifier supplied on the command line.
///
/// Delegates to the registry's canonical `ToolId` validation — the single
/// source of truth for the tool-ID rules (§6): lowercase ASCII letters,
/// digits, `.`, `-`, `_`; must start with a letter or digit. Anything else —
/// path separators, shell metacharacters, Unicode — is rejected as an invalid
/// argument before any registry or storage lookup happens.
pub fn validate_tool_id(raw: &str) -> Result<ToolId, CipherxError> {
    ToolId::from_validated(raw)
}

/// Serializes the configuration to JSON, masking any sensitive-looking keys.
///
/// This is the single masking gate: both human and JSON renderings of
/// configuration pass through it, so secrets never reach stdout (Phase 2 §21).
pub fn config_to_masked_json(config: &Config) -> Result<Value, CipherxError> {
    let mut value = serde_json::to_value(config)
        .map_err(|e| CipherxError::config(format!("Cannot serialize config: {e}")))?;
    mask_sensitive(&mut value);
    Ok(value)
}

/// Suffixes that mark a configuration key as sensitive.
const SENSITIVE_SUFFIXES: [&str; 4] = ["key", "token", "secret", "password"];

/// Replacement text for masked sensitive values.
pub const MASK: &str = "********";

fn mask_sensitive(value: &mut Value) {
    match value {
        Value::Object(map) => {
            for (key, item) in map.iter_mut() {
                let lower = key.to_ascii_lowercase();
                if SENSITIVE_SUFFIXES.iter().any(|s| lower.ends_with(s)) {
                    if let Value::String(text) = item {
                        if !text.is_empty() {
                            *item = Value::String(MASK.to_string());
                        }
                    }
                } else {
                    mask_sensitive(item);
                }
            }
        }
        Value::Array(items) => {
            for item in items.iter_mut() {
                mask_sensitive(item);
            }
        }
        _ => {}
    }
}

/// Looks up a dotted configuration key (e.g. `logging.level`) in a JSON tree.
pub fn config_value_at<'a>(value: &'a Value, key: &str) -> Option<&'a Value> {
    let mut current = value;
    for segment in key.split('.') {
        current = current.get(segment)?;
    }
    Some(current)
}

/// Renders a JSON scalar the way `config get` prints it.
pub fn render_config_value(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        other => other.to_string(),
    }
}

/// Resolves a validated tool ID against the registry, following declared
/// aliases (Phase 6 §40). Canonical IDs resolve directly; anything else may
/// match an alias declared by a registry tool, which is then re-fetched by
/// its canonical ID. No dynamic aliases are ever created from user input.
pub fn resolve_tool(
    registry: &cipherx_registry::InMemoryRegistry,
    id: &ToolId,
) -> Result<ToolEntry, CipherxError> {
    use cipherx_registry::{MatchTier, ToolRegistry};

    match registry.get(id) {
        Ok(entry) => Ok(entry.clone()),
        Err(error) => {
            // Alias resolution only when the raw ID is not itself canonical.
            let hits = registry.search(id.as_str())?;
            let alias_match = hits.into_iter().find(|hit| {
                hit.tier == MatchTier::Alias
                    && hit
                        .definition
                        .aliases
                        .iter()
                        .any(|alias| alias == id.as_str())
            });
            match alias_match {
                Some(hit) => registry.get(&hit.definition.id).cloned(),
                None => Err(error),
            }
        }
    }
}

/// Parses a human timeout (`90`, `90s`, `10m`, `2h`) into milliseconds
/// (Phase 6 §28). Plain numbers are seconds.
pub fn parse_timeout_ms(raw: &str) -> Result<u64, CipherxError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(CipherxError::validation("timeout value is empty"));
    }

    let (value_part, multiplier) = match trimmed.as_bytes()[trimmed.len() - 1] {
        b's' | b'S' => (&trimmed[..trimmed.len() - 1], 1_000u64),
        b'm' | b'M' => (&trimmed[..trimmed.len() - 1], 60_000),
        b'h' | b'H' => (&trimmed[..trimmed.len() - 1], 3_600_000),
        _ => (trimmed, 1_000),
    };

    let value: u64 = value_part.trim().parse().map_err(|_| {
        CipherxError::validation(format!("invalid timeout '{raw}' (try 90, 30s, 10m, 2h)"))
    })?;
    if value == 0 {
        return Err(CipherxError::validation(
            "timeout must be greater than zero",
        ));
    }
    Ok(value * multiplier)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use super::*;
    use serde_json::json;

    #[test]
    fn test_valid_tool_ids() {
        for id in [
            "nmap",
            "ffuf",
            "a1",
            "my-tool",
            "tool_v2",
            "ghidra.headless",
        ] {
            assert!(validate_tool_id(id).is_ok(), "{id} should be valid");
        }
    }

    #[test]
    fn test_malformed_tool_ids_rejected() {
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
            assert!(validate_tool_id(id).is_err(), "{id:?} should be rejected");
        }
        let long = "a".repeat(cipherx_registry::MAX_TOOL_ID_LEN + 1);
        assert!(validate_tool_id(&long).is_err());
    }

    #[test]
    fn test_path_traversal_is_invalid_not_shell_executed() {
        let error = validate_tool_id("../../bin/sh").expect_err("must reject traversal");
        assert!(matches!(error, CipherxError::ValidationError { .. }));
    }

    #[test]
    fn test_parse_timeout_units() {
        assert_eq!(parse_timeout_ms("90").unwrap(), 90_000);
        assert_eq!(parse_timeout_ms("30s").unwrap(), 30_000);
        assert_eq!(parse_timeout_ms("10m").unwrap(), 600_000);
        assert_eq!(parse_timeout_ms("2h").unwrap(), 7_200_000);
        assert_eq!(parse_timeout_ms(" 5s ").unwrap(), 5_000);
        assert!(parse_timeout_ms("0").is_err());
        assert!(parse_timeout_ms("-1").is_err());
        assert!(parse_timeout_ms("abc").is_err());
        assert!(parse_timeout_ms("").is_err());
    }

    #[test]
    fn test_masking_and_lookup() {
        let mut value = json!({
            "general": { "auto_update": false },
            "future_auth": { "api_key": "supersecret", "empty_key": "" }
        });
        mask_sensitive(&mut value);
        assert_eq!(value["future_auth"]["api_key"], json!(MASK));
        assert_eq!(value["future_auth"]["empty_key"], json!(""));

        let config = config_to_masked_json(&Config::default()).expect("serialize");
        assert!(config_value_at(&config, "network.timeout_secs").is_some());
        assert!(config_value_at(&config, "does.not.exist").is_none());
        assert_eq!(render_config_value(&json!("info")), "info");
        assert_eq!(render_config_value(&json!(30)), "30");
        assert_eq!(render_config_value(&json!(true)), "true");
    }
}
