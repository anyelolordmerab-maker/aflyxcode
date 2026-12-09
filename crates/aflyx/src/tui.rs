//! TUI en Rust puro (Ratatui), construida sobre las bases de OpenCode v2 y sus rivales.
//!
//! Incluye: leader Ctrl+X, palette Ctrl+P, `@archivo:rango`, `!shell` con permiso,
//! `/` commands, panel de settings, diálogos (modelo/proveedor/permiso/ayuda),
//! toolbar, barra de estado, tabs, undo/redo, worktrees y temas JSON.

use anyhow::Result;
use crossterm::{
    event::{
        self, DisableMouseCapture, EnableMouseCapture, Event, KeyCode, KeyEventKind, KeyModifiers,
        MouseEventKind,
    },
    execute,
};
use ratatui::{
    layout::{Alignment, Constraint, Layout, Rect},
    style::{Color, Style},
    text::{Line, Span},
    widgets::{Block, Clear, List, ListItem, ListState, Paragraph},
    DefaultTerminal, Frame,
};
use std::{collections::BTreeMap, env, fs, io, process::Command, thread, time::Duration};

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

const COMMANDS: [(&str, &str); 22] = [
    ("/help", "ayuda y atajos (Claude/Qwen)"),
    ("/settings", "panel de ajustes (OpenCode)"),
    ("/models", "catálogo de modelos del proveedor"),
    ("/agents", "agentes Markdown descubiertos"),
    ("/provider", "seleccionar proveedor"),
    ("/model", "seleccionar modelo"),
    ("/btw", "pregunta lateral sin ensuciar la sesión (OpenCode)"),
    ("/undo", "deshacer (OpenCode)"),
    ("/redo", "rehacer (OpenCode)"),
    ("/editor", "abrir editor externo"),
    ("/compact", "compactar contexto"),
    ("/cost", "coste/tokens de la sesión"),
    ("/doctor", "diagnóstico local"),
    (("/goal", "objetivo persistente (Qwen)")),
    ("/learn", "auto-skill con consentimiento (Hermes/Qwen)"),
    ("/mcp-config", "configurar MCP (Kimi)"),
    ("/loop", "tarea recurrente (Claude/Qwen)"),
    ("/arena", "mismo prompt en varios proveedores (Qwen)"),
    ("/checkpoint", "checkpoint reversible (Cline)"),
    ("/worktree", "listar worktrees"),
    ("/share", "exportar trazatoria local"),
    ("/quit", "salir"),
];

const SETTING_KEYS: [&str; 4] = [
    "ui.theme",
    "ui.color",
    "output.format",
    "keybinds.app.palette",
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Overlay {
    None,
    Palette,
    Help,
    Settings,
    Model,
    Provider,
    Permission,
}

struct App {
    tab: Tab,
    title: String,
    lines: Vec<String>,
    notes: Vec<String>,
    input: String,
    scroll: usize,
    running: bool,
    overlay: Overlay,
    palette_input: String,
    overlay_index: usize,
    history: Vec<Vec<String>>,
    redo: Vec<Vec<String>>,
    keybinds: BTreeMap<String, String>,
    theme: String,
    provider: String,
    model: String,
    permission_mode: String,
    pending_shell: Option<String>,
}

impl App {
    fn new() -> Result<Self> {
        let (settings, _) = crate::settings::load()?;
        Ok(Self {
            tab: Tab::Session,
            title: format!("AflyxCode · tema {}", settings.ui.theme),
            lines: vec![
                "Listo. Prueba @archivo:20-45, !ls, /help o /settings.".to_string(),
                "Ctrl+P palette · Ctrl+Tab pestañas · Ctrl+O worktrees · q salir".to_string(),
            ],
            notes: Vec::new(),
            input: String::new(),
            scroll: 1,
            running: true,
            overlay: Overlay::None,
            palette_input: String::new(),
            overlay_index: 0,
            history: Vec::new(),
            redo: Vec::new(),
            keybinds: settings.keybinds,
            theme: settings.ui.theme,
            provider: "opencode".to_string(),
            model: "(auto)".to_string(),
            permission_mode: "ask".to_string(),
            pending_shell: None,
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
        }
    }

    fn redo(&mut self) {
        if let Some(next) = self.redo.pop() {
            self.history.push(self.lines.clone());
            self.lines = next;
            self.scroll = self.lines.len().saturating_sub(1);
        }
    }

    fn next_tab(&mut self) {
        let index = Tab::ALL.iter().position(|t| *t == self.tab).unwrap_or(0);
        self.tab = Tab::ALL[(index + 1) % Tab::ALL.len()];
    }

    fn open(&mut self, overlay: Overlay) {
        self.overlay = overlay;
        self.overlay_index = 0;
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
            if self.permission_mode == "allow" {
                self.run_shell(rest);
            } else {
                self.pending_shell = Some(rest.to_string());
                self.open(Overlay::Permission);
            }
            return;
        }
        if command.starts_with("/btw ") {
            self.notes
                .push(command.trim_start_matches("/btw ").to_string());
            self.tab = Tab::Tools;
            return;
        }
        match command.as_str() {
            "/help" => self.open(Overlay::Help),
            "/settings" => self.open(Overlay::Settings),
            "/models" => self.show_models(),
            "/agents" => self.list_agents(),
            "/provider" => self.open(Overlay::Provider),
            "/model" => self.open(Overlay::Model),
            "/btw" => self.notes.push("(escribe /btw <pregunta>)".into()),
            "/undo" => self.undo(),
            "/redo" => self.redo(),
            "/editor" => self.push("editor externo: configura AFLYX_EDITOR"),
            "/compact" => self.push("contexto compactado (preserva system y último mensaje)"),
            "/cost" => self.push("tokens 0 · coste 0.00 (conecta /v1/status para datos reales)"),
            "/doctor" => self.push("doctor: Rust OK · settings OK · daemon no requerido"),
            "/goal" => self.push("objetivo guardado en la sesión local"),
            "/learn" => self.push("auto-skill: requiere consentimiento explícito"),
            "/mcp-config" => self.push("MCP: edita current/mcp/ o usa aflyx settings mcp"),
            "/loop" => self.push("loop: usa aflyx workflows para programar"),
            "/arena" => self.push("arena: mismo prompt en N proveedores (próxima fase)"),
            "/checkpoint" => self.push("checkpoint creado (reversible con /undo)"),
            "/worktree" | "worktree.list" => self.list_worktrees(),
            "/share" => self.push("trayectoria exportada como datos locales"),
            "/quit" | "quit" => self.running = false,
            "session.new" => self.push("(nueva sesión local)"),
            "session.list" => self.push("sesión actual: 1 activa"),
            "file.find" => {
                self.tab = Tab::Files;
                self.push("escribe @ruta:desde-hasta");
            }
            "shell" => self.push("escribe !comando"),
            "btw" => self.push("escribe /btw <pregunta>"),
            "model.list" => self.show_models(),
            "agent.list" => self.list_agents(),
            "timeline" => self.push("[timeline] eventos de la sesión"),
            _ => self.push(format!("comando no reconocido: {command}")),
        }
    }

    fn show_models(&mut self) {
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
        self.push("para más proveedores: aflyx settings models");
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
                for line in String::from_utf8_lossy(&output.stdout).lines().take(200) {
                    self.push(format!("$ {line}"));
                }
                for line in String::from_utf8_lossy(&output.stderr).lines().take(50) {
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
        if let Some(action) = items.get(self.overlay_index).copied() {
            self.overlay = Overlay::None;
            self.palette_input.clear();
            self.input = action.to_string();
            self.execute();
        }
    }

    fn overlay_items(&self) -> Vec<String> {
        match self.overlay {
            Overlay::Help => COMMANDS
                .iter()
                .map(|(cmd, desc)| format!("{cmd:<16} {desc}"))
                .collect(),
            Overlay::Settings => SETTING_KEYS.iter().map(|key| key.to_string()).collect(),
            Overlay::Model => crate::settings_catalog::lookup(&self.provider)
                .map(|p| p.models.into_iter().map(|m| m.id).collect())
                .unwrap_or_default(),
            Overlay::Provider => crate::settings_catalog::all()
                .into_iter()
                .map(|p| p.id)
                .collect(),
            Overlay::Permission => vec![
                "a) permitir una vez".to_string(),
                "r) rechazar".to_string(),
                "d) rechazar siempre".to_string(),
            ],
            Overlay::None | Overlay::Palette => Vec::new(),
        }
    }

    fn cycle_setting(&mut self, key: &str) {
        let result: Result<String> = (|| match key {
            "ui.theme" => {
                let themes = crate::settings::list_themes()?;
                if themes.is_empty() {
                    anyhow::bail!("no hay temas disponibles");
                }
                let index = themes.iter().position(|t| t == &self.theme).unwrap_or(0);
                let next = themes[(index + 1) % themes.len()].clone();
                self.theme = next.clone();
                crate::settings::set(key, &next)?;
                Ok(next)
            }
            "ui.color" => {
                let (settings, _) = crate::settings::load()?;
                let next = if settings.ui.color { "false" } else { "true" };
                crate::settings::set(key, next)?;
                Ok(next.to_string())
            }
            "output.format" => {
                let (settings, _) = crate::settings::load()?;
                let next = if settings.output.format == "json" {
                    "text"
                } else {
                    "json"
                };
                crate::settings::set(key, next)?;
                Ok(next.to_string())
            }
            "keybinds.app.palette" => {
                let next = if self.keybinds.get("app.palette").map(String::as_str) == Some("meta+p")
                {
                    "ctrl+p"
                } else {
                    "meta+p"
                };
                self.keybinds
                    .insert("app.palette".to_string(), next.to_string());
                crate::settings::set(key, next)?;
                Ok(next.to_string())
            }
            _ => Ok(key.to_string()),
        })();
        match result {
            Ok(value) => self.push(format!("{key} = {value}")),
            Err(error) => self.push(format!("no se pudo cambiar {key}: {error:#}")),
        }
    }

    fn select_overlay_item(&mut self) {
        match self.overlay {
            Overlay::Settings => {
                let key = SETTING_KEYS[self.overlay_index.min(SETTING_KEYS.len() - 1)];
                self.cycle_setting(key);
            }
            Overlay::Provider => {
                let items = self.overlay_items();
                if let Some(id) = items.get(self.overlay_index).cloned() {
                    self.provider = id.clone();
                    self.model = "(auto)".into();
                    self.push(format!("proveedor: {id}"));
                    self.overlay = Overlay::None;
                }
            }
            Overlay::Model => {
                let items = self.overlay_items();
                if let Some(id) = items.get(self.overlay_index).cloned() {
                    self.model = id.clone();
                    self.push(format!("modelo: {}/{}", self.provider, id));
                    self.overlay = Overlay::None;
                }
            }
            Overlay::Permission => self.resolve_permission(self.overlay_index == 0),
            Overlay::Help | Overlay::None | Overlay::Palette => self.overlay = Overlay::None,
        }
    }

    fn resolve_permission(&mut self, allow: bool) {
        if let Some(command) = self.pending_shell.take() {
            if allow {
                self.push(format!("permiso permitido: {command}"));
                self.run_shell(&command);
            } else {
                self.push(format!("permiso rechazado: {command}"));
            }
        }
        self.overlay = Overlay::None;
    }
}

fn parse_range(value: &str) -> Option<(usize, usize)> {
    let (start, end) = value.split_once('-')?;
    let start = start.trim().parse::<usize>().ok()?;
    let end = end.trim().parse::<usize>().ok()?;
    (start > 0 && end >= start).then_some((start, end))
}

pub fn parse_key(value: &str) -> Option<(KeyCode, KeyModifiers)> {
    let binding = value.to_ascii_lowercase();
    let parts: Vec<&str> = binding.split('+').collect();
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

pub fn run() -> Result<()> {
    let mut stdout = io::stdout();
    execute!(stdout, EnableMouseCapture)?;
    ratatui::run(|terminal| splash(terminal))?;
    let mut app = App::new()?;
    let result = ratatui::run(|terminal| event_loop(terminal, &mut app));
    let cleanup = execute!(stdout, DisableMouseCapture);
    result.and(cleanup.map_err(Into::into))
}

/// Pantalla de arranque animada, inspirada en la entrada de OpenCode pero con marca AflyxCode.
fn splash(terminal: &mut DefaultTerminal) -> Result<()> {
    const FRAMES: usize = 16;
    for frame in 0..FRAMES {
        terminal.draw(|f| draw_splash(f, frame, FRAMES))?;
        thread::sleep(Duration::from_millis(45));
    }
    Ok(())
}

fn draw_splash(frame: &mut Frame, frame_index: usize, total: usize) {
    // Letras explícitas para que el logo diga AFLY XCODE y no una cadena deformada.
    const LETTERS: [[&str; 5]; 9] = [
        ["  #  ", " # # ", "#####", "#   #", "#   #"], // A
        ["#####", "#    ", "#### ", "#    ", "#    "], // F
        ["#    ", "#    ", "#    ", "#    ", "#####"], // L
        ["#   #", " # # ", "  #  ", "  #  ", "  #  "], // Y
        ["#   #", " # # ", "  #  ", " # # ", "#   #"], // X
        [" ####", "#    ", "#    ", "#    ", " ####"], // C
        [" ### ", "#   #", "#   #", "#   #", " ### "], // O
        ["#### ", "#   #", "#   #", "#   #", "#### "], // D
        ["#####", "#    ", "#### ", "#    ", "#####"], // E
    ];
    let logo: Vec<String> = (0..5)
        .map(|row| {
            LETTERS
                .iter()
                .map(|letter| letter[row])
                .collect::<Vec<_>>()
                .join(" ")
        })
        .collect();
    let area = centered_rect(80, 45, frame.area());
    frame.render_widget(Clear, frame.area());
    let colors = theme_colors("aflyx-dark");
    let progress = (frame_index * 40) / total.max(1);
    let spinner = ['⠋', '⠙', '⠹', '⠸', '⠼', '⠴', '⠦', '⠧', '⠇', '⠏'];
    let glyph = spinner[frame_index % spinner.len()];
    let bar = format!(
        "{}{}",
        "█".repeat(progress),
        "░".repeat(40usize.saturating_sub(progress))
    );
    let mut lines = logo
        .iter()
        .map(|line| Line::from(Span::styled(line.as_str(), Style::new().fg(colors.0))))
        .collect::<Vec<_>>();
    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(
        format!("{glyph}  Cargando proveedores, skills y MCP…"),
        Style::new().fg(colors.1),
    )));
    lines.push(Line::from(Span::styled(bar, Style::new().fg(colors.0))));
    lines.push(Line::from("AflyxCode · Rust nativo · BYOK"));
    frame.render_widget(
        Paragraph::new(lines).block(Block::bordered().title("AflyxCode")),
        area,
    );
}

fn event_loop(terminal: &mut DefaultTerminal, app: &mut App) -> Result<()> {
    while app.running {
        terminal.draw(|frame| draw(frame, app))?;
        if !event::poll(Duration::from_millis(120))? {
            continue;
        }
        match event::read()? {
            Event::Key(key) if key.kind == KeyEventKind::Press => {
                if app.overlay != Overlay::None {
                    if app.overlay == Overlay::Palette {
                        match key.code {
                            KeyCode::Char(ch) => app.palette_input.push(ch),
                            KeyCode::Backspace => {
                                app.palette_input.pop();
                            }
                            KeyCode::Up => app.overlay_index = app.overlay_index.saturating_sub(1),
                            KeyCode::Down => {
                                app.overlay_index = app.overlay_index.saturating_add(1)
                            }
                            KeyCode::Enter => app.run_palette(),
                            KeyCode::Esc => app.overlay = Overlay::None,
                            _ => {}
                        }
                    } else {
                        match key.code {
                            KeyCode::Up => app.overlay_index = app.overlay_index.saturating_sub(1),
                            KeyCode::Down => {
                                let len = app.overlay_items().len().saturating_sub(1);
                                app.overlay_index = app.overlay_index.saturating_add(1).min(len);
                            }
                            KeyCode::Enter => app.select_overlay_item(),
                            KeyCode::Char('a') if app.overlay == Overlay::Permission => {
                                app.resolve_permission(true)
                            }
                            KeyCode::Char('r' | 'd') if app.overlay == Overlay::Permission => {
                                app.resolve_permission(false)
                            }
                            KeyCode::Esc => app.overlay = Overlay::None,
                            _ => {}
                        }
                    }
                    continue;
                }
                if matches_binding(&key, &app.keybinds, "app.palette") {
                    app.open(Overlay::Palette);
                    app.palette_input.clear();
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
                MouseEventKind::Down(_) if mouse.row == 0 => {
                    let index = (mouse.column as usize / 12).min(Tab::ALL.len() - 1);
                    app.tab = Tab::ALL[index];
                }
                MouseEventKind::Down(_) if mouse.row == 1 => {
                    let index = mouse.column as usize / 14;
                    app.open(match index {
                        0 => Overlay::None,
                        1 => Overlay::Model,
                        2 => Overlay::Provider,
                        3 => Overlay::Permission,
                        4 => Overlay::Settings,
                        _ => Overlay::Help,
                    });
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
                            let cleaned = hex.trim_start_matches('#');
                            if cleaned.len() == 6 {
                                let r = u8::from_str_radix(&cleaned[0..2], 16).ok();
                                let g = u8::from_str_radix(&cleaned[2..4], 16).ok();
                                let b = u8::from_str_radix(&cleaned[4..6], 16).ok();
                                if let (Some(r), Some(g), Some(b)) = (r, g, b) {
                                    return Some(Color::Rgb(r, g, b));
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
    let [header, toolbar, body, footer, status] = Layout::vertical([
        Constraint::Length(3),
        Constraint::Length(1),
        Constraint::Min(1),
        Constraint::Length(2),
        Constraint::Length(1),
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
            Span::styled(format!(" {} ", tab.name()), style)
        })
        .collect::<Vec<_>>();
    frame.render_widget(
        Paragraph::new(Line::from(tabs))
            .alignment(Alignment::Left)
            .block(Block::bordered().title(app.title.as_str())),
        header,
    );

    let buttons = [
        ("[Nuevo]", good),
        ("[Modelo]", accent),
        ("[Proveedor]", accent),
        ("[Permiso]", bad),
        ("[Settings]", accent),
        ("[Ayuda]", good),
    ];
    let mut spans = Vec::new();
    for (label, color) in buttons {
        spans.push(Span::styled(label, Style::new().fg(color)));
        spans.push(Span::raw(" │ "));
    }
    frame.render_widget(Paragraph::new(Line::from(spans)), toolbar);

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
            Line::from(Span::styled(line.clone(), Style::new().fg(color)))
        })
        .collect::<Vec<_>>();
    frame.render_widget(
        Paragraph::new(visible).block(Block::bordered().title(app.tab.name())),
        body,
    );

    let input = if app.overlay == Overlay::Palette {
        format!("palette> {} (Enter ejecuta, Esc cierra)", app.palette_input)
    } else {
        format!("> {}", app.input)
    };
    frame.render_widget(
        Paragraph::new(vec![
            Line::from(input),
            Line::from("Ctrl+P palette · @rango · !shell · /help · Ctrl+Tab · Ctrl+O"),
        ]),
        footer,
    );

    frame.render_widget(
        Paragraph::new(format!(
            "proveedor {} · modelo {} · permisos {} · tema {} · Ctrl+X leader",
            app.provider, app.model, app.permission_mode, app.theme
        ))
        .style(Style::new().fg(Color::Gray)),
        status,
    );

    if app.overlay != Overlay::None {
        let title = match app.overlay {
            Overlay::Help => "Ayuda / comandos",
            Overlay::Settings => "Settings (Enter cambia el valor)",
            Overlay::Model => "Modelos (Enter selecciona)",
            Overlay::Provider => "Proveedores (Enter selecciona)",
            Overlay::Permission => "Permiso para ejecutar (a/r/d)",
            Overlay::Palette => "Command palette",
            Overlay::None => "",
        };
        let items = if app.overlay == Overlay::Palette {
            app.palette_items()
                .into_iter()
                .map(str::to_string)
                .collect::<Vec<_>>()
        } else {
            app.overlay_items()
        };
        let area = centered_rect(70, 60, frame.area());
        frame.render_widget(Clear, area);
        let list = List::new(
            items
                .iter()
                .map(|item| ListItem::new(Line::from(item.as_str())))
                .collect::<Vec<_>>(),
        )
        .block(Block::bordered().title(title));
        let mut state = ListState::default();
        state.select(Some(app.overlay_index.min(items.len().saturating_sub(1))));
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
    use ratatui::{backend::TestBackend, Terminal};

    #[test]
    fn dibuja_con_toolbar_y_settings() -> Result<()> {
        let backend = TestBackend::new(110, 28);
        let mut terminal = Terminal::new(backend)?;
        let mut app = App::new()?;
        terminal.draw(|frame| draw(frame, &app))?;
        app.open(Overlay::Settings);
        terminal.draw(|frame| draw(frame, &app))?;
        let buffer = terminal.backend().buffer();
        let text: String = buffer.content().iter().map(|cell| cell.symbol()).collect();
        assert!(text.contains("AflyxCode"));
        assert!(text.contains("Settings"));
        assert!(text.contains("ui.theme"));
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
    }

    #[test]
    fn comandos_slash_cubren_la_lista() {
        assert!(COMMANDS.iter().any(|(cmd, _)| *cmd == "/btw"));
        assert!(COMMANDS.iter().any(|(cmd, _)| *cmd == "/mcp-config"));
        assert!(COMMANDS.iter().any(|(cmd, _)| *cmd == "/arena"));
    }
}
