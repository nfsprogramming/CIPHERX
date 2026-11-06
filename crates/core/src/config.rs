use crate::error::CipherxError;
use crate::paths;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use toml;

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct Config {
    #[serde(default)]
    pub general: GeneralConfig,
    #[serde(default)]
    pub logging: LoggingConfig,
    #[serde(default)]
    pub network: NetworkConfig,
    #[serde(default)]
    pub updates: UpdatesConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct GeneralConfig {
    #[serde(default)]
    pub auto_update: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct LoggingConfig {
    #[serde(default = "default_log_level")]
    pub level: LogLevel,
    #[serde(default)]
    pub color: bool,
}

fn default_log_level() -> LogLevel {
    LogLevel::Info
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LogLevel {
    Error,
    Warn,
    Info,
    Debug,
    Trace,
}

impl Default for LoggingConfig {
    fn default() -> Self {
        Self {
            level: LogLevel::Info,
            color: true,
        }
    }
}

impl std::fmt::Display for LogLevel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            LogLevel::Error => write!(f, "error"),
            LogLevel::Warn => write!(f, "warn"),
            LogLevel::Info => write!(f, "info"),
            LogLevel::Debug => write!(f, "debug"),
            LogLevel::Trace => write!(f, "trace"),
        }
    }
}

impl From<LogLevel> for tracing::Level {
    fn from(level: LogLevel) -> Self {
        match level {
            LogLevel::Error => tracing::Level::ERROR,
            LogLevel::Warn => tracing::Level::WARN,
            LogLevel::Info => tracing::Level::INFO,
            LogLevel::Debug => tracing::Level::DEBUG,
            LogLevel::Trace => tracing::Level::TRACE,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct NetworkConfig {
    #[serde(default = "default_timeout")]
    pub timeout_secs: u64,
}

fn default_timeout() -> u64 {
    30
}

impl Default for NetworkConfig {
    fn default() -> Self {
        Self {
            timeout_secs: default_timeout(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct UpdatesConfig {
    #[serde(default)]
    pub check_on_start: bool,
    #[serde(default = "default_channel")]
    pub channel: String,
}

fn default_channel() -> String {
    "stable".to_string()
}

impl Default for UpdatesConfig {
    fn default() -> Self {
        Self {
            check_on_start: false,
            channel: default_channel(),
        }
    }
}

impl Config {
    pub fn load(path: &PathBuf) -> Result<Self, CipherxError> {
        if !path.exists() {
            return Ok(Self::default());
        }

        let content = fs::read_to_string(path).map_err(|e| {
            CipherxError::config_with_source(format!("Failed to read config file {:?}", path), e)
        })?;

        if content.trim().is_empty() {
            return Ok(Self::default());
        }

        let config: Config = toml::from_str(&content).map_err(|e| {
            CipherxError::config_with_source(
                format!("Failed to parse config file {:?}: {}", path, e),
                e,
            )
        })?;

        config.validate()?;
        Ok(config)
    }

    pub fn load_default() -> Result<Self, CipherxError> {
        let path = paths::config_path()?;
        Self::load(&path)
    }

    fn validate(&self) -> Result<(), CipherxError> {
        if self.network.timeout_secs == 0 {
            return Err(CipherxError::validation(
                "network.timeout_secs must be greater than 0".to_string(),
            ));
        }
        if self.updates.channel.is_empty() {
            return Err(CipherxError::validation(
                "updates.channel cannot be empty".to_string(),
            ));
        }
        Ok(())
    }
}

pub trait ConfigProvider: Send + Sync {
    fn load(&self) -> Result<Config, CipherxError>;
}

pub struct FileConfigProvider {
    path: PathBuf,
}

impl FileConfigProvider {
    pub fn new(path: PathBuf) -> Self {
        Self { path }
    }
}

impl ConfigProvider for FileConfigProvider {
    fn load(&self) -> Result<Config, CipherxError> {
        Config::load(&self.path)
    }
}

impl Default for FileConfigProvider {
    fn default() -> Self {
        Self {
            path: paths::config_path().unwrap_or_else(|_| PathBuf::from("~/.cipherx/config.toml")),
        }
    }
}

use std::fs;

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use super::*;
    use tempfile::tempdir;

    #[test]
    fn test_default_config() {
        let config = Config::default();
        assert_eq!(config.logging.level, LogLevel::Info);
        assert_eq!(config.network.timeout_secs, 30);
        assert_eq!(config.updates.channel, "stable");
    }

    #[test]
    fn test_config_missing_file() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("nonexistent.toml");
        let config = Config::load(&path).unwrap();
        assert_eq!(config, Config::default());
    }

    #[test]
    fn test_config_empty_file() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("empty.toml");
        fs::write(&path, b"").unwrap();
        let config = Config::load(&path).unwrap();
        assert_eq!(config, Config::default());
    }

    #[test]
    fn test_valid_config() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("config.toml");
        let content = r#"
[logging]
level = "debug"
color = true

[network]
timeout_secs = 60

[updates]
check_on_start = true
channel = "beta"
"#;
        fs::write(&path, content).unwrap();
        let config = Config::load(&path).unwrap();
        assert_eq!(config.logging.level, LogLevel::Debug);
        assert_eq!(config.network.timeout_secs, 60);
        assert!(config.updates.check_on_start);
        assert_eq!(config.updates.channel, "beta");
    }

    #[test]
    fn test_invalid_config_toml() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("bad.toml");
        fs::write(&path, b"[logging\nlevel = debug").unwrap();
        let result = Config::load(&path);
        assert!(result.is_err());
        assert!(matches!(
            result.unwrap_err(),
            CipherxError::ConfigurationError { .. }
        ));
    }

    #[test]
    fn test_invalid_timeout_zero() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("config.toml");
        fs::write(&path, b"[network]\ntimeout_secs = 0").unwrap();
        let result = Config::load(&path);
        assert!(result.is_err());
        assert!(matches!(
            result.unwrap_err(),
            CipherxError::ValidationError { .. }
        ));
    }

    #[test]
    fn test_file_config_provider() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("config.toml");
        fs::write(&path, b"[logging]\nlevel = \"trace\"").unwrap();

        let provider = FileConfigProvider::new(path);
        let config = provider.load().unwrap();
        assert_eq!(config.logging.level, LogLevel::Trace);
    }

    #[test]
    fn test_config_env_override() {
        let dir = tempdir().unwrap();
        let custom = dir.path().join("custom.toml");
        fs::write(&custom, b"[network]\ntimeout_secs = 42").unwrap();

        // Cannot safely test global env var in parallel tests, but we can test the path resolution
        // by constructing a provider with the custom path.
        let provider = FileConfigProvider::new(custom);
        let config = provider.load().unwrap();
        assert_eq!(config.network.timeout_secs, 42);
    }
}
