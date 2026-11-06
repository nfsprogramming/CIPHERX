use std::error::Error as StdError;
use thiserror::Error;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorCategory {
    Configuration,
    Registry,
    ToolNotFound,
    Dependency,
    Compatibility,
    Installation,
    Launch,
    Update,
    Storage,
    Network,
    Permission,
    UnsupportedPlatform,
    Validation,
}

impl ErrorCategory {
    pub fn as_str(&self) -> &'static str {
        match self {
            ErrorCategory::Configuration => "CONFIGURATION_ERROR",
            ErrorCategory::Registry => "REGISTRY_ERROR",
            ErrorCategory::ToolNotFound => "TOOL_NOT_FOUND",
            ErrorCategory::Dependency => "DEPENDENCY_ERROR",
            ErrorCategory::Compatibility => "COMPATIBILITY_ERROR",
            ErrorCategory::Installation => "INSTALLATION_ERROR",
            ErrorCategory::Launch => "LAUNCH_ERROR",
            ErrorCategory::Update => "UPDATE_ERROR",
            ErrorCategory::Storage => "STORAGE_ERROR",
            ErrorCategory::Network => "NETWORK_ERROR",
            ErrorCategory::Permission => "PERMISSION_ERROR",
            ErrorCategory::UnsupportedPlatform => "UNSUPPORTED_PLATFORM",
            ErrorCategory::Validation => "VALIDATION_ERROR",
        }
    }
}

#[derive(Error, Debug)]
pub enum CipherxError {
    #[error("Configuration Error: {message}")]
    ConfigurationError {
        message: String,
        #[source]
        source: Option<Box<dyn StdError + Send + Sync>>,
    },

    #[error("Registry Error: {message}")]
    RegistryError {
        message: String,
        #[source]
        source: Option<Box<dyn StdError + Send + Sync>>,
    },

    #[error("Tool '{tool_id}' is not registered.\n\nTry:\n    cipherx search {tool_id}")]
    ToolNotFound { tool_id: String },

    #[error("Dependency Error: {message}")]
    DependencyError {
        message: String,
        #[source]
        source: Option<Box<dyn StdError + Send + Sync>>,
    },

    #[error("Compatibility Error: {message}")]
    CompatibilityError {
        message: String,
        #[source]
        source: Option<Box<dyn StdError + Send + Sync>>,
    },

    #[error("Installation Error: {message}")]
    InstallationError {
        message: String,
        #[source]
        source: Option<Box<dyn StdError + Send + Sync>>,
    },

    #[error("Launch Error: {message}")]
    LaunchError {
        message: String,
        #[source]
        source: Option<Box<dyn StdError + Send + Sync>>,
    },

    #[error("Update Error: {message}")]
    UpdateError {
        message: String,
        #[source]
        source: Option<Box<dyn StdError + Send + Sync>>,
    },

    #[error("Storage Error: {message}")]
    StorageError {
        message: String,
        #[source]
        source: Option<Box<dyn StdError + Send + Sync>>,
    },

    #[error("Network Error: {message}")]
    NetworkError {
        message: String,
        #[source]
        source: Option<Box<dyn StdError + Send + Sync>>,
    },

    #[error("Permission Error: {message}")]
    PermissionError {
        message: String,
        #[source]
        source: Option<Box<dyn StdError + Send + Sync>>,
    },

    #[error("Unsupported Platform: {message}")]
    UnsupportedPlatform {
        message: String,
        #[source]
        source: Option<Box<dyn StdError + Send + Sync>>,
    },

    #[error("Validation Error: {message}")]
    ValidationError {
        message: String,
        #[source]
        source: Option<Box<dyn StdError + Send + Sync>>,
    },
}

impl CipherxError {
    pub fn category(&self) -> ErrorCategory {
        match self {
            CipherxError::ConfigurationError { .. } => ErrorCategory::Configuration,
            CipherxError::RegistryError { .. } => ErrorCategory::Registry,
            CipherxError::ToolNotFound { .. } => ErrorCategory::ToolNotFound,
            CipherxError::DependencyError { .. } => ErrorCategory::Dependency,
            CipherxError::CompatibilityError { .. } => ErrorCategory::Compatibility,
            CipherxError::InstallationError { .. } => ErrorCategory::Installation,
            CipherxError::LaunchError { .. } => ErrorCategory::Launch,
            CipherxError::UpdateError { .. } => ErrorCategory::Update,
            CipherxError::StorageError { .. } => ErrorCategory::Storage,
            CipherxError::NetworkError { .. } => ErrorCategory::Network,
            CipherxError::PermissionError { .. } => ErrorCategory::Permission,
            CipherxError::UnsupportedPlatform { .. } => ErrorCategory::UnsupportedPlatform,
            CipherxError::ValidationError { .. } => ErrorCategory::Validation,
        }
    }

    pub fn machine_category(&self) -> &'static str {
        self.category().as_str()
    }

    pub fn remediation(&self) -> Option<String> {
        match self {
            CipherxError::ToolNotFound { tool_id } => {
                Some(format!("Try:\n    cipherx search {tool_id}"))
            }
            CipherxError::ConfigurationError { message, .. } if message.contains("malformed") => {
                Some("Check your config.toml for syntax errors.".to_string())
            }
            CipherxError::PermissionError { .. } => {
                Some("Check file permissions or run with appropriate privileges.".to_string())
            }
            CipherxError::UnsupportedPlatform { .. } => {
                Some("This operation is not supported on the current platform.".to_string())
            }
            _ => None,
        }
    }
}

pub fn render_user_facing(err: &CipherxError) -> String {
    let category = err.machine_category();
    let message = err.to_string();
    let remediation = err.remediation();

    let mut out = format!("ERROR [{}]\n\n{}", category, message);
    if let Some(rem) = remediation {
        out.push_str("\n\n");
        out.push_str(&rem);
    }
    out
}

impl CipherxError {
    pub fn config(msg: impl Into<String>) -> Self {
        Self::ConfigurationError {
            message: msg.into(),
            source: None,
        }
    }

    pub fn config_with_source(
        msg: impl Into<String>,
        source: impl StdError + Send + Sync + 'static,
    ) -> Self {
        Self::ConfigurationError {
            message: msg.into(),
            source: Some(Box::new(source)),
        }
    }

    pub fn registry(msg: impl Into<String>) -> Self {
        Self::RegistryError {
            message: msg.into(),
            source: None,
        }
    }

    pub fn registry_with_source(
        msg: impl Into<String>,
        source: impl StdError + Send + Sync + 'static,
    ) -> Self {
        Self::RegistryError {
            message: msg.into(),
            source: Some(Box::new(source)),
        }
    }

    pub fn tool_not_found(tool_id: impl Into<String>) -> Self {
        Self::ToolNotFound {
            tool_id: tool_id.into(),
        }
    }

    pub fn dependency(msg: impl Into<String>) -> Self {
        Self::DependencyError {
            message: msg.into(),
            source: None,
        }
    }

    pub fn compatibility(msg: impl Into<String>) -> Self {
        Self::CompatibilityError {
            message: msg.into(),
            source: None,
        }
    }

    pub fn installation(msg: impl Into<String>) -> Self {
        Self::InstallationError {
            message: msg.into(),
            source: None,
        }
    }

    pub fn launch(msg: impl Into<String>) -> Self {
        Self::LaunchError {
            message: msg.into(),
            source: None,
        }
    }

    pub fn launch_with_source(
        msg: impl Into<String>,
        source: impl StdError + Send + Sync + 'static,
    ) -> Self {
        Self::LaunchError {
            message: msg.into(),
            source: Some(Box::new(source)),
        }
    }

    pub fn update(msg: impl Into<String>) -> Self {
        Self::UpdateError {
            message: msg.into(),
            source: None,
        }
    }

    pub fn storage(msg: impl Into<String>) -> Self {
        Self::StorageError {
            message: msg.into(),
            source: None,
        }
    }

    pub fn storage_with_source(
        msg: impl Into<String>,
        source: impl StdError + Send + Sync + 'static,
    ) -> Self {
        Self::StorageError {
            message: msg.into(),
            source: Some(Box::new(source)),
        }
    }

    pub fn network(msg: impl Into<String>) -> Self {
        Self::NetworkError {
            message: msg.into(),
            source: None,
        }
    }

    pub fn permission(msg: impl Into<String>) -> Self {
        Self::PermissionError {
            message: msg.into(),
            source: None,
        }
    }

    pub fn unsupported_platform(msg: impl Into<String>) -> Self {
        Self::UnsupportedPlatform {
            message: msg.into(),
            source: None,
        }
    }

    pub fn validation(msg: impl Into<String>) -> Self {
        Self::ValidationError {
            message: msg.into(),
            source: None,
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    #[test]
    fn test_error_categories() {
        let err = CipherxError::config("test");
        assert_eq!(err.category(), ErrorCategory::Configuration);
        assert_eq!(err.machine_category(), "CONFIGURATION_ERROR");

        let err = CipherxError::tool_not_found("nmap");
        assert_eq!(err.category(), ErrorCategory::ToolNotFound);
        assert_eq!(err.machine_category(), "TOOL_NOT_FOUND");

        let err = CipherxError::storage("disk full");
        assert_eq!(err.category(), ErrorCategory::Storage);
    }

    #[test]
    fn test_tool_not_found_remediation() {
        let err = CipherxError::tool_not_found("nmap");
        let rem = err.remediation().unwrap();
        assert!(rem.contains("cipherx search nmap"));
    }

    #[test]
    fn test_render_user_facing() {
        let err = CipherxError::tool_not_found("nmap");
        let rendered = render_user_facing(&err);
        assert!(rendered.starts_with("ERROR [TOOL_NOT_FOUND]"));
        assert!(rendered.contains("Tool 'nmap' is not registered"));
        assert!(rendered.contains("cipherx search nmap"));
    }

    #[test]
    fn test_error_constructors() {
        let _ = CipherxError::config("msg");
        let _ = CipherxError::registry("msg");
        let _ = CipherxError::tool_not_found("tool");
        let _ = CipherxError::dependency("msg");
        let _ = CipherxError::compatibility("msg");
        let _ = CipherxError::installation("msg");
        let _ = CipherxError::launch("msg");
        let _ = CipherxError::update("msg");
        let _ = CipherxError::storage("msg");
        let _ = CipherxError::network("msg");
        let _ = CipherxError::permission("msg");
        let _ = CipherxError::unsupported_platform("msg");
        let _ = CipherxError::validation("msg");
    }
}
