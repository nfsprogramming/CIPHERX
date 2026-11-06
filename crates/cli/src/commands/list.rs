//! `cipherx list` (Phase 2 §12, Phase 3 §40, Phase 5 §55).
//!
//! Reads exclusively from the registry service — the CLI keeps no tool
//! database of its own. Category filtering uses the stable category IDs of
//! the frozen category model (§40). `--installed` joins the SQLite
//! installation records with registry metadata (§55).

use super::{open_registry, CmdResult, Ctx};
use crate::exit_codes::ExitCode;
use crate::output::{format_table, OutputMode};
use cipherx_registry::{ToolRegistry, UsageMode};

/// Loads installation records when the database exists.
fn installed_records() -> Result<
    std::collections::BTreeMap<String, cipherx_storage::InstalledTool>,
    cipherx_core::error::CipherxError,
> {
    let mut map = std::collections::BTreeMap::new();
    if let Some(storage) = super::install::open_storage()? {
        for record in storage.list_installed()? {
            map.insert(record.tool_id.clone(), record);
        }
    }
    Ok(map)
}

/// Runs the list command.
pub fn run(ctx: &Ctx, category: Option<&str>, installed: bool, available: bool) -> CmdResult {
    let registry = open_registry()?;
    let records = installed_records()?;
    let mut entries: Vec<_> = registry.list()?.into_iter().cloned().collect();
    entries.sort_by(|a, b| a.id.0.cmp(&b.id.0));

    if let Some(want) = category {
        let want = want.to_lowercase();
        entries.retain(|entry| entry.categories.contains(&want));
    }
    if installed {
        entries.retain(|entry| records.contains_key(&entry.id.0));
    }
    // `--available` keeps the whole catalog: everything registered is
    // installable-or-not-yet-installed.
    let _ = available;

    if ctx.output.config().mode == OutputMode::Json {
        let definitions = registry.list_definitions()?;
        let items: Vec<serde_json::Value> = definitions
            .iter()
            .filter(|definition| {
                category
                    .map(|want| definition.category == want.to_lowercase())
                    .unwrap_or(true)
            })
            .filter(|definition| !installed || records.contains_key(&definition.id.0))
            .map(|definition| {
                let record = records.get(&definition.id.0);
                serde_json::json!({
                    "id": definition.id.0,
                    "name": definition.name,
                    "description": definition.description,
                    "category": definition.category,
                    "license": definition.license.spdx.clone().unwrap_or_else(|| "unknown".to_string()),
                    "usage_mode": match definition.usage.mode {
                        UsageMode::General => "general",
                        UsageMode::Lab => "lab",
                        UsageMode::AwarenessSimulation => "awareness-simulation",
                        UsageMode::Defensive => "defensive",
                    },
                    "installed": record.is_some(),
                    "installed_version": record.and_then(|r| r.version.clone()),
                    "installed_status": record.map(|r| r.status.clone()),
                })
            })
            .collect();
        let data = serde_json::json!({
            "total": items.len(),
            "tools": items,
        });
        ctx.output.print_json(&crate::context::ok_envelope(data));
        return Ok(ExitCode::Success);
    }

    if registry.count() == 0 {
        ctx.output.println("No tools are currently registered.");
        return Ok(ExitCode::Success);
    }

    if entries.is_empty() {
        if installed {
            ctx.output.println("No installed tools.");
        } else {
            ctx.output.println("No tools match the given filters.");
        }
        return Ok(ExitCode::Success);
    }

    if installed {
        // §55: NAME / VERSION / CATEGORY / STATUS with real database state.
        ctx.output.println("CIPHERX INSTALLED TOOLS");
        ctx.output.println("");
        let rows: Vec<Vec<String>> = entries
            .iter()
            .map(|entry| {
                let record = records.get(&entry.id.0);
                vec![
                    entry.name.clone(),
                    record
                        .and_then(|r| r.version.clone())
                        .unwrap_or_else(|| "unknown".to_string()),
                    entry
                        .categories
                        .first()
                        .cloned()
                        .unwrap_or_else(|| "Unknown".to_string()),
                    record
                        .map(|r| r.status.to_uppercase())
                        .unwrap_or_else(|| "NOT INSTALLED".to_string()),
                ]
            })
            .collect();
        ctx.output
            .println(format_table(&["NAME", "VERSION", "CATEGORY", "STATUS"], &rows).trim_end());
        return Ok(ExitCode::Success);
    }

    ctx.output.println("CIPHERX TOOLS");
    ctx.output.println("");
    let rows: Vec<Vec<String>> = entries
        .iter()
        .map(|entry| {
            let status = if records.contains_key(&entry.id.0) {
                "INSTALLED"
            } else {
                "NOT INSTALLED"
            };
            vec![
                entry.name.clone(),
                entry
                    .categories
                    .first()
                    .cloned()
                    .unwrap_or_else(|| "Unknown".to_string()),
                status.to_string(),
            ]
        })
        .collect();
    ctx.output
        .println(format_table(&["NAME", "CATEGORY", "STATUS"], &rows).trim_end());
    Ok(ExitCode::Success)
}
