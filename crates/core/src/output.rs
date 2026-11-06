use serde::{Serialize, Serializer};
use serde_json::Value;
use std::io::{self, Write};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OutputMode {
    Human,
    Json,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verbosity {
    Quiet,
    Normal,
    Verbose,
}

#[derive(Debug, Clone)]
pub struct OutputConfig {
    pub mode: OutputMode,
    pub verbosity: Verbosity,
    pub color: bool,
}

impl Default for OutputConfig {
    fn default() -> Self {
        Self {
            mode: OutputMode::Human,
            verbosity: Verbosity::Normal,
            color: true,
        }
    }
}

pub struct Output {
    config: OutputConfig,
    stdout: io::Stdout,
    stderr: io::Stderr,
}

impl Output {
    pub fn new(config: OutputConfig) -> Self {
        Self {
            config,
            stdout: io::stdout(),
            stderr: io::stderr(),
        }
    }

    pub fn config(&self) -> &OutputConfig {
        &self.config
    }

    pub fn is_json(&self) -> bool {
        self.config.mode == OutputMode::Json
    }

    pub fn is_quiet(&self) -> bool {
        self.config.verbosity == Verbosity::Quiet
    }

    pub fn is_verbose(&self) -> bool {
        self.config.verbosity == Verbosity::Verbose
    }

    pub fn success(&self, message: &str) {
        if self.config.mode == OutputMode::Human && !self.is_quiet() {
            let msg = if self.config.color {
                format!("\x1b[32m✓\x1b[0m {}", message)
            } else {
                format!("[OK] {}", message)
            };
            self.println(&msg);
        }
    }

    pub fn warning(&self, message: &str) {
        if self.config.mode == OutputMode::Human {
            let msg = if self.config.color {
                format!("\x1b[33m!\x1b[0m {}", message)
            } else {
                format!("[WARN] {}", message)
            };
            self.eprintln(&msg);
        }
    }

    pub fn error(&self, message: &str) {
        if self.config.mode == OutputMode::Human {
            let msg = if self.config.color {
                format!("\x1b[31m✗\x1b[0m {}", message)
            } else {
                format!("[ERROR] {}", message)
            };
            self.eprintln(&msg);
        }
    }

    pub fn info(&self, message: &str) {
        if self.config.mode == OutputMode::Human && !self.is_quiet() {
            self.println(message);
        }
    }

    pub fn verbose(&self, message: &str) {
        if self.config.mode == OutputMode::Human && self.is_verbose() {
            let msg = if self.config.color {
                format!("\x1b[90m>\x1b[0m {}", message)
            } else {
                format!("[DEBUG] {}", message)
            };
            self.println(&msg);
        }
    }

    pub fn println(&self, message: &str) {
        let mut stdout = self.stdout.lock();
        let _ = writeln!(stdout, "{}", message);
        let _ = stdout.flush();
    }

    pub fn eprintln(&self, message: &str) {
        let mut stderr = self.stderr.lock();
        let _ = writeln!(stderr, "{}", message);
        let _ = stderr.flush();
    }

    pub fn print_json<T: Serialize>(&self, value: &T) {
        if self.config.mode == OutputMode::Json {
            let json = serde_json::to_string_pretty(value).unwrap_or_else(|_| "{}".to_string());
            self.println(&json);
        }
    }

    pub fn print_json_value(&self, value: &Value) {
        if self.config.mode == OutputMode::Json {
            let json = serde_json::to_string_pretty(value).unwrap_or_else(|_| "{}".to_string());
            self.println(&json);
        }
    }

    pub fn print_raw_json(&self, json: &str) {
        if self.config.mode == OutputMode::Json {
            self.println(json);
        }
    }
}

#[derive(Serialize)]
pub struct JsonResponse<T> {
    pub status: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data: Option<T>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

impl<T> JsonResponse<T> {
    pub fn ok(data: T) -> Self {
        Self {
            status: "ok".to_string(),
            data: Some(data),
            error: None,
        }
    }

    pub fn error(error: String) -> Self {
        Self {
            status: "error".to_string(),
            data: None,
            error: Some(error),
        }
    }
}

pub fn serialize_json_value<S>(value: &Value, serializer: S) -> Result<S::Ok, S::Error>
where
    S: Serializer,
{
    value.serialize(serializer)
}