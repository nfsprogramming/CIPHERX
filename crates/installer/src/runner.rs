//! Controlled process execution seam (Phase 5 §11, §12, §58).
//!
//! Every external program invocation goes through [`CommandRunner`] with a
//! program path and an argument vector. There is no shell anywhere in the
//! installer, and no registry value ever selects the program: package
//! managers are resolved from the trusted Termux prefix (§12), and binaries
//! are executed by their installation path (§50).

use std::path::{Path, PathBuf};
use std::process::Output;

/// Executes `program` with `args` (argv — never a shell string, §58).
pub trait CommandRunner: Send + Sync {
    fn run(&self, program: &Path, args: &[String]) -> std::io::Result<Output>;
}

/// Real execution via `std::process::Command` (argv only).
#[derive(Debug, Default, Clone, Copy)]
pub struct SystemRunner;

impl CommandRunner for SystemRunner {
    fn run(&self, program: &Path, args: &[String]) -> std::io::Result<Output> {
        std::process::Command::new(program).args(args).output()
    }
}

/// In-memory runner for tests (§67: CI must never install real packages).
/// Programs are matched by file name; responses are queued per name.
#[derive(Debug, Default)]
pub struct FakeRunner {
    responses: std::sync::Mutex<Vec<(String, std::io::Result<Output>)>>,
    /// Recorded invocations, inspectable in tests.
    pub invocations: std::sync::Mutex<Vec<(PathBuf, Vec<String>)>>,
}

impl FakeRunner {
    /// Queues a response for invocations of `program_name` (e.g. "pkg").
    pub fn respond_to(&self, program_name: &str, output: std::io::Result<Output>) -> &Self {
        self.responses
            .lock()
            .expect("fake runner mutex poisoned")
            .push((program_name.to_string(), output));
        self
    }

    fn respond(&self, program: &Path) -> Option<std::io::Result<Output>> {
        let mut responses = self.responses.lock().expect("fake runner mutex poisoned");
        let file_name = program.file_name()?.to_string_lossy().to_string();
        let index = responses.iter().position(|(name, _)| *name == file_name)?;
        Some(responses.remove(index).1)
    }
}

impl CommandRunner for FakeRunner {
    fn run(&self, program: &Path, args: &[String]) -> std::io::Result<Output> {
        self.invocations
            .lock()
            .expect("fake runner mutex poisoned")
            .push((program.to_path_buf(), args.to_vec()));
        self.respond(program).unwrap_or_else(|| {
            Err(std::io::Error::new(
                std::io::ErrorKind::NotFound,
                format!("no fake response queued for {}", program.display()),
            ))
        })
    }
}

/// Builds a successful-or-failing `std::process::Output` for tests,
/// platform-independently.
pub fn fake_output(exit_code: i32, stdout: &str, stderr: &str) -> std::io::Result<Output> {
    let status = if exit_code == 0 {
        std::process::ExitStatus::default()
    } else {
        #[cfg(unix)]
        {
            use std::os::unix::process::ExitStatusExt;
            std::process::ExitStatus::from_raw((exit_code as u32) << 8)
        }
        #[cfg(windows)]
        {
            use std::os::windows::process::ExitStatusExt;
            std::process::ExitStatus::from_raw(exit_code as u32)
        }
    };
    Ok(Output {
        status,
        stdout: stdout.as_bytes().to_vec(),
        stderr: stderr.as_bytes().to_vec(),
    })
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use super::*;

    #[test]
    fn fake_runner_matches_by_file_name() {
        let runner = FakeRunner::default();
        runner.respond_to("pkg", fake_output(0, "ok", ""));
        let output = runner
            .run(
                Path::new("/data/data/com.termux/files/usr/bin/pkg"),
                &["install".to_string(), "nmap".to_string()],
            )
            .unwrap();
        assert!(output.status.success());
        let invocations = runner.invocations.lock().expect("mutex").clone();
        assert_eq!(invocations.len(), 1);
        assert_eq!(
            invocations[0].1,
            vec!["install".to_string(), "nmap".to_string()]
        );
    }

    #[test]
    fn fake_runner_fails_without_queued_response() {
        let runner = FakeRunner::default();
        assert!(runner.run(Path::new("/usr/bin/pkg"), &[]).is_err());
    }

    #[test]
    fn fake_output_encodes_exit_codes() {
        assert!(fake_output(0, "", "").unwrap().status.success());
        assert!(!fake_output(1, "", "").unwrap().status.success());
        assert_eq!(fake_output(3, "", "").unwrap().status.code(), Some(3));
    }
}
