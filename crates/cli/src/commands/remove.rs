//! `cipherx remove` (Phase 2 §16, Phase 5 §28, §48).
//!
//! Removal is not implemented in this phase — but the command is truthful
//! about installed state: it consults the SQLite installation record and
//! refuses to touch package-manager-owned files (§28: removal must go through
//! the package manager; CIPHERX never deletes foreign files).

use super::{open_registry, CmdResult, Ctx};
use crate::exit_codes::ExitCode;
use crate::util::validate_tool_id;
use cipherx_registry::ToolRegistry;

/// Runs the remove command.
pub fn run(ctx: &Ctx, tool: &str, _yes: bool) -> CmdResult {
    let id = validate_tool_id(tool)?;
    let registry = open_registry()?;
    let entry = registry.get(&id)?.clone();

    // Real installed state from storage (Phase 5 §33).
    let installed = super::install::open_storage()?
        .and_then(|storage| storage.get_installed(&entry.id.0).ok())
        .flatten();

    let Some(record) = installed else {
        ctx.output.warning(&format!(
            "Tool '{}' is not installed; nothing to remove.",
            entry.id
        ));
        return Ok(ExitCode::Success);
    };

    // §28: package-manager-owned files are removed by the package manager;
    // the removal engine arrives in a later phase and must respect ownership.
    Err(cipherx_core::error::CipherxError::installation(format!(
        "INSTALLATION_METHOD_NOT_IMPLEMENTED: '{}' was installed via '{}' and is owned by the \
         package manager; removal must go through the package manager. \
         The removal engine is not implemented in this phase.",
        entry.id, record.method
    )))
}
