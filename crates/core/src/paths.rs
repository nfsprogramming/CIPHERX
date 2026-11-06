use crate::error::CipherxError;
use directories::UserDirs;
use std::fs;
use std::path::PathBuf;

pub const CIPHERX_DIR_NAME: &str = ".cipherx";
pub const LOGS_DIR_NAME: &str = "logs";
pub const CACHE_DIR_NAME: &str = "cache";
pub const CONFIG_FILE_NAME: &str = "config.toml";
pub const DATABASE_FILE_NAME: &str = "cipherx.db";

/// Returns the base CIPHERX directory (~/.cipherx or CIPHERX_HOME override).
pub fn cipherx_home() -> Result<PathBuf, CipherxError> {
    if let Ok(home) = std::env::var("CIPHERX_HOME") {
        let path = PathBuf::from(home);
        if path.is_absolute() {
            return Ok(path);
        }
    }

    let user_dirs = UserDirs::new()
        .ok_or_else(|| CipherxError::config("Could not determine home directory"))?;

    Ok(user_dirs.home_dir().join(CIPHERX_DIR_NAME))
}

/// Returns the config file path (~/.cipherx/config.toml or CIPHERX_CONFIG override).
pub fn config_path() -> Result<PathBuf, CipherxError> {
    if let Ok(config) = std::env::var("CIPHERX_CONFIG") {
        let path = PathBuf::from(config);
        if path.is_absolute() {
            return Ok(path);
        }
    }
    Ok(cipherx_home()?.join(CONFIG_FILE_NAME))
}

/// Returns the logs directory (~/.cipherx/logs).
pub fn logs_dir() -> Result<PathBuf, CipherxError> {
    Ok(cipherx_home()?.join(LOGS_DIR_NAME))
}

/// Returns the cache directory (~/.cipherx/cache).
pub fn cache_dir() -> Result<PathBuf, CipherxError> {
    Ok(cipherx_home()?.join(CACHE_DIR_NAME))
}

/// Returns the database file path (~/.cipherx/cipherx.db).
pub fn database_path() -> Result<PathBuf, CipherxError> {
    Ok(cipherx_home()?.join(DATABASE_FILE_NAME))
}

/// Initializes the foundation directories idempotently.
pub fn init_foundation() -> Result<(), CipherxError> {
    let base = cipherx_home()?;
    let dirs = vec![base.clone(), logs_dir()?, cache_dir()?];

    for dir in dirs {
        if !dir.exists() {
            fs::create_dir_all(&dir).map_err(|e| {
                CipherxError::storage_with_source(
                    format!("Failed to create directory {:?}", dir),
                    e,
                )
            })?;
        } else if !dir.is_dir() {
            return Err(CipherxError::storage(format!(
                "Path {:?} exists but is not a directory",
                dir
            )));
        }
    }
    Ok(())
}

/// Initializes foundation at a specific base path (for testing).
pub fn init_foundation_at(base: &std::path::Path) -> Result<(), CipherxError> {
    let dirs = vec![
        base.to_path_buf(),
        base.join(LOGS_DIR_NAME),
        base.join(CACHE_DIR_NAME),
    ];

    for dir in dirs {
        if !dir.exists() {
            fs::create_dir_all(&dir).map_err(|e| {
                CipherxError::storage_with_source(
                    format!("Failed to create directory {:?}", dir),
                    e,
                )
            })?;
        } else if !dir.is_dir() {
            return Err(CipherxError::storage(format!(
                "Path {:?} exists but is not a directory",
                dir
            )));
        }
    }
    Ok(())
}

/// Finds an executable in the system PATH.
pub fn find_executable(name: &str) -> Result<PathBuf, CipherxError> {
    let dirs = get_path_dirs();
    find_executable_in(&dirs, name)
}

/// Finds an executable in a given list of directories.
pub fn find_executable_in(dirs: &[PathBuf], name: &str) -> Result<PathBuf, CipherxError> {
    for dir in dirs {
        let candidates = executable_candidates(name);
        for candidate in candidates {
            let path = dir.join(&candidate);
            if is_executable_file(&path) {
                return Ok(path);
            }
        }
    }
    Err(CipherxError::validation(format!(
        "Executable '{}' not found in PATH",
        name
    )))
}

#[cfg(windows)]
fn executable_candidates(name: &str) -> Vec<String> {
    let mut candidates = vec![name.to_string()];
    if !name.ends_with(".exe") && !name.ends_with(".bat") && !name.ends_with(".cmd") {
        candidates.push(format!("{}.exe", name));
        candidates.push(format!("{}.bat", name));
        candidates.push(format!("{}.cmd", name));
    }
    candidates
}

#[cfg(not(windows))]
fn executable_candidates(name: &str) -> Vec<String> {
    vec![name.to_string()]
}

#[cfg(windows)]
fn is_executable_file(path: &std::path::Path) -> bool {
    path.is_file()
}

#[cfg(not(windows))]
fn is_executable_file(path: &std::path::Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    path.is_file()
        && path
            .metadata()
            .map(|m| m.permissions().mode() & 0o111 != 0)
            .unwrap_or(false)
}

fn get_path_dirs() -> Vec<PathBuf> {
    std::env::var("PATH")
        .map(|p| std::env::split_paths(&p).collect())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use super::*;
    use tempfile::tempdir;

    #[test]
    fn test_init_foundation_idempotent() {
        let dir = tempdir().unwrap();
        let base = dir.path().join(".cipherx-test");

        init_foundation_at(&base).unwrap();
        init_foundation_at(&base).unwrap(); // second call should not fail

        assert!(base.exists());
        assert!(base.join("logs").exists());
        assert!(base.join("cache").exists());
    }

    #[test]
    fn test_init_foundation_fails_on_file() {
        let dir = tempdir().unwrap();
        let base = dir.path().join(".cipherx-test");
        let file = base.join("logs");

        fs::create_dir_all(&base).unwrap();
        fs::write(&file, b"not a dir").unwrap();

        let result = init_foundation_at(&base);
        assert!(result.is_err());
        assert!(matches!(
            result.unwrap_err(),
            CipherxError::StorageError { .. }
        ));
    }

    #[test]
    fn test_find_executable_in() {
        let dir = tempdir().unwrap();
        let bin_dir = dir.path().join("bin");
        fs::create_dir(&bin_dir).unwrap();

        #[cfg(not(windows))]
        {
            let script = bin_dir.join("testtool");
            fs::write(&script, b"#!/bin/sh\necho hello").unwrap();
            let mut perms = fs::metadata(&script).unwrap().permissions();
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                perms.set_mode(0o755);
            }
            fs::set_permissions(&script, perms).unwrap();

            let found = find_executable_in(std::slice::from_ref(&bin_dir), "testtool").unwrap();
            assert_eq!(found, script);
        }

        #[cfg(windows)]
        {
            let exe = bin_dir.join("testtool.exe");
            fs::write(&exe, b"").unwrap();
            let found = find_executable_in(std::slice::from_ref(&bin_dir), "testtool").unwrap();
            assert_eq!(found, exe);
        }

        let not_found = find_executable_in(&[bin_dir], "nonexistent");
        assert!(not_found.is_err());
    }
}
