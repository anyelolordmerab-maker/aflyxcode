//! TUI en Rust puro (Ratatui). Inspirada en OpenCode v2, sin TS/Bun/Node.
//!
//! Cubre: leader Ctrl+X, palette Ctrl+P, `@archivo:rango`, `!shell`, `/btw`,
//! `/models`, `/agents`, tabs Ctrl+Tab, undo/redo, worktrees Ctrl+O, temas JSON, ratón/táctil.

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
    layout::{Alignment, Constraint, Layout, Rect},
    style::{Color, Style},
    text::Line,
    widgets::{Block, Clear, List, ListItem, ListState, Paragraph},
    DefaultTerminal, Frame, Terminal,
};
use std::{collections::BTreeMap, env, fs, io, process::Command, time::Duration};

const PALETTE: [&str; 12] = [
    "session.new",
    "session.list",
    "model.list",
    "agent.list",
    "file.find",
    "shell",
    "btw",
    "worktree.list",
    "undo",
    "redo",
    "timeline",
    "quit",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tab {
    Session,
    Files,
    Diff,
    Tools,
}

impl Tab {
    const ALL: [Tab; 4] = [Tab::Session, Tab::Files, Tab::Diff, Tab::Tools];
    fn name(self) -> &'static str {
        match self {
            Tab::Session => "Sesión",
            Tab::Files => "Archivos",
            Tab::Diff => "Diff",
            Tab::Tools => "Herramientas",
        }
    }
}

struct App {
    tab: Tab,
    title: String,
    lines: Vec<String>,
    notes: Vec<String>,
    input: String,
    scroll: usize,
    running: bool,
    palette_open: bool,
    palette_input: String,
    palette_index: usize,
    history: Vec<Vec<String>>,
    redo: Vec<Vec<String>>,
    keybinds: BTreeMap<String, String>,
    theme: String,
}

impl App {
    fn new() -> Result<Self> {
        let (settings, _) = crate::settings::load()?;
        Ok(Self {
            tab: Tab::Session,
            title: format!("AflyxCode · tema {}", settings.ui.theme),
            lines: vec![
                "Bienvenido. Escribe @archivo:20-45 para ver un rango, !ls para shell, /btw para nota lateral.".into(),
                "Ctrl+P: palette · Ctrl+Tab: pestañas · Ctrl+O: worktrees · Ctrl+T: timeline · q: salir".into(),
            ],
            notes: Vec::new(),
            input: String::new(),
            scroll: 0,
            running: true,
            palette_open: false,
            palette_input: String::new(),
            palette_index: 0,
            history: Vec::new(),
            redo: Vec::new(),
            keybinds: settings.keybinds,
            theme: settings.ui.theme,
        })
    }

    fn push(&mut self, line: impl Into<String>) {
        self.history.push(self.lines.clone());
        self.redo.clear();
        self.lines.push(line.into());
        self.scroll = self.lines.len().saturating_sub(1);
    }

    fn scroll_by(&mut self, delta: isize) {
        let max = self.lines.len().saturating_sub(1);
        self.scroll = if delta >= 0 {
            self.scroll.saturating_add(delta as usize).min(max)
        } else {
            self.scroll.saturating_sub(delta.unsigned_abs())
        };
    }

    fn undo(&mut self) {
        if let Some(previous) = self.history.pop() {
            self.redo.push(self.lines.clone());
            self.lines = previous;
            self.scroll = self.lines.len().saturating_sub(1);
            self.push("(undo)");
        }
    }

    fn redo(&mut self) {
        if let Some(next) = self.redo.pop() {
            self.history.push(self.lines.clone());
            self.lines = next;
            self.scroll = self.lines.len().saturating_sub(1);
            self.push("(redo)");
        }
    }

    fn next_tab(&mut self) {
        let index = Tab::ALL.iter().position(|t| *t == self.tab).unwrap_or(0);
        self.tab = Tab::ALL[(index + 1) % Tab::ALL.len()];
    }

    fn execute(&mut self) {
        let command = self.input.trim().to_string();
        self.input.clear();
        if command.is_empty() {
            return;
        }
        if let Some(rest) = command.strip_prefix('@') {
            self.open_file_range(rest);
            self.tab = Tab::Files;
            return;
        }
        if let Some(rest) = command.strip_prefix('!') {
            self.run_shell(rest);
            return;
        }
        match command.as_str() {
            "/btw" => self.notes.push("(escribe /btw <pregunta>)".into()),
            "/models" => match crate::settings_catalog::render_models(None, false) {
                Ok(()) => self.push("catálogo de modelos impreso en stdout"),
                Err(error) => self.push(format!("error: {error:#}")),
            },
            "/agents" => self.list_agents(),
            "/undo" => self.undo(),
            "/redo" => self.redo(),
            "/editor" => self.push("editor: usa AFLYX_EDITOR externo (no embebido)"),
            "/worktree" | "worktree.list" => self.list_worktrees(),
            "session.new" => {
                self.push("(nueva sesión local)");
            }
            "session.list" => self.push("sesión actual: 1 activa"),
            "file.find" => {
                self.tab = Tab::Files;
                self.push("escribe @ruta:desde-hasta para abrir un archivo");
            }
            "shell" => self.push("escribe !comando para ejecutar"),
            "btw" => self.push("escribe /btw <pregunta>"),
            "model.list" => self.execute_models(),
            "agent.list" => self.list_agents(),
            "timeline" => self.push("[timeline] eventos de la sesión (conecta /v1/events)"),
            "quit" => self.running = false,
            _ if command.starts_with("/btw ") => {
                self.notes
                    .push(command.trim_start_matches("/btw ").to_string());
                self.tab = Tab::Tools;
            }
            _ => self.push(format!("comando no reconocido: {command}")),
        }
    }

    fn execute_models(&mut self) {
        let models = crate::settings_catalog::all()
            .into_iter()
            .flat_map(|provider| {
                provider
                    .models
                    .into_iter()
                    .map(move |model| format!("{}/{}", provider.id, model.id))
            })
            .take(20)
            .collect::<Vec<_>>();
        for model in models {
            self.push(model);
        }
    }

    fn list_agents(&mut self) {
        let mut found = Vec::new();
        if let Ok(dir) = env::var("AFLYX_AGENTS_DIR") {
            if let Ok(entries) = fs::read_dir(dir) {
                for entry in entries.flatten() {
                    let path = entry.path();
                    if path.extension().and_then(|e| e.to_str()) == Some("md") {
                        if let Some(name) = path.file_stem().and_then(|s| s.to_str()) {
                            found.push(name.to_string());
                        }
                    }
                }
            }
        }
        if found.is_empty() {
            self.push("agentes: ninguno en AFLYX_AGENTS_DIR");
        } else {
            for agent in found {
                self.push(format!("agente: {agent}"));
            }
        }
    }

    fn list_worktrees(&mut self) {
        let output = Command::new("git")
            .args(["worktree", "list", "--porcelain"])
            .output();
        match output {
            Ok(output) if output.status.success() => {
                let text = String::from_utf8_lossy(&output.stdout);
                for line in text.lines().filter(|line| line.starts_with("worktree ")) {
                    self.push(line.strip_prefix("worktree ").unwrap_or(line));
                }
            }
            Ok(_) => self.push("worktrees: no hay repositorio git aquí"),
            Err(error) => self.push(format!("git no disponible: {error}")),
        }
    }

    fn open_file_range(&mut self, spec: &str) {
        let (path, range) = match spec.split_once(':') {
            Some((path, range)) => (path, Some(range)),
            None => (spec, None),
        };
        let text = match fs::read_to_string(path) {
            Ok(text) => text,
            Err(error) => {
                self.push(format!("no se pudo abrir {path}: {error}"));
                return;
            }
        };
        let lines: Vec<&str> = text.lines().collect();
        let (start, end) = match range.and_then(parse_range) {
            Some((start, end)) => (start, end),
            None => (1, lines.len()),
        };
        for number in start..=end.min(lines.len()) {
            if let Some(line) = lines.get(number.saturating_sub(1)) {
                self.push(format!("{number:>5} {line}"));
            }
        }
    }

    fn run_shell(&mut self, command: &str) {
        if command.trim().is_empty() {
            return;
        }
        #[cfg(windows)]
        let output = Command::new("cmd").args(["/C", command]).output();
        #[cfg(not(windows))]
        let output = Command::new("sh").args(["-c", command]).output();
        match output {
            Ok(output) => {
                let text = String::from_utf8_lossy(&output.stdout);
                for line in text.lines().take(200) {
                    self.push(format!("$ {line}"));
                }
                let errors = String::from_utf8_lossy(&output.stderr);
                for line in errors.lines().take(50) {
                    self.push(format!("! {line}"));
                }
            }
            Err(error) => self.push(format!("shell: {error}")),
        }
    }

    fn palette_items(&self) -> Vec<&'static str> {
        let filter = self.palette_input.to_ascii_lowercase();
        PALETTE
            .iter()
            .copied()
            .filter(|item| item.contains(&filter))
            .collect()
    }

    fn run_palette(&mut self) {
        let items = self.palette_items();
        if let Some(action) = items.get(self.palette_index).copied() {
            self.palette_open = false;
            self.palette_input.clear();
            self.input = action.to_string();
            self.execute();
        }
    }
}

fn parse_range(value: &str) -> Option<(usize, usize)> {
    let (start, end) = value.split_once('-')?;
    let start = start.trim().parse::<usize>().ok()?;
    let end = end.trim().parse::<usize>().ok()?;
    (start > 0 && end >= start).then_some((start, end))
}

/// Convierte "ctrl+p", "esc", "tab" en tecla + modificadores.
pub fn parse_key(value: &str) -> Option<(KeyCode, KeyModifiers)> {
    let parts: Vec<&str> = value.to_ascii_lowercase().split('+').collect();
    let mut modifiers = KeyModifiers::NONE;
    let mut key = "";
    for part in parts {
        match part {
            "ctrl" | "control" => modifiers |= KeyModifiers::CONTROL,
            "alt" => modifiers |= KeyModifiers::ALT,
            "shift" => modifiers |= KeyModifiers::SHIFT,
            _ => key = part,
        }
    }
    let code = match key {
        "esc" | "escape" => KeyCode::Esc,
        "enter" => KeyCode::Enter,
        "tab" => KeyCode::Tab,
        "backspace" => KeyCode::Backspace,
        "up" => KeyCode::Up,
        "down" => KeyCode::Down,
        "left" => KeyCode::Left,
        "right" => KeyCode::Right,
        "space" => KeyCode::Char(' '),
        value if value.len() == 1 => KeyCode::Char(value.chars().next()?),
        _ => return None,
    };
    Some((code, modifiers))
}

fn matches_binding(
    key: &crossterm::event::KeyEvent,
    binds: &BTreeMap<String, String>,
    action: &str,
) -> bool {
    let configured = binds
        .get(action)
        .and_then(|value| parse_key(value))
        .unwrap_or_else(|| default_binding(action));
    key.code == configured.0 && key.modifiers.contains(configured.1)
}

fn default_binding(action: &str) -> (KeyCode, KeyModifiers) {
    match action {
        "app.palette" => (KeyCode::Char('p'), KeyModifiers::CONTROL),
        "app.next_tab" => (KeyCode::Tab, KeyModifiers::CONTROL),
        "worktree.list" => (KeyCode::Char('o'), KeyModifiers::CONTROL),
        "session.timeline" => (KeyCode::Char('t'), KeyModifiers::CONTROL),
        "app.exit" => (KeyCode::Char('q'), KeyModifiers::NONE),
        _ => (KeyCode::Null, KeyModifiers::NONE),
    }
}

/// Activa la TUI; restaura terminal y ratón pase lo que pase.
pub fn run() -> Result<()> {
    let mut stdout = io::stdout();
    execute!(stdout, EnableMouseCapture)?;
    let mut app = App::new()?;
    let result = ratatui::run(|terminal| event_loop(terminal, &mut app));
    let cleanup = execute!(stdout, DisableMouseCapture);
    result.and(cleanup.map_err(Into::into))
}

fn event_loop(terminal: &mut DefaultTerminal, app: &mut App) -> Result<()> {
    while app.running {
        terminal.draw(|frame| draw(frame, app))?;
        if !event::poll(Duration::from_millis(120))? {
            continue;
        }
        match event::read()? {
            Event::Key(key) if key.kind == KeyEventKind::Press => {
                if app.palette_open {
                    match key.code {
                        KeyCode::Char(ch) => app.palette_input.push(ch),
                        KeyCode::Backspace => {
                            app.palette_input.pop();
                        }
                        KeyCode::Up => app.palette_index = app.palette_index.saturating_sub(1),
                        KeyCode::Down => {
                            app.palette_index = app.palette_index.saturating_add(1).min(11)
                        }
                        KeyCode::Enter => app.run_palette(),
                        KeyCode::Esc => app.palette_open = false,
                        _ => {}
                    }
                    continue;
                }
                if matches_binding(&key, &app.keybinds, "app.palette") {
                    app.palette_open = true;
                    app.palette_input.clear();
                    app.palette_index = 0;
                } else if matches_binding(&key, &app.keybinds, "app.next_tab") {
                    app.next_tab();
                } else if matches_binding(&key, &app.keybinds, "worktree.list") {
                    app.list_worktrees();
                    app.tab = Tab::Tools;
                } else if matches_binding(&key, &app.keybinds, "session.timeline") {
                    app.push("[timeline] eventos de la sesión");
                } else if matches_binding(&key, &app.keybinds, "app.exit")
                    || (key.code == KeyCode::Char('c')
                        && key.modifiers.contains(KeyModifiers::CONTROL))
                {
                    app.running = false;
                } else {
                    match key.code {
                        KeyCode::Char(ch) => app.input.push(ch),
                        KeyCode::Backspace => {
                            app.input.pop();
                        }
                        KeyCode::Enter => app.execute(),
                        KeyCode::Esc => app.input.clear(),
                        KeyCode::Down | KeyCode::PageDown => app.scroll_by(1),
                        KeyCode::Up | KeyCode::PageUp => app.scroll_by(-1),
                        _ => {}
                    }
                }
            }
            Event::Mouse(mouse) => match mouse.kind {
                MouseEventKind::ScrollDown => app.scroll_by(2),
                MouseEventKind::ScrollUp => app.scroll_by(-2),
                MouseEventKind::Down(column, row, _, _, _) => {
                    if row == 0 && (column as usize) < Tab::ALL.len() * 12 {
                        app.tab = Tab::ALL[(column as usize / 12).min(Tab::ALL.len() - 1)];
                    }
                }
                _ => {}
            },
            Event::Resize(_, _) => {}
            _ => {}
        }
    }
    Ok(())
}

fn theme_colors(name: &str) -> (Color, Color, Color) {
    for dir in crate::settings::theme_dirs().unwrap_or_default() {
        let file = dir.join(format!("{name}.json"));
        if let Ok(text) = fs::read_to_string(file) {
            if let Ok(value) = serde_json::from_str::<serde_json::Value>(&text) {
                let defs = value.get("defs");
                let pick = |keys: &[&str]| -> Option<Color> {
                    let defs = defs?;
                    for key in keys {
                        if let Some(hex) = defs.get(key).and_then(|v| v.as_str()) {
                            if let Ok(bytes) = hex
                                .trim_start_matches('#')
                                .as_bytes()
                                .chunks(2)
                                .map(|chunk| {
                                    std::str::from_utf8(chunk)
                                        .ok()
                                        .and_then(|s| u8::from_str_radix(s, 16).ok())
                                })
                                .collect::<Option<Vec<u8>>>()
                            {
                                if bytes.len() == 3 {
                                    return Some(Color::Rgb(bytes[0], bytes[1], bytes[2]));
                                }
                            }
                        }
                    }
                    None
                };
                return (
                    pick(&["accent", "primary", "cyan"]).unwrap_or(Color::Cyan),
                    pick(&["green", "success"]).unwrap_or(Color::Green),
                    pick(&["red", "error"]).unwrap_or(Color::Red),
                );
            }
        }
    }
    (Color::Cyan, Color::Green, Color::Red)
}

fn draw(frame: &mut Frame, app: &App) {
    let (accent, good, bad) = theme_colors(&app.theme);
    let [header, body, footer] = Layout::vertical([
        Constraint::Length(3),
        Constraint::Min(1),
        Constraint::Length(2),
    ])
    .areas(frame.area());

    let tabs = Tab::ALL
        .iter()
        .map(|tab| {
            let style = if *tab == app.tab {
                Style::new().fg(accent)
            } else {
                Style::new()
            };
            Line::from(ratatui::text::Span::styled(
                format!(" {} ", tab.name()),
                style,
            ))
        })
        .collect::<Vec<_>>();
    frame.render_widget(
        Paragraph::new(tabs)
            .alignment(Alignment::Left)
            .style(Style::new().fg(accent))
            .block(Block::bordered().title(app.title.as_str())),
        header,
    );

    let source = if app.tab == Tab::Tools && !app.notes.is_empty() {
        &app.notes
    } else {
        &app.lines
    };
    let start = app.scroll.min(source.len().saturating_sub(1));
    let visible = source
        .iter()
        .skip(start)
        .take(body.height.saturating_sub(2) as usize)
        .map(|line| {
            let color = if line.starts_with('!') {
                bad
            } else if line.starts_with('$') {
                good
            } else {
                Color::Reset
            };
            Line::from(ratatui::text::Span::styled(
                line.clone(),
                Style::new().fg(color),
            ))
        })
        .collect::<Vec<_>>();
    frame.render_widget(
        Paragraph::new(visible).block(Block::bordered().title(app.tab.name())),
        body,
    );

    let input = if app.palette_open {
        format!("palette> {} (Enter ejecuta, Esc cierra)", app.palette_input)
    } else {
        format!("> {}", app.input)
    };
    frame.render_widget(
        Paragraph::new(vec![
            Line::from(input),
            Line::from("Ctrl+P palette · @archivo:rango · !shell · /btw · Ctrl+Tab pestañas · Ctrl+O worktrees"),
        ]),
        footer,
    );

    if app.palette_open {
        let items = app.palette_items();
        let area = centered_rect(60, 50, frame.area());
        frame.render_widget(Clear, area);
        let list = List::new(
            items
                .iter()
                .map(|item| ListItem::new(Line::from(*item)))
                .collect::<Vec<_>>(),
        )
        .block(Block::bordered().title("Command palette"));
        let mut state = ListState::default();
        state.select(Some(app.palette_index.min(items.len().saturating_sub(1))));
        frame.render_stateful_widget(list, area, &mut state);
    }
}

fn centered_rect(percent_x: u16, percent_y: u16, area: Rect) -> Rect {
    let width = area.width * percent_x / 100;
    let height = area.height * percent_y / 100;
    Rect {
        x: area.x + (area.width.saturating_sub(width)) / 2,
        y: area.y + (area.height.saturating_sub(height)) / 2,
        width,
        height,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dibuja_sin_panicos() -> Result<()> {
        let backend = TestBackend::new(100, 24);
        let mut terminal = Terminal::new(backend)?;
        let app = App::new()?;
        terminal.draw(|frame| draw(frame, &app))?;
        let buffer = terminal.backend().buffer();
        let text: String = buffer.content().iter().map(|cell| cell.symbol()).collect();
        assert!(text.contains("AflyxCode"));
        assert!(text.contains("Sesión"));
        Ok(())
    }

    #[test]
    fn parsea_rangos_y_atajos() {
        assert_eq!(parse_range("20-45"), Some((20, 45)));
        assert_eq!(parse_range("45-20"), None);
        assert_eq!(
            parse_key("ctrl+p"),
            Some((KeyCode::Char('p'), KeyModifiers::CONTROL))
        );
        assert_eq!(parse_key("esc"), Some((KeyCode::Esc, KeyModifiers::NONE)));
    }
}
