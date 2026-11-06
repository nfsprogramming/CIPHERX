//! Shared per-invocation application context (Phase 2 §23).
//!
//! Explicit dependency ownership instead of global singletons: every command
//! handler receives `&CommandContext` with the output abstraction, loaded
//! configuration, and detected environment.

use crate::exit_codes::ExitCode;
use crate::output::{Output, OutputConfig};
use cipherx_core::config::Config;
use cipherx_core::env::Environment;
use cipherx_core::error::CipherxError;
use std::path::PathBuf;

/// Where the active configuration came from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConfigOrigin {
    /// Loaded from a file (`--config`, `CIPHERX_CONFIG`, or default path).
    File(PathBuf),
    /// No file found; compiled defaults are in effect.
    Defaults,
}

impl ConfigOrigin {
    /// Path text for display purposes.
    pub fn display_path(&self) -> String {
        match self {
            ConfigOrigin::File(path) => path.display().to_string(),
            ConfigOrigin::Defaults => "defaults (no config file found)".to_string(),
        }
    }
}

/// Application context handed to every command handler.
pub struct CommandContext {
    pub output: Output,
    pub config: Config,
    pub config_origin: ConfigOrigin,
    pub environment: Environment,
}

impl CommandContext {
    /// Builds the context for one invocation.
    pub fn new(output_config: OutputConfig, config: Config, config_origin: ConfigOrigin) -> Self {
        Self {
            output: Output::new(output_config),
            config,
            config_origin,
            environment: Environment::detect(),
        }
    }

    /// Renders a command failure in the active output mode.
    pub fn render_error(&self, error: &CipherxError) {
        if self.output.is_json() {
            let envelope = error_envelope(error);
            self.output.print_json(&envelope);
        } else {
            let rendered = render_user_facing_deduped(error);
            self.output.println(&rendered);
        }
    }

    /// Exit code for a command failure, derived from the error category.
    pub fn exit_code_for(&self, error: &CipherxError) -> ExitCode {
        ExitCode::from(&error.category())
    }
}

/// Renders a command failure for humans, de-duplicating remediation hints.
///
/// Some core errors (e.g. `ToolNotFound`) already embed their remediation in
/// the message text; only append it when it is not already present.
pub fn render_user_facing_deduped(error: &CipherxError) -> String {
    let category = error.machine_category();
    let message = error.to_string();
    if let Some(remediation) = error.remediation() {
        if !message.contains(&remediation) {
            return format!("ERROR [{category}]\n\n{message}\n\n{remediation}");
        }
    }
    format!("ERROR [{category}]\n\n{message}")
}

/// Builds the machine-readable error envelope (Phase 2 §24).
pub fn error_envelope(error: &CipherxError) -> serde_json::Value {
    serde_json::json!({
        "status": "error",
        "error": {
            "code": i32::from(ExitCode::from(&error.category())),
            "category": error.machine_category(),
            "message": error.to_string(),
        }
    })
}

/// Builds the machine-readable success envelope (Phase 2 §24).
pub fn ok_envelope(data: serde_json::Value) -> serde_json::Value {
    serde_json::json!({
        "status": "ok",
        "data": data,
    })
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use super::*;
    use crate::output::{OutputConfig, OutputMode};

    fn ctx() -> CommandContext {
        CommandContext::new(
            OutputConfig {
                mode: OutputMode::Json,
                verbosity: crate::output::Verbosity::Normal,
                color: false,
            },
            Config::default(),
            ConfigOrigin::Defaults,
        )
    }

    #[test]
    fn test_error_envelope_shape() {
        let error = CipherxError::tool_not_found("nmap");
        let envelope = error_envelope(&error);
        assert_eq!(envelope["status"], "error");
        assert_eq!(envelope["error"]["code"], 4);
        assert_eq!(envelope["error"]["category"], "TOOL_NOT_FOUND");
        assert!(envelope["error"]["message"]
            .as_str()
            .unwrap_or_default()
            .contains("nmap"));
    }

    #[test]
    fn test_ok_envelope_shape() {
        let envelope = ok_envelope(serde_json::json!({ "tools": [] }));
        assert_eq!(envelope["status"], "ok");
        assert!(envelope["data"]["tools"].is_array());
    }

    #[test]
    fn test_exit_code_mapping_via_context() {
        let context = ctx();
        let error = CipherxError::validation("bad");
        assert_eq!(context.exit_code_for(&error), ExitCode::InvalidArgument);
    }
}
