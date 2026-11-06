use std::process;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExitCode {
    Success = 0,
    GeneralError = 1,
    InvalidArgument = 2,
    CommandNotFound = 3,
    ToolNotFound = 4,
    ToolUnavailable = 5,
    CompatibilityError = 6,
    InstallationError = 7,
    LaunchError = 8,
    UpdateError = 9,
    ConfigurationError = 10,
    PermissionError = 11,
    NetworkError = 12,
    Interrupted = 13,
}

impl ExitCode {
    pub fn as_i32(self) -> i32 {
        self as i32
    }

    pub fn exit(self) -> ! {
        process::exit(self.as_i32());
    }
}

impl From<ExitCode> for i32 {
    fn from(code: ExitCode) -> Self {
        code.as_i32()
    }
}

pub fn handle_result<T, E: std::error::Error>(result: Result<T, E>, ctx: &crate::context::CommandContext) -> ! {
    match result {
        Ok(_) => ExitCode::Success.exit(),
        Err(e) => {
            ctx.error(&e.to_string());
            ExitCode::GeneralError.exit();
        }
    }
}