//! Centralized output abstraction (Phase 2 §7).
//!
//! All command output flows through [`Output`]: human-readable rendering with
//! optional ANSI color, or machine-readable JSON. Commands never format their
//! own terminal output so future TUI/API front-ends can reuse the same data.

use std::io::{self, IsTerminal, Write};

/// Output rendering mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OutputMode {
    /// Human-readable terminal output.
    Human,
    /// Valid JSON only; no decorative output is emitted.
    Json,
}

/// Verbosity of human output.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verbosity {
    /// Suppress non-essential output.
    Quiet,
    /// Normal output.
    Normal,
    /// Enable debug-level diagnostics.
    Verbose,
}

/// Fully resolved output configuration for one invocation.
#[derive(Debug, Clone, Copy)]
pub struct OutputConfig {
    pub mode: OutputMode,
    pub verbosity: Verbosity,
    pub color: bool,
}

impl Default for OutputConfig {
    fn default() -> Self {
        Self {
            mode: OutputMode::Human,
            verbosity: Verbosity::Normal,
            color: false,
        }
    }
}

/// Resolves the effective color setting.
///
/// Precedence: `--no-color` flag > `NO_COLOR` environment variable > config
/// file > TTY auto-detection.
pub fn resolve_color(no_color_flag: bool, config_color: bool) -> bool {
    if no_color_flag {
        return false;
    }
    if std::env::var_os("NO_COLOR").is_some() {
        return false;
    }
    if !config_color {
        return false;
    }
    io::stdout().is_terminal()
}

/// Terminal output writer shared by all command handlers.
pub struct Output {
    config: OutputConfig,
}

impl Output {
    pub fn new(config: OutputConfig) -> Self {
        Self { config }
    }

    pub fn config(&self) -> &OutputConfig {
        &self.config
    }

    pub fn is_json(&self) -> bool {
        self.config.mode == OutputMode::Json
    }

    pub fn is_quiet(&self) -> bool {
        self.config.verbosity == Verbosity::Quiet
    }

    pub fn is_verbose(&self) -> bool {
        self.config.verbosity == Verbosity::Verbose
    }

    /// Wraps `text` in the given ANSI code when color is enabled.
    pub fn paint(&self, text: &str, code: &str) -> String {
        if self.config.color {
            format!("\x1b[{code}m{text}\x1b[0m")
        } else {
            text.to_string()
        }
    }

    /// Primary command data on stdout. Always emitted (subject to mode).
    pub fn println(&self, text: &str) {
        let mut stdout = io::stdout().lock();
        let _ = writeln!(stdout, "{text}");
        let _ = stdout.flush();
    }

    /// Secondary human-readable progress information; suppressed by `--quiet`
    /// and never emitted in JSON mode (§73).
    pub fn info(&self, text: &str) {
        if self.config.mode == OutputMode::Human && !self.is_quiet() {
            self.println(text);
        }
    }

    /// Debug diagnostics in human mode; requires `--verbose`.
    pub fn verbose(&self, text: &str) {
        if self.config.mode == OutputMode::Human && self.is_verbose() {
            self.println(&self.paint(text, "90"));
        }
    }

    /// Success confirmation; suppressed by `--quiet`.
    pub fn success(&self, text: &str) {
        if self.config.mode == OutputMode::Human && !self.is_quiet() {
            let mark = self.paint("✓", "32");
            self.println(&format!("{mark} {text}"));
        }
    }

    /// Warnings on stderr; always emitted in human mode.
    pub fn warning(&self, text: &str) {
        if self.config.mode == OutputMode::Human {
            let mark = self.paint("!", "33");
            let mut stderr = io::stderr().lock();
            let _ = writeln!(stderr, "{mark} {text}");
            let _ = stderr.flush();
        }
    }

    /// Pretty-printed JSON to stdout. No-op in human mode.
    pub fn print_json(&self, value: &serde_json::Value) {
        if self.config.mode == OutputMode::Json {
            let rendered = serde_json::to_string_pretty(value).unwrap_or_else(|_| "{}".to_string());
            self.println(&rendered);
        }
    }
}

/// Renders aligned left-padded table text (Phase 2 §8).
///
/// `headers` and every row must have the same number of columns.
pub fn format_table(headers: &[&str], rows: &[Vec<String>]) -> String {
    let columns = headers.len();
    let mut widths: Vec<usize> = headers.iter().map(|h| h.chars().count()).collect();
    for row in rows {
        for (index, cell) in row.iter().enumerate().take(columns) {
            widths[index] = widths[index].max(cell.chars().count());
        }
    }

    let mut out = String::new();
    let mut header_line = String::new();
    let mut total_width = 0usize;
    for (index, header) in headers.iter().enumerate() {
        if index > 0 {
            header_line.push_str("  ");
            total_width += 2;
        }
        let width = widths[index];
        header_line.push_str(&format!("{header:<width$}"));
        total_width += width;
    }
    out.push_str(header_line.trim_end());
    out.push('\n');
    out.push_str(&"-".repeat(total_width));
    out.push('\n');

    for row in rows {
        let mut line = String::new();
        for (index, cell) in row.iter().enumerate().take(columns) {
            if index > 0 {
                line.push_str("  ");
            }
            let width = widths[index];
            line.push_str(&format!("{cell:<width$}"));
        }
        out.push_str(line.trim_end());
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use super::*;

    #[test]
    fn test_format_table_alignment() {
        let rendered = format_table(
            &["NAME", "STATUS"],
            &[
                vec!["Nmap".to_string(), "NOT INSTALLED".to_string()],
                vec!["FFUF".to_string(), "INSTALLED".to_string()],
            ],
        );
        let lines: Vec<&str> = rendered.lines().collect();
        assert_eq!(lines[0], "NAME  STATUS");
        // STATUS column is as wide as "NOT INSTALLED".
        assert_eq!(lines[1], &"-".repeat(4 + 2 + 13));
        assert_eq!(lines[2], "Nmap  NOT INSTALLED");
        assert_eq!(lines[3].trim_end(), "FFUF  INSTALLED");
    }

    #[test]
    fn test_paint_without_color_is_plain() {
        let output = Output::new(OutputConfig {
            mode: OutputMode::Human,
            verbosity: Verbosity::Normal,
            color: false,
        });
        assert_eq!(output.paint("text", "31"), "text");
    }
}
