use cipherx_core::error::CipherxError;

/// Trait for AI assistant operations.
pub trait AiAssistant: Send + Sync {
    /// Queries the AI assistant.
    fn query(&self, prompt: &str) -> Result<String, CipherxError>;
}

/// Unimplemented AI assistant for Phase 1.
pub struct UnimplementedAiAssistant;

impl AiAssistant for UnimplementedAiAssistant {
    fn query(&self, _prompt: &str) -> Result<String, CipherxError> {
        Err(CipherxError::validation(
            "AI assistant not implemented in this phase".to_string(),
        ))
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use super::*;

    #[test]
    fn test_unimplemented_ai() {
        let ai = UnimplementedAiAssistant;
        assert!(ai.query("test").is_err());
    }
}
