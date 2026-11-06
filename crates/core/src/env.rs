use crate::paths::find_executable_in;
use std::env;
use std::path::PathBuf;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Architecture {
    Aarch64,
    X86_64,
    Other(String),
}

impl std::fmt::Display for Architecture {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Architecture::Aarch64 => write!(f, "aarch64"),
            Architecture::X86_64 => write!(f, "x86_64"),
            Architecture::Other(s) => write!(f, "{}", s),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EnvironmentKind {
    Termux,
    Standard,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PackageManager {
    Pkg,
    Apt,
    Dnf,
    Pacman,
    Brew,
    Other(String),
    None,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolAvailability {
    pub git: bool,
    pub python: bool,
    pub java: bool,
    pub rust: bool,
    pub pkg_manager: PackageManager,
}

impl Default for ToolAvailability {
    fn default() -> Self {
        Self {
            git: false,
            python: false,
            java: false,
            rust: false,
            pkg_manager: PackageManager::None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Environment {
    pub os: &'static str,
    pub architecture: Architecture,
    pub environment_kind: EnvironmentKind,
    pub termux_prefix: Option<PathBuf>,
    pub home: Option<PathBuf>,
    pub user: Option<String>,
    pub path_configured: bool,
    pub is_root: bool,
    pub tools: ToolAvailability,
}

impl Environment {
    fn normalize_arch(arch: &str) -> Architecture {
        match arch.to_lowercase().as_str() {
            "aarch64" | "arm64" => Architecture::Aarch64,
            "x86_64" | "amd64" => Architecture::X86_64,
            other => Architecture::Other(other.to_string()),
        }
    }

    fn detect_tool_availability() -> ToolAvailability {
        let git = find_executable_in(&Self::get_path_dirs(), "git").is_ok();
        let python = find_executable_in(&Self::get_path_dirs(), "python3").is_ok()
            || find_executable_in(&Self::get_path_dirs(), "python").is_ok();
        let java = find_executable_in(&Self::get_path_dirs(), "java").is_ok();
        let rust = find_executable_in(&Self::get_path_dirs(), "cargo").is_ok()
            || find_executable_in(&Self::get_path_dirs(), "rustc").is_ok();

        let pkg_manager = if find_executable_in(&Self::get_path_dirs(), "pkg").is_ok() {
            PackageManager::Pkg
        } else if find_executable_in(&Self::get_path_dirs(), "apt").is_ok() {
            PackageManager::Apt
        } else if find_executable_in(&Self::get_path_dirs(), "dnf").is_ok() {
            PackageManager::Dnf
        } else if find_executable_in(&Self::get_path_dirs(), "pacman").is_ok() {
            PackageManager::Pacman
        } else if find_executable_in(&Self::get_path_dirs(), "brew").is_ok() {
            PackageManager::Brew
        } else {
            PackageManager::None
        };

        ToolAvailability {
            git,
            python,
            java,
            rust,
            pkg_manager,
        }
    }

    fn get_path_dirs() -> Vec<PathBuf> {
        env::var("PATH")
            .map(|p| env::split_paths(&p).collect())
            .unwrap_or_default()
    }

    fn detect_is_root() -> bool {
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            std::fs::metadata("/proc/self")
                .map(|m| m.uid() == 0)
                .unwrap_or(false)
        }
        #[cfg(not(unix))]
        {
            false
        }
    }

    fn get_termux_prefix() -> Option<PathBuf> {
        env::var("PREFIX")
            .ok()
            .filter(|v| v.contains("com.termux"))
            .map(PathBuf::from)
    }

    pub fn detect() -> Self {
        let os = env::consts::OS;
        let architecture = Self::normalize_arch(env::consts::ARCH);
        let termux_prefix = Self::get_termux_prefix();
        let is_termux = termux_prefix.is_some();
        let environment_kind = if is_termux {
            EnvironmentKind::Termux
        } else {
            EnvironmentKind::Standard
        };

        let home = directories::UserDirs::new().map(|d| d.home_dir().to_path_buf());

        let user = env::var("USER").ok().or_else(|| env::var("USERNAME").ok());

        let path_configured = env::var("PATH").is_ok();

        let is_root = Self::detect_is_root();
        let tools = Self::detect_tool_availability();

        Self {
            os,
            architecture,
            environment_kind,
            termux_prefix,
            home,
            user,
            path_configured,
            is_root,
            tools,
        }
    }
}

pub trait EnvironmentProvider: Send + Sync {
    fn environment(&self) -> Environment;
}

#[derive(Debug, Default, Clone)]
pub struct SystemEnvironmentProvider;

impl EnvironmentProvider for SystemEnvironmentProvider {
    fn environment(&self) -> Environment {
        Environment::detect()
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use super::*;

    #[test]
    fn test_environment_detection_basic() {
        let env = Environment::detect();
        assert!(!env.os.is_empty());
        assert!(matches!(
            env.architecture,
            Architecture::Aarch64 | Architecture::X86_64 | Architecture::Other(_)
        ));
        assert!(matches!(
            env.environment_kind,
            EnvironmentKind::Termux | EnvironmentKind::Standard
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
}
