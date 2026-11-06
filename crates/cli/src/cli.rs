//! Clap definitions for the CIPHERX command tree (Phase 2 §4–§5, §27–§28).

use clap::{Parser, Subcommand};
use std::path::PathBuf;

/// CIPHERX version, single-sourced from the workspace package version.
pub const CIPHERX_VERSION: &str = cipherx_core::VERSION;

/// Root CLI definition.
#[derive(Parser, Debug)]
#[command(
    name = "cipherx",
    version = CIPHERX_VERSION,
    about = "Unified Mobile Cybersecurity Workbench",
    long_about = None,
    after_help = "Exit codes: 0 success, 1 general, 2 invalid argument, 3 command not found,\n4 tool not found, 5 tool unavailable, 6 compatibility, 7 installation,\n8 launch, 9 update, 10 configuration, 11 permission, 12 network, 13 interrupted.\nSee docs/EXIT-CODES.md and docs/CLI-USAGE.md for details."
)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Option<Commands>,

    /// Emit machine-readable JSON output
    #[arg(long, global = true)]
    pub json: bool,

    /// Suppress non-essential output
    #[arg(long, global = true, conflicts_with = "verbose")]
    pub quiet: bool,

    /// Enable debug-level diagnostics
    #[arg(short, long, global = true)]
    pub verbose: bool,

    /// Disable ANSI color output
    #[arg(long, global = true)]
    pub no_color: bool,

    /// Path to the configuration file (overrides CIPHERX_CONFIG)
    #[arg(long, global = true, value_name = "PATH")]
    pub config: Option<PathBuf>,
}

/// Command tree.
#[derive(Subcommand, Debug)]
pub enum Commands {
    /// Show version information
    Version,

    /// Show current status of the CIPHERX environment
    Status,

    /// Run system diagnostics
    Doctor {
        /// Also run tool-level compatibility checks
        #[arg(long)]
        tools: bool,
    },

    /// Search the local tool registry
    Search {
        /// Search query (matches id, name, description, categories)
        query: String,
    },

    /// List registered tools
    #[command(alias = "ls")]
    List {
        /// Filter by category name
        #[arg(long, value_name = "CATEGORY")]
        category: Option<String>,

        /// Only show installed tools
        #[arg(long)]
        installed: bool,

        /// Only show tools available to install
        #[arg(long, conflicts_with = "installed")]
        available: bool,
    },

    /// Show detailed information about a tool
    Info {
        /// Tool identifier
        tool: String,
    },

    /// Install a tool
    Install {
        /// Tool identifier
        tool: String,

        /// Show what would be installed without modifying the system
        #[arg(long)]
        dry_run: bool,

        /// Proceed without asking for confirmation
        #[arg(short = 'y', long)]
        yes: bool,
    },

    /// Remove an installed tool
    #[command(alias = "rm")]
    Remove {
        /// Tool identifier
        tool: String,

        /// Proceed without asking for confirmation
        #[arg(short = 'y', long)]
        yes: bool,
    },

    /// Update a tool, or all installed tools
    Update {
        /// Tool identifier, or "all"
        target: String,
    },

    /// Run a tool with arguments
    Run {
        /// Tool identifier
        tool: String,

        /// Show what would be executed without running
        #[arg(long)]
        dry_run: bool,

        /// Terminate the tool if it runs longer than this (e.g. 90, 30s, 10m, 2h);
        /// no timeout by default
        #[arg(long, value_name = "DURATION")]
        timeout: Option<String>,

        /// Arguments passed through to the tool
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        args: Vec<String>,
    },

    /// Show registered labs
    Labs,

    /// Show generated reports
    Report,

    /// Show the path to an installed tool's executable
    Which {
        /// Tool identifier
        tool: String,
    },

    /// Show configuration
    Config {
        #[command(subcommand)]
        action: Option<ConfigAction>,
    },

    /// Registry operations
    Registry {
        #[command(subcommand)]
        action: RegistryAction,
    },

    /// Evaluate tool compatibility with this environment
    Compatibility {
        /// Tool identifier, or "all"
        target: String,

        /// Filter batch evaluation by category ID
        #[arg(long, value_name = "CATEGORY")]
        category: Option<String>,
    },
}

/// `cipherx registry` sub-actions.
#[derive(Subcommand, Debug)]
pub enum RegistryAction {
    /// Validate the canonical registry and report all issues
    Validate,
}

/// `cipherx config` sub-actions.
#[derive(Subcommand, Debug)]
pub enum ConfigAction {
    /// Print the value of a single configuration key
    Get {
        /// Dotted key, e.g. "network.timeout_secs"
        key: String,
    },
}
