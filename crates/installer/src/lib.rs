//! CIPHERX Installation Engine (Phase 5).
//!
//! The first phase allowed to modify the user's environment. The engine
//! installs the real upstream/package-provided tool through a gated pipeline:
//!
//! ```text
//! registry → compatibility gate → license gate → dependency resolution
//!          → method/strategy resolution → install → binary verification
//!          → commit to SQLite
//! ```
//!
//! Nothing is reported installed before verification passes (§17); every
//! attempt is recorded in history (§34); unimplemented methods refuse
//! truthfully (§5); there is no shell, no automatic root, and no fake output.

pub mod archive;
pub mod download;
pub mod engine;
pub mod lock;
pub mod plan;
pub mod runner;
pub mod strategy;
pub mod verify;

pub use archive::{extract_archive, validate_entry_path, ExtractionLimits};
pub use download::{download, sha256_file, validate_download_url, verify_checksum, DownloadPolicy};
pub use engine::{
    check_disk_space, InstallEngine, InstallError, InstallEvent, InstallOptions, InstallOutcome,
};
pub use lock::{ToolLock, STALE_AFTER};
pub use plan::{installation_id, validate_package_name, InstallPlan, Planner};
pub use runner::{fake_output, CommandRunner, FakeRunner, SystemRunner};
pub use strategy::{
    method_name, InstallationStrategy, NotImplementedStrategy, TermuxPackageStrategy,
};
pub use verify::{VerificationReport, Verifier};
