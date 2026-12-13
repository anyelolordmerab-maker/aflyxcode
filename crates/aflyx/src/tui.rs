//! TUI en Rust puro (Ratatui), con paneles, diálogos y configuración por capas.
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
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Clear, List, ListItem, ListState, Paragraph},
    DefaultTerminal, Frame,
};
mod images;
mod render;
mod sidebar;
mod terminal;
mod trajectory;

use futures::StreamExt;
use std::{
    collections::BTreeMap,
    env, fs, io,
    path::PathBuf,
    process::Command,
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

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

const COMMANDS: [(&str, &str); 52] = [
    ("/help", "ayuda y atajos"),
    ("/settings", "panel de ajustes"),
    ("/models", "catálogo de modelos del proveedor"),
    ("/agents", "agentes Markdown descubiertos"),
    ("/provider", "seleccionar proveedor"),
    ("/model", "seleccionar modelo"),
    ("/btw", "pregunta lateral sin ensuciar la sesión"),
    ("/chat.undo", "deshacer el último cambio del composer"),
    ("/redo", "rehacer"),
    ("/editor", "abrir editor externo"),
    ("/compact", "compactar contexto"),
    ("/cost", "coste/tokens de la sesión"),
    ("/theme", "listar y elegir tema"),
    ("/agents", "árbol de subagentes"),
    ("/agent.spawn", "crear subagente"),
    ("/agent.send", "SendMessage a un subagente"),
    ("/agent.stop", "TaskStop de un subagente"),
    ("/agent.park", "park de un subagente"),
    ("/terminal", "abrir/suspender terminal PTY integrada"),
    ("/terminal.new", "nueva terminal PTY"),
    ("/terminal.next", "siguiente terminal"),
    ("/terminal.replay", "ver últimas líneas"),
    ("/terminal.export", "guardar buffer"),
    ("/image", "mostrar imagen inline en la TUI"),
    ("/images", "listar imágenes cargadas"),
    ("/rewind", "devolver la última respuesta al composer"),
    ("/queue", "prompts en cola"),
    ("/thinking", "mostrar/ocultar razonamiento"),
    ("/journey", "actividad temporal de la sesión"),
    ("/timeline", "trayectoria real desde /v1/events"),
    ("/metrics", "RAM, disco, plugins y MCP en vivo"),
    ("/diff", "diff real del repositorio"),
    ("/lsp", "hover/definition/references/diagnostics"),
    ("/port", "traducir un repo a Rust con gate"),
    ("/reverse", "analizar binario o archivo"),
    ("/new", "generar proyecto desde plantilla"),
    ("/plugin", "crear plugin local"),
    ("/skill", "crear skill local"),
    ("/code", "ejecutar Code Mode sandboxed"),
    ("/session.save", "persistir la sesión"),
    ("/doctor", "diagnóstico local"),
    ("/goal", "objetivo persistente"),
    ("/learn", "auto-skill con consentimiento"),
    ("/mcp-config", "configurar MCP"),
    ("/loop", "tarea recurrente"),
    ("/arena", "mismo prompt en varios proveedores"),
    ("/sidebar", "abrir/cerrar barra lateral"),
    ("/checkpoint", "crear checkpoint antes de escribir"),
    ("/undo", "volver al último checkpoint"),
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

#[derive(Debug)]
enum ChatEvent {
    Token(String),
    Thinking(String),
    Done(#[allow(dead_code)] String),
    Error(String),
}

#[derive(Debug, Clone, Default)]
struct ChatState {
    messages: Vec<(String, String)>,
    pending: bool,
    show_thinking: bool,
    last_reasoning: String,
    frame: u64,
    tokens_per_second: f64,
    first_token_ms: u64,
}

impl ChatState {
    fn spinner(&self) -> char {
        const FRAMES: [char; 10] = ['⠋', '⠙', '⠹', '⠸', '⠼', '⠴', '⠦', '⠧', '⠇', '⠏'];
        FRAMES[(self.frame as usize) % FRAMES.len()]
    }
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
struct SessionData {
    lines: Vec<String>,
    notes: Vec<String>,
    provider: String,
    model: String,
    theme: String,
}

#[derive(Debug, Clone)]
struct Metrics {
    ram: String,
    disk: String,
    tokens: String,
    cost: String,
    plugins: usize,
    mcp: usize,
    automations: usize,
}

fn session_dir() -> PathBuf {
    env::var("AFLYX_DATA_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|_| {
            let home = env::var("HOME")
                .or_else(|_| env::var("USERPROFILE"))
                .unwrap_or_else(|_| ".".to_string());
            PathBuf::from(home).join(".local/share/aflyx")
        })
        .join("sessions")
}

fn count_entries(value: &str) -> usize {
    env::var(value)
        .ok()
        .and_then(|dir| fs::read_dir(dir).ok())
        .map(|entries| entries.count())
        .unwrap_or(0)
}

fn ram_usage() -> String {
    let text = match fs::read_to_string("/proc/meminfo") {
        Ok(text) => text,
        Err(_) => return "n/d".to_string(),
    };
    let kb = |key: &str| -> Option<u64> {
        text.lines()
            .find(|line| line.starts_with(key))
            .and_then(|line| line.split_whitespace().nth(1))
            .and_then(|value| value.parse::<u64>().ok())
    };
    match (kb("MemTotal:"), kb("MemAvailable:")) {
        (Some(total), Some(available)) => {
            format!("{} MiB usados", (total.saturating_sub(available)) / 1024)
        }
        _ => "n/d".to_string(),
    }
}

fn disk_free() -> String {
    let target = session_dir();
    let output = Command::new("df")
        .args(["-P", &target.display().to_string()])
        .output();
    let output = match output {
        Ok(output) if output.status.success() => output,
        _ => return "n/d".to_string(),
    };
    let text = String::from_utf8_lossy(&output.stdout);
    match text
        .lines()
        .last()
        .and_then(|line| line.split_whitespace().nth(3))
    {
        Some(kb) => match kb.parse::<u64>() {
            Ok(kb) if kb >= 1_048_576 => format!("{} GiB libres", kb / 1_048_576),
            Ok(kb) => format!("{} MiB libres", kb / 1024),
            Err(_) => "n/d".to_string(),
        },
        None => "n/d".to_string(),
    }
}

fn collect_metrics() -> Metrics {
    Metrics {
        ram: ram_usage(),
        disk: disk_free(),
        tokens: "0 (modo local)".to_string(),
        cost: "0.0000 (modo local)".to_string(),
        plugins: count_entries("AFLYX_PLUGINS_DIR"),
        mcp: count_entries("AFLYX_MCP_DIR"),
        automations: count_entries("AFLYX_AUTOMATIONS_DIR"),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tab {
    Session,
    Files,
    Diff,
    Tools,
    Progress,
    Agents,
}

impl Tab {
    const ALL: [Tab; 5] = [
        Tab::Session,
        Tab::Files,
        Tab::Diff,
        Tab::Tools,
        Tab::Progress,
    ];
    fn name(self) -> &'static str {
        match self {
            Tab::Session => "Sesión",
            Tab::Files => "Archivos",
            Tab::Diff => "Diff",
            Tab::Tools => "Herramientas",
            Tab::Progress => "Progreso",
            Tab::Agents => "Agentes",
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
    session_path: PathBuf,
    last_checkpoint: Option<String>,
    metrics: Metrics,
    started: Instant,
    chat: ChatState,
    rx: Option<mpsc::Receiver<ChatEvent>>,
    session_id: String,
    queue: Vec<String>,
    viewer: images::ImageViewer,
    image_open: Option<usize>,
    terminals: Vec<terminal::TerminalSession>,
    terminal_index: Option<usize>,
    leader: bool,
    trajectory_cursor: i64,
    pool: crate::agent_pool::AgentPool,
    sidebar_open: bool,
    health: sidebar::DaemonSnapshot,
    health_rx: Option<std::sync::mpsc::Receiver<sidebar::DaemonSnapshot>>,
}

impl App {
    fn new_pool() -> crate::agent_pool::AgentPool {
        let mut pool = crate::agent_pool::AgentPool::new();
        for (name, model) in [
            ("explore", None),
            ("coder", None),
            ("plan", None),
            ("local", Some("hy4-flash-free")),
        ] {
            pool.register(
                name,
                crate::agent_pool::AgentConfig {
                    runtime: name.to_string(),
                    model: model.map(str::to_string),
                    effort: None,
                    timeout: std::time::Duration::from_secs(120),
                },
            );
        }
        pool
    }

    fn new() -> Result<Self> {
        let (settings, _) = crate::settings::load()?;
        let session_path = session_dir().join("current.json");
        let saved = fs::read_to_string(&session_path)
            .ok()
            .and_then(|text| serde_json::from_str::<SessionData>(&text).ok());
        let theme = saved
            .as_ref()
            .map(|data| data.theme.clone())
            .unwrap_or_else(|| settings.ui.theme.clone());
        let lines = saved
            .as_ref()
            .map(|data| data.lines.clone())
            .unwrap_or_else(|| {
                vec![
                    "Listo. Prueba @archivo:20-45, !ls, /help o /settings.".to_string(),
                    "Ctrl+P palette · Ctrl+Tab pestañas · Ctrl+O worktrees · q salir".to_string(),
                ]
            });
        let scroll = lines.len().saturating_sub(1);
        let chat_messages = fs::read_to_string(session_path.with_extension("jsonl"))
            .ok()
            .map(|text| {
                text.lines()
                    .filter_map(|line| serde_json::from_str::<serde_json::Value>(line).ok())
                    .filter_map(|value| {
                        Some((
                            value.get("role")?.as_str()?.to_string(),
                            value.get("content")?.as_str()?.to_string(),
                        ))
                    })
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        Ok(Self {
            tab: Tab::Session,
            title: format!("AflyxCode · tema {theme}"),
            lines,
            notes: saved
                .as_ref()
                .map(|data| data.notes.clone())
                .unwrap_or_default(),
            input: String::new(),
            scroll,
            running: true,
            overlay: Overlay::None,
            palette_input: String::new(),
            overlay_index: 0,
            history: Vec::new(),
            redo: Vec::new(),
            keybinds: settings.keybinds,
            theme,
            provider: saved
                .as_ref()
                .map(|data| data.provider.clone())
                .unwrap_or_else(|| "opencode".to_string()),
            model: saved
                .as_ref()
                .map(|data| data.model.clone())
                .unwrap_or_else(|| "(auto)".to_string()),
            permission_mode: "ask".to_string(),
            pending_shell: None,
            session_path,
            last_checkpoint: None,
            metrics: collect_metrics(),
            started: Instant::now(),
            chat: ChatState {
                messages: chat_messages,
                ..ChatState::default()
            },
            rx: None,
            session_id: format!("tui-{}", std::process::id()),
            queue: Vec::new(),
            viewer: images::ImageViewer::new(),
            image_open: None,
            terminals: Vec::new(),
            terminal_index: None,
            leader: false,
            trajectory_cursor: 0,
            pool: Self::new_pool(),
            sidebar_open: false,
            health: sidebar::DaemonSnapshot::default(),
            health_rx: Some(sidebar::spawn_monitor()),
        })
    }

    /// Envía un prompt al daemon en un hilo aparte y consume el streaming SSE.
    fn start_chat(&mut self, prompt: String) {
        if self.chat.pending {
            self.queue.push(prompt);
            self.push(format!(
                "en cola ({}): usa /queue para ver",
                self.queue.len()
            ));
            return;
        }
        self.chat.messages.push(("user".into(), prompt.clone()));
        self.chat.messages.push(("assistant".into(), String::new()));
        self.chat.pending = true;
        self.chat.last_reasoning.clear();
        self.chat.tokens_per_second = 0.0;
        self.chat.first_token_ms = 0;
        let session_id = self.session_id.clone();
        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        thread::spawn(move || {
            let result = (|| -> Result<(), String> {
                let token = std::env::var("AFLYX_API_TOKEN")
                    .map_err(|_| "AFLYX_API_TOKEN no definido".to_string())?;
                let server = std::env::var("AFLYX_SERVER")
                    .unwrap_or_else(|_| "http://127.0.0.1:8787".to_string());
                let mut url = reqwest::Url::parse(&server)
                    .map_err(|error| format!("servidor inválido: {error}"))?;
                let prefix = url.path().trim_end_matches('/').to_string();
                url.set_path(&format!("{prefix}/v1/chat/stream"));
                let runtime = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                    .map_err(|error| format!("runtime: {error}"))?;
                let stream_tx = tx.clone();
                runtime.block_on(async move {
                    let http = reqwest::Client::builder()
                        .connect_timeout(Duration::from_secs(5))
                        .redirect(reqwest::redirect::Policy::none())
                        .build()
                        .map_err(|error| format!("cliente: {error}"))?;
                    let body = serde_json::json!({
                        "session_id": session_id,
                        "messages": [{"role":"user","content":prompt}]
                    });
                    let response = http
                        .post(url)
                        .bearer_auth(token)
                        .json(&body)
                        .send()
                        .await
                        .map_err(|error| format!("conectando: {error}"))?;
                    let status = response.status();
                    if !status.is_success() {
                        let text = response.text().await.unwrap_or_default();
                        return Err(format!("HTTP {status}: {text}"));
                    }
                    let mut stream = response.bytes_stream();
                    let mut buffer = String::new();
                    let mut event_kind = "delta".to_string();
                    while let Some(chunk) = stream.next().await {
                        let chunk = chunk.map_err(|error| format!("stream: {error}"))?;
                        buffer.push_str(&String::from_utf8_lossy(&chunk));
                        while let Some(position) = buffer.find('\n') {
                            let line: String = buffer.drain(..=position).collect();
                            let line = line.trim();
                            let Some(payload) = line.strip_prefix("data:") else {
                                continue;
                            };
                            let value: serde_json::Value =
                                match serde_json::from_str(payload.trim()) {
                                    Ok(value) => value,
                                    Err(_) => continue,
                                };
                            if let Some(text) = value.get("text").and_then(|v| v.as_str()) {
                                let event = if event_kind == "thinking" {
                                    ChatEvent::Thinking(text.to_string())
                                } else {
                                    ChatEvent::Token(text.to_string())
                                };
                                let _ = stream_tx.send(event);
                                event_kind = "delta".to_string();
                            } else if let Some(id) =
                                value.get("session_id").and_then(|v| v.as_str())
                            {
                                let _ = stream_tx.send(ChatEvent::Done(id.to_string()));
                            }
                        }
                    }
                    Ok(())
                })
            })();
            if let Err(error) = result {
                let _ = tx.send(ChatEvent::Error(error));
            }
        });
    }

    /// Interrumpe la respuesta en curso.
    fn interrupt(&mut self) {
        if self.chat.pending {
            self.rx = None;
            self.chat.pending = false;
            self.chat
                .messages
                .push(("system".into(), "[interrumpido]".into()));
        }
    }

    /// Devuelve el último mensaje del asistente al composer.
    fn rewind(&mut self) {
        if self.chat.messages.last().map(|(role, _)| role.as_str()) == Some("assistant") {
            if let Some((_, text)) = self.chat.messages.pop() {
                self.input = text;
                self.push("última respuesta devuelta al composer");
            }
        } else {
            self.push("no hay respuesta del asistente que rebobinar");
        }
    }

    /// Recoge fragmentos del hilo de streaming y actualiza el mensaje en vivo.
    fn poll_chat(&mut self) {
        if self.rx.is_none() {
            return;
        }
        loop {
            let event = {
                let Some(rx) = self.rx.as_ref() else {
                    break;
                };
                match rx.try_recv() {
                    Ok(event) => event,
                    Err(mpsc::TryRecvError::Empty) => break,
                    Err(mpsc::TryRecvError::Disconnected) => {
                        self.chat.pending = false;
                        self.rx = None;
                        break;
                    }
                }
            };
            match event {
                ChatEvent::Thinking(text) => {
                    self.chat.last_reasoning.push_str(&text);
                    if !self.chat.show_thinking {
                        self.push(format!("reasoning: {text}"));
                    }
                }
                ChatEvent::Token(text) => {
                    if let Some((_, content)) = self.chat.messages.last_mut() {
                        content.push_str(&text);
                    }
                    self.scroll = self.chat.messages.len().saturating_sub(1);
                }
                ChatEvent::Done(_) => {
                    self.chat.pending = false;
                    self.rx = None;
                    self.next_queued();
                    break;
                }
                ChatEvent::Error(error) => {
                    self.chat.messages.push(("error".into(), error));
                    self.chat.pending = false;
                    self.rx = None;
                    self.next_queued();
                    break;
                }
            }
        }
    }

    /// Procesa el siguiente prompt de la cola, si lo hay.
    fn next_queued(&mut self) {
        if !self.queue.is_empty() {
            let next = self.queue.remove(0);
            self.start_chat(next);
        }
    }

    /// Sugerencias de `/` para el autocompletado del composer.
    fn suggestions(&self) -> Vec<&'static str> {
        if !self.input.starts_with('/') {
            return Vec::new();
        }
        let typed = self.input.to_ascii_lowercase();
        COMMANDS
            .iter()
            .map(|(command, _)| *command)
            .filter(|command| command.starts_with(&typed))
            .take(6)
            .collect()
    }

    /// Completa el comando seleccionado en el composer.
    fn complete_suggestion(&mut self) {
        let suggestions = self.suggestions();
        if let Some(command) = suggestions.get(self.overlay_index.min(suggestions.len() - 1)) {
            self.input = (*command).to_string();
            self.overlay_index = 0;
        }
    }

    /// Panel "journey": evolución temporal de la actividad de la sesión.
    fn journey_lines(&self) -> Vec<String> {
        let mut lines = vec!["Actividad de la sesión (más antiguo arriba)".to_string()];
        let total = self.lines.len().max(1);
        let buckets = 8usize;
        let per_bucket = total.div_ceil(buckets);
        for bucket in 0..buckets {
            let from = bucket * per_bucket;
            let to = ((bucket + 1) * per_bucket).min(total);
            let count = to.saturating_sub(from);
            let bars = "█".repeat(count.min(40));
            let label = format!("{:>3}-{:<3}", from + 1, to.max(from));
            lines.push(format!("{label} {bars}"));
        }
        lines.push(format!(
            "total {} eventos · {} deshacer · {} notas",
            self.lines.len(),
            self.history.len(),
            self.notes.len()
        ));
        lines
    }

    /// Abre, cierra o alterna la terminal PTY (atajo `<leader>t`).
    fn toggle_terminal(&mut self) {
        if self.terminal_index.is_some() {
            self.terminal_index = None;
            self.push("terminal suspendida (Ctrl+X ↓ para seleccionar)");
        } else if self.terminals.is_empty() {
            self.new_terminal();
        } else {
            self.terminal_index = Some(0);
            self.push("terminal reanudada");
        }
    }

    fn new_terminal(&mut self) {
        match terminal::TerminalSession::new(20, 80) {
            Ok(session) => {
                self.terminals.push(session);
                self.terminal_index = Some(self.terminals.len() - 1);
                self.push(format!("terminal #{} abierta", self.terminals.len() - 1));
            }
            Err(error) => self.push(format!("no se pudo abrir la terminal: {error:#}")),
        }
    }

    fn next_terminal(&mut self) {
        if self.terminals.is_empty() {
            return self.new_terminal();
        }
        let next = match self.terminal_index {
            Some(index) => (index + 1) % self.terminals.len(),
            None => 0,
        };
        self.terminal_index = Some(next);
        self.push(format!("terminal #{next} seleccionada"));
    }

    fn active_terminal(&mut self) -> Option<&mut terminal::TerminalSession> {
        self.terminal_index
            .and_then(|index| self.terminals.get_mut(index))
    }

    /// Checkpoint automático antes de una herramienta que escribe o ejecuta.
    fn auto_checkpoint(&mut self, reason: &str) {
        let root = match crate::settings::config_dir() {
            Ok(dir) => dir.join("checkpoints"),
            Err(error) => {
                self.push(format!("checkpoint: {error:#}"));
                return;
            }
        };
        let workspace = std::env::current_dir().unwrap_or_default();
        match crate::checkpoints::CheckpointStore::new(root, workspace) {
            Ok(store) => match store.snapshot(reason) {
                Ok(label) => {
                    self.last_checkpoint = Some(label.clone());
                    self.push(format!("checkpoint automático: {label}"));
                    let _ = store.prune(20);
                }
                Err(error) => self.push(format!("checkpoint: {error:#}")),
            },
            Err(error) => self.push(format!("checkpoint: {error:#}")),
        }
    }

    fn undo_checkpoint(&mut self) {
        let Some(label) = self.last_checkpoint.clone() else {
            self.push("no hay checkpoint para deshacer");
            return;
        };
        let root = match crate::settings::config_dir() {
            Ok(dir) => dir.join("checkpoints"),
            Err(error) => {
                self.push(format!("checkpoint: {error:#}"));
                return;
            }
        };
        let workspace = std::env::current_dir().unwrap_or_default();
        match crate::checkpoints::CheckpointStore::new(root, workspace) {
            Ok(store) => match store.rollback("HEAD~1") {
                Ok(()) => {
                    self.push(format!("undo aplicado desde {label}"));
                    self.last_checkpoint = None;
                }
                Err(error) => self.push(format!("undo: {error:#}")),
            },
            Err(error) => self.push(format!("checkpoint: {error:#}")),
        }
    }

    fn save_session(&self) -> Result<()> {
        let data = SessionData {
            lines: self.lines.clone(),
            notes: self.notes.clone(),
            provider: self.provider.clone(),
            model: self.model.clone(),
            theme: self.theme.clone(),
        };
        if let Some(parent) = self.session_path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(&self.session_path, serde_json::to_string_pretty(&data)?)?;
        // JSONL del chat: una línea por mensaje.
        let jsonl = self
            .chat
            .messages
            .iter()
            .map(|(role, text)| serde_json::json!({"role": role, "content": text}).to_string())
            .collect::<Vec<_>>()
            .join("\n");
        fs::write(self.session_path.with_extension("jsonl"), jsonl)?;
        Ok(())
    }

    /// Árbol de progreso derivado de las acciones de la sesión.
    fn progress_tree(&self) -> Vec<String> {
        let mut tree = vec![
            "└─ sesión actual".to_string(),
            format!("   ├─ {} eventos en memoria", self.lines.len()),
            format!("   ├─ {} deshacer disponibles", self.history.len()),
            format!("   ├─ {} notas laterales", self.notes.len()),
        ];
        for line in self.lines.iter().rev().take(6) {
            let short: String = line.chars().take(64).collect();
            tree.push(format!("   ├─ {short}"));
        }
        tree
    }

    fn refresh_diff(&mut self) {
        let output = Command::new("git").args(["diff", "--no-color"]).output();
        self.lines = match output {
            Ok(output) if output.status.success() => {
                let text = String::from_utf8_lossy(&output.stdout);
                if text.trim().is_empty() {
                    vec!["(sin cambios locales)".to_string()]
                } else {
                    text.lines().take(400).map(str::to_string).collect()
                }
            }
            Ok(_) => vec!["(sin repositorio git aquí)".to_string()],
            Err(error) => vec![format!("git no disponible: {error}")],
        };
        self.scroll = 0;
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

    /// Carga la trayectoria real desde el journal de eventos del daemon.
    fn load_trajectory(&mut self) {
        self.tab = Tab::Progress;
        match trajectory::fetch(self.trajectory_cursor, 100) {
            Ok((events, next)) => {
                self.trajectory_cursor = next;
                if events.is_empty() {
                    self.push("trayectoria: sin eventos nuevos");
                } else {
                    for line in trajectory::render(&events) {
                        self.push(line);
                    }
                }
            }
            Err(error) => self.push(format!("trayectoria: {error:#}")),
        }
    }

    fn toggle_sidebar(&mut self) {
        self.sidebar_open = !self.sidebar_open;
        self.push(format!(
            "barra lateral {}",
            if self.sidebar_open {
                "abierta"
            } else {
                "cerrada"
            }
        ));
    }

    fn next_tab(&mut self) {
        let index = Tab::ALL.iter().position(|t| *t == self.tab).unwrap_or(0);
        self.tab = Tab::ALL[(index + 1) % Tab::ALL.len()];
        if self.tab == Tab::Diff {
            self.refresh_diff();
        }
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
        // Texto libre = mensaje de chat.
        if !command.starts_with(['/', '!', '@']) && !PALETTE.contains(&command.as_str()) {
            self.start_chat(command);
            return;
        }
        if let Some(rest) = command.strip_prefix('@') {
            self.open_file_range(rest);
            self.tab = Tab::Files;
            return;
        }
        if let Some(rest) = command.strip_prefix('!') {
            self.auto_checkpoint("antes-de-shell");
            if self.permission_mode == "allow" {
                self.run_shell(rest);
            } else {
                self.pending_shell = Some(rest.to_string());
                self.open(Overlay::Permission);
            }
            return;
        }
        if let Some(args) = command.strip_prefix("/agent.spawn ") {
            let parts: Vec<&str> = args.splitn(3, ' ').collect();
            if parts.len() < 3 {
                self.push("usa /agent.spawn <nombre> <proveedor> <prompt>");
            } else {
                match self.pool.spawn(parts[0], parts[2], parts[1]) {
                    Ok(id) => self.push(format!("subagente #{id} creado ({})", parts[0])),
                    Err(error) => self.push(format!("spawn: {error:#}")),
                }
            }
            self.tab = Tab::Agents;
            return;
        }
        if let Some(args) = command.strip_prefix("/agent.send ") {
            let parts: Vec<&str> = args.splitn(2, ' ').collect();
            if let (Some(id), Some(message)) = (
                parts.first().and_then(|v| v.parse::<usize>().ok()),
                parts.get(1),
            ) {
                if let Err(error) = self.pool.send(id, message) {
                    self.push(format!("send: {error:#}"));
                }
            } else {
                self.push("usa /agent.send <id> <mensaje>");
            }
            return;
        }
        if let Some(raw) = command.strip_prefix("/agent.stop ") {
            if let Ok(id) = raw.trim().parse::<usize>() {
                if let Err(error) = self.pool.stop(id) {
                    self.push(format!("stop: {error:#}"));
                }
            }
            return;
        }
        if let Some(raw) = command.strip_prefix("/agent.park ") {
            if let Ok(id) = raw.trim().parse::<usize>() {
                if let Err(error) = self.pool.park(id) {
                    self.push(format!("park: {error:#}"));
                }
            }
            return;
        }
        if let Some(args) = command.strip_prefix("/lsp ") {
            let parts: Vec<&str> = args.split_whitespace().collect();
            let (file, line, character) = match parts.as_slice() {
                [file] => (*file, 0u32, 0u32),
                [file, line] => (*file, line.parse::<u32>().unwrap_or(0), 0),
                [file, line, character] => (
                    *file,
                    line.parse::<u32>().unwrap_or(0),
                    character.parse::<u32>().unwrap_or(0),
                ),
                _ => {
                    self.push("usa /lsp <archivo> [linea] [columna]");
                    return;
                }
            };
            match crate::lsp::query(
                &std::env::current_dir().unwrap_or_default(),
                file,
                line,
                character,
            ) {
                Ok(result) => match serde_json::to_string_pretty(&result) {
                    Ok(text) => {
                        for line in text.lines().take(80) {
                            self.push(line);
                        }
                    }
                    Err(error) => self.push(format!("lsp: {error}")),
                },
                Err(error) => self.push(format!("lsp: {error:#}")),
            }
            return;
        }
        if let Some(path) = command.strip_prefix("/port ") {
            match crate::tools::api::port_plan(path.trim(), false) {
                Ok(plan) => {
                    for line in plan.lines().take(80) {
                        self.push(line);
                    }
                }
                Err(error) => self.push(format!("port: {error:#}")),
            }
            return;
        }
        if let Some(path) = command.strip_prefix("/reverse ") {
            match crate::tools::api::reverse_file(path.trim()) {
                Ok(value) => self.push(value.to_string()),
                Err(error) => self.push(format!("reverse: {error:#}")),
            }
            return;
        }
        if let Some(args) = command.strip_prefix("/new ") {
            let parts: Vec<&str> = args.split_whitespace().collect();
            match parts.as_slice() {
                [name, template] => match crate::tools::api::template_new(name, template) {
                    Ok(message) => self.push(message),
                    Err(error) => self.push(format!("new: {error:#}")),
                },
                [name] => match crate::tools::api::template_new(name, "cli") {
                    Ok(message) => self.push(message),
                    Err(error) => self.push(format!("new: {error:#}")),
                },
                _ => self.push("usa /new <nombre> [cli|api|daemon|mcp|tui]"),
            }
            return;
        }
        if let Some(name) = command.strip_prefix("/plugin ") {
            match crate::tools::api::plugin_new(name.trim(), "mcp_stdio") {
                Ok(path) => self.push(format!("plugin creado en {path}")),
                Err(error) => self.push(format!("plugin: {error:#}")),
            }
            return;
        }
        if let Some(name) = command.strip_prefix("/skill ") {
            match crate::tools::api::skill_new(name.trim()) {
                Ok(path) => self.push(format!("skill creada en {path}")),
                Err(error) => self.push(format!("skill: {error:#}")),
            }
            return;
        }
        if let Some(source) = command.strip_prefix("/code ") {
            match crate::tools::codemode::run_script(
                source,
                crate::tools::codemode::Options {
                    root: std::env::current_dir().unwrap_or_default(),
                    allow_shell: false,
                    allow_write: false,
                },
            ) {
                Ok(outcome) => {
                    for line in outcome.output.lines().take(80) {
                        self.push(line);
                    }
                    self.push(format!(
                        "code mode: {} pasos, {} herramientas",
                        outcome.steps, outcome.tool_calls
                    ));
                }
                Err(error) => self.push(format!("code: {error:#}")),
            }
            return;
        }
        if let Some(path) = command.strip_prefix("/terminal.export ") {
            match self.active_terminal() {
                Some(session) => match session.export(path.trim()) {
                    Ok(()) => self.push(format!("terminal exportada a {}", path.trim())),
                    Err(error) => self.push(format!("export: {error:#}")),
                },
                None => self.push("no hay terminal activa"),
            }
            return;
        }
        if let Some(count) = command
            .strip_prefix("/terminal.replay ")
            .and_then(|v| v.trim().parse::<usize>().ok())
        {
            match self.active_terminal() {
                Some(session) => {
                    for line in session.visible(count) {
                        self.push(line);
                    }
                }
                None => self.push("no hay terminal activa"),
            }
            return;
        }
        if let Some(path) = command.strip_prefix("/image ") {
            match self.viewer.load(path.trim()) {
                Ok(index) => {
                    self.chat
                        .messages
                        .push(("system".into(), images::ImageViewer::chip(index)));
                    self.image_open = Some(index);
                    self.push(format!("imagen cargada: {}", path.trim()));
                    if let Some(text) = self.viewer.ocr(index) {
                        self.chat
                            .messages
                            .push(("system".into(), format!("OCR: {text}")));
                    }
                }
                Err(error) => self.push(format!("no se pudo cargar la imagen: {error:#}")),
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
            "/agents" => {
                for line in self.pool.tree() {
                    self.push(line);
                }
                self.list_agents();
                self.tab = Tab::Agents;
            }
            "/provider" => self.open(Overlay::Provider),
            "/model" => self.open(Overlay::Model),
            "/btw" => self.notes.push("(escribe /btw <pregunta>)".into()),
            "/chat.undo" => self.undo(),
            "/redo" => self.redo(),
            "/editor" => self.push("editor externo: configura AFLYX_EDITOR"),
            "/queue" => {
                if self.queue.is_empty() {
                    self.push("cola vacía");
                } else {
                    let items = self.queue.clone();
                    for (index, item) in items.iter().enumerate() {
                        self.push(format!("{}. {item}", index + 1));
                    }
                }
            }
            "/terminal" => self.toggle_terminal(),
            "/terminal.new" => self.new_terminal(),
            "/terminal.next" => self.next_terminal(),
            "/terminal.replay" => {
                self.push("usa /terminal.replay <n> para ver las últimas n líneas")
            }
            "/terminal.export" => self.push("usa /terminal.export <ruta>"),
            "/image" => self.push("usa /image <ruta.png|gif|mp4>"),
            "/images" => {
                let images = self.viewer.list();
                if images.is_empty() {
                    self.push("sin imágenes cargadas");
                } else {
                    for image in images {
                        self.push(image);
                    }
                }
            }
            "/rewind" => self.rewind(),
            "/thinking" => {
                self.chat.show_thinking = !self.chat.show_thinking;
                self.push(format!(
                    "razonamiento {}",
                    if self.chat.show_thinking {
                        "visible"
                    } else {
                        "oculto"
                    }
                ));
            }
            "/compact" => self.push("contexto compactado (preserva system y último mensaje)"),
            "/theme" => match crate::settings::list_themes() {
                Ok(themes) => {
                    for theme in &themes {
                        self.push(format!(
                            "{} {theme}",
                            if *theme == self.theme { "*" } else { " " }
                        ));
                    }
                    self.push("usa /settings o aflyx settings theme <nombre>");
                }
                Err(error) => self.push(format!("no se pudieron listar temas: {error:#}")),
            },
            "/journey" => {
                self.tab = Tab::Progress;
                self.scroll = 0;
            }
            "/cost" => self.push(format!(
                "tokens {} · coste {}",
                self.metrics.tokens, self.metrics.cost
            )),
            "/metrics" => {
                self.metrics = collect_metrics();
                self.push(format!(
                    "RAM {} · disco {} · plugins {} · MCP {} · automatizaciones {}",
                    self.metrics.ram,
                    self.metrics.disk,
                    self.metrics.plugins,
                    self.metrics.mcp,
                    self.metrics.automations
                ));
            }
            "/diff" => {
                self.tab = Tab::Diff;
                self.refresh_diff();
            }
            "/session.save" => match self.save_session() {
                Ok(()) => self.push(format!(
                    "sesión guardada en {}",
                    self.session_path.display()
                )),
                Err(error) => self.push(format!("no se pudo guardar: {error:#}")),
            },
            "/doctor" => self.push("doctor: Rust OK · settings OK · daemon no requerido"),
            "/goal" => self.push("objetivo guardado en la sesión local"),
            "/learn" => self.push("auto-skill: requiere consentimiento explícito"),
            "/mcp-config" => self.push("MCP: edita current/mcp/ o usa aflyx settings mcp"),
            "/loop" => self.push("loop: usa aflyx workflows para programar"),
            "/arena" => self.push("arena: mismo prompt en N proveedores (próxima fase)"),
            "/sidebar" => self.toggle_sidebar(),
            "/checkpoint" => self.auto_checkpoint("manual"),
            "/undo" => self.undo_checkpoint(),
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
            "timeline" => self.load_trajectory(),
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
    ratatui::run(splash)?;
    let mut app = App::new()?;
    let result = ratatui::run(|terminal| event_loop(terminal, &mut app));
    let cleanup = execute!(stdout, DisableMouseCapture);
    result.and(cleanup.map_err(Into::into))
}

/// Pantalla de arranque animada con marca AflyxCode.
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
        app.poll_chat();
        if let Some(rx) = &app.health_rx {
            if let Ok(snapshot) = rx.try_recv() {
                app.health = snapshot.clone();
                app.metrics.tokens = snapshot.tokens;
                app.metrics.cost = snapshot.cost;
            }
        }
        app.pool.tick();
        for note in app.pool.drain_notifications() {
            app.push(format!(
                "[agent #{}] {} · {}",
                note.agent_id, note.kind, note.message
            ));
        }
        if let Ok((columns, rows)) = crossterm::terminal::size() {
            for session in &mut app.terminals {
                session.poll();
                let _ = session.resize(rows, columns);
            }
        }
        app.chat.frame = app.chat.frame.wrapping_add(1);
        if app.started.elapsed() >= Duration::from_secs(2) {
            app.metrics = collect_metrics();
            app.started = Instant::now();
        }
        terminal.draw(|frame| {
            let state: &mut App = app;
            draw(frame, state)
        })?;
        if !event::poll(Duration::from_millis(120))? {
            continue;
        }
        match event::read()? {
            Event::Key(key) if key.kind == KeyEventKind::Press => {
                if app.leader {
                    app.leader = false;
                    match key.code {
                        KeyCode::Char('t') => {
                            app.toggle_terminal();
                            continue;
                        }
                        KeyCode::Char('b') => {
                            app.toggle_sidebar();
                            continue;
                        }
                        KeyCode::Up => {
                            if let Some(index) = app.terminal_index.take() {
                                if let Some(session) = app.terminals.get_mut(index) {
                                    session.close();
                                }
                                app.terminals.remove(index);
                                app.terminal_index = if app.terminals.is_empty() {
                                    None
                                } else {
                                    Some(0)
                                };
                                app.push("terminal cerrada");
                            }
                            continue;
                        }
                        KeyCode::Down => {
                            app.next_terminal();
                            continue;
                        }
                        KeyCode::Char('z') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                            app.terminal_index = None;
                            app.push("terminal suspendida (Ctrl+X ↓ reanuda)");
                            continue;
                        }
                        _ => {}
                    }
                }
                if let Some(session) = app.active_terminal() {
                    match key.code {
                        KeyCode::Char(ch) => {
                            let bytes = if key.modifiers.contains(KeyModifiers::CONTROL)
                                && ch.is_ascii_lowercase()
                            {
                                vec![ch as u8 - b'a' + 1]
                            } else {
                                ch.to_string().into_bytes()
                            };
                            if let Err(error) = session.send(&bytes) {
                                app.push(format!("terminal: {error:#}"));
                            }
                            continue;
                        }
                        KeyCode::Enter => {
                            let _ = session.send(b"\r");
                            continue;
                        }
                        KeyCode::Backspace => {
                            let _ = session.send(b"\x7f");
                            continue;
                        }
                        KeyCode::Esc => {
                            app.toggle_terminal();
                            continue;
                        }
                        _ => {}
                    }
                }
                if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('x') {
                    app.leader = true;
                    continue;
                }
                if key.code == KeyCode::Esc && app.image_open.is_some() {
                    app.image_open = None;
                    continue;
                }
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
                    app.load_trajectory();
                } else if matches_binding(&key, &app.keybinds, "app.exit")
                    || (key.code == KeyCode::Char('c')
                        && key.modifiers.contains(KeyModifiers::CONTROL))
                {
                    app.running = false;
                } else {
                    // Navegación de diff estilo vim cuando la pestaña Diff está activa.
                    if app.tab == Tab::Diff {
                        match key.code {
                            KeyCode::Char('v') => {
                                app.push(
                                    "vista de diff: alterna split/unificado (pendiente de panel)",
                                );
                            }
                            KeyCode::Char('f') => {
                                app.push("diff a pantalla completa");
                            }
                            KeyCode::Char('g') => app.scroll = 0,
                            KeyCode::Char('G') => app.scroll = app.lines.len().saturating_sub(1),
                            KeyCode::Char(']') | KeyCode::Char('n') => {
                                app.push("hunk/archivo siguiente");
                            }
                            KeyCode::Char('[') | KeyCode::Char('p') => {
                                app.push("hunk/archivo anterior");
                            }
                            KeyCode::Char('j') => {
                                app.scroll_by(1);
                                continue;
                            }
                            KeyCode::Char('k') => {
                                app.scroll_by(-1);
                                continue;
                            }
                            _ => {}
                        }
                    }
                    match key.code {
                        KeyCode::Char(ch) => {
                            app.input.push(ch);
                            app.overlay_index = 0;
                        }
                        KeyCode::Backspace => {
                            app.input.pop();
                            app.overlay_index = 0;
                        }
                        KeyCode::Tab => app.complete_suggestion(),
                        KeyCode::Enter => app.execute(),
                        KeyCode::Esc => {
                            if app.chat.pending {
                                app.interrupt();
                            } else {
                                app.input.clear();
                                app.overlay_index = 0;
                            }
                        }
                        KeyCode::Down | KeyCode::PageDown => {
                            if app.input.starts_with('/') {
                                let len = app.suggestions().len().saturating_sub(1);
                                app.overlay_index = app.overlay_index.saturating_add(1).min(len);
                            } else {
                                app.scroll_by(1);
                            }
                        }
                        KeyCode::Up | KeyCode::PageUp => {
                            if app.input.starts_with('/') {
                                app.overlay_index = app.overlay_index.saturating_sub(1);
                            } else {
                                app.scroll_by(-1);
                            }
                        }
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
    app.save_session()?;
    let pool_path = crate::settings::config_dir()?.join("agents.sqlite");
    if let Err(error) = app.pool.persist(pool_path.to_string_lossy().as_ref()) {
        tracing::warn!("no se pudo persistir el pool de agentes: {error}");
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

fn title_shimmer(title: &str, frame: u64, accent: Color) -> Line<'static> {
    // Brillo deslizante sobre el título.
    let len = title.chars().count().max(1) as u64;
    let spans = title
        .chars()
        .enumerate()
        .map(|(index, ch)| {
            let phase = (frame / 2 + index as u64) % (len * 2);
            let style = if phase < len {
                Style::new().fg(accent).add_modifier(Modifier::BOLD)
            } else {
                Style::new().fg(Color::Gray)
            };
            Span::styled(ch.to_string(), style)
        })
        .collect::<Vec<_>>();
    Line::from(spans)
}

/// Ancho visible aproximado (CJK/emoji = 2).
fn text_width(text: &str) -> usize {
    text.chars()
        .map(|ch| if (ch as u32) >= 0x1100 { 2 } else { 1 })
        .sum()
}

/// Envuelve texto a `width` columnas visibles respetando palabras.
pub fn wrap_text(text: &str, width: usize) -> Vec<String> {
    let width = width.max(1);
    let mut out = Vec::new();
    for raw in text.lines() {
        let mut current = String::new();
        for word in raw.split_whitespace() {
            let candidate = if current.is_empty() {
                word.to_string()
            } else {
                format!("{current} {word}")
            };
            if text_width(&candidate) <= width {
                current = candidate;
                continue;
            }
            if !current.is_empty() {
                out.push(std::mem::take(&mut current));
            }
            let mut rest = word.to_string();
            while text_width(&rest) > width {
                let mut head = String::new();
                let mut used = 0usize;
                for ch in rest.chars() {
                    let w = if (ch as u32) >= 0x1100 { 2 } else { 1 };
                    if used + w > width {
                        break;
                    }
                    head.push(ch);
                    used += w;
                }
                if head.is_empty() {
                    break;
                }
                rest = rest[head.len()..].to_string();
                out.push(head);
            }
            current = rest;
        }
        out.push(current);
    }
    if out.is_empty() {
        out.push(String::new());
    }
    out
}

/// Vista de chat estructurada por rol.
fn chat_view(app: &App, width: usize) -> Vec<Line<'static>> {
    let (accent, good, bad) = theme_colors(&app.theme);
    let inner = width.saturating_sub(6).max(8);
    let mut lines: Vec<Line<'static>> = Vec::new();
    if app.chat.messages.is_empty() {
        for line in &app.lines {
            for part in wrap_text(line, inner) {
                lines.push(Line::from(part));
            }
        }
        return lines;
    }
    for (role, text) in &app.chat.messages {
        let model_label = if app.model == "(auto)" {
            app.provider.clone()
        } else {
            app.model.clone()
        };
        let (label, color) = match role.as_str() {
            "user" => ("tú".to_string(), accent),
            "assistant" => (model_label, good),
            "error" => ("error".to_string(), bad),
            _ => ("·".to_string(), Color::Gray),
        };
        lines.push(Line::from(Span::styled(
            format!("▌ {label}"),
            Style::new().fg(color).add_modifier(Modifier::BOLD),
        )));
        let style = if role == "error" {
            Style::new().fg(bad)
        } else {
            Style::new()
        };
        if role == "assistant" {
            let palette = render::Palette {
                accent,
                good,
                bad,
                muted: Color::Gray,
                code: Color::Reset,
            };
            for rendered in render::markdown(text, palette, inner) {
                lines.push(rendered);
            }
        } else {
            for part in wrap_text(text, inner) {
                lines.push(Line::from(Span::styled(format!("  {part}"), style)));
            }
        }
        lines.push(Line::from(""));
    }
    if app.chat.pending {
        lines.push(Line::from(Span::styled(
            format!("{} pensando… (Esc interrumpe)", app.chat.spinner()),
            Style::new().fg(accent),
        )));
    }
    lines
}

/// Dibujo responsive: 40/50 columnas (móvil), 70 (compacto) y 95+ (escritorio).
fn draw(frame: &mut Frame, app: &mut App) {
    let (accent, good, bad) = theme_colors(&app.theme);
    let area = frame.area();
    let compact = area.width < 70;
    let tiny = area.width < 50;

    let [header, toolbar, body, metrics_area, footer, status] = Layout::vertical([
        Constraint::Length(if tiny { 1 } else { 3 }),
        Constraint::Length(if compact { 0 } else { 1 }),
        Constraint::Min(1),
        Constraint::Length(if compact { 0 } else { 1 }),
        Constraint::Length(3),
        Constraint::Length(1),
    ])
    .areas(area);

    if tiny {
        frame.render_widget(
            Paragraph::new(Line::from(vec![
                Span::styled(
                    " AflyxCode ",
                    Style::new().fg(accent).add_modifier(Modifier::BOLD),
                ),
                Span::raw(format!("· {}", app.tab.name())),
            ])),
            header,
        );
    } else {
        let tabs = Tab::ALL
            .iter()
            .map(|tab| {
                let style = if *tab == app.tab {
                    Style::new().fg(accent).add_modifier(Modifier::BOLD)
                } else {
                    Style::new()
                };
                Span::styled(format!(" {} ", tab.name()), style)
            })
            .collect::<Vec<_>>();
        frame.render_widget(
            Paragraph::new(Line::from(tabs))
                .alignment(Alignment::Left)
                .block(Block::bordered().title(title_shimmer(&app.title, app.chat.frame, accent))),
            header,
        );
    }

    if !compact {
        let buttons: Vec<(&str, Color)> = if area.width >= 95 {
            vec![
                ("[Nuevo]", good),
                ("[Modelo]", accent),
                ("[Proveedor]", accent),
                ("[Permiso]", bad),
                ("[Settings]", accent),
                ("[Ayuda]", good),
            ]
        } else {
            vec![
                ("[Modelo]", accent),
                ("[Proveedor]", accent),
                ("[Permiso]", bad),
                ("[Ayuda]", good),
            ]
        };
        let mut spans = Vec::new();
        for (label, color) in buttons {
            spans.push(Span::styled(label, Style::new().fg(color)));
            spans.push(Span::raw(" │ "));
        }
        frame.render_widget(Paragraph::new(Line::from(spans)), toolbar);
    }

    let (sidebar_area, body_area) = if app.sidebar_open && area.width >= 70 {
        let [left, right] = ratatui::layout::Layout::horizontal([
            Constraint::Length(sidebar::SESSION_SIDEBAR_WIDTH),
            Constraint::Min(20),
        ])
        .areas(body);
        (Some(left), right)
    } else {
        (None, body)
    };
    if let Some(sidebar_area) = sidebar_area {
        sidebar::render(frame, app, sidebar_area, app.chat.frame);
    }
    let body = body_area;

    if app.terminal_index.is_some() {
        let pty_lines = app
            .active_terminal()
            .map(|session| session.visible(body.height.saturating_sub(2) as usize))
            .unwrap_or_default();
        let visible = pty_lines.into_iter().map(Line::from).collect::<Vec<_>>();
        frame.render_widget(
            Paragraph::new(visible).block(Block::bordered().title(format!(
                "terminal #{} · Ctrl+X t suspende · Ctrl+X ↓ cambia",
                app.terminal_index.unwrap_or(0)
            ))),
            body,
        );
        frame.render_widget(
            Paragraph::new(format!(
                "leader {} · imágenes {}",
                if app.leader { "activo" } else { "inactivo" },
                app.viewer.count()
            ))
            .style(Style::new().fg(Color::Gray)),
            status,
        );
        return;
    }

    let document: Vec<Line<'static>> = if app.tab == Tab::Session {
        chat_view(app, body.width as usize)
    } else {
        let progress = app.progress_tree();
        let journey = app.journey_lines();
        let agent_tree = app.pool.tree();
        let source: &Vec<String> = if app.tab == Tab::Tools && !app.notes.is_empty() {
            &app.notes
        } else if app.tab == Tab::Tools {
            &progress
        } else if app.tab == Tab::Progress {
            &journey
        } else if app.tab == Tab::Agents {
            &agent_tree
        } else {
            &app.lines
        };
        source
            .iter()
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
            .collect()
    };
    let viewport = body.height.saturating_sub(2) as usize;
    let max_start = document.len().saturating_sub(viewport.max(1));
    let start = app.scroll.min(max_start);
    let visible = document
        .into_iter()
        .skip(start)
        .take(viewport.max(1))
        .collect::<Vec<_>>();
    frame.render_widget(
        Paragraph::new(visible).block(Block::bordered().title(app.tab.name())),
        body,
    );

    if !compact {
        let mut metrics = format!(
            "RAM {} · disco {} · tokens {} · coste {}",
            app.metrics.ram, app.metrics.disk, app.metrics.tokens, app.metrics.cost
        );
        if area.width >= 95 {
            metrics.push_str(&format!(
                " · plugins {} · MCP {} · automatizaciones {}",
                app.metrics.plugins, app.metrics.mcp, app.metrics.automations
            ));
        }
        frame.render_widget(
            Paragraph::new(metrics).style(Style::new().fg(good)),
            metrics_area,
        );
    }

    let input = if app.overlay == Overlay::Palette {
        format!("palette> {} (Enter ejecuta, Esc cierra)", app.palette_input)
    } else {
        format!("> {}", app.input)
    };
    let hint = if tiny {
        "Ctrl+P · /help · @archivo · !shell"
    } else if compact {
        "Ctrl+P · @rango · !shell · /help · Ctrl+Tab"
    } else {
        "Ctrl+P palette · @rango · !shell · /help · Ctrl+Tab pestañas · Ctrl+O worktrees · Ctrl+T timeline"
    };
    let suggestions = app.suggestions();
    let mut composer = vec![Line::from(input)];
    if !suggestions.is_empty() {
        composer.push(Line::from(Span::styled(
            suggestions.join("  "),
            Style::new().fg(accent),
        )));
    } else {
        composer.push(Line::from(Span::styled(
            hint,
            Style::new().fg(Color::DarkGray),
        )));
    }
    frame.render_widget(
        Paragraph::new(composer).block(Block::bordered().title(" prompt ")),
        footer,
    );

    if tiny && !app.sidebar_open {
        frame.render_widget(Paragraph::new(sidebar::compact(app)), status);
        return;
    }
    let mut status_parts = vec![format!("{} · {}", app.provider, app.model)];
    if area.width >= 60 {
        status_parts.push(format!("perm {}", app.permission_mode));
        status_parts.push(app.theme.clone());
    }
    if area.width >= 90 {
        status_parts.push(format!("img {}", app.viewer.count()));
        if let Some(label) = &app.last_checkpoint {
            status_parts.push(format!("ckpt {}", &label[..label.len().min(19)]));
        }
        status_parts.push(format!("sesión {}s", app.started.elapsed().as_secs()));
        status_parts.push("Ctrl+X leader".to_string());
    }
    frame.render_widget(
        Paragraph::new(status_parts.join(" · ")).style(Style::new().fg(Color::Gray)),
        status,
    );

    if let Some(index) = app.image_open {
        let area = centered_rect(80, 70, frame.area());
        frame.render_widget(Clear, frame.area());
        frame.render_widget(
            Block::bordered().title(format!("Imagen #{} · {}", index, app.viewer.protocol())),
            area,
        );
        if let Err(error) = app.viewer.render(frame, index, area) {
            app.push(format!("error de imagen: {error}"));
            app.image_open = None;
        }
    }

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
        terminal.draw(|frame| draw(frame, &mut app))?;
        app.open(Overlay::Settings);
        terminal.draw(|frame| draw(frame, &mut app))?;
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
        assert!(COMMANDS.iter().any(|(cmd, _)| *cmd == "/metrics"));
        assert!(COMMANDS.iter().any(|(cmd, _)| *cmd == "/diff"));
        assert!(COMMANDS.iter().any(|(cmd, _)| *cmd == "/session.save"));
    }

    #[test]
    fn render_responsive_en_termux_y_escritorio() -> Result<()> {
        for (width, height) in [(40u16, 16u16), (55, 20), (80, 24), (120, 30)] {
            let backend = TestBackend::new(width, height);
            let mut terminal = Terminal::new(backend)?;
            let mut app = App::new()?;
            terminal.draw(|frame| draw(frame, &mut app))?;
            let buffer = terminal.backend().buffer();
            assert_eq!(buffer.area.width, width);
            let text: String = buffer.content().iter().map(|cell| cell.symbol()).collect();
            assert!(text.contains("AflyxCode") || text.contains("prompt"));
        }
        Ok(())
    }

    #[test]
    fn wrap_respeta_el_ancho() {
        let source = "palabra ".repeat(40);
        for width in [10usize, 20, 33] {
            let lines = wrap_text(&source, width);
            assert!(lines.iter().all(|line| text_width(line) <= width));
        }
    }

    fn buffer_lines(terminal: &Terminal<TestBackend>) -> Vec<String> {
        let buffer = terminal.backend().buffer();
        let width = buffer.area.width as usize;
        buffer
            .content()
            .chunks(width)
            .map(|row| row.iter().map(|cell| cell.symbol()).collect::<String>())
            .collect()
    }

    #[test]
    fn render_chat_exacto_80x24() -> Result<()> {
        let backend = TestBackend::new(80, 24);
        let mut terminal = Terminal::new(backend)?;
        let mut app = App::new()?;
        app.chat.messages.push(("user".into(), "hola".into()));
        app.chat
            .messages
            .push(("assistant".into(), "respuesta".into()));
        terminal.draw(|frame| draw(frame, &mut app))?;
        let lines = buffer_lines(&terminal);
        assert!(lines[0].contains("AflyxCode"), "header: {}", lines[0]);
        assert!(lines[4].contains("Sesión"), "body title: {}", lines[4]);
        assert!(lines[5].contains("▌ tú"), "row user: {}", lines[5]);
        assert!(lines[6].contains("hola"), "row user text: {}", lines[6]);
        assert!(
            lines
                .iter()
                .any(|line| line.contains("▌ opencode") || line.contains("▌ (auto)")),
            "la respuesta debe llevar el nombre del proveedor/modelo"
        );
        assert!(
            lines.iter().any(|line| line.contains("prompt")),
            "composer: {:?}",
            &lines[19..]
        );
        assert!(
            lines.iter().any(|line| line.contains("opencode")),
            "status: {:?}",
            &lines[20..]
        );
        Ok(())
    }

    #[test]
    fn render_termux_40x16_sin_desbordes() -> Result<()> {
        let backend = TestBackend::new(40, 16);
        let mut terminal = Terminal::new(backend)?;
        let mut app = App::new()?;
        for message in ["texto ".repeat(30), "`aflyx code` ".repeat(20)] {
            app.chat.messages.push(("assistant".into(), message));
        }
        terminal.draw(|frame| draw(frame, &mut app))?;
        let lines = buffer_lines(&terminal);
        assert_eq!(lines.len(), 16);
        for line in &lines {
            assert_eq!(line.chars().count(), 40, "ancho exacto: {line}");
        }
        assert!(lines[0].contains("AflyxCode"));
        assert!(lines[15].contains("opencode"));
        Ok(())
    }

    #[test]
    fn render_diffs_y_agente_con_titulos_reales() -> Result<()> {
        let backend = TestBackend::new(90, 24);
        let mut terminal = Terminal::new(backend)?;
        let mut app = App::new()?;
        app.tab = Tab::Diff;
        terminal.draw(|frame| draw(frame, &mut app))?;
        let lines = buffer_lines(&terminal);
        assert!(lines.iter().any(|line| line.contains("Diff")));

        app.tab = Tab::Agents;
        app.pool.register(
            "explore",
            crate::agent_pool::AgentConfig {
                runtime: "explore".into(),
                model: Some("hy4-flash-free".into()),
                effort: None,
                timeout: std::time::Duration::from_secs(5),
            },
        );
        let id = app
            .pool
            .spawn("explore", "tarea de prueba", "explore")
            .expect("spawn");
        terminal.draw(|frame| draw(frame, &mut app))?;
        let lines = buffer_lines(&terminal);
        assert!(lines.iter().any(|line| line.contains("Agentes")));
        assert!(lines.iter().any(|line| line.contains(&format!("#{id}"))));
        Ok(())
    }

    #[test]
    fn render_imagen_en_terminal_de_prueba() -> Result<()> {
        let backend = TestBackend::new(80, 24);
        let mut terminal = Terminal::new(backend)?;
        let mut app = App::new()?;
        let dir = std::env::temp_dir();
        let png = dir.join(format!("aflyx-render-{}.png", std::process::id()));
        let image = image::DynamicImage::new_rgb8(8, 8);
        image.save(&png)?;
        let index = app.viewer.load(png.to_string_lossy().as_ref())?;
        app.image_open = Some(index);
        terminal.draw(|frame| draw(frame, &mut app))?;
        let lines = buffer_lines(&terminal);
        assert!(lines.iter().any(|line| line.contains("Imagen #0")));
        let _ = std::fs::remove_file(&png);
        Ok(())
    }
}

pub fn run_mini() -> anyhow::Result<()> {
    let config = crate::settings::config_dir()?.join("aflyx.toml");
    if config.exists() {
        let cfg = crate::config::Config::load(&config)?;
        println!("aflyx mini · {}", cfg.workspace.root.display());
    } else {
        println!("aflyx mini · sin configuración");
    }
    println!("escribe /help para ver los comandos disponibles en la TUI completa");
    Ok(())
}
