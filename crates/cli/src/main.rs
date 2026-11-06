//! CIPHERX CLI entry point (Phase 2).
//!
//! Thin layer: parse arguments, build the application context, dispatch to the
//! command handler, render errors, and map them to the documented exit codes.
//! All human/JSON rendering goes through the shared output abstraction; all
//! tool questions go through the service crates.

mod cli;
mod commands;
mod context;
mod exit_codes;
mod output;
mod util;

use clap::Parser;
use cli::{Cli, Commands};
use context::{CommandContext, ConfigOrigin};
use exit_codes::ExitCode;
use output::{OutputConfig, OutputMode, Verbosity};
use tracing_subscriber::FmtSubscriber;

use cipherx_core::config::Config;
use cipherx_core::error::CipherxError;
use cipherx_core::paths;

fn init_tracing(verbosity: Verbosity) {
    let level = match verbosity {
        Verbosity::Quiet => tracing_subscriber::filter::LevelFilter::OFF,
        Verbosity::Normal => tracing_subscriber::filter::LevelFilter::INFO,
        Verbosity::Verbose => tracing_subscriber::filter::LevelFilter::DEBUG,
    };
    let subscriber = FmtSubscriber::builder()
        .with_max_level(level)
        .with_writer(std::io::stderr)
        .finish();
    let _ = tracing::subscriber::set_global_default(subscriber);
}

/// Resolves the configuration source path: `--config` > `CIPHERX_CONFIG` >
/// default location.
fn resolve_config_path(
    override_path: Option<&std::path::Path>,
) -> Result<std::path::PathBuf, CipherxError> {
    if let Some(path) = override_path {
        return Ok(path.to_path_buf());
    }
    paths::config_path()
}

/// Emits a configuration failure before the full context exists.
fn fail_early(no_color: bool, json: bool, error: &CipherxError) -> ! {
    let output_config = OutputConfig {
        mode: if json {
            OutputMode::Json
        } else {
            OutputMode::Human
        },
        verbosity: Verbosity::Normal,
        color: output::resolve_color(no_color, true),
    };
    let output = output::Output::new(output_config);
    if json {
        output.print_json(&context::error_envelope(error));
    } else {
        output.println(&context::render_user_facing_deduped(error));
    }
    std::process::exit(i32::from(ExitCode::from(&error.category())));
}

fn main() -> std::process::ExitCode {
    let cli = Cli::parse();

    let verbosity = if cli.quiet {
        Verbosity::Quiet
    } else if cli.verbose {
        Verbosity::Verbose
    } else {
        Verbosity::Normal
    };
    init_tracing(verbosity);

    let config_path = match resolve_config_path(cli.config.as_deref()) {
        Ok(path) => path,
        Err(error) => fail_early(cli.no_color, cli.json, &error),
    };
    let (config, origin) = match Config::load(&config_path) {
        Ok(config) => {
            let origin = if config_path.exists() {
                ConfigOrigin::File(config_path.clone())
            } else {
                ConfigOrigin::Defaults
            };
            (config, origin)
        }
        Err(error) => fail_early(cli.no_color, cli.json, &error),
    };

    // Phase 1 behaviour preserved: silently ensure the foundation layout.
    let _ = paths::init_foundation();

    let output_config = OutputConfig {
        mode: if cli.json {
            OutputMode::Json
        } else {
            OutputMode::Human
        },
        verbosity,
        color: output::resolve_color(cli.no_color, config.logging.color),
    };
    let ctx = CommandContext::new(output_config, config, origin);

    ctx.output.verbose(&format!(
        "config source: {}",
        ctx.config_origin.display_path()
    ));
    ctx.output.verbose(&format!(
        "platform: {} / architecture: {}",
        ctx.environment.os, ctx.environment.architecture
    ));

    let result = match &cli.command {
        Some(Commands::Version) => commands::version::run(&ctx),
        Some(Commands::Status) => commands::status::run(&ctx),
        Some(Commands::Doctor { tools }) => commands::doctor::run(&ctx, *tools),
        Some(Commands::Search { query }) => commands::search::run(&ctx, query),
        Some(Commands::List {
            category,
            installed,
            available,
        }) => commands::list::run(&ctx, category.as_deref(), *installed, *available),
        Some(Commands::Info { tool }) => commands::info::run(&ctx, tool),
        Some(Commands::Install { tool, dry_run, yes }) => {
            commands::install::run(&ctx, tool, *dry_run, *yes)
        }
        Some(Commands::Remove { tool, yes }) => commands::remove::run(&ctx, tool, *yes),
        Some(Commands::Update { target }) => commands::update::run(&ctx, target),
        Some(Commands::Run {
            tool,
            dry_run,
            timeout,
            args,
        }) => commands::run::run(&ctx, tool, *dry_run, timeout.as_deref(), args),
        Some(Commands::Labs) => commands::labs::run(&ctx),
        Some(Commands::Report) => commands::report::run(&ctx),
        Some(Commands::Which { tool }) => commands::which::run(&ctx, tool),
        Some(Commands::Config { action }) => commands::config::run(&ctx, action.as_ref()),
        Some(Commands::Registry { action }) => match action {
            cli::RegistryAction::Validate => commands::registry::run(&ctx),
        },
        Some(Commands::Compatibility { target, category }) => {
            commands::compatibility::run(&ctx, target, category.as_deref())
        }
        // Phase 7: launching with no subcommand opens the interactive
        // catalog. Installation and execution run inside the interface
        // through the real engine services; no CLI round-trip is needed.
        None => match cipherx_tui::start(&ctx.environment) {
            Ok(cipherx_tui::TuiAction::Quit) => Ok(ExitCode::Success),
            Err(tui_error) => {
                ctx.render_error(&CipherxError::launch(format!(
                    "interactive interface failed: {tui_error}"
                )));
                Ok(ExitCode::GeneralError)
            }
        },
    };

    match result {
        Ok(code) => std::process::ExitCode::from(code),
        Err(error) => {
            ctx.render_error(&error);
            std::process::ExitCode::from(ctx.exit_code_for(&error))
        }
    }
}
