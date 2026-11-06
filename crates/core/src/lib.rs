pub mod config;
pub mod env;
pub mod error;
pub mod paths;

#[cfg(test)]
pub mod tests;

/// CIPHERX version from Cargo.toml (single source of truth)
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
