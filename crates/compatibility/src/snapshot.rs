//! Structured environment snapshot (Phase 4 §6-§15).
//!
//! The snapshot extends the Phase 1 environment detection (`cipherx_core::env`)
//! — it does not replace it (§4). Only fields that can actually be detected
//! are populated; unavailable values are `None`/`Unknown`, never fabricated.
//! Detection is offline, read-only, and cheap: no fragile hardware probing,
//! no privilege escalation, and a single controlled connectivity check.

use cipherx_core::env::{Environment, PackageManager};
use serde::Serialize;
use std::collections::BTreeMap;
use std::net::{SocketAddr, TcpStream};
use std::time::Duration;

/// Operating system layer (§7). Android and Termux are different layers:
/// Termux implies Android, but Android does not imply Termux.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum OsKind {
    Android,
    Linux,
    Windows,
    MacOs,
    Unknown,
}

/// CPU architecture (§7).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Arch {
    Aarch64,
    Armv7,
    X86_64,
    X86,
    #[default]
    Unknown,
}

impl Arch {
    /// Maps the raw `std::env::consts::ARCH` string.
    pub fn from_raw(raw: &str) -> Arch {
        match raw {
            "aarch64" => Arch::Aarch64,
            "arm" => Arch::Armv7,
            "x86_64" => Arch::X86_64,
            "x86" => Arch::X86,
            _ => Arch::Unknown,
        }
    }

    /// Stable string form; matches registry architecture IDs where they exist.
    pub fn as_str(self) -> &'static str {
        match self {
            Arch::Aarch64 => "aarch64",
            Arch::Armv7 => "armv7",
            Arch::X86_64 => "x86_64",
            Arch::X86 => "x86",
            Arch::Unknown => "unknown",
        }
    }
}

/// Root availability (§8). Informational only: CIPHERX never executes
/// `su`/`sudo` and never attempts privilege escalation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum RootAvailability {
    /// The current process already runs with uid 0.
    Available,
    /// The current process does not have root capabilities.
    Unavailable,
    /// Root state could not be determined.
    Unknown,
}

/// Network availability (§12): a single controlled connectivity check that
/// answers "is there basic network access", never "can we reach everything".
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum NetworkState {
    Available,
    Unavailable,
    Unknown,
}

/// Termux layer (§7).
#[derive(Debug, Clone, Serialize, Default)]
pub struct TermuxInfo {
    pub present: bool,
    /// `$TERMUX_VERSION` when the environment provides it.
    pub version: Option<String>,
    /// The Termux prefix path (e.g. `/data/data/com.termux/files/usr`).
    pub prefix: Option<String>,
}

/// CPU information (§9): architecture first, cosmetics last.
#[derive(Debug, Clone, Serialize, Default)]
pub struct CpuInfo {
    pub architecture: Arch,
    pub cores: Option<u32>,
    pub model: Option<String>,
}

/// Memory in bytes (§10). `None` means unknown — never a fake value.
#[derive(Debug, Clone, Copy, Serialize, Default)]
pub struct MemoryInfo {
    pub total_bytes: Option<u64>,
    pub available_bytes: Option<u64>,
}

/// Storage relevant to CIPHERX (§11), in bytes where detectable.
#[derive(Debug, Clone, Copy, Serialize, Default)]
pub struct StorageInfo {
    /// Free bytes on the filesystem containing the CIPHERX home directory.
    pub cipherx_home_free_bytes: Option<u64>,
}

/// Dependency state for allowlisted executables (§13).
#[derive(Debug, Clone, Serialize)]
pub struct DependencyInfo {
    pub installed: bool,
    /// Version strings are only recorded when a safe detection path exists;
    /// schema v1 declares no minimum versions, so none are probed today.
    pub version: Option<String>,
    pub path: Option<String>,
}

/// Hardware capability state (§15). Phase 4 ships the framework: known IDs are
/// categorised, and radio/USB hardware is `Unknown` until a real detector
/// exists — a package being installed never implies hardware being available.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum HardwareState {
    Available,
    Unavailable,
    Unknown,
}

/// Snapshot of the environment used for compatibility decisions and the
/// environment fingerprint (§33).
#[derive(Debug, Clone, Serialize)]
pub struct EnvironmentSnapshot {
    pub operating_system: OsKind,
    pub architecture: Arch,
    pub kernel: Option<String>,
    pub android_version: Option<String>,
    pub termux: TermuxInfo,
    pub root_available: RootAvailability,
    pub user: Option<String>,
    pub home_directory: Option<String>,
    pub path_configured: bool,
    pub cpu: CpuInfo,
    pub memory: Option<MemoryInfo>,
    pub storage: Option<StorageInfo>,
    pub network: NetworkState,
    /// Allowlisted dependency executables (§13): git, python, java, go, rust,
    /// adb, perl, node, php, ruby, pkg, apt.
    pub dependencies: BTreeMap<String, DependencyInfo>,
    /// Known hardware capabilities (§15). Only reliably detectable entries.
    pub hardware: BTreeMap<String, HardwareState>,
}

/// Timeout for the single controlled network check.
const NETWORK_CHECK_TIMEOUT: Duration = Duration::from_secs(2);

impl EnvironmentSnapshot {
    /// Detects the current environment. Expensive probes run once; callers
    /// must reuse the snapshot for batch evaluation (§45).
    pub fn detect() -> Self {
        let environment = Environment::detect();
        Self::from_environment(&environment)
    }

    /// Builds a snapshot from the Phase 1 environment model (§4: extend, do
    /// not duplicate) plus the additional Phase 4 probes.
    pub fn from_environment(environment: &Environment) -> Self {
        let termux_present = environment.termux_prefix.is_some();

        let operating_system = match (environment.os, termux_present) {
            ("android", _) => OsKind::Android,
            ("linux", true) => OsKind::Android,
            ("linux", false) => OsKind::Linux,
            ("windows", _) => OsKind::Windows,
            ("macos", _) => OsKind::MacOs,
            _ => OsKind::Unknown,
        };

        let architecture = Arch::from_raw(&environment.architecture.to_string());

        let termux = TermuxInfo {
            present: termux_present,
            version: std::env::var("TERMUX_VERSION")
                .ok()
                .filter(|v| !v.is_empty()),
            prefix: environment
                .termux_prefix
                .as_ref()
                .map(|p| p.display().to_string()),
        };

        let root_available = detect_root();
        let kernel = detect_kernel(operating_system);
        let android_version = if operating_system == OsKind::Android {
            detect_android_version()
        } else {
            None
        };

        let mut dependencies = BTreeMap::new();
        for name in dependency_allowlist() {
            dependencies.insert(name.to_string(), detect_dependency(environment, name));
        }

        let hardware = known_hardware_states();

        Self {
            operating_system,
            architecture,
            kernel,
            android_version,
            termux,
            root_available,
            user: environment.user.clone(),
            home_directory: environment.home.as_ref().map(|p| p.display().to_string()),
            path_configured: environment.path_configured,
            cpu: detect_cpu(architecture),
            memory: detect_memory(operating_system),
            storage: detect_storage(),
            network: detect_network(),
            dependencies,
            hardware,
        }
    }

    /// Compact environment summary embedded in compatibility results (§26).
    pub fn summary(&self) -> EnvironmentSummary {
        EnvironmentSummary {
            operating_system: self.operating_system,
            architecture: self.architecture,
            termux_present: self.termux.present,
            termux_version: self.termux.version.clone(),
            root_available: self.root_available,
            network: self.network,
        }
    }
}

/// Small serialisable environment description attached to every result (§29).
#[derive(Debug, Clone, Serialize)]
pub struct EnvironmentSummary {
    pub operating_system: OsKind,
    pub architecture: Arch,
    pub termux_present: bool,
    pub termux_version: Option<String>,
    pub root_available: RootAvailability,
    pub network: NetworkState,
}

fn detect_root() -> RootAvailability {
    // Informational only (§8): "am I root right now" — never "can I become
    // root". No su/sudo is ever executed.
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        match std::fs::metadata("/proc/self") {
            Ok(meta) if meta.uid() == 0 => RootAvailability::Available,
            Ok(_) => RootAvailability::Unavailable,
            Err(_) => {
                // Non-Linux unix: fall back to a libc-free conservative answer.
                if std::env::var("USER").as_deref() == Ok("root") {
                    RootAvailability::Unknown
                } else {
                    RootAvailability::Unavailable
                }
            }
        }
    }
    #[cfg(not(unix))]
    {
        // Windows has no POSIX root; administrator semantics are different
        // and are not equated with root.
        RootAvailability::Unavailable
    }
}

fn detect_kernel(os: OsKind) -> Option<String> {
    if matches!(os, OsKind::Android | OsKind::Linux) {
        std::fs::read_to_string("/proc/sys/kernel/osrelease")
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
    } else {
        None
    }
}

fn detect_android_version() -> Option<String> {
    // `getprop` is a controlled, read-only platform tool (§13 allowlist
    // spirit). Missing or malformed output means unknown.
    let output = std::process::Command::new("getprop")
        .arg("ro.build.version.release")
        .output()
        .ok()?;
    let value = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if value.is_empty() {
        None
    } else {
        Some(value)
    }
}

fn detect_cpu(architecture: Arch) -> CpuInfo {
    let cores = std::thread::available_parallelism()
        .ok()
        .map(|n| n.get() as u32);
    // Best-effort model name from /proc/cpuinfo; cosmetics only (§9).
    let model = std::fs::read_to_string("/proc/cpuinfo")
        .ok()
        .and_then(|text| {
            for line in text.lines() {
                let lower = line.to_lowercase();
                if lower.starts_with("model name") || lower.starts_with("hardware") {
                    if let Some(value) = line.split(':').nth(1) {
                        let value = value.trim();
                        if !value.is_empty() {
                            return Some(value.to_string());
                        }
                    }
                }
            }
            None
        });
    CpuInfo {
        architecture,
        cores,
        model,
    }
}

fn detect_memory(os: OsKind) -> Option<MemoryInfo> {
    if !matches!(os, OsKind::Android | OsKind::Linux) {
        return None;
    }
    let meminfo = std::fs::read_to_string("/proc/meminfo").ok()?;
    let mut memory = MemoryInfo::default();
    for line in meminfo.lines() {
        let mut parts = line.split_whitespace();
        match parts.next()? {
            "MemTotal:" => {
                memory.total_bytes = parts
                    .next()
                    .and_then(|v| v.parse::<u64>().ok())
                    .map(|kb| kb * 1024)
            }
            "MemAvailable:" => {
                memory.available_bytes = parts
                    .next()
                    .and_then(|v| v.parse::<u64>().ok())
                    .map(|kb| kb * 1024)
            }
            _ => {}
        }
    }
    if memory.total_bytes.is_none() && memory.available_bytes.is_none() {
        None
    } else {
        Some(memory)
    }
}

/// Detects free storage on the filesystem holding the CIPHERX home directory
/// (§11). Uses the platform `df` utility when present — a read-only, offline
/// filesystem check; anything else stays unknown rather than guessed.
fn detect_storage() -> Option<StorageInfo> {
    let home = cipherx_core::paths::cipherx_home().ok()?;
    let output = std::process::Command::new("df")
        .arg("-k")
        .arg(home.as_os_str())
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&output.stdout);
    // Last line, 4th column = available in 1K blocks.
    let line = text.lines().last()?;
    let columns: Vec<&str> = line.split_whitespace().collect();
    if columns.len() < 4 {
        return None;
    }
    let kb: u64 = columns[3].parse().ok()?;
    Some(StorageInfo {
        cipherx_home_free_bytes: Some(kb * 1024),
    })
}

fn detect_network() -> NetworkState {
    let address = SocketAddr::from(([1, 1, 1, 1], 80));
    match TcpStream::connect_timeout(&address, NETWORK_CHECK_TIMEOUT) {
        Ok(_) => NetworkState::Available,
        Err(_) => NetworkState::Unavailable,
    }
}

/// The controlled allowlist of dependency executables (§13). Registry
/// metadata can never add entries here; new entries require a reviewed,
/// compiled change.
pub fn dependency_allowlist() -> &'static [&'static str] {
    &[
        "git", "python", "java", "go", "rust", "adb", "perl", "node", "php", "ruby", "pkg", "apt",
    ]
}

fn detect_dependency(environment: &Environment, name: &str) -> DependencyInfo {
    let found = match name {
        "python" => environment.tools.python,
        "git" => environment.tools.git,
        "java" => environment.tools.java,
        "rust" => environment.tools.rust,
        "pkg" => matches!(environment.tools.pkg_manager, PackageManager::Pkg),
        "apt" => matches!(environment.tools.pkg_manager, PackageManager::Apt),
        // Additional allowlisted names resolved through the shared PATH lookup.
        "go" | "adb" | "perl" | "node" | "php" | "ruby" => {
            cipherx_core::paths::find_executable(name).is_ok()
        }
        _ => false,
    };
    DependencyInfo {
        installed: found,
        version: None,
        path: None,
    }
}

/// Known hardware IDs and their conservative Phase 4 states (§15). Real
/// detectors arrive with device integration; until then every entry is
/// `Unknown`, which the engine treats as *not available* — never the reverse.
pub fn known_hardware_states() -> BTreeMap<String, HardwareState> {
    const KNOWN: [&str; 9] = [
        "rtl-sdr",
        "hackrf",
        "sdr",
        "bluetooth",
        "wifi-monitor",
        "usb",
        "android-device-usb",
        "external-storage",
        "camera",
    ];
    KNOWN
        .iter()
        .map(|id| (id.to_string(), HardwareState::Unknown))
        .collect()
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use super::*;

    #[test]
    fn detection_never_panics_and_reports_current_host() {
        let snapshot = EnvironmentSnapshot::detect();
        assert_ne!(snapshot.operating_system, OsKind::Unknown);
        assert_ne!(snapshot.architecture, Arch::Unknown);
        // The dependency table always contains the full allowlist.
        for name in dependency_allowlist() {
            assert!(snapshot.dependencies.contains_key(*name), "missing {name}");
        }
        for id in known_hardware_states().keys() {
            assert!(snapshot.hardware.contains_key(id));
        }
    }

    #[test]
    fn arch_mapping_covers_spec_values() {
        assert_eq!(Arch::from_raw("aarch64"), Arch::Aarch64);
        assert_eq!(Arch::from_raw("arm"), Arch::Armv7);
        assert_eq!(Arch::from_raw("x86_64"), Arch::X86_64);
        assert_eq!(Arch::from_raw("x86"), Arch::X86);
        assert_eq!(Arch::from_raw("riscv"), Arch::Unknown);
        assert_eq!(Arch::Aarch64.as_str(), "aarch64");
    }

    #[test]
    fn summary_is_consistent_with_snapshot() {
        let snapshot = EnvironmentSnapshot::detect();
        let summary = snapshot.summary();
        assert_eq!(summary.operating_system, snapshot.operating_system);
        assert_eq!(summary.architecture, snapshot.architecture);
        assert_eq!(summary.termux_present, snapshot.termux.present);
    }
}
