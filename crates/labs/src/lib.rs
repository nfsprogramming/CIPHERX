use cipherx_core::error::CipherxError;

/// Trait for lab management.
pub trait LabManager: Send + Sync {
    /// Lists available labs.
    fn list(&self) -> Result<Vec<String>, CipherxError>;

    /// Runs a lab by name.
    fn run(&self, name: &str) -> Result<(), CipherxError>;
}

/// Unimplemented lab manager for Phase 1.
pub struct UnimplementedLabManager;

impl LabManager for UnimplementedLabManager {
    fn list(&self) -> Result<Vec<String>, CipherxError> {
        Err(CipherxError::validation(
            "Lab management not implemented in this phase".to_string(),
        ))
    }

    fn run(&self, _name: &str) -> Result<(), CipherxError> {
        Err(CipherxError::validation(
            "Lab execution not implemented in this phase".to_string(),
        ))
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use super::*;

    #[test]
    fn test_unimplemented_lab_manager() {
        let manager = UnimplementedLabManager;
        assert!(manager.list().is_err());
        assert!(manager.run("test").is_err());
    }
}
