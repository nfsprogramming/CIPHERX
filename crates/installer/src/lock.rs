//! Installation locks (Phase 5 §44-§45).
//!
//! A per-tool lock file prevents two CIPHERX processes from installing or
//! removing the same tool concurrently. Locks live under
//! `~/.cipherx/locks/<tool>.lock`. Stale locks (older than the staleness
//! window) are stolen so an interrupted run can never deadlock future runs.

use cipherx_core::error::CipherxError;
use std::fs::OpenOptions;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// How long a lock may sit untouched before it is considered stale (§44:
/// handle stale locks carefully, never leave permanent deadlocks).
pub const STALE_AFTER: Duration = Duration::from_secs(30 * 60);

/// An acquired per-tool lock. Released on drop.
#[derive(Debug)]
pub struct ToolLock {
    path: PathBuf,
}

impl Drop for ToolLock {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

impl ToolLock {
    /// The lock file path.
    pub fn path(&self) -> &Path {
        &self.path
    }

    fn lock_path(base: &Path, tool_id: &str) -> Result<PathBuf, CipherxError> {
        // Defensive re-validation: lock names come from validated tool IDs,
        // but this function refuses anything that could traverse (§59).
        if tool_id.is_empty()
            || !tool_id.chars().all(|c| {
                c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '.' | '-' | '_')
            })
            || tool_id.starts_with('.')
        {
            return Err(CipherxError::installation(format!(
                "refusing to build a lock path from unsafe tool id '{tool_id}'"
            )));
        }
        let dir = base.join("locks");
        std::fs::create_dir_all(&dir).map_err(|e| {
            CipherxError::storage_with_source("Failed to create locks directory", e)
        })?;
        Ok(dir.join(format!("{tool_id}.lock")))
    }

    fn modified_age(path: &Path) -> Option<Duration> {
        let modified = std::fs::metadata(path).ok()?.modified().ok()?;
        let now = SystemTime::now();
        now.duration_since(modified).ok()
    }

    fn try_create(path: &Path) -> Result<std::fs::File, CipherxError> {
        OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)
            .map_err(|_e| {
                CipherxError::installation(format!(
                    "another CIPHERX operation on '{}' appears to be in progress (lock file {} exists); \
                     if no other process is running, remove the stale lock",
                    path.file_name()
                        .map(|n| n.to_string_lossy().to_string())
                        .unwrap_or_default(),
                    path.display()
                ))
            })
    }

    /// Acquires the lock for `tool_id`, stealing it when demonstrably stale.
    pub fn acquire(base: &Path, tool_id: &str) -> Result<ToolLock, CipherxError> {
        let path = Self::lock_path(base, tool_id)?;

        match Self::try_create(&path) {
            Ok(file) => {
                Self::write_info(&file);
                Ok(ToolLock { path })
            }
            Err(_) => {
                // Lock exists: steal only if clearly stale (§44).
                let stale = Self::modified_age(&path)
                    .map(|age| age >= STALE_AFTER)
                    .unwrap_or(false);
                if stale {
                    std::fs::remove_file(&path).map_err(|e| {
                        CipherxError::storage_with_source("Failed to remove stale lock", e)
                    })?;
                    let file = Self::try_create(&path)?;
                    Self::write_info(&file);
                    Ok(ToolLock { path })
                } else {
                    Err(CipherxError::installation(
                        "another CIPHERX operation is in progress for this tool",
                    ))
                }
            }
        }
    }

    fn write_info(mut file: &std::fs::File) {
        use std::io::Write;
        let seconds = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let _ = writeln!(file, "pid={} acquired={seconds}", std::process::id());
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use super::*;

    #[test]
    fn lock_is_exclusive_and_released_on_drop() {
        let dir = tempfile::tempdir().unwrap();
        let lock = ToolLock::acquire(dir.path(), "nmap").unwrap();
        assert!(lock.path().exists());
        // Second acquire while held must fail.
        assert!(ToolLock::acquire(dir.path(), "nmap").is_err());
        drop(lock);
        assert!(!dir.path().join("locks").join("nmap.lock").exists());
        // And can be re-acquired after release.
        assert!(ToolLock::acquire(dir.path(), "nmap").is_ok());
    }

    #[test]
    fn stale_locks_are_stolen() {
        let dir = tempfile::tempdir().unwrap();
        let locks = dir.path().join("locks");
        std::fs::create_dir_all(&locks).unwrap();
        let path = locks.join("jadx.lock");
        std::fs::write(&path, b"pid=1 acquired=0").unwrap();

        // Backdate the lock beyond the staleness window.
        let old = SystemTime::now() - STALE_AFTER - Duration::from_secs(60);
        let file = std::fs::File::options().write(true).open(&path).unwrap();
        file.set_modified(old).unwrap();
        drop(file);

        let lock = ToolLock::acquire(dir.path(), "jadx").unwrap();
        assert!(lock.path().exists());
    }

    #[test]
    fn fresh_locks_are_not_stolen() {
        let dir = tempfile::tempdir().unwrap();
        let locks = dir.path().join("locks");
        std::fs::create_dir_all(&locks).unwrap();
        std::fs::write(locks.join("yara.lock"), b"pid=1").unwrap();
        assert!(ToolLock::acquire(dir.path(), "yara").is_err());
    }

    #[test]
    fn unsafe_tool_ids_are_rejected_for_lock_paths() {
        let dir = tempfile::tempdir().unwrap();
        assert!(ToolLock::acquire(dir.path(), "../evil").is_err());
        assert!(ToolLock::acquire(dir.path(), ".hidden").is_err());
        assert!(ToolLock::acquire(dir.path(), "").is_err());
    }
}
