//! TUI application services (Phase 7 §54, §95).
//!
//! Clean separation between UI and engines: screens never touch `pkg`,
//! `Command::new`, or registry parsing — every question goes through these
//! services, which adapt the Phase 3/4/5/6 crates into UI-facing models.
//!
//! All state shown in the UI comes from the real registry, the real SQLite
//! database, and the real engines. Nothing is mocked or hard-coded (§91–§93).

use cipherx_compatibility::{
    CompatibilityEngine, CompatibilityResult, CompatibilityStatus, EnvironmentSnapshot,
};
use cipherx_core::env::EnvironmentProvider;
use cipherx_core::error::CipherxError;
use cipherx_core::{env::Environment, paths};
use cipherx_launcher::{engine::LauncherEngine, ExecutionResult, StopFlag};
use cipherx_registry::{
    InMemoryRegistry, InstallMethod, RootRequirement, SourceType, ToolDefinition, ToolEntry,
    ToolId, ToolRegistry,
};
use cipherx_storage::{ExecutionHistoryRow, InstalledTool, SqliteStorage};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

/// Maximum entries kept in the recent-tools list (Phase 7 §40).
const RECENT_TOOLS_MAX: usize = 10;

/// Error type for UI operations.
#[derive(Debug)]
pub struct UiError(pub String);

impl std::fmt::Display for UiError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl std::error::Error for UiError {}

impl From<CipherxError> for UiError {
    fn from(error: CipherxError) -> Self {
        UiError(error.to_string())
    }
}

/// Environment provider handing the already-detected environment to the
/// launcher engine (no re-detection).
#[derive(Debug, Clone)]
struct FixedEnvironment(Environment);

impl EnvironmentProvider for FixedEnvironment {
    fn environment(&self) -> Environment {
        self.0.clone()
    }
}

/// Aggregate of everything the UI needs from the backend crates.
pub struct AppServices {
    pub env: Environment,
    /// Detected once at startup; compatibility evaluation is a pure function
    /// of (snapshot, definition) — never re-run per keystroke (§8, §64).
    pub snapshot: EnvironmentSnapshot,
    pub registry: InMemoryRegistry,
    pub launcher: LauncherEngine,
    pub settings: SettingsStore,
    db_path: PathBuf,
}

impl AppServices {
    pub fn new(env: Environment) -> Result<Self, UiError> {
        let mut registry = InMemoryRegistry::new();
        registry.load().map_err(UiError::from)?;

        let snapshot = EnvironmentSnapshot::detect();
        let db_path = paths::database_path()?;
        let storage = SqliteStorage::open(&db_path).map_err(UiError::from)?;
        let launcher = LauncherEngine::new(storage, Box::new(FixedEnvironment(env.clone())));
        let settings = SettingsStore::new(db_path.clone());

        Ok(Self {
            env,
            snapshot,
            registry,
            launcher,
            settings,
            db_path,
        })
    }

    /// Runs a closure with a fresh storage connection.
    ///
    /// Background threads (installation, execution) hold their own
    /// connections, so short-lived connections here keep the UI from
    /// blocking on them (SQLite handles concurrent readers).
    pub fn with_storage<T>(
        &self,
        f: impl FnOnce(&SqliteStorage) -> Result<T, CipherxError>,
    ) -> Result<T, UiError> {
        let storage = SqliteStorage::open(&self.db_path).map_err(UiError::from)?;
        f(&storage).map_err(UiError::from)
    }

    /// Registry display version (Phase 7 §51 — real metadata only).
    pub fn registry_version(&self) -> &str {
        self.registry.registry_version()
    }

    /// Categories with real, computed tool counts (§47).
    pub fn category_summaries(&self) -> Vec<CategorySummary> {
        let counts = self.category_counts();
        self.registry
            .categories()
            .iter()
            .map(|category| CategorySummary {
                id: category.id.clone(),
                name: category.name.clone(),
                description: category.description.clone(),
                tool_count: counts.get(&category.id).copied().unwrap_or(0),
            })
            .collect()
    }

    fn category_counts(&self) -> BTreeMap<String, usize> {
        let mut counts: BTreeMap<String, usize> = BTreeMap::new();
        if let Ok(entries) = self.registry.list() {
            for entry in entries {
                for category in &entry.categories {
                    *counts.entry(category.clone()).or_default() += 1;
                }
            }
        }
        counts
    }

    /// All tool cards with real status, optionally filtered by category ID.
    pub fn tool_cards(&self, category: Option<&str>) -> Result<Vec<ToolCard>, UiError> {
        let records: BTreeMap<String, InstalledTool> = self.with_storage(|storage| {
            storage.list_installed().map(|rows| {
                rows.into_iter()
                    .map(|row| (row.tool_id.clone(), row))
                    .collect()
            })
        })?;

        let mut cards = Vec::new();
        for entry in self.registry.list().map_err(UiError::from)? {
            if let Some(wanted) = category {
                if !entry.categories.iter().any(|id| id == wanted) {
                    continue;
                }
            }
            cards.push(self.tool_card(entry, records.get(entry.id.as_str())));
        }
        Ok(cards)
    }

    /// Only tools with a recorded installation (§34) — including corrupted
    /// ones so problems are visible, never hidden.
    pub fn installed_cards(&self) -> Result<Vec<ToolCard>, UiError> {
        let records = self.with_storage(|storage| storage.list_installed())?;
        let mut cards = Vec::new();
        for record in &records {
            match ToolId::from_validated(&record.tool_id) {
                Ok(tool_id) => {
                    if let Ok(entry) = self.registry.get(&tool_id) {
                        cards.push(self.tool_card(entry, Some(record)));
                    }
                }
                Err(_) => continue,
            }
        }
        Ok(cards)
    }

    /// Builds one card from real registry + storage state (§12, §13).
    pub fn tool_card(&self, entry: &ToolEntry, record: Option<&InstalledTool>) -> ToolCard {
        ToolCard {
            id: entry.id.to_string(),
            name: entry.name.clone(),
            description: entry.description.clone(),
            category: entry.categories.join(", "),
            license: entry.license.clone(),
            status: self.card_status(entry, record),
        }
    }

    /// Maps real registry + installation + compatibility state onto the
    /// documented status set (Phase 7 §13). Never guesses (§91–§93).
    pub fn card_status(&self, entry: &ToolEntry, record: Option<&InstalledTool>) -> ToolCardStatus {
        if let Some(record) = record {
            return self.installation_status(record);
        }
        let definition = match self.registry.get_definition(&entry.id) {
            Ok(definition) => definition,
            Err(_) => return ToolCardStatus::Available,
        };
        let compat = CompatibilityEngine.evaluate(&self.snapshot, definition);
        compat_status(&compat)
    }

    /// Maps an installation record onto the UI status set (§34: never trust
    /// stale database state — the binary must still exist).
    fn installation_status(&self, record: &InstalledTool) -> ToolCardStatus {
        installation_status_with(record, self.snapshot.termux.prefix.as_deref())
    }

    /// Full detail view for one tool (§14, §15) — compatibility is evaluated
    /// once per open, never continuously (§8).
    pub fn tool_details(&self, tool_id: &ToolId) -> Result<ToolDetailsView, UiError> {
        let entry = self.registry.get(tool_id).map_err(UiError::from)?.clone();
        let definition = self
            .registry
            .get_definition(tool_id)
            .map_err(UiError::from)?
            .clone();

        let record = self.with_storage(|storage| storage.get_installed(tool_id.as_str()))?;
        let compat = CompatibilityEngine.evaluate(&self.snapshot, &definition);
        let status = match &record {
            Some(record) => self.installation_status(record),
            None => compat_status(&compat),
        };

        let verification = record
            .as_ref()
            .map(|_| status.verification_label().to_string());

        Ok(ToolDetailsView {
            id: entry.id.to_string(),
            name: entry.name.clone(),
            description: entry.description.clone(),
            categories: entry.categories.join(", "),
            registry_version: entry.version.clone(),
            license: match definition.license.spdx.as_deref() {
                Some(spdx) => spdx.to_string(),
                // §76: never guess a missing license.
                None => "Not specified".to_string(),
            },
            source: source_label(&definition),
            homepage: definition.source.homepage.clone(),
            documentation: definition.source.documentation.clone(),
            requirements: requirements(&definition),
            dependencies: definition.dependencies.runtime.clone(),
            install_method: install_method_label(definition.installation.method),
            status,
            compatibility_reasons: compat
                .reasons
                .iter()
                .map(|reason| reason.message.clone())
                .collect(),
            root_required: matches!(compat.status, CompatibilityStatus::RootRequired)
                || matches!(definition.requirements.root, RootRequirement::Yes),
            hardware: definition.requirements.hardware.clone(),
            verification,
        })
    }

    /// Home dashboard metrics — every number computed from real state (§6, §91).
    pub fn dashboard(&self) -> Result<Dashboard, UiError> {
        let registered = self.registry.count();
        let records = self.with_storage(|storage| storage.list_installed())?;

        let mut verified = 0usize;
        let mut corrupted = 0usize;
        for record in &records {
            match self.installation_status(record) {
                ToolCardStatus::Verified => verified += 1,
                ToolCardStatus::Corrupted => corrupted += 1,
                _ => {}
            }
        }

        let definitions = self.registry.list_definitions().map_err(UiError::from)?;
        let owned: Vec<ToolDefinition> = definitions
            .iter()
            .map(|definition| (*definition).clone())
            .collect();
        let compatible = CompatibilityEngine
            .evaluate_all(&self.snapshot, &owned)
            .iter()
            .filter(|result| {
                matches!(
                    result.status,
                    CompatibilityStatus::Ready | CompatibilityStatus::Limited
                )
            })
            .count();

        let failed_installations = self
            .with_storage(|storage| storage.recent_installation_history(100))?
            .iter()
            .filter(|row| row.status == "failed")
            .count();

        let recent_executions = self.with_storage(|storage| storage.recent_executions(5))?;

        Ok(Dashboard {
            registered,
            compatible,
            installed: records.len(),
            verified,
            corrupted,
            failed_installations,
            recent_executions,
            recent_tools: self.settings.recent_tools(),
            registry_version: self.registry.registry_version().to_string(),
        })
    }

    /// Execution history, newest first (§37).
    pub fn history(&self, limit: usize) -> Result<Vec<ExecutionHistoryRow>, UiError> {
        self.with_storage(|storage| storage.recent_executions(limit))
    }

    /// Clears execution history only (§85) — installed tools are untouched.
    pub fn clear_history(&self) -> Result<usize, UiError> {
        self.with_storage(|storage| storage.clear_executions())
    }

    /// Clears the CIPHERX-owned cache directory (§84). Never touches
    /// installed tools, registry state, or user configuration.
    pub fn clear_cache(&self) -> Result<usize, UiError> {
        let cache_dir = paths::cache_dir().map_err(UiError::from)?;
        let mut removed = 0usize;
        if cache_dir.exists() {
            for entry in std::fs::read_dir(&cache_dir).map_err(|e| UiError(e.to_string()))? {
                let entry = entry.map_err(|e| UiError(e.to_string()))?;
                if entry
                    .file_type()
                    .map_err(|e| UiError(e.to_string()))?
                    .is_dir()
                {
                    std::fs::remove_dir_all(entry.path()).map_err(|e| UiError(e.to_string()))?;
                } else {
                    std::fs::remove_file(entry.path()).map_err(|e| UiError(e.to_string()))?;
                }
                removed += 1;
            }
        }
        Ok(removed)
    }
}

/// Maps an installation record + the managed prefix onto the UI status set.
/// A record whose executable can no longer be resolved is `Corrupted` (§34);
/// a record that never passed verification is `Failed`.
pub fn installation_status_with(record: &InstalledTool, prefix: Option<&str>) -> ToolCardStatus {
    if record.status != "verified" || record.verified_at.is_none() {
        return ToolCardStatus::Failed;
    }
    let binary_present = record
        .binary
        .as_deref()
        .filter(|binary| !binary.is_empty())
        .zip(prefix)
        .map(|(binary, prefix)| PathBuf::from(prefix).join("bin").join(binary).exists())
        .unwrap_or(false);
    if binary_present {
        ToolCardStatus::Verified
    } else {
        ToolCardStatus::Corrupted
    }
}

/// Maps a Phase 4 result onto the UI status set (§13, §18).
fn compat_status(compat: &CompatibilityResult) -> ToolCardStatus {
    match compat.status {
        CompatibilityStatus::Ready | CompatibilityStatus::Limited => ToolCardStatus::Compatible,
        CompatibilityStatus::LicenseReviewRequired => ToolCardStatus::Available,
        CompatibilityStatus::Unsupported | CompatibilityStatus::PatchRequired => {
            ToolCardStatus::Unsupported
        }
        CompatibilityStatus::RootRequired => ToolCardStatus::RootRequired,
        CompatibilityStatus::HardwareRequired => ToolCardStatus::HardwareRequired,
    }
}

fn source_label(definition: &ToolDefinition) -> String {
    // §75: present the registered source faithfully.
    match definition.source.kind {
        SourceType::TermuxPackage => "Termux package".to_string(),
        SourceType::OfficialRelease => "Official upstream release".to_string(),
        SourceType::OfficialSource => "Official upstream source".to_string(),
        SourceType::TermuxPatchedSource => "Termux-patched upstream source".to_string(),
        SourceType::SystemPackage => "System package".to_string(),
        SourceType::BundledLab => "Bundled lab component".to_string(),
        SourceType::Unsupported => "Unsupported source".to_string(),
    }
}

fn install_method_label(method: InstallMethod) -> String {
    match method {
        InstallMethod::TermuxPackage => "Termux package".to_string(),
        InstallMethod::OfficialRelease => "Official release".to_string(),
        InstallMethod::SourceBuild => "Source build".to_string(),
        InstallMethod::PatchedSource => "Patched source".to_string(),
        InstallMethod::SystemPackage => "System package".to_string(),
        InstallMethod::LabBundle => "Lab bundle".to_string(),
        InstallMethod::ManualReview => "Manual review".to_string(),
        InstallMethod::Unsupported => "Unsupported".to_string(),
    }
}

fn requirements(definition: &ToolDefinition) -> Vec<String> {
    let mut out = Vec::new();
    if definition.platform.android {
        out.push("Android".to_string());
    }
    if definition.platform.termux.is_some() {
        out.push("Termux".to_string());
    }
    for arch in &definition.platform.architecture {
        out.push(arch.as_str().to_string());
    }
    match definition.requirements.root {
        RootRequirement::No => out.push("No root required".to_string()),
        RootRequirement::Yes => out.push("Requires root".to_string()),
        RootRequirement::Conditional => {
            let condition = definition
                .requirements
                .root_condition
                .clone()
                .unwrap_or_else(|| "see documentation".to_string());
            out.push(format!("Root conditionally ({condition})"));
        }
    }
    for hardware in &definition.requirements.hardware {
        out.push(format!("Hardware: {hardware}"));
    }
    out
}

// ------------------------------------------------------------------ models --

/// Tool installation/run status (Phase 7 §13). Rendered with icon + text +
/// semantic styling — never color alone (§58).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ToolCardStatus {
    Available,
    Compatible,
    Installing,
    Installed,
    Verified,
    Incompatible,
    RootRequired,
    HardwareRequired,
    Unsupported,
    Failed,
    Corrupted,
}

impl ToolCardStatus {
    /// Human label (§13: icon + text for accessibility).
    pub fn label(&self) -> &'static str {
        match self {
            ToolCardStatus::Available => "Available",
            ToolCardStatus::Compatible => "Compatible",
            ToolCardStatus::Installing => "Installing",
            ToolCardStatus::Installed => "Installed",
            ToolCardStatus::Verified => "Verified",
            ToolCardStatus::Incompatible => "Incompatible",
            ToolCardStatus::RootRequired => "Root required",
            ToolCardStatus::HardwareRequired => "Hardware required",
            ToolCardStatus::Unsupported => "Unsupported",
            ToolCardStatus::Failed => "Failed",
            ToolCardStatus::Corrupted => "Corrupted",
        }
    }

    /// Non-color status marker (§58).
    pub fn marker(&self) -> &'static str {
        match self {
            ToolCardStatus::Available => "○",
            ToolCardStatus::Compatible => "◐",
            ToolCardStatus::Installing => "◔",
            ToolCardStatus::Installed | ToolCardStatus::Verified => "●",
            ToolCardStatus::Incompatible | ToolCardStatus::Unsupported | ToolCardStatus::Failed => {
                "✗"
            }
            ToolCardStatus::RootRequired
            | ToolCardStatus::HardwareRequired
            | ToolCardStatus::Corrupted => "⚠",
        }
    }

    /// Is the tool installed in any form?
    pub fn is_installed(&self) -> bool {
        matches!(
            self,
            ToolCardStatus::Installed
                | ToolCardStatus::Verified
                | ToolCardStatus::Corrupted
                | ToolCardStatus::Failed
        )
    }

    /// Verification verdict for detail views (§14).
    fn verification_label(&self) -> &'static str {
        match self {
            ToolCardStatus::Verified => "PASS",
            ToolCardStatus::Corrupted => "MISSING",
            _ => "—",
        }
    }

    /// Semantic style key for the theme (§62).
    pub fn tone(&self) -> Tone {
        match self {
            ToolCardStatus::Available => Tone::Muted,
            ToolCardStatus::Compatible => Tone::Accent,
            ToolCardStatus::Installing => Tone::Warning,
            ToolCardStatus::Installed | ToolCardStatus::Verified => Tone::Success,
            ToolCardStatus::Incompatible | ToolCardStatus::Unsupported | ToolCardStatus::Failed => {
                Tone::Error
            }
            ToolCardStatus::RootRequired
            | ToolCardStatus::HardwareRequired
            | ToolCardStatus::Corrupted => Tone::Warning,
        }
    }
}

/// Semantic color tokens (Phase 7 §62) — components never hard-code colors.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Muted,
    Text,
    Accent,
    Success,
    Warning,
    Error,
}

/// One list row in a catalog screen (§12).
#[derive(Debug, Clone)]
pub struct ToolCard {
    pub id: String,
    pub name: String,
    pub description: String,
    pub category: String,
    pub license: String,
    pub status: ToolCardStatus,
}

/// Full detail view (§14, §15).
#[derive(Debug, Clone)]
pub struct ToolDetailsView {
    pub id: String,
    pub name: String,
    pub description: String,
    pub categories: String,
    pub registry_version: String,
    pub license: String,
    pub source: String,
    pub homepage: Option<String>,
    pub documentation: Option<String>,
    pub requirements: Vec<String>,
    pub dependencies: Vec<String>,
    pub install_method: String,
    pub status: ToolCardStatus,
    pub compatibility_reasons: Vec<String>,
    pub root_required: bool,
    pub hardware: Vec<String>,
    pub verification: Option<String>,
}

/// One category row (§11, §47 — counts computed, never hard-coded).
#[derive(Debug, Clone)]
pub struct CategorySummary {
    pub id: String,
    pub name: String,
    pub description: String,
    pub tool_count: usize,
}

/// Home dashboard metrics (§6).
#[derive(Debug, Clone)]
pub struct Dashboard {
    pub registered: usize,
    pub compatible: usize,
    pub installed: usize,
    pub verified: usize,
    pub corrupted: usize,
    pub failed_installations: usize,
    pub recent_executions: Vec<ExecutionHistoryRow>,
    pub recent_tools: Vec<String>,
    pub registry_version: String,
}

// ---------------------------------------------------------------- settings --

/// User preferences backed by the storage `meta` table (§39: favorites are
/// local preferences; the registry is never modified).
pub struct SettingsStore {
    db_path: PathBuf,
}

impl SettingsStore {
    pub fn new(db_path: PathBuf) -> Self {
        Self { db_path }
    }

    fn with_storage<T>(
        &self,
        f: impl FnOnce(&SqliteStorage) -> Result<T, CipherxError>,
    ) -> Result<T, UiError> {
        let storage = SqliteStorage::open(&self.db_path).map_err(UiError::from)?;
        f(&storage).map_err(UiError::from)
    }

    fn get_json(&self, key: &str) -> Vec<String> {
        self.with_storage(|storage| storage.meta_get(key))
            .ok()
            .flatten()
            .and_then(|raw| serde_json::from_str(&raw).ok())
            .unwrap_or_default()
    }

    fn set_json(&self, key: &str, values: &[String]) {
        if let Ok(raw) = serde_json::to_string(values) {
            let _ = self.with_storage(|storage| storage.meta_set(key, &raw));
        }
    }

    /// Favorite tool IDs (§39).
    pub fn favorites(&self) -> Vec<String> {
        self.get_json("ui.favorites")
    }

    pub fn toggle_favorite(&self, tool_id: &str) {
        let mut favorites = self.favorites();
        if let Some(position) = favorites.iter().position(|id| id == tool_id) {
            favorites.remove(position);
        } else {
            favorites.push(tool_id.to_string());
        }
        self.set_json("ui.favorites", &favorites);
    }

    pub fn is_favorite(&self, tool_id: &str) -> bool {
        self.favorites().iter().any(|id| id == tool_id)
    }

    /// Recent tools (§40): capped, metadata-only.
    pub fn recent_tools(&self) -> Vec<String> {
        let mut recent = self.get_json("ui.recent_tools");
        recent.truncate(RECENT_TOOLS_MAX);
        recent
    }

    pub fn record_recent_tool(&self, tool_id: &str) {
        let mut recent = self.get_json("ui.recent_tools");
        recent.retain(|id| id != tool_id);
        recent.insert(0, tool_id.to_string());
        recent.truncate(RECENT_TOOLS_MAX);
        self.set_json("ui.recent_tools", &recent);
    }
}

// ------------------------------------------------------- background states --

/// Live installation progress fed by real engine events (Phase 7 §20–§22, §98).
#[derive(Debug, Clone, Default)]
pub struct InstallProgress {
    /// Real stage labels received so far (§20).
    pub stages: Vec<String>,
    pub current: String,
    /// `Some(Ok(summary))` on verified success, `Some(Err(message))` on
    /// failure — never fabricated (§21, §92).
    pub finished: Option<Result<String, String>>,
}

/// One in-flight installation running the Phase 5 engine on a background
/// thread (§19: the Install button calls the real engine).
pub struct InstallSession {
    pub tool_id: ToolId,
    pub progress: Arc<Mutex<InstallProgress>>,
}

impl InstallSession {
    /// Snapshot of the current progress for rendering.
    pub fn snapshot(&self) -> InstallProgress {
        match self.progress.lock() {
            Ok(progress) => progress.clone(),
            Err(poisoned) => poisoned.into_inner().clone(),
        }
    }

    pub fn is_finished(&self) -> bool {
        self.snapshot().finished.is_some()
    }
}

/// One in-flight execution driving the terminal screen (Phase 7 §25, §97).
///
/// Events reach the UI by polling the shared buffers (stdout/stderr chunks,
/// kept distinct per §29) and the `finished` slot (`ProcessExited` /
/// `ProcessFailed` / `ProcessInterrupted`) — the UI never parses arbitrary
/// text to determine state (§97).
pub struct TerminalSession {
    pub tool_id: ToolId,
    pub args: Vec<String>,
    pub stdout: Arc<Mutex<Vec<u8>>>,
    pub stderr: Arc<Mutex<Vec<u8>>>,
    pub stop: StopFlag,
    /// `Some(Ok(result))` when the process finished; `Some(Err(message))`
    /// when spawn failed (`LAUNCH_FAILED`, §93). Written by the background
    /// thread, polled by the UI.
    pub finished: Arc<Mutex<Option<Result<ExecutionResult, String>>>>,
}

impl TerminalSession {
    pub fn is_finished(&self) -> bool {
        match self.finished.lock() {
            Ok(slot) => slot.is_some(),
            Err(poisoned) => poisoned.into_inner().is_some(),
        }
    }

    /// Snapshot of the final outcome, once present.
    pub fn result(&self) -> Option<Result<ExecutionResult, String>> {
        match self.finished.lock() {
            Ok(slot) => slot.clone(),
            Err(poisoned) => poisoned.into_inner().clone(),
        }
    }
}
