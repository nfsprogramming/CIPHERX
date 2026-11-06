use crate::env::Environment;
use crate::exit_codes::ExitCode;
use crate::output::{Output, OutputConfig};
use std::path::PathBuf;

/// Shared application context passed explicitly to every command handler.
/// Avoids global mutable singletons; each command receives ownership of the
/// services it needs through this struct.
pub struct CommandContext {
    pub output: Output,
    pub environment: Environment,
    pub config_path: Option<PathBuf>,
}

impl CommandContext {
    pub fn new(output_config: OutputConfig, config_path: Option<PathBuf>) -> Self {
        Self {
            output: Output::new(output_config),
            environment: Environment::detect(),
            config_path,
        }
    }

    /// Emit a structured JSON error envelope on stderr-adjacent stdout and
    /// terminate with the exit code matching the error category.
    pub fn fail<T: serde::Serialize>(&self, code: ExitCode, message: &str) -> ! {
        if self.output.is_json() {
            let envelope = serde_json::json!({
                "status": "error",
                "error": {
                    "code": code.as_i32(),
                    "message": message,
                }
            });
            self.output.print_json_value(&envelope);
        } else {
            self.output.error(message);
        }
        code.exit();
    }

    /// Phase-status refusal: a command whose backend is not yet implemented.
    pub fn not_ready(&self, feature: &str) -> ! {
        let message = format!("{} is not available in this phase.", feature);
        self.fail(ExitCode::CommandNotFound, &message);
    }
}