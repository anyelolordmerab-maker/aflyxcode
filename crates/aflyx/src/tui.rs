//! TUI ligera en Rust puro (Ratatui 0.30 + Crossterm). Sin Electron ni TS.

use anyhow::Result;
use crossterm::{
    event::{
        self, DisableMouseCapture, EnableMouseCapture, Event, KeyCode, KeyEventKind, KeyModifiers,
        MouseEventKind,
    },
    execute,
};
use ratatui::{
    backend::TestBackend,
    layout::{Constraint, Layout},
    style::{Color, Style},
    widgets::{Block, Paragraph},
    DefaultTerminal, Frame, Terminal,
};
use std::{io, time::Duration};

struct App {
    title: String,
    lines: Vec<String>,
    scroll: usize,
    running: bool,
}

impl App {
    fn new() -> Self {
        Self {
            title: "AflyxCode · sesión local".to_string(),
            lines: vec![
                "Bienvenido a la TUI de AflyxCode.".to_string(),
                "q / Esc: salir · ↑/↓: desplazar · rueda: desplazar".to_string(),
                "Los paneles de sesión, diff y métricas se conectan a aflyxd.".to_string(),
            ],
            scroll: 0,
            running: true,
        }
    }

    fn scroll_by(&mut self, delta: isize) {
        let max = self.lines.len().saturating_sub(1);
        self.scroll = if delta >= 0 {
            self.scroll.saturating_add(delta as usize).min(max)
        } else {
            self.scroll.saturating_sub(delta.unsigned_abs())
        };
    }
}

/// Activa la TUI. Restaura el terminal y el ratón pase lo que pase.
pub fn run() -> Result<()> {
    let mut stdout = io::stdout();
    execute!(stdout, EnableMouseCapture)?;
    let mut app = App::new();
    let result = ratatui::run(|terminal| event_loop(terminal, &mut app));
    let cleanup = execute!(stdout, DisableMouseCapture);
    result.and(cleanup.map_err(Into::into))
}

fn event_loop(mut terminal: DefaultTerminal, app: &mut App) -> Result<()> {
    while app.running {
        terminal.draw(|frame| draw(frame, app))?;
        if !event::poll(Duration::from_millis(120))? {
            continue;
        }
        match event::read()? {
            Event::Key(key) if key.kind == KeyEventKind::Press => match key.code {
                KeyCode::Char('q') | KeyCode::Esc => app.running = false,
                KeyCode::Char('c') | KeyCode::Char('d')
                    if key.modifiers.contains(KeyModifiers::CONTROL) =>
                {
                    app.running = false;
                }
                KeyCode::Down | KeyCode::PageDown => app.scroll_by(1),
                KeyCode::Up | KeyCode::PageUp => app.scroll_by(-1),
                KeyCode::Char('t') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                    app.lines
                        .push("[timeline] eventos de la sesión".to_string());
                }
                _ => {}
            },
            Event::Mouse(mouse) => match mouse.kind {
                MouseEventKind::ScrollDown => app.scroll_by(2),
                MouseEventKind::ScrollUp => app.scroll_by(-2),
                _ => {}
            },
            Event::Resize(_, _) => {}
            _ => {}
        }
    }
    Ok(())
}

fn draw(frame: &mut Frame, app: &App) {
    let [header, body, footer] = Layout::vertical([
        Constraint::Length(3),
        Constraint::Min(1),
        Constraint::Length(1),
    ])
    .areas(frame.area());

    frame.render_widget(
        Paragraph::new(app.title.as_str())
            .style(Style::new().fg(Color::Cyan))
            .block(Block::bordered().title("AflyxCode")),
        header,
    );

    let start = app.scroll.min(app.lines.len().saturating_sub(1));
    let visible = app
        .lines
        .iter()
        .skip(start)
        .cloned()
        .collect::<Vec<_>>()
        .join("\n");
    frame.render_widget(
        Paragraph::new(visible).block(Block::bordered().title("Sesión")),
        body,
    );

    frame.render_widget(
        Paragraph::new("q/Esc salir · ↑/↓ o rueda: desplazar · Ctrl+T: timeline"),
        footer,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dibuja_la_tui_sin_panicos() -> Result<()> {
        let backend = TestBackend::new(80, 20);
        let mut terminal = Terminal::new(backend)?;
        let app = App::new();
        terminal.draw(|frame| draw(frame, &app))?;
        let buffer = terminal.backend().buffer();
        let text: String = buffer.content().iter().map(|cell| cell.symbol()).collect();
        assert!(text.contains("AflyxCode"));
        assert!(text.contains("Sesión"));
        Ok(())
    }

    #[test]
    fn scroll_está_acotado() {
        let mut app = App::new();
        app.scroll_by(-5);
        assert_eq!(app.scroll, 0);
        app.scroll_by(999);
        assert_eq!(app.scroll, app.lines.len() - 1);
    }
}
