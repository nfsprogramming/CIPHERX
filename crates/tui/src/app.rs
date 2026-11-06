//! TUI application state machine (Phase 7 §4, §56).
//!
//! The app owns screen state and translates keyboard events into service
//! calls. Screens render from [`App`]'s projections; all backend work flows
//! through [`crate::services::AppServices`] and the engine crates — the app
//! never spawns processes, installs packages, or parses the registry itself
//! (§94).

use crate::services::{
    AppServices, CategorySummary, InstallProgress, InstallSession, TerminalSession, ToolCard,
    ToolCardStatus, ToolDetailsView, UiError,
};
use cipherx_core::env::{Environment, EnvironmentProvider};
use cipherx_launcher::{engine::LauncherEngine, stop_flag, ExecutionResult, OutputSinks};
use cipherx_registry::{ToolId, ToolRegistry};
use cipherx_storage::{ExecutionHistoryRow, SqliteStorage};
use ratatui::widgets::ListState;
use std::sync::{Arc, Mutex};

/// One screen (Phase 7 §4). Installation and terminal are screens, not
/// popups, because they own long-running background state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Screen {
    Home,
    Explore { category: Option<String> },
    Search,
    Installed { filter: InstalledFilter },
    ToolDetails { tool_id: ToolId },
    Install { tool_id: ToolId },
    Terminal { tool_id: ToolId },
    History,
    Settings,
}

/// Installed-screen filters (§35) — only filters with real data behind them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstalledFilter {
    All,
    Healthy,
    NeedsAttention,
}

impl InstalledFilter {
    pub fn label(&self) -> &'static str {
        match self {
            InstalledFilter::All => "All",
            InstalledFilter::Healthy => "Healthy",
            InstalledFilter::NeedsAttention => "Needs attention",
        }
    }

    fn next(self) -> Self {
        match self {
            InstalledFilter::All => InstalledFilter::Healthy,
            InstalledFilter::Healthy => InstalledFilter::NeedsAttention,
            InstalledFilter::NeedsAttention => InstalledFilter::All,
        }
    }

    fn keeps(&self, status: &ToolCardStatus) -> bool {
        match self {
            InstalledFilter::All => true,
            InstalledFilter::Healthy => *status == ToolCardStatus::Verified,
            InstalledFilter::NeedsAttention => {
                matches!(status, ToolCardStatus::Corrupted | ToolCardStatus::Failed)
            }
        }
    }
}

/// Modal overlays.
#[derive(Debug, Clone)]
pub enum Popup {
    /// Real plan data before installation starts (§68).
    InstallConfirm { tool_id: ToolId },
    /// One execution's metadata (§38).
    HistoryDetail { index: usize },
    /// Errors and outcomes — human-readable messages only (§57).
    Message { title: String, lines: Vec<String> },
}

/// Home menu entries.
pub const HOME_MENU: [&str; 6] = [
    "Explore catalog",
    "Search tools",
    "Installed tools",
    "Execution history",
    "Settings",
    "Quit",
];

/// Settings rows (§80) — only entries with a real backend effect.
pub const SETTINGS_ROWS: [&str; 5] = [
    "Clear execution history",
    "Clear CIPHERX cache",
    "Favorites",
    "Registry information",
    "About CIPHERX",
];

/// The application.
pub struct App {
    pub screen: Screen,
    pub should_quit: bool,
    pub services: AppServices,
    /// Back-navigation stack (§43: simple, predictable).
    nav_stack: Vec<Screen>,

    // overlays
    pub popup: Option<Popup>,

    // list selection states
    pub home_state: ListState,
    pub explore_state: ListState,
    pub catalog_state: ListState,
    pub history_state: ListState,
    pub settings_state: ListState,

    // data caches, rebuilt on screen entry and after state changes (§67)
    pub categories: Vec<CategorySummary>,
    pub tool_rows: Vec<ToolCard>,
    pub history_rows: Vec<ExecutionHistoryRow>,
    pub dashboard: Option<crate::services::Dashboard>,

    // search (§7–§9)
    pub search_input: String,
    pub search_active: bool,

    // details
    pub details: Option<ToolDetailsView>,
    /// Scroll offset into the detail text (§59: long content on small screens).
    pub details_scroll: usize,

    // installation (§19–§22)
    pub install: Option<InstallSession>,

    // terminal (§25–§33)
    pub terminal_args: String,
    pub terminal_args_active: bool,
    pub terminal: Option<TerminalSession>,
    /// Lines kept visible above the newest output; 0 = auto-scroll ON (§33).
    pub terminal_scroll: usize,
    terminal_recent_recorded: bool,

    // transient footer message (§87)
    pub message: Option<String>,
}

impl App {
    pub fn new(env: Environment) -> Result<Self, UiError> {
        let services = AppServices::new(env)?;

        let mut home_state = ListState::default();
        home_state.select(Some(0));
        let mut explore_state = ListState::default();
        explore_state.select(Some(0));
        let mut catalog_state = ListState::default();
        catalog_state.select(Some(0));
        let mut history_state = ListState::default();
        history_state.select(Some(0));
        let mut settings_state = ListState::default();
        settings_state.select(Some(0));

        let mut app = Self {
            screen: Screen::Home,
            should_quit: false,
            services,
            nav_stack: Vec::new(),
            popup: None,
            home_state,
            explore_state,
            catalog_state,
            history_state,
            settings_state,
            categories: Vec::new(),
            tool_rows: Vec::new(),
            history_rows: Vec::new(),
            dashboard: None,
            search_input: String::new(),
            search_active: false,
            details: None,
            details_scroll: 0,
            install: None,
            terminal_args: String::new(),
            terminal_args_active: false,
            terminal: None,
            terminal_scroll: 0,
            terminal_recent_recorded: false,
            message: None,
        };
        app.enter(Screen::Home);
        Ok(app)
    }

    // ------------------------------------------------------ navigation --

    /// Pushes the current screen and enters a new one.
    fn navigate_to(&mut self, screen: Screen) {
        let current = self.screen.clone();
        self.nav_stack.push(current);
        self.enter(screen);
    }

    /// Enters a screen, loading its real data (§86: no blank screens).
    pub fn enter(&mut self, screen: Screen) {
        self.screen = screen.clone();
        self.popup = None;
        self.message = None;
        self.search_active = false;
        self.terminal_args_active = false;
        self.reset_selections();

        match &screen {
            Screen::Home => {
                self.dashboard = self.services.dashboard().ok();
            }
            Screen::Explore {
                category: Some(category_id),
            } => {
                self.categories = self.services.category_summaries();
                self.tool_rows = self
                    .services
                    .tool_cards(Some(category_id))
                    .unwrap_or_default();
            }
            Screen::Explore { category: None } => {
                self.categories = self.services.category_summaries();
            }
            Screen::Search => {
                self.search_active = true;
                self.run_search();
            }
            Screen::Installed { .. } => {
                self.refresh_installed();
            }
            Screen::ToolDetails { tool_id } => {
                self.details = self.services.tool_details(tool_id).ok();
            }
            Screen::Install { .. } | Screen::Terminal { .. } => {}
            Screen::History => {
                self.history_rows = self.services.history(100).unwrap_or_default();
            }
            Screen::Settings => {}
        }
    }

    fn reset_selections(&mut self) {
        for state in [
            &mut self.explore_state,
            &mut self.catalog_state,
            &mut self.history_state,
            &mut self.settings_state,
        ] {
            state.select(Some(0));
        }
    }

    /// Navigates one level back (§43): pop the stack, Home when empty.
    fn go_back(&mut self) {
        match self.nav_stack.pop() {
            Some(previous) => self.enter(previous),
            None => self.enter(Screen::Home),
        }
    }

    // ---------------------------------------------------------- events --

    /// Handles one key press.
    pub fn on_key(&mut self, key: crossterm::event::KeyEvent) {
        // Popups own input first (§68, §38, §57).
        if let Some(popup) = self.popup.clone() {
            self.on_popup_key(key, popup);
            return;
        }

        // Text input modes capture printable keys (§8 search, §25 args line).
        if self.search_active {
            self.on_search_key(key);
            return;
        }
        if self.terminal_args_active {
            self.on_terminal_args_key(key);
            return;
        }

        match key.code {
            crossterm::event::KeyCode::Char('q') | crossterm::event::KeyCode::Char('Q') => {
                self.should_quit = true;
            }
            crossterm::event::KeyCode::Esc => self.go_back(),
            crossterm::event::KeyCode::PageUp => self.move_selection(-10),
            crossterm::event::KeyCode::PageDown => self.move_selection(10),
            crossterm::event::KeyCode::Up => self.move_selection(-1),
            crossterm::event::KeyCode::Down => self.move_selection(1),
            crossterm::event::KeyCode::Char('k') => self.move_selection(-1),
            crossterm::event::KeyCode::Char('j') => self.move_selection(1),
            crossterm::event::KeyCode::Enter => self.on_enter(),
            crossterm::event::KeyCode::Char('i') | crossterm::event::KeyCode::Char('I') => {
                self.request_install()
            }
            crossterm::event::KeyCode::Char('r') | crossterm::event::KeyCode::Char('R') => {
                self.request_run()
            }
            crossterm::event::KeyCode::Char('f') | crossterm::event::KeyCode::Char('F') => {
                self.cycle_filter_or_favorite()
            }
            crossterm::event::KeyCode::Char('s') | crossterm::event::KeyCode::Char('S') => {
                self.request_stop()
            }
            crossterm::event::KeyCode::Char('x') | crossterm::event::KeyCode::Char('X') => {
                self.request_clear()
            }
            _ => {}
        }
    }

    fn on_popup_key(&mut self, key: crossterm::event::KeyEvent, popup: Popup) {
        match popup {
            Popup::InstallConfirm { tool_id } => match key.code {
                crossterm::event::KeyCode::Esc => self.popup = None,
                crossterm::event::KeyCode::Enter => {
                    self.popup = None;
                    self.start_install(tool_id);
                }
                _ => {}
            },
            Popup::Message { .. } => {
                if matches!(
                    key.code,
                    crossterm::event::KeyCode::Esc
                        | crossterm::event::KeyCode::Enter
                        | crossterm::event::KeyCode::Char(' ')
                ) {
                    self.popup = None;
                }
            }
            Popup::HistoryDetail { .. } => {
                if matches!(
                    key.code,
                    crossterm::event::KeyCode::Esc | crossterm::event::KeyCode::Enter
                ) {
                    self.popup = None;
                }
            }
        }
    }

    fn on_search_key(&mut self, key: crossterm::event::KeyEvent) {
        match key.code {
            crossterm::event::KeyCode::Esc => {
                if self.search_input.is_empty() {
                    self.search_active = false;
                    self.go_back();
                } else {
                    self.search_input.clear();
                    self.run_search();
                }
            }
            crossterm::event::KeyCode::Enter => self.open_selected_tool(),
            crossterm::event::KeyCode::Backspace => {
                self.search_input.pop();
                self.run_search();
            }
            crossterm::event::KeyCode::Up => self.move_selection(-1),
            crossterm::event::KeyCode::Down => self.move_selection(1),
            crossterm::event::KeyCode::Char(character)
                if key.modifiers.is_empty()
                    || key.modifiers == crossterm::event::KeyModifiers::SHIFT =>
            {
                self.search_input.push(character);
                // Local registry search is cheap; results update per
                // keystroke over the embedded catalog (§8, §66).
                self.run_search();
            }
            _ => {}
        }
    }

    fn on_terminal_args_key(&mut self, key: crossterm::event::KeyEvent) {
        match key.code {
            crossterm::event::KeyCode::Esc => self.terminal_args_active = false,
            crossterm::event::KeyCode::Enter => {
                self.terminal_args_active = false;
                self.launch_terminal();
            }
            crossterm::event::KeyCode::Backspace => {
                self.terminal_args.pop();
            }
            crossterm::event::KeyCode::Char(character)
                if key.modifiers.is_empty()
                    || key.modifiers == crossterm::event::KeyModifiers::SHIFT =>
            {
                self.terminal_args.push(character);
            }
            _ => {}
        }
    }

    fn move_selection(&mut self, delta: i32) {
        let step = delta.unsigned_abs() as usize;
        // Scrolling streamed output freezes auto-scroll (§33).
        if matches!(self.screen, Screen::Terminal { .. })
            && self
                .terminal
                .as_ref()
                .is_some_and(|session| !session.is_finished())
        {
            if delta < 0 {
                self.terminal_scroll = self.terminal_scroll.saturating_add(step);
            } else {
                self.terminal_scroll = self.terminal_scroll.saturating_sub(step);
            }
            return;
        }
        // Detail text scrolls instead of list-moving (§59: long content).
        if matches!(self.screen, Screen::ToolDetails { .. }) {
            self.details_scroll = if delta < 0 {
                self.details_scroll.saturating_sub(step)
            } else {
                self.details_scroll.saturating_add(step)
            };
            return;
        }

        let (state, length) = self.active_list();
        if length == 0 {
            return;
        }
        if let Some(selected) = state.selected() {
            let next = if delta < 0 {
                selected.saturating_sub(delta.unsigned_abs() as usize)
            } else {
                (selected + delta as usize).min(length - 1)
            };
            state.select(Some(next.min(length - 1)));
        } else {
            state.select(Some(0));
        }
    }

    /// The list relevant to the current screen, with its row count.
    fn active_list(&mut self) -> (&mut ListState, usize) {
        match &self.screen {
            Screen::Home => (&mut self.home_state, HOME_MENU.len()),
            Screen::Explore { category: None } => (&mut self.explore_state, self.categories.len()),
            Screen::Explore { category: Some(_) } => {
                (&mut self.catalog_state, self.tool_rows.len())
            }
            Screen::Search => (&mut self.catalog_state, self.tool_rows.len()),
            Screen::Installed { .. } => (&mut self.catalog_state, self.tool_rows.len()),
            Screen::History => (&mut self.history_state, self.history_rows.len()),
            Screen::Settings => (&mut self.settings_state, SETTINGS_ROWS.len()),
            _ => (&mut self.catalog_state, 0),
        }
    }

    fn on_enter(&mut self) {
        match self.screen.clone() {
            Screen::Home => {
                let selected = self.home_state.selected().unwrap_or(0);
                match selected {
                    0 => self.navigate_to(Screen::Explore { category: None }),
                    1 => self.navigate_to(Screen::Search),
                    2 => self.navigate_to(Screen::Installed {
                        filter: InstalledFilter::All,
                    }),
                    3 => self.navigate_to(Screen::History),
                    4 => self.navigate_to(Screen::Settings),
                    _ => self.should_quit = true,
                }
            }
            Screen::Explore { category: None } => {
                let selected = self.explore_state.selected().unwrap_or(0);
                if let Some(category) = self.categories.get(selected).cloned() {
                    self.tool_rows = self
                        .services
                        .tool_cards(Some(&category.id))
                        .unwrap_or_default();
                    self.navigate_to(Screen::Explore {
                        category: Some(category.id),
                    });
                }
            }
            Screen::Explore { category: Some(_) } | Screen::Search | Screen::Installed { .. } => {
                self.open_selected_tool()
            }
            Screen::History => {
                let selected = self.history_state.selected().unwrap_or(0);
                if selected < self.history_rows.len() {
                    self.popup = Some(Popup::HistoryDetail { index: selected });
                }
            }
            Screen::Settings => self.activate_setting(),
            _ => {}
        }
    }

    fn open_selected_tool(&mut self) {
        let selected = self.catalog_state.selected().unwrap_or(0);
        if let Some(card) = self.tool_rows.get(selected) {
            if let Ok(tool_id) = ToolId::from_validated(&card.id) {
                self.navigate_to(Screen::ToolDetails { tool_id });
            }
        }
    }

    fn activate_setting(&mut self) {
        let selected = self.settings_state.selected().unwrap_or(0);
        match selected {
            0 => match self.services.clear_history() {
                Ok(count) => {
                    self.message = Some(format!("Cleared {count} execution history entries."))
                }
                Err(error) => self.message = Some(format!("Could not clear history: {error}")),
            },
            1 => match self.services.clear_cache() {
                Ok(count) => self.message = Some(format!("Removed {count} cache entries.")),
                Err(error) => self.message = Some(format!("Could not clear cache: {error}")),
            },
            2 => {
                let favorites = self.services.settings.favorites();
                self.popup = Some(Popup::Message {
                    title: "Favorites".to_string(),
                    lines: if favorites.is_empty() {
                        vec![
                            "No favorites yet.".to_string(),
                            "Press 'f' on a tool's detail screen to favorite it.".to_string(),
                        ]
                    } else {
                        favorites
                    },
                });
            }
            3 => {
                self.popup = Some(Popup::Message {
                    title: "Registry".to_string(),
                    lines: vec![
                        format!("Version: {}", self.services.registry_version()),
                        format!("Tools: {}", self.services.registry.count()),
                        "The catalog is embedded and validated at startup.".to_string(),
                    ],
                });
            }
            _ => {
                self.popup = Some(Popup::Message {
                    title: "About CIPHERX".to_string(),
                    lines: vec![
                        format!("CIPHERX {}", cipherx_core::VERSION),
                        "Unified Mobile Cybersecurity Workbench.".to_string(),
                        "Intended for authorized security testing, education,".to_string(),
                        "research, and defensive administration.".to_string(),
                        "Only use tools against systems you own or are".to_string(),
                        "explicitly authorized to test.".to_string(),
                    ],
                });
            }
        }
    }

    // ------------------------------------------------------ data loading --

    fn refresh_installed(&mut self) {
        let filter = match &self.screen {
            Screen::Installed { filter } => *filter,
            _ => InstalledFilter::All,
        };
        let all = self.services.installed_cards().unwrap_or_default();
        self.tool_rows = all
            .into_iter()
            .filter(|card| filter.keeps(&card.status))
            .collect();
        self.catalog_state.select(Some(0));
    }

    fn run_search(&mut self) {
        let query = self.search_input.trim().to_string();
        self.tool_rows.clear();
        if query.is_empty() {
            return;
        }
        if let Ok(hits) = self.services.registry.search(&query) {
            self.tool_rows = hits
                .into_iter()
                .take(50)
                .filter_map(|hit| {
                    let entry = self.services.registry.get(&hit.definition.id).ok()?;
                    Some(self.services.tool_card(entry, None))
                })
                .collect();
        }
        self.catalog_state.select(Some(0));
    }

    // ------------------------------------------------------ installation --

    /// Opens the confirmation dialog with real plan metadata (§68).
    fn request_install(&mut self) {
        let Screen::ToolDetails { tool_id } = &self.screen else {
            return;
        };
        let Some(details) = &self.details else {
            return;
        };
        // §71: never offer install for unsupported tools.
        if matches!(
            details.status,
            ToolCardStatus::Unsupported | ToolCardStatus::Incompatible
        ) {
            let mut lines = vec![
                "This tool is not compatible with this environment.".to_string(),
                String::new(),
            ];
            lines.extend(details.compatibility_reasons.iter().cloned());
            self.popup = Some(Popup::Message {
                title: "Not compatible".to_string(),
                lines,
            });
            return;
        }
        self.popup = Some(Popup::InstallConfirm {
            tool_id: tool_id.clone(),
        });
    }

    /// Runs the real Phase 5 engine on a background thread (§19, §94).
    fn start_install(&mut self, tool_id: ToolId) {
        if self
            .install
            .as_ref()
            .is_some_and(|session| !session.is_finished())
        {
            // §73: one installation at a time.
            self.message = Some("An installation is already in progress.".to_string());
            self.enter(Screen::Install { tool_id });
            return;
        }

        let progress = Arc::new(Mutex::new(InstallProgress::default()));
        let thread_progress = Arc::clone(&progress);
        let tool_id_for_thread = tool_id.clone();
        let registry_version = self.services.registry_version().to_string();

        std::thread::spawn(move || {
            // §98: InstallationStarted.
            set_progress(&thread_progress, |progress| {
                progress.current = "Preparing".to_string();
            });

            let outcome: Result<String, String> = run_install(
                tool_id_for_thread,
                registry_version,
                Arc::clone(&thread_progress),
            );

            set_progress(&thread_progress, |progress| {
                progress.finished = Some(outcome);
            });
        });

        self.install = Some(InstallSession {
            tool_id: tool_id.clone(),
            progress,
        });
        self.enter(Screen::Install { tool_id });
    }

    /// Polls background sessions each frame (§67: UI updates without a
    /// restart once installation or execution state changes).
    pub fn tick(&mut self) {
        if let Some(session) = &self.install {
            if session.is_finished() {
                let finished = session.snapshot().finished;
                let tool_id = session.tool_id.clone();
                if let Some(Ok(summary)) = finished {
                    self.message = Some(summary);
                }
                self.install = None;
                self.enter(Screen::ToolDetails { tool_id });
                return;
            }
        }

        if let Some(session) = &self.terminal {
            if session.is_finished() && !self.terminal_recent_recorded {
                // §40: recent tools, metadata-only.
                self.services
                    .settings
                    .record_recent_tool(&session.tool_id.to_string());
                self.terminal_recent_recorded = true;
            }
        }
    }

    // ---------------------------------------------------------- execution --

    /// Opens the terminal screen for a tool (§25).
    fn request_run(&mut self) {
        let Screen::ToolDetails { tool_id } = &self.screen else {
            return;
        };
        let Some(details) = &self.details else {
            return;
        };
        // §23: run only a verified installation (Phase 6 re-verifies anyway).
        if details.status != ToolCardStatus::Verified {
            self.popup = Some(Popup::Message {
                title: "Cannot run".to_string(),
                lines: vec![
                    format!("Status: {}", details.status.label()),
                    "Install and verify the tool before running it.".to_string(),
                ],
            });
            return;
        }
        self.terminal_args.clear();
        self.terminal_args_active = true;
        self.terminal_scroll = 0;
        self.navigate_to(Screen::Terminal {
            tool_id: tool_id.clone(),
        });
    }

    /// Spawns the real binary through the Phase 6 engine with captured
    /// output (§23, §26, §27: argv only, no shell).
    fn launch_terminal(&mut self) {
        let Screen::Terminal { tool_id } = &self.screen else {
            return;
        };
        let tool_id = tool_id.clone();
        let args = split_args(&self.terminal_args);

        let sinks = OutputSinks::default();
        let stop = stop_flag();
        let session = TerminalSession {
            tool_id: tool_id.clone(),
            args: args.clone(),
            stdout: Arc::clone(&sinks.stdout),
            stderr: Arc::clone(&sinks.stderr),
            stop: Arc::clone(&stop),
            finished: Arc::new(Mutex::new(None)),
        };

        let thread_tool_id = tool_id.clone();
        let thread_args = args.clone();
        let thread_env = self.services.env.clone();
        let finished_slot = Arc::clone(&session.finished);
        let thread_sinks = sinks;

        std::thread::spawn(move || {
            let outcome = (|| -> Result<ExecutionResult, String> {
                let db_path =
                    cipherx_core::paths::database_path().map_err(|error| error.to_string())?;
                let storage = SqliteStorage::open(&db_path).map_err(|error| error.to_string())?;
                let engine = LauncherEngine::new(storage, Box::new(FixedEnvProvider(thread_env)));
                let plan = engine
                    .plan_tool(&thread_tool_id, &thread_args)
                    .map_err(|failure| failure.message())?;
                engine
                    .launch_with(&plan, Some(&thread_sinks), Some(&stop))
                    .map_err(|error| error.to_string())
            })();

            match finished_slot.lock() {
                Ok(mut slot) => *slot = Some(outcome),
                Err(poisoned) => *poisoned.into_inner() = Some(outcome),
            }
        });

        self.terminal = Some(session);
        self.terminal_scroll = 0;
        self.terminal_recent_recorded = false;
    }

    /// §31: stop terminates only the CIPHERX-owned execution.
    fn request_stop(&mut self) {
        if let Some(session) = &self.terminal {
            if !session.is_finished() {
                session
                    .stop
                    .store(true, std::sync::atomic::Ordering::SeqCst);
                self.message = Some("Stopping…".to_string());
            }
        }
    }

    /// 'x': context-dependent clear — terminal view only (§30).
    fn request_clear(&mut self) {
        if let Screen::Terminal { .. } = &self.screen {
            if let Some(session) = &self.terminal {
                if let Ok(mut stdout) = session.stdout.lock() {
                    stdout.clear();
                }
                if let Ok(mut stderr) = session.stderr.lock() {
                    stderr.clear();
                }
            }
        }
    }

    /// 'f': installed-screen filter cycling; favorite toggle on details (§39).
    fn cycle_filter_or_favorite(&mut self) {
        match &self.screen {
            Screen::Installed { filter } => {
                let filter = filter.next();
                self.enter(Screen::Installed { filter });
            }
            Screen::ToolDetails { tool_id } => {
                self.services.settings.toggle_favorite(&tool_id.to_string());
                self.message = Some("Favorite toggled.".to_string());
            }
            _ => {}
        }
    }
}

/// The installation pipeline on the background thread (§96: UI → service →
/// engines → events → UI state updates).
fn run_install(
    tool_id: ToolId,
    registry_version: String,
    thread_progress: Arc<Mutex<InstallProgress>>,
) -> Result<String, String> {
    let definition = {
        let mut registry = cipherx_registry::InMemoryRegistry::new();
        registry.load().map_err(|error| error.to_string())?;
        registry
            .get_definition(&tool_id)
            .map_err(|error| error.to_string())?
            .clone()
    };
    let snapshot = cipherx_compatibility::EnvironmentSnapshot::detect();
    let compat = cipherx_compatibility::CompatibilityEngine.evaluate(&snapshot, &definition);

    // §21: gate refusals surface as the failure reason — never success.
    if !matches!(
        compat.status,
        cipherx_compatibility::CompatibilityStatus::Ready
            | cipherx_compatibility::CompatibilityStatus::Limited
    ) {
        let mut lines = vec![format!("Status: {}", compat.status.as_str())];
        lines.extend(compat.reasons.iter().map(|reason| reason.message.clone()));
        return Err(lines.join("\n"));
    }

    let base = cipherx_core::paths::cipherx_home().map_err(|error| error.to_string())?;
    let db_path = cipherx_core::paths::database_path().map_err(|error| error.to_string())?;
    let storage = SqliteStorage::open(&db_path).map_err(|error| error.to_string())?;
    let runner = cipherx_installer::runner::SystemRunner;
    let engine = cipherx_installer::engine::InstallEngine {
        runner: &runner,
        base: &base,
        registry_version: &registry_version,
        storage: Some(&storage),
        clock: unix_clock,
    };
    let options = cipherx_installer::engine::InstallOptions {
        dry_run: false,
        assume_yes: true,
    };

    let result = engine.install(
        &definition,
        &compat,
        &snapshot,
        &options,
        &mut |event| match event {
            cipherx_installer::engine::InstallEvent::Step { label, .. } => {
                set_progress(&thread_progress, |progress| {
                    progress.current = label.clone();
                });
            }
            cipherx_installer::engine::InstallEvent::StagePass { label } => {
                // §20: real stage completions only.
                set_progress(&thread_progress, |progress| {
                    progress.stages.push(label.clone());
                    progress.current.clear();
                });
            }
            cipherx_installer::engine::InstallEvent::StageFail { label } => {
                set_progress(&thread_progress, |progress| {
                    progress.current = format!("{label} failed");
                });
            }
            cipherx_installer::engine::InstallEvent::Info { message } => {
                set_progress(&thread_progress, |progress| {
                    progress.current = message;
                });
            }
            cipherx_installer::engine::InstallEvent::Plan { .. } => {}
        },
    );

    match result {
        Ok(outcome) => {
            if outcome.verified {
                // §92: only now is the tool "installed".
                Ok(format!(
                    "{} installed and verified ({}).",
                    outcome.tool_id, outcome.method
                ))
            } else {
                Err("Installation finished but verification did not pass.".to_string())
            }
        }
        Err(cipherx_installer::engine::InstallError::Blocked(blocked)) => {
            let mut lines = vec![blocked.message.clone()];
            lines.extend(blocked.reasons.iter().cloned());
            Err(lines.join("\n"))
        }
        Err(cipherx_installer::engine::InstallError::Failed(failed)) => Err(failed.message),
    }
}

/// Applies a mutation to the shared install progress, surviving poisoning.
fn set_progress(progress: &Mutex<InstallProgress>, f: impl FnOnce(&mut InstallProgress)) {
    match progress.lock() {
        Ok(mut guard) => f(&mut guard),
        Err(poisoned) => f(&mut poisoned.into_inner()),
    }
}

fn unix_clock() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_secs() as i64)
        .unwrap_or_default()
}

/// Environment provider used by the terminal thread.
#[derive(Debug, Clone)]
struct FixedEnvProvider(Environment);

impl EnvironmentProvider for FixedEnvProvider {
    fn environment(&self) -> Environment {
        self.0.clone()
    }
}

/// Splits the terminal argument line into argv (Phase 7 §27).
///
/// This is a splitter, not a shell: double-quoted sections keep spaces as
/// literal content, and no expansion, substitution, or interpretation of any
/// kind takes place. `$`, backticks, `;`, `|` are inert data.
pub fn split_args(input: &str) -> Vec<String> {
    let mut args = Vec::new();
    let mut current = String::new();
    let mut in_quotes = false;
    let mut started = false;

    for character in input.chars() {
        match character {
            '"' => {
                in_quotes = !in_quotes;
                started = true;
            }
            ' ' | '\t' if !in_quotes => {
                if started {
                    args.push(std::mem::take(&mut current));
                    started = false;
                }
            }
            other => {
                current.push(other);
                started = true;
            }
        }
    }
    if started {
        args.push(current);
    }
    args
}

/// Renders `started_at` (Unix seconds) as a compact human offset (§36).
pub fn relative_time(started_at: i64, now_secs: i64) -> String {
    let delta = (now_secs - started_at).max(0);
    match delta {
        0..=59 => format!("{delta}s ago"),
        60..=3599 => format!("{}m ago", delta / 60),
        3600..=86399 => format!("{}h ago", delta / 3600),
        _ => format!("{}d ago", delta / 86400),
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use super::*;

    #[test]
    fn split_args_is_not_a_shell() {
        assert_eq!(split_args("--version"), vec!["--version".to_string()]);
        // Quoted sections keep spaces as literal data.
        assert_eq!(
            split_args("scan \"target 1 2\" --fast"),
            vec![
                "scan".to_string(),
                "target 1 2".to_string(),
                "--fast".to_string()
            ]
        );
        // Shell metacharacters are inert text (§27).
        assert_eq!(
            split_args("$(touch /tmp/x); `id` | rm -rf /"),
            vec![
                "$(touch".to_string(),
                "/tmp/x);".to_string(),
                "`id`".to_string(),
                "|".to_string(),
                "rm".to_string(),
                "-rf".to_string(),
                "/".to_string()
            ]
        );
        // Adjacent quotes collapse into one empty-ish argument boundary.
        assert_eq!(split_args(""), Vec::<String>::new());
    }

    #[test]
    fn relative_time_units() {
        assert_eq!(relative_time(100, 130), "30s ago");
        assert_eq!(relative_time(100, 700), "10m ago");
        assert_eq!(relative_time(100, 7300), "2h ago");
        assert_eq!(relative_time(100, 900_000), "10d ago");
    }

    #[test]
    fn installed_filter_keeps_the_right_rows() {
        assert!(InstalledFilter::All.keeps(&ToolCardStatus::Corrupted));
        assert!(!InstalledFilter::Healthy.keeps(&ToolCardStatus::Corrupted));
        assert!(InstalledFilter::NeedsAttention.keeps(&ToolCardStatus::Failed));
        assert!(!InstalledFilter::NeedsAttention.keeps(&ToolCardStatus::Verified));
        assert_eq!(InstalledFilter::All.next(), InstalledFilter::Healthy);
    }

    #[test]
    fn menus_are_stable() {
        assert_eq!(HOME_MENU.len(), 6);
        assert_eq!(SETTINGS_ROWS.len(), 5);
    }
}
