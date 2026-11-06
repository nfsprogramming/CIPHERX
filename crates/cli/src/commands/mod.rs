//! Command handlers (Phase 2 §22: CLI → handler → service → infrastructure).
//!
//! Handlers receive [`CommandContext`] and return either an [`ExitCode`] or a
//! [`CipherxError`]; `main` renders errors and maps them to exit codes. No
//! business logic lives in the clap definitions.

pub mod compatibility;
pub mod config;
pub mod doctor;
pub mod info;
pub mod install;
pub mod labs;
pub mod list;
pub mod registry;
pub mod remove;
pub mod report;
pub mod run;
pub mod search;
pub mod status;
pub mod update;
pub mod version;
pub mod which;

use crate::context::CommandContext;
use crate::exit_codes::ExitCode;
use cipherx_core::error::CipherxError;
use cipherx_registry::{InMemoryRegistry, ToolRegistry};

/// Result type for command handlers.
pub type CmdResult = Result<ExitCode, CipherxError>;

/// Helper alias so handlers can borrow the context type concisely.
pub type Ctx = CommandContext;

/// Opens the shared in-memory registry and loads it.
///
/// The CLI never keeps its own tool database; every registry question goes
/// through this service (Phase 2 §12).
pub fn open_registry() -> Result<InMemoryRegistry, CipherxError> {
    let mut registry = InMemoryRegistry::new();
    registry.load()?;
    Ok(registry)
}
