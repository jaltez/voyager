//! Rendering for the settings TUI. Every frame rebuilds the list of clickable
//! regions alongside the widgets so mouse hit-testing cannot drift from what
//! is on screen.

use ratatui::layout::{Constraint, Layout, Position, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Clear, Paragraph};
use ratatui::Frame;
use vygr_core::config::FetchMode;
use vygr_core::types::truncate_chars;

use super::model::{
    Action, App, EditField, HitRegion, LlmField, Modal, NoticeKind, ProviderRow, ResearchField,
    Tab, MIN_HEIGHT, MIN_WIDTH,
};

pub fn draw(frame: &mut Frame, app: &mut App) {
    app.hits.clear();
    let area = frame.area();
    if area.width < MIN_WIDTH || area.height < MIN_HEIGHT {
        draw_too_small(frame, area);
        return;
    }

    let status_height = if app.edit.is_some() { 2 } else { 1 };
    let chunks = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Min(4),
        Constraint::Length(status_height),
        Constraint::Length(1),
    ])
    .split(area);

    draw_header(frame, app, chunks[0]);
    draw_tabs(frame, app, chunks[1]);
    draw_body(frame, app, chunks[2]);
    draw_status(frame, app, chunks[3]);
    draw_footer(frame, app, chunks[4]);

    if let Some(modal) = app.modal {
        // Background controls are not clickable while a modal is open.
        app.hits.clear();
        match modal {
            Modal::Help => draw_help(frame, area),
            Modal::QuitConfirm => draw_quit_confirm(frame, app, area),
        }
    }
}

fn dim() -> Style {
    Style::new().add_modifier(Modifier::DIM)
}

fn accent() -> Style {
    Style::new().fg(Color::Cyan).add_modifier(Modifier::BOLD)
}

fn ok_style() -> Style {
    Style::new().fg(Color::Green)
}

fn warn_style() -> Style {
    Style::new().fg(Color::Yellow)
}

fn error_style() -> Style {
    Style::new().fg(Color::Red).add_modifier(Modifier::BOLD)
}

fn span(text: impl Into<String>, style: Style, selected: bool) -> Span<'static> {
    let style = if selected {
        style
            .remove_modifier(Modifier::DIM)
            .add_modifier(Modifier::REVERSED | Modifier::BOLD)
    } else {
        style
    };
    Span::styled(text.into(), style)
}

fn truncate_front(text: &str, max: usize) -> String {
    let count = text.chars().count();
    if count <= max {
        return text.to_string();
    }
    if max == 0 {
        return String::new();
    }
    if max == 1 {
        return "…".to_string();
    }
    let tail: String = text.chars().skip(count - (max - 1)).collect();
    format!("…{tail}")
}

fn draw_header(frame: &mut Frame, app: &App, area: Rect) {
    let right_width = if app.dirty { 10 } else { 0 };
    let left_width = area.width.saturating_sub(right_width);
    let prefix_width = "vygr settings".chars().count()
        + format!("  {} config", app.scope.label()).chars().count()
        + 2;
    let path_budget = (left_width as usize).saturating_sub(prefix_width).max(8);
    let path = truncate_front(&app.display_path(), path_budget);
    let line = Line::from(vec![
        Span::styled(
            "vygr settings",
            Style::new().fg(Color::Cyan).add_modifier(Modifier::BOLD),
        ),
        Span::styled(format!("  {} config", app.scope.label()), dim()),
        Span::styled(
            format!("  {path}"),
            Style::new().add_modifier(Modifier::DIM),
        ),
    ]);
    frame.render_widget(
        Paragraph::new(line),
        Rect::new(area.x, area.y, left_width, 1),
    );
    if app.dirty {
        let marker = Rect::new(area.x + area.width.saturating_sub(9), area.y, 9, 1);
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(
                "● unsaved",
                warn_style().add_modifier(Modifier::BOLD),
            ))),
            marker,
        );
    }
}

fn draw_tabs(frame: &mut Frame, app: &mut App, area: Rect) {
    let mut x = area.x + 1;
    for tab in Tab::ALL {
        let label = format!(" {} ", tab.title());
        let width = label.chars().count() as u16;
        if x.saturating_add(width) > area.x + area.width {
            break;
        }
        let style = if tab == app.tab {
            Style::new()
                .fg(Color::Black)
                .bg(Color::Cyan)
                .add_modifier(Modifier::BOLD)
        } else {
            dim()
        };
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(label, style))),
            Rect::new(x, area.y, width, 1),
        );
        app.hits.push(HitRegion {
            rect: Rect::new(x, area.y, width, 1),
            action: Action::SwitchTab(tab),
        });
        x += width;
    }
}

fn draw_body(frame: &mut Frame, app: &mut App, area: Rect) {
    let block = Block::bordered().border_style(dim());
    let inner = block.inner(area);
    frame.render_widget(block, area);
    if inner.width == 0 || inner.height == 0 {
        return;
    }
    match app.tab {
        Tab::Providers => draw_providers(frame, app, inner),
        Tab::Fetch => draw_fetch(frame, app, inner),
        Tab::Research => draw_research(frame, app, inner),
        Tab::Llm => draw_llm(frame, app, inner),
    }
}

fn scroll_first(selected: usize, total: usize, visible: usize) -> usize {
    if total <= visible || visible == 0 {
        0
    } else {
        selected
            .saturating_sub(visible / 2)
            .min(total.saturating_sub(visible))
    }
}

fn render_intro(frame: &mut Frame, inner: Rect, lines: Vec<Line<'static>>) {
    let height = (lines.len() as u16).min(inner.height);
    frame.render_widget(
        Paragraph::new(lines),
        Rect::new(inner.x, inner.y, inner.width, height),
    );
}

fn draw_providers(frame: &mut Frame, app: &mut App, inner: Rect) {
    let chain = if app.chain.is_empty() {
        "(none)".to_string()
    } else {
        app.chain.join(" -> ")
    };
    render_intro(
        frame,
        inner,
        vec![
            Line::from(Span::styled(
                "Search providers are tried in chain order; the first with results wins.",
                dim(),
            )),
            Line::from(vec![
                Span::styled("chain  ", dim()),
                Span::styled(
                    chain,
                    if app.chain.is_empty() {
                        error_style()
                    } else {
                        accent()
                    },
                ),
            ]),
        ],
    );
    if inner.height <= 2 {
        return;
    }

    let rows = app.provider_rows();
    let total = rows.len();
    let selected = app.selected_index().min(total.saturating_sub(1));
    let list = Rect::new(inner.x, inner.y + 2, inner.width, inner.height - 2);
    let visible = list.height as usize;
    let first = scroll_first(selected, total, visible);

    for (index, row) in rows.iter().enumerate().skip(first).take(visible) {
        let y = list.y + (index - first) as u16;
        let is_selected = index == selected;
        let row_rect = Rect::new(inner.x, y, inner.width, 1);
        match row {
            ProviderRow::Provider(id) => {
                let position = app.chain.iter().position(|known| known == id);
                let included = position.is_some();
                let ready = app.provider_ready(id);
                let status = app.provider_status(id);
                let arrows_width = 6usize;
                let width = inner.width as usize;
                let status_budget = width.saturating_sub(21 + arrows_width).max(1);
                let status_text = truncate_chars(&status, status_budget);
                let used = 21 + status_text.chars().count();
                let filler = width.saturating_sub(used + arrows_width);

                let mut spans = vec![
                    span(" ", Style::default(), is_selected),
                    span(
                        if included { "[x]" } else { "[ ]" },
                        if included { accent() } else { dim() },
                        is_selected,
                    ),
                    span(" ", Style::default(), is_selected),
                    span(
                        position
                            .map(|pos| format!("{:>2}", pos + 1))
                            .unwrap_or_else(|| " -".to_string()),
                        if included { accent() } else { dim() },
                        is_selected,
                    ),
                    span("  ", Style::default(), is_selected),
                    span(
                        format!("{id:<10}"),
                        Style::new().add_modifier(Modifier::BOLD),
                        is_selected,
                    ),
                    span("  ", Style::default(), is_selected),
                    span(
                        status_text,
                        if ready { ok_style() } else { warn_style() },
                        is_selected,
                    ),
                    span(" ".repeat(filler), Style::default(), is_selected),
                ];
                if included {
                    spans.push(span(" ↑ ", accent(), is_selected));
                    spans.push(span(" ↓ ", accent(), is_selected));
                } else {
                    spans.push(span(
                        " ".repeat(arrows_width),
                        Style::default(),
                        is_selected,
                    ));
                }
                frame.render_widget(Paragraph::new(Line::from(spans)), row_rect);

                app.hits.push(HitRegion {
                    rect: row_rect,
                    action: Action::FocusProvider(id.clone()),
                });
                app.hits.push(HitRegion {
                    rect: Rect::new(inner.x + 1, y, 3, 1),
                    action: Action::ToggleProvider(id.clone()),
                });
                if included {
                    app.hits.push(HitRegion {
                        rect: Rect::new(inner.x + inner.width.saturating_sub(6), y, 3, 1),
                        action: Action::MoveProvider {
                            id: id.clone(),
                            up: true,
                        },
                    });
                    app.hits.push(HitRegion {
                        rect: Rect::new(inner.x + inner.width.saturating_sub(3), y, 3, 1),
                        action: Action::MoveProvider {
                            id: id.clone(),
                            up: false,
                        },
                    });
                }
            }
            ProviderRow::SearxngUrl => {
                let value = if app.searxng_url.is_empty() {
                    "(not set)".to_string()
                } else {
                    app.searxng_url.clone()
                };
                let prefix = format!(" {:<14}", "SearXNG URL");
                let used = prefix.chars().count() + value.chars().count();
                let filler = (inner.width as usize).saturating_sub(used);
                let spans = vec![
                    span(prefix, dim(), is_selected),
                    span(
                        value,
                        if app.searxng_url.is_empty() {
                            dim()
                        } else {
                            accent()
                        },
                        is_selected,
                    ),
                    span(" ".repeat(filler), Style::default(), is_selected),
                ];
                frame.render_widget(Paragraph::new(Line::from(spans)), row_rect);
                app.hits.push(HitRegion {
                    rect: row_rect,
                    action: Action::EditField(EditField::SearxngUrl),
                });
            }
        }
    }
}

fn draw_fetch(frame: &mut Frame, app: &mut App, inner: Rect) {
    let donsetch_line = if app.donsetch_ready() {
        Line::from(vec![
            Span::styled("DonSeTch CLI: ", dim()),
            Span::styled("available", ok_style()),
        ])
    } else {
        Line::from(vec![
            Span::styled("DonSeTch CLI: ", dim()),
            Span::styled(
                "not found (install donsetch or set DONSETCH_BINARY)",
                warn_style(),
            ),
        ])
    };
    render_intro(
        frame,
        inner,
        vec![
            Line::from(Span::styled(
                "How pages are fetched for extract, search --extract-top and research.",
                dim(),
            )),
            donsetch_line,
        ],
    );
    if inner.height <= 2 {
        return;
    }

    let y = inner.y + 2;
    let value = app.fetch_backend.to_string();
    let prefix = format!(" {:<14}", "Backend");
    let prefix_len = prefix.chars().count() as u16;
    let value_len = value.chars().count() as u16;
    let used = prefix_len as usize + 2 + value_len as usize + 2;
    let filler = (inner.width as usize).saturating_sub(used);
    let spans = vec![
        span(prefix, dim(), true),
        span("◀ ", accent(), true),
        span(value.clone(), accent(), true),
        span(" ▶", accent(), true),
        span(" ".repeat(filler), Style::default(), true),
    ];
    let row_rect = Rect::new(inner.x, y, inner.width, 1);
    frame.render_widget(Paragraph::new(Line::from(spans)), row_rect);
    app.hits.push(HitRegion {
        rect: row_rect,
        action: Action::SelectRow(0),
    });
    app.hits.push(HitRegion {
        rect: Rect::new(inner.x + prefix_len, y, 2, 1),
        action: Action::CycleFetch { forward: false },
    });
    app.hits.push(HitRegion {
        rect: Rect::new(inner.x + prefix_len + 2 + value_len, y, 2, 1),
        action: Action::CycleFetch { forward: true },
    });

    if inner.height > 3 {
        let options = [
            (
                FetchMode::Auto,
                "donsetch first when installed, else builtin ladder",
            ),
            (
                FetchMode::Donsetch,
                "require the DonSeTch CLI; no builtin fallback",
            ),
            (
                FetchMode::Builtin,
                "HTTP -> Jina reader -> browser; never donsetch",
            ),
        ];
        let lines: Vec<Line<'static>> = options
            .iter()
            .map(|(mode, description)| {
                let active = *mode == app.fetch_backend;
                Line::from(vec![
                    Span::styled(
                        if active { "  > " } else { "    " },
                        if active { accent() } else { dim() },
                    ),
                    Span::styled(
                        format!("{:<9}", mode),
                        if active { accent() } else { dim() },
                    ),
                    Span::styled(
                        *description,
                        if active {
                            Style::new().add_modifier(Modifier::BOLD)
                        } else {
                            dim()
                        },
                    ),
                ])
            })
            .collect();
        frame.render_widget(
            Paragraph::new(lines),
            Rect::new(inner.x, y + 2, inner.width, inner.height - 4),
        );
    }
}

fn draw_research(frame: &mut Frame, app: &mut App, inner: Rect) {
    render_intro(
        frame,
        inner,
        vec![
            Line::from(Span::styled(
                "Defaults for research, followup and monitor; CLI flags override.",
                dim(),
            )),
            Line::from(Span::styled(
                "Enter edits a value; optional fields left empty mean automatic/unlimited.",
                dim(),
            )),
        ],
    );
    if inner.height <= 2 {
        return;
    }

    let fields = ResearchField::ALL;
    let total = fields.len();
    let selected = app.selected_index().min(total.saturating_sub(1));
    let list = Rect::new(inner.x, inner.y + 2, inner.width, inner.height - 2);
    let visible = list.height as usize;
    let first = scroll_first(selected, total, visible);

    for (index, field) in fields.iter().enumerate().skip(first).take(visible) {
        let y = list.y + (index - first) as u16;
        let is_selected = index == selected;
        let value = app.research_display(*field);
        let prefix = format!(" {:<24}", field.label());
        let prefix_len = prefix.chars().count() as u16;
        let row_rect = Rect::new(inner.x, y, inner.width, 1);

        if *field == ResearchField::TimeRange {
            let used = prefix_len as usize + 2 + value.chars().count() + 2;
            let filler = (inner.width as usize).saturating_sub(used);
            let spans = vec![
                span(prefix, dim(), is_selected),
                span("◀ ", accent(), is_selected),
                span(value.clone(), accent(), is_selected),
                span(" ▶", accent(), is_selected),
                span(" ".repeat(filler), Style::default(), is_selected),
            ];
            frame.render_widget(Paragraph::new(Line::from(spans)), row_rect);
            app.hits.push(HitRegion {
                rect: row_rect,
                action: Action::SelectRow(index),
            });
            app.hits.push(HitRegion {
                rect: Rect::new(inner.x + prefix_len, y, 2, 1),
                action: Action::CycleTimeRange { forward: false },
            });
            app.hits.push(HitRegion {
                rect: Rect::new(
                    inner.x + prefix_len + 2 + value.chars().count() as u16,
                    y,
                    2,
                    1,
                ),
                action: Action::CycleTimeRange { forward: true },
            });
        } else {
            let placeholder = value.starts_with('(');
            let used = prefix_len as usize + value.chars().count();
            let filler = (inner.width as usize).saturating_sub(used);
            let spans = vec![
                span(prefix, dim(), is_selected),
                span(
                    value,
                    if placeholder { dim() } else { accent() },
                    is_selected,
                ),
                span(" ".repeat(filler), Style::default(), is_selected),
            ];
            frame.render_widget(Paragraph::new(Line::from(spans)), row_rect);
            app.hits.push(HitRegion {
                rect: row_rect,
                action: Action::EditField(EditField::Research(*field)),
            });
        }
    }
}

fn draw_llm(frame: &mut Frame, app: &mut App, inner: Rect) {
    render_intro(
        frame,
        inner,
        vec![
            Line::from(Span::styled(
                "Default LLM backend for research; CLI flags override.",
                dim(),
            )),
            Line::from(Span::styled(
                "API keys stay in environment variables; store only the variable name.",
                dim(),
            )),
        ],
    );
    if inner.height <= 2 {
        return;
    }

    let fields = LlmField::ALL;
    let total = fields.len();
    let selected = app.selected_index().min(total.saturating_sub(1));
    let list = Rect::new(inner.x, inner.y + 2, inner.width, inner.height - 2);
    let visible = list.height as usize;
    let first = scroll_first(selected, total, visible);

    for (index, field) in fields.iter().enumerate().skip(first).take(visible) {
        let y = list.y + (index - first) as u16;
        let is_selected = index == selected;
        let value = app.llm_display(*field);
        let placeholder = value == "(not set)";
        let prefix = format!(" {:<24}", field.label());
        let used = prefix.chars().count() + value.chars().count();
        let filler = (inner.width as usize).saturating_sub(used);
        let spans = vec![
            span(prefix, dim(), is_selected),
            span(
                value,
                if placeholder { dim() } else { accent() },
                is_selected,
            ),
            span(" ".repeat(filler), Style::default(), is_selected),
        ];
        let row_rect = Rect::new(inner.x, y, inner.width, 1);
        frame.render_widget(Paragraph::new(Line::from(spans)), row_rect);
        app.hits.push(HitRegion {
            rect: row_rect,
            action: Action::EditField(EditField::Llm(*field)),
        });
    }
}

fn notice_style(kind: NoticeKind) -> Style {
    match kind {
        NoticeKind::Success => ok_style(),
        NoticeKind::Error => error_style(),
    }
}

fn draw_status(frame: &mut Frame, app: &App, area: Rect) {
    if let Some(edit) = &app.edit {
        if let Some(error) = &edit.error {
            frame.render_widget(
                Paragraph::new(Line::from(Span::styled(
                    format!(" ! {error}"),
                    error_style(),
                ))),
                Rect::new(area.x, area.y, area.width, 1),
            );
        } else if let Some(notice) = &app.notice {
            frame.render_widget(
                Paragraph::new(Line::from(Span::styled(
                    format!(" {}", notice.text),
                    notice_style(notice.kind),
                ))),
                Rect::new(area.x, area.y, area.width, 1),
            );
        } else if let Some(warning) = app.env_warning() {
            frame.render_widget(
                Paragraph::new(Line::from(Span::styled(
                    format!(" {warning}"),
                    warn_style(),
                ))),
                Rect::new(area.x, area.y, area.width, 1),
            );
        }

        let prefix = format!("Edit {}: ", edit.field.label());
        let hint = "  Enter apply · Esc cancel";
        let line = Line::from(vec![
            Span::styled(prefix.clone(), accent()),
            Span::styled(edit.text(), Style::default()),
            Span::styled(hint, dim()),
        ]);
        frame.render_widget(
            Paragraph::new(line),
            Rect::new(area.x, area.y + 1, area.width, 1),
        );
        let cursor_x = (area.x + prefix.chars().count() as u16 + edit.cursor as u16)
            .min(area.x + area.width.saturating_sub(1));
        frame.set_cursor_position(Position::new(cursor_x, area.y + 1));
        return;
    }

    let (style, text) = if let Some(notice) = &app.notice {
        (notice_style(notice.kind), notice.text.clone())
    } else if let Some(warning) = app.env_warning() {
        (warn_style(), warning)
    } else {
        (dim(), app.active_hint().to_string())
    };
    frame.render_widget(
        Paragraph::new(Line::from(Span::styled(format!(" {text}"), style))),
        Rect::new(area.x, area.y, area.width, 1),
    );
}

fn draw_footer(frame: &mut Frame, app: &mut App, area: Rect) {
    let buttons = [
        ("[Save]", Action::Save, accent()),
        ("[Help]", Action::ToggleHelp, dim()),
        ("[Quit]", Action::RequestQuit, dim()),
    ];
    let buttons_width = buttons
        .iter()
        .map(|(label, _, _)| label.chars().count() as u16)
        .sum::<u16>()
        + (buttons.len() as u16).saturating_sub(1);
    let hints_width = area.width.saturating_sub(buttons_width + 1);
    if hints_width > 0 {
        let hints = "Tab · Enter · ←→ · s save · ? help · q quit";
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(hints, dim()))),
            Rect::new(area.x, area.y, hints_width, 1),
        );
    }
    let mut x = area.x + area.width.saturating_sub(buttons_width);
    for (index, (label, action, style)) in buttons.iter().enumerate() {
        let width = label.chars().count() as u16;
        if x >= area.x + area.width {
            break;
        }
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(*label, *style))),
            Rect::new(x, area.y, width, 1),
        );
        app.hits.push(HitRegion {
            rect: Rect::new(x, area.y, width, 1),
            action: action.clone(),
        });
        x += width;
        if index + 1 < buttons.len() {
            x += 1;
        }
    }
}

fn centered(area: Rect, width: u16, height: u16) -> Rect {
    let width = width.min(area.width);
    let height = height.min(area.height);
    Rect::new(
        area.x + area.width.saturating_sub(width) / 2,
        area.y + area.height.saturating_sub(height) / 2,
        width,
        height,
    )
}

fn draw_too_small(frame: &mut Frame, area: Rect) {
    frame.render_widget(Clear, area);
    let height = 2.min(area.height);
    let rect = centered(area, area.width, height);
    let lines = vec![
        Line::from(Span::styled("Terminal too small", error_style())),
        Line::from(format!("Resize to at least {MIN_WIDTH}x{MIN_HEIGHT}")),
    ];
    frame.render_widget(
        Paragraph::new(lines),
        Rect::new(area.x, rect.y, area.width, height),
    );
}

fn draw_help(frame: &mut Frame, area: Rect) {
    let rows = [
        ("Tabs", "Tab / Shift+Tab or click a tab"),
        ("Select", "↑/↓ or j/k; mouse wheel or click a row"),
        ("Activate", "Enter / Space; click checkbox or field"),
        ("Adjust", "←/→ or h/l; ↑/↓ buttons reorder chain"),
        ("Edit", "Enter; type, ←/→/Home/End; Enter apply, Esc cancel"),
        ("Save", "s or [Save]"),
        ("Quit", "q or [Quit]; unsaved changes ask first"),
        ("Mouse", "click tabs, rows, checkboxes, arrows, buttons"),
        ("Mouse capture", "on by default; --no-mouse disables"),
        ("Help", "? or Esc closes this panel"),
    ];
    let width = area.width.saturating_sub(4).min(74);
    let height = (rows.len() as u16 + 4).min(area.height.saturating_sub(2));
    let rect = centered(area, width, height);
    frame.render_widget(Clear, rect);
    let block = Block::bordered()
        .title(" Keys & mouse ")
        .border_style(accent());
    let inner = block.inner(rect);
    frame.render_widget(block, rect);
    let lines: Vec<Line<'static>> = rows
        .iter()
        .map(|(key, description)| {
            Line::from(vec![
                Span::styled(format!(" {key:<15}"), accent()),
                Span::styled(*description, Style::default()),
            ])
        })
        .collect();
    frame.render_widget(Paragraph::new(lines), inner);
}

fn draw_quit_confirm(frame: &mut Frame, app: &mut App, area: Rect) {
    let width = area.width.saturating_sub(2).min(60);
    let height = 7.min(area.height.saturating_sub(2));
    let rect = centered(area, width, height);
    frame.render_widget(Clear, rect);
    let block = Block::bordered()
        .title(" Unsaved changes ")
        .border_style(warn_style());
    let inner = block.inner(rect);
    frame.render_widget(block, rect);
    let message = format!("Save changes to {} before quitting?", app.display_path());
    frame.render_widget(
        Paragraph::new(Line::from(Span::styled(
            truncate_chars(&message, inner.width as usize),
            Style::default(),
        ))),
        Rect::new(inner.x, inner.y, inner.width, 1),
    );
    if inner.height > 3 {
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(
                "s save & quit · d discard · Esc cancel",
                dim(),
            ))),
            Rect::new(inner.x, inner.y + 3, inner.width, 1),
        );
    }

    let buttons = [
        (" Save & quit ", Action::ModalSaveQuit, accent()),
        (" Discard ", Action::ModalDiscardQuit, warn_style()),
        (" Cancel ", Action::ModalCancel, dim()),
    ];
    let widths: Vec<u16> = buttons
        .iter()
        .map(|(label, _, _)| label.chars().count() as u16)
        .collect();
    let total = widths.iter().sum::<u16>() + 2 * (buttons.len() as u16 - 1);
    let line_y = inner.y + 2;
    let mut x = inner.x + inner.width.saturating_sub(total) / 2;
    for (index, ((label, action, style), width)) in buttons.iter().zip(widths).enumerate() {
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(*label, *style))),
            Rect::new(x, line_y, width, 1),
        );
        app.hits.push(HitRegion {
            rect: Rect::new(x, line_y, width, 1),
            action: action.clone(),
        });
        x += width;
        if index + 1 < buttons.len() {
            x += 2;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::backend::TestBackend;
    use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
    use ratatui::Terminal;
    use vygr_core::config::Config;

    use crate::commands::settings::model::{App, MouseAction, Scope};

    fn app_with(content: &str) -> (tempfile::TempDir, App) {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("config.toml");
        if !content.is_empty() {
            std::fs::write(&path, content).unwrap();
        }
        let app = App::new(path, Scope::User, Config::default()).unwrap();
        (tmp, app)
    }

    fn render(app: &mut App, width: u16, height: u16) -> String {
        let backend = TestBackend::new(width, height);
        let mut terminal = Terminal::new(backend).unwrap();
        terminal.draw(|frame| draw(frame, app)).unwrap();
        let buffer = terminal.backend().buffer();
        let width = buffer.area.width as usize;
        let mut out = String::new();
        for (index, cell) in buffer.content().iter().enumerate() {
            if index > 0 && index % width == 0 {
                out.push('\n');
            }
            out.push_str(cell.symbol());
        }
        out
    }

    fn click_action(app: &mut App, action: Action) {
        let hit = app
            .hits
            .iter()
            .find(|hit| hit.action == action)
            .unwrap_or_else(|| panic!("no hit region for {action:?}"))
            .clone();
        app.handle_mouse(
            MouseAction::Click,
            hit.rect.x + hit.rect.width / 2,
            hit.rect.y,
        );
    }

    #[test]
    fn providers_tab_renders_chain_and_mouse_toggles_provider_and_tabs() {
        let (_tmp, mut app) = app_with("default_provider = \"brave,ddgs\"\n");
        let text = render(&mut app, 96, 30);
        for needle in [
            "vygr settings",
            "user config",
            "Providers",
            "chain",
            "brave -> ddgs",
            "ddgs",
            "donsetch",
            "SearXNG URL",
            "[Save]",
            "[Quit]",
        ] {
            assert!(text.contains(needle), "missing {needle:?} in:\n{text}");
        }

        click_action(&mut app, Action::ToggleProvider("brave".into()));
        assert_eq!(app.chain, vec!["ddgs"]);
        let _ = render(&mut app, 96, 30);
        click_action(&mut app, Action::SwitchTab(Tab::Llm));
        assert_eq!(app.tab, Tab::Llm);
    }

    #[test]
    fn fetch_tab_renders_modes_and_arrow_hit_cycles_backend() {
        let (_tmp, mut app) = app_with("");
        app.apply_action(Action::SwitchTab(Tab::Fetch));
        let text = render(&mut app, 92, 26);
        for needle in [
            "How pages are fetched",
            "DonSeTch CLI:",
            "Backend",
            "donsetch first when installed",
            "HTTP -> Jina reader",
        ] {
            assert!(text.contains(needle), "missing {needle:?} in:\n{text}");
        }
        click_action(&mut app, Action::CycleFetch { forward: true });
        assert_eq!(app.fetch_backend, FetchMode::Donsetch);
    }

    #[test]
    fn research_and_llm_tabs_render_fields_and_open_editors() {
        let (_tmp, mut app) = app_with("");
        app.apply_action(Action::SwitchTab(Tab::Research));
        let text = render(&mut app, 92, 28);
        for needle in [
            "Defaults for research",
            "Depth min",
            "Budget (USD)",
            "Time range",
            "any",
        ] {
            assert!(text.contains(needle), "missing {needle:?} in:\n{text}");
        }
        click_action(&mut app, Action::CycleTimeRange { forward: true });
        assert_eq!(app.research.time_range.as_deref(), Some("day"));

        let _ = render(&mut app, 92, 28);
        click_action(
            &mut app,
            Action::EditField(EditField::Research(ResearchField::DepthMin)),
        );
        assert!(app.edit.is_some());
        let text = render(&mut app, 92, 28);
        assert!(text.contains("Edit Depth min:"), "{text}");
        app.handle_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
        assert!(app.edit.is_none());

        app.apply_action(Action::SwitchTab(Tab::Llm));
        let text = render(&mut app, 92, 28);
        for needle in ["Default LLM backend", "API key env var", "(not set)"] {
            assert!(text.contains(needle), "missing {needle:?} in:\n{text}");
        }
        click_action(&mut app, Action::EditField(EditField::Llm(LlmField::Model)));
        assert!(app.edit.is_some());
        let text = render(&mut app, 92, 28);
        assert!(text.contains("Edit Model:"), "{text}");
    }

    #[test]
    fn small_terminal_help_and_quit_modal_render_with_mouse_targets() {
        let (_tmp, mut app) = app_with("");
        let text = render(&mut app, 40, 12);
        assert!(text.contains("Terminal too small"), "{text}");
        assert!(app.hits.is_empty());

        let text = render(&mut app, 96, 30);
        assert!(text.contains("vygr settings"), "{text}");
        app.apply_action(Action::ToggleHelp);
        let text = render(&mut app, 96, 30);
        assert!(text.contains("Keys & mouse"), "{text}");
        assert!(text.contains("Tab / Shift+Tab"), "{text}");
        app.handle_mouse(MouseAction::Click, 0, 0);
        assert_eq!(app.modal, None);

        app.apply_action(Action::SwitchTab(Tab::Providers));
        app.toggle_provider("brave");
        app.handle_key(KeyEvent::new(KeyCode::Char('q'), KeyModifiers::NONE));
        assert_eq!(app.modal, Some(Modal::QuitConfirm));
        let text = render(&mut app, 96, 30);
        for needle in ["Unsaved changes", "Save & quit", "Discard", "Cancel"] {
            assert!(text.contains(needle), "missing {needle:?} in:\n{text}");
        }
        click_action(&mut app, Action::ModalCancel);
        assert_eq!(app.modal, None);
    }
}
