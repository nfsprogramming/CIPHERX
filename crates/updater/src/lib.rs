use cipherx_core::error::CipherxError;
use cipherx_registry::ToolId;

/// Trait for tool update operations.
pub trait ToolUpdater: Send + Sync {
    /// Checks if an update is available for a tool.
    fn check_update(&self, tool_id: &ToolId) -> Result<bool, CipherxError>;

    /// Applies an update for a tool.
    fn apply_update(&self, tool_id: &ToolId) -> Result<(), CipherxError>;
}

/// Unimplemented updater for Phase 1.
pub struct UnimplementedUpdater;

impl ToolUpdater for UnimplementedUpdater {
    fn check_update(&self, tool_id: &ToolId) -> Result<bool, CipherxError> {
        Err(CipherxError::update(format!(
            "Update check not implemented in this phase: {}",
            tool_id
        )))
    }

    fn apply_update(&self, tool_id: &ToolId) -> Result<(), CipherxError> {
        Err(CipherxError::update(format!(
            "Update application not implemented in this phase: {}",
            tool_id
        )))
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use super::*;
    use cipherx_registry::ToolId;

    #[test]
    fn test_unimplemented_updater() {
        let updater = UnimplementedUpdater;
        let tool_id = ToolId("nmap".to_string());

        let result = updater.check_update(&tool_id);
        assert!(result.is_err());
        assert!(result
            .unwrap_err()
            .to_string()
            .contains("not implemented in this phase"));
    }
}
