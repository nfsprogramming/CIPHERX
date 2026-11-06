//! Stable exit-code model (Phase 2 §6).
//!
//! Every command exits with one of these codes; values are documented in
//! `docs/EXIT-CODES.md` and are part of the CLI contract.

use cipherx_core::error::ErrorCategory;

/// Process exit codes for the `cipherx` CLI.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(i32)]
pub enum ExitCode {
    /// Command completed successfully.
    Success = 0,
    /// Unspecified failure.
    GeneralError = 1,
    /// Bad arguments, unknown command, or invalid configuration key.
    InvalidArgument = 2,
    /// A requested executable is not present on the system.
    CommandNotFound = 3,
    /// A tool ID is not present in the registry.
    ToolNotFound = 4,
    /// The tool is registered but not usable in the current state.
    ToolUnavailable = 5,
    /// The tool/platform combination is not supported.
    CompatibilityError = 6,
    /// Installation could not be performed.
    InstallationError = 7,
    /// Launch could not be performed.
    LaunchError = 8,
    /// Update could not be performed.
    UpdateError = 9,
    /// Configuration is missing, malformed, or unusable.
    ConfigurationError = 10,
    /// The operation lacks required permissions.
    PermissionError = 11,
    /// A network operation failed.
    NetworkError = 12,
    /// The command was interrupted (e.g. Ctrl+C).
    Interrupted = 13,
}

impl ExitCode {
    pub fn as_i32(self) -> i32 {
        self as i32
    }
}

impl From<ExitCode> for i32 {
    fn from(code: ExitCode) -> Self {
        code.as_i32()
    }
}

impl From<ExitCode> for std::process::ExitCode {
    fn from(code: ExitCode) -> Self {
        std::process::ExitCode::from(code.as_i32() as u8)
    }
}

impl From<&ErrorCategory> for ExitCode {
    fn from(category: &ErrorCategory) -> Self {
        match category {
            ErrorCategory::Validation => ExitCode::InvalidArgument,
            ErrorCategory::ToolNotFound => ExitCode::ToolNotFound,
            ErrorCategory::Compatibility | ErrorCategory::UnsupportedPlatform => {
                ExitCode::CompatibilityError
            }
            ErrorCategory::Installation => ExitCode::InstallationError,
            ErrorCategory::Launch => ExitCode::LaunchError,
            ErrorCategory::Update => ExitCode::UpdateError,
            ErrorCategory::Configuration => ExitCode::ConfigurationError,
            ErrorCategory::Permission => ExitCode::PermissionError,
            ErrorCategory::Network => ExitCode::NetworkError,
            ErrorCategory::Registry | ErrorCategory::Dependency | ErrorCategory::Storage => {
                ExitCode::GeneralError
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_category_mapping() {
        assert_eq!(i32::from(ExitCode::from(&ErrorCategory::ToolNotFound)), 4);
        assert_eq!(i32::from(ExitCode::from(&ErrorCategory::Configuration)), 10);
        assert_eq!(i32::from(ExitCode::from(&ErrorCategory::Validation)), 2);
        assert_eq!(i32::from(ExitCode::from(&ErrorCategory::Storage)), 1);
    }

    #[test]
    fn test_code_values() {
        assert_eq!(ExitCode::Success.as_i32(), 0);
        assert_eq!(ExitCode::Interrupted.as_i32(), 13);
    }
}
