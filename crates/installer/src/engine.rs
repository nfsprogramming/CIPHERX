//! The installation engine (Phase 5 §1, §9-§10, §16-§19, §43-§46, §49-§53).
//!
//! Pipeline: compatibility gate → license gate → dependency resolution →
//! method/strategy resolution → installation → binary verification → commit
//! to SQLite. State is recorded **only after verification passes** (§17);
//! every attempt lands in the installation history (§34).

use cipherx_compatibility::{CompatibilityResult, CompatibilityStatus, EnvironmentSnapshot};
use cipherx_core::error::CipherxError;
use cipherx_registry::{InstallMethod, ToolDefinition};
use cipherx_storage::{InstalledTool, SqliteStorage};
use std::path::{Path, PathBuf};

use crate::lock::ToolLock;
use crate::plan::{installation_id, InstallPlan, Planner};
use crate::runner::CommandRunner;
use crate::strategy::{
    method_name, InstallationStrategy, NotImplementedStrategy, TermuxPackageStrategy,
};
use crate::verify::Verifier;

/// Options for one installation run.
#[derive(Debug, Clone, Copy, Default)]
pub struct InstallOptions {
    pub dry_run: bool,
    pub assume_yes: bool,
}

/// Progress events for the CLI (§36). The engine never prints by itself.
#[derive(Debug, Clone)]
pub enum InstallEvent {
    Step {
        index: usize,
        total: usize,
        label: String,
    },
    StagePass {
        label: String,
    },
    StageFail {
        label: String,
    },
    Info {
        message: String,
    },
    /// The full installation plan, emitted before any modification (§6).
    Plan {
        plan: Box<crate::plan::InstallPlan>,
    },
}

/// A refusal produced by a gate (§9, §10, §14).
#[derive(Debug, Clone)]
pub struct InstallBlocked {
    /// Machine-readable reason code.
    pub code: &'static str,
    pub message: String,
    pub reasons: Vec<String>,
}

/// A failure produced during execution (§19).
#[derive(Debug, Clone)]
pub struct InstallFailed {
    pub code: &'static str,
    pub message: String,
}

impl From<CipherxError> for InstallError {
    fn from(error: CipherxError) -> Self {
        InstallError::Failed(InstallFailed {
            code: "INSTALLATION_ERROR",
            message: error.to_string(),
        })
    }
}

/// The result of a successful (or dry-run / already-installed) run.
#[derive(Debug, Clone, serde::Serialize)]
pub struct InstallOutcome {
    pub installation_id: String,
    pub tool_id: String,
    /// `success` | `dry-run` | `already-installed`
    pub status: &'static str,
    pub verified: bool,
    pub method: String,
    pub binary: Option<String>,
    pub binary_path: Option<String>,
    pub version: Option<String>,
    /// The plan that was (or would be) executed — inspectable (§6).
    pub plan: InstallPlan,
}

/// Failure or block result. `blocked` maps to COMPATIBILITY_ERROR (6) for
/// compatibility/license reasons and INSTALLATION_ERROR (7) for dependency
/// reasons; failures map to INSTALLATION_ERROR (7).
#[derive(Debug)]
pub enum InstallError {
    Blocked(InstallBlocked),
    Failed(InstallFailed),
}

const TOTAL_STEPS: usize = 6;

/// The installation engine (§4). `dry_run` never touches storage, locks, or
/// the package manager (§7).
pub struct InstallEngine<'a> {
    pub runner: &'a dyn CommandRunner,
    /// The CIPHERX base directory (`~/.cipherx`).
    pub base: &'a Path,
    pub registry_version: &'a str,
    /// Storage handle; required for real runs, unused in dry-run (§7).
    pub storage: Option<&'a SqliteStorage>,
    /// Injectable clock (unix seconds) for deterministic tests.
    pub clock: fn() -> i64,
}

impl<'a> InstallEngine<'a> {
    fn step(on_event: &mut dyn FnMut(InstallEvent), index: usize, label: &str) {
        on_event(InstallEvent::Step {
            index,
            total: TOTAL_STEPS,
            label: label.to_string(),
        });
    }

    fn pass(on_event: &mut dyn FnMut(InstallEvent), label: &str) {
        on_event(InstallEvent::StagePass {
            label: label.to_string(),
        });
    }

    fn fail(on_event: &mut dyn FnMut(InstallEvent), label: &str) {
        on_event(InstallEvent::StageFail {
            label: label.to_string(),
        });
    }

    /// Runs the pipeline for one tool.
    pub fn install(
        &self,
        definition: &ToolDefinition,
        compatibility: &CompatibilityResult,
        snapshot: &EnvironmentSnapshot,
        options: &InstallOptions,
        on_event: &mut dyn FnMut(InstallEvent),
    ) -> Result<InstallOutcome, InstallError> {
        let install_id = installation_id(&definition.id, (self.clock)());

        // Step 1 — compatibility gate (§9). Non-READY stops the pipeline.
        Self::step(on_event, 1, "Checking compatibility");
        if compatibility.status != CompatibilityStatus::Ready
            && compatibility.status != CompatibilityStatus::Limited
        {
            Self::fail(on_event, "Compatibility");
            return Err(InstallError::Blocked(InstallBlocked {
                code: "COMPATIBILITY_BLOCKED",
                message: format!(
                    "Installation blocked: tool compatibility is {}.",
                    compatibility.status.as_str()
                ),
                reasons: compatibility
                    .reasons
                    .iter()
                    .map(|reason| reason.message.clone())
                    .collect(),
            }));
        }
        Self::pass(on_event, "Compatibility");

        // Step 2 — license gate (§10). Never install with unresolved licensing.
        Self::step(on_event, 2, "Verifying license");
        if definition.license.spdx.is_none() {
            Self::fail(on_event, "License");
            return Err(InstallError::Blocked(InstallBlocked {
                code: "LICENSE_REVIEW_REQUIRED",
                message: "Installation blocked: licensing is unresolved and requires review."
                    .to_string(),
                reasons: vec!["License has no verified SPDX identifier.".to_string()],
            }));
        }
        Self::pass(on_event, "License");

        // Step 3 — dependency resolution (§14): check only, never install.
        Self::step(on_event, 3, "Resolving dependencies");
        let mut missing = Vec::new();
        for dependency in &definition.dependencies.runtime {
            let installed = snapshot
                .dependencies
                .get(dependency)
                .map(|info| info.installed)
                .unwrap_or(false);
            if !installed {
                missing.push(dependency.clone());
            }
        }
        for tool_dependency in &definition.dependencies.tools {
            let installed = self
                .storage
                .and_then(|storage| storage.get_installed(tool_dependency.as_str()).ok())
                .flatten()
                .is_some();
            if !installed {
                missing.push(format!("tool:{}", tool_dependency));
            }
        }
        if !missing.is_empty() {
            Self::fail(on_event, "Dependencies");
            return Err(InstallError::Blocked(InstallBlocked {
                code: "MISSING_DEPENDENCIES",
                message: format!(
                    "Installation blocked: missing dependencies ({}). Install them first; \
                     CIPHERX does not install dependencies automatically.",
                    missing.join(", ")
                ),
                reasons: missing
                    .iter()
                    .map(|dependency| format!("Missing dependency: {dependency}"))
                    .collect(),
            }));
        }
        Self::pass(on_event, "Dependencies");

        // Step 4 — resolve installation method and trusted source (§5, §12).
        Self::step(on_event, 4, "Resolving source and method");
        let plan = Planner::plan(definition, snapshot, install_id.clone()).map_err(|error| {
            Self::fail(on_event, "Source");
            InstallError::Failed(InstallFailed {
                code: "INSTALLATION_ERROR",
                message: error.to_string(),
            })
        })?;

        // The installation method must be implemented to plan for it (§5).
        // The strategy itself is instantiated at transaction time.
        if definition.installation.method != InstallMethod::TermuxPackage {
            Self::fail(on_event, "Source");
            return Err(InstallError::Failed(InstallFailed {
                code: "INSTALLATION_METHOD_NOT_IMPLEMENTED",
                message: format!(
                    "INSTALLATION_METHOD_NOT_IMPLEMENTED: '{}' installation is not implemented \
                     in this phase; refusing to pretend success",
                    method_name(definition.installation.method)
                ),
            }));
        }
        Self::pass(on_event, "Source");
        on_event(InstallEvent::Plan {
            plan: Box::new(plan.clone()),
        });

        // Dry run stops here — no locks, no storage, no package manager (§7).
        if options.dry_run {
            on_event(InstallEvent::Info {
                message: "Dry run complete. No changes were made.".to_string(),
            });
            return Ok(InstallOutcome {
                installation_id: plan.installation_id.clone(),
                tool_id: plan.tool_id.clone(),
                status: "dry-run",
                verified: false,
                method: method_name(plan.method).to_string(),
                binary: plan.binaries.first().cloned(),
                binary_path: None,
                version: None,
                plan,
            });
        }

        // Already installed? (§43) — no reinstall, no duplicate work.
        let storage = self.storage.ok_or_else(|| {
            InstallError::Failed(InstallFailed {
                code: "INSTALLATION_ERROR",
                message: "storage is required for real installations".to_string(),
            })
        })?;
        if let Ok(Some(existing)) = storage.get_installed(&definition.id.0) {
            on_event(InstallEvent::Info {
                message: format!(
                    "{} is already installed (version: {}).",
                    definition.name,
                    existing.version.as_deref().unwrap_or("unknown")
                ),
            });
            return Ok(InstallOutcome {
                installation_id: plan.installation_id.clone(),
                tool_id: plan.tool_id.clone(),
                status: "already-installed",
                verified: existing.verified_at.is_some(),
                method: existing.method.clone(),
                binary: existing.binary.clone(),
                binary_path: None,
                version: existing.version.clone(),
                plan,
            });
        }

        // Lock (§44-§45) and history (§34) for the real transaction.
        let _lock = ToolLock::acquire(self.base, &definition.id.0).map_err(|error| {
            InstallError::Failed(InstallFailed {
                code: "INSTALLATION_ERROR",
                message: error.to_string(),
            })
        })?;
        let history_row = storage
            .history_start(
                &plan.installation_id,
                &plan.tool_id,
                Some(&plan.version),
                method_name(plan.method),
                (self.clock)(),
            )
            .map_err(|error| {
                InstallError::Failed(InstallFailed {
                    code: "INSTALLATION_ERROR",
                    message: error.to_string(),
                })
            })?;

        // Resolve the strategy now — only for the real transaction: dry-run
        // never instantiates one, so an absent package manager is only an
        // error when the environment would actually be modified (§7).
        let strategy = self.resolve_strategy(snapshot, definition)?;

        // Steps 5-6 inside the transaction; any failure records history and
        // never commits state (§16-§17).
        match self.run_transaction(
            definition,
            snapshot,
            &plan,
            strategy.as_ref(),
            storage,
            history_row,
            on_event,
        ) {
            Ok(outcome) => Ok(outcome),
            Err(error) => {
                let (code, message) = match &error {
                    InstallError::Blocked(blocked) => (blocked.code, blocked.message.clone()),
                    InstallError::Failed(failed) => (failed.code, failed.message.clone()),
                };
                let _ = storage.history_finish(
                    history_row,
                    "failed",
                    (self.clock)(),
                    Some(code),
                    Some(&message),
                );
                Err(error)
            }
        }
    }

    /// Steps 5-6 with the lock and history row held.
    #[allow(clippy::too_many_arguments)]
    fn run_transaction(
        &self,
        definition: &ToolDefinition,
        snapshot: &EnvironmentSnapshot,
        plan: &InstallPlan,
        strategy: &dyn InstallationStrategy,
        storage: &SqliteStorage,
        history_row: i64,
        on_event: &mut dyn FnMut(InstallEvent),
    ) -> Result<InstallOutcome, InstallError> {
        // Step 5 — install (§11-§13).
        Self::step(on_event, 5, "Installing");
        let strategy_result = strategy.install(plan);
        if let Err(error) = strategy_result {
            Self::fail(on_event, "Installation");
            return Err(InstallError::Failed(InstallFailed {
                code: "INSTALLATION_ERROR",
                message: error.to_string(),
            }));
        }
        Self::pass(on_event, "Installation");

        // Step 6 — verify the real binary (§49-§52).
        Self::step(on_event, 6, "Verifying and recording");
        let prefix = termux_prefix(snapshot)?;
        let verifier = Verifier::new(self.runner, &prefix);
        let report = match verifier.verify(definition) {
            Ok(report) => report,
            Err(error) => {
                Self::fail(on_event, "Verification");
                // §52: never record installed=true on failed verification; the
                // package-manager-owned files are left to the package manager
                // (§46: conservative rollback — CIPHERX does not uninstall a
                // package it may not own).
                return Err(InstallError::Failed(InstallFailed {
                    code: "VERIFICATION_FAILED",
                    message: format!("Installation failed verification: {error}"),
                }));
            }
        };

        // Commit (§17, §32, §33): provenance record with verification result.
        let now = (self.clock)();
        let record = InstalledTool {
            tool_id: definition.id.0.clone(),
            version: report.version_output.clone(),
            source: Some(plan.source.clone()),
            method: method_name(plan.method).to_string(),
            binary: Some(report.binary.clone()),
            architecture: Some(snapshot.architecture.as_str().to_string()),
            installed_at: now,
            verified_at: Some(now),
            status: "verified".to_string(),
            registry_version: Some(self.registry_version.to_string()),
            checksum: None,
        };
        storage.record_installed(&record).map_err(|error| {
            Self::fail(on_event, "Verification");
            InstallError::Failed(InstallFailed {
                code: "INSTALLATION_ERROR",
                message: error.to_string(),
            })
        })?;
        storage
            .history_finish(history_row, "success", now, None, None)
            .map_err(|error| {
                InstallError::Failed(InstallFailed {
                    code: "INSTALLATION_ERROR",
                    message: error.to_string(),
                })
            })?;
        Self::pass(on_event, "Verification");

        Ok(InstallOutcome {
            installation_id: plan.installation_id.clone(),
            tool_id: plan.tool_id.clone(),
            status: "success",
            verified: true,
            method: method_name(plan.method).to_string(),
            binary: Some(report.binary.clone()),
            binary_path: Some(report.binary_path.clone()),
            version: report.version_output.clone(),
            plan: plan.clone(),
        })
    }

    /// Resolves the strategy for the declared method (§5). Only
    /// `termux-package` is implemented; everything else refuses truthfully.
    fn resolve_strategy(
        &self,
        snapshot: &EnvironmentSnapshot,
        definition: &ToolDefinition,
    ) -> Result<Box<dyn InstallationStrategy + 'a>, InstallError> {
        match definition.installation.method {
            InstallMethod::TermuxPackage => {
                if !snapshot.termux.present {
                    return Err(InstallError::Failed(InstallFailed {
                        code: "INSTALLATION_ERROR",
                        message: "Termux package manager is not available in this environment"
                            .to_string(),
                    }));
                }
                let prefix = termux_prefix(snapshot)?;
                Ok(Box::new(TermuxPackageStrategy::new(self.runner, prefix)))
            }
            other => Ok(Box::new(NotImplementedStrategy::new(other))),
        }
    }
}

/// The trusted installation prefix (§27): the Termux prefix for
/// package-managed tools. There is no default fallback — no prefix, no
/// installation.
fn termux_prefix(snapshot: &EnvironmentSnapshot) -> Result<PathBuf, CipherxError> {
    snapshot
        .termux
        .prefix
        .as_ref()
        .map(PathBuf::from)
        .ok_or_else(|| {
            CipherxError::installation("Termux prefix is not available in this environment")
        })
}

/// Disk-space gate (§38): enforced when the required size is known. Registry
/// schema v1 carries only a human hint for package-managed tools, so the gate
/// activates for future download-based methods that declare sizes.
pub fn check_disk_space(
    snapshot: &EnvironmentSnapshot,
    required_bytes: Option<u64>,
) -> Result<(), CipherxError> {
    let (Some(required), Some(storage)) = (required_bytes, snapshot.storage) else {
        return Ok(());
    };
    match storage.cipherx_home_free_bytes {
        Some(free) if free < required => Err(CipherxError::installation(format!(
            "INSTALLATION_BLOCKED: insufficient disk space (required {required} bytes, available {free} bytes)"
        ))),
        _ => Ok(()),
    }
}
