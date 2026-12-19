//! `vygr settings` (alias `setup`): interactive TUI for the common Voyager
//! settings — provider chain and order, fetch backend, research defaults and
//! LLM defaults. Edits the user config (or the project `.voyager.toml` with
//! `--project`) while preserving keys the TUI does not expose.

mod model;
mod store;
mod ui;

use std::io::{self, IsTerminal, Write};
use std::path::PathBuf;
use std::time::Duration;

use clap::Args as ClapArgs;
use ratatui::crossterm::event::{
    self, DisableMouseCapture, EnableMouseCapture, Event, KeyEventKind, MouseButton, MouseEventKind,
};
use ratatui::crossterm::execute;
use ratatui::DefaultTerminal;
use vygr_core::config::Config;
use vygr_core::VygrError;

use model::{App, MouseAction, Scope};

#[derive(Debug, ClapArgs)]
pub struct Args {
    /// Edit the project .voyager.toml instead of the user config
    #[arg(long)]
    pub project: bool,

    /// Disable terminal mouse capture (keyboard-only)
    #[arg(long)]
    pub no_mouse: bool,
}

pub fn run(args: Args, cfg: &Config) -> Result<(), VygrError> {
    if !io::stdin().is_terminal() || !io::stdout().is_terminal() {
        return Err(VygrError::Config(
            "vygr settings requires an interactive terminal; use `vygr config --format json` for scripts"
                .to_string(),
        ));
    }

    let (path, scope) = target_path(args.project)?;
    let mut app = App::new(path, scope, cfg.clone())?;

    let mut terminal = ratatui::try_init().map_err(VygrError::Io)?;
    struct Restore;
    impl Drop for Restore {
        fn drop(&mut self) {
            let _ = ratatui::try_restore();
        }
    }
    let _restore = Restore;
    let _mouse = if args.no_mouse {
        None
    } else {
        Some(MouseGuard::enable()?)
    };

    event_loop(&mut terminal, &mut app)
}

fn target_path(project: bool) -> Result<(PathBuf, Scope), VygrError> {
    if project {
        let cwd = std::env::current_dir().map_err(VygrError::Io)?;
        let mut dir = cwd.clone();
        loop {
            let candidate = dir.join(".voyager.toml");
            if candidate.is_file() {
                return Ok((candidate, Scope::Project));
            }
            if !dir.pop() {
                return Ok((cwd.join(".voyager.toml"), Scope::Project));
            }
        }
    }
    let path = Config::user_config_path().ok_or_else(|| {
        VygrError::Config("cannot determine the user config directory".to_string())
    })?;
    Ok((path, Scope::User))
}

struct MouseGuard;

impl MouseGuard {
    fn enable() -> Result<Self, VygrError> {
        let mut out = io::stdout();
        execute!(out, EnableMouseCapture).map_err(VygrError::Io)?;
        out.flush().map_err(VygrError::Io)?;
        Ok(Self)
    }
}

impl Drop for MouseGuard {
    fn drop(&mut self) {
        let mut out = io::stdout();
        let _ = execute!(out, DisableMouseCapture);
        let _ = out.flush();
    }
}

fn event_loop(terminal: &mut DefaultTerminal, app: &mut App) -> Result<(), VygrError> {
    loop {
        terminal
            .draw(|frame| ui::draw(frame, app))
            .map_err(VygrError::Io)?;
        if app.should_quit {
            return Ok(());
        }
        if event::poll(Duration::from_millis(200)).map_err(VygrError::Io)? {
            match event::read().map_err(VygrError::Io)? {
                Event::Key(key)
                    if matches!(key.kind, KeyEventKind::Press | KeyEventKind::Repeat) =>
                {
                    app.handle_key(key);
                }
                Event::Mouse(mouse) => match mouse.kind {
                    MouseEventKind::Down(MouseButton::Left) => {
                        app.handle_mouse(MouseAction::Click, mouse.column, mouse.row);
                    }
                    MouseEventKind::ScrollUp => {
                        app.handle_mouse(MouseAction::ScrollUp, mouse.column, mouse.row);
                    }
                    MouseEventKind::ScrollDown => {
                        app.handle_mouse(MouseAction::ScrollDown, mouse.column, mouse.row);
                    }
                    _ => {}
                },
                _ => {}
            }
        }
    }
}
