use cipherx_core::error::CipherxError;

/// Trait for report generation.
pub trait ReportGenerator: Send + Sync {
    /// Generates a report by type.
    fn generate(&self, report_type: &str) -> Result<String, CipherxError>;
}

/// Unimplemented report generator for Phase 1.
pub struct UnimplementedReportGenerator;

impl ReportGenerator for UnimplementedReportGenerator {
    fn generate(&self, _report_type: &str) -> Result<String, CipherxError> {
        Err(CipherxError::validation(
            "Report generation not implemented in this phase".to_string(),
        ))
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use super::*;

    #[test]
    fn test_unimplemented_report_generator() {
        let generator = UnimplementedReportGenerator;
        assert!(generator.generate("test").is_err());
    }
}
