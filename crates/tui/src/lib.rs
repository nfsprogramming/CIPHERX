//! CIPHERX TUI — the Phase 7 catalog & user experience (§1–§4).
//!
//! `start` owns the terminal: raw mode, alternate screen, the event loop
//! (draw → poll input → app tick → repeat, so streamed tool output appears
//! live, §25/§33), and teardown on exit. All logic lives in [`app`] and
//! [`services`]; rendering in [`ui`].

pub mod app;
pub mod services;
pub mod ui;

use crate::app::App;
use cipherx_core::env::Environment;
use crossterm::{
    event::{self, DisableMouseCapture, EnableMouseCapture, Event, KeyCode, KeyEventKind},
    execute,
    terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen},
};
use ratatui::{backend::CrosstermBackend, Terminal};
use std::{error::Error, io, time::Duration};

/// Frame interval while waiting for input; streamed output is picked up at
/// least this often (§45: never buffer the whole output).
const TICK_MS: u64 = 100;

/// Result of a TUI session. Installation and execution now happen inside the
/// interface (Phase 7), so the only outward action is quitting.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TuiAction {
    Quit,
}

/// Runs the interface until the user quits.
pub fn start(env: &Environment) -> Result<TuiAction, Box<dyn Error>> {
    enable_raw_mode()?;
    let mut stdout = io::stdout();
    execute!(stdout, EnterAlternateScreen, EnableMouseCapture)?;
    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;

    let result = run_app(&mut terminal, env);

    disable_raw_mode()?;
    execute!(
        terminal.backend_mut(),
        LeaveAlternateScreen,
        DisableMouseCapture
    )?;
    terminal.show_cursor()?;

    result?;

    Ok(TuiAction::Quit)
}

fn run_app<B: ratatui::backend::Backend>(
    terminal: &mut Terminal<B>,
    env: &Environment,
) -> Result<(), Box<dyn Error>> {
    let mut app = App::new(env.clone())?;

    loop {
        terminal.draw(|f| ui::render(f, &mut app))?;

        // §45: poll instead of blocking so background engine threads
        // (installation events, streamed tool output) reach the screen.
        if event::poll(Duration::from_millis(TICK_MS))? {
            if let Event::Key(key) = event::read()? {
                // Windows terminals emit Press and Release; act on Press only.
                if key.kind == KeyEventKind::Press {
                    if key.code == KeyCode::Char('c')
                        && key
                            .modifiers
                            .contains(crossterm::event::KeyModifiers::CONTROL)
                    {
                        // Ctrl+C behaves like q — clean teardown, not a crash.
                        app.should_quit = true;
                    } else {
                        app.on_key(key);
                    }
                }
            }
        }

        app.tick();

        if app.should_quit {
            return Ok(());
        }
    }
}
