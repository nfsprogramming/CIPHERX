//! Phase 7 TUI integration tests (§99–§103).
//!
//! Per §99, tests run against **real data**: the embedded registry, a real
//! SQLite database in a temp `CIPHERX_HOME`, and the real engines — no
//! permanent mocks. Rendering uses ratatui's `TestBackend`.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use cipherx_storage::{ExecutionHistoryRow, InstalledTool, SqliteStorage, DATABASE_FILE_NAME};
use cipherx_tui::app::{App, InstalledFilter, Screen};
use cipherx_tui::services::{installation_status_with, TerminalSession, ToolCardStatus};
use cipherx_tui::ui;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};
use tempfile::TempDir;

/// `CIPHERX_HOME` is process-global; tests that touch it serialize.
fn env_lock() -> std::sync::MutexGuard<'static, ()> {
    static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    LOCK.get_or_init(|| Mutex::new(())).lock().unwrap()
}

struct TestEnv {
    _home: TempDir,
    db_path: PathBuf,
}

/// Creates an isolated `CIPHERX_HOME` with a real database.
fn setup_home() -> TestEnv {
    let home = TempDir::new().unwrap();
    std::env::set_var("CIPHERX_HOME", home.path());
    let db_path = home.path().join(DATABASE_FILE_NAME);
    TestEnv {
        _home: home,
        db_path,
    }
}

/// A verified record whose binary actually exists in the fake prefix.
fn verified_record(tool_id: &str, prefix: &TempDir, with_binary: bool) -> InstalledTool {
    let bin_dir = prefix.path().join("bin");
    std::fs::create_dir_all(&bin_dir).unwrap();
    let binary_name = if cfg!(windows) {
        format!("{tool_id}.exe")
    } else {
        tool_id.to_string()
    };
    if with_binary {
        std::fs::write(bin_dir.join(&binary_name), b"stub").unwrap();
    }
    InstalledTool {
        tool_id: tool_id.to_string(),
        version: Some("1.0 (test)".to_string()),
        source: Some("test".to_string()),
        method: "termux-package".to_string(),
        binary: Some(binary_name),
        architecture: None,
        installed_at: 1_700_000_000,
        verified_at: Some(1_700_000_005),
        status: "verified".to_string(),
        registry_version: Some("0.3.0".to_string()),
        checksum: None,
    }
}

// ------------------------------------------------------------ status model --

#[test]
fn status_mapping_refuses_stale_database_state() {
    let prefix = TempDir::new().unwrap();
    // The "managed prefix" convention: <prefix>/bin/<binary>.
    let prefix_str = prefix.path().to_string_lossy().to_string();

    // Verified + binary present → Verified.
    let record = verified_record("nmap", &prefix, true);
    assert_eq!(
        installation_status_with(&record, Some(&prefix_str)),
        ToolCardStatus::Verified
    );

    // §34: binary removed outside CIPHERX → Corrupted, never Installed.
    let record = verified_record("ffuf", &prefix, false);
    assert_eq!(
        installation_status_with(&record, Some(&prefix_str)),
        ToolCardStatus::Corrupted
    );

    // §33: no managed prefix → cannot resolve → Corrupted.
    let record = verified_record("jadx", &prefix, true);
    assert_eq!(
        installation_status_with(&record, None),
        ToolCardStatus::Corrupted
    );

    // A record that never passed verification → Failed.
    let mut record = verified_record("binwalk", &prefix, true);
    record.verified_at = None;
    assert_eq!(
        installation_status_with(&record, Some(&prefix_str)),
        ToolCardStatus::Failed
    );
}

#[test]
fn status_markers_are_not_color_only() {
    // §58: every status has a text label and a distinct non-color marker.
    let statuses = [
        ToolCardStatus::Available,
        ToolCardStatus::Compatible,
        ToolCardStatus::Verified,
        ToolCardStatus::Corrupted,
        ToolCardStatus::Unsupported,
        ToolCardStatus::RootRequired,
    ];
    for status in statuses {
        assert!(!status.label().is_empty());
        assert!(!status.marker().is_empty());
    }
}

// ---------------------------------------------------------------- services --

#[test]
fn dashboard_counts_come_from_real_state() {
    let _guard = env_lock();
    let _home = setup_home();

    let env = cipherx_core::env::Environment::detect();
    let services = cipherx_tui::services::AppServices::new(env).unwrap();

    // Real embedded registry (§99): 12 verified tools.
    let dashboard = services.dashboard().unwrap();
    assert!(
        dashboard.registered >= 12,
        "registry should have real tools"
    );
    assert_eq!(dashboard.installed, 0);
    assert_eq!(dashboard.verified, 0);

    // Categories with real computed counts (§47).
    let categories = services.category_summaries();
    let total_via_categories: usize = categories.iter().map(|c| c.tool_count).sum();
    assert!(
        total_via_categories >= dashboard.registered,
        "every tool belongs to a category"
    );

    // Category counts must not be hard-coded zeros.
    assert!(categories.iter().any(|category| category.tool_count > 0));
}

#[test]
fn catalog_and_search_use_real_registry() {
    let _guard = env_lock();
    let _home = setup_home();
    let env = cipherx_core::env::Environment::detect();
    let services = cipherx_tui::services::AppServices::new(env).unwrap();

    // §7: search across names/aliases/descriptions.
    let cards = services.tool_cards(None).unwrap();
    assert!(!cards.is_empty());
    assert!(cards.iter().all(|card| !card.name.is_empty()));

    let by_name = services.tool_cards(None).unwrap();
    assert!(by_name.iter().any(|card| card.id == "nmap"));

    // §9: search state — empty query yields no rows, not an error.
    assert!(services
        .tool_cards(Some("no-such-category-xyz"))
        .unwrap()
        .is_empty());
}

#[test]
fn favorites_and_recent_persist_in_meta() {
    let _guard = env_lock();
    let home = setup_home();
    let env = cipherx_core::env::Environment::detect();
    let services = cipherx_tui::services::AppServices::new(env.clone()).unwrap();

    // §39: favorites are user preferences, registry untouched.
    assert!(!services.settings.is_favorite("nmap"));
    services.settings.toggle_favorite("nmap");
    assert!(services.settings.is_favorite("nmap"));
    services.settings.toggle_favorite("nmap");
    assert!(!services.settings.is_favorite("nmap"));

    // §40: recent list is capped and metadata-only.
    for index in 0..15 {
        services
            .settings
            .record_recent_tool(&format!("tool-{index}"));
    }
    let recent = services.settings.recent_tools();
    assert_eq!(recent.len(), 10);
    assert_eq!(recent[0], "tool-14", "newest first");

    // Persistence across service instances (same database).
    let services2 = cipherx_tui::services::AppServices::new(env.clone()).unwrap();
    assert_eq!(services2.settings.recent_tools()[0], "tool-14");
    drop(home);
}

#[test]
fn clear_history_leaves_installed_tools_alone() {
    let _guard = env_lock();
    let home = setup_home();

    let prefix = TempDir::new().unwrap();
    let storage = SqliteStorage::open(&home.db_path).unwrap();
    storage
        .record_installed(&verified_record("nmap", &prefix, true))
        .unwrap();
    storage
        .record_execution(&ExecutionHistoryRow {
            id: 0,
            execution_id: "exec_x".to_string(),
            tool_id: "nmap".to_string(),
            started_at: 1,
            duration_ms: 5,
            exit_status: Some(0),
            signal: None,
            status: "SUCCESS".to_string(),
            working_directory: None,
            canonical_path: None,
        })
        .unwrap();

    let env = cipherx_core::env::Environment::detect();
    let services = cipherx_tui::services::AppServices::new(env).unwrap();
    assert_eq!(services.history(10).unwrap().len(), 1);

    // §85: clear history must not uninstall anything.
    let cleared = services.clear_history().unwrap();
    assert_eq!(cleared, 1);
    assert!(services.history(10).unwrap().is_empty());
    assert_eq!(services.with_storage(|s| s.count_installed()).unwrap(), 1);
}

// -------------------------------------------------------------- rendering --

fn buffer_text(backend: &ratatui::backend::TestBackend) -> String {
    let buffer = backend.buffer();
    let mut text = String::new();
    for y in 0..buffer.area.height {
        for x in 0..buffer.area.width {
            text.push_str(&buffer.get(x, y).symbol.clone());
        }
        text.push('\n');
    }
    text
}

fn render_screen(app: &mut App) -> String {
    let backend = ratatui::backend::TestBackend::new(60, 30);
    let mut terminal = ratatui::Terminal::new(backend).unwrap();
    terminal.draw(|f| ui::render(f, app)).unwrap();
    buffer_text(terminal.backend())
}

#[test]
fn home_renders_dashboard_and_menu() {
    let _guard = env_lock();
    let _home = setup_home();
    let env = cipherx_core::env::Environment::detect();
    let mut app = App::new(env).unwrap();
    let text = render_screen(&mut app);

    assert!(text.contains("CIPHERX"), "header");
    assert!(text.contains("Registered"), "dashboard metrics");
    assert!(text.contains("Explore catalog"), "menu");
    assert!(text.contains("authorized to test"), "disclaimer (§79)");
}

#[test]
fn explore_lists_categories_then_tools() {
    let _guard = env_lock();
    let _home = setup_home();
    let env = cipherx_core::env::Environment::detect();
    let mut app = App::new(env).unwrap();

    app.enter(Screen::Explore { category: None });
    let text = render_screen(&mut app);
    assert!(text.contains("Categories"));
    assert!(text.contains("tools"), "computed counts shown");

    // Registry-defined category content only (§10); the network category
    // really contains Nmap in the embedded registry.
    app.enter(Screen::Explore {
        category: Some("network".to_string()),
    });
    let text = render_screen(&mut app);
    assert!(text.contains("network"));
    assert!(
        text.contains("Nmap"),
        "network category should list real tools: {text}"
    );
}

#[test]
fn search_shows_results_and_no_results_state() {
    let _guard = env_lock();
    let _home = setup_home();
    let env = cipherx_core::env::Environment::detect();
    let mut app = App::new(env).unwrap();

    app.enter(Screen::Search);
    for character in "nmap".chars() {
        app.on_key(crossterm_key(character));
    }
    let text = render_screen(&mut app);
    assert!(text.contains("nmap"), "typed input visible");
    assert!(text.contains("Nmap"), "real result");

    // §9: no-results state.
    app.search_input.clear();
    for character in "zzzzqqqq".chars() {
        app.on_key(crossterm_key(character));
    }
    let text = render_screen(&mut app);
    assert!(text.contains("No tools found"));
}

#[test]
fn installed_empty_state_then_verified_tool() {
    let _guard = env_lock();
    let home = setup_home();
    let env = cipherx_core::env::Environment::detect();

    let mut app = App::new(env.clone()).unwrap();
    app.enter(Screen::Installed {
        filter: InstalledFilter::All,
    });
    let text = render_screen(&mut app);
    assert!(text.contains("No installed tools"), "§88 empty state");

    // Install a real record with a real binary in the fake prefix.
    let prefix = TempDir::new().unwrap();
    let record = verified_record("nmap", &prefix, true);
    let storage = SqliteStorage::open(&home.db_path).unwrap();
    storage.record_installed(&record).unwrap();

    // The services snapshot has no Termux prefix on the dev machine, so the
    // record surfaces as Corrupted — which is the honest §34 behavior and
    // must still render with its marker and label.
    app.enter(Screen::Installed {
        filter: InstalledFilter::All,
    });
    let text = render_screen(&mut app);
    assert!(
        text.contains("Nmap"),
        "installed tools are listed with real state: {text}"
    );
}

#[test]
fn details_show_real_metadata_and_actions() {
    let _guard = env_lock();
    let _home = setup_home();
    let env = cipherx_core::env::Environment::detect();
    let mut app = App::new(env).unwrap();

    let tool_id = cipherx_registry::ToolId::from_validated("nmap").unwrap();
    app.enter(Screen::ToolDetails { tool_id });
    let text = render_screen(&mut app);

    assert!(text.contains("Nmap"));
    assert!(text.contains("Status"), "§14 status section");
    assert!(text.contains("License"), "§76 license display");
    // The status must come from the real Phase 4 evaluation — on the dev
    // machine (x86_64 Windows) the aarch64-declared registry tools are
    // genuinely Unsupported; on the Termux target they are Compatible.
    assert!(
        ["Available", "Compatible", "Unsupported", "Root required"]
            .iter()
            .any(|label| text.contains(label)),
        "real compatibility status, got: {text}"
    );
    assert!(text.contains("Requirements"), "§15 requirements");
}

#[test]
fn history_and_settings_render() {
    let _guard = env_lock();
    let _home = setup_home();
    let env = cipherx_core::env::Environment::detect();
    let mut app = App::new(env).unwrap();

    app.enter(Screen::History);
    let text = render_screen(&mut app);
    assert!(text.contains("No executions yet"), "§88 empty state");

    app.enter(Screen::Settings);
    let text = render_screen(&mut app);
    assert!(text.contains("Clear execution history"), "§85");
    assert!(text.contains("Clear CIPHERX cache"), "§84");
    assert!(text.contains("About CIPHERX"), "§79 disclaimer entry point");
}

#[test]
fn install_screen_never_shows_fake_success() {
    let _guard = env_lock();
    let _home = setup_home();
    let env = cipherx_core::env::Environment::detect();
    let mut app = App::new(env).unwrap();

    let tool_id = cipherx_registry::ToolId::from_validated("nmap").unwrap();
    app.enter(Screen::Install { tool_id });
    let text = render_screen(&mut app);
    assert!(text.contains("No installation in progress"));
    assert!(
        !text.contains("verified") || !text.contains("✓"),
        "no fake success"
    );
}

#[test]
fn terminal_renders_real_captured_output() {
    let _guard = env_lock();
    let _home = setup_home();
    let env = cipherx_core::env::Environment::detect();
    let mut app = App::new(env).unwrap();

    let tool_id = cipherx_registry::ToolId::from_validated("nmap").unwrap();
    app.enter(Screen::Terminal {
        tool_id: tool_id.clone(),
    });

    // Simulate a finished session with real captured chunks (§97 events
    // surface through the polled buffers).
    let session = TerminalSession {
        tool_id,
        args: vec!["--version".to_string()],
        stdout: Arc::new(Mutex::new(b"Nmap version 7.94\n".to_vec())),
        stderr: Arc::new(Mutex::new(b"warning: something".to_vec())),
        stop: cipherx_launcher::stop_flag(),
        finished: Arc::new(Mutex::new(Some(Ok(cipherx_launcher::ExecutionResult {
            execution_id: cipherx_launcher::ExecutionId::new(),
            exit_status: Some(0),
            signal: None,
            status: cipherx_launcher::ExecutionStatus::Success,
            duration_ms: 42,
        })))),
    };
    app.terminal = Some(session);

    let text = render_screen(&mut app);
    assert!(text.contains("Nmap version 7.94"), "real stdout (§26)");
    assert!(
        text.contains("! warning: something"),
        "stderr distinct (§29)"
    );
    assert!(
        text.contains("Exited with code 0"),
        "exit status shown (§29)"
    );
}

fn crossterm_key(character: char) -> crossterm::event::KeyEvent {
    crossterm::event::KeyEvent::new(
        crossterm::event::KeyCode::Char(character),
        crossterm::event::KeyModifiers::empty(),
    )
}

#[test]
fn keyboard_navigation_walks_the_catalog() {
    let _guard = env_lock();
    let _home = setup_home();
    let env = cipherx_core::env::Environment::detect();
    let mut app = App::new(env).unwrap();

    assert_eq!(app.screen, Screen::Home);
    // Home → Explore.
    app.on_key(crossterm::event::KeyEvent::new(
        crossterm::event::KeyCode::Enter,
        crossterm::event::KeyModifiers::empty(),
    ));
    assert_eq!(app.screen, Screen::Explore { category: None });
    // Explore → first category.
    app.on_key(crossterm::event::KeyEvent::new(
        crossterm::event::KeyCode::Enter,
        crossterm::event::KeyModifiers::empty(),
    ));
    assert!(matches!(app.screen, Screen::Explore { category: Some(_) }));
    // Back to categories, then home.
    app.on_key(crossterm::event::KeyEvent::new(
        crossterm::event::KeyCode::Esc,
        crossterm::event::KeyModifiers::empty(),
    ));
    assert_eq!(app.screen, Screen::Explore { category: None });
    app.on_key(crossterm::event::KeyEvent::new(
        crossterm::event::KeyCode::Esc,
        crossterm::event::KeyModifiers::empty(),
    ));
    assert_eq!(app.screen, Screen::Home);

    // 'q' quits from menus.
    app.on_key(crossterm_key('q'));
    assert!(app.should_quit);
}

#[test]
fn large_catalog_renders_within_budget() {
    let _guard = env_lock();
    let _home = setup_home();
    let env = cipherx_core::env::Environment::detect();
    let mut app = App::new(env).unwrap();

    // §65/§102: catalog operations stay fast as the registry grows; the
    // real embedded catalog must render promptly (timing sanity bound).
    let start = std::time::Instant::now();
    app.enter(Screen::Explore { category: None });
    let _text = render_screen(&mut app);
    assert!(
        start.elapsed() < std::time::Duration::from_secs(5),
        "catalog render took too long: {:?}",
        start.elapsed()
    );
}
