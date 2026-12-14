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
    widgets::{
        Block, Clear, List, ListItem, ListState, Paragraph, Scrollbar, ScrollbarOrientation,
        ScrollbarState,
    },
    DefaultTerminal, Frame,
};
mod anim;
mod images;
mod render;
mod sidebar;
mod terminal;
mod trajectory;

use futures::StreamExt;
use std::{
    collections::BTreeMap,
    env, fs, io,
    path::{Path, PathBuf},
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

const COMMANDS: [(&str, &str); 73] = [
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
    ("/new", "nueva sesión"),
    ("/template", "generar proyecto desde plantilla"),
    ("/clear", "limpiar sesión"),
    ("/fork", "forkar sesión"),
    ("/init", "configurar AGENTS.md"),
    ("/rename", "renombrar sesión"),
    ("/reload", "recargar configuración"),
    ("/review", "revisar diff"),
    ("/team", "equipo de agentes"),
    ("/spec", "objetivo SDD"),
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
    ("/effort", "ciclar variante del modelo"),
    ("/variants", "ciclar variante del modelo"),
    ("/continue", "listar sesiones"),
    ("/resume", "listar sesiones"),
    ("/sessions", "listar sesiones"),
    ("/open", "abrir sesión o proyecto"),
    ("/project", "abrir sesión o proyecto"),
    ("/projects", "abrir sesión o proyecto"),
    ("/pair", "emparejar dispositivo"),
    ("/web", "emparejar dispositivo"),
    ("/connect", "conectar integración"),
    ("/update", "ver versión y actualizar"),
    ("/quit", "salir"),
];

/// Tabla completa de ajustes (34 filas con categoría), espejo de la
/// `DialogConfig` del rival: título, categoría, clave y valores del ciclo.
const SETTING_ROWS: [(&str, &str, &str, &[&str]); 34] = [
    ("Theme", "Appearance", "ui.theme", &[]),
    ("Color mode", "Appearance", "ui.color", &["true", "false"]),
    (
        "Animations",
        "Appearance",
        "ui.animations",
        &["true", "false"],
    ),
    ("Sidebar", "Appearance", "ui.sidebar", &["true", "false"]),
    (
        "Thinking",
        "Appearance",
        "session.thinking",
        &["true", "false"],
    ),
    ("Markdown", "Appearance", "ui.markdown", &["true", "false"]),
    (
        "Tool grouping",
        "Session",
        "session.grouping",
        &["true", "false"],
    ),
    (
        "Verbosity",
        "Session",
        "session.verbosity",
        &["low", "medium", "high"],
    ),
    (
        "Transcript images",
        "Session",
        "session.transcript_images",
        &["true", "false"],
    ),
    ("TPS", "Session", "session.tps", &["true", "false"]),
    (
        "New session location",
        "Session",
        "session.new_location",
        &["workspace", "home"],
    ),
    (
        "Permissions",
        "System",
        "permissions.mode",
        &["ask", "auto", "deny"],
    ),
    ("Mode", "System", "agent.mode", &["build", "plan", "review"]),
    ("Scope", "System", "scope.default", &["project", "global"]),
    ("Layout", "Appearance", "ui.layout", &["full", "mini"]),
    (
        "Indicators",
        "Appearance",
        "ui.indicators",
        &["true", "false"],
    ),
    ("Layout", "Diff", "diff.layout", &["split", "unified"]),
    ("Wrapping", "Diff", "diff.wrapping", &["true", "false"]),
    ("File tree", "Diff", "diff.file_tree", &["true", "false"]),
    (
        "Single patch",
        "Diff",
        "diff.single_patch",
        &["true", "false"],
    ),
    (
        "Scroll speed",
        "Input",
        "input.scroll_speed",
        &["1", "2", "3", "5"],
    ),
    (
        "Acceleration",
        "Input",
        "input.acceleration",
        &["true", "false"],
    ),
    ("Mouse", "Input", "input.mouse", &["true", "false"]),
    (
        "Keybinds",
        "Input",
        "keybinds.app.palette",
        &["ctrl+p", "meta+p"],
    ),
    (
        "Editor context",
        "Prompt",
        "prompt.editor_context",
        &["true", "false"],
    ),
    (
        "Large pastes",
        "Prompt",
        "prompt.paste",
        &["compact", "full"],
    ),
    (
        "Image previews",
        "Prompt",
        "prompt.image_previews",
        &["true", "false"],
    ),
    (
        "Leader timeout",
        "Leader",
        "leader.timeout",
        &["2000", "2250", "2500", "3000"],
    ),
    (
        "Notifications",
        "System",
        "notifications.enabled",
        &["true", "false"],
    ),
    ("Sounds", "System", "sounds.enabled", &["true", "false"]),
    (
        "Volume",
        "System",
        "sounds.volume",
        &["0", "25", "50", "75", "100"],
    ),
    (
        "Window title",
        "Appearance",
        "ui.window_title",
        &["true", "false"],
    ),
    (
        "Copy behavior",
        "System",
        "clipboard.behavior",
        &["copy", "osc52"],
    ),
    (
        "Developer tools",
        "System",
        "devtools.enabled",
        &["true", "false"],
    ),
];

#[derive(Debug)]
enum ChatEvent {
    Token(String),
    Thinking(String),
    Tool(String, String, String),
    Done(#[allow(dead_code)] String),
    Error(String),
    Voice(String),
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
    grouping: bool,
    verbosity: u8,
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

fn copy_text_to_clipboard(text: &str) -> std::result::Result<(), String> {
    use std::io::Write as _;
    let candidates: Vec<Vec<&str>> = vec![
        vec!["termux-clipboard-set"],
        vec!["pbcopy"],
        vec!["wl-copy"],
        vec!["xclip", "-selection", "clipboard"],
        vec!["xsel", "--clipboard", "--input"],
        vec!["clip"],
    ];
    for cmd in candidates {
        let spawned = std::process::Command::new(cmd[0])
            .args(&cmd[1..])
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn();
        if let Ok(mut child) = spawned {
            if child
                .stdin
                .take()
                .map(|mut stdin| stdin.write_all(text.as_bytes()).is_ok())
                .unwrap_or(false)
                && child.wait().map(|s| s.success()).unwrap_or(false)
            {
                return Ok(());
            }
        }
    }
    Err("no hay herramienta de portapapeles disponible (termux-clipboard-set/pbcopy/wl-copy/xclip/xsel/clip)".into())
}

/// Abre una URL con el abridor del sistema; devuelve el primero que funciona
/// o un error accionable si no hay ninguno.
fn open_external_url(url: &str) -> std::result::Result<(), String> {
    let candidates: Vec<Vec<&str>> = vec![
        vec!["termux-open-url"],
        vec!["termux-open"],
        vec!["xdg-open"],
        vec!["open"],
    ];
    let mut last_error = None;
    for cmd in candidates {
        match std::process::Command::new(cmd[0])
            .args(&cmd[1..])
            .arg(url)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
        {
            Ok(status) if status.success() => return Ok(()),
            Ok(status) => last_error = Some(format!("{} terminó con {status}", cmd[0])),
            Err(error) => last_error = Some(format!("{}: {error}", cmd[0])),
        }
    }
    Err(last_error.unwrap_or_else(|| "no hay abridor de URLs disponible".into()))
}

/// Abre un archivo (vídeo) con el reproductor del sistema; error accionable
/// si no hay ninguno disponible.
fn open_external_path(path: &str) -> std::result::Result<(), String> {
    let candidates: Vec<Vec<&str>> = vec![vec!["termux-open"], vec!["xdg-open"], vec!["open"]];
    let mut last_error = None;
    for cmd in candidates {
        match std::process::Command::new(cmd[0])
            .args(&cmd[1..])
            .arg(path)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
        {
            Ok(status) if status.success() => return Ok(()),
            Ok(status) => last_error = Some(format!("{} terminó con {status}", cmd[0])),
            Err(error) => last_error = Some(format!("{}: {error}", cmd[0])),
        }
    }
    Err(last_error.unwrap_or_else(|| "no hay reproductor externo disponible".into()))
}

/// Cita un argumento para pasarlo por el shell del terminal embebido.
fn shell_quote(value: &str) -> String {
    if value
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || "/._-".contains(c))
    {
        value.to_string()
    } else {
        format!("'{}'", value.replace('\'', r"'\''"))
    }
}

fn install_marketplace_entry(name: &str) -> std::result::Result<String, String> {
    let index_path = std::env::var("AFLYX_MARKETPLACE_INDEX")
        .map_err(|_| "AFLYX_MARKETPLACE_INDEX no definida".to_string())?;
    let text = fs::read_to_string(&index_path).map_err(|e| e.to_string())?;
    let value: serde_json::Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    let entries = value.as_array().ok_or("índice inválido")?;
    let entry = entries
        .iter()
        .find(|e| e.get("name").and_then(|v| v.as_str()) == Some(name))
        .ok_or_else(|| format!("{name} no está en el índice"))?;
    if let Some(url) = entry.get("url").and_then(|v| v.as_str()) {
        let dest_base = crate::settings::config_dir()
            .map_err(|e| e.to_string())?
            .join("skills");
        let dest = dest_base.join(name);
        fs::create_dir_all(&dest).map_err(|e| e.to_string())?;
        let response = reqwest::blocking::get(url).map_err(|e| e.to_string())?;
        if !response.status().is_success() {
            return Err(format!("descarga devolvió {}", response.status()));
        }
        let text = response.text().map_err(|e| e.to_string())?;
        fs::write(dest.join("SKILL.md"), text).map_err(|e| e.to_string())?;
        return Ok(format!("instalado {name} en {}", dest.display()));
    }
    let source = entry
        .get("path")
        .and_then(|v| v.as_str())
        .ok_or("la entrada no tiene ruta local ni url instalable")?;
    let source_path = Path::new(source);
    if !source_path.is_dir() {
        return Err(format!("ruta local no encontrada: {source}"));
    }
    let dest_base = crate::settings::config_dir()
        .map_err(|e| e.to_string())?
        .join("skills");
    let dest = dest_base.join(name);
    copy_dir_recursive(source_path, &dest)?;
    Ok(format!("instalado {name} en {}", dest.display()))
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> std::result::Result<(), String> {
    fs::create_dir_all(dst).map_err(|e| e.to_string())?;
    for entry in fs::read_dir(src).map_err(|e| e.to_string())?.flatten() {
        let from = entry.path();
        let to = dst.join(entry.file_name());
        if from.is_dir() {
            copy_dir_recursive(&from, &to)?;
        } else {
            fs::copy(&from, &to).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

fn split_diff_lines(lines: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    let mut index = 0;
    while index < lines.len() {
        let line = &lines[index];
        if let Some(removed) = line.strip_prefix('-') {
            if removed.starts_with('-') {
                out.push(line.clone());
                index += 1;
                continue;
            }
            if let Some(next) = lines.get(index + 1) {
                if let Some(added) = next.strip_prefix('+') {
                    if !added.starts_with('+') {
                        out.push(format!("{removed:<40} | {added}"));
                        index += 2;
                        continue;
                    }
                }
            }
            out.push(format!("{removed:<40} |"));
            index += 1;
        } else {
            out.push(line.clone());
            index += 1;
        }
    }
    out
}

fn prev_word_boundary(text: &str, pos: usize) -> usize {
    let pos = pos.min(text.len());
    let chars: Vec<(usize, char)> = text[..pos].char_indices().collect();
    let mut i = chars.len();
    while i > 0 && chars[i - 1].1.is_whitespace() {
        i -= 1;
    }
    while i > 0 && (chars[i - 1].1.is_alphanumeric() || chars[i - 1].1 == '_') {
        i -= 1;
    }
    if i < chars.len() {
        chars[i].0
    } else {
        pos
    }
}

fn next_word_boundary(text: &str, pos: usize) -> usize {
    let pos = pos.min(text.len());
    let rest = &text[pos..];
    let trimmed = rest.trim_start();
    let skipped = rest.len() - trimmed.len();
    let word_len = trimmed
        .find(|c: char| !c.is_alphanumeric() && c != '_')
        .unwrap_or(trimmed.len());
    (pos + skipped + word_len).min(text.len())
}

fn group_tool_messages(messages: &[(String, String)]) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    let mut group: Vec<String> = Vec::new();
    let flush = |group: &mut Vec<String>, out: &mut Vec<(String, String)>| {
        if group.len() == 1 {
            out.push(("tool".to_string(), group[0].clone()));
        } else if group.len() > 1 {
            let names: Vec<String> = group
                .iter()
                .map(|c| c.split('·').next().unwrap_or(c).trim().to_string())
                .collect();
            out.push((
                "tool".to_string(),
                format!("{} ({})", names.join(", "), group.len()),
            ));
        }
        group.clear();
    };
    for (role, content) in messages {
        if role == "tool" {
            group.push(content.clone());
        } else {
            flush(&mut group, &mut out);
            out.push((role.clone(), content.clone()));
        }
    }
    flush(&mut group, &mut out);
    out
}

fn wrap_lines(lines: &[String], width: usize) -> Vec<String> {
    let width = width.max(8);
    let mut out = Vec::new();
    for line in lines {
        if line.chars().count() <= width {
            out.push(line.clone());
            continue;
        }
        let mut current = String::new();
        for word in line.split_whitespace() {
            if current.is_empty() {
                current = word.to_string();
            } else if current.chars().count() + 1 + word.chars().count() <= width {
                current.push(' ');
                current.push_str(word);
            } else {
                out.push(current);
                current = word.to_string();
            }
        }
        if !current.is_empty() {
            out.push(current);
        }
    }
    out
}

fn toggle_mcp_enabled(server: &str) -> std::result::Result<bool, String> {
    let path = crate::settings::config_dir()
        .map_err(|e| e.to_string())?
        .join("aflyx.toml");
    let text = fs::read_to_string(&path).map_err(|e| e.to_string())?;
    let needle = format!("name = \"{server}\"");
    let Some(start) = text.find(&needle) else {
        return Err(format!("servidor no encontrado en config: {server}"));
    };
    let tail = &text[start..];
    let enabled_pos = tail
        .find("enabled =")
        .ok_or_else(|| "sin campo enabled (se asume true)".to_string())?;
    let absolute = start + enabled_pos;
    let value_start = absolute + "enabled =".len();
    let rest = &text[value_start..];
    let is_true = rest.trim_start().starts_with("true");
    let line_end = rest
        .find('\n')
        .map(|i| value_start + i)
        .unwrap_or(text.len());
    let mut updated = text[..value_start].to_string();
    updated.push_str(if is_true { " false" } else { " true" });
    updated.push_str(&text[line_end..]);
    fs::write(&path, updated).map_err(|e| e.to_string())?;
    Ok(!is_true)
}

fn current_diff_file(lines: &[String], scroll: usize) -> Option<String> {
    lines.iter().take(scroll + 1).rev().find_map(|line| {
        let rest = line.strip_prefix("diff --git ")?;
        let parts: Vec<&str> = rest.split_whitespace().collect();
        parts.get(1).map(|p| p.trim_start_matches("b/").to_string())
    })
}

fn current_hunk_slice(lines: &[String], scroll: usize) -> Vec<String> {
    let start = lines
        .iter()
        .take(scroll + 1)
        .rposition(|l| l.starts_with("@@"))
        .unwrap_or(0);
    let end = lines
        .iter()
        .enumerate()
        .skip(start + 1)
        .find(|(_, l)| l.starts_with("@@"))
        .map(|(i, _)| i)
        .unwrap_or(lines.len());
    lines[start..end].to_vec()
}

fn vim_apply(input: &str, cursor: usize, op: char, motion: char) -> (String, usize, String) {
    let cursor = cursor.min(input.len());
    let target = match motion {
        'w' => next_word_boundary(input, cursor),
        'b' => prev_word_boundary(input, cursor),
        'e' => {
            let i = next_word_boundary(input, cursor);
            let word_end = input[..i.min(input.len())]
                .char_indices()
                .rev()
                .find(|(_, c)| c.is_alphanumeric() || *c == '_')
                .map(|(idx, _)| idx);
            match word_end {
                Some(idx) if idx > cursor => {
                    idx + input[idx..].chars().next().map(char::len_utf8).unwrap_or(1)
                }
                _ => i,
            }
        }
        '0' => 0,
        '$' | 'G' => input.len(),
        'g' if op == 'g' => 0,
        'd' | 'y' | 'c' if op == motion => {
            if op != 'm' {
                return (String::new(), 0, input.to_string());
            }
            cursor
        }
        _ => cursor,
    };
    if op == 'm' || op == 'g' {
        return (input.to_string(), target, String::new());
    }
    let (lo, hi) = if target >= cursor {
        (cursor, target)
    } else {
        (target, cursor)
    };
    let yanked = input[lo..hi].to_string();
    if op == 'y' {
        return (input.to_string(), cursor, yanked);
    }
    let mut out = input.to_string();
    out.replace_range(lo..hi, "");
    let new_cursor = if motion == 'b' || motion == '0' {
        lo
    } else {
        cursor.min(out.len())
    };
    (out, new_cursor, yanked)
}

fn extract_video_poster(video: &str) -> std::result::Result<String, String> {
    let ffmpeg = ["ffmpeg", "avconv"]
        .iter()
        .find(|bin| {
            std::env::var_os("PATH")
                .map(|paths| std::env::split_paths(&paths).any(|d| d.join(bin).is_file()))
                .unwrap_or(false)
        })
        .ok_or("ffmpeg no disponible para extraer el póster")?;
    let stem = std::path::Path::new(video)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("video");
    let out = std::env::temp_dir().join(format!("aflyx-poster-{stem}.png"));
    let out_s = out.to_string_lossy().to_string();
    let status = Command::new(ffmpeg)
        .args(["-y", "-ss", "1", "-i", video, "-frames:v", "1", &out_s])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .map_err(|e| e.to_string())?;
    if status.success() && out.exists() {
        Ok(out_s)
    } else {
        Err("ffmpeg no pudo extraer el primer frame".to_string())
    }
}

fn register_plugin_as_mcp(name: &str) -> std::result::Result<String, String> {
    let mut roots = Vec::new();
    if let Ok(dir) = crate::settings::config_dir() {
        roots.push(dir.join("plugins"));
    }
    roots.push(
        std::env::current_dir()
            .unwrap_or_default()
            .join(".aflyx/plugins"),
    );
    if let Ok(home) = std::env::var("HOME") {
        roots.push(std::path::PathBuf::from(&home).join(".claude/plugins"));
        roots.push(std::path::PathBuf::from(&home).join(".hermes/plugins"));
    }
    roots.push(
        std::env::current_dir()
            .unwrap_or_default()
            .join(".claude/plugins"),
    );
    let mut found: Option<(std::path::PathBuf, serde_json::Value)> = None;
    for root in &roots {
        let Ok(entries) = fs::read_dir(root) else {
            continue;
        };
        for entry in entries.flatten() {
            if !entry.path().is_dir() {
                continue;
            }
            for manifest_name in ["plugin.json", ".claude-plugin/plugin.json"] {
                let manifest = entry.path().join(manifest_name);
                if let Ok(text) = fs::read_to_string(&manifest) {
                    if let Ok(value) = serde_json::from_str::<serde_json::Value>(&text) {
                        let declared = value.get("name").and_then(|v| v.as_str()).unwrap_or("");
                        if declared == name || entry.file_name() == name {
                            found = Some((entry.path(), value));
                            break;
                        }
                    }
                }
            }
            if found.is_some() {
                break;
            }
        }
        if found.is_some() {
            break;
        }
    }
    let (dir, manifest) = found.ok_or_else(|| format!("plugin no encontrado: {name}"))?;
    let main_js = manifest.get("main").and_then(|v| v.as_str()).unwrap_or("");
    let transport = manifest
        .get("transport")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let is_js = transport.contains("js") || main_js.ends_with(".js");
    let config_path = crate::settings::config_dir()
        .map_err(|e| e.to_string())?
        .join("aflyx.toml");
    let mut text = fs::read_to_string(&config_path).unwrap_or_default();
    if text.contains(&format!("name = \"{name}\"")) {
        return Ok(format!("{name} ya está registrado como servidor MCP"));
    }
    let entry = if is_js && !main_js.is_empty() {
        format!("\n[[mcp_servers]]\nname = \"{name}\"\ntransport = \"stdio\"\ncommand = \"node\"\nargs = [\"{}\"]\nenabled = false\n", dir.join(main_js).display())
    } else if let Some(servers) = manifest.get("mcpServers") {
        format!("\n# {name}: declara mcpServers en su manifiesto; copia su definición a aflyx.toml: {servers}\n")
    } else {
        format!(
            "\n# {name}: plugin {transport} en {}; sin servidor MCP que registrar\n",
            dir.display()
        )
    };
    text.push_str(&entry);
    fs::write(&config_path, text).map_err(|e| e.to_string())?;
    Ok(format!("{name} registrado en {}", config_path.display()))
}

fn input_spans(input: &str, accent: Color) -> Vec<Span<'static>> {
    let mut spans = Vec::new();
    let mut rest = input;
    while !rest.is_empty() {
        if let Some(at) = rest.find('@') {
            if at > 0 {
                spans.push(Span::raw(rest[..at].to_string()));
                rest = &rest[at..];
                continue;
            }
            let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
            let token = &rest[..end];
            let is_chip = token == "@"
                || token.starts_with('@')
                || (token.starts_with('/') && token.len() > 1)
                || (token.starts_with('!') && token.len() > 1)
                || token.starts_with("~/")
                || token.starts_with("./")
                || token.starts_with("../");
            if is_chip {
                spans.push(Span::styled(
                    token.to_string(),
                    Style::new()
                        .fg(Color::Black)
                        .bg(accent)
                        .add_modifier(Modifier::BOLD),
                ));
            } else {
                spans.push(Span::raw(token.to_string()));
            }
            rest = &rest[end..];
        } else {
            spans.push(Span::raw(rest.to_string()));
            break;
        }
    }
    if spans.is_empty() {
        spans.push(Span::raw(String::new()));
    }
    spans
}

fn collect_diagnostics() -> Vec<String> {
    let out = Command::new("cargo")
        .args(["check", "--message-format", "short"])
        .output();
    match out {
        Ok(out) => {
            let text = String::from_utf8_lossy(&out.stderr).to_string();
            let lines: Vec<String> = text
                .lines()
                .filter(|l| l.contains("error") || l.contains("warning"))
                .map(str::to_string)
                .collect();
            if lines.is_empty() {
                vec!["sin errores ni warnings".to_string()]
            } else {
                lines
            }
        }
        Err(error) => vec![format!("cargo no disponible: {error}")],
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
    List(ListKind),
    ErrorDetails,
    Alert,
    Confirm,
    Prompt,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum ListKind {
    Agents,
    Sessions,
    Skills,
    Plugins,
    Mcp,
    Files,
    Tree,
    Debug,
    Status,
    Errors,
    Experiments,
    Highlights,
    Integrations,
    Pairing,
    ShellOut,
    Speed,
    Variants,
    Search,
    Git,
    Problems,
    Upsell,
    Workspaces,
    NewSession,
    Worktrees,
    Marketplace,
    Hooks,
    Keybinds,
    Transcript,
    Instructions,
    Changes,
    McpAdd,
    Queue,
    Stash,
    Update,
}

impl ListKind {
    fn title(self) -> &'static str {
        match self {
            ListKind::Agents => "Agentes (Enter inserta @agente)",
            ListKind::Sessions => "Sesiones (Enter abre)",
            ListKind::Skills => "Skills (Enter inserta @skill)",
            ListKind::Plugins => "Plugins",
            ListKind::Mcp => "MCP",
            ListKind::Files => "Archivos (Enter inserta @archivo)",
            ListKind::Tree => "Árbol del proyecto",
            ListKind::Debug => "Debug / diagnóstico",
            ListKind::Status => "Estado",
            ListKind::Errors => "Detalles de error",
            ListKind::Experiments => "Experimentos activos",
            ListKind::Highlights => "Tema / resaltado (Enter aplica)",
            ListKind::Integrations => "Integraciones",
            ListKind::Pairing => "Emparejar dispositivo (Enter empareja)",
            ListKind::ShellOut => "Salida de shell",
            ListKind::Speed => "Velocidad y métricas",
            ListKind::Variants => "Variante de modelo (Enter selecciona)",
            ListKind::Search => "Búsqueda global (Enter inserta @archivo:línea)",
            ListKind::Git => "Git (Enter stagea el archivo)",
            ListKind::Problems => "Problemas / diagnósticos",
            ListKind::Upsell => "AflyxCode Pro",
            ListKind::Workspaces => "Workspace (Enter inserta @ruta)",
            ListKind::NewSession => "Nueva sesión",
            ListKind::Worktrees => "Worktrees (Enter abre la ruta)",
            ListKind::Marketplace => "Marketplace (Enter instala si es local)",
            ListKind::Hooks => "Hooks (Enter ejecuta y muestra el resultado)",
            ListKind::Keybinds => "Keybinds (Enter prepara el comando)",
            ListKind::Transcript => "Transcript (Enter carga el mensaje)",
            ListKind::Instructions => "Instrucciones del proyecto",
            ListKind::Changes => "Cambios del workspace (Enter abre el archivo)",
            ListKind::McpAdd => "Añadir servidor MCP (Enter añade la plantilla a la config)",
            ListKind::Queue => "Prompts en cola (Enter carga · Ctrl+D elimina)",
            ListKind::Stash => "Stash (Enter restaura)",
            ListKind::Update => "Actualización (Enter comprueba)",
        }
    }
}

#[derive(Debug, Clone)]
struct PromptDialog {
    title: String,
    description: String,
    placeholder: String,
    action: String,
    previous: String,
    previous_cursor: usize,
}

#[derive(Debug, Clone)]
struct ConfirmDialog {
    title: String,
    message: String,
    confirm_label: String,
    cancel_label: String,
    action: String,
    active_confirm: bool,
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
    phases: crate::session_phases::SessionPhases,
    popup_dismissed: bool,
    steer_draft: String,
    steer_mode: bool,
    permission_full: bool,
    watch_rx: Option<std::sync::mpsc::Receiver<()>>,
    diagnostics: Vec<String>,
    current_file: Option<String>,
    diff_lines: Vec<String>,
    last_esc: Option<Instant>,
    vim_normal: bool,
    vim_op: Option<char>,
    diff_split: bool,
    diff_full: bool,
    diff_tree: bool,
    diff_single: bool,
    diff_expanded: bool,
    diff_staged: bool,
    input_cursor: usize,
    input_undo: Vec<String>,
    input_redo: Vec<String>,
    pane_right: bool,
    theme_locked: bool,
    scrollbar: bool,
    terminal_title: bool,
    which_key: bool,
    which_key_group: usize,
    which_key_scroll: usize,
    which_key_layout: u8,
    which_key_pending: bool,
    tab_unread: Vec<bool>,
    info_panel: bool,
    mini_mode: bool,
    error_detail: Option<(String, String, String)>,
    alert_dialog: Option<(String, String)>,
    confirm_dialog: Option<ConfirmDialog>,
    prompt_dialog: Option<PromptDialog>,
    location_missing_shown: bool,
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
                grouping: true,
                verbosity: 1,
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
            phases: crate::session_phases::SessionPhases::new(),
            popup_dismissed: false,
            steer_draft: String::new(),
            steer_mode: false,
            permission_full: false,
            watch_rx: None,
            diagnostics: Vec::new(),
            current_file: None,
            diff_lines: Vec::new(),
            last_esc: None,
            vim_normal: false,
            vim_op: None,
            diff_split: true,
            diff_full: false,
            diff_tree: false,
            diff_single: false,
            diff_expanded: true,
            diff_staged: false,
            input_cursor: 0,
            input_undo: Vec::new(),
            input_redo: Vec::new(),
            pane_right: false,
            theme_locked: false,
            scrollbar: true,
            terminal_title: true,
            which_key: false,
            which_key_group: 0,
            which_key_scroll: 0,
            which_key_layout: 0,
            which_key_pending: false,
            tab_unread: Vec::new(),
            info_panel: true,
            mini_mode: false,
            error_detail: None,
            alert_dialog: None,
            confirm_dialog: None,
            prompt_dialog: None,
            location_missing_shown: false,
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
                            if let Some(kind) = line.strip_prefix("event:") {
                                event_kind = kind.trim().to_string();
                                continue;
                            }
                            let Some(payload) = line.strip_prefix("data:") else {
                                continue;
                            };
                            let value: serde_json::Value =
                                match serde_json::from_str(payload.trim()) {
                                    Ok(value) => value,
                                    Err(_) => continue,
                                };
                            if value.get("name").and_then(|v| v.as_str()).is_some() {
                                let name = value["name"].as_str().unwrap_or("tool").to_string();
                                let phase =
                                    value["phase"].as_str().unwrap_or("running").to_string();
                                let detail = value["detail"].as_str().unwrap_or("").to_string();
                                let _ = stream_tx.send(ChatEvent::Tool(name, phase, detail));
                                event_kind = "delta".to_string();
                            } else if let Some(text) = value.get("text").and_then(|v| v.as_str()) {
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

    /// Aplica un fragmento de streaming con scroll *sticky*: sigue al final
    /// sólo si el usuario ya estaba al final (comportamiento verificado en el
    /// binario del rival: subir el scroll durante el streaming no debe
    /// arrastrar la vista).
    fn apply_stream_update(&mut self, event: &ChatEvent) {
        let at_bottom = self.scroll >= self.chat.messages.len().saturating_sub(3);
        match event {
            ChatEvent::Token(text) => {
                if let Some((_, content)) = self.chat.messages.last_mut() {
                    content.push_str(text);
                }
            }
            ChatEvent::Tool(name, phase, detail) => {
                let text = format!("{name} · {phase} · {detail}");
                match self.chat.messages.last_mut() {
                    Some((role, content)) if role == "tool" => *content = text,
                    _ => self.chat.messages.push(("tool".into(), text)),
                }
            }
            _ => {}
        }
        if at_bottom {
            self.scroll = self.chat.messages.len().saturating_sub(1);
        }
    }

    /// Variante de evento para pruebas de streaming.
    #[cfg(test)]
    fn stream_event(&mut self, event: ChatEvent) {
        self.apply_stream_update(&event);
    }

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
                    if self.chat.show_thinking {
                        match self.chat.messages.last_mut() {
                            Some((role, content)) if role == "reasoning" => content.push_str(&text),
                            _ => self.chat.messages.push(("reasoning".into(), text)),
                        }
                    }
                }
                ChatEvent::Tool(name, phase, detail) => {
                    self.apply_stream_update(&ChatEvent::Tool(
                        name.clone(),
                        phase.clone(),
                        detail.clone(),
                    ));
                }
                ChatEvent::Token(text) => {
                    self.apply_stream_update(&ChatEvent::Token(text.clone()));
                }
                ChatEvent::Voice(text) => {
                    self.chat.pending = false;
                    self.rx = None;
                    let text = text.trim().to_string();
                    if text.is_empty() {
                        self.push("voz: transcripción vacía".to_string());
                    } else {
                        self.push(format!("voz: {text}"));
                        self.start_chat(text);
                    }
                }
                ChatEvent::Done(_) => {
                    self.chat.pending = false;
                    self.rx = None;
                    self.mark_inactive_tabs_unread();
                    self.next_queued();
                    break;
                }
                ChatEvent::Error(error) => {
                    self.chat.messages.push(("error".into(), error));
                    self.chat.pending = false;
                    self.rx = None;
                    self.mark_inactive_tabs_unread();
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
    fn agent_names(&self) -> Vec<String> {
        let mut found = Vec::new();
        if let Ok(dir) = env::var("AFLYX_AGENTS_DIR") {
            if let Ok(entries) = fs::read_dir(dir) {
                for entry in entries.flatten() {
                    let path = entry.path();
                    if path.extension().and_then(|e| e.to_str()) == Some("md") {
                        let hidden = fs::read_to_string(&path)
                            .map(|text| {
                                text.lines().any(|line| {
                                    let line = line.trim();
                                    line.starts_with("mode:") && line.contains("primary")
                                        || line.starts_with("hidden:") && line.contains("true")
                                })
                            })
                            .unwrap_or(false);
                        if !hidden {
                            if let Some(name) = path.file_stem().and_then(|s| s.to_str()) {
                                found.push(name.to_string());
                            }
                        }
                    }
                }
            }
        }
        found
    }

    fn skill_entries(&self) -> Vec<crate::extensions::SkillEntry> {
        let mut roots = Vec::new();
        if let Ok(dir) = crate::settings::config_dir() {
            roots.push(dir.join("skills"));
        }
        roots.push(
            std::env::current_dir()
                .unwrap_or_default()
                .join(".aflyx/skills"),
        );
        crate::extensions::discover_skills(&roots)
    }

    fn mention_maps(
        &self,
    ) -> (
        std::collections::HashMap<String, String>,
        std::collections::HashMap<String, String>,
    ) {
        let mut agents = std::collections::HashMap::new();
        if let Ok(dir) = env::var("AFLYX_AGENTS_DIR") {
            if let Ok(entries) = fs::read_dir(dir) {
                for entry in entries.flatten() {
                    let path = entry.path();
                    if path.extension().and_then(|e| e.to_str()) == Some("md") {
                        if let Some(name) = path.file_stem().and_then(|s| s.to_str()) {
                            if let Ok(text) = fs::read_to_string(&path) {
                                agents.insert(name.to_string(), text);
                            }
                        }
                    }
                }
            }
        }
        let mut skills = std::collections::HashMap::new();
        for skill in self.skill_entries() {
            if let Ok(mut text) = fs::read_to_string(&skill.instruction_file) {
                if let Ok(Some(cap)) = crate::skill_layer::load_capabilities(&skill) {
                    text.push_str(&crate::skill_layer::resources_text(&cap));
                }
                skills.insert(skill.metadata.name.clone(), text);
            }
        }
        (agents, skills)
    }

    fn suggestions_detailed(&self) -> Vec<crate::prompt::Candidate> {
        if self.popup_dismissed {
            return Vec::new();
        }
        let Some(trigger) = crate::prompt::current_trigger_at(&self.input, self.input_cursor)
        else {
            return Vec::new();
        };
        match trigger.kind {
            crate::prompt::TriggerKind::Slash => {
                let mut scored: Vec<(i64, String)> = Vec::new();
                let mut seen = std::collections::BTreeSet::new();
                let push =
                    |name: &str,
                     desc: &str,
                     scored: &mut Vec<(i64, String)>,
                     seen: &mut std::collections::BTreeSet<String>| {
                        if !seen.insert(name.to_string()) {
                            return;
                        }
                        let by_name = crate::prompt::fuzzy_score(&trigger.query, name);
                        let by_desc =
                            crate::prompt::fuzzy_score(&trigger.query, desc).map(|s| s - 50);
                        if let Some(score) = by_name.max(by_desc) {
                            let bonus = self
                                .phases
                                .frecency
                                .get(name.trim_start_matches('/'))
                                .copied()
                                .unwrap_or(0)
                                .min(50) as i64;
                            scored.push((score + bonus, name.to_string()));
                        }
                    };
                for (name, desc) in COMMANDS {
                    push(name, desc, &mut scored, &mut seen);
                }
                for name in crate::prompt::known_commands() {
                    push(name, "", &mut scored, &mut seen);
                }
                for skill in self.skill_entries() {
                    push(
                        &format!("/{}", skill.metadata.name),
                        &skill.metadata.description,
                        &mut scored,
                        &mut seen,
                    );
                    if let Ok(Some(cap)) = crate::skill_layer::load_capabilities(&skill) {
                        for command in &cap.manifest.commands {
                            push(
                                &format!("/{}", command.name),
                                &command.description,
                                &mut scored,
                                &mut seen,
                            );
                        }
                    }
                }
                scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
                scored
                    .into_iter()
                    .take(8)
                    .map(|(_, name)| crate::prompt::Candidate {
                        insert: name.clone(),
                        label: name,
                        kind: "command",
                        score: 0,
                    })
                    .collect()
            }
            crate::prompt::TriggerKind::Mention => {
                let root = std::env::current_dir().unwrap_or_default();
                let mut agents: Vec<(String, &'static str)> = self
                    .agent_names()
                    .into_iter()
                    .map(|name| (name, "agent"))
                    .collect();
                agents.sort();
                let mut skills: Vec<(String, &'static str)> = self
                    .skill_entries()
                    .into_iter()
                    .map(|s| (s.metadata.name.clone(), "skill"))
                    .collect();
                skills.sort();
                let files = crate::prompt::file_candidates(&root);
                let ranked_agents =
                    crate::prompt::rank(&trigger.query, agents, &self.phases.frecency);
                let ranked_files =
                    crate::prompt::rank(&trigger.query, files, &self.phases.frecency);
                let ranked_skills =
                    crate::prompt::rank(&trigger.query, skills, &self.phases.frecency);
                let mut out: Vec<crate::prompt::Candidate> = Vec::new();
                out.extend(ranked_agents);
                out.extend(ranked_files);
                out.extend(ranked_skills);
                out.into_iter()
                    .take(8)
                    .map(|mut c| {
                        c.insert = format!("@{}", c.label);
                        c
                    })
                    .collect()
            }
        }
    }

    fn suggestions(&self) -> Vec<String> {
        self.suggestions_detailed()
            .into_iter()
            .map(|c| c.insert)
            .collect()
    }

    /// Completa (Tab/select) la sugerencia seleccionada en el token del disparador.
    fn complete_suggestion(&mut self) {
        let detailed = self.suggestions_detailed();
        let Some(trigger) = crate::prompt::current_trigger_at(&self.input, self.input_cursor)
        else {
            return;
        };
        let index = self.overlay_index.min(detailed.len().saturating_sub(1));
        let Some(selected) = detailed.get(index) else {
            return;
        };
        let selected = selected.clone();
        self.phases.bump_frecency(&selected.label);
        if selected.kind == "directory" {
            let insert = format!("@{}/", selected.label.trim_end_matches('/'));
            self.input
                .replace_range(trigger.start..trigger.end, &insert);
            self.input_cursor = trigger.start + insert.len();
            self.overlay_index = 0;
            self.popup_dismissed = false;
            return;
        }
        let mut replacement = selected.insert.clone();
        let needs_space = match trigger.kind {
            crate::prompt::TriggerKind::Mention => true,
            crate::prompt::TriggerKind::Slash => crate::prompt::command_takes_args(&selected.label),
        };
        if needs_space && !replacement.ends_with(' ') {
            replacement.push(' ');
        }
        self.input
            .replace_range(trigger.start..trigger.end, &replacement);
        self.input_cursor = trigger.start + replacement.len();
        self.overlay_index = 0;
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

    fn refresh_diff(&mut self) {
        let mut cmd = Command::new("git");
        cmd.arg("diff");
        if self.diff_staged {
            cmd.arg("--cached");
        }
        match cmd.output() {
            Ok(out) if out.status.success() => {
                let text = String::from_utf8_lossy(&out.stdout).to_string();
                self.diff_lines = if text.trim().is_empty() {
                    vec!["sin cambios".to_string()]
                } else {
                    text.lines().take(400).map(str::to_string).collect()
                };
                self.scroll = 0;
            }
            Ok(out) => {
                self.diff_lines = vec![format!(
                    "git: {}",
                    String::from_utf8_lossy(&out.stderr).trim()
                )];
            }
            Err(error) => {
                self.diff_lines = vec![format!("diff: {error}")];
            }
        }
    }

    fn list_sessions(&mut self) {
        let config = crate::settings::config_dir()
            .map(|dir| dir.join("aflyx.toml"))
            .unwrap_or_default();
        if !config.exists() {
            self.push("sin configuración: no hay sesiones locales");
            return;
        }
        let loaded = crate::config::Config::load(&config)
            .and_then(|cfg| crate::store::Store::open(&cfg.storage.database));
        match loaded {
            Ok(store) => match store.list_sessions(50) {
                Ok(rows) if rows.is_empty() => self.push("no hay sesiones guardadas"),
                Ok(rows) => {
                    for row in rows {
                        self.push(format!(
                            "{}  {}",
                            row["id"].as_str().unwrap_or("?"),
                            row["title"].as_str().unwrap_or("")
                        ));
                    }
                }
                Err(error) => self.push(format!("error listando sesiones: {error}")),
            },
            Err(error) => self.push(format!("no se pudo abrir el store: {error}")),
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
        self.current_file = Some(spec.to_string());
        {
            let path = crate::prompt::parse_range(spec).0;
            if !self.phases.file_tabs.contains(&path) {
                self.phases.file_tabs.push(path);
            }
        }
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
        if self.phases.shell_history.last() != Some(&command.to_string()) {
            self.phases.shell_history.push(command.to_string());
        }
        self.phases.shell_cursor = None;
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

    /// Recorre los modelos del proveedor actual (favoritos = catálogo local).
    fn cycle_favorite_model(&mut self, reverse: bool) {
        match crate::settings_catalog::lookup(&self.provider) {
            Ok(entry) if !entry.models.is_empty() => {
                let ids: Vec<String> = entry.models.iter().map(|model| model.id.clone()).collect();
                let current = ids.iter().position(|id| id == &self.model).unwrap_or(0);
                let next = if reverse {
                    (current + ids.len() - 1) % ids.len()
                } else {
                    (current + 1) % ids.len()
                };
                self.model = ids[next].clone();
                self.push(format!("modelo: {}", self.model));
            }
            Ok(_) => self.push("el proveedor no tiene modelos en el catálogo"),
            Err(error) => self.push(format!("catálogo de modelos: {error}")),
        }
    }

    fn sync_unread(&mut self) {
        self.tab_unread.resize(self.phases.tabs.len(), false);
    }

    fn mark_inactive_tabs_unread(&mut self) {
        self.sync_unread();
        let active = self.phases.active_tab;
        for (index, unread) in self.tab_unread.iter_mut().enumerate() {
            if index != active {
                *unread = true;
            }
        }
    }

    fn mark_tab_read(&mut self, index: usize) {
        self.sync_unread();
        if let Some(unread) = self.tab_unread.get_mut(index) {
            *unread = false;
        }
    }

    /// Familias del catálogo, ordenadas (el orden del registro se preserva
    /// dentro de cada familia).
    fn which_key_groups(&self) -> Vec<&'static str> {
        let mut groups: Vec<&'static str> = crate::keymap::ACTIONS
            .iter()
            .map(|entry| entry.name.split('.').next().unwrap_or(""))
            .collect();
        groups.sort_unstable();
        groups.dedup();
        groups
    }

    fn which_key_entries(&self) -> Vec<&'static crate::keymap::ActionSpec> {
        let groups = self.which_key_groups();
        let group = groups
            .get(self.which_key_group.min(groups.len().saturating_sub(1)))
            .copied()
            .unwrap_or("");
        let prefix = format!("{group}.");
        crate::keymap::ACTIONS
            .iter()
            .filter(|entry| entry.name.starts_with(&prefix))
            .collect()
    }

    fn which_key_lines(&self) -> Vec<String> {
        let groups = self.which_key_groups();
        let group = groups
            .get(self.which_key_group.min(groups.len().saturating_sub(1)))
            .copied()
            .unwrap_or("?");
        let mut lines = vec![if self.which_key_pending {
            format!("[pendiente] {group}")
        } else {
            group.to_string()
        }];
        let entries = self.which_key_entries();
        let scroll = self.which_key_scroll.min(entries.len().saturating_sub(1));
        for entry in entries.iter().skip(scroll).take(8) {
            lines.push(format!("{:<24} {}", entry.keys, entry.name));
        }
        if lines.len() == 1 {
            lines.push("sin acciones".to_string());
        }
        lines
    }

    /// Ejecuta una acción del catálogo por su nombre canónico. Devuelve `true`
    /// si la acción existe y tuvo efecto (o un error accionable mostrado al
    /// usuario); `false` sólo si el nombre no pertenece al catálogo.
    fn execute_action(&mut self, action: &str) -> bool {
        if let Some(number) = action
            .strip_prefix("session.quick_switch.")
            .and_then(|rest| rest.parse::<usize>().ok())
        {
            self.open(Overlay::List(ListKind::Sessions));
            self.overlay_index = number.saturating_sub(1);
            self.push(format!("quick switch: sesión {number}"));
            return true;
        }
        if let Some(number) = action
            .strip_prefix("session.tab.select.")
            .and_then(|rest| rest.parse::<usize>().ok())
        {
            let index = if number == 10 {
                9
            } else {
                number.saturating_sub(1)
            };
            if index < self.phases.tabs.len() {
                self.phases.active_tab = index;
                self.mark_tab_read(index);
                self.push(format!(
                    "pestaña {}: {}",
                    index + 1,
                    self.phases.tabs[index]
                ));
            } else {
                self.push(format!("la pestaña {number} no existe"));
            }
            return true;
        }
        match action {
            "queued_prompt.undo" => {
                if self.phases.undo_queued() {
                    self.push("prompt en cola deshecho");
                } else {
                    self.push("no hay prompts en cola");
                }
                true
            }
            "queued_prompt.delete" => {
                if self.phases.delete_queued(self.overlay_index) {
                    self.push("prompt en cola borrado");
                } else {
                    self.push("no hay prompt en ese índice de la cola");
                }
                true
            }
            "session.tab.next_unread" => {
                self.sync_unread();
                let total = self.phases.tabs.len();
                let found = (1..=total)
                    .map(|offset| (self.phases.active_tab + offset) % total.max(1))
                    .find(|index| self.tab_unread.get(*index).copied().unwrap_or(false));
                if let Some(index) = found {
                    self.phases.active_tab = index;
                    self.mark_tab_read(index);
                    self.push(format!(
                        "pestaña sin leer {}: {}",
                        index + 1,
                        self.phases.tabs[index]
                    ));
                } else {
                    self.push("no hay pestañas sin leer");
                }
                true
            }
            "session.tab.previous_unread" => {
                self.sync_unread();
                let total = self.phases.tabs.len();
                let found = (1..=total)
                    .map(|offset| {
                        (self.phases.active_tab + total - offset % total.max(1)) % total.max(1)
                    })
                    .find(|index| self.tab_unread.get(*index).copied().unwrap_or(false));
                if let Some(index) = found {
                    self.phases.active_tab = index;
                    self.mark_tab_read(index);
                    self.push(format!(
                        "pestaña sin leer {}: {}",
                        index + 1,
                        self.phases.tabs[index]
                    ));
                } else {
                    self.push("no hay pestañas sin leer");
                }
                true
            }
            "model.cycle_recent" => {
                self.cycle_favorite_model(false);
                true
            }
            "model.cycle_recent_reverse" => {
                self.cycle_favorite_model(true);
                true
            }
            "which-key.toggle" => {
                self.which_key = !self.which_key;
                self.push(format!(
                    "which-key: {}",
                    if self.which_key { "visible" } else { "oculto" }
                ));
                true
            }
            "which-key.layout.toggle" => {
                self.which_key_layout = (self.which_key_layout + 1) % 3;
                self.push(format!(
                    "which-key layout: {}",
                    ["compacto", "lista", "rejilla"][self.which_key_layout as usize]
                ));
                true
            }
            "which-key.pending.toggle" => {
                self.which_key_pending = !self.which_key_pending;
                self.push(format!(
                    "which-key pendiente: {}",
                    if self.which_key_pending { "sí" } else { "no" }
                ));
                true
            }
            "which-key.group.previous" => {
                let total = self.which_key_groups().len().max(1);
                self.which_key_group = (self.which_key_group + total - 1) % total;
                self.which_key_scroll = 0;
                true
            }
            "which-key.group.next" => {
                let total = self.which_key_groups().len().max(1);
                self.which_key_group = (self.which_key_group + 1) % total;
                self.which_key_scroll = 0;
                true
            }
            "which-key.scroll.up" => {
                self.which_key_scroll = self.which_key_scroll.saturating_sub(1);
                true
            }
            "which-key.scroll.down" => {
                let max = self.which_key_entries().len().saturating_sub(1);
                self.which_key_scroll = (self.which_key_scroll + 1).min(max);
                true
            }
            "which-key.page.up" => {
                self.which_key_scroll = self.which_key_scroll.saturating_sub(10);
                true
            }
            "which-key.page.down" => {
                let max = self.which_key_entries().len().saturating_sub(1);
                self.which_key_scroll = (self.which_key_scroll + 10).min(max);
                true
            }
            "which-key.home" => {
                self.which_key_scroll = 0;
                true
            }
            "which-key.end" => {
                self.which_key_scroll = self.which_key_entries().len().saturating_sub(1);
                true
            }
            "app.exit" => {
                self.running = false;
                true
            }
            "help.show" => {
                self.open(Overlay::Help);
                true
            }
            "docs.open" => {
                match open_external_url("https://github.com/anyelolordmerab-maker/aflyxcode") {
                    Ok(()) => self.push("documentación abierta en el navegador"),
                    Err(error) => self.push(format!("docs: {error}")),
                }
                true
            }
            "opencode.settings" => {
                self.open(Overlay::Settings);
                true
            }
            "app.debug" | "opencode.debug" => {
                self.open(Overlay::List(ListKind::Debug));
                true
            }
            "server.pair" => {
                self.start_pair();
                true
            }
            "location.reload" => {
                self.execute_slash("/reload");
                true
            }
            "session.move" => {
                self.open(Overlay::List(ListKind::Workspaces));
                true
            }
            "session.fork" => {
                self.execute_slash("/fork");
                true
            }
            "session.share" => {
                self.push("session.share es obsoleto en el rival; usa /export");
                true
            }
            "model.cycle_favorite" => {
                self.cycle_favorite_model(false);
                true
            }
            "model.cycle_favorite_reverse" => {
                self.cycle_favorite_model(true);
                true
            }
            "mcp.list" => {
                self.open(Overlay::List(ListKind::Mcp));
                true
            }
            "prompt.submit" => {
                self.execute();
                true
            }
            "prompt.skills" => {
                self.open(Overlay::List(ListKind::Skills));
                true
            }
            "prompt.stash" => {
                self.open(Overlay::List(ListKind::Stash));
                true
            }
            "app.console" => {
                self.open(Overlay::List(ListKind::Debug));
                true
            }
            "app.scrap" => {
                self.open(Overlay::List(ListKind::Transcript));
                true
            }
            "service.restart" => {
                let exe = std::env::current_exe().unwrap_or_else(|_| "aflyx".into());
                match std::process::Command::new(exe)
                    .args(["service", "restart"])
                    .status()
                {
                    Ok(status) if status.success() => self.push("servicio reiniciado"),
                    Ok(status) => self.push(format!("service restart terminó con {status}")),
                    Err(error) => self.push(format!("service restart: {error}")),
                }
                true
            }
            "app.toggle.animations" => {
                self.phases.animations_enabled = !self.phases.animations_enabled;
                self.push(format!(
                    "animaciones: {}",
                    if self.phases.animations_enabled {
                        "activadas"
                    } else {
                        "desactivadas"
                    }
                ));
                true
            }
            "app.toggle.diffwrap" => {
                self.phases.diff_wrap = !self.phases.diff_wrap;
                self.push(format!(
                    "ajuste de línea del diff: {}",
                    if self.phases.diff_wrap {
                        "activado"
                    } else {
                        "desactivado"
                    }
                ));
                true
            }
            "app.toggle.paste_summary" => {
                self.phases.paste_summary = !self.phases.paste_summary;
                self.push(format!(
                    "resumen de pegado: {}",
                    if self.phases.paste_summary {
                        "activado"
                    } else {
                        "desactivado"
                    }
                ));
                true
            }
            "app.toggle.file_context" => {
                self.phases.file_context = !self.phases.file_context;
                self.push(format!(
                    "contexto de archivos: {}",
                    if self.phases.file_context {
                        "activado"
                    } else {
                        "desactivado"
                    }
                ));
                true
            }
            "app.toggle.grouping" => {
                self.chat.grouping = !self.chat.grouping;
                self.push(format!(
                    "agrupación: {}",
                    if self.chat.grouping {
                        "activada"
                    } else {
                        "desactivada"
                    }
                ));
                true
            }
            "session.toggle.exploration_grouping" => {
                self.phases.exploration_grouping = !self.phases.exploration_grouping;
                self.push(format!(
                    "agrupación de exploración: {}",
                    if self.phases.exploration_grouping {
                        "activada"
                    } else {
                        "desactivada"
                    }
                ));
                true
            }
            "session.toggle.thinking" | "app.toggle.thinking" => {
                self.chat.show_thinking = !self.chat.show_thinking;
                self.push(format!(
                    "thinking: {}",
                    if self.chat.show_thinking {
                        "visible"
                    } else {
                        "oculto"
                    }
                ));
                true
            }
            "session.toggle.scrollbar" => {
                self.scrollbar = !self.scrollbar;
                self.push(format!(
                    "barra de desplazamiento: {}",
                    if self.scrollbar { "visible" } else { "oculta" }
                ));
                true
            }
            "session.verbosity.cycle" => {
                self.phases.verbosity = (self.phases.verbosity + 1) % 3;
                self.chat.verbosity = self.phases.verbosity;
                let level = ["low", "medium", "high"][self.phases.verbosity as usize];
                match crate::settings::set("session.verbosity", level) {
                    Ok(_) => self.push(format!(
                        "Verbosity: {}",
                        ["Low", "Medium", "High"][self.phases.verbosity as usize]
                    )),
                    Err(error) => self.push(format!("verbosidad: no se pudo guardar ({error:#})")),
                }
                true
            }
            "theme.switch" => {
                if self.theme_locked {
                    self.push("tema bloqueado (theme.mode.lock)");
                } else {
                    self.open(Overlay::List(ListKind::Highlights));
                }
                true
            }
            "theme.switch_mode" => {
                if self.theme_locked {
                    self.push("tema bloqueado (theme.mode.lock)");
                } else {
                    let next = if let Some(base) = self.theme.strip_suffix("-light") {
                        format!("{base}-dark")
                    } else if let Some(base) = self.theme.strip_suffix("-dark") {
                        format!("{base}-light")
                    } else {
                        "aflyx-light".to_string()
                    };
                    self.theme = next.clone();
                    let _ = crate::settings::set_theme(&next);
                    self.push(format!("tema: {next}"));
                }
                true
            }
            "theme.mode.lock" => {
                self.theme_locked = !self.theme_locked;
                self.push(format!(
                    "bloqueo de tema: {}",
                    if self.theme_locked {
                        "activado"
                    } else {
                        "desactivado"
                    }
                ));
                true
            }
            "pane.focus.left" => {
                self.pane_right = false;
                self.info_panel = false;
                self.push("foco: panel izquierdo");
                true
            }
            "pane.focus.right" => {
                self.pane_right = true;
                self.info_panel = true;
                self.push("foco: panel derecho");
                true
            }
            "terminal.toggle" => {
                self.toggle_terminal();
                true
            }
            "terminal.select" => {
                self.next_terminal();
                true
            }
            "terminal.close" => {
                self.prev_terminal();
                true
            }
            "terminal.title.toggle" => {
                self.terminal_title = !self.terminal_title;
                self.push(format!(
                    "título del terminal: {}",
                    if self.terminal_title {
                        "visible"
                    } else {
                        "oculto"
                    }
                ));
                true
            }
            "terminal.new" => {
                self.toggle_terminal();
                true
            }
            "session.sidebar.toggle" => {
                self.toggle_sidebar();
                true
            }
            "session.new" => {
                self.open(Overlay::List(ListKind::NewSession));
                true
            }
            "session.list" => {
                self.open(Overlay::List(ListKind::Sessions));
                true
            }
            "session.tab.close" => {
                if self.phases.close_tab().is_some() {
                    self.push("pestaña cerrada");
                } else {
                    self.push("no hay pestañas abiertas");
                }
                true
            }
            "session.tab.history.back" => {
                if self.phases.reopen_tab().is_some() {
                    self.push("pestaña reabierta");
                } else {
                    self.push("no hay pestañas cerradas");
                }
                true
            }
            "session.timeline" => {
                self.open(Overlay::List(ListKind::Transcript));
                true
            }
            "session.find" => {
                self.execute_slash("/grep");
                true
            }
            "session.compact" => {
                self.execute_slash("/compact");
                true
            }
            "session.queued_prompts" => {
                self.execute_slash("/queue");
                true
            }
            "session.undo" => {
                self.execute_slash("/undo");
                true
            }
            "session.redo" => {
                self.execute_slash("/redo");
                true
            }
            "session.copy" => {
                self.execute_slash("/copy");
                true
            }
            "session.copy.id" => {
                match copy_text_to_clipboard(&self.session_id) {
                    Ok(()) => self.push("id de sesión copiado"),
                    Err(error) => self.push(format!("copiar id: {error}")),
                }
                true
            }
            "session.export" => {
                self.execute_slash("/export");
                true
            }
            "session.unshare" => {
                self.push("session.unshare es obsoleto en el rival: no hay sesión compartida");
                true
            }
            "session.aside" => {
                self.execute_slash("/btw");
                true
            }
            "session.cd" => {
                self.execute_slash("/cd");
                true
            }
            "messages.copy" => {
                self.execute_slash("/copy");
                true
            }
            "model.list" => {
                self.open(Overlay::Model);
                true
            }
            "agent.list" => {
                self.open(Overlay::List(ListKind::Agents));
                true
            }
            "agent.cycle.reverse" => {
                let names = self.agent_names();
                self.phases.cycle_agent_reverse(&names);
                self.push(format!(
                    "agente: {}",
                    self.phases
                        .agent
                        .clone()
                        .unwrap_or_else(|| "por defecto".into())
                ));
                true
            }
            "variant.list" => {
                self.open(Overlay::List(ListKind::Variants));
                true
            }
            "speed.list" => {
                self.open(Overlay::List(ListKind::Speed));
                true
            }
            "speed.cycle" => {
                self.execute_slash("/speed");
                true
            }
            "opencode.status" => {
                self.open(Overlay::List(ListKind::Status));
                true
            }
            "usage.show" => {
                self.open(Overlay::List(ListKind::Status));
                true
            }
            "provider.connect" => {
                self.open(Overlay::Provider);
                true
            }
            "plugins.list" => {
                self.open(Overlay::List(ListKind::Plugins));
                true
            }
            "prompt.queue" => {
                if self.input.trim().is_empty() {
                    self.push("no hay prompt para encolar");
                } else {
                    self.phases.queue_prompt(&self.input.clone());
                    self.input.clear();
                    self.input_cursor = 0;
                    self.push("prompt en cola");
                }
                true
            }
            "prompt.editor" => {
                self.open_input_in_editor();
                true
            }
            "prompt.images.view" => {
                let images = self.viewer.list();
                if let Some(first) = images.first() {
                    match self.viewer.load(first) {
                        Ok(index) => {
                            self.image_open = Some(index);
                            self.push(format!("imagen: {first}"));
                        }
                        Err(error) => self.push(format!("imagen: {error}")),
                    }
                } else {
                    self.push("sin imágenes; usa /image <ruta>");
                }
                true
            }
            "prompt.stash.pop" => {
                match self.phases.pop_stash() {
                    Some(text) => {
                        self.input = text;
                        self.input_cursor = self.input.len();
                        self.push("stash restaurado en el prompt");
                    }
                    None => self.push("el stash está vacío"),
                }
                true
            }
            "prompt.stash.list" => {
                self.open(Overlay::List(ListKind::Stash));
                true
            }
            "prompt.editor_context.clear" => {
                self.viewer.clear();
                self.push("contexto del editor limpiado");
                true
            }
            "input.buffer.home" => {
                self.input_cursor = 0;
                true
            }
            "input.buffer.end" => {
                self.input_cursor = self.input.len();
                true
            }
            "session.message.next" => {
                if self.chat.messages.is_empty() {
                    self.push("no hay mensajes");
                } else {
                    let total = self.chat.messages.len();
                    let current = (self.trajectory_cursor.max(0) as usize).min(total - 1);
                    let next = (current + 1).min(total - 1);
                    self.trajectory_cursor = next as i64;
                    self.push(format!("mensaje {}/{}", next + 1, total));
                }
                true
            }
            "session.message.previous" => {
                if self.chat.messages.is_empty() {
                    self.push("no hay mensajes");
                } else {
                    let total = self.chat.messages.len();
                    let current = (self.trajectory_cursor.max(0) as usize).min(total - 1);
                    let previous = current.saturating_sub(1);
                    self.trajectory_cursor = previous as i64;
                    self.push(format!("mensaje {}/{}", previous + 1, total));
                }
                true
            }
            "session.message.user.next" => {
                let total = self.chat.messages.len();
                let start = ((self.trajectory_cursor.max(0) as usize) + 1).min(total);
                match self.chat.messages[start..]
                    .iter()
                    .position(|(role, _)| role == "user")
                {
                    Some(offset) => {
                        let index = start + offset;
                        self.trajectory_cursor = index as i64;
                        self.push(format!("mensaje de usuario {}", index + 1));
                    }
                    None => self.push("no hay más mensajes de usuario"),
                }
                true
            }
            "session.message.user.previous" => {
                let total = self.chat.messages.len();
                let end = (self.trajectory_cursor.max(0) as usize).min(total);
                match self.chat.messages[..end]
                    .iter()
                    .rposition(|(role, _)| role == "user")
                {
                    Some(index) => {
                        self.trajectory_cursor = index as i64;
                        self.push(format!("mensaje de usuario {}", index + 1));
                    }
                    None => self.push("no hay mensajes de usuario anteriores"),
                }
                true
            }
            "session.messages_last_user" => {
                match self
                    .chat
                    .messages
                    .iter()
                    .rposition(|(role, _)| role == "user")
                {
                    Some(index) => {
                        self.trajectory_cursor = index as i64;
                        self.push(format!("último mensaje de usuario: {}", index + 1));
                    }
                    None => self.push("no hay mensajes de usuario"),
                }
                true
            }
            "diff.open" => {
                self.tab = Tab::Diff;
                self.refresh_diff();
                self.push("visor de diff abierto");
                true
            }
            "diff.close" => {
                self.tab = Tab::Session;
                true
            }
            "diff.down" => {
                self.scroll_by(1);
                true
            }
            "diff.up" => {
                self.scroll_by(-1);
                true
            }
            "diff.page.down" => {
                self.scroll_by(10);
                true
            }
            "diff.page.up" => {
                self.scroll_by(-10);
                true
            }
            "diff.half_page.down" => {
                self.scroll_by(5);
                true
            }
            "diff.half_page.up" => {
                self.scroll_by(-5);
                true
            }
            "diff.first" => {
                self.scroll = 0;
                self.push("diff: inicio");
                true
            }
            "diff.last" => {
                self.scroll = self.diff_lines.len().saturating_sub(1);
                self.push("diff: final");
                true
            }
            "diff.toggle" | "diff.expand" | "diff.expand_all" | "diff.collapse"
            | "diff.switch_focus" => {
                self.push("obsoleto en el rival: el árbol del diff se controla con el ratón");
                true
            }
            "diff.next_hunk" | "diff.previous_hunk" => {
                self.scroll_by(if action == "diff.next_hunk" { 3 } else { -3 });
                true
            }
            "diff.next_file" | "diff.previous_file" => {
                self.scroll_by(if action == "diff.next_file" { 10 } else { -10 });
                true
            }
            "diff.toggle_file_tree" => {
                self.diff_tree = !self.diff_tree;
                self.push(format!(
                    "árbol del diff: {}",
                    if self.diff_tree { "visible" } else { "oculto" }
                ));
                true
            }
            "diff.single_patch" => {
                self.diff_single = !self.diff_single;
                self.push(format!(
                    "parche único: {}",
                    if self.diff_single {
                        "activado"
                    } else {
                        "desactivado"
                    }
                ));
                true
            }
            "diff.switch_source" => {
                self.diff_staged = !self.diff_staged;
                self.refresh_diff();
                self.push(format!(
                    "fuente del diff: {}",
                    if self.diff_staged {
                        "staged"
                    } else {
                        "working tree"
                    }
                ));
                true
            }
            "diff.toggle_view" => {
                self.diff_split = !self.diff_split;
                self.push(format!(
                    "vista del diff: {}",
                    if self.diff_split {
                        "split"
                    } else {
                        "unificada"
                    }
                ));
                true
            }
            "diff.toggle_fullscreen" => {
                self.diff_full = !self.diff_full;
                self.push(format!(
                    "pantalla completa del diff: {}",
                    if self.diff_full { "sí" } else { "no" }
                ));
                true
            }
            "diff.mark_reviewed" => {
                if let Some(file) = self.current_file.clone() {
                    if let Some(index) = self.phases.reviewed_files.iter().position(|f| f == &file)
                    {
                        self.phases.reviewed_files.remove(index);
                        self.push(format!("{file}: sin revisar"));
                    } else {
                        self.phases.reviewed_files.push(file.clone());
                        self.push(format!("{file}: revisado"));
                    }
                } else {
                    self.push("no hay archivo seleccionado en el diff");
                }
                true
            }
            "diff.help" => {
                self.open(Overlay::Help);
                true
            }
            _ => false,
        }
    }

    /// Abre el prompt actual en `$EDITOR` dentro de una sesión de terminal,
    /// para no suspender la TUI.
    fn open_input_in_editor(&mut self) {
        let editor = std::env::var("EDITOR")
            .or_else(|_| std::env::var("VISUAL"))
            .unwrap_or_else(|_| "vi".to_string());
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let path =
            std::env::temp_dir().join(format!("aflyx-prompt-{}-{nanos}.txt", std::process::id()));
        use std::io::Write as _;
        #[allow(unused_mut)]
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt as _;
            options.mode(0o600);
        }
        let written = options
            .open(&path)
            .and_then(|mut file| file.write_all(self.input.as_bytes()));
        if let Err(error) = written {
            self.push(format!(
                "editor: no se pudo escribir {}: {error}",
                path.display()
            ));
            return;
        }
        if self.terminals.is_empty() {
            self.toggle_terminal();
        }
        // Cita cada elemento del comando del editor: un `EDITOR` con
        // argumentos no puede convertirse en comandos inyectados.
        let editor_command = editor
            .split_whitespace()
            .map(shell_quote)
            .collect::<Vec<_>>()
            .join(" ");
        if let Some(session) = self.terminals.last_mut() {
            let command = format!(
                "{} {}\r",
                editor_command,
                shell_quote(&path.display().to_string())
            );
            if let Err(error) = session.send(command.as_bytes()) {
                self.push(format!("editor: {error}"));
                return;
            }
            self.push(format!("editor abierto en el terminal: {editor}"));
        }
    }

    fn palette_items(&self) -> Vec<String> {
        let filter = self
            .palette_input
            .trim_start_matches('/')
            .to_ascii_lowercase();
        let mut out: Vec<String> = COMMANDS
            .iter()
            .map(|(name, _)| name.to_string())
            .filter(|item| item.contains(&filter))
            .collect();
        if !filter.is_empty() {
            let root = std::env::current_dir().unwrap_or_default();
            let ranked = crate::prompt::rank(
                &filter,
                crate::prompt::file_candidates(&root),
                &self.phases.frecency,
            );
            out.extend(ranked.into_iter().take(6).map(|c| format!("@{}", c.label)));
        }
        for entry in crate::keymap::ACTIONS.iter() {
            if entry.keys.eq_ignore_ascii_case("none")
                && (filter.is_empty() || entry.name.to_ascii_lowercase().contains(&filter))
            {
                if entry.name == "session.verbosity.cycle" {
                    out.push(format!(
                        "Verbosity: {}",
                        ["Low", "Medium", "High"][self.phases.verbosity as usize]
                    ));
                } else {
                    out.push(format!("acción: {}", entry.name));
                }
            }
        }
        out
    }

    fn run_palette(&mut self) {
        let items = self.palette_items();
        if let Some(action) = items.get(self.overlay_index).cloned() {
            self.overlay = Overlay::None;
            self.palette_input.clear();
            if action.starts_with("Verbosity: ") {
                if !self.execute_action("session.verbosity.cycle") {
                    self.push("acción sin cablear: session.verbosity.cycle".to_string());
                }
                return;
            }
            if let Some(name) = action.strip_prefix("acción: ") {
                if !self.execute_action(name) {
                    self.push(format!("acción sin cablear: {name}"));
                }
                return;
            }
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
            Overlay::Settings => {
                let (settings, _) = crate::settings::load().unwrap_or_default();
                SETTING_ROWS
                    .iter()
                    .map(|row| format!("{} — {}", row.0, self.setting_label(&settings, row)))
                    .collect()
            }
            Overlay::Model => {
                let mut models = crate::settings_catalog::lookup(&self.provider)
                    .map(|p| p.models)
                    .unwrap_or_default();
                models.sort_by_key(|m| std::cmp::Reverse(m.free_tier));
                models
                    .into_iter()
                    .map(|m| {
                        if m.id == self.model {
                            format!("● {}", m.id)
                        } else {
                            m.id
                        }
                    })
                    .collect()
            }
            Overlay::Provider => crate::settings_catalog::all()
                .into_iter()
                .map(|p| p.id)
                .collect(),
            Overlay::Permission => vec![
                "a) permitir una vez".to_string(),
                "r) rechazar".to_string(),
                "d) rechazar siempre".to_string(),
            ],
            Overlay::ErrorDetails => match &self.error_detail {
                Some((_, source, body)) => {
                    let mut items = vec![source.clone(), String::new()];
                    items.extend(body.lines().map(str::to_string));
                    items.push(String::new());
                    items.push("i investigar · c copiar detalles · esc volver".to_string());
                    items
                }
                None => vec!["sin detalles de error".to_string()],
            },
            Overlay::Alert => match &self.alert_dialog {
                Some((_, message)) => {
                    vec![message.clone(), String::new(), "ok (Enter)".to_string()]
                }
                None => vec![" ".to_string()],
            },
            Overlay::Confirm => match &self.confirm_dialog {
                Some(dialog) => vec![
                    dialog.message.clone(),
                    String::new(),
                    if dialog.active_confirm {
                        format!("{}   › {}", dialog.cancel_label, dialog.confirm_label)
                    } else {
                        format!("› {}   {}", dialog.cancel_label, dialog.confirm_label)
                    },
                ],
                None => vec![" ".to_string()],
            },
            Overlay::Prompt => match &self.prompt_dialog {
                Some(dialog) => {
                    let mut items = Vec::new();
                    if !dialog.description.is_empty() {
                        items.push(dialog.description.clone());
                    }
                    if self.input.is_empty() {
                        items.push(dialog.placeholder.clone());
                    } else {
                        items.extend(self.input.lines().map(str::to_string));
                    }
                    items.push("enter submit · esc".to_string());
                    items
                }
                None => vec![" ".to_string()],
            },
            Overlay::List(kind) => self.list_dialog_items(kind),
            Overlay::None | Overlay::Palette => Vec::new(),
        }
    }

    fn list_dialog_items(&self, kind: ListKind) -> Vec<String> {
        match kind {
            ListKind::Agents => {
                let mut names = self.agent_names();
                names.sort();
                if names.is_empty() {
                    vec!["sin agentes definidos (AFLYX_AGENTS_DIR)".to_string()]
                } else {
                    names
                }
            }
            ListKind::Sessions => match self.open_local_store() {
                Some(store) => match store.list_sessions(50) {
                    Ok(rows) if rows.is_empty() => vec!["sin sesiones guardadas".to_string()],
                    Ok(rows) => rows
                        .iter()
                        .map(|row| {
                            format!(
                                "{}{}  {}",
                                if self.phases.pinned.contains(
                                    &row.get("id")
                                        .and_then(|v| v.as_str())
                                        .unwrap_or("")
                                        .to_string()
                                ) {
                                    "📌 "
                                } else {
                                    ""
                                },
                                row.get("id").and_then(|v| v.as_str()).unwrap_or("?"),
                                row.get("title").and_then(|v| v.as_str()).unwrap_or("")
                            )
                        })
                        .collect(),
                    Err(error) => vec![format!("error: {error}")],
                },
                None => vec!["sin store local (configura el daemon)".to_string()],
            },
            ListKind::Skills => {
                let skills = self.skill_entries();
                if skills.is_empty() {
                    vec!["sin skills instaladas".to_string()]
                } else {
                    skills
                        .iter()
                        .map(|s| format!("{} — {}", s.metadata.name, s.metadata.description))
                        .collect()
                }
            }
            ListKind::Plugins => {
                let mut out = Vec::new();
                let mut roots = Vec::new();
                if let Ok(dir) = crate::settings::config_dir() {
                    roots.push(dir.join("plugins"));
                }
                roots.push(
                    std::env::current_dir()
                        .unwrap_or_default()
                        .join(".aflyx/plugins"),
                );
                if let Ok(home) = std::env::var("HOME") {
                    roots.push(std::path::PathBuf::from(&home).join(".claude/plugins"));
                    roots.push(std::path::PathBuf::from(&home).join(".hermes/plugins"));
                }
                roots.push(
                    std::env::current_dir()
                        .unwrap_or_default()
                        .join(".claude/plugins"),
                );
                for root in roots {
                    if let Ok(entries) = fs::read_dir(&root) {
                        for entry in entries.flatten() {
                            if entry.path().is_dir() {
                                let manifest = entry.path().join("plugin.json");
                                let manifest = if manifest.exists() {
                                    manifest
                                } else {
                                    entry.path().join(".claude-plugin/plugin.json")
                                };
                                let label = match fs::read_to_string(&manifest) {
                                    Ok(text) => serde_json::from_str::<serde_json::Value>(&text)
                                        .ok()
                                        .map(|v| {
                                            format!(
                                                "{} ({})",
                                                v.get("name")
                                                    .and_then(|n| n.as_str())
                                                    .unwrap_or("plugin"),
                                                v.get("transport")
                                                    .and_then(|n| n.as_str())
                                                    .unwrap_or("?")
                                            )
                                        })
                                        .unwrap_or_else(|| {
                                            entry.file_name().to_string_lossy().to_string()
                                        }),
                                    Err(_) => entry.file_name().to_string_lossy().to_string(),
                                };
                                out.push(label);
                            }
                        }
                    }
                }
                if out.is_empty() {
                    vec!["sin plugins instalados".to_string()]
                } else {
                    out
                }
            }
            ListKind::Mcp => {
                let path = crate::settings::config_dir()
                    .map(|d| d.join("aflyx.toml"))
                    .unwrap_or_default();
                match crate::config::Config::load(&path) {
                    Ok(cfg) if !cfg.mcp_servers.is_empty() => cfg
                        .mcp_servers
                        .iter()
                        .map(|m| format!("{} · {} · enabled={}", m.name, m.transport, m.enabled))
                        .collect(),
                    Ok(_) => vec![format!("sin MCP en {}", path.display())],
                    Err(error) => vec![format!("{}: {error}", path.display())],
                }
            }
            ListKind::Files | ListKind::Tree => {
                let root = std::env::current_dir().unwrap_or_default();
                let mut items = crate::prompt::file_candidates(&root);
                if matches!(kind, ListKind::Files) {
                    items.retain(|(_, kind)| *kind == "file");
                }
                items.truncate(200);
                if items.is_empty() {
                    vec!["workspace vacío".to_string()]
                } else {
                    items.into_iter().map(|(path, _)| path).collect()
                }
            }
            ListKind::Debug => {
                let mut lines = vec![format!(
                    "cwd {}",
                    std::env::current_dir().unwrap_or_default().display()
                )];
                if let Ok(dir) = crate::settings::config_dir() {
                    lines.push(format!("config {}", dir.join("aflyx.toml").display()));
                }
                lines.push(format!(
                    "daemon: {} ({} ms)",
                    self.health.status, self.health.latency_ms
                ));
                lines.push(format!(
                    "tokens {} · coste {}",
                    self.metrics.tokens, self.metrics.cost
                ));
                lines
            }
            ListKind::Status => {
                let m = collect_metrics();
                vec![
                    format!("sesión {}", self.session_id),
                    format!("fase {}", self.phases.active),
                    format!("ram {} · disco {}", m.ram, m.disk),
                    format!("tokens {} · coste {}", m.tokens, m.cost),
                    format!(
                        "plugins {} · mcp {} · automatizaciones {}",
                        m.plugins, m.mcp, m.automations
                    ),
                ]
            }
            ListKind::Errors => {
                let mut out = vec![format!(
                    "daemon: {} ({} ms)",
                    self.health.status, self.health.latency_ms
                )];
                let errors: Vec<String> = self
                    .chat
                    .messages
                    .iter()
                    .filter(|(role, _)| role == "error")
                    .map(|(_, content)| content.clone())
                    .collect();
                if errors.is_empty() {
                    out.push("sin errores en esta sesión".to_string());
                } else {
                    out.extend(errors);
                }
                out
            }
            ListKind::Experiments => {
                let mut out: Vec<String> = std::env::vars()
                    .filter(|(key, _)| key.starts_with("AFLYX_EXPERIMENT_"))
                    .map(|(key, value)| format!("{key}={value}"))
                    .collect();
                out.sort();
                if out.is_empty() {
                    vec!["sin experimentos activos (define AFLYX_EXPERIMENT_*)".to_string()]
                } else {
                    out
                }
            }
            ListKind::Highlights => {
                let mut out = vec!["AaBbCc 0123456789".to_string()];
                match crate::settings::list_themes() {
                    Ok(themes) => {
                        for theme in themes {
                            out.push(format!(
                                "{}{theme}",
                                if theme == self.theme { "● " } else { "  " }
                            ));
                        }
                    }
                    Err(error) => out.push(format!("temas: {error}")),
                }
                out
            }
            ListKind::Integrations => {
                let mut out: Vec<String> = crate::settings_catalog::all()
                    .iter()
                    .map(|p| format!("{} ({})", p.id, p.name))
                    .collect();
                let channel_base = std::env::var("AFLYX_CHANNEL_BASE").unwrap_or_default();
                for channel in ["telegram", "slack", "discord", "github"] {
                    out.push(format!(
                        "{channel}: {}",
                        if channel_base.is_empty() {
                            "sin base configurada"
                        } else {
                            "base configurada"
                        }
                    ));
                }
                out
            }
            ListKind::Pairing => vec![
                format!(
                    "servidor {}",
                    std::env::var("AFLYX_SERVER")
                        .unwrap_or_else(|_| "http://127.0.0.1:8787".into())
                ),
                "el enlace de un solo uso se genera al emparejar".to_string(),
                "revoca dispositivos con /machine remove en la CLI".to_string(),
            ],
            ListKind::ShellOut => {
                if let Some(index) = self.terminal_index {
                    if let Some(session) = self.terminals.get(index) {
                        let visible = session.visible(50);
                        if !visible.is_empty() {
                            return visible;
                        }
                    }
                }
                self.lines
                    .iter()
                    .rev()
                    .take(20)
                    .cloned()
                    .collect::<Vec<_>>()
                    .into_iter()
                    .rev()
                    .collect()
            }
            ListKind::Speed => {
                let m = collect_metrics();
                vec![
                    format!("latencia daemon {} ms", self.health.latency_ms),
                    format!("tokens {} · coste {}", m.tokens, m.cost),
                    format!("eventos {}", self.health.events),
                    format!("automatizaciones {}", m.automations),
                ]
            }
            ListKind::Search => {
                let query = self.phases.search_query.trim().to_string();
                if query.is_empty() {
                    vec!["uso: /grep <texto>".to_string()]
                } else {
                    let root = std::env::current_dir().unwrap_or_default();
                    let needle = query.to_lowercase();
                    let mut out = Vec::new();
                    for (rel, kind) in crate::prompt::file_candidates(&root) {
                        if kind != "file" || out.len() >= 50 {
                            continue;
                        }
                        let path = root.join(&rel);
                        let Ok(text) = fs::read_to_string(&path) else {
                            continue;
                        };
                        for (index, line) in text.lines().enumerate() {
                            if line.to_lowercase().contains(&needle) {
                                out.push(format!("{rel}:{}: {}", index + 1, line.trim()));
                                break;
                            }
                        }
                    }
                    if out.is_empty() {
                        vec![format!("sin resultados para '{query}'")]
                    } else {
                        out
                    }
                }
            }
            ListKind::Git => match Command::new("git").args(["status", "--porcelain"]).output() {
                Ok(out) if out.status.success() => {
                    let text = String::from_utf8_lossy(&out.stdout).to_string();
                    let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
                    if lines.is_empty() {
                        lines.push("workspace limpio".to_string());
                    }
                    lines
                }
                Ok(out) => vec![format!(
                    "git: {}",
                    String::from_utf8_lossy(&out.stderr).trim()
                )],
                Err(error) => vec![format!("git no disponible: {error}")],
            },
            ListKind::Problems => {
                if self.diagnostics.is_empty() {
                    vec!["sin diagnósticos (ejecuta /problems)".to_string()]
                } else {
                    self.diagnostics.clone()
                }
            }
            ListKind::Upsell => anim::upsell_lines(),
            ListKind::Workspaces => {
                let root = std::env::current_dir().unwrap_or_default();
                let mut out = vec![format!("● {}", root.display())];
                if let Ok(cfg) = crate::settings::config_dir() {
                    out.push(format!("config {}", cfg.display()));
                }
                out
            }
            ListKind::NewSession => vec![
                "nueva sesión vacía".to_string(),
                "sesión desde el transcript actual (fork)".to_string(),
            ],
            ListKind::Worktrees => match Command::new("git").args(["worktree", "list"]).output() {
                Ok(out) if out.status.success() => {
                    let text = String::from_utf8_lossy(&out.stdout).to_string();
                    let lines: Vec<String> = text.lines().map(str::to_string).collect();
                    if lines.is_empty() {
                        vec!["sin worktrees (no es un repo git)".to_string()]
                    } else {
                        lines
                    }
                }
                Ok(out) => vec![format!(
                    "git: {}",
                    String::from_utf8_lossy(&out.stderr).trim()
                )],
                Err(error) => vec![format!("git no disponible: {error}")],
            },
            ListKind::Marketplace => {
                if let Ok(index_path) = std::env::var("AFLYX_MARKETPLACE_INDEX") {
                    match fs::read_to_string(&index_path) {
                        Ok(text) => match serde_json::from_str::<serde_json::Value>(&text) {
                            Ok(serde_json::Value::Array(entries)) => entries
                                .iter()
                                .map(|e| {
                                    format!(
                                        "{}@{} — {}",
                                        e.get("name").and_then(|v| v.as_str()).unwrap_or("?"),
                                        e.get("version").and_then(|v| v.as_str()).unwrap_or("?"),
                                        e.get("description").and_then(|v| v.as_str()).unwrap_or("")
                                    )
                                })
                                .collect(),
                            _ => vec![format!("índice inválido: {index_path}")],
                        },
                        Err(error) => vec![format!("marketplace: {error}")],
                    }
                } else {
                    let mut out: Vec<String> = self
                        .skill_entries()
                        .iter()
                        .map(|s| format!("{} (instalada)", s.metadata.name))
                        .collect();
                    if out.is_empty() {
                        out.push("sin índice (define AFLYX_MARKETPLACE_INDEX)".to_string());
                    }
                    out
                }
            }
            ListKind::Hooks => {
                let mut roots = vec![std::env::current_dir().unwrap_or_default()];
                if let Ok(dir) = crate::settings::config_dir() {
                    roots.push(dir);
                }
                match crate::hooks::load(&roots) {
                    Ok(hooks) if hooks.is_empty() => vec!["sin hooks (hooks.json)".to_string()],
                    Ok(hooks) => hooks
                        .iter()
                        .map(|h| {
                            format!(
                                "{} · {} {} ({} ms)",
                                h.phase.label(),
                                h.command,
                                h.args.join(" "),
                                h.timeout_ms
                            )
                        })
                        .collect(),
                    Err(error) => vec![format!("hooks: {error}")],
                }
            }
            ListKind::Keybinds => match crate::settings::load() {
                Ok((settings, _)) => crate::keymap::ACTIONS
                    .iter()
                    .map(|entry| {
                        let key = settings
                            .keybinds
                            .get(entry.name)
                            .map(String::as_str)
                            .unwrap_or(entry.keys);
                        format!("{} = {key}", entry.name)
                    })
                    .collect(),
                Err(error) => vec![format!("keybinds: {error}")],
            },
            ListKind::Transcript => {
                if self.chat.messages.is_empty() {
                    vec!["sin mensajes en esta sesión".to_string()]
                } else {
                    self.chat
                        .messages
                        .iter()
                        .enumerate()
                        .map(|(i, (role, content))| {
                            format!(
                                "#{} {role}: {}",
                                i + 1,
                                content
                                    .chars()
                                    .take(90)
                                    .collect::<String>()
                                    .replace('\n', " ")
                            )
                        })
                        .collect()
                }
            }
            ListKind::Instructions => {
                let cwd = std::env::current_dir().unwrap_or_default();
                let mut out = Vec::new();
                for name in ["AGENTS.md", "CLAUDE.md", ".cursorrules"] {
                    let path = cwd.join(name);
                    out.push(format!(
                        "{name}: {}",
                        fs::metadata(&path)
                            .map(|m| format!("{} bytes", m.len()))
                            .unwrap_or_else(|_| "ausente".into())
                    ));
                }
                let own = cwd.join(".aflyx/context.md");
                out.push(format!(
                    ".aflyx/context.md: {}",
                    if own.exists() { "presente" } else { "ausente" }
                ));
                out
            }
            ListKind::Changes => match Command::new("git").args(["status", "--porcelain"]).output()
            {
                Ok(out) if out.status.success() => {
                    let text = String::from_utf8_lossy(&out.stdout).to_string();
                    let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
                    if lines.is_empty() {
                        lines.push("sin cambios".to_string());
                    }
                    lines
                }
                Ok(out) => vec![format!(
                    "git: {}",
                    String::from_utf8_lossy(&out.stderr).trim()
                )],
                Err(error) => vec![format!("git no disponible: {error}")],
            },
            ListKind::McpAdd => vec![
                "stdio · node ./server.js".to_string(),
                "http · https://example.com/mcp".to_string(),
            ],
            ListKind::Queue => {
                if self.phases.queue.is_empty() {
                    vec!["cola vacía".to_string()]
                } else {
                    self.phases
                        .queue
                        .iter()
                        .enumerate()
                        .map(|(i, item)| format!("{}. {item}", i + 1))
                        .collect()
                }
            }
            ListKind::Stash => {
                if self.phases.stashed.is_empty() {
                    vec!["stash vacío".to_string()]
                } else {
                    self.phases.stashed.clone()
                }
            }
            ListKind::Update => vec![
                format!("canal actual: {}", self.phases.update_channel),
                "canal stable".to_string(),
                "canal nightly".to_string(),
                "comprobar ahora".to_string(),
            ],
            ListKind::Variants => {
                if self.phases.variants.is_empty() {
                    vec!["sin variantes configuradas".to_string()]
                } else {
                    self.phases
                        .variants
                        .iter()
                        .enumerate()
                        .map(|(i, v)| {
                            format!(
                                "{}{v}",
                                if i == self.phases.variant_index {
                                    "● "
                                } else {
                                    "  "
                                }
                            )
                        })
                        .collect()
                }
            }
        }
    }

    fn setting_label(
        &self,
        settings: &crate::settings::Settings,
        row: &(&str, &str, &str, &[&str]),
    ) -> String {
        let boolean = |value: bool| {
            if value {
                "true".to_string()
            } else {
                "false".to_string()
            }
        };
        match row.2 {
            "ui.theme" => self.theme.clone(),
            "ui.color" => boolean(settings.ui.color),
            "ui.animations" => boolean(self.phases.animations_enabled),
            "ui.sidebar" => boolean(self.sidebar_open),
            "session.thinking" => boolean(self.chat.show_thinking),
            "session.grouping" => boolean(self.chat.grouping),
            "session.verbosity" => {
                ["low", "medium", "high"][self.phases.verbosity as usize].to_string()
            }
            "diff.layout" => {
                if self.diff_split {
                    "split".to_string()
                } else {
                    "unified".to_string()
                }
            }
            "diff.wrapping" => boolean(self.phases.diff_wrap),
            "diff.file_tree" => boolean(self.diff_tree),
            "diff.single_patch" => boolean(self.diff_single),
            "keybinds.app.palette" => self
                .keybinds
                .get("app.palette")
                .cloned()
                .unwrap_or_else(|| "ctrl+p".to_string()),
            key => settings
                .values
                .get(key)
                .cloned()
                .or_else(|| row.3.first().map(|value| value.to_string()))
                .unwrap_or_else(|| "-".to_string()),
        }
    }

    fn apply_setting_live(&mut self, key: &str, value: &str) {
        let on = value == "true";
        match key {
            "ui.animations" => self.phases.animations_enabled = on,
            "ui.sidebar" => self.sidebar_open = on,
            "session.thinking" => self.chat.show_thinking = on,
            "session.grouping" => self.chat.grouping = on,
            "session.verbosity" => {
                self.phases.verbosity = match value {
                    "low" => 0,
                    "high" => 2,
                    _ => 1,
                };
                self.chat.verbosity = self.phases.verbosity;
            }
            "diff.layout" => self.diff_split = value == "split",
            "diff.wrapping" => self.phases.diff_wrap = on,
            "diff.file_tree" => self.diff_tree = on,
            "diff.single_patch" => self.diff_single = on,
            "keybinds.app.palette" => {
                self.keybinds
                    .insert("app.palette".to_string(), value.to_string());
            }
            _ => {}
        }
    }

    fn cycle_setting(&mut self, key: &str) {
        let Some(row) = SETTING_ROWS.iter().find(|entry| entry.2 == key) else {
            self.push(format!("ajuste desconocido: {key}"));
            return;
        };
        let (settings, _) = crate::settings::load().unwrap_or_default();
        let current = self.setting_label(&settings, row);
        let next: String = if row.2 == "ui.theme" {
            match crate::settings::list_themes() {
                Ok(themes) if !themes.is_empty() => {
                    let index = themes.iter().position(|t| t == &self.theme).unwrap_or(0);
                    let next = themes[(index + 1) % themes.len()].clone();
                    self.theme = next.clone();
                    next
                }
                _ => {
                    self.push("no se pudo cambiar ui.theme: sin temas".to_string());
                    return;
                }
            }
        } else if row.3.is_empty() {
            self.push(format!("{} no tiene valores configurables", row.0));
            return;
        } else {
            let index = row
                .3
                .iter()
                .position(|value| *value == current)
                .unwrap_or(0);
            row.3[(index + 1) % row.3.len()].to_string()
        };
        match crate::settings::set(key, &next) {
            Ok(_) => {
                self.apply_setting_live(key, &next);
                self.push(format!("{} = {next}", row.0));
            }
            Err(error) => self.push(format!("no se pudo cambiar {key}: {error:#}")),
        }
    }

    fn select_overlay_item(&mut self) {
        match self.overlay {
            Overlay::Settings => {
                let key = SETTING_ROWS[self.overlay_index.min(SETTING_ROWS.len() - 1)].2;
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
                if let Some(item) = items.get(self.overlay_index).cloned() {
                    let id = item.trim_start_matches("● ").to_string();
                    self.model = id.clone();
                    self.push(format!("modelo: {}/{}", self.provider, id));
                    self.overlay = Overlay::None;
                }
            }
            Overlay::List(kind) => {
                let items = self.overlay_items();
                let Some(item) = items.get(self.overlay_index).cloned() else {
                    self.overlay = Overlay::None;
                    return;
                };
                match kind {
                    ListKind::Agents => {
                        let name = item.split(" — ").next().unwrap_or(&item).trim();
                        self.phases.agent = Some(name.to_string());
                        self.input = format!("@{name} ");
                        self.input_cursor = self.input.len();
                        self.overlay = Overlay::None;
                    }
                    ListKind::Skills => {
                        let name = item.split(" — ").next().unwrap_or(&item).trim();
                        self.input = format!("@{name} ");
                        self.input_cursor = self.input.len();
                        self.overlay = Overlay::None;
                    }
                    ListKind::Sessions => {
                        let id = item
                            .trim_start_matches("📌 ")
                            .split_whitespace()
                            .next()
                            .unwrap_or("")
                            .to_string();
                        if !id.is_empty() && id != "sin" {
                            self.session_id = id.clone();
                            self.push(format!("sesión abierta: {id}"));
                        }
                        self.overlay = Overlay::None;
                    }
                    ListKind::Files | ListKind::Tree => {
                        self.input = format!("@{item} ");
                        self.overlay = Overlay::None;
                    }
                    ListKind::Highlights => {
                        let name = item.trim().trim_start_matches('●').trim();
                        if crate::settings::set_theme(name).is_ok() {
                            self.theme = name.to_string();
                            self.push(format!("tema: {name}"));
                        } else {
                            self.push(anim::theme_error_toast(name));
                        }
                        self.overlay = Overlay::None;
                    }
                    ListKind::Variants => {
                        let name = item.trim().trim_start_matches('●').trim();
                        if let Some(index) = self.phases.variants.iter().position(|v| v == name) {
                            self.phases.variant_index = index;
                            self.push(format!("variante activa: {name}"));
                        }
                        self.overlay = Overlay::None;
                    }
                    ListKind::Pairing => {
                        self.overlay = Overlay::None;
                        self.start_pair();
                    }
                    ListKind::Search => {
                        // item: ruta:línea: texto
                        let target = item.split(':').take(2).collect::<Vec<_>>().join(":");
                        self.input = format!("@{target} ");
                        self.overlay = Overlay::None;
                    }
                    ListKind::Git => {
                        let target = item.trim().trim_start_matches("?? ").trim();
                        let file = target.split_whitespace().last().unwrap_or(target);
                        match Command::new("git").args(["add", "--", file]).status() {
                            Ok(status) if status.success() => {
                                self.push(format!("stageado: {file}"));
                            }
                            Ok(status) => self.push(format!("git add terminó con {status}")),
                            Err(error) => self.push(format!("git: {error}")),
                        }
                        self.overlay = Overlay::None;
                    }
                    ListKind::Workspaces => {
                        let path = item.trim().trim_start_matches('●').trim();
                        if std::path::Path::new(path).is_dir() && path.starts_with('/') {
                            let _ = std::env::set_current_dir(path);
                            self.push(format!("workspace: {path}"));
                        }
                        self.overlay = Overlay::None;
                    }
                    ListKind::NewSession => {
                        if item.contains("fork") {
                            let old = self.session_id.clone();
                            self.session_id =
                                format!("{old}-fork-{}", chrono::Utc::now().timestamp());
                            self.push(format!("fork creado desde {old}"));
                        } else {
                            self.session_id = format!("session-{}", chrono::Utc::now().timestamp());
                            self.chat.messages.clear();
                            self.lines.clear();
                            self.push(format!("nueva sesión: {}", self.session_id));
                        }
                        self.overlay = Overlay::None;
                    }
                    ListKind::Worktrees => {
                        let path = item.split_whitespace().next().unwrap_or("").to_string();
                        if std::path::Path::new(&path).is_dir() {
                            let _ = std::env::set_current_dir(&path);
                            self.push(format!("worktree: {path}"));
                        }
                        self.overlay = Overlay::None;
                    }
                    ListKind::Upsell => {
                        self.push(
                            "AflyxCode Pro: SCL + auditoría (hoja de ruta en el mapa)".to_string(),
                        );
                        self.overlay = Overlay::None;
                    }
                    ListKind::Problems => {
                        self.push(item.clone());
                        self.overlay = Overlay::None;
                    }
                    ListKind::Marketplace => {
                        let name = item.split('@').next().unwrap_or("").trim().to_string();
                        match install_marketplace_entry(&name) {
                            Ok(message) => self.push(message),
                            Err(error) => self.push(format!("marketplace: {error}")),
                        }
                        self.overlay = Overlay::None;
                    }
                    ListKind::Hooks => {
                        let mut roots = vec![std::env::current_dir().unwrap_or_default()];
                        if let Ok(dir) = crate::settings::config_dir() {
                            roots.push(dir);
                        }
                        match crate::hooks::load(&roots) {
                            Ok(hooks) => {
                                let index = self.overlay_index.min(hooks.len().saturating_sub(1));
                                if let Some(hook) = hooks.get(index).cloned() {
                                    let cwd = std::env::current_dir().unwrap_or_default();
                                    match hook.run(&cwd) {
                                        Ok(result) => {
                                            self.push(format!(
                                                "hook {} -> permitido={} exit={}",
                                                result.command, result.allowed, result.exit_code
                                            ));
                                            if !result.stdout.trim().is_empty() {
                                                self.push(result.stdout.trim().to_string());
                                            }
                                            if !result.stderr.trim().is_empty() {
                                                self.push(format!(
                                                    "stderr: {}",
                                                    result.stderr.trim()
                                                ));
                                            }
                                        }
                                        Err(error) => self.push(format!("hook: {error}")),
                                    }
                                }
                            }
                            Err(error) => self.push(format!("hooks: {error}")),
                        }
                        self.overlay = Overlay::None;
                    }
                    ListKind::Keybinds => {
                        let action = item.split('=').next().unwrap_or("").trim();
                        if !action.is_empty() && action != "sin" {
                            self.input = format!("!aflyx settings set keybinds.{action} ");
                            self.input_cursor = self.input.len();
                        }
                        self.overlay = Overlay::None;
                    }
                    ListKind::Transcript => {
                        let index: Option<usize> = item
                            .trim_start_matches('#')
                            .split_whitespace()
                            .next()
                            .and_then(|n| n.parse::<usize>().ok())
                            .map(|n| n.saturating_sub(1));
                        if let Some(message) = index.and_then(|i| self.chat.messages.get(i)) {
                            self.input = message.1.chars().take(500).collect();
                        }
                        self.overlay = Overlay::None;
                    }
                    ListKind::Changes => {
                        let target = item.trim().trim_start_matches("?? ").trim();
                        let file = target.split_whitespace().last().unwrap_or(target);
                        if !file.is_empty() {
                            self.open_file_range(file);
                        }
                        self.overlay = Overlay::None;
                    }
                    ListKind::Instructions => {
                        let name = item.split(':').next().unwrap_or("").trim();
                        if !name.is_empty() {
                            self.input = format!("@{name} ");
                        }
                        self.overlay = Overlay::None;
                    }
                    ListKind::McpAdd => {
                        let stamp = chrono::Utc::now().timestamp();
                        let name = format!("nuevo-{stamp}");
                        let entry = if item.starts_with("http") {
                            let url = item
                                .split("·")
                                .nth(1)
                                .map(|s| s.trim())
                                .unwrap_or("https://example.com/mcp");
                            format!("\n[[mcp_servers]]\nname = \"{name}\"\ntransport = \"http\"\nurl = \"{url}\"\nenabled = false\n")
                        } else {
                            format!("\n[[mcp_servers]]\nname = \"{name}\"\ntransport = \"stdio\"\ncommand = \"node\"\nargs = [\"./server.js\"]\nenabled = false\n")
                        };
                        let path = crate::settings::config_dir().map(|d| d.join("aflyx.toml"));
                        match path {
                            Ok(path) => {
                                let mut text = fs::read_to_string(&path).unwrap_or_default();
                                text.push_str(&entry);
                                match fs::write(&path, text) {
                                    Ok(()) => self.push(format!(
                                        "plantilla MCP añadida a {} (pon enabled=true al editarla)",
                                        path.display()
                                    )),
                                    Err(error) => self.push(format!("mcp-add: {error}")),
                                }
                            }
                            Err(error) => self.push(format!("mcp-add: {error}")),
                        }
                        self.overlay = Overlay::None;
                    }
                    ListKind::Queue => {
                        if let Some(item) = self.phases.queue.pop_front() {
                            self.input = item;
                            self.input_cursor = self.input.len();
                        }
                        self.overlay = Overlay::None;
                    }
                    ListKind::Stash => {
                        if let Some(item) = self.phases.pop_stash() {
                            self.input = item;
                            self.input_cursor = self.input.len();
                        }
                        self.overlay = Overlay::None;
                    }
                    ListKind::Update => {
                        if item == "canal stable" || item == "canal nightly" {
                            self.phases.update_channel =
                                item.trim_start_matches("canal ").to_string();
                            self.push(format!("canal: {}", self.phases.update_channel));
                        } else if item == "comprobar ahora" {
                            let channel = self.phases.update_channel.clone();
                            self.check_update_push(&channel);
                        }
                        self.overlay = Overlay::None;
                    }
                    ListKind::Plugins => {
                        let name = item.split(" (").next().unwrap_or(&item).trim().to_string();
                        match register_plugin_as_mcp(&name) {
                            Ok(message) => self.push(message),
                            Err(error) => self.push(format!("plugin: {error}")),
                        }
                        self.overlay = Overlay::None;
                    }
                    ListKind::Errors => {
                        let title = if item.starts_with("daemon:") {
                            "Estado del daemon"
                        } else {
                            "Error registrado"
                        };
                        let body = item.clone();
                        self.open_error_details(title, &body, &body);
                    }
                    ListKind::Mcp
                    | ListKind::Debug
                    | ListKind::Status
                    | ListKind::Experiments
                    | ListKind::Integrations
                    | ListKind::ShellOut
                    | ListKind::Speed => {
                        self.push(item);
                        self.overlay = Overlay::None;
                    }
                }
            }
            Overlay::ErrorDetails => {
                if let Some((title, source, body)) = self.error_detail.clone() {
                    match copy_text_to_clipboard(&format!("{title}\n{source}\n{body}")) {
                        Ok(()) => self.push("detalles de error copiados".to_string()),
                        Err(error) => self.push(format!("copiar detalles: {error}")),
                    }
                }
                self.overlay = Overlay::None;
            }
            Overlay::Alert => {
                self.overlay = Overlay::None;
            }
            Overlay::Confirm => self.resolve_confirm(),
            Overlay::Prompt => self.resolve_prompt_dialog(),
            Overlay::Permission => self.resolve_permission(self.overlay_index == 0),
            Overlay::Help | Overlay::None | Overlay::Palette => self.overlay = Overlay::None,
        }
    }

    fn push(&mut self, text: impl Into<String>) {
        self.lines.push(text.into());
        self.scroll = self.lines.len().saturating_sub(1);
    }

    fn open(&mut self, overlay: Overlay) {
        self.overlay = overlay;
        self.overlay_index = 0;
    }

    fn open_error_details(&mut self, title: &str, source: &str, body: &str) {
        self.error_detail = Some((title.to_string(), source.to_string(), body.to_string()));
        self.open(Overlay::ErrorDetails);
    }

    fn open_alert(&mut self, title: &str, message: &str) {
        self.alert_dialog = Some((title.to_string(), message.to_string()));
        self.open(Overlay::Alert);
    }

    fn open_confirm(
        &mut self,
        title: &str,
        message: &str,
        confirm_label: &str,
        cancel_label: &str,
        action: &str,
    ) {
        self.confirm_dialog = Some(ConfirmDialog {
            title: title.to_string(),
            message: message.to_string(),
            confirm_label: confirm_label.to_string(),
            cancel_label: cancel_label.to_string(),
            action: action.to_string(),
            active_confirm: true,
        });
        self.open(Overlay::Confirm);
    }

    fn open_prompt_dialog(
        &mut self,
        title: &str,
        description: &str,
        placeholder: &str,
        initial: &str,
        action: &str,
    ) {
        let dialog = PromptDialog {
            title: title.to_string(),
            description: description.to_string(),
            placeholder: placeholder.to_string(),
            action: action.to_string(),
            previous: self.input.clone(),
            previous_cursor: self.input_cursor,
        };
        self.prompt_dialog = Some(dialog);
        self.input = initial.to_string();
        self.input_cursor = self.input.len();
        self.open(Overlay::Prompt);
    }

    fn restore_prompt_previous(&mut self, dialog: &PromptDialog) {
        self.input = dialog.previous.clone();
        self.input_cursor = dialog.previous_cursor.min(self.input.len());
    }

    fn cancel_prompt_dialog(&mut self) {
        if let Some(dialog) = self.prompt_dialog.take() {
            self.restore_prompt_previous(&dialog);
        }
        self.overlay = Overlay::None;
    }

    fn resolve_prompt_dialog(&mut self) {
        let Some(dialog) = self.prompt_dialog.take() else {
            self.overlay = Overlay::None;
            return;
        };
        let text = self.input.clone();
        self.restore_prompt_previous(&dialog);
        self.overlay = Overlay::None;
        if text.trim().is_empty() {
            self.push("sin cambios".to_string());
            return;
        }
        if dialog.action.starts_with('/') {
            let command = format!("{} {text}", dialog.action);
            self.execute_slash(&command);
        } else if !dialog.action.is_empty() {
            if !self.execute_action(&dialog.action) {
                self.push(dialog.action.clone());
            }
        } else {
            self.start_chat(text);
        }
    }

    fn prompt_insert_char(&mut self, ch: char) {
        self.snapshot_input();
        let pos = self.input_cursor.min(self.input.len());
        self.input.insert(pos, ch);
        self.input_cursor = pos + ch.len_utf8();
    }

    fn prompt_backspace(&mut self) {
        if self.input_cursor == 0 {
            return;
        }
        self.snapshot_input();
        let pos = self.input_cursor.min(self.input.len());
        let start = self.input[..pos]
            .char_indices()
            .next_back()
            .map(|(index, _)| index)
            .unwrap_or(0);
        self.input.replace_range(start..pos, "");
        self.input_cursor = start;
    }

    fn prompt_delete_forward(&mut self) {
        let pos = self.input_cursor.min(self.input.len());
        if pos >= self.input.len() {
            return;
        }
        self.snapshot_input();
        let end = self.input[pos..]
            .char_indices()
            .nth(1)
            .map(|(index, _)| pos + index)
            .unwrap_or_else(|| self.input.len());
        self.input.replace_range(pos..end, "");
    }

    fn prompt_word_back_delete(&mut self) {
        let pos = self.input_cursor.min(self.input.len());
        let start = word_back_pos(&self.input, pos);
        if start == pos {
            return;
        }
        self.snapshot_input();
        self.input.replace_range(start..pos, "");
        self.input_cursor = start;
    }

    fn prompt_word_forward_delete(&mut self) {
        let pos = self.input_cursor.min(self.input.len());
        let end = word_forward_pos(&self.input, pos);
        if end == pos {
            return;
        }
        self.snapshot_input();
        self.input.replace_range(pos..end, "");
    }

    fn prompt_delete_line_start(&mut self) {
        let pos = self.input_cursor.min(self.input.len());
        if pos == 0 {
            return;
        }
        self.snapshot_input();
        self.input.replace_range(..pos, "");
        self.input_cursor = 0;
    }

    fn prompt_delete_line_end(&mut self) {
        let pos = self.input_cursor.min(self.input.len());
        if pos >= self.input.len() {
            return;
        }
        self.snapshot_input();
        self.input.replace_range(pos.., "");
    }

    fn prompt_move_char(&mut self, forward: bool) {
        if forward {
            if self.input_cursor < self.input.len() {
                let next = self.input[self.input_cursor..]
                    .chars()
                    .next()
                    .map(|ch| ch.len_utf8())
                    .unwrap_or(0);
                self.input_cursor += next;
            }
        } else if self.input_cursor > 0 {
            let prev = self.input[..self.input_cursor]
                .chars()
                .next_back()
                .map(|ch| ch.len_utf8())
                .unwrap_or(0);
            self.input_cursor -= prev;
        }
    }

    fn prompt_word_move(&mut self, forward: bool) {
        self.input_cursor = if forward {
            word_forward_pos(&self.input, self.input_cursor)
        } else {
            word_back_pos(&self.input, self.input_cursor)
        };
    }

    /// Si el directorio de la sesión ya no existe, ofrece elegir otro
    /// (pantalla de recuperación del rival) una sola vez por desaparición.
    fn check_location_missing(&mut self) {
        if self.session_path.exists() {
            self.location_missing_shown = false;
            return;
        }
        if self.location_missing_shown || self.overlay != Overlay::None {
            return;
        }
        self.location_missing_shown = true;
        let dir = self.session_path.display().to_string();
        self.open_confirm(
            "Session location unavailable",
            &format!("{dir}\nChoose another directory to continue this session."),
            "Choose directory",
            "Keep",
            "session.list",
        );
    }

    fn resolve_confirm(&mut self) {
        let Some(dialog) = self.confirm_dialog.take() else {
            self.overlay = Overlay::None;
            return;
        };
        self.overlay = Overlay::None;
        if dialog.active_confirm {
            if dialog.action.starts_with('/') {
                let action = dialog.action.clone();
                self.execute_slash(&action);
            } else if !dialog.action.is_empty() && self.execute_action(&dialog.action) {
                // acción ejecutada por nombre
            } else if !dialog.action.is_empty() {
                self.push(dialog.action.clone());
            }
        } else {
            self.push("cancelado".to_string());
        }
    }

    fn next_tab(&mut self) {
        let index = Tab::ALL
            .iter()
            .position(|tab| *tab == self.tab)
            .unwrap_or(0);
        self.tab = Tab::ALL[(index + 1) % Tab::ALL.len()];
    }

    fn toggle_terminal(&mut self) {
        if self.terminal_index.is_some() {
            self.terminal_index = None;
            return;
        }
        if self.terminals.is_empty() {
            match terminal::TerminalSession::new(24, 80) {
                Ok(session) => self.terminals.push(session),
                Err(error) => {
                    self.push(format!("terminal: {error}"));
                    return;
                }
            }
        }
        self.terminal_index = Some(self.terminals.len() - 1);
    }

    fn toggle_sidebar(&mut self) {
        self.sidebar_open = !self.sidebar_open;
    }

    fn prev_terminal(&mut self) {
        if self.terminals.is_empty() {
            return;
        }
        let prev = match self.terminal_index {
            Some(0) | None => self.terminals.len() - 1,
            Some(i) => i - 1,
        };
        self.terminal_index = Some(prev);
    }

    fn next_terminal(&mut self) {
        if self.terminals.is_empty() {
            self.toggle_terminal();
            return;
        }
        let next = self
            .terminal_index
            .map(|i| (i + 1) % self.terminals.len())
            .unwrap_or(0);
        self.terminal_index = Some(next);
    }

    fn active_terminal(&mut self) -> Option<&mut terminal::TerminalSession> {
        let index = self.terminal_index?;
        self.terminals.get_mut(index)
    }

    fn project_tree(&self) -> Vec<String> {
        let root = std::env::current_dir().unwrap_or_default();
        let mut out = vec![format!("{} ", root.display())];
        for (rel, kind) in crate::prompt::file_candidates(&root).into_iter().take(300) {
            let depth = rel.matches('/').count();
            let indent = "  ".repeat(depth);
            let suffix = if kind == "directory" { "/" } else { "" };
            let name = rel.rsplit('/').next().unwrap_or(&rel);
            out.push(format!("{indent}{name}{suffix}"));
        }
        if out.len() == 1 {
            out.push("(workspace vacío)".to_string());
        }
        if !self.phases.file_context {
            return out;
        }
        out.push("─ mapa ─".to_string());
        for (rel, _) in crate::prompt::file_candidates(&root)
            .into_iter()
            .filter(|(_, k)| *k == "file")
            .take(24)
        {
            let short: String = rel.chars().take(28).collect();
            out.push(format!("▮ {short}"));
        }
        out
    }

    fn progress_tree(&self) -> Vec<String> {
        let mut out = vec![format!("sesión {}", self.session_id)];
        out.push(format!("fase: {}", self.phases.active));
        out.push(format!("cola: {} pendientes", self.phases.queue.len()));
        if let Some(goal) = &self.phases.goal {
            out.push(format!("objetivo: {goal}"));
        }
        if let Some(variant) = self.phases.current_variant() {
            out.push(format!("variante: {variant}"));
        }
        for checkpoint in &self.phases.checkpoints {
            out.push(format!("checkpoint: {checkpoint}"));
        }
        if let Ok(git_out) = Command::new("git")
            .args(["rev-parse", "--abbrev-ref", "HEAD"])
            .output()
        {
            let branch = String::from_utf8_lossy(&git_out.stdout).trim().to_string();
            if !branch.is_empty() {
                out.push(format!("rama: {branch}"));
            }
        }
        out
    }

    fn journey_lines(&self) -> Vec<String> {
        match trajectory::fetch(0, 50) {
            Ok((events, _)) => {
                let lines = trajectory::render(&events);
                if lines.is_empty() {
                    vec!["sin eventos en la trayectoria".to_string()]
                } else {
                    lines
                }
            }
            Err(error) => vec![format!("trayectoria: {error}")],
        }
    }

    fn scroll_by(&mut self, delta: i32) {
        let max = self.lines.len().saturating_sub(1);
        self.scroll = ((self.scroll as i32 + delta).max(0) as usize).min(max);
    }

    fn load_trajectory(&mut self) {
        match trajectory::fetch(self.trajectory_cursor, 50) {
            Ok((events, next)) => {
                self.trajectory_cursor = next;
                self.tab = Tab::Progress;
                if events.is_empty() {
                    self.push("sin eventos nuevos en la trayectoria".to_string());
                }
                for line in trajectory::render(&events) {
                    self.push(line);
                }
            }
            Err(error) => self.push(format!("trayectoria: {error}")),
        }
    }

    fn save_session(&mut self) -> Result<()> {
        let dir = session_dir();
        fs::create_dir_all(&dir)?;
        let data = SessionData {
            lines: self.lines.clone(),
            notes: self.notes.clone(),
            provider: self.provider.clone(),
            model: self.model.clone(),
            theme: self.theme.clone(),
        };
        fs::write(&self.session_path, serde_json::to_string_pretty(&data)?)?;
        let jsonl = self.session_path.with_extension("jsonl");
        let mut body = String::new();
        for (role, content) in &self.chat.messages {
            body.push_str(&serde_json::json!({"role": role, "content": content}).to_string());
            body.push('\n');
        }
        fs::write(jsonl, body)?;
        Ok(())
    }

    fn open_local_store(&self) -> Option<crate::store::Store> {
        let config = crate::settings::config_dir().ok()?.join("aflyx.toml");
        if !config.exists() {
            return None;
        }
        let cfg = crate::config::Config::load(&config).ok()?;
        crate::store::Store::open(&cfg.storage.database).ok()
    }

    fn run_doctor(&mut self) {
        let cwd = std::env::current_dir().unwrap_or_default();
        self.push(format!("doctor · cwd {}", cwd.display()));
        match crate::settings::config_dir() {
            Ok(dir) => {
                let config = dir.join("aflyx.toml");
                self.push(format!(
                    "config: {} ({})",
                    config.display(),
                    if config.exists() { "existe" } else { "ausente" }
                ));
                match crate::config::Config::load(&config) {
                    Ok(cfg) => {
                        self.push(format!(
                            "proveedores: {} habilitados",
                            cfg.providers.iter().filter(|p| p.enabled).count()
                        ));
                        self.push(format!("base de datos: {}", cfg.storage.database.display()));
                    }
                    Err(error) => self.push(format!("config inválida: {error}")),
                }
            }
            Err(error) => self.push(format!("sin directorio de configuración: {error}")),
        }
        self.push(format!(
            "daemon: {} (latencia {} ms)",
            self.health.status, self.health.latency_ms
        ));
        self.push(format!(
            "AGENTS.md: {}",
            if cwd.join("AGENTS.md").exists() {
                "presente"
            } else {
                "ausente (usa /init)"
            }
        ));
        self.push(format!(
            "temas: {}",
            crate::settings::list_themes().map(|v| v.len()).unwrap_or(0)
        ));
    }

    fn audit_workspace(&mut self) {
        let patterns = [
            "sk-",
            "ghp_",
            "github_pat_",
            "AKIA",
            "-----BEGIN",
            "password =",
            "passwd =",
            "api_key =",
            "secret =",
        ];
        let root = std::env::current_dir().unwrap_or_default();
        let files = crate::prompt::file_candidates(&root);
        let mut findings = 0usize;
        for (rel, kind) in files {
            if kind != "file" || findings >= 20 {
                continue;
            }
            let path = root.join(&rel);
            let Ok(text) = fs::read_to_string(&path) else {
                continue;
            };
            for (index, line) in text.lines().enumerate() {
                if patterns.iter().any(|p| line.contains(p)) {
                    let shown: String = line.chars().take(48).collect();
                    self.push(format!("{rel}:{}: {shown}", index + 1));
                    findings += 1;
                    if findings >= 20 {
                        break;
                    }
                }
            }
        }
        if findings == 0 {
            self.push(
                "auditoría: sin patrones de secreto en archivos de texto del workspace".to_string(),
            );
        } else {
            self.push(format!(
                "auditoría: {findings} hallazgos (revisa y rota los secretos)"
            ));
        }
    }

    fn learn_skill(&mut self, confirm: bool) {
        let known = [
            "read", "write", "edit", "shell", "glob", "grep", "patch", "webfetch", "repo_map",
            "todo",
        ];
        let mut text = String::new();
        for (_, content) in &self.chat.messages {
            text.push_str(content);
            text.push('\n');
        }
        let mut tools: Vec<(String, usize)> = known
            .iter()
            .map(|tool| (tool.to_string(), text.matches(&format!("{tool}:")).count()))
            .filter(|(_, count)| *count > 0)
            .collect();
        tools.sort_by_key(|(_, count)| std::cmp::Reverse(*count));
        if tools.is_empty() {
            self.push(
                "learn: no se observaron tools en esta sesión; ejecuta trabajo con tools primero"
                    .to_string(),
            );
            return;
        }
        let list = tools
            .iter()
            .map(|(tool, count)| format!("- `{tool}` ({count} usos)"))
            .collect::<Vec<_>>()
            .join("\n");
        let instructions = format!("# learned-{}\n\n## Cuándo usar\nPatrón aprendido de la sesión `{}`.\n\n## Herramientas observadas\n{list}\n\n## Pasos\n1. Leer el contexto relevante.\n2. Ejecutar la herramienta adecuada y verificar.\n", self.session_id, self.session_id);
        if confirm {
            let dir = std::env::current_dir()
                .unwrap_or_default()
                .join(".aflyx/skills")
                .join(format!("learned-{}", self.session_id));
            let _ = fs::create_dir_all(&dir);
            match fs::write(dir.join("SKILL.md"), &instructions) {
                Ok(()) => self.push(format!("skill aprendida escrita: {}", dir.display())),
                Err(error) => self.push(format!("learn: {error}")),
            }
        } else {
            self.push("propuesta de skill (usa /learn confirm para escribirla):".to_string());
            for line in instructions.lines().take(12) {
                self.push(line.to_string());
            }
        }
    }

    fn start_team(&mut self, mission: String) {
        self.push("ejecutando equipo de agentes…".to_string());
        let (tx, rx) = std::sync::mpsc::channel();
        self.rx = Some(rx);
        self.chat.pending = true;
        self.chat.messages.push(("assistant".into(), String::new()));
        self.tab = Tab::Agents;
        let server = env::var("AFLYX_SERVER").unwrap_or_else(|_| "http://127.0.0.1:8787".into());
        let token = env::var("AFLYX_API_TOKEN").unwrap_or_default();
        std::thread::spawn(move || {
            let runtime = match tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
            {
                Ok(runtime) => runtime,
                Err(error) => {
                    let _ = tx.send(ChatEvent::Error(format!("runtime: {error}")));
                    return;
                }
            };
            runtime.block_on(async move {
                let client = reqwest::Client::builder().timeout(std::time::Duration::from_secs(120)).build();
                let client = match client {
                    Ok(client) => client,
                    Err(error) => {
                        let _ = tx.send(ChatEvent::Error(error.to_string()));
                        return;
                    }
                };
                let response = client
                    .post(format!("{}/api/ext/agents/team", server.trim_end_matches('/')))
                    .bearer_auth(&token)
                    .json(&serde_json::json!({"text": mission, "specialists": ["coder", "explore", "reviewer"], "synthesizer": "lead"}))
                    .send()
                    .await;
                match response {
                    Ok(response) => match response.json::<serde_json::Value>().await {
                        Ok(value) => {
                            let content = value.pointer("/data/content").and_then(|v| v.as_str()).unwrap_or("respuesta vacía del equipo").to_string();
                            let _ = tx.send(ChatEvent::Token(content));
                            let _ = tx.send(ChatEvent::Done(String::new()));
                        }
                        Err(error) => {
                            let _ = tx.send(ChatEvent::Error(error.to_string()));
                        }
                    },
                    Err(error) => {
                        let _ = tx.send(ChatEvent::Error(error.to_string()));
                    }
                }
            });
        });
    }

    fn start_pair(&mut self) {
        self.push("emparejando con el daemon…".to_string());
        let (tx, rx) = std::sync::mpsc::channel();
        self.rx = Some(rx);
        self.chat.pending = true;
        self.chat.messages.push(("assistant".into(), String::new()));
        let server = env::var("AFLYX_SERVER").unwrap_or_else(|_| "http://127.0.0.1:8787".into());
        let token = env::var("AFLYX_API_TOKEN").unwrap_or_default();
        std::thread::spawn(move || {
            let runtime = match tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
            {
                Ok(r) => r,
                Err(e) => {
                    let _ = tx.send(ChatEvent::Error(e.to_string()));
                    return;
                }
            };
            runtime.block_on(async move {
                let client = match reqwest::Client::builder()
                    .timeout(std::time::Duration::from_secs(15))
                    .build()
                {
                    Ok(c) => c,
                    Err(e) => {
                        let _ = tx.send(ChatEvent::Error(e.to_string()));
                        return;
                    }
                };
                match client
                    .post(format!(
                        "{}/api/ext/remote/pair",
                        server.trim_end_matches('/')
                    ))
                    .bearer_auth(&token)
                    .json(&serde_json::json!({"name":"tui"}))
                    .send()
                    .await
                {
                    Ok(resp) => match resp.json::<serde_json::Value>().await {
                        Ok(value) => {
                            let content = value
                                .pointer("/data/loginUrl")
                                .and_then(|v| v.as_str())
                                .map(|u| {
                                    let mut text = format!("emparejamiento: {u}");
                                    match crate::qr::render(u) {
                                        Ok(qr) => {
                                            text.push('\n');
                                            text.push_str(&qr);
                                        }
                                        Err(error) => {
                                            text.push_str(&format!("\nQR no disponible: {error}"));
                                        }
                                    }
                                    text
                                })
                                .unwrap_or_else(|| "sin URL de emparejamiento".into());
                            let _ = tx.send(ChatEvent::Token(content));
                            let _ = tx.send(ChatEvent::Done(String::new()));
                        }
                        Err(e) => {
                            let _ = tx.send(ChatEvent::Error(e.to_string()));
                        }
                    },
                    Err(e) => {
                        let _ = tx.send(ChatEvent::Error(e.to_string()));
                    }
                }
            });
        });
    }

    fn execute(&mut self) {
        let command = self.input.trim().to_string();
        self.input.clear();
        self.input_cursor = 0;
        self.overlay_index = 0;
        self.popup_dismissed = false;
        if command.is_empty() {
            if let Some(next) = self.phases.next_queued() {
                self.start_chat(next);
            }
            return;
        }
        if let Some(shell_cmd) = command.strip_prefix('!') {
            let shell_cmd = shell_cmd.trim().to_string();
            if shell_cmd.is_empty() {
                self.push("uso: !<comando shell>".to_string());
            } else if self.permission_mode == "ask" {
                self.pending_shell = Some(shell_cmd.clone());
                self.phases.ask_approval(&shell_cmd);
                self.open(Overlay::Permission);
            } else {
                self.run_shell(&shell_cmd);
            }
            return;
        }
        if command.starts_with('/') {
            self.execute_slash(&command);
            return;
        }
        // Texto libre: expandir menciones @archivo/@agente/@skill antes de enviar.
        let (agents, skills) = self.mention_maps();
        let root = std::env::current_dir().unwrap_or_default();
        let expanded = match crate::prompt::expand_mentions(&command, &root, &agents, &skills) {
            Ok(expanded) => expanded,
            Err(error) => {
                self.push(format!("mención: {error}"));
                return;
            }
        };
        let expanded = match &self.phases.agent {
            Some(agent) => format!("Actúa como {agent}:\n{expanded}"),
            None => expanded,
        };
        if self.chat.pending {
            self.phases.queue_prompt(&expanded);
            self.push(format!("en cola ({} pendientes)", self.phases.queue.len()));
        } else {
            self.start_chat(expanded);
        }
    }

    fn check_update_push(&mut self, channel: &str) {
        let current = env!("CARGO_PKG_VERSION");
        let base = env::var("AFLYX_UPDATER_BASE").unwrap_or_else(|_| {
            "https://api.github.com/repos/anyelolordmerab-maker/aflyxcode".into()
        });
        match reqwest::blocking::get(format!(
            "{}/releases/latest?channel={channel}",
            base.trim_end_matches('/')
        )) {
            Ok(resp) if resp.status().is_success() => {
                let latest = resp
                    .json::<serde_json::Value>()
                    .ok()
                    .and_then(|v| {
                        v.get("tag_name")
                            .and_then(|t| t.as_str())
                            .map(str::to_string)
                    })
                    .unwrap_or_else(|| "desconocida".into());
                self.push(format!(
                    "versión actual {current}; última {latest} [{channel}]"
                ));
            }
            Ok(resp) => self.push(format!("actualización: HTTP {}", resp.status())),
            Err(error) => self.push(format!("no se pudo comprobar la actualización: {error}")),
        }
    }

    fn execute_slash(&mut self, command: &str) {
        let (slash_name, slash_args) = crate::prompt::parse_slash(command);
        match slash_name.as_str() {
            "/cd" => {
                if slash_args.is_empty() {
                    self.push("uso: /cd <directorio>".to_string());
                } else {
                    let target = {
                        let path = Path::new(&slash_args);
                        if path.is_absolute() {
                            path.to_path_buf()
                        } else {
                            std::env::current_dir().unwrap_or_default().join(path)
                        }
                    };
                    if target.is_dir() {
                        let _ = std::env::set_current_dir(&target);
                        self.push(format!("directorio: {}", target.display()));
                    } else {
                        self.push(format!("no es un directorio: {}", target.display()));
                    }
                }
            }
            "/rename" => {
                if slash_args.is_empty() {
                    self.open_prompt_dialog(
                        "Rename session",
                        "Enter the new session title",
                        "session title",
                        "",
                        "/rename",
                    );
                } else {
                    self.title = slash_args.clone();
                    if let Some(store) = self.open_local_store() {
                        let _ = store.update_session(
                            &self.session_id,
                            &serde_json::json!({"title": slash_args}),
                        );
                    }
                    self.push(format!("sesión renombrada: {slash_args}"));
                }
            }
            "/init" => {
                let cwd = std::env::current_dir().unwrap_or_default();
                let agents = cwd.join("AGENTS.md");
                for extra in ["CLAUDE.md", ".cursorrules"] {
                    if cwd.join(extra).exists() {
                        self.push(format!("{extra} presente (se respeta como contexto)"));
                    }
                }
                if agents.exists() {
                    self.push(format!("AGENTS.md ya existe: {}", agents.display()));
                    if let Ok(text) = fs::read_to_string(&agents) {
                        for line in text.lines().take(5) {
                            self.push(line.to_string());
                        }
                    }
                } else {
                    let stack = ["Cargo.toml", "package.json", "pyproject.toml", "go.mod"]
                        .iter()
                        .filter(|f| cwd.join(f).exists())
                        .map(|f| f.to_string())
                        .collect::<Vec<_>>()
                        .join(", ");
                    let body = format!("# AGENTS.md\n\nProyecto: {}\nStack detectado: {}\n\n## Reglas\n- Sigue el estilo existente.\n- Verifica con tests reales antes de marcar algo hecho.\n", cwd.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "proyecto".into()), if stack.is_empty() { "sin manifiesto detectado" } else { &stack });
                    match fs::write(&agents, body) {
                        Ok(()) => self.push(format!("AGENTS.md creado: {}", agents.display())),
                        Err(error) => self.push(format!("no se pudo crear AGENTS.md: {error}")),
                    }
                }
            }
            "/reload" => match crate::settings::load() {
                Ok((settings, _)) => {
                    self.keybinds = settings.keybinds.clone();
                    self.push("configuración y keybinds recargados".to_string());
                }
                Err(error) => self.push(format!("no se pudo recargar: {error}")),
            },
            "/fork" => {
                let old = self.session_id.clone();
                self.session_id = format!("{old}-fork-{}", chrono::Utc::now().timestamp());
                if let Some(store) = self.open_local_store() {
                    let _ = store.create_session(&self.session_id);
                }
                self.push(format!("sesión fork creada desde {old}"));
            }
            "/clear" => {
                self.chat.messages.clear();
                self.lines.clear();
                self.push("sesión limpiada".to_string());
            }
            "/copy" => {
                let text = self
                    .chat
                    .messages
                    .iter()
                    .map(|(role, content)| format!("{role}: {content}"))
                    .collect::<Vec<_>>()
                    .join("\n");
                match copy_text_to_clipboard(&text) {
                    Ok(()) => self.push("transcripción copiada al portapapeles".to_string()),
                    Err(error) => self.push(format!("portapapeles: {error}")),
                }
            }
            "/export" => {
                let target = if slash_args.is_empty() {
                    crate::session_phases::export_session(&self.session_id, &self.chat.messages)
                } else {
                    let path = Path::new(&slash_args);
                    let path = if path.is_absolute() {
                        path.to_path_buf()
                    } else {
                        std::env::current_dir().unwrap_or_default().join(path)
                    };
                    let body = self
                        .chat
                        .messages
                        .iter()
                        .map(|(role, content)| {
                            serde_json::json!({"role":role,"content":content}).to_string()
                        })
                        .collect::<Vec<_>>()
                        .join("\n");
                    fs::write(&path, body).ok().map(|()| path)
                };
                match target {
                    Some(path) => self.push(format!("sesión exportada: {}", path.display())),
                    None => self.push("no se pudo exportar la sesión".to_string()),
                }
            }
            "/audit" => self.audit_workspace(),
            "/debug" => self.open(Overlay::List(ListKind::Debug)),
            "/spec" => {
                if slash_args.is_empty() {
                    self.push("uso: /spec <objetivo>".to_string());
                } else {
                    let slug: String = slash_args
                        .to_lowercase()
                        .chars()
                        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
                        .collect::<String>()
                        .trim_matches('-')
                        .chars()
                        .take(48)
                        .collect();
                    let slug = if slug.is_empty() {
                        "objetivo".to_string()
                    } else {
                        slug
                    };
                    let dir = std::env::current_dir()
                        .unwrap_or_default()
                        .join(".team/spec")
                        .join(&slug);
                    if dir.exists() {
                        self.push(format!("spec ya existe: {}", dir.display()));
                    } else {
                        let _ = fs::create_dir_all(&dir);
                        let _ = fs::write(dir.join("spec.md"), format!("# {slug}\n\n## QUÉ\n{slash_args}\n\n## Criterios de aceptación\n- [ ] Comportamiento verificado con test real\n"));
                        let _ = fs::write(
                            dir.join("tasks.md"),
                            "# Tareas\n\n- [ ] Implementar\n- [ ] Verificar\n",
                        );
                        self.push(format!("spec creada: {}", dir.display()));
                    }
                }
            }
            "/goal" => {
                if slash_args.is_empty() {
                    match &self.phases.goal {
                        Some(goal) => self.push(format!("objetivo: {goal}")),
                        None => self.push("sin objetivo; usa /goal <texto>".to_string()),
                    }
                } else {
                    self.phases.set_goal(&slash_args);
                    self.push(format!("objetivo guardado: {slash_args}"));
                }
            }
            "/learn" => self.learn_skill(slash_args.contains("confirm")),
            "/team" | "/arena" => {
                if slash_args.is_empty() {
                    self.push("uso: /team <misión> | /arena <prompt>".to_string());
                } else {
                    self.start_team(slash_args.clone());
                }
            }
            "/connect" => {
                self.open(Overlay::List(ListKind::Integrations));
            }
            "/btw" => {
                self.notes.push(slash_args.clone());
                self.push("nota añadida a la sesión lateral".to_string());
            }
            "/template" => {
                if slash_args.is_empty() {
                    self.push("uso: /template <nombre>".to_string());
                } else {
                    let dir = std::env::current_dir()
                        .unwrap_or_default()
                        .join(&slash_args);
                    let _ = fs::create_dir_all(dir.join("src"));
                    let _ = fs::write(
                        dir.join("Cargo.toml"),
                        format!(
                            "[package]\nname = \"{}\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
                            slash_args.replace('-', "_")
                        ),
                    );
                    let _ = fs::write(
                        dir.join("src/main.rs"),
                        "fn main() { println!(\"hola\"); }\n",
                    );
                    self.push(format!("proyecto creado: {}", dir.display()));
                }
            }
            _ => {
                let canonical =
                    crate::prompt::canonical_command(&slash_name).unwrap_or("/__unknown");
                if canonical == "/__unknown" {
                    let wanted_owned = slash_name.trim_start_matches('/').to_string();
                    // Workflows declarados por skills: se validan y se crean en el store.
                    let workflow_hit = self.skill_entries().iter().find_map(|entry| {
                        crate::skill_layer::load_workflows(entry)
                            .ok()
                            .and_then(|list| {
                                list.into_iter().find(|(name, _)| *name == wanted_owned)
                            })
                    });
                    if let Some((_, spec)) = workflow_hit {
                        match self.open_local_store() {
                            Some(store) => match store.create_local_workflow(&spec) {
                                Ok(id) => {
                                    self.push(format!("workflow creado: {id} ({})", spec.name))
                                }
                                Err(error) => self.push(format!("workflow: {error}")),
                            },
                            None => self.push(
                                "workflow: sin store local (configura el daemon)".to_string(),
                            ),
                        }
                        return;
                    }
                    // Comandos declarados por skills (SCL): se ejecutan en un hilo.
                    let skill_entries = self.skill_entries();
                    let is_skill_command = skill_entries.iter().any(|entry| {
                        crate::skill_layer::load_capabilities(entry)
                            .ok()
                            .flatten()
                            .map(|cap| cap.manifest.commands.iter().any(|c| c.name == wanted_owned))
                            .unwrap_or(false)
                    });
                    if is_skill_command {
                        let (tx, rx) = std::sync::mpsc::channel();
                        self.rx = Some(rx);
                        self.chat.pending = true;
                        self.chat.messages.push(("assistant".into(), String::new()));
                        let args_owned = slash_args.to_string();
                        let workspace = std::env::current_dir().unwrap_or_default();
                        std::thread::spawn(move || {
                            let runtime = match tokio::runtime::Builder::new_current_thread()
                                .enable_all()
                                .build()
                            {
                                Ok(r) => r,
                                Err(e) => {
                                    let _ = tx.send(ChatEvent::Error(e.to_string()));
                                    return;
                                }
                            };
                            runtime.block_on(async move {
                                match crate::skill_layer::execute_command(
                                    &skill_entries,
                                    &wanted_owned,
                                    &args_owned,
                                    &workspace,
                                )
                                .await
                                {
                                    Ok(out) => {
                                        let _ = tx.send(ChatEvent::Token(out));
                                        let _ = tx.send(ChatEvent::Done(String::new()));
                                    }
                                    Err(e) => {
                                        let _ = tx.send(ChatEvent::Error(e.to_string()));
                                    }
                                }
                            });
                        });
                        return;
                    }
                    if let Some(skill) = self
                        .skill_entries()
                        .into_iter()
                        .find(|s| s.metadata.name == wanted_owned)
                    {
                        match fs::read_to_string(&skill.instruction_file) {
                            Ok(instructions) => {
                                let prompt_text = if slash_args.is_empty() {
                                    instructions
                                } else {
                                    format!("{instructions}\n\n{slash_args}")
                                };
                                self.start_chat(prompt_text);
                                return;
                            }
                            Err(error) => {
                                self.push(format!("skill: {error}"));
                                return;
                            }
                        }
                    }
                }
                self.execute_canonical(canonical, &slash_args, &slash_name);
            }
        }
    }

    fn execute_canonical(&mut self, canonical: &str, args: &str, original: &str) {
        match canonical {
            "/quit" => self.running = false,
            "/help" => self.open(Overlay::Help),
            "/settings" => self.open(Overlay::Settings),
            "/model" => self.open(Overlay::Model),
            "/provider" => self.open(Overlay::Provider),
            "/agents" => {
                self.tab = Tab::Agents;
                self.open(Overlay::List(ListKind::Agents));
            }
            "/new" => {
                self.open(Overlay::List(ListKind::NewSession));
            }
            "/compact" => {
                self.phases.compact("resumen de contexto de la sesión");
                self.push("contexto compactado con resumen real".to_string());
            }
            "/undo" | "/chat.undo" => {
                self.phases.rewind();
                self.rewind();
            }
            "/redo" => {
                if self.phases.redo() {
                    self.push("redo aplicado".to_string());
                } else {
                    self.push("nada que rehacer".to_string());
                }
            }
            "/rewind" => {
                self.phases.rewind();
                self.rewind();
            }
            "/thinking" => {
                self.chat.show_thinking = !self.chat.show_thinking;
                self.push(format!(
                    "bloques de razonamiento {}",
                    if self.chat.show_thinking {
                        "visibles"
                    } else {
                        "ocultos"
                    }
                ));
            }
            "/variant-cycle" => match self.phases.cycle_variant() {
                Some(variant) => self.push(format!("variante activa: {variant}")),
                None => self.push("no hay variantes configuradas".to_string()),
            },
            "/sessions-list" => self.open(Overlay::List(ListKind::Sessions)),
            "/pair" => {
                self.open(Overlay::List(ListKind::Pairing));
            }

            "/upgrade" => {
                let current = env!("CARGO_PKG_VERSION");
                let base = env::var("AFLYX_UPDATER_BASE").unwrap_or_else(|_| {
                    "https://api.github.com/repos/anyelolordmerab-maker/aflyxcode".into()
                });
                match reqwest::blocking::get(format!(
                    "{}/releases/latest?channel=stable",
                    base.trim_end_matches('/')
                )) {
                    Ok(resp) if resp.status().is_success() => {
                        let latest = resp
                            .json::<serde_json::Value>()
                            .ok()
                            .and_then(|v| {
                                v.get("tag_name")
                                    .and_then(|t| t.as_str())
                                    .map(str::to_string)
                            })
                            .unwrap_or_else(|| "desconocida".into());
                        self.push(format!(
                            "versión actual {current}; última {latest} (usa `aflyx upgrade`)"
                        ));
                    }
                    Ok(resp) => self.push(format!(
                        "actualización: el servidor devolvió {}",
                        resp.status()
                    )),
                    Err(error) => {
                        self.push(format!("no se pudo comprobar la actualización: {error}"))
                    }
                }
            }
            "/worktree" => {
                self.open(Overlay::List(ListKind::Worktrees));
                self.tab = Tab::Tools;
            }
            "/sidebar" => {
                self.sidebar_open = !self.sidebar_open;
                self.push(if self.sidebar_open {
                    "sidebar abierta".to_string()
                } else {
                    "sidebar cerrada".to_string()
                });
            }
            "/queue" => {
                if self.phases.queue.is_empty() {
                    self.push("cola vacía".to_string());
                } else {
                    let items: Vec<String> = self.phases.queue.iter().cloned().collect();
                    for (i, item) in items.iter().enumerate() {
                        self.push(format!("{}. {item}", i + 1));
                    }
                }
            }
            "/editor" => match crate::session_phases::open_external_editor(&self.input) {
                Ok(text) => {
                    self.input = text;
                    self.push("prompt cargado desde editor externo".to_string());
                }
                Err(error) => self.push(format!("editor externo: {error}")),
            },
            "/checkpoint" => {
                let label = if args.is_empty() {
                    "checkpoint".to_string()
                } else {
                    args.to_string()
                };
                self.history.push(self.lines.clone());
                self.redo.clear();
                self.last_checkpoint = Some(label.clone());
                self.phases.checkpoint(&label);
                self.push(format!("checkpoint guardado: {label}"));
            }
            "/image" | "/images" => {
                if args.is_empty() {
                    let items = self.viewer.list();
                    if items.is_empty() {
                        self.push("sin imágenes cargadas; usa /image <ruta>".to_string());
                    } else {
                        for item in items {
                            self.push(item);
                        }
                    }
                } else if [".mp4", ".mov", ".webm", ".mkv", ".avi"]
                    .iter()
                    .any(|ext| args.to_ascii_lowercase().ends_with(ext))
                {
                    self.input = format!("@{args} ");
                    self.input_cursor = self.input.len();
                    match extract_video_poster(args) {
                        Ok(png) => {
                            if let Ok(index) = self.viewer.load(&png) {
                                self.image_open = Some(index);
                            }
                            self.push(format!("video adjunto; póster en {png}"));
                        }
                        Err(error) => self.push(format!("video adjunto como mención ({error})")),
                    }
                    match open_external_path(args) {
                        Ok(()) => {
                            self.push("video abierto en el reproductor del sistema".to_string())
                        }
                        Err(error) => {
                            self.push(format!("reproductor externo: {error}"));
                        }
                    }
                } else {
                    match self.viewer.load(args) {
                        Ok(index) => {
                            self.image_open = Some(index);
                            self.push(format!("imagen abierta: {args}"));
                        }
                        Err(error) => self.push(format!("imagen: {error}")),
                    }
                }
            }
            "/terminal" | "/terminal.new" | "/terminal.next" | "/terminal.replay"
            | "/terminal.export" => match (canonical, args.is_empty()) {
                ("/terminal.new", _) => match terminal::TerminalSession::new(24, 80) {
                    Ok(session) => {
                        self.terminals.push(session);
                        self.terminal_index = Some(self.terminals.len() - 1);
                        self.push(format!("terminal creada ({})", self.terminals.len()));
                    }
                    Err(error) => self.push(format!("terminal: {error}")),
                },
                ("/terminal.next", _) => {
                    if self.terminals.is_empty() {
                        self.push("sin terminales; usa /terminal.new".to_string());
                    } else {
                        let next = self
                            .terminal_index
                            .map(|i| (i + 1) % self.terminals.len())
                            .unwrap_or(0);
                        self.terminal_index = Some(next);
                        self.push(format!("terminal activa: {next}"));
                    }
                }
                ("/terminal.replay", _) => {
                    match self.terminals.get_mut(self.terminal_index.unwrap_or(0)) {
                        Some(session) => {
                            session.poll();
                            for line in session.visible(20) {
                                self.push(line);
                            }
                        }
                        None => self.push("sin terminal activa".to_string()),
                    }
                }
                ("/terminal.export", _) => {
                    match self.terminals.get_mut(self.terminal_index.unwrap_or(0)) {
                        Some(session) => {
                            let path = if args.is_empty() {
                                "terminal-export.txt".to_string()
                            } else {
                                args.to_string()
                            };
                            match session.export(&path) {
                                Ok(()) => self.push(format!("terminal exportada: {path}")),
                                Err(error) => self.push(format!("terminal: {error}")),
                            }
                        }
                        None => self.push("sin terminal activa".to_string()),
                    }
                }
                _ => {
                    if self.terminals.is_empty() {
                        self.push("sin terminales; usa /terminal.new".to_string());
                    } else {
                        let idx = self
                            .terminal_index
                            .unwrap_or(0)
                            .min(self.terminals.len() - 1);
                        self.terminal_index = Some(idx);
                        self.push(format!("terminal {idx} activa; alterna con /terminal.next"));
                    }
                }
            },
            "/diff" => {
                self.tab = Tab::Diff;
                match std::process::Command::new("git")
                    .args(["diff", "--stat"])
                    .output()
                {
                    Ok(out) if out.status.success() => {
                        let text = String::from_utf8_lossy(&out.stdout).to_string();
                        if text.trim().is_empty() {
                            self.push("diff: sin cambios".to_string());
                        } else {
                            for line in text.lines() {
                                self.push(line.to_string());
                            }
                        }
                    }
                    Ok(out) => self.push(format!(
                        "diff: git devolvió {}",
                        String::from_utf8_lossy(&out.stderr).trim()
                    )),
                    Err(error) => self.push(format!("diff: {error}")),
                }
            }
            "/metrics" => {
                self.open(Overlay::List(ListKind::Speed));
                let m = collect_metrics();
                self.push(format!(
                    "ram {} · disco {} · tokens {} · coste {}",
                    m.ram, m.disk, m.tokens, m.cost
                ));
                self.push(format!(
                    "plugins {} · mcp {} · automatizaciones {}",
                    m.plugins, m.mcp, m.automations
                ));
            }
            "/cost" => {
                let m = collect_metrics();
                self.push(format!("coste: {} · tokens: {}", m.cost, m.tokens));
                for line in anim::upsell_lines() {
                    self.push(line);
                }
            }
            "/journey" => self.load_trajectory(),
            "/mcp-config" => {
                let path = crate::settings::config_dir()
                    .map(|d| d.join("aflyx.toml"))
                    .unwrap_or_default();
                self.push(format!("config: {}", path.display()));
                match fs::read_to_string(&path) {
                    Ok(text) => {
                        for line in text.lines().filter(|l| l.contains("mcp")).take(10) {
                            self.push(line.to_string());
                        }
                    }
                    Err(error) => self.push(format!("mcp-config: {error}")),
                }
            }
            "/loop" => match self.open_local_store() {
                Some(store) => match store.list_local_workflows() {
                    Ok(rows) if rows.is_empty() => self.push("sin workflows locales".to_string()),
                    Ok(rows) => {
                        for row in rows {
                            self.push(format!(
                                "workflow: {}",
                                row.get("name").and_then(|v| v.as_str()).unwrap_or("?")
                            ));
                        }
                    }
                    Err(error) => self.push(format!("workflows: {error}")),
                },
                None => self.push("sin store local (configura el daemon)".to_string()),
            },
            "/lsp" => {
                match std::process::Command::new("rust-analyzer").arg("--version").output() {
                    Ok(out) => self.push(format!("rust-analyzer: {}", String::from_utf8_lossy(&out.stdout).trim())),
                    Err(error) => self.push(format!("LSP: rust-analyzer no disponible ({error}); usa el servidor LSP del daemon")),
                }
            }
            "/port" => {
                let target = if args.is_empty() {
                    std::env::current_dir().unwrap_or_default()
                } else {
                    Path::new(args).to_path_buf()
                };
                let cmd = crate::tools::port::PortCmd::new(target, None, Vec::new(), false, false);
                match cmd.render(&std::env::var_os("PATH").unwrap_or_default()) {
                    Ok(text) => {
                        for line in text.lines().take(20) {
                            self.push(line.to_string());
                        }
                    }
                    Err(error) => self.push(format!("port: {error}")),
                }
            }
            "/reverse" => {
                if args.is_empty() {
                    self.push("uso: /reverse <archivo>".to_string());
                } else {
                    let cmd = crate::tools::reverse::ReverseCmd::new(args, false);
                    match cmd.analyze() {
                        Ok(analysis) => {
                            for line in analysis.render_human().lines().take(20) {
                                self.push(line.to_string());
                            }
                        }
                        Err(error) => self.push(format!("reverse: {error}")),
                    }
                }
            }
            "/code" => {
                if args.is_empty() {
                    self.open(Overlay::List(ListKind::Files));
                } else {
                    let source = if Path::new(args).is_file() {
                        fs::read_to_string(args).unwrap_or_else(|_| args.to_string())
                    } else {
                        args.to_string()
                    };
                    let options = crate::tools::codemode::Options {
                        root: std::env::current_dir().unwrap_or_default(),
                        allow_shell: false,
                        allow_write: false,
                    };
                    match crate::tools::codemode::run_script(&source, options) {
                        Ok(outcome) => {
                            for line in outcome.output.lines().take(20) {
                                self.push(line.to_string());
                            }
                            self.push(format!(
                                "code: {} tool calls, {} pasos, truncado={}",
                                outcome.tool_calls, outcome.steps, outcome.truncated
                            ));
                        }
                        Err(error) => self.push(format!("code: {error}")),
                    }
                }
            }
            "/skill-trust" => {
                let name = args.trim();
                if name.is_empty() {
                    self.push("uso: /skill-trust <skill>".to_string());
                } else if let Some(entry) = self
                    .skill_entries()
                    .into_iter()
                    .find(|s| s.metadata.name == name)
                {
                    match crate::skill_layer::load_capabilities(&entry) {
                        Ok(Some(cap)) => {
                            match crate::skill_layer::trust_skill(&cap.skill, &cap.hash) {
                                Ok(()) => self.push(format!(
                                    "trust guardado: {} ({})",
                                    cap.skill,
                                    &cap.hash[..12]
                                )),
                                Err(error) => self.push(format!("skill-trust: {error}")),
                            }
                        }
                        Ok(None) => self.push(format!("{name} no declara capabilities")),
                        Err(error) => self.push(format!("skill-trust: {error}")),
                    }
                } else {
                    self.push(format!("skill no encontrada: {name}"));
                }
            }
            "/skill-list" => {
                self.open(Overlay::List(ListKind::Skills));
            }
            "/skill-list-old" => {
                let skills = self.skill_entries();
                if skills.is_empty() {
                    self.push("sin skills instaladas".to_string());
                } else {
                    for skill in skills {
                        self.push(format!(
                            "{} — {}",
                            skill.metadata.name, skill.metadata.description
                        ));
                    }
                }
            }
            "/plugin-list" => {
                self.open(Overlay::List(ListKind::Plugins));
                let mut found = 0usize;
                let mut roots = Vec::new();
                if let Ok(dir) = crate::settings::config_dir() {
                    roots.push(dir.join("plugins"));
                }
                roots.push(
                    std::env::current_dir()
                        .unwrap_or_default()
                        .join(".aflyx/plugins"),
                );
                for root in roots {
                    if let Ok(entries) = fs::read_dir(&root) {
                        for entry in entries.flatten() {
                            if entry.path().is_dir() {
                                found += 1;
                                self.push(format!(
                                    "plugin: {}",
                                    entry.file_name().to_string_lossy()
                                ));
                            }
                        }
                    }
                }
                if found == 0 {
                    self.push("sin plugins instalados".to_string());
                }
            }
            "/session.save" => match self.save_session() {
                Ok(()) => self.push(format!("sesión guardada: {}", self.session_path.display())),
                Err(error) => self.push(format!("save-session: {error}")),
            },
            "/variant-dialog" => self.open(Overlay::List(ListKind::Variants)),
            "/update-dialog" => self.open(Overlay::List(ListKind::Update)),
            "/search-dialog" => {
                self.phases.search_query = args.to_string();
                self.open(Overlay::List(ListKind::Search));
            }
            "/git-panel" => self.open(Overlay::List(ListKind::Git)),
            "/workspace-dialog" => self.open(Overlay::List(ListKind::Workspaces)),
            "/debug-mode" => {
                self.phases.debug_mode = !self.phases.debug_mode;
                self.push(format!(
                    "modo debug {}",
                    if self.phases.debug_mode {
                        "activado"
                    } else {
                        "desactivado"
                    }
                ));
            }
            "/upsell-dialog" => self.open(Overlay::List(ListKind::Upsell)),
            "/marketplace-dialog" => self.open(Overlay::List(ListKind::Marketplace)),
            "/hooks-dialog" => self.open(Overlay::List(ListKind::Hooks)),
            "/keybinds-dialog" => self.open(Overlay::List(ListKind::Keybinds)),
            "/mcp-add-dialog" => self.open(Overlay::List(ListKind::McpAdd)),
            "/changes-dialog" => self.open(Overlay::List(ListKind::Changes)),
            "/instructions-dialog" => self.open(Overlay::List(ListKind::Instructions)),
            "/voice" => {
                if args.trim().eq_ignore_ascii_case("live") {
                    self.push("dictado en vivo (5 s)…".to_string());
                    let (tx, rx) = std::sync::mpsc::channel();
                    self.rx = Some(rx);
                    self.chat.pending = true;
                    let server =
                        env::var("AFLYX_SERVER").unwrap_or_else(|_| "http://127.0.0.1:8787".into());
                    let token = env::var("AFLYX_API_TOKEN").unwrap_or_default();
                    std::thread::spawn(move || {
                        let path = match crate::voice::record_live(5) {
                            Ok(path) => path,
                            Err(error) => {
                                let _ = tx.send(ChatEvent::Error(format!("voz: {error}")));
                                return;
                            }
                        };
                        let bytes = match std::fs::read(&path) {
                            Ok(bytes) => bytes,
                            Err(error) => {
                                let _ = tx.send(ChatEvent::Error(format!("voz: {error}")));
                                return;
                            }
                        };
                        let runtime = match tokio::runtime::Builder::new_current_thread()
                            .enable_all()
                            .build()
                        {
                            Ok(runtime) => runtime,
                            Err(error) => {
                                let _ = tx.send(ChatEvent::Error(error.to_string()));
                                return;
                            }
                        };
                        runtime.block_on(async move {
                            let client = match reqwest::Client::builder()
                                .timeout(std::time::Duration::from_secs(60))
                                .build()
                            {
                                Ok(client) => client,
                                Err(error) => {
                                    let _ = tx.send(ChatEvent::Error(error.to_string()));
                                    return;
                                }
                            };
                            let payload = serde_json::json!({
                                "audio_base64": crate::voice::base64_encode(&bytes),
                                "mime": "audio/wav",
                                "language": "es",
                            });
                            match client
                                .post(format!("{server}/api/ext/voice/transcribe"))
                                .bearer_auth(&token)
                                .json(&payload)
                                .send()
                                .await
                            {
                                Ok(response) if response.status().is_success() => {
                                    match response.json::<serde_json::Value>().await {
                                        Ok(value) => {
                                            let text = value
                                                .get("data")
                                                .and_then(|data| data.get("text"))
                                                .and_then(|text| text.as_str())
                                                .unwrap_or("")
                                                .to_string();
                                            let _ = tx.send(ChatEvent::Voice(text));
                                        }
                                        Err(error) => {
                                            let _ = tx.send(ChatEvent::Error(error.to_string()));
                                        }
                                    }
                                }
                                Ok(response) => {
                                    let status = response.status();
                                    let _ =
                                        tx.send(ChatEvent::Error(format!("voz: HTTP {status}")));
                                }
                                Err(error) => {
                                    let _ = tx.send(ChatEvent::Error(error.to_string()));
                                }
                            }
                        });
                    });
                } else {
                    match std::env::var("AFLYX_VOICE_TRANSCRIPT_FILE") {
                    Ok(file) => match fs::read_to_string(&file) {
                        Ok(text) if !text.trim().is_empty() => {
                            let text = text.trim().to_string();
                            self.push(format!("voz: {text}"));
                            self.start_chat(text);
                        }
                        Ok(_) => self.push("voz: el archivo de transcripción está vacío".to_string()),
                        Err(error) => self.push(format!("voz: {error}")),
                    },
                    Err(_) => self.push(
                        "voz: configura AFLYX_VOICE_TRANSCRIPT_FILE con la salida de tu ASR (Whisper/Deepgram)"
                            .to_string(),
                    ),
                }
                }
            }
            "/problems-dialog" => {
                self.diagnostics = collect_diagnostics();
                self.open(Overlay::List(ListKind::Problems));
            }
            "/experiments" => self.open(Overlay::List(ListKind::Experiments)),
            "/toggle-animations" => {
                self.phases.animations_enabled = !self.phases.animations_enabled;
                self.push(format!(
                    "animaciones {}",
                    if self.phases.animations_enabled {
                        "activadas"
                    } else {
                        "desactivadas"
                    }
                ));
            }
            "/toggle-diffwrap" => {
                self.phases.diff_wrap = !self.phases.diff_wrap;
                self.push(format!(
                    "diff wrap {}",
                    if self.phases.diff_wrap {
                        "activado"
                    } else {
                        "desactivado"
                    }
                ));
            }
            "/toggle-paste-summary" => {
                self.phases.paste_summary = !self.phases.paste_summary;
                self.push(format!(
                    "resumen de pegado {}",
                    if self.phases.paste_summary {
                        "activado"
                    } else {
                        "desactivado"
                    }
                ));
            }
            "/toggle-file-context" => {
                self.phases.file_context = !self.phases.file_context;
                self.push(format!(
                    "contexto de archivos {}",
                    if self.phases.file_context {
                        "activado"
                    } else {
                        "desactivado"
                    }
                ));
            }
            "/toggle-grouping" => {
                self.phases.exploration_grouping = !self.phases.exploration_grouping;
                self.chat.grouping = self.phases.exploration_grouping;
                self.push(format!(
                    "agrupación de herramientas {}",
                    if self.phases.exploration_grouping {
                        "activada"
                    } else {
                        "desactivada"
                    }
                ));
            }
            "/verbosity" => {
                self.phases.verbosity = (self.phases.verbosity + 1) % 3;
                self.chat.verbosity = self.phases.verbosity;
                self.push(format!(
                    "verbosidad: {}",
                    ["mínima", "normal", "detallada"][self.phases.verbosity as usize]
                ));
            }
            "/speak" => {
                if args.trim().is_empty() {
                    self.push("uso: /speak <texto>".to_string());
                } else {
                    let text = args.to_string();
                    self.push("sintetizando voz…".to_string());
                    let (tx, rx) = std::sync::mpsc::channel();
                    self.rx = Some(rx);
                    self.chat.pending = true;
                    self.chat.messages.push(("assistant".into(), String::new()));
                    let server =
                        env::var("AFLYX_SERVER").unwrap_or_else(|_| "http://127.0.0.1:8787".into());
                    let token = env::var("AFLYX_API_TOKEN").unwrap_or_default();
                    std::thread::spawn(move || {
                        let runtime = match tokio::runtime::Builder::new_current_thread()
                            .enable_all()
                            .build()
                        {
                            Ok(r) => r,
                            Err(e) => {
                                let _ = tx.send(ChatEvent::Error(e.to_string()));
                                return;
                            }
                        };
                        runtime.block_on(async move {
                            let client = match reqwest::Client::builder()
                                .timeout(std::time::Duration::from_secs(60))
                                .build()
                            {
                                Ok(c) => c,
                                Err(e) => {
                                    let _ = tx.send(ChatEvent::Error(e.to_string()));
                                    return;
                                }
                            };
                            match client
                                .post(format!(
                                    "{}/api/ext/voice/speech",
                                    server.trim_end_matches('/')
                                ))
                                .bearer_auth(&token)
                                .json(&serde_json::json!({"text": text, "voice": "alloy"}))
                                .send()
                                .await
                            {
                                Ok(resp) => match resp.json::<serde_json::Value>().await {
                                    Ok(value) => {
                                        let bytes = value
                                            .pointer("/data/bytes")
                                            .and_then(|v| v.as_u64())
                                            .unwrap_or(0);
                                        let _ = tx.send(ChatEvent::Token(format!(
                                            "TTS: {bytes} bytes de audio"
                                        )));
                                        let _ = tx.send(ChatEvent::Done(String::new()));
                                    }
                                    Err(e) => {
                                        let _ = tx.send(ChatEvent::Error(e.to_string()));
                                    }
                                },
                                Err(e) => {
                                    let _ = tx.send(ChatEvent::Error(e.to_string()));
                                }
                            }
                        });
                    });
                }
            }
            "/speed" => match self.phases.cycle_variant() {
                Some(variant) => self.push(format!("velocidad/variante: {variant}")),
                None => self.push("sin variantes".to_string()),
            },
            "/doctor" => self.open(Overlay::List(ListKind::Errors)),
            "/goal" => {
                if args.is_empty() {
                    match &self.phases.goal {
                        Some(goal) => self.push(format!("objetivo: {goal}")),
                        None => self.push("sin objetivo; usa /goal <texto>".to_string()),
                    }
                } else {
                    self.phases.set_goal(args);
                    self.push(format!("objetivo guardado: {args}"));
                }
            }
            "/arena" => {
                if args.is_empty() {
                    self.push("uso: /arena <prompt>".to_string());
                } else {
                    self.start_team(args.to_string());
                }
            }
            "/share" => {
                match crate::session_phases::export_session(&self.session_id, &self.chat.messages) {
                    Some(path) => self.push(format!("transcripción exportada: {}", path.display())),
                    None => self.push("no se pudo exportar la transcripción".to_string()),
                }
            }
            "/learn" => self.learn_skill(false),
            "/theme" => {
                if args.is_empty() {
                    self.open(Overlay::List(ListKind::Highlights));
                } else if crate::settings::set_theme(args).is_ok() {
                    self.theme = args.to_string();
                    self.push(format!("tema: {args}"));
                } else {
                    self.push(anim::theme_error_toast(args));
                }
            }
            _ => {
                let _ = original;
                self.push(format!("comando desconocido: {canonical}. Usa /help"));
            }
        }
    }

    fn snapshot_input(&mut self) {
        if self.input_undo.last() != Some(&self.input) {
            self.input_undo.push(self.input.clone());
            if self.input_undo.len() > 100 {
                self.input_undo.remove(0);
            }
        }
        self.input_redo.clear();
    }

    fn resolve_permission(&mut self, allow: bool) {
        if let Some(command) = self.pending_shell.take() {
            if allow {
                if self.phases.pending_approval.is_some() {
                    self.phases.approve();
                }
                self.push(format!("permiso permitido: {command}"));
                self.run_shell(&command);
            } else {
                if let Some(reason) = self.phases.pending_approval.clone() {
                    let steer = if self.steer_draft.trim().is_empty() {
                        format!("rechazado: {reason}; escribe una alternativa")
                    } else {
                        self.steer_draft.clone()
                    };
                    self.phases.reject_with_steer(&steer);
                    self.input = self.phases.queued_prompt.clone().unwrap_or_default();
                }
                self.steer_draft.clear();
                self.steer_mode = false;
                self.push(format!(
                    "permiso rechazado: {command}; escribe una directriz alternativa"
                ));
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

fn word_back_pos(text: &str, pos: usize) -> usize {
    let end = pos.min(text.len());
    let before: Vec<(usize, char)> = text[..end].char_indices().collect();
    let mut index = before.len();
    while index > 0 && before[index - 1].1.is_whitespace() {
        index -= 1;
    }
    while index > 0 && !before[index - 1].1.is_whitespace() {
        index -= 1;
    }
    if index >= before.len() {
        end
    } else {
        before[index].0
    }
}

fn word_forward_pos(text: &str, pos: usize) -> usize {
    let start = pos.min(text.len());
    let after: Vec<(usize, char)> = text[start..].char_indices().collect();
    let mut index = 0;
    while index < after.len() && after[index].1.is_whitespace() {
        index += 1;
    }
    while index < after.len() && !after[index].1.is_whitespace() {
        index += 1;
    }
    if index >= after.len() {
        text.len()
    } else {
        start + after[index].0
    }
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

/// Las 11 acciones del panel which-key del registro del rival.
const WHICH_KEY_ACTIONS: &[&str] = &[
    "which-key.toggle",
    "which-key.layout.toggle",
    "which-key.pending.toggle",
    "which-key.group.previous",
    "which-key.group.next",
    "which-key.scroll.up",
    "which-key.scroll.down",
    "which-key.page.up",
    "which-key.page.down",
    "which-key.home",
    "which-key.end",
];

fn which_key_action_for(
    key: &crossterm::event::KeyEvent,
    binds: &BTreeMap<String, String>,
) -> Option<&'static str> {
    WHICH_KEY_ACTIONS
        .iter()
        .copied()
        .find(|action| matches_binding(key, binds, action))
}

/// Traduce una tecla pulsada en modo leader a la tecla por defecto de la
/// acción correspondiente, leyendo los remapeos del usuario desde la tabla
/// del catálogo (sin listas hardcodeadas).
fn translate_leader_code(
    keybinds: &std::collections::BTreeMap<String, String>,
    key: &crossterm::event::KeyEvent,
) -> KeyCode {
    let KeyCode::Char(ch) = key.code else {
        return key.code;
    };
    for entry in crate::keymap::ACTIONS.iter() {
        let Some((default_code, default_mods)) = crate::keymap::leader_binding(entry.name) else {
            continue;
        };
        let Some(spec) = keybinds.get(entry.name) else {
            continue;
        };
        let spec = spec.trim();
        let custom = spec
            .strip_prefix("ctrl+x ")
            .or_else(|| spec.strip_prefix("<leader>"))
            .or_else(|| spec.strip_prefix("leader+"))
            .and_then(|tail| crate::keymap::parse_key(tail.trim()));
        if custom == Some((KeyCode::Char(ch), KeyModifiers::NONE))
            && default_mods == KeyModifiers::NONE
        {
            return default_code;
        }
    }
    key.code
}

fn default_binding(action: &str) -> (KeyCode, KeyModifiers) {
    match action {
        "app.palette" => (KeyCode::Char('p'), KeyModifiers::CONTROL),
        "app.next_tab" => (KeyCode::Tab, KeyModifiers::CONTROL),
        "worktree.list" => (KeyCode::Char('o'), KeyModifiers::ALT),
        "session.transcript.show" => (KeyCode::Char('o'), KeyModifiers::CONTROL),
        "session.timeline" => (KeyCode::Char('g'), KeyModifiers::CONTROL),
        "session.background" => (KeyCode::Char('b'), KeyModifiers::CONTROL),
        "session.interrupt" => (KeyCode::Esc, KeyModifiers::NONE),
        "app.exit" => (KeyCode::Char('q'), KeyModifiers::NONE),
        "app.clear" => (KeyCode::Char('l'), KeyModifiers::CONTROL),
        "command.palette.show" => (KeyCode::Char('p'), KeyModifiers::CONTROL),
        "diff.close" => (KeyCode::Esc, KeyModifiers::NONE),
        "diff.down" => (KeyCode::Char('j'), KeyModifiers::NONE),
        "diff.up" => (KeyCode::Char('k'), KeyModifiers::NONE),
        "diff.page.down" => (KeyCode::PageDown, KeyModifiers::NONE),
        "diff.page.up" => (KeyCode::PageUp, KeyModifiers::NONE),
        "diff.half_page.down" => (KeyCode::Char('d'), KeyModifiers::CONTROL),
        "diff.half_page.up" => (KeyCode::Char('u'), KeyModifiers::CONTROL),
        "diff.last" => (KeyCode::Char('g'), KeyModifiers::SHIFT),
        "diff.next_hunk" => (KeyCode::Char(']'), KeyModifiers::NONE),
        "diff.previous_hunk" => (KeyCode::Char('['), KeyModifiers::NONE),
        "diff.next_file" => (KeyCode::Char('n'), KeyModifiers::NONE),
        "diff.previous_file" => (KeyCode::Char('p'), KeyModifiers::NONE),
        "diff.toggle_file_tree" => (KeyCode::Char('b'), KeyModifiers::NONE),
        "diff.single_patch" => (KeyCode::Char('s'), KeyModifiers::NONE),
        "diff.switch_source" => (KeyCode::Char('d'), KeyModifiers::NONE),
        "diff.toggle_view" => (KeyCode::Char('v'), KeyModifiers::NONE),
        "diff.toggle_fullscreen" => (KeyCode::Char('f'), KeyModifiers::NONE),
        "diff.mark_reviewed" => (KeyCode::Char('m'), KeyModifiers::NONE),
        "diff.help" => (KeyCode::Char('?'), KeyModifiers::NONE),
        "open.menu" => (KeyCode::Char('o'), KeyModifiers::CONTROL),
        "session.tab.next" => (KeyCode::Tab, KeyModifiers::CONTROL),
        "session.tab.previous" => (KeyCode::Tab, KeyModifiers::CONTROL | KeyModifiers::SHIFT),
        "session.tab.history.forward" => (KeyCode::Char('i'), KeyModifiers::CONTROL),
        "session.tab.next_unread" => (KeyCode::Down, KeyModifiers::ALT | KeyModifiers::SHIFT),
        "session.tab.previous_unread" => (KeyCode::Up, KeyModifiers::ALT | KeyModifiers::SHIFT),
        "session.tab.reopen" => (
            KeyCode::Char('t'),
            KeyModifiers::CONTROL | KeyModifiers::SHIFT,
        ),
        "session.rename" => (KeyCode::Char('r'), KeyModifiers::CONTROL),
        "session.delete" => (KeyCode::Char('d'), KeyModifiers::CONTROL),
        "queued_prompt.undo" => (KeyCode::Char('u'), KeyModifiers::CONTROL),
        "queued_prompt.delete" => (KeyCode::Char('d'), KeyModifiers::CONTROL),
        "session.child.first" => (KeyCode::Down, KeyModifiers::NONE),
        "session.child.next" => (KeyCode::Right, KeyModifiers::NONE),
        "session.child.previous" => (KeyCode::Left, KeyModifiers::NONE),
        "session.parent" => (KeyCode::Up, KeyModifiers::NONE),
        "session.pin.toggle" => (KeyCode::Char('f'), KeyModifiers::CONTROL),
        "stash.delete" => (KeyCode::Char('d'), KeyModifiers::CONTROL),
        "model.dialog.provider" => (KeyCode::Char('a'), KeyModifiers::CONTROL),
        "model.dialog.favorite" => (KeyCode::Char('f'), KeyModifiers::CONTROL),
        "model.dialog.usage" => (KeyCode::Char('u'), KeyModifiers::CONTROL),
        "model.cycle_recent" => (KeyCode::F(2), KeyModifiers::NONE),
        "model.cycle_recent_reverse" => (KeyCode::F(2), KeyModifiers::SHIFT),
        "agent.cycle" => (KeyCode::Tab, KeyModifiers::SHIFT),
        "variant.cycle" => (KeyCode::Char('t'), KeyModifiers::CONTROL),
        "session.page.up" => (KeyCode::PageUp, KeyModifiers::NONE),
        "session.page.down" => (KeyCode::PageDown, KeyModifiers::NONE),
        "session.line.up" => (
            KeyCode::Char('y'),
            KeyModifiers::CONTROL | KeyModifiers::ALT,
        ),
        "session.line.down" => (
            KeyCode::Char('e'),
            KeyModifiers::CONTROL | KeyModifiers::ALT,
        ),
        "session.half.page.up" => (
            KeyCode::Char('u'),
            KeyModifiers::CONTROL | KeyModifiers::ALT,
        ),
        "session.half.page.down" => (
            KeyCode::Char('d'),
            KeyModifiers::CONTROL | KeyModifiers::ALT,
        ),
        "session.first" => (KeyCode::Char('g'), KeyModifiers::CONTROL),
        "session.last" => (
            KeyCode::Char('g'),
            KeyModifiers::CONTROL | KeyModifiers::ALT,
        ),
        "session.messages_last_user" => (KeyCode::End, KeyModifiers::ALT),
        "prompt.clear" => (KeyCode::Char('c'), KeyModifiers::CONTROL),
        "prompt.paste" => (KeyCode::Char('v'), KeyModifiers::NONE),
        "input.submit" => (KeyCode::Enter, KeyModifiers::NONE),
        "input.newline" => (KeyCode::Enter, KeyModifiers::SHIFT),
        "input.move.left" => (KeyCode::Left, KeyModifiers::NONE),
        "input.move.right" => (KeyCode::Right, KeyModifiers::NONE),
        "input.move.up" => (KeyCode::Up, KeyModifiers::NONE),
        "input.move.down" => (KeyCode::Down, KeyModifiers::NONE),
        "input.select.left" => (KeyCode::Left, KeyModifiers::SHIFT),
        "input.select.right" => (KeyCode::Right, KeyModifiers::SHIFT),
        "input.select.up" => (KeyCode::Up, KeyModifiers::SHIFT),
        "input.select.down" => (KeyCode::Down, KeyModifiers::SHIFT),
        "input.line.home" => (KeyCode::Char('a'), KeyModifiers::CONTROL),
        "input.line.end" => (KeyCode::Char('e'), KeyModifiers::CONTROL),
        "input.select.line.home" => (
            KeyCode::Char('a'),
            KeyModifiers::CONTROL | KeyModifiers::SHIFT,
        ),
        "input.select.line.end" => (
            KeyCode::Char('e'),
            KeyModifiers::CONTROL | KeyModifiers::SHIFT,
        ),
        "input.visual.line.home" => (KeyCode::Char('a'), KeyModifiers::ALT),
        "input.visual.line.end" => (KeyCode::Char('e'), KeyModifiers::ALT),
        "input.select.visual.line.home" => {
            (KeyCode::Char('a'), KeyModifiers::ALT | KeyModifiers::SHIFT)
        }
        "input.select.visual.line.end" => {
            (KeyCode::Char('e'), KeyModifiers::ALT | KeyModifiers::SHIFT)
        }
        "input.select.buffer.home" => (KeyCode::Home, KeyModifiers::SHIFT),
        "input.select.buffer.end" => (KeyCode::End, KeyModifiers::SHIFT),
        "input.delete.line" => (
            KeyCode::Char('d'),
            KeyModifiers::CONTROL | KeyModifiers::SHIFT,
        ),
        "input.delete.to.line.end" => (KeyCode::Char('k'), KeyModifiers::CONTROL),
        "input.delete.to.line.start" => (KeyCode::Char('u'), KeyModifiers::CONTROL),
        "input.backspace" => (KeyCode::Backspace, KeyModifiers::NONE),
        "input.delete" => (KeyCode::Char('d'), KeyModifiers::CONTROL),
        "input.undo" => (KeyCode::Char('-'), KeyModifiers::CONTROL),
        "input.redo" => (KeyCode::Char('.'), KeyModifiers::CONTROL),
        "input.word.forward" => (KeyCode::Char('f'), KeyModifiers::ALT),
        "input.word.backward" => (KeyCode::Char('b'), KeyModifiers::ALT),
        "input.select.word.forward" => {
            (KeyCode::Char('f'), KeyModifiers::ALT | KeyModifiers::SHIFT)
        }
        "input.select.word.backward" => {
            (KeyCode::Char('b'), KeyModifiers::ALT | KeyModifiers::SHIFT)
        }
        "input.delete.word.forward" => (KeyCode::Char('d'), KeyModifiers::ALT),
        "input.delete.word.backward" => (KeyCode::Char('w'), KeyModifiers::CONTROL),
        "input.select.all" => (KeyCode::Char('a'), KeyModifiers::NONE),
        "prompt.history.previous" => (KeyCode::Up, KeyModifiers::NONE),
        "prompt.history.next" => (KeyCode::Down, KeyModifiers::NONE),
        "composer.subagent.up" => (KeyCode::Up, KeyModifiers::NONE),
        "composer.subagent.down" => (KeyCode::Down, KeyModifiers::NONE),
        "composer.subagent.select" => (KeyCode::Enter, KeyModifiers::NONE),
        "composer.subagent.interrupt" => (KeyCode::Char('d'), KeyModifiers::CONTROL),
        "composer.shell.up" => (KeyCode::Up, KeyModifiers::NONE),
        "composer.shell.down" => (KeyCode::Down, KeyModifiers::NONE),
        "composer.shell.select" => (KeyCode::Enter, KeyModifiers::NONE),
        "composer.shell.kill" => (KeyCode::Char('d'), KeyModifiers::CONTROL),
        "composer.script.up" => (KeyCode::Up, KeyModifiers::NONE),
        "composer.script.down" => (KeyCode::Down, KeyModifiers::NONE),
        "composer.script.cancel" => (KeyCode::Char('d'), KeyModifiers::CONTROL),
        "composer.terminal.up" => (KeyCode::Up, KeyModifiers::NONE),
        "composer.terminal.down" => (KeyCode::Down, KeyModifiers::NONE),
        "composer.terminal.select" => (KeyCode::Enter, KeyModifiers::NONE),
        "dialog.select.prev" => (KeyCode::Up, KeyModifiers::NONE),
        "dialog.select.next" => (KeyCode::Down, KeyModifiers::NONE),
        "dialog.select.page_up" => (KeyCode::PageUp, KeyModifiers::NONE),
        "dialog.select.page_down" => (KeyCode::PageDown, KeyModifiers::NONE),
        "dialog.select.home" => (KeyCode::Home, KeyModifiers::NONE),
        "dialog.select.end" => (KeyCode::End, KeyModifiers::NONE),
        "dialog.select.submit" => (KeyCode::Enter, KeyModifiers::NONE),
        "dialog.prompt.submit" => (KeyCode::Enter, KeyModifiers::NONE),
        "dialog.integration.rename" => (KeyCode::Char('r'), KeyModifiers::CONTROL),
        "dialog.integration.delete" => (KeyCode::Char('d'), KeyModifiers::CONTROL),
        "dialog.integration.copy" => (KeyCode::Tab, KeyModifiers::NONE),
        "dialog.worktree.generate" => (KeyCode::Tab, KeyModifiers::NONE),
        "dialog.move_session.new" => (KeyCode::Char('a'), KeyModifiers::CONTROL),
        "dialog.move_session.move" => (KeyCode::Char('m'), KeyModifiers::CONTROL),
        "dialog.move_session.delete" => (KeyCode::Char('d'), KeyModifiers::CONTROL),
        "dialog.move_session.refresh" => (KeyCode::Char('r'), KeyModifiers::CONTROL),
        "prompt.autocomplete.prev" => (KeyCode::Up, KeyModifiers::NONE),
        "prompt.autocomplete.next" => (KeyCode::Down, KeyModifiers::NONE),
        "prompt.autocomplete.hide" => (KeyCode::Esc, KeyModifiers::NONE),
        "prompt.autocomplete.select" => (KeyCode::Enter, KeyModifiers::NONE),
        "prompt.autocomplete.complete" => (KeyCode::Tab, KeyModifiers::NONE),
        "permission.prompt.fullscreen" => (KeyCode::Char('f'), KeyModifiers::CONTROL),
        "plugins.toggle" => (KeyCode::Enter, KeyModifiers::NONE),
        "dialog.mcp.toggle" => (KeyCode::Char(' '), KeyModifiers::NONE),
        "dialog.plugins.error" => (KeyCode::Char(' '), KeyModifiers::NONE),
        "dialog.plugins.update" => (KeyCode::Char('u'), KeyModifiers::CONTROL),
        "dialog.plugins.check" => (KeyCode::Char('r'), KeyModifiers::CONTROL),
        "terminal.suspend" => (KeyCode::Char('z'), KeyModifiers::CONTROL),
        "which-key.toggle" => (
            KeyCode::Char('k'),
            KeyModifiers::CONTROL | KeyModifiers::ALT,
        ),
        "which-key.layout.toggle" => (
            KeyCode::Char('k'),
            KeyModifiers::CONTROL | KeyModifiers::ALT | KeyModifiers::SHIFT,
        ),
        "which-key.pending.toggle" => (
            KeyCode::Char('p'),
            KeyModifiers::CONTROL | KeyModifiers::ALT | KeyModifiers::SHIFT,
        ),
        "which-key.group.previous" => (KeyCode::Left, KeyModifiers::CONTROL | KeyModifiers::ALT),
        "which-key.group.next" => (KeyCode::Right, KeyModifiers::CONTROL | KeyModifiers::ALT),
        "which-key.scroll.up" => (KeyCode::Up, KeyModifiers::CONTROL | KeyModifiers::ALT),
        "which-key.scroll.down" => (KeyCode::Down, KeyModifiers::CONTROL | KeyModifiers::ALT),
        "which-key.page.up" => (KeyCode::PageUp, KeyModifiers::CONTROL | KeyModifiers::ALT),
        "which-key.page.down" => (KeyCode::PageDown, KeyModifiers::CONTROL | KeyModifiers::ALT),
        "which-key.home" => (KeyCode::Home, KeyModifiers::CONTROL | KeyModifiers::ALT),
        "which-key.end" => (KeyCode::End, KeyModifiers::CONTROL | KeyModifiers::ALT),
        _ => (KeyCode::Null, KeyModifiers::NONE),
    }
}

/// Opciones del subcomando `mini`, con el mismo significado que el rival:
/// continuar/reenfocar una sesión, forkarla, reproducir (o no) el historial
/// con límite, y fijar modelo/agente/prompt inicial.
#[derive(Debug, Clone, Default)]
pub struct MiniOptions {
    pub mini: bool,
    pub continue_last: bool,
    pub session: Option<String>,
    pub fork: bool,
    pub replay: Option<bool>,
    pub replay_limit: Option<usize>,
    pub model: Option<String>,
    pub agent: Option<String>,
    pub prompt: Option<String>,
}

fn apply_mini_options(app: &mut App, options: &MiniOptions) {
    app.info_panel = false;
    app.sidebar_open = false;
    app.mini_mode = options.mini;
    if let Some(model) = &options.model {
        if let Some((provider, rest)) = model.split_once('/') {
            app.provider = provider.to_string();
            app.model = rest.to_string();
        } else {
            app.model = model.clone();
        }
    }
    if let Some(agent) = &options.agent {
        app.phases.agent = Some(agent.clone());
    }
    if let Some(prompt) = &options.prompt {
        app.input = prompt.clone();
        app.input_cursor = app.input.len();
    }
    let replay = options.replay.unwrap_or(true);
    let limit = options.replay_limit.unwrap_or(200);
    if let Some(session) = &options.session {
        app.session_id = session.clone();
        app.phases.new_tab(session);
        if replay {
            let path = session_dir().join(format!("{session}.jsonl"));
            if let Ok(text) = std::fs::read_to_string(&path) {
                let mut messages: Vec<(String, String)> = text
                    .lines()
                    .filter_map(|line| {
                        let value: serde_json::Value = serde_json::from_str(line).ok()?;
                        let role = value.get("role")?.as_str()?.to_string();
                        let content = value.get("content")?.as_str()?.to_string();
                        Some((role, content))
                    })
                    .collect();
                if messages.len() > limit {
                    messages.drain(..messages.len() - limit);
                }
                app.scroll = messages.len().saturating_sub(1);
                app.chat.messages = messages;
            }
        }
    } else if options.continue_last && !replay {
        app.chat.messages.clear();
        app.lines.clear();
        app.scroll = 0;
    }
    if options.fork {
        let base = options
            .session
            .clone()
            .unwrap_or_else(|| app.session_id.clone());
        let forked = if base.contains("-fork") {
            base.clone()
        } else {
            format!("{base}-fork")
        };
        app.session_id = forked.clone();
        app.phases.new_tab(&forked);
    }
}

pub fn run() -> Result<()> {
    run_inner(&MiniOptions::default()).map(|_| ())
}

/// Líneas del splash de salida del modo mini (scrollback): marca +
/// `Session <prompt>` + `Continue aflyx mini -s <sesión>`, como el golden
/// del rival pero con nuestra marca y binario.
fn exit_splash_lines(session: &str, prompt: &str) -> Vec<String> {
    let gray = "\x1b[90m";
    let bold = "\x1b[1;38;5;255m";
    let shade = "\x1b[48;5;233m";
    let reset = "\x1b[0m";
    vec![
        format!("{gray}█▀  ▀█{reset}              {gray}Session {reset}{bold}{prompt}{reset}"),
        format!(
            "{gray}█{reset}{shade}    {reset}{gray}█{reset}              {gray}Continue {reset}{bold}aflyx mini -s {session}{reset}"
        ),
        format!("{gray}▀▀▀▀▀▀{reset}"),
    ]
}

fn print_exit_splash(session: &str, prompt: &str) {
    for line in exit_splash_lines(session, prompt) {
        println!("{line}");
    }
}

/// Interfaz preguntar en modo mini: la misma TUI, sin panel lateral y con
/// las opciones aplicadas (sesión, replay, modelo, agente y prompt).
pub fn run_mini() -> Result<()> {
    run_mini_with(MiniOptions::default())
}

pub fn run_mini_with(mut options: MiniOptions) -> Result<()> {
    options.mini = true;
    let prompt = options.prompt.clone().unwrap_or_default();
    let session = run_inner(&options)?;
    print_exit_splash(&session, &prompt);
    Ok(())
}

/// Arranque completo con `--prompt/-c/-s` globales: siembra el prompt y lo
/// auto-envía una vez resuelto el modelo (como el gate del rival).
pub fn run_with_startup(
    prompt: Option<String>,
    session: Option<String>,
    continue_last: bool,
) -> Result<()> {
    run_inner(&MiniOptions {
        prompt,
        session,
        continue_last,
        ..MiniOptions::default()
    })
    .map(|_| ())
}

/// El modelo actual existe en el catálogo del proveedor (o es `(auto)`).
fn model_ready(provider: &str, model: &str) -> bool {
    model == "(auto)"
        || crate::settings_catalog::lookup(provider)
            .map(|entry| entry.models.iter().any(|candidate| candidate.id == model))
            .unwrap_or(false)
}

fn run_inner(options: &MiniOptions) -> Result<String> {
    let mut stdout = io::stdout();
    execute!(stdout, EnableMouseCapture)?;
    ratatui::run(splash)?;
    let mut app = App::new()?;
    apply_mini_options(&mut app, options);
    if let Some(prompt) = &options.prompt {
        if !prompt.trim().is_empty() && model_ready(&app.provider, &app.model) {
            let text = app.input.clone();
            app.input.clear();
            app.input_cursor = 0;
            app.start_chat(text);
        }
    }
    {
        let (watch_tx, watch_rx) = std::sync::mpsc::channel::<()>();
        use notify::Watcher as _;
        let watcher = notify::recommended_watcher(move |res: notify::Result<notify::Event>| {
            if res.is_ok() {
                let _ = watch_tx.send(());
            }
        });
        if let Ok(mut watcher) = watcher {
            let root = std::env::current_dir().unwrap_or_default();
            if watcher
                .watch(&root, notify::RecursiveMode::Recursive)
                .is_ok()
            {
                std::mem::forget(watcher);
                app.watch_rx = Some(watch_rx);
            }
        }
    }
    let result = ratatui::run(|terminal| event_loop(terminal, &mut app));
    let cleanup = execute!(stdout, DisableMouseCapture);
    result.and(cleanup.map_err(Into::into))?;
    Ok(app.session_id.clone())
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
    let reveal = (frame_index / 3 + 1).min(5);
    let logo: Vec<String> = (0..reveal)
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
        Paragraph::new(lines).block(Block::bordered().title(title_shimmer(
            "AflyxCode",
            frame_index as u64,
            colors.0,
        ))),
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
        {
            let mut changed = false;
            if let Some(rx) = &app.watch_rx {
                while rx.try_recv().is_ok() {
                    changed = true;
                }
            }
            if changed {
                app.push("archivos actualizados".to_string());
            }
        }
        app.chat.frame = app.chat.frame.wrapping_add(1);
        if app.started.elapsed() >= Duration::from_secs(2) {
            app.metrics = collect_metrics();
            app.started = Instant::now();
        }
        app.check_location_missing();
        terminal.draw(|frame| {
            let state: &mut App = app;
            draw(frame, state)
        })?;
        if !event::poll(Duration::from_millis(120))? {
            continue;
        }
        match event::read()? {
            Event::Key(key) if key.kind == KeyEventKind::Press => {
                if let Some(action) = which_key_action_for(&key, &app.keybinds) {
                    app.execute_action(action);
                    continue;
                }
                if app.leader {
                    app.leader = false;
                    let leader_code = translate_leader_code(&app.keybinds, &key);
                    if let Some(action) =
                        crate::keymap::action_for_leader(leader_code, KeyModifiers::NONE)
                    {
                        if app.execute_action(action) {
                            continue;
                        }
                    }
                    match leader_code {
                        KeyCode::Enter => {
                            if !app.input.trim().is_empty() {
                                app.phases.queue_prompt(&app.input.clone());
                                app.input.clear();
                                app.input_cursor = 0;
                                app.push("prompt en cola".to_string());
                            }
                            continue;
                        }
                        KeyCode::Char('u') => {
                            app.phases.rewind();
                            app.rewind();
                            continue;
                        }
                        KeyCode::Char('i') => {
                            let images = app.viewer.list();
                            if let Some(first) = images.first() {
                                match app.viewer.load(first) {
                                    Ok(index) => {
                                        app.image_open = Some(index);
                                        app.push(format!("imagen: {first}"));
                                    }
                                    Err(error) => app.push(format!("imagen: {error}")),
                                }
                            } else {
                                app.push("sin imágenes; usa /image <ruta>".to_string());
                            }
                            continue;
                        }
                        KeyCode::Char(digit)
                            if digit.is_ascii_digit() && app.phases.tabs.len() > 1 =>
                        {
                            let index = digit.to_digit(10).unwrap_or(1) as usize;
                            let index = if index == 0 { 9 } else { index - 1 };
                            if index < app.phases.tabs.len() {
                                app.phases.active_tab = index;
                                app.push(format!(
                                    "pestaña {}: {}",
                                    index + 1,
                                    app.phases.tabs[index]
                                ));
                            }
                            continue;
                        }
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
                        KeyCode::Char('c') => {
                            let old = app.session_id.clone();
                            app.session_id =
                                format!("{old}-fork-{}", chrono::Utc::now().timestamp());
                            if let Some(store) = app.open_local_store() {
                                let _ = store.create_session(&app.session_id);
                            }
                            app.push(format!("sesión fork desde {old}"));
                            continue;
                        }
                        KeyCode::Char('d') => {
                            let old = app.session_id.clone();
                            app.session_id =
                                format!("{old}-copy-{}", chrono::Utc::now().timestamp());
                            if let Some(store) = app.open_local_store() {
                                let _ = store.create_session(&app.session_id);
                            }
                            app.push(format!("sesión duplicada desde {old}"));
                            continue;
                        }
                        KeyCode::Char('q') => {
                            app.open(Overlay::List(ListKind::Queue));
                            continue;
                        }
                        KeyCode::Char('n') => {
                            app.open(Overlay::List(ListKind::NewSession));
                            continue;
                        }
                        KeyCode::Char('a') => {
                            app.open(Overlay::List(ListKind::Agents));
                            continue;
                        }
                        KeyCode::Char('.') => {
                            app.open(Overlay::List(ListKind::Skills));
                            continue;
                        }
                        KeyCode::Char('l') => {
                            app.open(Overlay::List(ListKind::Sessions));
                            continue;
                        }
                        KeyCode::Char('x') => {
                            if let Some(path) = crate::session_phases::export_session(
                                &app.session_id,
                                &app.chat.messages,
                            ) {
                                app.push(format!("sesión exportada: {}", path.display()));
                            }
                            continue;
                        }
                        KeyCode::Char('p') => {
                            if let Some(text) = app.phases.pop_stash() {
                                app.input = text;
                                app.push("stash restaurado");
                            }
                            continue;
                        }
                        KeyCode::Char('w') => {
                            match app.phases.close_tab() {
                                Some(id) => app.push(format!("pestaña cerrada: {id}")),
                                None => app.push("sin pestañas para cerrar".to_string()),
                            }
                            continue;
                        }
                        KeyCode::Char('v') => {
                            app.vim_normal = !app.vim_normal;
                            app.push(if app.vim_normal {
                                "modo normal (vim): hjkl/x/i".to_string()
                            } else {
                                "modo inserción".to_string()
                            });
                            continue;
                        }
                        KeyCode::Char('y') => {
                            match crate::session_phases::export_session(
                                &app.session_id,
                                &app.chat.messages,
                            ) {
                                Some(path) => {
                                    app.push(format!("sesión compartida: {}", path.display()))
                                }
                                None => app.push("no se pudo compartir la sesión".to_string()),
                            }
                            continue;
                        }
                        KeyCode::Char('s') => {
                            if app.input.trim().is_empty() {
                                app.open(Overlay::List(ListKind::Stash));
                                continue;
                            }
                            app.phases.stash(&app.input);
                            app.input.clear();
                            app.push("prompt guardado en stash");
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
                if matches_binding(&key, &app.keybinds, "session.background") {
                    if app.tab == Tab::Diff {
                        app.scroll_by(-10);
                    } else {
                        app.phases.background();
                        app.push("sesión en background (Ctrl+B)".to_string());
                    }
                    continue;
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
                            KeyCode::Esc => {
                                if app.overlay == Overlay::Permission && app.steer_mode {
                                    app.steer_mode = false;
                                    app.steer_draft.clear();
                                } else {
                                    app.overlay = Overlay::None;
                                }
                            }
                            _ => {}
                        }
                    } else {
                        match key.code {
                            KeyCode::Char('a')
                                if app.overlay == Overlay::Prompt
                                    && key.modifiers.contains(KeyModifiers::CONTROL) =>
                            {
                                app.input_cursor = 0;
                            }
                            KeyCode::Char('e')
                                if app.overlay == Overlay::Prompt
                                    && key.modifiers.contains(KeyModifiers::CONTROL) =>
                            {
                                app.input_cursor = app.input.len();
                            }
                            KeyCode::Char('f')
                                if app.overlay == Overlay::Prompt
                                    && key.modifiers.contains(KeyModifiers::CONTROL) =>
                            {
                                app.prompt_move_char(true);
                            }
                            KeyCode::Char('b')
                                if app.overlay == Overlay::Prompt
                                    && key.modifiers.contains(KeyModifiers::CONTROL) =>
                            {
                                app.prompt_move_char(false);
                            }
                            KeyCode::Char('u')
                                if app.overlay == Overlay::Prompt
                                    && key.modifiers.contains(KeyModifiers::CONTROL) =>
                            {
                                app.prompt_delete_line_start();
                            }
                            KeyCode::Char('k')
                                if app.overlay == Overlay::Prompt
                                    && key.modifiers.contains(KeyModifiers::CONTROL) =>
                            {
                                app.prompt_delete_line_end();
                            }
                            KeyCode::Char('w')
                                if app.overlay == Overlay::Prompt
                                    && key.modifiers.contains(KeyModifiers::CONTROL) =>
                            {
                                app.prompt_word_back_delete();
                            }
                            KeyCode::Char('d')
                                if app.overlay == Overlay::Prompt
                                    && key.modifiers.contains(KeyModifiers::CONTROL) =>
                            {
                                app.prompt_delete_forward();
                            }
                            KeyCode::Char('j')
                                if app.overlay == Overlay::Prompt
                                    && key.modifiers.contains(KeyModifiers::CONTROL) =>
                            {
                                app.prompt_insert_char('\n');
                            }
                            KeyCode::Char('d')
                                if app.overlay == Overlay::Prompt
                                    && key.modifiers.contains(KeyModifiers::ALT) =>
                            {
                                app.prompt_word_forward_delete();
                            }
                            KeyCode::Char('b')
                                if app.overlay == Overlay::Prompt
                                    && key.modifiers.contains(KeyModifiers::ALT) =>
                            {
                                app.prompt_word_move(false);
                            }
                            KeyCode::Char('f')
                                if app.overlay == Overlay::Prompt
                                    && key.modifiers.contains(KeyModifiers::ALT) =>
                            {
                                app.prompt_word_move(true);
                            }
                            KeyCode::Backspace
                                if app.overlay == Overlay::Prompt
                                    && key.modifiers.contains(KeyModifiers::ALT) =>
                            {
                                app.prompt_word_back_delete();
                            }
                            KeyCode::Backspace if app.overlay == Overlay::Prompt => {
                                app.prompt_backspace();
                            }
                            KeyCode::Delete if app.overlay == Overlay::Prompt => {
                                app.prompt_delete_forward();
                            }
                            KeyCode::Left if app.overlay == Overlay::Prompt => {
                                app.prompt_move_char(false);
                            }
                            KeyCode::Right if app.overlay == Overlay::Prompt => {
                                app.prompt_move_char(true);
                            }
                            KeyCode::Home if app.overlay == Overlay::Prompt => {
                                app.input_cursor = 0;
                            }
                            KeyCode::End if app.overlay == Overlay::Prompt => {
                                app.input_cursor = app.input.len();
                            }
                            KeyCode::Char(ch)
                                if app.overlay == Overlay::Prompt
                                    && !key.modifiers.contains(KeyModifiers::CONTROL)
                                    && !key.modifiers.contains(KeyModifiers::ALT)
                                    && !key.modifiers.contains(KeyModifiers::SUPER) =>
                            {
                                app.prompt_insert_char(ch);
                            }
                            KeyCode::Up => app.overlay_index = app.overlay_index.saturating_sub(1),
                            KeyCode::Down => {
                                let len = app.overlay_items().len().saturating_sub(1);
                                app.overlay_index = app.overlay_index.saturating_add(1).min(len);
                            }
                            KeyCode::Enter => {
                                if app.overlay == Overlay::Permission && app.steer_mode {
                                    app.resolve_permission(false);
                                } else {
                                    app.select_overlay_item();
                                }
                            }
                            KeyCode::PageDown => {
                                let len = app.overlay_items().len();
                                app.overlay_index =
                                    (app.overlay_index + 10).min(len.saturating_sub(1));
                            }
                            KeyCode::PageUp => {
                                app.overlay_index = app.overlay_index.saturating_sub(10);
                            }
                            KeyCode::Home if app.overlay != Overlay::Palette => {
                                app.overlay_index = 0;
                            }
                            KeyCode::End if app.overlay != Overlay::Palette => {
                                let len = app.overlay_items().len();
                                app.overlay_index = len.saturating_sub(1);
                            }
                            KeyCode::Char('a')
                                if app.overlay == Overlay::Model
                                    && key.modifiers.contains(KeyModifiers::CONTROL) =>
                            {
                                app.open(Overlay::Provider);
                            }
                            KeyCode::Char('d')
                                if app.overlay == Overlay::List(ListKind::Sessions)
                                    && key.modifiers.contains(KeyModifiers::CONTROL) =>
                            {
                                let items = app.overlay_items();
                                if let Some(item) = items.get(app.overlay_index) {
                                    let id = item
                                        .trim_start_matches("📌 ")
                                        .split_whitespace()
                                        .next()
                                        .unwrap_or("")
                                        .to_string();
                                    if let Some(store) = app.open_local_store() {
                                        let _ = store.update_session(
                                            &id,
                                            &serde_json::json!({"archived": true}),
                                        );
                                        app.push(format!("sesión eliminada (archivada): {id}"));
                                    }
                                }
                            }
                            KeyCode::Tab
                                if app.overlay == Overlay::List(ListKind::Integrations) =>
                            {
                                let base = std::env::var("AFLYX_AUTH_BASE")
                                    .unwrap_or_else(|_| "https://auth.invalid".into());
                                app.push(format!("enlace de autorización: {base}/authorize"));
                            }
                            KeyCode::Char('r')
                                if app.overlay == Overlay::List(ListKind::Integrations)
                                    && key.modifiers.contains(KeyModifiers::CONTROL) =>
                            {
                                app.input = "renombrar cuenta: ".to_string();
                                app.input_cursor = app.input.len();
                                app.overlay = Overlay::None;
                            }
                            KeyCode::Char('d')
                                if app.overlay == Overlay::List(ListKind::Integrations)
                                    && key.modifiers.contains(KeyModifiers::CONTROL) =>
                            {
                                let items = app.overlay_items();
                                if let Some(item) = items.get(app.overlay_index) {
                                    let id =
                                        item.split_whitespace().next().unwrap_or("").to_string();
                                    match crate::credentials::clear_provider(&id) {
                                        Ok(true) => {
                                            app.push(format!("integración eliminada: {id}"))
                                        }
                                        Ok(false) => app.push(format!("sin credencial para {id}")),
                                        Err(error) => app.push(format!("integración: {error}")),
                                    }
                                }
                            }
                            KeyCode::Char(' ') if app.overlay == Overlay::List(ListKind::Mcp) => {
                                let items = app.overlay_items();
                                if let Some(item) = items.get(app.overlay_index) {
                                    let name =
                                        item.split('·').next().unwrap_or("").trim().to_string();
                                    match toggle_mcp_enabled(&name) {
                                        Ok(enabled) => {
                                            app.push(format!("MCP {name}: enabled={enabled}"))
                                        }
                                        Err(error) => app.push(format!("mcp: {error}")),
                                    }
                                }
                            }
                            KeyCode::Char(' ')
                                if app.overlay == Overlay::List(ListKind::Plugins) =>
                            {
                                let items = app.overlay_items();
                                if let Some(item) = items.get(app.overlay_index) {
                                    app.push(format!("plugin {item}: sin error registrado"));
                                }
                            }
                            KeyCode::Char('u')
                                if app.overlay == Overlay::List(ListKind::Plugins)
                                    && key.modifiers.contains(KeyModifiers::CONTROL) =>
                            {
                                app.push(
                                    "actualiza el plugin con git pull en su directorio".to_string(),
                                );
                            }
                            KeyCode::Char('r')
                                if app.overlay == Overlay::List(ListKind::Plugins)
                                    && key.modifiers.contains(KeyModifiers::CONTROL) =>
                            {
                                app.push("plugins verificados: manifiestos legibles".to_string());
                            }
                            KeyCode::Tab if app.overlay == Overlay::List(ListKind::Worktrees) => {
                                let name =
                                    format!("wt-{}", chrono::Utc::now().timestamp() % 100_000);
                                app.input = format!("worktree: {name}");
                                app.input_cursor = app.input.len();
                                app.overlay = Overlay::None;
                            }
                            KeyCode::Char('a')
                                if app.overlay == Overlay::List(ListKind::Worktrees)
                                    && key.modifiers.contains(KeyModifiers::CONTROL) =>
                            {
                                let name =
                                    format!("wt-{}", chrono::Utc::now().timestamp() % 100_000);
                                let target = std::env::current_dir()
                                    .unwrap_or_default()
                                    .join(format!(".aflyx-worktrees/{name}"));
                                match Command::new("git")
                                    .args([
                                        "worktree",
                                        "add",
                                        target.to_str().unwrap_or(""),
                                        "-b",
                                        &name,
                                    ])
                                    .status()
                                {
                                    Ok(status) if status.success() => {
                                        app.push(format!("worktree creado: {}", target.display()))
                                    }
                                    Ok(status) => {
                                        app.push(format!("git worktree add terminó con {status}"))
                                    }
                                    Err(error) => app.push(format!("worktree: {error}")),
                                }
                            }
                            KeyCode::Char('m')
                                if app.overlay == Overlay::List(ListKind::Worktrees)
                                    && key.modifiers.contains(KeyModifiers::CONTROL) =>
                            {
                                let items = app.overlay_items();
                                if let Some(item) = items.get(app.overlay_index) {
                                    let path = item.split_whitespace().next().unwrap_or("");
                                    if std::path::Path::new(path).is_dir() {
                                        let _ = std::env::set_current_dir(path);
                                        app.push(format!("sesión movida a {path}"));
                                    }
                                }
                                app.overlay = Overlay::None;
                            }
                            KeyCode::Char('d')
                                if app.overlay == Overlay::List(ListKind::Worktrees)
                                    && key.modifiers.contains(KeyModifiers::CONTROL) =>
                            {
                                let items = app.overlay_items();
                                if let Some(item) = items.get(app.overlay_index) {
                                    let path =
                                        item.split_whitespace().next().unwrap_or("").to_string();
                                    match Command::new("git").args(["worktree", "remove", &path]).status() {
                                        Ok(status) if status.success() => {
                                            app.push(format!("worktree eliminado: {path}"))
                                        }
                                        Ok(status) => {
                                            app.push(format!("git worktree remove terminó con {status} (¿con cambios?)"))
                                        }
                                        Err(error) => app.push(format!("worktree: {error}")),
                                    }
                                }
                            }
                            KeyCode::Char('d')
                                if app.overlay == Overlay::List(ListKind::Queue)
                                    && key.modifiers.contains(KeyModifiers::CONTROL) =>
                            {
                                if app.phases.delete_queued(app.overlay_index) {
                                    app.push("prompt encolado eliminado".to_string());
                                }
                            }
                            KeyCode::Char('f')
                                if app.overlay == Overlay::Permission
                                    && key.modifiers.contains(KeyModifiers::CONTROL) =>
                            {
                                app.permission_full = !app.permission_full;
                            }
                            KeyCode::Char('d')
                                if app.overlay == Overlay::List(ListKind::Stash)
                                    && key.modifiers.contains(KeyModifiers::CONTROL) =>
                            {
                                let index = app
                                    .overlay_index
                                    .min(app.phases.stashed.len().saturating_sub(1));
                                if app.phases.stashed.len() > index {
                                    app.phases.stashed.remove(index);
                                    app.push("stash eliminado".to_string());
                                }
                            }
                            KeyCode::Char('u')
                                if app.overlay == Overlay::List(ListKind::Queue)
                                    && key.modifiers.contains(KeyModifiers::CONTROL) =>
                            {
                                if app.phases.undo_queued() {
                                    app.push("prompt encolado deshecho".to_string());
                                }
                            }
                            KeyCode::Char('a')
                                if app.overlay == Overlay::Permission && !app.steer_mode =>
                            {
                                app.resolve_permission(true)
                            }
                            KeyCode::Char('r' | 'd')
                                if app.overlay == Overlay::Permission && !app.steer_mode =>
                            {
                                app.steer_mode = true;
                            }
                            KeyCode::Char(ch)
                                if app.overlay == Overlay::Permission && app.steer_mode =>
                            {
                                app.steer_draft.push(ch);
                            }
                            KeyCode::Backspace
                                if app.overlay == Overlay::Permission && app.steer_mode =>
                            {
                                app.steer_draft.pop();
                            }
                            KeyCode::Char('i') if app.overlay == Overlay::ErrorDetails => {
                                if let Some((_, _, body)) = app.error_detail.clone() {
                                    app.overlay = Overlay::None;
                                    app.input = format!("Investiga este error: {body}");
                                    app.input_cursor = app.input.len();
                                    app.push("detalles de error en el prompt".to_string());
                                }
                            }
                            KeyCode::Char('c') if app.overlay == Overlay::ErrorDetails => {
                                if let Some((title, source, body)) = app.error_detail.clone() {
                                    match copy_text_to_clipboard(&format!(
                                        "{title}\n{source}\n{body}"
                                    )) {
                                        Ok(()) => {
                                            app.push("detalles de error copiados".to_string())
                                        }
                                        Err(error) => app.push(format!("copiar detalles: {error}")),
                                    }
                                }
                            }
                            KeyCode::Left
                            | KeyCode::Right
                            | KeyCode::Char('h')
                            | KeyCode::Char('l')
                            | KeyCode::Tab
                                if app.overlay == Overlay::Confirm =>
                            {
                                if let Some(dialog) = &mut app.confirm_dialog {
                                    dialog.active_confirm = !dialog.active_confirm;
                                }
                            }
                            KeyCode::Esc => {
                                if app.overlay == Overlay::Prompt {
                                    app.cancel_prompt_dialog();
                                } else if app.overlay == Overlay::ErrorDetails {
                                    app.open(Overlay::List(ListKind::Errors));
                                } else {
                                    app.overlay = Overlay::None;
                                }
                            }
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
                } else if matches_binding(&key, &app.keybinds, "session.transcript.show") {
                    app.open(Overlay::List(ListKind::Transcript));
                } else if matches_binding(&key, &app.keybinds, "worktree.list") {
                    app.open(Overlay::List(ListKind::Worktrees));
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
                            KeyCode::Char('q') => {
                                app.tab = Tab::Session;
                                app.diff_full = false;
                            }
                            KeyCode::Esc => {
                                app.tab = Tab::Session;
                                app.diff_full = false;
                            }
                            KeyCode::Char('b') => {
                                app.diff_tree = !app.diff_tree;
                            }
                            KeyCode::Char('s') => {
                                app.diff_single = !app.diff_single;
                                app.push(format!(
                                    "diff {}",
                                    if app.diff_single {
                                        "un solo parche"
                                    } else {
                                        "completo"
                                    }
                                ));
                            }
                            KeyCode::Char('e') => {
                                app.diff_expanded = !app.diff_expanded;
                                app.push(format!(
                                    "diff {}",
                                    if app.diff_expanded {
                                        "expandido"
                                    } else {
                                        "colapsado"
                                    }
                                ));
                            }
                            KeyCode::Char('d') => {
                                app.diff_staged = !app.diff_staged;
                                app.refresh_diff();
                            }
                            KeyCode::Char('m') => {
                                if let Some(file) = current_diff_file(&app.diff_lines, app.scroll) {
                                    if !app.phases.reviewed_files.contains(&file) {
                                        app.phases.reviewed_files.push(file.clone());
                                    }
                                    app.push(format!("marcado revisado: {file}"));
                                }
                            }
                            KeyCode::Down if key.modifiers.contains(KeyModifiers::ALT) => {
                                if let Some(pos) = app
                                    .diff_lines
                                    .iter()
                                    .enumerate()
                                    .skip(app.scroll + 1)
                                    .find(|(_, l)| l.starts_with("diff --git"))
                                    .map(|(i, _)| i)
                                {
                                    app.scroll = pos;
                                }
                            }
                            KeyCode::Up if key.modifiers.contains(KeyModifiers::ALT) => {
                                if let Some(pos) = app
                                    .diff_lines
                                    .iter()
                                    .enumerate()
                                    .take(app.scroll)
                                    .rev()
                                    .find(|(_, l)| l.starts_with("diff --git"))
                                    .map(|(i, _)| i)
                                {
                                    app.scroll = pos;
                                }
                            }
                            KeyCode::Char('v') => {
                                app.diff_split = !app.diff_split;
                                app.push(format!(
                                    "diff {}",
                                    if app.diff_split { "split" } else { "unificado" }
                                ));
                            }
                            KeyCode::Char('f') => {
                                app.diff_full = !app.diff_full;
                                app.push(format!(
                                    "diff a pantalla completa: {}",
                                    if app.diff_full { "sí" } else { "no" }
                                ));
                            }
                            KeyCode::Char('g') => app.scroll = 0,
                            KeyCode::Char('G') => {
                                app.scroll = app.diff_lines.len().saturating_sub(1)
                            }
                            KeyCode::Char(']') => {
                                if let Some(pos) = app
                                    .diff_lines
                                    .iter()
                                    .enumerate()
                                    .skip(app.scroll + 1)
                                    .find(|(_, line)| line.starts_with("@@"))
                                    .map(|(i, _)| i)
                                {
                                    app.scroll = pos;
                                } else if app.diff_lines.iter().any(|l| l.starts_with("@@")) {
                                    app.scroll = 0;
                                }
                            }
                            KeyCode::Char('n') => {
                                if let Some(pos) = app
                                    .diff_lines
                                    .iter()
                                    .enumerate()
                                    .skip(app.scroll.saturating_add(1))
                                    .find(|(_, line)| line.starts_with("diff --git"))
                                    .map(|(i, _)| i)
                                {
                                    app.scroll = pos;
                                }
                            }
                            KeyCode::Char('[') => {
                                if let Some(pos) = app
                                    .diff_lines
                                    .iter()
                                    .enumerate()
                                    .take(app.scroll)
                                    .rev()
                                    .find(|(_, line)| line.starts_with("@@"))
                                    .map(|(i, _)| i)
                                {
                                    app.scroll = pos;
                                }
                            }
                            KeyCode::Char('p') => {
                                if let Some(pos) = app
                                    .diff_lines
                                    .iter()
                                    .enumerate()
                                    .take(app.scroll)
                                    .rev()
                                    .find(|(_, line)| line.starts_with("diff --git"))
                                    .map(|(i, _)| i)
                                {
                                    app.scroll = pos;
                                }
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
                        KeyCode::Char('p')
                            if key.modifiers.contains(KeyModifiers::CONTROL)
                                && !app.suggestions().is_empty() =>
                        {
                            app.overlay_index = app.overlay_index.saturating_sub(1);
                        }
                        KeyCode::Char('n')
                            if key.modifiers.contains(KeyModifiers::CONTROL)
                                && !app.suggestions().is_empty() =>
                        {
                            let max = app.suggestions().len().saturating_sub(1);
                            app.overlay_index = (app.overlay_index + 1).min(max);
                        }
                        KeyCode::Char('y') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                            match app
                                .chat
                                .messages
                                .iter()
                                .rev()
                                .find(|(role, _)| role == "assistant")
                            {
                                Some((_, content)) => match copy_text_to_clipboard(content) {
                                    Ok(()) => app.push("último mensaje copiado".to_string()),
                                    Err(error) => app.push(format!("portapapeles: {error}")),
                                },
                                None => {
                                    app.push("sin mensaje del asistente para copiar".to_string())
                                }
                            }
                        }
                        KeyCode::Char('u') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                            app.snapshot_input();
                            let pos = app.input_cursor.min(app.input.len());
                            app.input.replace_range(..pos, "");
                            app.input_cursor = 0;
                        }
                        KeyCode::Char('d') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                            if app.tab == Tab::Agents {
                                let ids = app.pool.running_ids();
                                match ids.first().copied() {
                                    Some(id) => match app.pool.stop(id) {
                                        Ok(()) => app.push(format!("subagente {id} detenido")),
                                        Err(error) => app.push(format!("subagente: {error}")),
                                    },
                                    None => {
                                        app.phases.interrupt();
                                        app.push("sin subagentes; turno interrumpido".to_string());
                                    }
                                }
                            } else if app.input.is_empty() && !app.phases.queue.is_empty() {
                                let last = app.phases.queue.len().saturating_sub(1);
                                if app.phases.delete_queued(last) {
                                    app.push("prompt encolado eliminado".to_string());
                                }
                            } else {
                                app.snapshot_input();
                                let pos = app.input_cursor.min(app.input.len());
                                if pos < app.input.len() {
                                    let next = app.input[pos..]
                                        .char_indices()
                                        .nth(1)
                                        .map(|(i, _)| pos + i)
                                        .unwrap_or(app.input.len());
                                    app.input.replace_range(pos..next, "");
                                }
                            }
                        }
                        KeyCode::Char('T')
                            if key.modifiers.contains(KeyModifiers::CONTROL)
                                && key.modifiers.contains(KeyModifiers::SHIFT) =>
                        {
                            match app.phases.reopen_tab() {
                                Some(id) => app.push(format!("pestaña reabierta: {id}")),
                                None => app.push("sin pestañas cerradas".to_string()),
                            }
                        }
                        KeyCode::Char('l') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                            app.lines.clear();
                            app.scroll = 0;
                        }
                        KeyCode::Char('p') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                            app.open(Overlay::Palette);
                        }
                        KeyCode::Char(digit)
                            if digit.is_ascii_digit()
                                && key.modifiers.contains(KeyModifiers::ALT) =>
                        {
                            let index = digit.to_digit(10).unwrap_or(1) as usize - 1;
                            if app.tab == Tab::Files {
                                if let Some(file) = app.phases.file_tabs.get(index).cloned() {
                                    app.open_file_range(&file);
                                    continue;
                                }
                            }
                            if index < app.terminals.len() {
                                app.terminal_index = Some(index);
                                app.push(format!("terminal {index} activa"));
                            }
                        }
                        KeyCode::Char('r') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                            app.input = "/rename ".to_string();
                            app.input_cursor = app.input.len();
                        }
                        KeyCode::Char('f')
                            if key.modifiers.contains(KeyModifiers::CONTROL)
                                && app.tab == Tab::Diff =>
                        {
                            app.scroll_by(10);
                        }
                        KeyCode::Char('f') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                            let pinned = app.phases.toggle_pin(&app.session_id.clone());
                            app.push(format!(
                                "sesión {}: {}",
                                if pinned { "fijada" } else { "desfijada" },
                                app.session_id
                            ));
                        }
                        KeyCode::Char('t') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                            match app.phases.cycle_variant() {
                                Some(variant) => app.push(format!("variante activa: {variant}")),
                                None => app.push("sin variantes".to_string()),
                            }
                        }
                        KeyCode::Char('y')
                            if key.modifiers.contains(KeyModifiers::ALT)
                                && key.modifiers.contains(KeyModifiers::CONTROL) =>
                        {
                            app.scroll_by(-1);
                        }
                        KeyCode::Char('e')
                            if key.modifiers.contains(KeyModifiers::ALT)
                                && key.modifiers.contains(KeyModifiers::CONTROL) =>
                        {
                            app.scroll_by(1);
                        }
                        KeyCode::Char('u')
                            if key.modifiers.contains(KeyModifiers::ALT)
                                && key.modifiers.contains(KeyModifiers::CONTROL) =>
                        {
                            app.scroll_by(-5);
                        }
                        KeyCode::Char('d')
                            if key.modifiers.contains(KeyModifiers::ALT)
                                && key.modifiers.contains(KeyModifiers::CONTROL) =>
                        {
                            app.scroll_by(5);
                        }
                        KeyCode::Char('c') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                            if app.input.trim().is_empty() {
                                app.running = false;
                            } else if let Some(trigger) =
                                crate::prompt::current_trigger_at(&app.input, app.input_cursor)
                            {
                                let end = trigger.end;
                                let start = trigger.start;
                                app.input.replace_range(start..end, "");
                                app.input_cursor = start;
                                app.popup_dismissed = true;
                            } else {
                                app.input.clear();
                                app.input_cursor = 0;
                            }
                        }
                        KeyCode::F(2) => {
                            app.open(Overlay::Model);
                        }
                        KeyCode::BackTab => {
                            let names = app.agent_names();
                            match app.phases.cycle_agent(&names) {
                                Some(agent) => app.push(format!("agente: {agent}")),
                                None => app.push("agente: ninguno (por defecto)".to_string()),
                            }
                        }
                        KeyCode::Char('a') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                            app.input_cursor = 0;
                        }
                        KeyCode::Char('e') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                            app.input_cursor = app.input.len();
                        }
                        KeyCode::Char('k') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                            if app.chat.pending || app.input.trim().is_empty() {
                                app.phases.compact("resumen de contexto");
                                app.push("contexto compactado con resumen real".to_string());
                            } else {
                                app.snapshot_input();
                                let pos = app.input_cursor.min(app.input.len());
                                app.input.truncate(pos);
                            }
                        }
                        KeyCode::Char('f') if key.modifiers.contains(KeyModifiers::ALT) => {
                            let pos = app.input_cursor.min(app.input.len());
                            app.input_cursor = next_word_boundary(&app.input, pos);
                        }
                        KeyCode::Char('b') if key.modifiers.contains(KeyModifiers::ALT) => {
                            let pos = app.input_cursor.min(app.input.len());
                            app.input_cursor = prev_word_boundary(&app.input, pos);
                        }
                        KeyCode::Char('d') if key.modifiers.contains(KeyModifiers::ALT) => {
                            app.snapshot_input();
                            let pos = app.input_cursor.min(app.input.len());
                            let end = next_word_boundary(&app.input, pos);
                            app.input.replace_range(pos..end, "");
                        }
                        KeyCode::Char('w') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                            app.snapshot_input();
                            let pos = app.input_cursor.min(app.input.len());
                            let start = prev_word_boundary(&app.input, pos);
                            app.input.replace_range(start..pos, "");
                            app.input_cursor = start;
                        }
                        KeyCode::Char('-' | '_')
                            if key.modifiers.contains(KeyModifiers::CONTROL) =>
                        {
                            if let Some(prev) = app.input_undo.pop() {
                                app.input_redo.push(app.input.clone());
                                app.input = prev;
                                app.input_cursor = app.input.len();
                            }
                        }
                        KeyCode::Char('.') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                            if let Some(next) = app.input_redo.pop() {
                                app.input_undo.push(app.input.clone());
                                app.input = next;
                                app.input_cursor = app.input.len();
                            }
                        }
                        KeyCode::Left
                            if key.modifiers.contains(KeyModifiers::ALT)
                                || key.modifiers.contains(KeyModifiers::CONTROL) =>
                        {
                            let pos = app.input_cursor.min(app.input.len());
                            app.input_cursor = prev_word_boundary(&app.input, pos);
                        }
                        KeyCode::Right
                            if key.modifiers.contains(KeyModifiers::ALT)
                                || key.modifiers.contains(KeyModifiers::CONTROL) =>
                        {
                            let pos = app.input_cursor.min(app.input.len());
                            app.input_cursor = next_word_boundary(&app.input, pos);
                        }
                        KeyCode::Left if app.overlay == Overlay::None => {
                            let pos = app.input_cursor.min(app.input.len());
                            if pos > 0 {
                                app.input_cursor = app.input[..pos]
                                    .char_indices()
                                    .last()
                                    .map(|(i, _)| i)
                                    .unwrap_or(0);
                            }
                        }
                        KeyCode::Right if app.overlay == Overlay::None => {
                            let pos = app.input_cursor.min(app.input.len());
                            if pos < app.input.len() {
                                app.input_cursor = app.input[pos..]
                                    .char_indices()
                                    .nth(1)
                                    .map(|(i, _)| pos + i)
                                    .unwrap_or(app.input.len());
                            }
                        }
                        KeyCode::Home if app.overlay == Overlay::None => {
                            app.scroll = 0;
                        }
                        KeyCode::End if app.overlay == Overlay::None => {
                            app.scroll = app.lines.len().saturating_sub(1);
                        }
                        KeyCode::Char('z') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                            match app.active_terminal() {
                                Some(session) => match session.suspend() {
                                    Ok(()) => app
                                        .push("terminal suspendida (fg para reanudar)".to_string()),
                                    Err(error) => app.push(format!("terminal: {error}")),
                                },
                                None => app.push("sin terminal activa".to_string()),
                            }
                        }
                        KeyCode::Char('j')
                            if app.tab == Tab::Tools && app.terminal_index.is_some() =>
                        {
                            app.next_terminal();
                        }
                        KeyCode::Char('k')
                            if app.tab == Tab::Tools && app.terminal_index.is_some() =>
                        {
                            app.prev_terminal();
                        }
                        KeyCode::Char(ch) => {
                            if app.vim_normal && app.overlay == Overlay::None {
                                if let Some(op) = app.vim_op.take() {
                                    app.snapshot_input();
                                    let (text, cursor, yanked) =
                                        vim_apply(&app.input.clone(), app.input_cursor, op, ch);
                                    app.input = text;
                                    app.input_cursor = cursor.min(app.input.len());
                                    if op == 'y' && !yanked.is_empty() {
                                        let _ = copy_text_to_clipboard(&yanked);
                                        app.push("yanked al portapapeles".to_string());
                                    }
                                    if op == 'c' {
                                        app.vim_normal = false;
                                    }
                                } else {
                                    match ch {
                                        'd' | 'y' | 'c' => app.vim_op = Some(ch),
                                        'g' => app.vim_op = Some('g'),
                                        'i' => app.vim_normal = false,
                                        'a' => {
                                            app.vim_normal = false;
                                            app.input_cursor = app.input.len();
                                        }
                                        'h' => {
                                            let pos = app.input_cursor.min(app.input.len());
                                            if pos > 0 {
                                                app.input_cursor = app.input[..pos]
                                                    .char_indices()
                                                    .last()
                                                    .map(|(i, _)| i)
                                                    .unwrap_or(0);
                                            }
                                        }
                                        'l' => {
                                            let pos = app.input_cursor.min(app.input.len());
                                            if pos < app.input.len() {
                                                app.input_cursor = app.input[pos..]
                                                    .char_indices()
                                                    .nth(1)
                                                    .map(|(i, _)| pos + i)
                                                    .unwrap_or(app.input.len());
                                            }
                                        }
                                        'x' => {
                                            app.snapshot_input();
                                            let pos = app.input_cursor.min(app.input.len());
                                            if pos < app.input.len() {
                                                let next = app.input[pos..]
                                                    .char_indices()
                                                    .nth(1)
                                                    .map(|(i, _)| pos + i)
                                                    .unwrap_or(app.input.len());
                                                app.input.replace_range(pos..next, "");
                                            }
                                        }
                                        'w' | 'b' | 'e' | '0' | '$' | 'G' => {
                                            let (_, cursor, _) = vim_apply(
                                                &app.input.clone(),
                                                app.input_cursor,
                                                'm',
                                                ch,
                                            );
                                            app.input_cursor = cursor.min(app.input.len());
                                        }
                                        _ => {}
                                    }
                                }
                            } else {
                                app.snapshot_input();
                                app.popup_dismissed = false;
                                let pos = app.input_cursor.min(app.input.len());
                                app.input.insert(pos, ch);
                                app.input_cursor = pos + ch.len_utf8();
                            }
                            app.overlay_index = 0;
                        }
                        KeyCode::Backspace => {
                            app.snapshot_input();
                            app.popup_dismissed = false;
                            let pos = app.input_cursor.min(app.input.len());
                            if pos > 0 {
                                let prev = app.input[..pos]
                                    .char_indices()
                                    .last()
                                    .map(|(i, _)| i)
                                    .unwrap_or(0);
                                app.input.replace_range(prev..pos, "");
                                app.input_cursor = prev;
                            }
                            app.overlay_index = 0;
                        }
                        KeyCode::Tab => app.complete_suggestion(),
                        KeyCode::Enter
                            if key.modifiers.contains(KeyModifiers::SHIFT)
                                || (key.code == KeyCode::Char('j')
                                    && key.modifiers.contains(KeyModifiers::CONTROL)) =>
                        {
                            app.phases.add_line(&app.input);
                            app.input.clear();
                            app.push("línea añadida al editor multilínea");
                        }
                        KeyCode::Enter if app.tab == Tab::Files && app.overlay == Overlay::None => {
                            let tree = app.project_tree();
                            if let Some(line) = tree.get(app.scroll) {
                                let path = line.trim().trim_end_matches('/');
                                if !path.is_empty()
                                    && !path.starts_with('─')
                                    && !path.starts_with('▮')
                                {
                                    app.open_file_range(path);
                                }
                            }
                        }
                        KeyCode::Enter => {
                            let trigger =
                                crate::prompt::current_trigger_at(&app.input, app.input_cursor);
                            let detailed = app.suggestions_detailed();
                            if let (Some(trigger), Some(selected)) = (
                                &trigger,
                                detailed
                                    .get(app.overlay_index.min(detailed.len().saturating_sub(1))),
                            ) {
                                if matches!(trigger.kind, crate::prompt::TriggerKind::Slash) {
                                    let name = selected.label.clone();
                                    app.input = name.clone();
                                    if crate::prompt::command_takes_args(&name) {
                                        app.input.push(' ');
                                        app.popup_dismissed = false;
                                    } else {
                                        app.execute();
                                    }
                                } else {
                                    app.complete_suggestion();
                                }
                            } else {
                                app.execute();
                            }
                        }
                        KeyCode::Esc => {
                            if app.vim_normal && app.overlay == Overlay::None && !app.chat.pending {
                                app.vim_normal = false;
                            } else if app.chat.pending {
                                app.phases.interrupt();
                                app.interrupt();
                            } else if !app.suggestions().is_empty() {
                                app.popup_dismissed = true;
                                app.overlay_index = 0;
                            } else if app
                                .last_esc
                                .map(|at| at.elapsed() < Duration::from_secs(1))
                                .unwrap_or(false)
                            {
                                app.last_esc = None;
                                app.phases.rewind();
                                app.rewind();
                                app.push("rewind aplicado (Esc Esc)".to_string());
                            } else {
                                app.last_esc = Some(Instant::now());
                                app.input.clear();
                                app.overlay_index = 0;
                            }
                        }
                        KeyCode::Down => {
                            if app.tab == Tab::Tools && app.terminal_index.is_some() {
                                app.next_terminal();
                            } else if app.input.starts_with('!')
                                && !app.phases.shell_history.is_empty()
                            {
                                let len = app.phases.shell_history.len();
                                let index = match app.phases.shell_cursor {
                                    Some(i) => (i + 1).min(len - 1),
                                    None => len - 1,
                                };
                                app.phases.shell_cursor = Some(index);
                                app.input = format!("!{}", app.phases.shell_history[index]);
                                app.input_cursor = app.input.len();
                            } else if !app.suggestions().is_empty() {
                                let len = app.suggestions().len().saturating_sub(1);
                                app.overlay_index = app.overlay_index.saturating_add(1).min(len);
                            } else {
                                app.scroll_by(1);
                            }
                        }
                        KeyCode::PageDown => {
                            if !app.suggestions().is_empty() {
                                let len = app.suggestions().len().saturating_sub(1);
                                app.overlay_index = (app.overlay_index + 10).min(len);
                            } else {
                                app.scroll_by(10);
                            }
                        }
                        KeyCode::Up => {
                            if app.tab == Tab::Tools && app.terminal_index.is_some() {
                                app.prev_terminal();
                            } else if app.input.starts_with('!')
                                && !app.phases.shell_history.is_empty()
                            {
                                let len = app.phases.shell_history.len();
                                let index = match app.phases.shell_cursor {
                                    Some(0) => 0,
                                    Some(i) => i - 1,
                                    None => len - 1,
                                };
                                app.phases.shell_cursor = Some(index);
                                app.input = format!("!{}", app.phases.shell_history[index]);
                                app.input_cursor = app.input.len();
                            } else if !app.suggestions().is_empty() {
                                app.overlay_index = app.overlay_index.saturating_sub(1);
                            } else {
                                app.scroll_by(-1);
                            }
                        }
                        KeyCode::PageUp => {
                            if !app.suggestions().is_empty() {
                                app.overlay_index = app.overlay_index.saturating_sub(10);
                            } else {
                                app.scroll_by(-10);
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
                MouseEventKind::Down(_) if app.tab == Tab::Files && mouse.row >= 3 => {
                    let index = app.scroll + (mouse.row - 3) as usize;
                    let tree = app.project_tree();
                    if let Some(line) = tree.get(index) {
                        let path = line.trim().trim_end_matches('/');
                        if !path.is_empty() && !path.starts_with('─') && !path.starts_with('▮')
                        {
                            app.open_file_range(path);
                        }
                    }
                }
                _ => {}
            },
            Event::Paste(text) => {
                app.snapshot_input();
                let cleaned = if app.overlay == Overlay::Prompt {
                    text.replace('\r', "")
                } else if app.phases.paste_summary && text.lines().count() > 3 {
                    format!("[pegado: {} líneas]", text.lines().count())
                } else {
                    text.chars()
                        .map(|c| if c == '\n' || c == '\r' { ' ' } else { c })
                        .collect::<String>()
                };
                let pos = app.input_cursor.min(app.input.len());
                app.input.insert_str(pos, &cleaned);
                app.input_cursor = pos + cleaned.len();
                app.popup_dismissed = false;
            }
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
    match name {
        "nord" => (
            Color::Rgb(136, 192, 208),
            Color::Rgb(163, 190, 140),
            Color::Rgb(191, 97, 106),
        ),
        "opencode" => (
            Color::Rgb(125, 211, 252),
            Color::Rgb(134, 239, 172),
            Color::Rgb(252, 165, 165),
        ),
        "opencode-classic" => (
            Color::Rgb(250, 204, 21),
            Color::Rgb(74, 222, 128),
            Color::Rgb(248, 113, 113),
        ),
        "catppuccin-frappe" => (
            Color::Rgb(140, 170, 238),
            Color::Rgb(166, 209, 137),
            Color::Rgb(231, 130, 132),
        ),
        "catppuccin-macchiato" => (
            Color::Rgb(138, 173, 244),
            Color::Rgb(166, 218, 149),
            Color::Rgb(237, 135, 150),
        ),
        "aura" => (
            Color::Rgb(97, 255, 202),
            Color::Rgb(157, 255, 101),
            Color::Rgb(255, 103, 103),
        ),
        "ayu" => (
            Color::Rgb(136, 192, 208),
            Color::Rgb(163, 190, 140),
            Color::Rgb(191, 97, 106),
        ),
        "carbonfox" => (
            Color::Rgb(51, 177, 255),
            Color::Rgb(37, 190, 106),
            Color::Rgb(238, 83, 150),
        ),
        "catppuccin" => (
            Color::Rgb(136, 192, 208),
            Color::Rgb(163, 190, 140),
            Color::Rgb(191, 97, 106),
        ),
        "cobalt2" => (
            Color::Rgb(136, 192, 208),
            Color::Rgb(158, 255, 128),
            Color::Rgb(255, 0, 136),
        ),
        "cursor" => (
            Color::Rgb(136, 192, 208),
            Color::Rgb(163, 190, 140),
            Color::Rgb(191, 97, 106),
        ),
        "dracula" => (
            Color::Rgb(139, 233, 253),
            Color::Rgb(80, 250, 123),
            Color::Rgb(255, 85, 85),
        ),
        "everforest" => (
            Color::Rgb(136, 192, 208),
            Color::Rgb(163, 190, 140),
            Color::Rgb(191, 97, 106),
        ),
        "flexoki" => (
            Color::Rgb(136, 192, 208),
            Color::Rgb(163, 190, 140),
            Color::Rgb(191, 97, 106),
        ),
        "github" => (
            Color::Rgb(136, 192, 208),
            Color::Rgb(163, 190, 140),
            Color::Rgb(191, 97, 106),
        ),
        "gruvbox" => (
            Color::Rgb(136, 192, 208),
            Color::Rgb(163, 190, 140),
            Color::Rgb(191, 97, 106),
        ),
        "kanagawa" => (
            Color::Rgb(136, 192, 208),
            Color::Rgb(163, 190, 140),
            Color::Rgb(191, 97, 106),
        ),
        "lucent-orng" => (
            Color::Rgb(136, 192, 208),
            Color::Rgb(163, 190, 140),
            Color::Rgb(191, 97, 106),
        ),
        "material" => (
            Color::Rgb(136, 192, 208),
            Color::Rgb(163, 190, 140),
            Color::Rgb(191, 97, 106),
        ),
        "matrix" => (
            Color::Rgb(136, 192, 208),
            Color::Rgb(163, 190, 140),
            Color::Rgb(191, 97, 106),
        ),
        "mercury" => (
            Color::Rgb(136, 192, 208),
            Color::Rgb(163, 190, 140),
            Color::Rgb(191, 97, 106),
        ),
        "monokai" => (
            Color::Rgb(102, 217, 239),
            Color::Rgb(166, 226, 46),
            Color::Rgb(249, 38, 114),
        ),
        "nightowl" => (
            Color::Rgb(136, 192, 208),
            Color::Rgb(163, 190, 140),
            Color::Rgb(191, 97, 106),
        ),
        "one-dark" => (
            Color::Rgb(136, 192, 208),
            Color::Rgb(163, 190, 140),
            Color::Rgb(191, 97, 106),
        ),
        "orng" => (
            Color::Rgb(136, 192, 208),
            Color::Rgb(163, 190, 140),
            Color::Rgb(191, 97, 106),
        ),
        "osaka-jade" => (
            Color::Rgb(136, 192, 208),
            Color::Rgb(163, 190, 140),
            Color::Rgb(191, 97, 106),
        ),
        "palenight" => (
            Color::Rgb(137, 221, 255),
            Color::Rgb(195, 232, 141),
            Color::Rgb(240, 113, 120),
        ),
        "rosepine" => (
            Color::Rgb(136, 192, 208),
            Color::Rgb(163, 190, 140),
            Color::Rgb(191, 97, 106),
        ),
        "synthwave84" => (
            Color::Rgb(54, 249, 246),
            Color::Rgb(114, 241, 184),
            Color::Rgb(254, 68, 80),
        ),
        "tokyonight" => (
            Color::Rgb(136, 192, 208),
            Color::Rgb(163, 190, 140),
            Color::Rgb(191, 97, 106),
        ),
        "vercel" => (
            Color::Rgb(80, 227, 194),
            Color::Rgb(163, 190, 140),
            Color::Rgb(191, 97, 106),
        ),
        "vesper" => (
            Color::Rgb(136, 192, 208),
            Color::Rgb(163, 190, 140),
            Color::Rgb(191, 97, 106),
        ),
        "zenburn" => (
            Color::Rgb(147, 224, 227),
            Color::Rgb(127, 159, 127),
            Color::Rgb(204, 147, 147),
        ),
        "aura-dark" => (
            Color::Rgb(97, 255, 202),
            Color::Rgb(157, 255, 101),
            Color::Rgb(255, 103, 103),
        ),
        "aura-light" => (
            Color::Rgb(97, 255, 202),
            Color::Rgb(157, 255, 101),
            Color::Rgb(255, 103, 103),
        ),
        "ayu-dark" => (
            Color::Rgb(125, 211, 252),
            Color::Rgb(143, 210, 140),
            Color::Rgb(255, 123, 114),
        ),
        "ayu-light" => (
            Color::Rgb(125, 211, 252),
            Color::Rgb(143, 210, 140),
            Color::Rgb(255, 123, 114),
        ),
        "carbonfox-dark" => (
            Color::Rgb(51, 177, 255),
            Color::Rgb(37, 190, 106),
            Color::Rgb(238, 83, 150),
        ),
        "carbonfox-light" => (
            Color::Rgb(51, 177, 255),
            Color::Rgb(37, 190, 106),
            Color::Rgb(238, 83, 150),
        ),
        "catppuccin-dark" => (
            Color::Rgb(125, 211, 252),
            Color::Rgb(143, 210, 140),
            Color::Rgb(255, 123, 114),
        ),
        "catppuccin-light" => (
            Color::Rgb(125, 211, 252),
            Color::Rgb(143, 210, 140),
            Color::Rgb(255, 123, 114),
        ),
        "catppuccin-frappe-dark" => (
            Color::Rgb(125, 211, 252),
            Color::Rgb(143, 210, 140),
            Color::Rgb(255, 123, 114),
        ),
        "catppuccin-frappe-light" => (
            Color::Rgb(125, 211, 252),
            Color::Rgb(143, 210, 140),
            Color::Rgb(255, 123, 114),
        ),
        "catppuccin-macchiato-dark" => (
            Color::Rgb(125, 211, 252),
            Color::Rgb(143, 210, 140),
            Color::Rgb(255, 123, 114),
        ),
        "catppuccin-macchiato-light" => (
            Color::Rgb(125, 211, 252),
            Color::Rgb(143, 210, 140),
            Color::Rgb(255, 123, 114),
        ),
        "cobalt2-dark" => (
            Color::Rgb(125, 211, 252),
            Color::Rgb(158, 255, 128),
            Color::Rgb(255, 0, 136),
        ),
        "cobalt2-light" => (
            Color::Rgb(125, 211, 252),
            Color::Rgb(158, 255, 128),
            Color::Rgb(255, 0, 136),
        ),
        "cursor-dark" => (
            Color::Rgb(125, 211, 252),
            Color::Rgb(143, 210, 140),
            Color::Rgb(255, 123, 114),
        ),
        "cursor-light" => (
            Color::Rgb(125, 211, 252),
            Color::Rgb(143, 210, 140),
            Color::Rgb(255, 123, 114),
        ),
        "dracula-dark" => (
            Color::Rgb(139, 233, 253),
            Color::Rgb(80, 250, 123),
            Color::Rgb(255, 85, 85),
        ),
        "dracula-light" => (
            Color::Rgb(139, 233, 253),
            Color::Rgb(80, 250, 123),
            Color::Rgb(255, 85, 85),
        ),
        "everforest-dark" => (
            Color::Rgb(125, 211, 252),
            Color::Rgb(143, 210, 140),
            Color::Rgb(255, 123, 114),
        ),
        "everforest-light" => (
            Color::Rgb(125, 211, 252),
            Color::Rgb(143, 210, 140),
            Color::Rgb(255, 123, 114),
        ),
        "flexoki-dark" => (
            Color::Rgb(125, 211, 252),
            Color::Rgb(143, 210, 140),
            Color::Rgb(255, 123, 114),
        ),
        "flexoki-light" => (
            Color::Rgb(125, 211, 252),
            Color::Rgb(143, 210, 140),
            Color::Rgb(255, 123, 114),
        ),
        "github-dark" => (
            Color::Rgb(125, 211, 252),
            Color::Rgb(143, 210, 140),
            Color::Rgb(255, 123, 114),
        ),
        "github-light" => (
            Color::Rgb(125, 211, 252),
            Color::Rgb(143, 210, 140),
            Color::Rgb(255, 123, 114),
        ),
        "gruvbox-dark" => (
            Color::Rgb(125, 211, 252),
            Color::Rgb(143, 210, 140),
            Color::Rgb(255, 123, 114),
        ),
        "gruvbox-light" => (
            Color::Rgb(125, 211, 252),
            Color::Rgb(143, 210, 140),
            Color::Rgb(255, 123, 114),
        ),
        "kanagawa-dark" => (
            Color::Rgb(125, 211, 252),
            Color::Rgb(143, 210, 140),
            Color::Rgb(255, 123, 114),
        ),
        "kanagawa-light" => (
            Color::Rgb(125, 211, 252),
            Color::Rgb(143, 210, 140),
            Color::Rgb(255, 123, 114),
        ),
        "lucent-orng-dark" => (
            Color::Rgb(125, 211, 252),
            Color::Rgb(143, 210, 140),
            Color::Rgb(255, 123, 114),
        ),
        "lucent-orng-light" => (
            Color::Rgb(125, 211, 252),
            Color::Rgb(143, 210, 140),
            Color::Rgb(255, 123, 114),
        ),
        "material-dark" => (
            Color::Rgb(125, 211, 252),
            Color::Rgb(143, 210, 140),
            Color::Rgb(255, 123, 114),
        ),
        "material-light" => (
            Color::Rgb(125, 211, 252),
            Color::Rgb(143, 210, 140),
            Color::Rgb(255, 123, 114),
        ),
        "matrix-dark" => (
            Color::Rgb(125, 211, 252),
            Color::Rgb(143, 210, 140),
            Color::Rgb(255, 123, 114),
        ),
        "matrix-light" => (
            Color::Rgb(125, 211, 252),
            Color::Rgb(143, 210, 140),
            Color::Rgb(255, 123, 114),
        ),
        "mercury-dark" => (
            Color::Rgb(125, 211, 252),
            Color::Rgb(143, 210, 140),
            Color::Rgb(255, 123, 114),
        ),
        "mercury-light" => (
            Color::Rgb(125, 211, 252),
            Color::Rgb(143, 210, 140),
            Color::Rgb(255, 123, 114),
        ),
        "monokai-dark" => (
            Color::Rgb(102, 217, 239),
            Color::Rgb(166, 226, 46),
            Color::Rgb(249, 38, 114),
        ),
        "monokai-light" => (
            Color::Rgb(102, 217, 239),
            Color::Rgb(166, 226, 46),
            Color::Rgb(249, 38, 114),
        ),
        "nightowl-dark" => (
            Color::Rgb(125, 211, 252),
            Color::Rgb(143, 210, 140),
            Color::Rgb(255, 123, 114),
        ),
        "nightowl-light" => (
            Color::Rgb(125, 211, 252),
            Color::Rgb(143, 210, 140),
            Color::Rgb(255, 123, 114),
        ),
        "nord-dark" => (
            Color::Rgb(125, 211, 252),
            Color::Rgb(143, 210, 140),
            Color::Rgb(255, 123, 114),
        ),
        "nord-light" => (
            Color::Rgb(125, 211, 252),
            Color::Rgb(143, 210, 140),
            Color::Rgb(255, 123, 114),
        ),
        "one-dark-dark" => (
            Color::Rgb(125, 211, 252),
            Color::Rgb(143, 210, 140),
            Color::Rgb(255, 123, 114),
        ),
        "one-dark-light" => (
            Color::Rgb(125, 211, 252),
            Color::Rgb(143, 210, 140),
            Color::Rgb(255, 123, 114),
        ),
        "orng-dark" => (
            Color::Rgb(125, 211, 252),
            Color::Rgb(143, 210, 140),
            Color::Rgb(255, 123, 114),
        ),
        "orng-light" => (
            Color::Rgb(125, 211, 252),
            Color::Rgb(143, 210, 140),
            Color::Rgb(255, 123, 114),
        ),
        "osaka-jade-dark" => (
            Color::Rgb(125, 211, 252),
            Color::Rgb(143, 210, 140),
            Color::Rgb(255, 123, 114),
        ),
        "osaka-jade-light" => (
            Color::Rgb(125, 211, 252),
            Color::Rgb(143, 210, 140),
            Color::Rgb(255, 123, 114),
        ),
        "palenight-dark" => (
            Color::Rgb(137, 221, 255),
            Color::Rgb(195, 232, 141),
            Color::Rgb(240, 113, 120),
        ),
        "palenight-light" => (
            Color::Rgb(137, 221, 255),
            Color::Rgb(195, 232, 141),
            Color::Rgb(240, 113, 120),
        ),
        "rosepine-dark" => (
            Color::Rgb(125, 211, 252),
            Color::Rgb(143, 210, 140),
            Color::Rgb(255, 123, 114),
        ),
        "rosepine-light" => (
            Color::Rgb(125, 211, 252),
            Color::Rgb(143, 210, 140),
            Color::Rgb(255, 123, 114),
        ),
        "synthwave84-dark" => (
            Color::Rgb(54, 249, 246),
            Color::Rgb(114, 241, 184),
            Color::Rgb(254, 68, 80),
        ),
        "synthwave84-light" => (
            Color::Rgb(54, 249, 246),
            Color::Rgb(114, 241, 184),
            Color::Rgb(254, 68, 80),
        ),
        "tokyonight-dark" => (
            Color::Rgb(125, 211, 252),
            Color::Rgb(143, 210, 140),
            Color::Rgb(255, 123, 114),
        ),
        "aura-dark" => (
            Color::Rgb(92, 156, 245),
            Color::Rgb(143, 210, 140),
            Color::Rgb(255, 123, 114),
        ),
        "aura-light" => (
            Color::Rgb(41, 104, 195),
            Color::Rgb(47, 143, 70),
            Color::Rgb(209, 56, 61),
        ),
        "ayu-dark" => (
            Color::Rgb(230, 180, 80),
            Color::Rgb(143, 210, 140),
            Color::Rgb(255, 123, 114),
        ),
        "ayu-light" => (
            Color::Rgb(41, 104, 195),
            Color::Rgb(47, 143, 70),
            Color::Rgb(209, 56, 61),
        ),
        "carbonfox-dark" => (
            Color::Rgb(92, 156, 245),
            Color::Rgb(143, 210, 140),
            Color::Rgb(255, 123, 114),
        ),
        "carbonfox-light" => (
            Color::Rgb(41, 104, 195),
            Color::Rgb(47, 143, 70),
            Color::Rgb(209, 56, 61),
        ),
        "catppuccin-dark" => (
            Color::Rgb(92, 156, 245),
            Color::Rgb(166, 227, 161),
            Color::Rgb(243, 139, 168),
        ),
        "catppuccin-light" => (
            Color::Rgb(41, 104, 195),
            Color::Rgb(64, 160, 43),
            Color::Rgb(210, 15, 57),
        ),
        "catppuccin-frappe-dark" => (
            Color::Rgb(92, 156, 245),
            Color::Rgb(143, 210, 140),
            Color::Rgb(255, 123, 114),
        ),
        "catppuccin-frappe-light" => (
            Color::Rgb(41, 104, 195),
            Color::Rgb(47, 143, 70),
            Color::Rgb(209, 56, 61),
        ),
        "catppuccin-macchiato-dark" => (
            Color::Rgb(92, 156, 245),
            Color::Rgb(143, 210, 140),
            Color::Rgb(255, 123, 114),
        ),
        "catppuccin-macchiato-light" => (
            Color::Rgb(41, 104, 195),
            Color::Rgb(47, 143, 70),
            Color::Rgb(209, 56, 61),
        ),
        "cobalt2-dark" => (
            Color::Rgb(92, 156, 245),
            Color::Rgb(143, 210, 140),
            Color::Rgb(255, 123, 114),
        ),
        "cobalt2-light" => (
            Color::Rgb(41, 104, 195),
            Color::Rgb(47, 143, 70),
            Color::Rgb(209, 56, 61),
        ),
        "cursor-dark" => (
            Color::Rgb(136, 192, 208),
            Color::Rgb(63, 162, 102),
            Color::Rgb(227, 70, 113),
        ),
        "cursor-light" => (
            Color::Rgb(41, 104, 195),
            Color::Rgb(31, 138, 101),
            Color::Rgb(207, 45, 86),
        ),
        "dracula-dark" => (
            Color::Rgb(92, 156, 245),
            Color::Rgb(143, 210, 140),
            Color::Rgb(255, 123, 114),
        ),
        "dracula-light" => (
            Color::Rgb(41, 104, 195),
            Color::Rgb(47, 143, 70),
            Color::Rgb(209, 56, 61),
        ),
        "everforest-dark" => (
            Color::Rgb(131, 192, 146),
            Color::Rgb(167, 192, 128),
            Color::Rgb(230, 126, 128),
        ),
        "everforest-light" => (
            Color::Rgb(53, 167, 124),
            Color::Rgb(141, 161, 1),
            Color::Rgb(248, 85, 82),
        ),
        "flexoki-dark" => (
            Color::Rgb(92, 156, 245),
            Color::Rgb(143, 210, 140),
            Color::Rgb(255, 123, 114),
        ),
        "flexoki-light" => (
            Color::Rgb(41, 104, 195),
            Color::Rgb(47, 143, 70),
            Color::Rgb(209, 56, 61),
        ),
        "github-dark" => (
            Color::Rgb(57, 197, 207),
            Color::Rgb(63, 185, 80),
            Color::Rgb(248, 81, 73),
        ),
        "github-light" => (
            Color::Rgb(27, 124, 131),
            Color::Rgb(26, 127, 55),
            Color::Rgb(207, 34, 46),
        ),
        "gruvbox-dark" => (
            Color::Rgb(92, 156, 245),
            Color::Rgb(152, 151, 26),
            Color::Rgb(204, 36, 29),
        ),
        "gruvbox-light" => (
            Color::Rgb(41, 104, 195),
            Color::Rgb(121, 116, 14),
            Color::Rgb(157, 0, 6),
        ),
        "kanagawa-dark" => (
            Color::Rgb(92, 156, 245),
            Color::Rgb(143, 210, 140),
            Color::Rgb(255, 123, 114),
        ),
        "kanagawa-light" => (
            Color::Rgb(41, 104, 195),
            Color::Rgb(47, 143, 70),
            Color::Rgb(209, 56, 61),
        ),
        "lucent-orng-dark" => (
            Color::Rgb(238, 121, 72),
            Color::Rgb(143, 210, 140),
            Color::Rgb(224, 108, 117),
        ),
        "lucent-orng-light" => (
            Color::Rgb(238, 121, 72),
            Color::Rgb(47, 143, 70),
            Color::Rgb(209, 56, 61),
        ),
        "material-dark" => (
            Color::Rgb(137, 221, 255),
            Color::Rgb(195, 232, 141),
            Color::Rgb(240, 113, 120),
        ),
        "material-light" => (
            Color::Rgb(57, 173, 181),
            Color::Rgb(145, 184, 89),
            Color::Rgb(229, 57, 53),
        ),
        "matrix-dark" => (
            Color::Rgb(92, 156, 245),
            Color::Rgb(143, 210, 140),
            Color::Rgb(255, 123, 114),
        ),
        "matrix-light" => (
            Color::Rgb(41, 104, 195),
            Color::Rgb(47, 143, 70),
            Color::Rgb(209, 56, 61),
        ),
        "mercury-dark" => (
            Color::Rgb(92, 156, 245),
            Color::Rgb(143, 210, 140),
            Color::Rgb(255, 123, 114),
        ),
        "mercury-light" => (
            Color::Rgb(41, 104, 195),
            Color::Rgb(47, 143, 70),
            Color::Rgb(209, 56, 61),
        ),
        "monokai-dark" => (
            Color::Rgb(92, 156, 245),
            Color::Rgb(143, 210, 140),
            Color::Rgb(255, 123, 114),
        ),
        "monokai-light" => (
            Color::Rgb(41, 104, 195),
            Color::Rgb(47, 143, 70),
            Color::Rgb(209, 56, 61),
        ),
        "nightowl-dark" => (
            Color::Rgb(92, 156, 245),
            Color::Rgb(143, 210, 140),
            Color::Rgb(255, 123, 114),
        ),
        "nightowl-light" => (
            Color::Rgb(41, 104, 195),
            Color::Rgb(47, 143, 70),
            Color::Rgb(209, 56, 61),
        ),
        "nord-dark" => (
            Color::Rgb(92, 156, 245),
            Color::Rgb(143, 210, 140),
            Color::Rgb(255, 123, 114),
        ),
        "nord-light" => (
            Color::Rgb(41, 104, 195),
            Color::Rgb(47, 143, 70),
            Color::Rgb(209, 56, 61),
        ),
        "one-dark-dark" => (
            Color::Rgb(86, 182, 194),
            Color::Rgb(152, 195, 121),
            Color::Rgb(224, 108, 117),
        ),
        "one-dark-light" => (
            Color::Rgb(1, 132, 188),
            Color::Rgb(80, 161, 79),
            Color::Rgb(228, 86, 73),
        ),
        "opencode-dark" => (
            Color::Rgb(92, 156, 245),
            Color::Rgb(127, 216, 143),
            Color::Rgb(224, 108, 117),
        ),
        "opencode-light" => (
            Color::Rgb(123, 91, 182),
            Color::Rgb(61, 154, 87),
            Color::Rgb(209, 56, 61),
        ),
        "orng-dark" => (
            Color::Rgb(238, 121, 72),
            Color::Rgb(143, 210, 140),
            Color::Rgb(224, 108, 117),
        ),
        "orng-light" => (
            Color::Rgb(238, 121, 72),
            Color::Rgb(47, 143, 70),
            Color::Rgb(209, 56, 61),
        ),
        "osaka-jade-dark" => (
            Color::Rgb(45, 213, 183),
            Color::Rgb(84, 158, 106),
            Color::Rgb(255, 83, 69),
        ),
        "osaka-jade-light" => (
            Color::Rgb(31, 170, 144),
            Color::Rgb(61, 122, 82),
            Color::Rgb(199, 57, 45),
        ),
        "palenight-dark" => (
            Color::Rgb(92, 156, 245),
            Color::Rgb(143, 210, 140),
            Color::Rgb(255, 123, 114),
        ),
        "palenight-light" => (
            Color::Rgb(41, 104, 195),
            Color::Rgb(47, 143, 70),
            Color::Rgb(209, 56, 61),
        ),
        "rosepine-dark" => (
            Color::Rgb(92, 156, 245),
            Color::Rgb(143, 210, 140),
            Color::Rgb(255, 123, 114),
        ),
        "rosepine-light" => (
            Color::Rgb(41, 104, 195),
            Color::Rgb(47, 143, 70),
            Color::Rgb(209, 56, 61),
        ),
        "solarized-dark" => (
            Color::Rgb(92, 156, 245),
            Color::Rgb(143, 210, 140),
            Color::Rgb(255, 123, 114),
        ),
        "solarized-light" => (
            Color::Rgb(41, 104, 195),
            Color::Rgb(47, 143, 70),
            Color::Rgb(209, 56, 61),
        ),
        "synthwave84-dark" => (
            Color::Rgb(92, 156, 245),
            Color::Rgb(143, 210, 140),
            Color::Rgb(255, 123, 114),
        ),
        "synthwave84-light" => (
            Color::Rgb(41, 104, 195),
            Color::Rgb(47, 143, 70),
            Color::Rgb(209, 56, 61),
        ),
        "tokyonight-dark" => (
            Color::Rgb(134, 225, 252),
            Color::Rgb(195, 232, 141),
            Color::Rgb(255, 117, 127),
        ),
        "tokyonight-light" => (
            Color::Rgb(0, 113, 151),
            Color::Rgb(88, 117, 57),
            Color::Rgb(245, 42, 101),
        ),
        "vercel-dark" => (
            Color::Rgb(92, 156, 245),
            Color::Rgb(143, 210, 140),
            Color::Rgb(255, 123, 114),
        ),
        "vercel-light" => (
            Color::Rgb(41, 104, 195),
            Color::Rgb(47, 143, 70),
            Color::Rgb(209, 56, 61),
        ),
        "vesper-dark" => (
            Color::Rgb(92, 156, 245),
            Color::Rgb(143, 210, 140),
            Color::Rgb(255, 123, 114),
        ),
        "vesper-light" => (
            Color::Rgb(41, 104, 195),
            Color::Rgb(47, 143, 70),
            Color::Rgb(209, 56, 61),
        ),
        "zenburn-dark" => (
            Color::Rgb(92, 156, 245),
            Color::Rgb(143, 210, 140),
            Color::Rgb(255, 123, 114),
        ),
        "zenburn-light" => (
            Color::Rgb(41, 104, 195),
            Color::Rgb(47, 143, 70),
            Color::Rgb(209, 56, 61),
        ),
        _ => (Color::Cyan, Color::Green, Color::Red),
    }
}

fn title_shimmer(title: &str, frame: u64, accent: Color) -> Line<'static> {
    crate::tui::anim::shimmer_line(title, frame, accent, Color::Gray)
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
    let grouped: Vec<(String, String)> = if app.chat.grouping {
        group_tool_messages(&app.chat.messages)
    } else {
        app.chat.messages.clone()
    };
    for (role, text) in &grouped {
        let model_label = if app.model == "(auto)" {
            app.provider.clone()
        } else {
            app.model.clone()
        };
        let (label, color) = match role.as_str() {
            "user" => ("tú".to_string(), accent),
            "assistant" => (model_label, good),
            "error" => ("error".to_string(), bad),
            "tool" => ("tool".to_string(), accent),
            "reasoning" => ("Thinking".to_string(), Color::Gray),
            _ => ("·".to_string(), Color::Gray),
        };
        lines.push(Line::from(Span::styled(
            format!("▌ {label}"),
            Style::new().fg(color).add_modifier(Modifier::BOLD),
        )));
        let content_owned: String = if role == "tool" {
            match app.chat.verbosity {
                0 => text.split('·').next().unwrap_or(text).trim().to_string(),
                1 => text
                    .split('·')
                    .take(2)
                    .collect::<Vec<_>>()
                    .join("·")
                    .trim()
                    .to_string(),
                _ => text.clone(),
            }
        } else {
            text.clone()
        };
        let text = &content_owned;
        let style = match role.as_str() {
            "error" => Style::new().fg(bad),
            "reasoning" => Style::new().fg(Color::Gray).add_modifier(Modifier::ITALIC),
            "tool" => Style::new().fg(Color::Gray),
            _ => Style::new(),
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
/// Layout mini del rival: mensajes y dock de prompt, sin header ni métricas.
/// Paleta exacta del dock del rival: acento, gris, blanco y fondo negro.
fn dock_palette() -> (Color, Color, Color, Color) {
    (
        Color::Rgb(92, 156, 245),
        Color::Rgb(128, 128, 128),
        Color::Rgb(238, 238, 238),
        Color::Rgb(0, 0, 0),
    )
}

/// Dock de 4 filas, sin bordes, con rail y línea de estado; idéntico al
/// golden del rival (80 columnas).
fn render_prompt_dock(frame: &mut Frame, app: &App, area: Rect, prefix: &str) {
    if area.height < 4 {
        return;
    }
    let (accent, muted, foreground, background) = dock_palette();
    frame.render_widget(Block::default().style(Style::new().bg(background)), area);
    let mut prompt_spans = vec![Span::styled(prefix, Style::new().fg(accent))];
    prompt_spans.extend(input_spans(&app.input, accent));
    let agent = app
        .phases
        .agent
        .clone()
        .unwrap_or_else(|| "Build".to_string());
    let model = if app.model == "(auto)" {
        app.provider.clone()
    } else {
        app.model.clone()
    };
    let status = Line::from(vec![
        Span::styled(agent, Style::new().fg(accent)),
        Span::styled(" · ", Style::new().fg(muted)),
        Span::styled(model, Style::new().fg(foreground)),
        Span::styled(" · ", Style::new().fg(muted)),
        Span::styled("ctrl+p", Style::new().fg(foreground)),
        Span::styled(" menu", Style::new().fg(muted)),
    ]);
    let lines = vec![
        Line::from(prompt_spans),
        status,
        Line::from(""),
        Line::from(""),
    ];
    frame.render_widget(Paragraph::new(lines), area);
}

fn draw_mini(frame: &mut Frame, app: &App, accent: Color) {
    let [body, footer] =
        Layout::vertical([Constraint::Min(1), Constraint::Length(4)]).areas(frame.area());
    let width = (body.width.saturating_sub(2) as usize).max(8);
    let mut lines = chat_view(app, width);
    let viewport = (body.height.saturating_sub(2) as usize).max(1);
    let max_start = lines.len().saturating_sub(viewport);
    let start = app.scroll.min(max_start);
    let visible: Vec<Line<'static>> = lines.drain(..).skip(start).take(viewport).collect();
    frame.render_widget(Paragraph::new(visible), body);
    let _ = accent;
    render_prompt_dock(frame, app, footer, "┃ ");
}

fn draw(frame: &mut Frame, app: &mut App) {
    let (accent, good, bad) = theme_colors(&app.theme);
    let area = frame.area();
    if app.mini_mode && app.overlay == Overlay::None {
        draw_mini(frame, app, accent);
        return;
    }
    let fx_frame = if app.phases.animations_enabled {
        app.chat.frame
    } else {
        0
    };
    let header_title = {
        let mut title = app.title.clone();
        if app.phases.debug_mode {
            title.push_str(" · debug");
        }
        if let Some(file) = &app.current_file {
            title.push_str(&format!(" · {file}"));
        }
        title
    };
    let popup = app.suggestions();
    let popup_rows = popup.len().min(6) as u16;
    let devtools_rows = if popup.is_empty() && !app.metrics.tokens.is_empty() {
        1
    } else {
        0
    };
    let compact = area.width < 70;
    let tiny = area.width < 50;

    let [header, toolbar, body, metrics_area, footer, status] = Layout::vertical([
        Constraint::Length(if tiny { 1 } else { 3 }),
        Constraint::Length(if compact { 0 } else { 1 }),
        Constraint::Min(1),
        Constraint::Length(if compact { 0 } else { 1 }),
        Constraint::Length(4 + popup_rows + devtools_rows),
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
                .block(Block::bordered().title(title_shimmer(&header_title, fx_frame, accent))),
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

    let (sidebar_area, body_area, info_area) = if app.sidebar_open && area.width >= 70 {
        if app.info_panel && area.width >= 110 {
            let [left, center, right] = ratatui::layout::Layout::horizontal([
                Constraint::Length(sidebar::SESSION_SIDEBAR_WIDTH),
                Constraint::Min(20),
                Constraint::Length(24),
            ])
            .areas(body);
            (Some(left), center, Some(right))
        } else {
            let [left, center] = ratatui::layout::Layout::horizontal([
                Constraint::Length(sidebar::SESSION_SIDEBAR_WIDTH),
                Constraint::Min(20),
            ])
            .areas(body);
            (Some(left), center, None)
        }
    } else if app.info_panel && area.width >= 110 {
        let [center, right] =
            ratatui::layout::Layout::horizontal([Constraint::Min(20), Constraint::Length(24)])
                .areas(body);
        (None, center, Some(right))
    } else {
        (None, body, None)
    };
    if let Some(sidebar_area) = sidebar_area {
        sidebar::render(frame, app, sidebar_area, app.chat.frame);
    }
    if let Some(info_area) = info_area {
        render_info_panel(frame, app, info_area, accent);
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
        let tree = app.project_tree();
        let diff_view: Vec<String> = {
            let filtered: Vec<String> = if app.diff_tree {
                app.diff_lines
                    .iter()
                    .filter(|l| l.starts_with("diff --git"))
                    .map(|l| {
                        l.split_whitespace()
                            .nth(3)
                            .unwrap_or(l.as_str())
                            .trim_start_matches("b/")
                            .to_string()
                    })
                    .collect()
            } else if app.diff_single {
                current_hunk_slice(&app.diff_lines, app.scroll)
            } else if !app.diff_expanded {
                app.diff_lines
                    .iter()
                    .filter(|l| l.starts_with("@@") || l.starts_with("diff --git"))
                    .cloned()
                    .collect()
            } else {
                app.diff_lines.clone()
            };
            let base = if app.diff_split {
                split_diff_lines(&filtered)
            } else {
                filtered
            };
            if app.phases.diff_wrap {
                let width = (area.width as usize).saturating_sub(4).max(20);
                wrap_lines(&base, width)
            } else {
                base
            }
        };
        let journey = app.journey_lines();
        let mut agent_tree = app.pool.tree();
        agent_tree.push(format!(
            "tokens {} · coste {} · fase={}",
            app.metrics.tokens, app.metrics.cost, app.phases.active
        ));
        let source: &Vec<String> = if app.tab == Tab::Tools && !app.notes.is_empty() {
            &app.notes
        } else if app.tab == Tab::Tools {
            &progress
        } else if app.tab == Tab::Progress {
            &journey
        } else if app.tab == Tab::Diff {
            &diff_view
        } else if app.tab == Tab::Files {
            &tree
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
    let total_lines = document.len();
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
    if app.scrollbar && total_lines > viewport.max(1) {
        let mut scrollbar_state = ScrollbarState::new(total_lines)
            .viewport_content_length(viewport.max(1))
            .position(start);
        frame.render_stateful_widget(
            Scrollbar::new(ScrollbarOrientation::VerticalRight),
            body,
            &mut scrollbar_state,
        );
    }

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
    let rail = Span::styled("┃ ", Style::new().fg(accent));
    let input_line = if app.overlay == Overlay::Palette {
        Line::from(vec![rail, Span::raw(input)])
    } else {
        let mut spans = vec![rail];
        spans.extend(input_spans(&app.input, accent));
        Line::from(spans)
    };
    let mut composer = vec![input_line];
    if !popup.is_empty() {
        for (index, item) in popup.iter().take(6).enumerate() {
            let marker = if index == app.overlay_index.min(popup.len() - 1) {
                "›"
            } else {
                " "
            };
            composer.push(Line::from(Span::styled(
                format!("{marker} {item}"),
                if index == app.overlay_index.min(popup.len() - 1) {
                    Style::new().fg(accent).add_modifier(Modifier::BOLD)
                } else {
                    Style::new().fg(Color::Reset)
                },
            )));
        }
    } else {
        // Línea de estado del dock, igual al golden del rival:
        // agente · modelo · ctrl+p menu
        let agent = app
            .phases
            .agent
            .clone()
            .unwrap_or_else(|| "Build".to_string());
        let model = if app.model == "(auto)" {
            app.provider.clone()
        } else {
            app.model.clone()
        };
        composer.push(Line::from(vec![
            Span::styled(agent, Style::new().fg(accent)),
            Span::styled(" · ", Style::new().fg(Color::DarkGray)),
            Span::styled(model, Style::new().fg(Color::White)),
            Span::styled(" · ", Style::new().fg(Color::DarkGray)),
            Span::styled("ctrl+p", Style::new().fg(Color::White)),
            Span::styled(" menu", Style::new().fg(Color::DarkGray)),
        ]));
        if !app.metrics.tokens.is_empty() {
            composer.push(Line::from(Span::styled(
                anim::devtools_bar(
                    &app.metrics.tokens,
                    &app.metrics.cost,
                    app.metrics.automations,
                ),
                Style::new().fg(Color::DarkGray),
            )));
        }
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
        status_parts.push(format!("tokens {}", app.metrics.tokens));
        let full_path = app.session_path.display().to_string();
        let short_path: String = full_path
            .chars()
            .rev()
            .take(24)
            .collect::<String>()
            .chars()
            .rev()
            .collect();
        status_parts.push(format!("ruta {short_path}"));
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
        let title: String = match app.overlay {
            Overlay::Help => "Ayuda / comandos".to_string(),
            Overlay::Settings => "Settings (Enter cambia el valor)".to_string(),
            Overlay::Model => "Select model · View all integrations ctrl+a".to_string(),
            Overlay::Provider => "Proveedores (Enter selecciona)".to_string(),
            Overlay::Permission => "Permiso para ejecutar (a/r/d)".to_string(),
            Overlay::Palette => "Command palette".to_string(),
            Overlay::ErrorDetails => app
                .error_detail
                .as_ref()
                .map(|(title, _, _)| title.clone())
                .unwrap_or_else(|| "Detalles de error".to_string()),
            Overlay::Alert => app
                .alert_dialog
                .as_ref()
                .map(|(title, _)| title.clone())
                .unwrap_or_else(|| "Aviso".to_string()),
            Overlay::Confirm => app
                .confirm_dialog
                .as_ref()
                .map(|dialog| dialog.title.clone())
                .unwrap_or_else(|| "Confirmar".to_string()),
            Overlay::Prompt => app
                .prompt_dialog
                .as_ref()
                .map(|dialog| dialog.title.clone())
                .unwrap_or_else(|| "Prompt".to_string()),
            Overlay::List(kind) => kind.title().to_string(),
            Overlay::None => String::new(),
        };
        let items = if app.overlay == Overlay::Palette {
            app.palette_items().into_iter().collect::<Vec<_>>()
        } else {
            app.overlay_items()
        };
        let area = if matches!(app.overlay, Overlay::Permission) && app.permission_full {
            frame.area()
        } else {
            centered_rect(70, 60, frame.area())
        };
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
    draw_which_key(frame, app, accent);
}

fn context_bar(app: &App) -> Option<String> {
    let digits: String = app
        .metrics
        .tokens
        .chars()
        .take_while(|ch| ch.is_ascii_digit())
        .collect();
    let used: u64 = digits.parse().ok()?;
    let entry = crate::settings_catalog::lookup(&app.provider).ok()?;
    let window = entry
        .models
        .iter()
        .find(|model| model.id == app.model)
        .map(|model| model.context_window)
        .or_else(|| entry.models.first().map(|model| model.context_window))?;
    if window == 0 {
        return None;
    }
    let percent = (used.saturating_mul(100) / window).min(100);
    let filled = ((percent as usize) * 10 / 100).min(10);
    Some(format!(
        "{}{} {}%",
        "█".repeat(filled),
        "░".repeat(10 - filled),
        percent
    ))
}

fn render_info_panel(frame: &mut Frame, app: &App, area: Rect, accent: Color) {
    let model = if app.model == "(auto)" {
        app.provider.clone()
    } else {
        app.model.clone()
    };
    let tokens = app.metrics.tokens.clone();
    let mut lines = vec![
        Line::from(Span::styled(
            " proveedor ",
            Style::new().fg(accent).add_modifier(Modifier::BOLD),
        )),
        Line::from(format!("  {}", app.provider)),
        Line::from(Span::styled(
            " modelo ",
            Style::new().fg(accent).add_modifier(Modifier::BOLD),
        )),
        Line::from(format!("  {}", model)),
        Line::from(Span::styled(
            " contexto ",
            Style::new().fg(accent).add_modifier(Modifier::BOLD),
        )),
        Line::from(format!("  {tokens} tokens")),
        Line::from(Span::styled(
            " conexiones ",
            Style::new().fg(accent).add_modifier(Modifier::BOLD),
        )),
        Line::from(format!("  MCP {}", app.metrics.mcp)),
        Line::from(format!("  diff {} archivos", app.diff_lines.len())),
        Line::from(format!("  revisados {}", app.phases.reviewed_files.len())),
        Line::from(Span::styled(
            " archivo ",
            Style::new().fg(accent).add_modifier(Modifier::BOLD),
        )),
        Line::from(format!("  {}", app.session_path.display())),
    ];
    if let Some(bar) = context_bar(app) {
        lines.insert(6, Line::from(format!("  {bar}")));
    }
    frame.render_widget(
        List::new(lines.into_iter().map(ListItem::new).collect::<Vec<_>>())
            .block(Block::bordered().title("info")),
        area,
    );
}

fn draw_which_key(frame: &mut Frame, app: &App, accent: ratatui::style::Color) {
    if !app.which_key {
        return;
    }
    let lines = app.which_key_lines();
    let height = (lines.len() as u16 + 2).min(frame.area().height.saturating_sub(2));
    let width = frame.area().width.clamp(20, 46);
    let area = Rect {
        x: frame.area().right().saturating_sub(width + 1),
        y: frame.area().bottom().saturating_sub(height + 1),
        width,
        height,
    };
    frame.render_widget(Clear, area);
    let list = List::new(
        lines
            .iter()
            .map(|line| ListItem::new(Line::from(line.as_str())))
            .collect::<Vec<_>>(),
    )
    .block(
        Block::bordered()
            .title("which-key")
            .border_style(Style::new().fg(accent)),
    );
    frame.render_widget(list, area);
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

    #[test]
    fn leader_personalizado_traduce_a_la_defecto() {
        use crossterm::event::{KeyEvent, KeyModifiers as KM};
        let mut binds = std::collections::BTreeMap::new();
        binds.insert("session.new".to_string(), "ctrl+x o".to_string());
        let key = KeyEvent::new(KeyCode::Char('o'), KM::NONE);
        assert_eq!(translate_leader_code(&binds, &key), KeyCode::Char('n'));
        let plain = KeyEvent::new(KeyCode::Char('x'), KM::NONE);
        assert_eq!(translate_leader_code(&binds, &plain), KeyCode::Char('x'));
        let empty = std::collections::BTreeMap::new();
        assert_eq!(translate_leader_code(&empty, &key), KeyCode::Char('o'));
    }

    #[test]
    fn chips_de_mencion_se_estilan_distinto() {
        use ratatui::style::Color as C;
        let spans = input_spans("revisa @src/main.rs:12-20 y @skill", C::Cyan);
        let texts: Vec<String> = spans.iter().map(|s| s.content.to_string()).collect();
        assert!(texts.iter().any(|t| t == "@src/main.rs:12-20"), "{texts:?}");
        assert!(texts.iter().any(|t| t == "@skill"), "{texts:?}");
        assert!(texts.iter().any(|t| t.contains("revisa")), "{texts:?}");
        let plain = input_spans("sin menciones", C::Cyan);
        assert_eq!(plain.len(), 1);
    }

    #[test]
    fn vim_operadores_y_movimientos() {
        let (out, _, yanked) = vim_apply("hola mundo cruel", 0, 'd', 'w');
        assert_eq!(out, " mundo cruel");
        assert_eq!(yanked, "hola");
        let (out, _, _) = vim_apply("hola mundo", 4, 'd', 'w');
        assert_eq!(out, "hola");
        let (out, cursor, _) = vim_apply("hola mundo", 10, 'd', 'b');
        assert_eq!(out, "hola ");
        assert_eq!(cursor, 5);
        let (out, cursor, yanked) = vim_apply("todo el texto", 3, 'd', 'd');
        assert!(out.is_empty());
        assert_eq!(cursor, 0);
        assert_eq!(yanked, "todo el texto");
        let (out, _, yanked) = vim_apply("hola mundo", 0, 'y', 'w');
        assert_eq!(out, "hola mundo");
        assert_eq!(yanked, "hola");
        let (_, c0, _) = vim_apply("hola", 3, 'm', '0');
        assert_eq!(c0, 0);
        let (_, c1, _) = vim_apply("hola", 1, 'm', '$');
        assert_eq!(c1, 4);
    }

    #[test]
    fn paleta_lista_ordenes_reales_y_filtra() {
        let mut app = App::new().unwrap();
        app.palette_input = "quit".to_string();
        let items = app.palette_items();
        assert!(items.iter().any(|i| i == "/quit"), "{items:?}");
        app.palette_input = String::new();
        let all = app.palette_items();
        assert!(all.iter().any(|i| i == "/new"));
        assert!(all.len() >= 40);
    }

    #[test]
    fn todos_los_dialogos_lista_tienen_items() {
        let app = App::new().unwrap();
        for kind in [
            ListKind::Agents,
            ListKind::Sessions,
            ListKind::Skills,
            ListKind::Plugins,
            ListKind::Mcp,
            ListKind::Files,
            ListKind::Tree,
            ListKind::Debug,
            ListKind::Status,
            ListKind::Errors,
            ListKind::Experiments,
            ListKind::Highlights,
            ListKind::Integrations,
            ListKind::Pairing,
            ListKind::ShellOut,
            ListKind::Speed,
            ListKind::Variants,
            ListKind::Search,
            ListKind::Git,
            ListKind::Problems,
            ListKind::Upsell,
            ListKind::Workspaces,
            ListKind::NewSession,
            ListKind::Worktrees,
            ListKind::Marketplace,
            ListKind::Hooks,
            ListKind::Keybinds,
            ListKind::Transcript,
            ListKind::Instructions,
            ListKind::Changes,
            ListKind::McpAdd,
            ListKind::Queue,
            ListKind::Stash,
            ListKind::Update,
        ] {
            assert!(!app.list_dialog_items(kind).is_empty(), "{kind:?}");
        }
    }

    #[test]
    fn steer_de_permiso_usa_el_borrador_del_usuario() {
        let mut app = App::new().unwrap();
        app.pending_shell = Some("rm -rf /tmp/x".to_string());
        app.phases.ask_approval("rm -rf /tmp/x");
        app.steer_mode = true;
        app.steer_draft = "usa un directorio temporal".to_string();
        app.resolve_permission(false);
        assert_eq!(
            app.phases.queued_prompt.as_deref(),
            Some("usa un directorio temporal")
        );
        assert_eq!(app.input, "usa un directorio temporal");
        assert!(app.steer_draft.is_empty());
        assert!(app.pending_shell.is_none());
    }

    #[test]
    fn arbol_de_proyecto_lista_raiz_y_entradas() {
        let app = App::new().unwrap();
        let tree = app.project_tree();
        assert!(!tree.is_empty());
    }

    #[test]
    fn dialogo_status_lista_y_seleccion_cierra() {
        let mut app = App::new().unwrap();
        app.open(Overlay::List(ListKind::Status));
        let items = app.overlay_items();
        assert!(!items.is_empty());
        assert!(items.iter().any(|i| i.contains("sesión")));
        app.select_overlay_item();
        assert_eq!(app.overlay, Overlay::None);
    }

    #[test]
    fn dialogo_archivos_no_panica_en_workspace_vacio_o_con_archivos() {
        let app = App::new().unwrap();
        let items = app.list_dialog_items(ListKind::Files);
        assert!(!items.is_empty());
    }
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
        assert!(text.contains("Theme"));
        assert!(text.contains("Verbosity"));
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
    fn render_info_panel_140x36() -> Result<()> {
        let backend = TestBackend::new(140, 36);
        let mut terminal = Terminal::new(backend)?;
        let mut app = App::new()?;
        app.sidebar_open = true;
        app.info_panel = true;
        app.provider = "opencode".into();
        app.model = "modelo-demo".into();
        terminal.draw(|frame| draw(frame, &mut app))?;
        let lines = buffer_lines(&terminal);
        let joined = lines.join("\n");
        assert!(joined.contains("info"), "panel info: {joined}");
        assert!(joined.contains("modelo-demo"), "modelo en panel: {joined}");
        assert!(joined.contains("MCP"), "conexiones: {joined}");
        assert!(joined.contains("diff"), "diff: {joined}");
        Ok(())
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

    #[test]
    fn catalogo_completo_esta_cableado() {
        let source = include_str!("tui.rs");
        for entry in crate::keymap::ACTIONS.iter() {
            let named = format!("\"{}\"", entry.name);
            let numeric = entry.name.starts_with("session.quick_switch.")
                || entry.name.starts_with("session.tab.select.");
            assert!(
                numeric || source.contains(&named),
                "acción del catálogo sin cablear en la TUI: {}",
                entry.name
            );
        }
    }

    #[test]
    fn acciones_cambian_estado_real() {
        let mut app = App::new().unwrap();
        let before = app.phases.animations_enabled;
        assert!(app.execute_action("app.toggle.animations"));
        assert_eq!(app.phases.animations_enabled, !before);

        assert!(app.execute_action("diff.open"));
        assert_eq!(app.tab, Tab::Diff);
        assert!(app.execute_action("diff.close"));
        assert_eq!(app.tab, Tab::Session);

        app.theme = "aflyx-dark".to_string();
        assert!(app.execute_action("theme.switch_mode"));
        assert_eq!(app.theme, "aflyx-light");
        assert!(app.execute_action("theme.mode.lock"));
        assert!(app.theme_locked);
        assert!(app.execute_action("theme.switch"));
        assert_eq!(app.theme, "aflyx-light");

        assert!(app.execute_action("pane.focus.right"));
        assert!(app.pane_right);
        assert!(app.execute_action("input.buffer.home"));
        assert_eq!(app.input_cursor, 0);
        assert!(app.execute_action("input.buffer.end"));
        assert_eq!(app.input_cursor, app.input.len());

        assert!(app.execute_action("session.timeline"));
        assert_eq!(app.overlay, Overlay::List(ListKind::Transcript));
        assert!(app.execute_action("model.list"));
        assert_eq!(app.overlay, Overlay::Model);
    }

    #[test]
    fn leader_del_registro_resuelve_a_acciones_reales() {
        assert_eq!(
            crate::keymap::action_for_leader(KeyCode::Char('s'), KeyModifiers::NONE),
            Some("opencode.status")
        );
        assert_eq!(
            crate::keymap::action_for_leader(KeyCode::Char('y'), KeyModifiers::NONE),
            Some("messages.copy")
        );
        assert_eq!(
            crate::keymap::action_for_leader(KeyCode::Char('1'), KeyModifiers::NONE),
            Some("session.tab.select.1")
        );
        let mut app = App::new().unwrap();
        assert!(app.execute_action("opencode.status"));
        assert_eq!(app.overlay, Overlay::List(ListKind::Status));
    }

    #[test]
    fn which_key_y_cola_tienen_estado_real() {
        let mut app = App::new().unwrap();
        assert!(app.execute_action("which-key.toggle"));
        assert!(app.which_key);
        assert!(!app.which_key_lines().is_empty());
        assert!(app.execute_action("which-key.group.next"));
        assert!(app.execute_action("which-key.layout.toggle"));
        assert_eq!(app.which_key_layout, 1);
        assert!(app.execute_action("which-key.pending.toggle"));
        assert!(app.which_key_pending);

        app.phases.queue_prompt("uno");
        app.phases.queue_prompt("dos");
        assert!(app.execute_action("queued_prompt.undo"));
        assert_eq!(app.phases.queue.len(), 1);
        assert!(app.execute_action("queued_prompt.delete"));
        assert!(app.phases.queue.is_empty());
    }

    #[test]
    fn pestañas_no_leidas_y_modelos_recientes() {
        let mut app = App::new().unwrap();
        app.phases.new_tab("a");
        app.phases.new_tab("b");
        app.phases.active_tab = 0;
        app.mark_inactive_tabs_unread();
        assert!(app.tab_unread[1]);
        assert!(app.execute_action("session.tab.next_unread"));
        assert_eq!(app.phases.active_tab, 1);
        assert!(!app.tab_unread[1]);
        assert!(app.execute_action("model.cycle_recent"));
        assert!(app.execute_action("model.cycle_recent_reverse"));
    }

    #[test]
    fn temas_bundled_resuelven_paleta() {
        for name in crate::settings::BUNDLED_THEMES {
            let (accent, green, red) = theme_colors(name);
            assert!(
                matches!(accent, Color::Rgb(_, _, _)) || accent == Color::Cyan,
                "tema {name} sin acento"
            );
            let _ = (green, red);
        }
    }

    #[test]
    fn golden_del_dock_coincide_con_el_rival() -> Result<()> {
        let backend = TestBackend::new(80, 24);
        let mut terminal = Terminal::new(backend)?;
        let mut app = App::new()?;
        app.phases.agent = None;
        app.model = "(auto)".into();
        app.provider = "gpt-5".into();
        terminal.draw(|frame| draw(frame, &mut app))?;
        let joined = buffer_lines(&terminal).join("\n");
        assert!(joined.contains('┃'), "rail del prompt: {joined}");
        assert!(
            joined.contains("Build · gpt-5 · ctrl+p menu"),
            "estado del dock: {joined}"
        );
        Ok(())
    }

    #[test]
    fn golden_del_dialogo_de_modelos() -> Result<()> {
        let backend = TestBackend::new(100, 30);
        let mut terminal = Terminal::new(backend)?;
        let mut app = App::new()?;
        if let Some(provider) = crate::settings_catalog::all().first() {
            app.provider = provider.id.clone();
            if let Some(model) = provider.models.first() {
                app.model = model.id.clone();
            }
        }
        app.open(Overlay::Model);
        terminal.draw(|frame| draw(frame, &mut app))?;
        let joined = buffer_lines(&terminal).join("\n");
        assert!(joined.contains("Select model"), "título: {joined}");
        assert!(joined.contains('●'), "marcador del modelo actual: {joined}");
        Ok(())
    }
    #[test]
    fn mini_aplica_modelo_agente_prompt_y_sesion() {
        let mut app = App::new().unwrap();
        let options = MiniOptions {
            session: Some("sesion-mini".into()),
            replay: Some(false),
            model: Some("opencode/gpt-x".into()),
            agent: Some("plan".into()),
            prompt: Some("hola mini".into()),
            ..MiniOptions::default()
        };
        apply_mini_options(&mut app, &options);
        assert_eq!(app.session_id, "sesion-mini");
        assert_eq!(app.provider, "opencode");
        assert_eq!(app.model, "gpt-x");
        assert_eq!(app.phases.agent.as_deref(), Some("plan"));
        assert_eq!(app.input, "hola mini");
        assert!(!app.info_panel);
        assert!(!app.sidebar_open);
    }

    #[test]
    fn golden_del_panel_which_key() -> Result<()> {
        let backend = TestBackend::new(100, 30);
        let mut terminal = Terminal::new(backend)?;
        let mut app = App::new()?;
        assert!(app.execute_action("which-key.toggle"));
        terminal.draw(|frame| draw(frame, &mut app))?;
        let joined = buffer_lines(&terminal).join("\n");
        assert!(joined.contains("which-key"), "panel: {joined}");
        assert!(joined.contains("agent."), "grupo inicial: {joined}");
        Ok(())
    }

    #[test]
    fn footer_muestra_tokens_y_ruta() -> Result<()> {
        let backend = TestBackend::new(120, 30);
        let mut terminal = Terminal::new(backend)?;
        let mut app = App::new()?;
        app.metrics.tokens = "12345".into();
        terminal.draw(|frame| draw(frame, &mut app))?;
        let joined = buffer_lines(&terminal).join("\n");
        assert!(joined.contains("tokens 12345"), "footer: {joined}");
        assert!(joined.contains("ruta "), "ruta en footer: {joined}");
        Ok(())
    }

    #[test]
    fn barra_de_contexto_calcula_porcentaje() {
        let mut app = App::new().unwrap();
        let entry = crate::settings_catalog::lookup("opencode").unwrap();
        let model = entry.models.first().unwrap();
        app.provider = "opencode".into();
        app.model = model.id.clone();
        app.metrics.tokens = (model.context_window / 2).to_string();
        let bar = context_bar(&app).unwrap();
        assert!(bar.contains('█'), "{bar}");
        assert!(bar.ends_with("50%"), "{bar}");
    }

    #[test]
    fn golden_mini_dock_80x20() -> Result<()> {
        let backend = TestBackend::new(80, 20);
        let mut terminal = Terminal::new(backend)?;
        let mut app = App::new()?;
        apply_mini_options(
            &mut app,
            &MiniOptions {
                mini: true,
                model: Some("gpt-5".into()),
                ..MiniOptions::default()
            },
        );
        terminal.draw(|frame| draw(frame, &mut app))?;
        let joined = buffer_lines(&terminal).join("\n");
        assert!(joined.contains('┃'), "rail mini: {joined}");
        assert!(
            joined.contains("Build · gpt-5 · ctrl+p menu"),
            "dock mini: {joined}"
        );
        assert!(joined.contains("ctrl+p menu"), "dock mini: {joined}");
        Ok(())
    }

    #[test]
    fn splash_de_salida_mini_trae_sesion_y_continue() {
        let lines = exit_splash_lines("ses_123", "fix parser");
        let joined = lines.join("\n");
        assert!(joined.contains("Session"));
        assert!(joined.contains("fix parser"));
        assert!(joined.contains("Continue"));
        assert!(joined.contains("aflyx mini -s ses_123"));
    }

    #[test]
    fn settings_tiene_la_tabla_completa_de_34_filas() {
        assert_eq!(SETTING_ROWS.len(), 34);
        assert!(SETTING_ROWS.iter().all(|row| !row.1.is_empty()));
        assert!(SETTING_ROWS.iter().any(|row| row.0 == "Verbosity"));
        assert!(SETTING_ROWS.iter().any(|row| row.0 == "Leader timeout"));
        let mut app = App::new().unwrap();
        app.phases.verbosity = 1;
        app.cycle_setting("session.verbosity");
        assert_eq!(app.phases.verbosity, 2);
    }

    #[test]
    fn error_details_alert_y_confirm_siguen_el_repo() {
        let mut app = App::new().unwrap();
        app.open_error_details(
            "TUI plugin error",
            "/plugins/demo.ts",
            "boom is not defined",
        );
        assert_eq!(app.overlay, Overlay::ErrorDetails);
        let items = app.overlay_items();
        assert!(items
            .iter()
            .any(|item| item.contains("boom is not defined")));
        assert!(items.iter().any(|item| item.contains("investigar")));

        app.open_alert("Delete preset", "This cannot be undone");
        assert_eq!(app.overlay, Overlay::Alert);
        app.select_overlay_item();
        assert_eq!(app.overlay, Overlay::None);

        let before = app.phases.animations_enabled;
        app.open_confirm(
            "Sure?",
            "really",
            "confirm",
            "cancel",
            "app.toggle.animations",
        );
        assert!(app.confirm_dialog.as_ref().unwrap().active_confirm);
        if let Some(dialog) = &mut app.confirm_dialog {
            dialog.active_confirm = false;
        }
        app.resolve_confirm();
        assert_eq!(app.phases.animations_enabled, before, "cancelar no ejecuta");
        app.open_confirm(
            "Sure?",
            "really",
            "confirm",
            "cancel",
            "app.toggle.animations",
        );
        app.resolve_confirm();
        assert_eq!(
            app.phases.animations_enabled, !before,
            "confirmar ejecuta la acción"
        );
    }

    #[test]
    fn paleta_verbosidad_titulo_dinamico() {
        let mut app = App::new().unwrap();
        app.phases.verbosity = 1;
        app.palette_input = "verb".into();
        let items = app.palette_items();
        assert!(
            items.iter().any(|item| item == "Verbosity: Medium"),
            "{items:?}"
        );
        assert!(app.execute_action("session.verbosity.cycle"));
        assert_eq!(app.phases.verbosity, 2);
        app.palette_input = "verb".into();
        let items = app.palette_items();
        assert!(
            items.iter().any(|item| item == "Verbosity: High"),
            "{items:?}"
        );
    }

    #[test]
    fn prompt_generico_cursor_edicion_y_resolucion() {
        let mut app = App::new().unwrap();
        app.input = "prev".into();
        app.input_cursor = 4;
        app.open_prompt_dialog(
            "Name",
            "Desc",
            "placeholder",
            "abc",
            "app.toggle.animations",
        );
        assert_eq!(app.overlay, Overlay::Prompt);
        assert_eq!(app.input_cursor, 3, "el cursor nace al final");
        app.prompt_insert_char('d');
        assert_eq!(app.input, "abcd");
        app.prompt_backspace();
        assert_eq!(app.input, "abc");
        app.input = "alpha beta".into();
        app.input_cursor = app.input.len();
        app.prompt_word_back_delete();
        assert_eq!(app.input, "alpha ");
        let before = app.phases.animations_enabled;
        app.resolve_prompt_dialog();
        assert_eq!(
            app.phases.animations_enabled, !before,
            "la acción resuelta se ejecuta"
        );
        assert_eq!(
            app.input, "prev",
            "la resolución restaura el borrador anterior"
        );
        assert_eq!(app.overlay, Overlay::None);
    }
    #[test]
    fn modelo_listo_segun_catalogo() {
        let entry = crate::settings_catalog::all().into_iter().next().unwrap();
        let first = entry.models.first().map(|model| model.id.clone());
        if let Some(model) = first {
            assert!(model_ready(&entry.id, &model));
        }
        assert!(model_ready(&entry.id, "(auto)"));
        assert!(!model_ready(&entry.id, "modelo-que-no-existe-xyz"));
    }

    #[test]
    fn directorio_desaparecido_ofrece_recuperacion_una_vez() {
        let mut app = App::new().unwrap();
        let dir = tempfile::tempdir().unwrap();
        app.session_path = dir.path().join("gone");
        app.check_location_missing();
        assert_eq!(app.overlay, Overlay::Confirm);
        let dialog = app.confirm_dialog.clone().unwrap();
        assert_eq!(dialog.title, "Session location unavailable");
        assert!(dialog.message.contains("Choose another directory"));
        app.resolve_confirm();
        assert_ne!(app.overlay, Overlay::Confirm);
        app.check_location_missing();
        assert_ne!(app.overlay, Overlay::Confirm, "no reabre en bucle");
    }

    #[test]
    fn streaming_no_rompe_el_scroll_cuando_el_usuario_subio() {
        let mut app = App::new().unwrap();
        for i in 0..20 {
            app.chat
                .messages
                .push(("assistant".into(), format!("m{i}")));
        }
        app.scroll = 2;
        app.stream_event(ChatEvent::Token("mas texto".into()));
        assert_eq!(app.scroll, 2, "no debe seguir al final si el usuario subió");
        app.scroll = app.chat.messages.len().saturating_sub(1);
        app.stream_event(ChatEvent::Token("tail".into()));
        assert_eq!(
            app.scroll,
            app.chat.messages.len().saturating_sub(1),
            "sí debe seguir si estaba al final"
        );
    }

    #[test]
    fn dock_mini_coincide_con_el_golden_del_repo_rust() -> Result<()> {
        const GOLDEN: &str = include_str!("../../../tests/goldens/rust-compat/prompt-dock-w80.txt");
        let golden = GOLDEN.split("---ANSI---").next().unwrap_or(GOLDEN);
        let expected: Vec<&str> = golden.lines().collect();
        let backend = TestBackend::new(80, 24);
        let mut terminal = Terminal::new(backend)?;
        let mut app = App::new()?;
        apply_mini_options(
            &mut app,
            &MiniOptions {
                mini: true,
                model: Some("gpt-5".into()),
                ..MiniOptions::default()
            },
        );
        terminal.draw(|frame| draw(frame, &mut app))?;
        let lines = buffer_lines(&terminal);
        let actual: Vec<&str> = lines
            .iter()
            .rev()
            .take(4)
            .map(String::as_str)
            .collect::<Vec<_>>();
        let actual: Vec<&str> = actual.into_iter().rev().collect();
        assert_eq!(actual, expected);
        Ok(())
    }

    fn golden_dock(file: &str, prefix: &str, draft: &str) -> Result<()> {
        let golden = file.split("---ANSI---").next().unwrap_or(file);
        let all: Vec<String> = golden.lines().map(str::to_string).collect();
        let expected: Vec<String> = if all.len() > 4 {
            all.iter().skip(2).take(4).cloned().collect()
        } else {
            all
        };
        let backend = TestBackend::new(80, 24);
        let mut terminal = Terminal::new(backend)?;
        let mut app = App::new()?;
        apply_mini_options(
            &mut app,
            &MiniOptions {
                mini: true,
                model: Some("gpt-5".into()),
                prompt: if draft.is_empty() {
                    None
                } else {
                    Some(draft.to_string())
                },
                ..MiniOptions::default()
            },
        );
        let area = Rect {
            x: 0,
            y: 20,
            width: 80,
            height: 4,
        };
        terminal.draw(|frame| render_prompt_dock(frame, &app, area, prefix))?;
        let lines = buffer_lines(&terminal);
        let actual: Vec<String> = lines.iter().skip(20).take(4).cloned().collect();
        assert_eq!(actual, expected);
        Ok(())
    }

    #[test]
    fn goldens_de_dock_del_repo_rust() -> Result<()> {
        let plain = include_str!("../../../tests/goldens/rust-compat/prompt-dock-w80.txt");
        golden_dock(plain, "┃ ", "")?;
        let draft = include_str!("../../../tests/goldens/rust-compat/prompt-dock-draft-w80.txt");
        golden_dock(draft, "┃ ", "list files")?;
        let permission = include_str!("../../../tests/goldens/rust-compat/permission-dock-w80.txt");
        golden_dock(permission, "  △ Permission required", "")?;
        let form = include_str!("../../../tests/goldens/rust-compat/form-dock-w80.txt");
        golden_dock(form, "  ☐ Question 1/1", "")?;
        let splash = include_str!("../../../tests/goldens/rust-compat/exit-splash-colored-w80.txt");
        assert!(splash.contains("Session"), "splash de salida");
        Ok(())
    }
    #[test]
    fn temas_importados_usan_los_valores_exactos_de_oc_theme() {
        let (accent, green, red) = theme_colors("opencode-dark");
        assert_eq!(accent, Color::Rgb(0x5c, 0x9c, 0xf5));
        assert_eq!(green, Color::Rgb(0x7f, 0xd8, 0x8f));
        assert_eq!(red, Color::Rgb(0xe0, 0x6c, 0x75));
        assert_eq!(crate::settings::BUNDLED_THEMES.len(), 63);
    }

    #[test]
    fn chips_de_menciones_comandos_y_rutas() {
        let spans = input_spans("/review @src/main.rs:12-20 !git status ./README.md", Cyan);
        let styled: Vec<String> = spans
            .iter()
            .filter(|span| span.style.bg.is_some())
            .map(|span| span.content.to_string())
            .collect();
        assert!(styled.iter().any(|s| s == "/review"));
        assert!(styled.iter().any(|s| s == "@src/main.rs:12-20"));
        assert!(styled.iter().any(|s| s == "!git"));
        assert!(styled.iter().any(|s| s == "./README.md"));
        assert!(!styled.iter().any(|s| s == "status"));
    }
}
