//! `cipherx search` (Phase 2 §13, Phase 3 §41).
//!
//! Deterministic ranked search over the local registry (exact ID, exact name,
//! alias, category, tag, description). No network access happens here;
//! upstream discovery belongs to the later registry/update system.

use super::{open_registry, CmdResult, Ctx};
use crate::exit_codes::ExitCode;
use crate::output::OutputMode;
use cipherx_registry::ToolRegistry;

/// Runs the search command.
pub fn run(ctx: &Ctx, query: &str) -> CmdResult {
    let registry = open_registry()?;
    let hits = registry.search(query)?;

    if ctx.output.config().mode == OutputMode::Json {
        let items: Vec<serde_json::Value> = hits
            .iter()
            .map(|hit| {
                let definition = hit.definition;
                serde_json::json!({
                    "match": hit.tier.as_str(),
                    "id": definition.id.0,
                    "name": definition.name,
                    "description": definition.description,
                    "category": definition.category,
                })
            })
            .collect();
        let data = serde_json::json!({
            "query": query,
            "results": items,
        });
        ctx.output.print_json(&crate::context::ok_envelope(data));
        return Ok(ExitCode::Success);
    }

    if hits.is_empty() {
        ctx.output.println("No tools found.");
        return Ok(ExitCode::Success);
    }

    ctx.output.println("SEARCH RESULTS");
    ctx.output.println("");
    for (index, hit) in hits.iter().enumerate() {
        let definition = hit.definition;
        if index > 0 {
            ctx.output.println("");
        }
        ctx.output.println(&definition.name);
        ctx.output
            .println(&format!("Category: {}", definition.category));
        ctx.output.println(&format!("Match: {}", hit.tier.as_str()));
    }
    Ok(ExitCode::Success)
}
