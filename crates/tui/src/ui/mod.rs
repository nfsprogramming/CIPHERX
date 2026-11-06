//! TUI rendering (Phase 7 §4–§5, §11–§14, §25–§33, §37–§38, §61–§63, §86–§88).
//!
//! Mobile-first single-column layout: a compact header, the screen body, and
//! a one-line hint footer. Status is always conveyed with icon + text +
//! semantic tone — never color alone (§58, §13). Colors come from the
//! semantic token set in [`theme`] (§62); components never hard-code colors.

use crate::app::{App, InstalledFilter, Popup, Screen, HOME_MENU, SETTINGS_ROWS};
use crate::services::ToolCardStatus;
use cipherx_registry::ToolRegistry;
use ratatui::{
    backend::Backend,
    layout::{Constraint, Direction, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Clear, List, ListItem, Paragraph, Wrap},
    Frame,
};

/// Semantic color tokens (§62). Dark graphite aesthetic (§61).
fn tone_style(tone: crate::services::Tone) -> Style {
    match tone {
        crate::services::Tone::Muted => Style::default().fg(Color::DarkGray),
        crate::services::Tone::Text => Style::default().fg(Color::Gray),
        crate::services::Tone::Accent => Style::default().fg(Color::Cyan),
        crate::services::Tone::Success => Style::default().fg(Color::Green),
        crate::services::Tone::Warning => Style::default().fg(Color::Yellow),
        crate::services::Tone::Error => Style::default().fg(Color::Red),
    }
}

fn accent() -> Style {
    Style::default()
        .fg(Color::Cyan)
        .add_modifier(Modifier::BOLD)
}

fn muted() -> Style {
    Style::default().fg(Color::DarkGray)
}

/// Renders the whole frame: header, active screen body, footer, popups.
pub fn render<B: Backend>(f: &mut Frame<B>, app: &mut App) {
    let rows = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(1), // header
            Constraint::Min(1),    // body
            Constraint::Length(1), // footer
        ])
        .split(f.size());

    render_header(f, app, rows[0]);
    render_body(f, app, rows[1]);

    let footer_text = match &app.message {
        Some(message) => Line::from(Span::styled(
            message.clone(),
            tone_style(crate::services::Tone::Warning),
        )),
        None => Line::from(Span::styled(footer_hint(app), muted())),
    };
    let footer = Paragraph::new(footer_text);
    f.render_widget(footer, rows[2]);

    if let Some(popup) = app.popup.clone() {
        render_popup(f, app, &popup);
    }
}

fn footer_hint(app: &App) -> String {
    match &app.screen {
        Screen::Home => "↑/↓ select · Enter open · q quit".to_string(),
        Screen::Search => "type to search · Enter open · Esc clear/back".to_string(),
        Screen::Installed { .. } => {
            format!(
                "↑/↓ select · Enter open · f filter ({}) · Esc back",
                "All/Healthy/Attention"
            )
        }
        Screen::ToolDetails { .. } => {
            "i install · r run · f favorite · ↑/↓ scroll · Esc back".to_string()
        }
        Screen::Install { .. } => "waiting for real installation state · Esc back".to_string(),
        Screen::Terminal { .. } => {
            "type args + Enter run · s stop · x clear · ↑/↓ scroll · Esc back".to_string()
        }
        Screen::History => "Enter details · Esc back".to_string(),
        Screen::Settings => "Enter activate · Esc back".to_string(),
        Screen::Explore { .. } => "↑/↓ select · Enter open · Esc back".to_string(),
    }
}

fn render_header<B: Backend>(f: &mut Frame<B>, app: &App, area: Rect) {
    let environment = format!(
        "{} · {}",
        match app.services.env.environment_kind {
            cipherx_core::env::EnvironmentKind::Termux => "Termux",
            cipherx_core::env::EnvironmentKind::Standard => "Standard",
        },
        app.services.env.architecture
    );
    let line = Line::from(vec![
        Span::styled(" CIPHERX", accent()),
        Span::styled(" — ", muted()),
        Span::styled("Cybersecurity Workbench", muted()),
        Span::styled(format!("  [{environment}]"), muted()),
    ]);
    f.render_widget(Paragraph::new(line), area);
}

// ------------------------------------------------------------------ screens --

fn render_body<B: Backend>(f: &mut Frame<B>, app: &mut App, area: Rect) {
    match app.screen.clone() {
        Screen::Home => render_home(f, app, area),
        Screen::Explore { category } => render_explore(f, app, area, category),
        Screen::Search => render_search(f, app, area),
        Screen::Installed { filter } => render_installed(f, app, area, filter),
        Screen::ToolDetails { .. } => render_details(f, app, area),
        Screen::Install { tool_id } => render_install(f, app, area, &tool_id.to_string()),
        Screen::Terminal { tool_id } => render_terminal(f, app, area, &tool_id.to_string()),
        Screen::History => render_history(f, app, area),
        Screen::Settings => render_settings(f, app, area),
    }
}

/// Home dashboard (§5, §6): real counts only, computed from registry +
/// storage (§91).
fn render_home<B: Backend>(f: &mut Frame<B>, app: &mut App, area: Rect) {
    let (metrics, menu_area, recent_area) = {
        let chunks = Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                Constraint::Length(7), // metrics
                Constraint::Min(3),    // menu
                Constraint::Length(6), // recent
            ])
            .split(area);
        (chunks[0], chunks[1], chunks[2])
    };

    let mut metric_lines: Vec<Line> = Vec::new();
    if let Some(dashboard) = &app.dashboard {
        metric_lines.push(Line::from(vec![
            Span::styled("Registered ", muted()),
            Span::styled(dashboard.registered.to_string(), accent()),
            Span::styled("   Compatible ", muted()),
            Span::styled(
                dashboard.compatible.to_string(),
                tone_style(crate::services::Tone::Accent),
            ),
            Span::styled("   Installed ", muted()),
            Span::styled(
                dashboard.installed.to_string(),
                tone_style(crate::services::Tone::Success),
            ),
            Span::styled("   Verified ", muted()),
            Span::styled(
                dashboard.verified.to_string(),
                tone_style(crate::services::Tone::Success),
            ),
        ]));
        metric_lines.push(Line::from(vec![
            Span::styled("Corrupted ", muted()),
            Span::styled(
                dashboard.corrupted.to_string(),
                tone_style(crate::services::Tone::Warning),
            ),
            Span::styled("   Failed installs ", muted()),
            Span::styled(
                dashboard.failed_installations.to_string(),
                tone_style(crate::services::Tone::Error),
            ),
            Span::styled(
                format!("   Registry {}", dashboard.registry_version),
                muted(),
            ),
        ]));
    } else {
        // §87: error recovery keeps the app usable.
        metric_lines.push(Line::from(Span::styled(
            "Dashboard unavailable (storage error) — catalog still browsable.",
            tone_style(crate::services::Tone::Warning),
        )));
    }
    metric_lines.push(Line::from(Span::styled("", muted())));
    metric_lines.push(Line::from(Span::styled(
        "Use only on systems you own or are authorized to test.",
        muted(),
    )));
    f.render_widget(Paragraph::new(metric_lines), metrics);

    let menu_items: Vec<ListItem> = HOME_MENU
        .iter()
        .map(|entry| {
            ListItem::new(Line::from(Span::styled(
                (*entry).to_string(),
                tone_style(crate::services::Tone::Text),
            )))
        })
        .collect();
    let menu = List::new(menu_items)
        .block(Block::default().title(" Menu ").borders(Borders::ALL))
        .highlight_style(Style::default().bg(Color::DarkGray).fg(Color::White))
        .highlight_symbol("> ");
    f.render_stateful_widget(menu, menu_area, &mut app.home_state);

    // Recently used (§36) — from Phase 6 execution history, metadata only.
    let mut recent_lines: Vec<Line> = Vec::new();
    if let Some(dashboard) = &app.dashboard {
        let now = now_secs();
        if dashboard.recent_executions.is_empty() {
            recent_lines.push(Line::from(Span::styled("No executions yet.", muted())));
        }
        for execution in dashboard.recent_executions.iter().take(4) {
            recent_lines.push(Line::from(vec![
                Span::styled(
                    execution.tool_id.clone(),
                    tone_style(crate::services::Tone::Text),
                ),
                Span::styled(
                    format!(
                        "   {}",
                        crate::app::relative_time(execution.started_at, now)
                    ),
                    muted(),
                ),
            ]));
        }
    }
    let recent = Paragraph::new(recent_lines).block(
        Block::default()
            .title(" Recently used ")
            .borders(Borders::ALL),
    );
    f.render_widget(recent, recent_area);
}

/// Explore (§10, §11, §44): registry-defined categories, then real cards.
fn render_explore<B: Backend>(
    f: &mut Frame<B>,
    app: &mut App,
    area: Rect,
    category: Option<String>,
) {
    match category {
        None => {
            let items: Vec<ListItem> = app
                .categories
                .iter()
                .map(|summary| {
                    ListItem::new(Line::from(vec![
                        Span::styled(
                            summary.name.clone(),
                            tone_style(crate::services::Tone::Text),
                        ),
                        Span::styled(format!("  {} tools", summary.tool_count), muted()),
                    ]))
                })
                .collect();
            let list = List::new(items)
                .block(Block::default().title(" Categories ").borders(Borders::ALL))
                .highlight_style(Style::default().bg(Color::DarkGray).fg(Color::White))
                .highlight_symbol("> ");
            f.render_stateful_widget(list, area, &mut app.explore_state);
        }
        Some(category_id) => {
            render_tool_cards(f, app, area, &format!(" {category_id} "), None);
        }
    }
}

/// Search (§7–§9): live results over the registry; explicit empty state.
fn render_search<B: Backend>(f: &mut Frame<B>, app: &mut App, area: Rect) {
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(3), Constraint::Min(1)])
        .split(area);

    let cursor = if app.search_active { "▏" } else { "" };
    let input = Paragraph::new(Line::from(Span::styled(
        format!("{}{}", app.search_input, cursor),
        tone_style(crate::services::Tone::Text),
    )))
    .block(
        Block::default()
            .title(" Search tools ")
            .borders(Borders::ALL),
    );
    f.render_widget(input, chunks[0]);

    if app.search_input.trim().is_empty() {
        f.render_widget(
            Paragraph::new(vec![
                Line::from(Span::styled("Type to search.", muted())),
                Line::from(Span::styled(
                    "Searches name, aliases, description, category, tags.",
                    muted(),
                )),
            ]),
            chunks[1],
        );
    } else if app.tool_rows.is_empty() {
        // §9: no-results state with guidance.
        f.render_widget(
            Paragraph::new(vec![
                Line::from(Span::styled(
                    "No tools found.",
                    tone_style(crate::services::Tone::Warning),
                )),
                Line::from(Span::styled("Try:", muted())),
                Line::from(Span::styled("• another name", muted())),
                Line::from(Span::styled("• a category", muted())),
                Line::from(Span::styled("• a capability or tag", muted())),
            ]),
            chunks[1],
        );
    } else {
        render_tool_cards(f, app, chunks[1], "", None);
    }
}

/// Installed (§34, §35): only real installation records, with filters.
fn render_installed<B: Backend>(
    f: &mut Frame<B>,
    app: &mut App,
    area: Rect,
    filter: InstalledFilter,
) {
    if app.tool_rows.is_empty() && filter == InstalledFilter::All {
        // §88: empty state.
        f.render_widget(
            Paragraph::new(vec![
                Line::from(Span::styled(
                    "No installed tools.",
                    tone_style(crate::services::Tone::Text),
                )),
                Line::from(Span::styled("", muted())),
                Line::from(Span::styled(
                    "Explore the catalog to install your first tool.",
                    muted(),
                )),
            ])
            .block(Block::default().title(" Installed ").borders(Borders::ALL)),
            area,
        );
        return;
    }
    render_tool_cards(
        f,
        app,
        area,
        &format!(" Installed — {} ", filter.label()),
        None,
    );
}

/// Shared tool-card list (§12): name, description, status — real state only.
fn render_tool_cards<B: Backend>(
    f: &mut Frame<B>,
    app: &mut App,
    area: Rect,
    title: &str,
    _note: Option<&str>,
) {
    let items: Vec<ListItem> = app
        .tool_rows
        .iter()
        .map(|card| {
            ListItem::new(Line::from(vec![
                Span::styled(
                    format!("{} ", card.status.marker()),
                    tone_style(card.status.tone()),
                ),
                Span::styled(card.name.clone(), tone_style(crate::services::Tone::Text)),
                Span::styled(format!("  —  {}", truncate(&card.description, 44)), muted()),
                Span::styled(
                    format!("  [{}]", card.status.label()),
                    tone_style(card.status.tone()),
                ),
            ]))
        })
        .collect();
    let list = List::new(items)
        .block(
            Block::default()
                .title(title.to_string())
                .borders(Borders::ALL),
        )
        .highlight_style(Style::default().bg(Color::DarkGray).fg(Color::White))
        .highlight_symbol("> ");
    f.render_stateful_widget(list, area, &mut app.catalog_state);
}

/// Tool details (§14–§15, §17–§18, §69–§70, §74–§78).
fn render_details<B: Backend>(f: &mut Frame<B>, app: &mut App, area: Rect) {
    let Some(details) = &app.details else {
        f.render_widget(
            Paragraph::new(Span::styled(
                "Tool details unavailable.",
                tone_style(crate::services::Tone::Error),
            ))
            .block(Block::default().borders(Borders::ALL)),
            area,
        );
        return;
    };
    let details = details.clone();
    let favorite = app.services.settings.is_favorite(&details.id);

    let mut lines: Vec<Line> = Vec::new();
    macro_rules! push {
        ($spans:expr) => {
            lines.push(Line::from($spans))
        };
    }
    let label = |text: &str| Span::styled(text.to_string(), muted());
    let value = |text: String| Span::styled(text, tone_style(crate::services::Tone::Text));

    push!(vec![
        Span::styled(details.name.clone(), accent()),
        Span::styled(
            if favorite { "  ★ favorite" } else { "" },
            tone_style(crate::services::Tone::Warning),
        ),
    ]);
    push!(vec![label(&details.categories)]);
    push!(vec![Span::styled("", muted())]);
    push!(vec![value(details.description.clone())]);
    push!(vec![Span::styled("", muted())]);

    // Status (§13/§14).
    push!(vec![
        label("Status          "),
        Span::styled(
            format!("{} {}", details.status.marker(), details.status.label()),
            tone_style(details.status.tone()),
        ),
    ]);
    if let Some(verification) = &details.verification {
        push!(vec![label("Verification    "), value(verification.clone())]);
    }
    push!(vec![
        label("Registry ver.   "),
        value(details.registry_version.clone())
    ]);
    push!(vec![
        label("Install method  "),
        value(details.install_method.clone())
    ]);
    push!(vec![
        label("License         "),
        value(details.license.clone())
    ]);
    push!(vec![
        label("Source          "),
        value(details.source.clone())
    ]);
    if let Some(homepage) = &details.homepage {
        push!(vec![label("Upstream        "), value(homepage.clone())]);
    }

    // Requirements (§15, §18).
    push!(vec![Span::styled("", muted())]);
    push!(vec![label("Requirements")]);
    for requirement in &details.requirements {
        push!(vec![
            Span::styled("  • ", muted()),
            value(requirement.clone())
        ]);
    }

    // Dependencies (§74).
    if !details.dependencies.is_empty() {
        push!(vec![label("Dependencies")]);
        for dependency in &details.dependencies {
            push!(vec![
                Span::styled("  • ", muted()),
                value(dependency.clone())
            ]);
        }
    }

    // Compatibility reasons (§18) — every reason, verbatim from Phase 4.
    if !details.compatibility_reasons.is_empty() {
        push!(vec![Span::styled("", muted())]);
        push!(vec![label("Compatibility notes")]);
        for reason in &details.compatibility_reasons {
            push!(vec![
                Span::styled("  ! ", tone_style(crate::services::Tone::Warning)),
                value(reason.clone()),
            ]);
        }
    }

    // §17: safety note for security tools — informative, not obstructive.
    push!(vec![Span::styled("", muted())]);
    push!(vec![Span::styled(
        "Use only on systems you own or are authorized to test.",
        muted(),
    )]);

    let block = Block::default()
        .title(format!(" {} ", details.id))
        .borders(Borders::ALL);
    let paragraph = Paragraph::new(lines)
        .block(block)
        .wrap(Wrap { trim: false })
        .scroll((app.details_scroll as u16, 0));
    f.render_widget(paragraph, area);
}

/// Installation progress (§20–§22): real stage labels, no invented percent.
fn render_install<B: Backend>(f: &mut Frame<B>, app: &mut App, area: Rect, tool_id: &str) {
    let Some(session) = &app.install else {
        f.render_widget(
            Paragraph::new(Span::styled("No installation in progress.", muted())).block(
                Block::default()
                    .title(format!(" Install {tool_id} "))
                    .borders(Borders::ALL),
            ),
            area,
        );
        return;
    };
    let progress = session.snapshot();

    let mut lines: Vec<Line> = Vec::new();
    for stage in &progress.stages {
        lines.push(Line::from(vec![
            Span::styled("✓ ", tone_style(crate::services::Tone::Success)),
            Span::styled(stage.clone(), tone_style(crate::services::Tone::Text)),
        ]));
    }
    if !progress.current.is_empty() {
        lines.push(Line::from(vec![
            Span::styled("▸ ", tone_style(crate::services::Tone::Accent)),
            Span::styled(
                progress.current.clone(),
                tone_style(crate::services::Tone::Accent),
            ),
        ]));
    }
    match &progress.finished {
        Some(Ok(summary)) => {
            lines.push(Line::from(Span::styled(
                format!("✓ {summary}"),
                tone_style(crate::services::Tone::Success),
            )));
        }
        Some(Err(reason)) => {
            // §21: failure is shown as failure, with the real reason.
            lines.push(Line::from(Span::styled(
                "✗ Installation failed",
                tone_style(crate::services::Tone::Error),
            )));
            for line in reason.lines() {
                lines.push(Line::from(Span::styled(
                    format!("  {line}"),
                    tone_style(crate::services::Tone::Error),
                )));
            }
            lines.push(Line::from(Span::styled(
                "Press i to retry, Esc to go back.",
                muted(),
            )));
        }
        None => {
            lines.push(Line::from(Span::styled(
                "Installing…",
                tone_style(crate::services::Tone::Warning),
            )));
        }
    }

    f.render_widget(
        Paragraph::new(lines)
            .block(
                Block::default()
                    .title(format!(" Install {tool_id} "))
                    .borders(Borders::ALL),
            )
            .wrap(Wrap { trim: false }),
        area,
    );
}

/// Terminal (§25–§33): real tool output, args line, stop, auto-scroll.
fn render_terminal<B: Backend>(f: &mut Frame<B>, app: &mut App, area: Rect, tool_id: &str) {
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Min(1), Constraint::Length(1)])
        .split(area);

    let mut lines: Vec<Line> = Vec::new();
    let mut status = "Starting…".to_string();

    if let Some(session) = &app.terminal {
        let stdout = read_buffer(&session.stdout);
        let stderr = read_buffer(&session.stderr);

        // §29: stdout and stderr visually distinct, content unaltered;
        // stderr lines carry a non-color marker (§58).
        for line in stdout.lines() {
            lines.push(Line::from(Span::styled(
                line.to_string(),
                tone_style(crate::services::Tone::Text),
            )));
        }
        for line in stderr.lines() {
            lines.push(Line::from(Span::styled(
                format!("! {line}"),
                tone_style(crate::services::Tone::Error),
            )));
        }

        // §93: running means the engine reported a running process.
        status = match session.result() {
            Some(Ok(result)) => match result.status {
                cipherx_launcher::ExecutionStatus::Success => "Exited with code 0".to_string(),
                cipherx_launcher::ExecutionStatus::Failed => {
                    format!("Exited with code {}", result.exit_status.unwrap_or(1))
                }
                cipherx_launcher::ExecutionStatus::Interrupted => "Interrupted".to_string(),
                cipherx_launcher::ExecutionStatus::TimedOut => "Timed out".to_string(),
                cipherx_launcher::ExecutionStatus::LaunchFailed => "Launch failed".to_string(),
            },
            Some(Err(reason)) => format!("Launch failed: {reason}"),
            None => "Running… (s to stop)".to_string(),
        };
    }

    let visible = chunks[0].height.saturating_sub(1) as usize;
    let total = lines.len();
    // §33: scroll == 0 pins to the newest output; scrolling up freezes.
    let end = total.saturating_sub(app.terminal_scroll);
    let start = end.saturating_sub(visible);
    let window: Vec<Line> = lines.into_iter().skip(start).take(end - start).collect();

    let mut body_lines = window;
    if app.terminal_scroll > 0 {
        body_lines.push(Line::from(Span::styled(
            format!("— frozen ({} lines above) —", app.terminal_scroll),
            muted(),
        )));
    }
    f.render_widget(
        Paragraph::new(body_lines).block(
            Block::default()
                .title(format!(" Terminal: {tool_id} "))
                .borders(Borders::ALL),
        ),
        chunks[0],
    );

    // Args line (§27): argv splitter — never a shell.
    if app.terminal_args_active {
        let input = Paragraph::new(Line::from(Span::styled(
            format!("args> {}▏", app.terminal_args),
            tone_style(crate::services::Tone::Accent),
        )));
        f.render_widget(input, chunks[1]);
    } else {
        let scroll_note = if app.terminal_scroll > 0 {
            " · End/j to latest"
        } else {
            ""
        };
        f.render_widget(
            Paragraph::new(Line::from(vec![
                Span::styled(status, tone_style(crate::services::Tone::Accent)),
                Span::styled(format!("  · r new args{scroll_note}"), muted()),
            ])),
            chunks[1],
        );
    }
}

/// Execution history (§37): tool, timestamp, duration, status, exit code —
/// never arguments (§27).
fn render_history<B: Backend>(f: &mut Frame<B>, app: &mut App, area: Rect) {
    if app.history_rows.is_empty() {
        // §88.
        f.render_widget(
            Paragraph::new(vec![
                Line::from(Span::styled(
                    "No executions yet.",
                    tone_style(crate::services::Tone::Text),
                )),
                Line::from(Span::styled(
                    "Run a tool from its detail screen to see history here.",
                    muted(),
                )),
            ])
            .block(Block::default().title(" History ").borders(Borders::ALL)),
            area,
        );
        return;
    }

    let now = now_secs();
    let items: Vec<ListItem> = app
        .history_rows
        .iter()
        .map(|row| {
            let status_span = match row.status.as_str() {
                "SUCCESS" => Span::styled("✓", tone_style(crate::services::Tone::Success)),
                "FAILED" => Span::styled("✗", tone_style(crate::services::Tone::Error)),
                other => Span::styled(
                    format!("⚠ {other}"),
                    tone_style(crate::services::Tone::Warning),
                ),
            };
            ListItem::new(Line::from(vec![
                status_span,
                Span::styled(
                    format!(" {:<10}", row.tool_id),
                    tone_style(crate::services::Tone::Text),
                ),
                Span::styled(
                    format!(
                        "exit {} · {} · {}",
                        row.exit_status
                            .map_or_else(|| "-".to_string(), |code| code.to_string()),
                        format_duration_ms(row.duration_ms),
                        crate::app::relative_time(row.started_at, now)
                    ),
                    muted(),
                ),
            ]))
        })
        .collect();
    let list = List::new(items)
        .block(
            Block::default()
                .title(" Execution history ")
                .borders(Borders::ALL),
        )
        .highlight_style(Style::default().bg(Color::DarkGray).fg(Color::White))
        .highlight_symbol("> ");
    f.render_stateful_widget(list, area, &mut app.history_state);
}

/// Settings (§80–§85): only entries with a real backend effect.
fn render_settings<B: Backend>(f: &mut Frame<B>, app: &mut App, area: Rect) {
    let favorites_count = app.services.settings.favorites().len();
    let items: Vec<ListItem> = SETTINGS_ROWS
        .iter()
        .enumerate()
        .map(|(index, row)| {
            let suffix = match index {
                2 => format!(" ({favorites_count})"),
                _ => String::new(),
            };
            ListItem::new(Line::from(Span::styled(
                format!("{row}{suffix}"),
                tone_style(crate::services::Tone::Text),
            )))
        })
        .collect();
    let list = List::new(items)
        .block(
            Block::default()
                .title(format!(
                    " Settings — registry {} · {} tools ",
                    app.services.registry_version(),
                    app.services.registry.count()
                ))
                .borders(Borders::ALL),
        )
        .highlight_style(Style::default().bg(Color::DarkGray).fg(Color::White))
        .highlight_symbol("> ");
    f.render_stateful_widget(list, area, &mut app.settings_state);
}

// ------------------------------------------------------------------ popups --

fn render_popup<B: Backend>(f: &mut Frame<B>, app: &mut App, popup: &Popup) {
    let (title, lines) = match popup {
        Popup::InstallConfirm { tool_id } => {
            // §68: real installation-plan data — never invented.
            let details = app
                .details
                .clone()
                .unwrap_or_else(|| placeholder_details(&tool_id.to_string()));
            (
                format!(" Install {}? ", details.name),
                vec![
                    Line::from(vec![
                        Span::styled("Method:        ", muted()),
                        Span::styled(
                            details.install_method.clone(),
                            tone_style(crate::services::Tone::Text),
                        ),
                    ]),
                    Line::from(vec![
                        Span::styled("Architecture:  ", muted()),
                        Span::styled(
                            format!("{}", app.services.env.architecture),
                            tone_style(crate::services::Tone::Text),
                        ),
                    ]),
                    Line::from(vec![
                        Span::styled("Dependencies:  ", muted()),
                        Span::styled(
                            if details.dependencies.is_empty() {
                                "none".to_string()
                            } else {
                                details.dependencies.join(", ")
                            },
                            tone_style(crate::services::Tone::Text),
                        ),
                    ]),
                    Line::from(Span::styled("", muted())),
                    Line::from(Span::styled("Enter install · Esc cancel", muted())),
                ],
            )
        }
        Popup::HistoryDetail { index } => {
            let Some(row) = app.history_rows.get(*index) else {
                return render_popup(
                    f,
                    app,
                    &Popup::Message {
                        title: "History".to_string(),
                        lines: vec!["Entry unavailable.".to_string()],
                    },
                );
            };
            let now = now_secs();
            (
                " Execution ".to_string(),
                vec![
                    Line::from(vec![
                        Span::styled("Tool:       ", muted()),
                        Span::styled(row.tool_id.clone(), tone_style(crate::services::Tone::Text)),
                    ]),
                    Line::from(vec![
                        Span::styled("Execution:  ", muted()),
                        Span::styled(
                            row.execution_id.clone(),
                            tone_style(crate::services::Tone::Text),
                        ),
                    ]),
                    Line::from(vec![
                        Span::styled("Started:    ", muted()),
                        Span::styled(
                            crate::app::relative_time(row.started_at, now),
                            tone_style(crate::services::Tone::Text),
                        ),
                    ]),
                    Line::from(vec![
                        Span::styled("Duration:   ", muted()),
                        Span::styled(
                            format_duration_ms(row.duration_ms),
                            tone_style(crate::services::Tone::Text),
                        ),
                    ]),
                    Line::from(vec![
                        Span::styled("Exit code:  ", muted()),
                        Span::styled(
                            row.exit_status
                                .map_or_else(|| "-".to_string(), |code| code.to_string()),
                            tone_style(crate::services::Tone::Text),
                        ),
                    ]),
                    Line::from(vec![
                        Span::styled("Status:     ", muted()),
                        Span::styled(row.status.clone(), tone_style(crate::services::Tone::Text)),
                    ]),
                    Line::from(Span::styled("", muted())),
                    // §38: never pretend output exists.
                    Line::from(Span::styled(
                        "Output: Not stored (capture is opt-in and not enabled)",
                        muted(),
                    )),
                    Line::from(Span::styled("", muted())),
                    Line::from(Span::styled("Enter/Esc close", muted())),
                ],
            )
        }
        Popup::Message { title, lines } => (
            format!(" {title} "),
            lines
                .iter()
                .map(|line| {
                    Line::from(Span::styled(
                        line.clone(),
                        tone_style(crate::services::Tone::Text),
                    ))
                })
                .chain(std::iter::once(Line::from(Span::styled("", muted()))))
                .chain(std::iter::once(Line::from(Span::styled(
                    "Enter/Esc close",
                    muted(),
                ))))
                .collect(),
        ),
    };

    // §60: comfortably sized centered dialog.
    let area = centered_rect(f.size(), 70, 16);
    f.render_widget(Clear, area);
    let paragraph = Paragraph::new(lines)
        .block(Block::default().title(title).borders(Borders::ALL))
        .wrap(Wrap { trim: false });
    f.render_widget(paragraph, area);
}

fn placeholder_details(tool_id: &str) -> crate::services::ToolDetailsView {
    crate::services::ToolDetailsView {
        id: tool_id.to_string(),
        name: tool_id.to_string(),
        description: String::new(),
        categories: String::new(),
        registry_version: String::new(),
        license: String::new(),
        source: String::new(),
        homepage: None,
        documentation: None,
        requirements: Vec::new(),
        dependencies: Vec::new(),
        install_method: String::new(),
        status: ToolCardStatus::Available,
        compatibility_reasons: Vec::new(),
        root_required: false,
        hardware: Vec::new(),
        verification: None,
    }
}

// ------------------------------------------------------------------ helpers --

fn read_buffer(buffer: &std::sync::Mutex<Vec<u8>>) -> String {
    let bytes = match buffer.lock() {
        Ok(bytes) => bytes,
        Err(poisoned) => poisoned.into_inner(),
    };
    String::from_utf8_lossy(&bytes).to_string()
}

fn truncate(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        text.to_string()
    } else {
        let cut: String = text.chars().take(max_chars.saturating_sub(1)).collect();
        format!("{cut}…")
    }
}

fn format_duration_ms(duration_ms: i64) -> String {
    if duration_ms < 1_000 {
        format!("{duration_ms}ms")
    } else if duration_ms < 60_000 {
        format!("{:.1}s", duration_ms as f64 / 1_000.0)
    } else {
        format!(
            "{}m {}s",
            duration_ms / 60_000,
            (duration_ms % 60_000) / 1_000
        )
    }
}

fn now_secs() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_secs() as i64)
        .unwrap_or_default()
}

fn centered_rect(total: Rect, percent_x: u16, height: u16) -> Rect {
    let width = total.width.saturating_mul(percent_x) / 100;
    let x = total.x + (total.width.saturating_sub(width)) / 2;
    let height = height.min(total.height.saturating_sub(2));
    let y = total.y + 1 + (total.height.saturating_sub(height)) / 4;
    Rect {
        x,
        y,
        width,
        height,
    }
}
