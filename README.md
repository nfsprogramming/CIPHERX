# CIPHERX

[![CI](https://github.com/nfsprogramming/CIPHERX/actions/workflows/ci.yml/badge.svg)](https://github.com/nfsprogramming/CIPHERX/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)

**Unified Mobile Cybersecurity Workbench**

CIPHERX is a mobile-first cybersecurity workbench designed primarily for Android via Termux, featuring an ARM64-first, no-root-by-default architecture. It orchestrates legitimate open-source security and analysis utilities into a unified terminal user interface (TUI) and command-line interface (CLI).

---

## Overview

CIPHERX provides a safe, deterministic, and structured environment for running security assessments, reverse engineering, vulnerability scanning, and forensics. Rather than invoking untrusted shell strings or running ad-hoc scripts, CIPHERX validates environments, verifies tool compatibility, manages installation lifecycles via SQLite state tracking, and runs binaries with strict argument vector (`argv`) containment.

### Supported Platforms

- **Android (Termux)** — primary target platform (`aarch64-linux-android`)
- **Linux** — supported target & CI (`x86_64-unknown-linux-gnu`, `aarch64-unknown-linux-gnu`)
- **macOS** — supported target & CI (`x86_64-apple-darwin`, `aarch64-apple-darwin`)
- **Windows** — supported target & CI (`x86_64-pc-windows-msvc`)
- **Root Policy**: No root required by default. Privileged operations are strictly gated and flagged.

---

## Features

### Interactive Terminal User Interface (TUI)
Running `cipherx` without arguments in an interactive terminal launches a full-screen TUI (powered by `ratatui` and `crossterm`):
- **Dashboard**: Live system health, environment statistics, storage status, and catalog counts.
- **Catalog & Search**: Explore 14 tool categories or perform ranked fuzzy search across titles, tags, and descriptions.
- **Tool Details**: Inspect upstream repository provenance, licensing, system requirements, and installation states.
- **Embedded Terminal**: Execute tools directly within the interface with real-time streaming output and ANSI color support.
- **Execution History**: Browse recorded runs with exit codes, execution durations, timestamps, and captured outputs.
- **Settings**: Review runtime paths, logging preferences, and active configuration with automatic secret masking.

### Verified Tool Catalog
Includes 12 pre-configured, curated security tools:
- **Android & Mobile**: `apktool`, `jadx`
- **Forensics & Analysis**: `binwalk`, `exiftool`
- **Web Security**: `ffuf`, `nuclei`
- **Reverse Engineering & Debugging**: `gdb`, `radare2`
- **Auditing & Hardening**: `lynis`
- **Network Exploration**: `nmap`
- **Defensive & Malware Research**: `trivy`, `yara`

All tools are validated against the fail-closed canonical schema (`cipherx registry validate`).

### Compatibility Engine
Evaluates environment snapshots (OS, kernel architecture, Termux layer, package managers, root privileges) against tool requirements before any installation or execution attempt. Returns deterministic status tiers: `READY`, `LIMITED`, `REQUIRES_ROOT`, or `UNSUPPORTED`.

### Gated Installation Pipeline
Installs tools via supported platform package managers (`pkg`, `apt`, `brew`, `pacman`, `dnf`) or verified release archives. Maintains transactional history, file manifests, and strict directory containment checks to prevent path traversal during extraction.

### Process Execution Engine
- Preserves arguments as discrete vectors without shell joining or shell evaluation (`sh -c` / `cmd.exe /c` are forbidden).
- Enforces configurable execution timeouts (`--timeout 30s`, `10m`, `2h`).
- Isolates child processes and captures standard output/error streams without deadlock.
- Records all runs in an SQLite execution ledger (`storage.db`).

### Diagnostics (`doctor`)
Performs deterministic diagnostic sweeps across core binaries, configuration files, environment variables, PATH availability, runtime permissions, network connectivity, and package managers.

### Phase-Gated Contracts
Future expansion crates (`labs`, `reports`, `updater`, `ai`) are wired to stable CLI and programmatic interfaces with truthful, non-simulated phase-gate status codes.

---

## Tech Stack

- **Language**: Rust (2021 Edition, `forbid(unsafe_code)`)
- **CLI Framework**: `clap` 4.4 (Derive API)
- **TUI Framework**: `ratatui` 0.23, `crossterm` 0.27
- **Database & Storage**: `rusqlite` 0.29 (bundled SQLite)
- **Serialization**: `serde`, `serde_json`, `serde_yaml`, `toml`
- **Diagnostics & Tracing**: `tracing`, `tracing-subscriber`
- **Security & Integrity**: `sha2` (SHA-256 validation), `tar`, `flate2`

---

## Prerequisites

- **Rust**: Stable toolchain (1.70 or newer). Install via [rustup](https://rustup.rs/):
  ```bash
  curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
  ```
- **Operating System**: Android (Termux), Linux, macOS, or Windows.
- **Git**: Required for repository operations and version inspection.

---

## Building from Source

```bash
# Clone the repository
git clone https://github.com/nfsprogramming/CIPHERX.git
cd CIPHERX

# Build debug binary
cargo build

# Build optimized release binary
cargo build --release

# The compiled executable will be located at:
# ./target/release/cipherx (Linux / macOS / Termux)
# .\target\release\cipherx.exe (Windows)
```

---

## Configuration

CIPHERX loads its configuration using the following priority order:
1. `--config <PATH>` command-line flag
2. `CIPHERX_CONFIG` environment variable
3. Platform default path:
   - **Linux / Android / macOS**: `~/.config/cipherx/config.toml`
   - **Windows**: `%APPDATA%\cipherx\config.toml`

If no configuration file is present, safe defaults are applied automatically. Inspect configuration values or keys at any time:

```bash
# View current configuration (sensitive values are masked)
cipherx config

# Inspect a single setting
cipherx config get network.timeout_secs
```

---

## Usage

### Interactive TUI

Launch the interactive workbench by running `cipherx` without subcommands in a terminal:

```bash
cipherx
```

*Keybindings in TUI:*
- `Tab` / `Shift+Tab` or `1`-`6`: Switch between screens (Dashboard, Catalog, Search, History, Settings, Terminal)
- `Up` / `Down` or `j` / `k`: Navigate lists
- `Enter`: Select item / View details / Execute
- `Esc` or `q`: Back / Exit

---

### Command-Line Interface

All subcommands support `--json` (structured envelope), `--quiet`, `--verbose`, and `--no-color`.

#### System & Health Checks
```bash
# Show version, platform, architecture, and Termux detection
cipherx version

# Show summary of configuration, database schema, and tool counts
cipherx status

# Run system health diagnostics
cipherx doctor

# Run system diagnostics including tool compatibility checks
cipherx doctor --tools
```

#### Tool Discovery & Catalog
```bash
# Search registry by name, category, alias, tag, or description
cipherx search web
cipherx search nmap

# List all registered tools in catalog
cipherx list

# Filter tools by category
cipherx list --category network
cipherx list --category android

# Show detailed tool specifications and provenance
cipherx info nmap
cipherx info jadx

# Validate registry definitions against schema rules
cipherx registry validate
```

#### Compatibility Inspection
```bash
# Check compatibility of a specific tool against the current host
cipherx compatibility nmap

# Sweep all tools and produce a summary table
cipherx compatibility all

# Sweep compatibility filtered by category
cipherx compatibility all --category web
```

#### Installation & Execution
```bash
# Preview installation actions without executing changes
cipherx install nmap --dry-run

# Install a tool
cipherx install nmap -y

# Verify executable path without executing
cipherx which nmap

# Execute a tool with explicit argument vector (argv is preserved)
cipherx run nmap -- -sV 127.0.0.1

# Execute with execution timeout
cipherx run nmap --timeout 30s -- 127.0.0.1

# Remove an installed tool
cipherx remove nmap -y
```

---

## Project Structure

```
CIPHERX/
├── .github/workflows/    # CI/CD automation workflows
├── crates/
│   ├── ai/               # AI-assisted analysis contracts
│   ├── cli/              # Main CLI entrypoint and argument parser
│   ├── compatibility/    # Host and environment compatibility engine
│   ├── core/             # Fundamental domain models, errors, and paths
│   ├── doctor/           # System diagnostics and health checker
│   ├── installer/        # Tool installation and extraction pipeline
│   ├── labs/             # Interactive cybersecurity labs contracts
│   ├── launcher/         # Safe process execution and argv isolation
│   ├── registry/         # Tool registry loader and schema validator
│   ├── reports/          # Report generation engine contracts
│   ├── storage/          # SQLite migrations and persistence layer
│   ├── tui/              # Terminal user interface (Ratatui + Crossterm)
│   └── updater/          # Tool update orchestration contracts
├── docs/                 # Architectural specifications and test reports
├── registry/             # Canonical YAML tool specifications & categories
├── scripts/              # Repository helper utilities
├── Cargo.toml            # Workspace manifest
└── LICENSE               # MIT License
```

---

## Testing & Quality Assurance

CIPHERX enforces a zero-warning policy on lints and strict tests across all crates:

```bash
# Run full unit and integration test suite
cargo test --all

# Run strict Clippy linter
cargo clippy --all-targets --all-features -- -D warnings

# Verify source formatting
cargo fmt --all -- --check

# Compile across all targets
cargo check --all-targets
```

---

## Releases & Binaries

Compiled release binaries for supported architectures can be downloaded from the [GitHub Releases](https://github.com/nfsprogramming/CIPHERX/releases) page. Checksums (`SHA-256`) are provided for every release artifact.

---

## Limitations

- **Physical Termux Verification**: While cross-platform code paths and compatibility rules are validated in CI across Linux, macOS, and Windows, physical ARM64 Termux device execution requires a physical Android device or dedicated Termux environment.
- **Phase-Gated Subsystems**: `labs`, `report`, `updater`, and `ai` expose verified contracts and schemas; full background orchestration for these engines is scheduled in subsequent roadmap releases.

---

## Architecture Documentation

Detailed architectural blueprints and phase test reports are maintained in the [`docs/`](docs/) directory:

- [System Architecture](docs/ARCHITECTURE.md) & [Module Design](docs/MODULE-DESIGN.md)
- [CLI Contract](docs/CLI-SPEC.md) & [Command Usage](docs/CLI-USAGE.md)
- [Exit Code Specification](docs/EXIT-CODES.md)
- [JSON Envelope Specification](docs/JSON-OUTPUT.md)
- [Security Model & Threat Guarantees](docs/SECURITY-MODEL.md)
- [Argument Safety Specification](docs/ARGUMENT-SAFETY.md)
- [Process Management & Containment](docs/PROCESS-MANAGEMENT.md)
- [Terminal User Interface Specification](docs/TERMINAL-UI.md)
- [Tool Catalog & Schema Governance](docs/REGISTRY-GOVERNANCE.md)
- [Compatibility Engine Specification](docs/COMPATIBILITY-SPEC.md)
- [Android & Termux Integration Reference](docs/ANDROID-TERMUX-COMPATIBILITY.md)
- [Phase Test Reports (Phases 1–7)](docs/)

---

## Contributing

Contributions are welcome. Please read [docs/TOOL-ONBOARDING.md](docs/TOOL-ONBOARDING.md) and [docs/REGISTRY-GOVERNANCE.md](docs/REGISTRY-GOVERNANCE.md) before submitting tool metadata additions or pull requests. Ensure `cargo test` and `cargo clippy` pass cleanly.

---

## License

This project is licensed under the [MIT License](LICENSE).
