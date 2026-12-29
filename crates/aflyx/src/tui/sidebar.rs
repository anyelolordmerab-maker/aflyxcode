//! Barra lateral de sesión:
//! título con shimmer, contenido scrolleable (slots) y footer de estado.
//!
//! Muestra lo que no cabe en el chat: proveedor/modelo, permisos, métricas,
//! MCP, agentes, skills, cola, checkpoints, PTYs, imágenes y estado del programa.

use ratatui::{
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Paragraph},
};

use crate::{agent_pool::AgentState, tui::App};
use std::{
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

/// Ancho de la barra lateral.
pub const SESSION_SIDEBAR_WIDTH: u16 = 34;

#[derive(Debug, Clone, Default)]
pub struct DaemonSnapshot {
    pub status: String,
    pub latency_ms: u64,
    pub tokens: String,
    pub cost: String,
    #[allow(dead_code)] // Reservado para el contador de eventos del journal.
    pub events: usize,
}

/// Parsea `/v1/status` de nuestro daemon.
pub fn parse_status(value: &serde_json::Value) -> (String, String) {
    let tokens = value
        .get("tokens")
        .or_else(|| value.get("usage"))
        .and_then(|v| v.as_u64())
        .map(|v| v.to_string())
        .unwrap_or_else(|| "—".to_string());
    let cost = value
        .get("cost")
        .or_else(|| value.get("cost_usd"))
        .and_then(|v| v.as_f64())
        .map(|v| format!("{v:.4}"))
        .unwrap_or_else(|| "0.0000".to_string());
    (tokens, cost)
}

/// Monitor en hilo aparte: sondea `/v1/status` cada 2 s sin bloquear la TUI.
pub fn spawn_monitor() -> mpsc::Receiver<DaemonSnapshot> {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        loop {
            let started = Instant::now();
            let result = (|| -> anyhow::Result<(String, String)> {
                let runtime = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()?;
                runtime.block_on(async {
                    let client = crate::client::ApiClient::from_env(None)?;
                    let value = client.get("/v1/status").await?;
                    Ok(parse_status(&value))
                })
            })();
            let latency = started.elapsed().as_millis() as u64;
            let snapshot = match result {
                Ok((tokens, cost)) => DaemonSnapshot {
                    status: "online".into(),
                    latency_ms: latency,
                    tokens,
                    cost,
                    events: 0,
                },
                Err(_error) => DaemonSnapshot {
                    status: if std::env::var("AFLYX_API_TOKEN").is_err() {
                        "sin token".into()
                    } else {
                        "offline".into()
                    },
                    latency_ms: latency,
                    tokens: "—".into(),
                    cost: "0.0000".into(),
                    events: 0,
                },
            };
            if tx.send(snapshot).is_err() {
                break;
            }
            thread::sleep(Duration::from_secs(2));
        }
    });
    rx
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProgramState {
    Idle,
    Working,
    Blocked,
}

impl ProgramState {
    pub fn label(self) -> &'static str {
        match self {
            ProgramState::Idle => "idle",
            ProgramState::Working => "working",
            ProgramState::Blocked => "blocked",
        }
    }
}

/// Estado agregado del programa (pool working/blocked, cola, permisos pendientes).
pub fn program_status(app: &App) -> ProgramState {
    let agents = app.pool.list();
    if agents.iter().any(|agent| agent.state == AgentState::Parked) || app.pending_shell.is_some() {
        ProgramState::Blocked
    } else if app.chat.pending
        || agents
            .iter()
            .any(|agent| agent.state == AgentState::Running)
        || !app.queue.is_empty()
    {
        ProgramState::Working
    } else {
        ProgramState::Idle
    }
}

fn item(label: &str, value: &str, color: Color) -> Line<'static> {
    Line::from(vec![
        Span::styled(format!(" {label:<16}"), Style::new().fg(Color::Gray)),
        Span::styled(value.to_string(), Style::new().fg(color)),
    ])
}

fn section(title: &str) -> Line<'static> {
    Line::from(Span::styled(
        format!("─ {title} "),
        Style::new().fg(Color::Cyan).add_modifier(Modifier::BOLD),
    ))
}

/// Contenido del sidebar: una línea por dato observable.
pub fn content(app: &App, status: ProgramState) -> Vec<Line<'static>> {
    let model = if app.model == "(auto)" {
        app.provider.clone()
    } else {
        format!("{}/{}", app.provider, app.model)
    };
    let mut lines = vec![
        section("SESIÓN"),
        item("proveedor", &model, Color::Green),
        item("perfiles", &app.permission_mode, Color::Yellow),
        item("tema", &app.theme, Color::Magenta),
        item(
            "mensajes",
            &app.chat.messages.len().to_string(),
            Color::Gray,
        ),
        section("RECURSOS"),
        item("RAM", &app.metrics.ram, Color::Gray),
        item("disco", &app.metrics.disk, Color::Gray),
        item("tokens", &app.metrics.tokens, Color::Cyan),
        item(
            "coste",
            &app.metrics.cost,
            if app.metrics.cost.contains("9999") {
                Color::Red
            } else {
                Color::Cyan
            },
        ),
        item(
            "daemon",
            &app.health.status,
            if app.health.status == "online" {
                Color::Green
            } else {
                Color::Red
            },
        ),
        item(
            "latencia",
            &format!("{} ms", app.health.latency_ms),
            Color::Gray,
        ),
        section("HERRAMIENTAS"),
        item("MCP", &app.metrics.mcp.to_string(), Color::Green),
        item("plugins", &app.metrics.plugins.to_string(), Color::Green),
        item(
            "skills",
            &crate::settings::list_themes()
                .map(|v| v.len())
                .unwrap_or(0)
                .to_string(),
            Color::Gray,
        ),
        item(
            "checkpoint",
            app.last_checkpoint.as_deref().unwrap_or("—"),
            Color::Yellow,
        ),
        item("PTYs", &app.terminals.len().to_string(), Color::Gray),
        item("imágenes", &app.viewer.count().to_string(), Color::Gray),
        item("cola", &app.queue.len().to_string(), Color::Yellow),
        section("AGENTES"),
    ];
    for agent in app.pool.list() {
        let cost = format!("{} · {}", agent.state.label(), agent.elapsed_ms);
        item(
            &format!("#{} {}", agent.id, agent.name),
            &cost,
            match agent.state {
                AgentState::Running => Color::Green,
                AgentState::Failed | AgentState::Killed | AgentState::Lost => Color::Red,
                AgentState::Parked => Color::Yellow,
                _ => Color::Gray,
            },
        );
    }
    if app.pool.list().is_empty() {
        lines.push(item("(ninguno)", "usa /agent.spawn", Color::DarkGray));
    }
    lines.push(section("SISTEMA"));
    lines.push(item(
        "estado",
        status.label(),
        match status {
            ProgramState::Working => Color::Green,
            ProgramState::Blocked => Color::Red,
            ProgramState::Idle => Color::Gray,
        },
    ));
    lines.push(item(
        "eventos",
        &format!("{} en journal", app.lines.len()),
        Color::Gray,
    ));
    lines
}

///.render del sidebar con borde y título con shimmer (patrón title_shimmer).
pub fn render(
    frame: &mut ratatui::Frame,
    app: &App,
    area: ratatui::layout::Rect,
    frame_index: u64,
) {
    let status = program_status(app);
    let title = crate::tui::title_shimmer("Sesión", frame_index, Color::Cyan);
    let content = content(app, status);
    let height = area.height.saturating_sub(2) as usize;
    let visible = content.into_iter().take(height.max(1)).collect::<Vec<_>>();
    frame.render_widget(
        Paragraph::new(visible).block(Block::default().borders(Borders::RIGHT).title(title)),
        area,
    );
}

/// Vista compacta para terminales de 40 columnas: solo estado y métricas clave.
pub fn compact(app: &App) -> String {
    let model = if app.model == "(auto)" {
        app.provider.clone()
    } else {
        format!("{}/{}", app.provider, app.model)
    };
    let short: String = model.chars().take(12).collect();
    format!(
        "{} {} · ag{} pty{} img{}",
        program_status(app).label(),
        short,
        app.pool.list().len(),
        app.terminals.len(),
        app.viewer.count()
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn estado_agregado_working_y_blocked() {
        let mut app = App::new().expect("app");
        assert_eq!(program_status(&app), ProgramState::Idle);
        app.chat.pending = true;
        assert_eq!(program_status(&app), ProgramState::Working);
        app.chat.pending = false;
        app.pending_shell = Some("ls".into());
        assert_eq!(program_status(&app), ProgramState::Blocked);
    }

    #[test]
    fn contenido_incluye_todas_las_secciones() {
        let app = App::new().expect("app");
        let text: String = content(&app, program_status(&app))
            .iter()
            .flat_map(|line| line.spans.iter())
            .map(|span| span.content.as_ref())
            .collect();
        for key in [
            "SESIÓN",
            "RECURSOS",
            "proveedor",
            "RAM",
            "MCP",
            "AGENTES",
            "estado",
        ] {
            assert!(text.contains(key), "falta {key}");
        }
    }

    #[test]
    fn sidebar_compacta_cabe_en_40_columnas() {
        let app = App::new().expect("app");
        assert!(compact(&app).chars().count() <= 40);
    }

    #[test]
    fn ancho_constante_esperado() {
        assert_eq!(SESSION_SIDEBAR_WIDTH, 34);
        // Referencia documental: reference/tui/src/routes/session/sidebar.tsx
    }

    #[test]
    fn parsea_status_del_daemon() {
        let value = serde_json::json!({"tokens": 1234, "cost_usd": 0.125});
        let (tokens, cost) = parse_status(&value);
        assert_eq!(tokens, "1234");
        assert_eq!(cost, "0.1250");
    }

    #[test]
    fn monitor_sin_token_reporta_estado() {
        let rx = spawn_monitor();
        let snapshot = rx
            .recv_timeout(std::time::Duration::from_secs(10))
            .expect("primer snapshot");
        assert!(!snapshot.status.is_empty());
        assert!(snapshot.latency_ms < 60_000);
    }
}
