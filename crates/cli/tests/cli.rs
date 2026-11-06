//! Phase 2 CLI integration tests (§29 parsing/output/exit codes, §31 security).
//!
//! Each test runs the built `cipherx` binary in an isolated environment
//! (`CIPHERX_HOME` pointed at a temp dir) so tests never depend on the host's
//! real CIPHERX state.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use assert_cmd::Command;
use serde_json::Value;
use std::process::Output as ProcessOutput;
use tempfile::TempDir;

struct TestEnv {
    _home: TempDir,
}

fn cipherx() -> (Command, TestEnv) {
    let home = TempDir::new().unwrap();
    let mut command = Command::cargo_bin("cipherx").unwrap();
    command.env("CIPHERX_HOME", home.path());
    (command, TestEnv { _home: home })
}

fn output_json(output: &ProcessOutput) -> Value {
    assert!(output.status.success(), "command failed: {output:?}");
    let stdout = String::from_utf8(output.stdout.clone()).unwrap();
    serde_json::from_str(&stdout)
        .unwrap_or_else(|e| panic!("stdout is not valid JSON ({e}): {stdout}"))
}

// ---------------------------------------------------------------- parsing --

#[test]
fn help_lists_all_commands() {
    let (mut cmd, _env) = cipherx();
    let output = cmd.args(["--help"]).output().unwrap();
    let stdout = String::from_utf8(output.stdout).unwrap();
    for name in [
        "version", "status", "doctor", "search", "list", "info", "install", "remove", "update",
        "run", "labs", "report", "config",
    ] {
        assert!(stdout.contains(name), "help is missing '{name}'");
    }
    assert!(output.status.success());
}

#[test]
fn version_flag_prints_version() {
    let (mut cmd, _env) = cipherx();
    let output = cmd.args(["--version"]).output().unwrap();
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert!(stdout.contains("0.1.0"));
    assert!(output.status.success());
}

#[test]
fn unknown_command_is_invalid_argument() {
    let (mut cmd, _env) = cipherx();
    let output = cmd.arg("frobnicate").output().unwrap();
    assert_eq!(output.status.code(), Some(2));
}

#[test]
fn missing_argument_is_invalid_argument() {
    let (mut cmd, _env) = cipherx();
    let output = cmd.args(["info"]).output().unwrap();
    assert_eq!(output.status.code(), Some(2));
}

#[test]
fn invalid_option_is_invalid_argument() {
    let (mut cmd, _env) = cipherx();
    let output = cmd.args(["status", "--bogus"]).output().unwrap();
    assert_eq!(output.status.code(), Some(2));
}

#[test]
fn quiet_and_verbose_conflict() {
    let (mut cmd, _env) = cipherx();
    let output = cmd
        .args(["--quiet", "--verbose", "version"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));
}

// ----------------------------------------------------------------- output --

#[test]
fn version_human_output() {
    let (mut cmd, _env) = cipherx();
    let output = cmd.args(["version"]).output().unwrap();
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert!(stdout.starts_with("CIPHERX 0.1.0"));
    assert!(stdout.contains("Platform:"));
    assert!(stdout.contains("Architecture:"));
    assert!(stdout.contains("Environment:"));
}

#[test]
fn version_json_envelope() {
    let (mut cmd, _env) = cipherx();
    let output = cmd.args(["--json", "version"]).output().unwrap();
    let json = output_json(&output);
    assert_eq!(json["status"], "ok");
    assert_eq!(json["data"]["name"], "cipherx");
    assert_eq!(json["data"]["version"], "0.1.0");
    assert!(json["data"]["platform"].is_string());
    assert!(json["data"]["architecture"].is_string());
    assert!(json["data"]["environment"].is_string());
}

#[test]
fn status_json_envelope() {
    let (mut cmd, _env) = cipherx();
    let output = cmd.args(["--json", "status"]).output().unwrap();
    let json = output_json(&output);
    assert_eq!(json["status"], "ok");
    assert_eq!(json["data"]["version"], "0.1.0");
    // The canonical catalog is registered; nothing is installed (§13).
    assert!(json["data"]["registry"]["registered"].as_u64().unwrap() >= 10);
    assert_eq!(json["data"]["tools"]["installed"], 0);
    assert_eq!(json["data"]["system"], "healthy");
}

#[test]
fn status_human_sections() {
    let (mut cmd, _env) = cipherx();
    let output = cmd.args(["status"]).output().unwrap();
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert!(stdout.contains("CIPHERX STATUS"));
    assert!(stdout.contains("registered"));
    assert!(stdout.contains("Tools         0 installed"));
    assert!(stdout.contains("System        HEALTHY"));
}

#[test]
fn registry_validate_passes_on_canonical_catalog() {
    let (mut cmd, _env) = cipherx();
    let output = cmd
        .args(["--json", "registry", "validate"])
        .output()
        .unwrap();
    assert!(output.status.success());
    let json = output_json(&output);
    assert_eq!(json["data"]["valid"], true);
    assert_eq!(json["data"]["errors"], 0);
    assert!(json["data"]["tool_count"].as_u64().unwrap() >= 10);
    assert_eq!(json["data"]["category_count"], 14);
    assert!(json["data"]["registry_version"].is_string());
}

#[test]
fn registry_validate_human_report() {
    let (mut cmd, _env) = cipherx();
    let output = cmd.args(["registry", "validate"]).output().unwrap();
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert!(stdout.contains("CIPHERX REGISTRY VALIDATION"));
    assert!(stdout.contains("VALID"));
    assert!(stdout.contains("No issues found."));
}

#[test]
fn quiet_version_still_prints_primary_data() {
    let (mut cmd, _env) = cipherx();
    let output = cmd.args(["--quiet", "version"]).output().unwrap();
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert!(stdout.contains("CIPHERX 0.1.0"));
}

#[test]
fn no_color_output_has_no_ansi_escapes() {
    let (mut cmd, _env) = cipherx();
    let output = cmd.args(["--no-color", "doctor"]).output().unwrap();
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert!(
        !stdout.contains('\x1b'),
        "ANSI escape found with --no-color"
    );
}

// ------------------------------------------------------------ registry ops --

#[test]
fn list_shows_real_registry() {
    let (mut cmd, _env) = cipherx();
    let output = cmd.args(["list"]).output().unwrap();
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert!(stdout.contains("CIPHERX TOOLS"));
    assert!(stdout.contains("Nmap"));
    assert!(stdout.contains("network"));
    assert!(output.status.success());
}

#[test]
fn list_json_has_real_tools() {
    let (mut cmd, _env) = cipherx();
    let output = cmd.args(["--json", "list"]).output().unwrap();
    let json = output_json(&output);
    let tools = json["data"]["tools"].as_array().unwrap();
    assert!(tools.len() >= 10, "expected the initial verified catalog");
    assert!(tools
        .iter()
        .all(|tool| tool["category"].is_string() && tool["id"].is_string()));
    assert!(json["data"]["total"].as_u64().unwrap() >= 10);
}

#[test]
fn list_category_filter_uses_category_ids() {
    let (mut cmd, _env) = cipherx();
    let output = cmd
        .args(["--json", "list", "--category", "network"])
        .output()
        .unwrap();
    let json = output_json(&output);
    let tools = json["data"]["tools"].as_array().unwrap();
    assert!(!tools.is_empty());
    assert!(tools.iter().all(|tool| tool["category"] == "network"));
    assert!(tools.iter().any(|tool| tool["id"] == "nmap"));
    assert!(tools.iter().all(|tool| tool["id"] != "jadx"));

    // Unknown category IDs return an empty result, not an error.
    let (mut cmd, _env) = cipherx();
    let output = cmd
        .args(["--json", "list", "--category", "hacking"])
        .output()
        .unwrap();
    let json = output_json(&output);
    assert_eq!(json["data"]["total"], 0);
}

#[test]
fn search_finds_nmap_by_exact_id() {
    let (mut cmd, _env) = cipherx();
    let output = cmd.args(["--json", "search", "nmap"]).output().unwrap();
    let json = output_json(&output);
    let results = json["data"]["results"].as_array().unwrap();
    assert!(!results.is_empty());
    assert_eq!(results[0]["match"], "exact-id");
    assert_eq!(results[0]["id"], "nmap");
}

#[test]
fn search_finds_tools_by_tag() {
    let (mut cmd, _env) = cipherx();
    let output = cmd.args(["--json", "search", "scanner"]).output().unwrap();
    let json = output_json(&output);
    let results = json["data"]["results"].as_array().unwrap();
    assert!(results.len() >= 2, "expected several tagged scanners");
    assert!(results.iter().any(|hit| hit["id"] == "nmap"));
    assert!(results.iter().all(|hit| hit["match"] == "tag"
        || hit["match"] == "exact-id"
        || hit["match"] == "exact-name"));
}

#[test]
fn search_no_results() {
    let (mut cmd, _env) = cipherx();
    let output = cmd.args(["search", "zzz-no-such-tool"]).output().unwrap();
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert_eq!(stdout.trim(), "No tools found.");
    assert!(output.status.success());
}

#[test]
fn search_json_empty_results() {
    let (mut cmd, _env) = cipherx();
    let output = cmd
        .args(["--json", "search", "zzz-no-such-tool"])
        .output()
        .unwrap();
    let json = output_json(&output);
    assert_eq!(json["data"]["query"], "zzz-no-such-tool");
    assert!(json["data"]["results"].as_array().unwrap().is_empty());
}

#[test]
fn info_nmap_shows_real_metadata() {
    let (mut cmd, _env) = cipherx();
    let output = cmd.args(["info", "nmap"]).output().unwrap();
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert!(stdout.contains("Nmap"));
    assert!(stdout.contains("GPL-2.0-only"));
    assert!(stdout.contains("Termux package (nmap)"));
    assert!(stdout.contains("Conditional")); // root requirement
    assert!(output.status.success());
}

#[test]
fn info_nmap_json_returns_full_definition() {
    let (mut cmd, _env) = cipherx();
    let output = cmd.args(["--json", "info", "nmap"]).output().unwrap();
    let json = output_json(&output);
    let tool = &json["data"]["tool"];
    assert_eq!(tool["id"], "nmap");
    assert_eq!(tool["category"], "network");
    assert_eq!(tool["license"]["spdx"], "GPL-2.0-only");
    assert_eq!(tool["source"]["type"], "termux-package");
    assert_eq!(tool["platform"]["termux"], "native");
    // nmap's raw-packet scans need root; the default scan does not (§17).
    assert_eq!(tool["requirements"]["root"], "conditional");
    assert!(tool["requirements"]["root_condition"]
        .as_str()
        .unwrap()
        .contains("root"));
    assert_eq!(tool["installation"]["method"], "termux-package");
    assert_eq!(tool["installation"]["package"], "nmap");
    assert!(tool["execution"]["binaries"]
        .as_array()
        .unwrap()
        .iter()
        .any(|binary| binary == "nmap"));
    assert!(tool["provenance"]["upstream_project"].is_string());
}

// -------------------------------------------------------------- exit codes --

#[test]
fn info_unknown_tool_is_tool_not_found() {
    let (mut cmd, _env) = cipherx();
    let output = cmd
        .args(["--json", "info", "zzz-not-registered"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(4));
    let json: Value = serde_json::from_str(&String::from_utf8(output.stdout).unwrap()).unwrap();
    assert_eq!(json["status"], "error");
    assert_eq!(json["error"]["code"], 4);
    assert_eq!(json["error"]["category"], "TOOL_NOT_FOUND");
    assert!(json["error"]["message"]
        .as_str()
        .unwrap()
        .contains("cipherx search zzz-not-registered"));
}

#[test]
fn info_malformed_tool_id_is_invalid_argument() {
    let (mut cmd, _env) = cipherx();
    let output = cmd
        .args(["--json", "info", "../etc/passwd"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));
}

#[test]
fn install_unknown_tool_is_tool_not_found() {
    let (mut cmd, _env) = cipherx();
    let output = cmd
        .args(["--json", "install", "zzz-not-registered"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(4));
}

#[test]
fn install_dry_run_reports_plan_without_changes() {
    let (mut cmd, _env) = cipherx();
    let output = cmd
        .args(["--json", "install", "nmap", "--dry-run"])
        .output()
        .unwrap();
    assert!(output.status.success());
    let json = output_json(&output);
    assert_eq!(json["data"]["status"], "dry-run");
    assert_eq!(json["data"]["plan"]["method"], "termux-package");
    assert_eq!(json["data"]["plan"]["package"], "nmap");
}

#[test]
fn install_registered_tool_fails_if_package_manager_missing() {
    let (mut cmd, _env) = cipherx();
    let output = cmd
        .args(["--json", "install", "nmap", "--yes"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(7));
    let json: Value = serde_json::from_str(&String::from_utf8(output.stdout).unwrap()).unwrap();
    assert_eq!(json["error"]["category"], "INSTALLATION_ERROR");
    assert!(json["error"]["message"]
        .as_str()
        .unwrap()
        .contains("package manager is not available"));
}

#[test]
fn remove_unknown_tool_is_tool_not_found() {
    let (mut cmd, _env) = cipherx();
    let output = cmd
        .args(["--json", "rm", "zzz-not-registered"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(4));
}

#[test]
fn remove_registered_but_not_installed_warns_and_succeeds() {
    let (mut cmd, _env) = cipherx();
    let output = cmd.args(["rm", "nmap", "--yes"]).output().unwrap();
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(stderr.contains("not installed"));
    assert!(output.status.success());
}

#[test]
fn update_all_is_successful_noop() {
    let (mut cmd, _env) = cipherx();
    let output = cmd.args(["update", "all"]).output().unwrap();
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert!(stdout.contains("No tools are installed."));
    assert!(output.status.success());
}

#[test]
fn update_unknown_tool_is_tool_not_found() {
    let (mut cmd, _env) = cipherx();
    let output = cmd
        .args(["--json", "update", "zzz-not-registered"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(4));
}

#[test]
fn update_registered_but_not_installed_warns_and_succeeds() {
    let (mut cmd, _env) = cipherx();
    let output = cmd.args(["update", "nmap"]).output().unwrap();
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(stderr.contains("not installed"));
    assert!(output.status.success());
}

#[test]
fn run_unknown_tool_is_tool_not_found() {
    let (mut cmd, _env) = cipherx();
    let output = cmd
        .args(["--json", "run", "definitely-not-a-tool", "--version"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(4));
}

#[test]
fn run_registered_tool_fails_if_not_installed() {
    let (mut cmd, _env) = cipherx();
    // nmap IS registered, but not installed
    let output = cmd
        .args(["--json", "run", "nmap", "--version"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(8));
    let json: Value = serde_json::from_str(&String::from_utf8(output.stdout).unwrap()).unwrap();
    assert_eq!(json["error"]["category"], "LAUNCH_ERROR");
    assert_eq!(json["error"]["state"], "NOT_INSTALLED");
    assert!(json["error"]["message"]
        .as_str()
        .unwrap()
        .contains("not installed"));
}

// ---------------------------------------------------------------- security --

#[test]
fn run_rejects_shell_metacharacters() {
    let (mut cmd, _env) = cipherx();
    let output = cmd
        .args(["--json", "run", "nmap;rm -rf /"])
        .output()
        .unwrap();
    // Rejected as an invalid argument before any process could be spawned.
    assert_eq!(output.status.code(), Some(2));
}

#[test]
fn run_rejects_path_traversal() {
    let (mut cmd, _env) = cipherx();
    let output = cmd
        .args(["--json", "run", "../../../bin/sh"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));
}

#[test]
fn run_rejects_oversized_and_unicode_ids() {
    let (mut cmd, _env) = cipherx();
    let long = "a".repeat(200);
    let output = cmd.args(["--json", "run", &long]).output().unwrap();
    assert_eq!(output.status.code(), Some(2));

    let output = cmd.args(["--json", "run", "nmap✓"]).output().unwrap();
    assert_eq!(output.status.code(), Some(2));
}

// -------------------------------------------------------------- phase 6 --

#[test]
fn run_timeout_parses_or_rejects() {
    // assert_cmd accumulates args, so each case gets a fresh command.
    let (mut cmd, _env) = cipherx();
    // Invalid durations are rejected before any tool resolution.
    let output = cmd
        .args(["run", "--timeout", "not-a-duration", "nmap"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));

    let (mut cmd, _env) = cipherx();
    let output = cmd
        .args(["run", "--timeout", "0", "nmap"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));

    let (mut cmd, _env) = cipherx();
    let output = cmd
        .args(["run", "--timeout", "10m", "nmap"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(8)); // NOT_INSTALLED, after parsing OK
}

#[test]
fn run_dry_run_reports_not_installed_without_db() {
    let (mut cmd, _env) = cipherx();
    let output = cmd
        .args(["run", "--dry-run", "nmap", "--version"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(8));
    assert!(String::from_utf8(output.stdout)
        .unwrap()
        .contains("NOT_INSTALLED"));
}

#[test]
fn which_reports_installed_state_without_executing() {
    let (mut cmd, _env) = cipherx();
    // No database: informational answer, nothing executed, success exit.
    let output = cmd.args(["--json", "which", "nmap"]).output().unwrap();
    assert!(output.status.success());
    let json: Value = serde_json::from_str(&String::from_utf8(output.stdout).unwrap()).unwrap();
    assert_eq!(json["status"], "ok");
    assert_eq!(json["data"]["installed"], false);
    assert_eq!(json["data"]["state"], "NOT_INSTALLED");
}

#[test]
fn which_unknown_tool_is_tool_not_found() {
    let (mut cmd, _env) = cipherx();
    let output = cmd
        .args(["which", "definitely-not-a-tool"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(4));
}

#[test]
fn run_arguments_after_tool_are_not_cipherx_flags() {
    let (mut cmd, _env) = cipherx();
    // Everything after the tool ID belongs to the tool (§4) — including
    // things that look like CIPHERX options. The unknown-tool failure
    // proves the parser did not try to interpret --json-mode as its own.
    let output = cmd
        .args([
            "run",
            "definitely-not-a-tool",
            "--dry-run",
            "--json",
            "--timeout",
            "5",
        ])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(4));
}

#[test]
fn empty_and_whitespace_only_queries_are_handled() {
    let (mut cmd, _env) = cipherx();
    let output = cmd.args(["search", ""]).output().unwrap();
    // An empty query matches nothing in an empty registry; must not hang or panic.
    assert!(output.status.success());
}

// ------------------------------------------------------------ phase gates --

#[test]
fn labs_reports_phase_status() {
    let (mut cmd, _env) = cipherx();
    let output = cmd.args(["labs"]).output().unwrap();
    let combined = format!(
        "{}{}",
        String::from_utf8(output.stdout).unwrap(),
        String::from_utf8(output.stderr).unwrap()
    );
    assert!(combined.contains("not implemented in this phase"));
    assert_eq!(output.status.code(), Some(2));
}

#[test]
fn report_reports_phase_status() {
    let (mut cmd, _env) = cipherx();
    let output = cmd.args(["report"]).output().unwrap();
    assert_eq!(output.status.code(), Some(2));
}

// ----------------------------------------------------------------- config --

#[test]
fn config_show_human() {
    let (mut cmd, _env) = cipherx();
    let output = cmd.args(["config"]).output().unwrap();
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert!(stdout.contains("CIPHERX CONFIG"));
    assert!(stdout.contains("[logging]"));
    assert!(stdout.contains("timeout_secs = 30"));
    assert!(output.status.success());
}

#[test]
fn config_get_key() {
    let (mut cmd, _env) = cipherx();
    let output = cmd
        .args(["config", "get", "network.timeout_secs"])
        .output()
        .unwrap();
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert_eq!(stdout.trim(), "30");
    assert!(output.status.success());
}

#[test]
fn config_get_unknown_key_is_invalid_argument() {
    let (mut cmd, _env) = cipherx();
    let output = cmd
        .args(["--json", "config", "get", "no.such.key"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));
}

#[test]
fn config_json_envelope() {
    let (mut cmd, _env) = cipherx();
    let output = cmd.args(["--json", "config"]).output().unwrap();
    let json = output_json(&output);
    assert_eq!(json["status"], "ok");
    assert!(json["data"]["config"]["network"]["timeout_secs"].is_number());
    assert!(json["data"]["path"].as_str().unwrap().contains("defaults"));
}

// ----------------------------------------------------------------- doctor --

#[test]
fn doctor_json_has_checks_and_summary() {
    let (mut cmd, _env) = cipherx();
    let output = cmd.args(["--json", "doctor"]).output().unwrap();
    // Doctor may legitimately exit 0 (all pass/warn) or 1 (any FAIL).
    assert!(matches!(output.status.code(), Some(0) | Some(1)));
    let stdout = String::from_utf8(output.stdout).unwrap();
    let json: Value = serde_json::from_str(&stdout)
        .unwrap_or_else(|e| panic!("stdout is not valid JSON ({e}): {stdout}"));
    let checks = json["data"]["checks"].as_array().unwrap();
    assert!(!checks.is_empty());
    for check in checks {
        assert!(matches!(
            check["status"].as_str(),
            Some("PASS") | Some("WARN") | Some("FAIL") | Some("SKIPPED")
        ));
    }
    let summary = &json["data"]["summary"];
    let total = summary["pass"].as_i64().unwrap()
        + summary["warn"].as_i64().unwrap()
        + summary["fail"].as_i64().unwrap()
        + summary["skipped"].as_i64().unwrap();
    assert_eq!(total as usize, checks.len());
}

#[test]
fn doctor_human_includes_phase2_checks() {
    let (mut cmd, _env) = cipherx();
    let output = cmd.args(["doctor"]).output().unwrap();
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert!(stdout.contains("CIPHERX DOCTOR"));
    assert!(stdout.contains("Python"));
    assert!(stdout.contains("Java"));
    assert!(stdout.contains("Network availability"));
    assert!(stdout.contains("Permissions"));
}

// ------------------------------------------------------- phase 4: compat --

#[test]
fn compatibility_single_tool_human() {
    let (mut cmd, _env) = cipherx();
    let output = cmd.args(["compatibility", "nmap"]).output().unwrap();
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert!(stdout.contains("Compatibility:"));
    assert!(stdout.contains("Environment"));
    assert!(stdout.contains("Requirements"));
    assert!(stdout.contains("Result:"));
    assert!(output.status.success());
}

#[test]
fn compatibility_single_tool_json() {
    let (mut cmd, _env) = cipherx();
    let output = cmd
        .args(["--json", "compatibility", "nmap"])
        .output()
        .unwrap();
    let json = output_json(&output);
    assert_eq!(json["data"]["tool_id"], "nmap");
    assert!(json["data"]["status"]
        .as_str()
        .unwrap()
        .chars()
        .all(|c| c.is_ascii_uppercase() || c == '_'));
    assert!(json["data"]["reasons"].is_array());
    assert!(json["data"]["missing_dependencies"].is_array());
    assert!(json["data"]["missing_hardware"].is_array());
    assert!(json["data"]["detected_environment"]["architecture"].is_string());
}

#[test]
fn compatibility_unknown_tool_is_tool_not_found() {
    let (mut cmd, _env) = cipherx();
    let output = cmd
        .args(["--json", "compatibility", "zzz-not-registered"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(4));
}

#[test]
fn compatibility_malformed_tool_id_is_invalid_argument() {
    let (mut cmd, _env) = cipherx();
    let output = cmd
        .args(["--json", "compatibility", "../etc/passwd"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));
}

#[test]
fn compatibility_batch_covers_full_catalog() {
    let (mut cmd, _env) = cipherx();
    let output = cmd
        .args(["--json", "compatibility", "all"])
        .output()
        .unwrap();
    let json = output_json(&output);
    let tools = json["data"]["tools"].as_array().unwrap();
    assert!(tools.len() >= 10);
    // Every tool has a documented status and the reasons array is present.
    for tool in tools {
        assert!(tool["status"].as_str().unwrap().len() >= 5);
        assert!(tool["reasons"].is_array());
    }
    // Batch evaluation is deterministic and sorted by tool id.
    let mut ids: Vec<&str> = tools.iter().filter_map(|t| t["tool_id"].as_str()).collect();
    let sorted = ids.clone();
    ids.sort_unstable();
    assert_eq!(ids, sorted);
}

#[test]
fn compatibility_batch_human_table() {
    let (mut cmd, _env) = cipherx();
    let output = cmd.args(["compatibility", "all"]).output().unwrap();
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert!(stdout.contains("CIPHERX COMPATIBILITY"));
    assert!(stdout.contains("TOOL"));
    assert!(stdout.contains("STATUS"));
    assert!(stdout.contains("REASON"));
    assert!(stdout.contains("nmap"));
}

#[test]
fn compatibility_batch_category_filter() {
    let (mut cmd, _env) = cipherx();
    let output = cmd
        .args(["--json", "compatibility", "all", "--category", "android"])
        .output()
        .unwrap();
    let json = output_json(&output);
    let tools = json["data"]["tools"].as_array().unwrap();
    assert!(!tools.is_empty());
    assert!(tools
        .iter()
        .all(|tool| ["jadx", "apktool"].contains(&tool["tool_id"].as_str().unwrap_or_default())));
}

#[test]
fn doctor_tools_flag_lists_tool_compatibility() {
    let (mut cmd, _env) = cipherx();
    let output = cmd.args(["doctor", "--tools"]).output().unwrap();
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert!(stdout.contains("Tool compatibility"));
    assert!(stdout.contains("nmap"));
    assert!(matches!(output.status.code(), Some(0) | Some(1)));
}

#[test]
fn doctor_json_tools_flag_includes_tool_statuses() {
    let (mut cmd, _env) = cipherx();
    let output = cmd.args(["--json", "doctor", "--tools"]).output().unwrap();
    assert!(matches!(output.status.code(), Some(0) | Some(1)));
    let stdout = String::from_utf8(output.stdout).unwrap();
    let json: Value = serde_json::from_str(&stdout)
        .unwrap_or_else(|e| panic!("stdout is not valid JSON ({e}): {stdout}"));
    let tools = json["data"]["tools"].as_array().unwrap();
    assert!(tools.len() >= 10);
    assert!(tools.iter().all(|tool| tool["status"].is_string()));
}

#[test]
fn doctor_includes_compatibility_infrastructure_checks() {
    let (mut cmd, _env) = cipherx();
    let output = cmd.args(["--json", "doctor"]).output().unwrap();
    assert!(matches!(output.status.code(), Some(0) | Some(1)));
    let stdout = String::from_utf8(output.stdout).unwrap();
    let json: Value = serde_json::from_str(&stdout)
        .unwrap_or_else(|e| panic!("stdout is not valid JSON ({e}): {stdout}"));
    let checks = json["data"]["checks"].as_array().unwrap();
    for required in [
        "environment-detector",
        "registry-loader",
        "compatibility-engine",
    ] {
        assert!(
            checks
                .iter()
                .any(|check| check["id"] == required && check["status"] == "PASS"),
            "missing PASS check {required}"
        );
    }
}

#[test]
fn status_json_includes_compatibility_counts() {
    let (mut cmd, _env) = cipherx();
    let output = cmd.args(["--json", "status"]).output().unwrap();
    let json = output_json(&output);
    let compatibility = &json["data"]["compatibility"];
    assert!(compatibility.is_object());
    let total: u64 = compatibility
        .as_object()
        .unwrap()
        .values()
        .map(|v| v.as_u64().unwrap_or(0))
        .sum();
    assert!(total >= 10);
    // Every status key is a documented compatibility state.
    for key in compatibility.as_object().unwrap().keys() {
        assert!([
            "READY",
            "LIMITED",
            "PATCH_REQUIRED",
            "UNSUPPORTED",
            "ROOT_REQUIRED",
            "HARDWARE_REQUIRED",
            "LICENSE_REVIEW_REQUIRED"
        ]
        .contains(&key.as_str()));
    }
}

#[test]
fn status_human_includes_compatibility_summary() {
    let (mut cmd, _env) = cipherx();
    let output = cmd.args(["status"]).output().unwrap();
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert!(stdout.contains("Compatibility"));
}
