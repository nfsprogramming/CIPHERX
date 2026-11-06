#[cfg(test)]
mod core_tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use crate::config::Config;
    use crate::env::{Architecture, Environment};
    use crate::paths::{find_executable_in, init_foundation_at};
    use tempfile::tempdir;

    #[test]
    fn test_environment_detection() {
        let env = Environment::detect();
        assert!(!env.os.is_empty());
        assert!(matches!(
            env.architecture,
            Architecture::Aarch64 | Architecture::X86_64 | Architecture::Other(_)
        ));
    }

    #[test]
    fn test_architecture_display() {
        assert_eq!(Architecture::Aarch64.to_string(), "aarch64");
        assert_eq!(Architecture::X86_64.to_string(), "x86_64");
        assert_eq!(
            Architecture::Other("riscv64".to_string()).to_string(),
            "riscv64"
        );
    }

    #[test]
    fn test_get_cipherx_dir() {
        let path = crate::paths::cipherx_home().unwrap();
        assert!(path.ends_with(".cipherx"));
    }

    #[test]
    fn test_init_foundation_idempotent() {
        let dir = tempdir().unwrap();
        let base = dir.path().join(".cipherx-test");

        init_foundation_at(&base).unwrap();
        init_foundation_at(&base).unwrap();

        assert!(base.exists());
        assert!(base.join("logs").exists());
        assert!(base.join("cache").exists());
    }

    #[test]
    fn test_init_foundation_fails_on_file() {
        let dir = tempdir().unwrap();
        let base = dir.path().join(".cipherx-test");
        let file = base.join("logs");

        std::fs::create_dir_all(&base).unwrap();
        std::fs::write(&file, b"not a dir").unwrap();

        let result = init_foundation_at(&base);
        assert!(result.is_err());
        assert!(matches!(
            result.unwrap_err(),
            crate::error::CipherxError::StorageError { .. }
        ));
    }

    #[test]
    fn test_find_executable_in() {
        let dir = tempdir().unwrap();
        let bin_dir = dir.path().join("bin");
        std::fs::create_dir(&bin_dir).unwrap();

        #[cfg(not(windows))]
        {
            let script = bin_dir.join("testtool");
            std::fs::write(&script, b"#!/bin/sh\necho hello").unwrap();
            let mut perms = std::fs::metadata(&script).unwrap().permissions();
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                perms.set_mode(0o755);
            }
            std::fs::set_permissions(&script, perms).unwrap();

            let found = find_executable_in(std::slice::from_ref(&bin_dir), "testtool").unwrap();
            assert_eq!(found, script);
        }

        #[cfg(windows)]
        {
            let exe = bin_dir.join("testtool.exe");
            std::fs::write(&exe, b"").unwrap();
            let found = find_executable_in(std::slice::from_ref(&bin_dir), "testtool").unwrap();
            assert_eq!(found, exe);
        }

        let not_found = find_executable_in(std::slice::from_ref(&bin_dir), "nonexistent");
        assert!(not_found.is_err());
    }

    #[test]
    fn test_default_config() {
        let config = Config::default();
        assert_eq!(config.logging.level, crate::config::LogLevel::Info);
        assert_eq!(config.network.timeout_secs, 30);
        assert_eq!(config.updates.channel, "stable");
    }

    #[test]
    fn test_config_missing_file() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("nonexistent.toml");
        let config = Config::load(&path).unwrap();
        assert_eq!(config, Config::default());
    }

    #[test]
    fn test_config_empty_file() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("empty.toml");
        std::fs::write(&path, b"").unwrap();
        let config = Config::load(&path).unwrap();
        assert_eq!(config, Config::default());
    }

    #[test]
    fn test_valid_config() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("config.toml");
        let content = r#"
[logging]
level = "debug"
color = true

[network]
timeout_secs = 60

[updates]
check_on_start = true
channel = "beta"
"#;
        std::fs::write(&path, content).unwrap();
        let config = Config::load(&path).unwrap();
        assert_eq!(config.logging.level, crate::config::LogLevel::Debug);
        assert_eq!(config.network.timeout_secs, 60);
        assert!(config.updates.check_on_start);
        assert_eq!(config.updates.channel, "beta");
    }

    #[test]
    fn test_invalid_config_toml() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("bad.toml");
        std::fs::write(&path, b"[logging\nlevel = debug").unwrap();
        let result = Config::load(&path);
        assert!(result.is_err());
        assert!(matches!(
            result.unwrap_err(),
            crate::error::CipherxError::ConfigurationError { .. }
        ));
    }

    #[test]
    fn test_invalid_timeout_zero() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("config.toml");
        std::fs::write(&path, b"[network]\ntimeout_secs = 0").unwrap();
        let result = Config::load(&path);
        assert!(result.is_err());
        assert!(matches!(
            result.unwrap_err(),
            crate::error::CipherxError::ValidationError { .. }
        ));
    }
}
