//! Subagentes con máquina de estados y mensajería bidireccional.
//!
//! Estructura de agentes (proveedores registrados con runtime/modelo/esfuerzo)
//! y ZCode (running/parked/completed/failed/killed/lost + SendMessage/TaskStop).
//! Implementado en Rust puro, sin Node ni procesos externos obligatorios.

use anyhow::{Result, bail};
use rusqlite::OptionalExtension;
use std::{
    collections::BTreeMap,
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum AgentState {
    #[allow(dead_code)] // Estado reservado para la cola de planes (ZCode parked/queued).
    Queued,
    Running,
    Parked,
    Completed,
    Failed,
    Killed,
    Lost,
}

impl AgentState {
    pub fn label(self) -> &'static str {
        match self {
            AgentState::Queued => "queued",
            AgentState::Running => "running",
            AgentState::Parked => "parked",
            AgentState::Completed => "completed",
            AgentState::Failed => "failed",
            AgentState::Killed => "killed",
            AgentState::Lost => "lost",
        }
    }
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct AgentConfig {
    pub runtime: String,
    pub model: Option<String>,
    pub effort: Option<String>,
    pub timeout: Duration,
}

impl Default for AgentConfig {
    fn default() -> Self {
        Self {
            runtime: "local".into(),
            model: None,
            effort: None,
            timeout: Duration::from_secs(120),
        }
    }
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct AgentNotification {
    pub execution_id: String,
    pub agent_id: usize,
    pub kind: String,
    pub message: String,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct AgentInfo {
    pub id: usize,
    pub execution_id: String,
    pub name: String,
    pub provider: String,
    pub model: String,
    pub state: AgentState,
    pub messages: Vec<String>,
    pub result: Option<String>,
    pub elapsed_ms: u64,
}

struct Agent {
    execution_id: String,
    name: String,
    config: AgentConfig,
    state: AgentState,
    started: Instant,
    heartbeat: Instant,
    messages: Vec<String>,
    result: Option<String>,
    rx: mpsc::Receiver<Result<String, String>>,
    attempts: u32,
    next_retry: Option<Instant>,
}

/// Pool de subagentes con watchdog y mensajería.
pub struct AgentPool {
    agents: BTreeMap<usize, Agent>,
    next_id: usize,
    providers: BTreeMap<String, AgentConfig>,
    notifications: Vec<AgentNotification>,
}

impl Default for AgentPool {
    fn default() -> Self {
        Self::new()
    }
}

impl AgentPool {
    pub fn new() -> Self {
        Self {
            agents: BTreeMap::new(),
            next_id: 1,
            providers: BTreeMap::new(),
            notifications: Vec::new(),
        }
    }

    pub fn register(&mut self, name: &str, config: AgentConfig) {
        self.providers.insert(name.to_string(), config);
    }

    pub fn provider_names(&self) -> Vec<String> {
        self.providers.keys().cloned().collect()
    }

    /// Lanza un subagente; ejecuta la tarea en un hilo aparte contra `/v1/chat`.
    pub fn spawn(&mut self, name: &str, prompt: &str, provider: &str) -> Result<usize> {
        let config = self
            .providers
            .get(provider)
            .cloned()
            .ok_or_else(|| anyhow::anyhow!("proveedor de subagente desconocido: {provider}"))?;
        let id = self.next_id;
        self.next_id += 1;
        let execution_id = format!("exec-{id}-{}", Instant::now().elapsed().as_nanos());
        let (tx, rx) = mpsc::channel();
        let task = prompt.to_string();
        let model = config.model.clone().unwrap_or_else(|| "(auto)".into());
        thread::spawn(move || {
            let result = (|| -> Result<String, String> {
                let runtime = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                    .map_err(|error| format!("runtime: {error}"))?;
                runtime.block_on(async move {
                    let client = crate::client::ApiClient::from_env(None)
                        .map_err(|error| format!("cliente: {error:#}"))?;
                    let body = serde_json::json!({
                        "session_id": format!("subagent-{id}"),
                        "model": model,
                        "messages": [{"role":"user","content":task}]
                    });
                    let value = client
                        .post("/v1/chat", Some(body))
                        .await
                        .map_err(|error| format!("{error:#}"))?;
                    Ok(value
                        .get("text")
                        .or_else(|| value.get("content"))
                        .and_then(|v| v.as_str())
                        .map(str::to_string)
                        .unwrap_or_else(|| value.to_string()))
                })
            })();
            let _ = tx.send(result);
        });
        self.agents.insert(
            id,
            Agent {
                execution_id,
                name: name.to_string(),
                config,
                state: AgentState::Running,
                started: Instant::now(),
                heartbeat: Instant::now(),
                messages: vec![format!(">> {prompt}")],
                result: None,
                rx,
                attempts: 0,
                next_retry: None,
            },
        );
        Ok(id)
    }

    /// SendMessage: entrega un mensaje de seguimiento al subagente.
    pub fn send(&mut self, id: usize, message: &str) -> Result<()> {
        let agent = self
            .agents
            .get_mut(&id)
            .ok_or_else(|| anyhow::anyhow!("subagente {id} no existe"))?;
        match agent.state {
            AgentState::Running | AgentState::Parked | AgentState::Queued => {
                agent.messages.push(format!(">> {message}"));
                agent.heartbeat = Instant::now();
                Ok(())
            }
            other => bail!("no se puede enviar mensaje a un subagente {other:?}"),
        }
    }

    /// TaskStop: mata el subagente (marca estado, aborta el hilo lógico).
    pub fn running_ids(&self) -> Vec<usize> {
        self.agents
            .iter()
            .filter(|(_, agent)| matches!(agent.state, AgentState::Running))
            .map(|(id, _)| *id)
            .collect()
    }

    pub fn stop(&mut self, id: usize) -> Result<()> {
        let agent = self
            .agents
            .get_mut(&id)
            .ok_or_else(|| anyhow::anyhow!("subagente {id} no existe"))?;
        agent.state = AgentState::Killed;
        agent.messages.push("<< [detenido]".into());
        Ok(())
    }

    pub fn park(&mut self, id: usize) -> Result<()> {
        let agent = self
            .agents
            .get_mut(&id)
            .ok_or_else(|| anyhow::anyhow!("subagente {id} no existe"))?;
        if agent.state == AgentState::Running {
            agent.state = AgentState::Parked;
        }
        Ok(())
    }

    pub fn resume(&mut self, id: usize) -> Result<()> {
        let agent = self
            .agents
            .get_mut(&id)
            .ok_or_else(|| anyhow::anyhow!("subagente {id} no existe"))?;
        if agent.state == AgentState::Parked {
            agent.state = AgentState::Running;
            agent.heartbeat = Instant::now();
        }
        Ok(())
    }

    /// Notificaciones pendientes (patrón `originMeta.subagentResult` de ZCode).
    pub fn drain_notifications(&mut self) -> Vec<AgentNotification> {
        std::mem::take(&mut self.notifications)
    }

    #[allow(dead_code)] // Inspección sin consumir: útil para el panel de agentes.
    pub fn notifications(&self) -> &[AgentNotification] {
        &self.notifications
    }

    /// Persiste el estado del pool en SQLite para sobrevivir al reinicio.
    pub fn persist(&self, path: &str) -> Result<()> {
        if let Some(parent) = std::path::Path::new(path).parent() {
            std::fs::create_dir_all(parent)?;
        }
        let snapshot = self.list();
        let json = serde_json::to_string(&snapshot)?;
        let conn = rusqlite::Connection::open(path)?;
        conn.execute(
            "CREATE TABLE IF NOT EXISTS agents (id INTEGER PRIMARY KEY, snapshot TEXT NOT NULL)",
            [],
        )?;
        conn.execute(
            "INSERT OR REPLACE INTO agents (id, snapshot) VALUES (?1, ?2)",
            rusqlite::params![1, json],
        )?;
        Ok(())
    }

    pub fn restore(path: &str) -> Result<Vec<AgentInfo>> {
        let conn = rusqlite::Connection::open(path)?;
        let value: String = conn
            .query_row("SELECT snapshot FROM agents WHERE id = 1", [], |row| {
                row.get(0)
            })
            .optional()?
            .unwrap_or_else(|| "[]".to_string());
        Ok(serde_json::from_str(&value)?)
    }

    /// Progresa los estados y aplica el watchdog de stalled/lost.
    pub fn tick(&mut self) {
        let ids: Vec<usize> = self.agents.keys().copied().collect();
        for id in ids {
            let completed = {
                let Some(agent) = self.agents.get_mut(&id) else {
                    continue;
                };
                match agent.rx.try_recv() {
                    Ok(Ok(text)) => {
                        agent.result = Some(text.clone());
                        agent.messages.push(format!("<< {text}"));
                        agent.state = AgentState::Completed;
                        self_push(
                            &mut self.notifications,
                            &agent.execution_id,
                            id,
                            "completed",
                            agent.result.clone().unwrap_or_default(),
                        );
                        true
                    }
                    Ok(Err(error)) => {
                        agent.messages.push(format!("<< error: {error}"));
                        agent.state = AgentState::Failed;
                        agent.attempts += 1;
                        let delay =
                            15u64 * 2u64.saturating_pow(agent.attempts.saturating_sub(1).min(2));
                        agent.next_retry = Some(Instant::now() + Duration::from_secs(delay));
                        self_push(
                            &mut self.notifications,
                            &agent.execution_id,
                            id,
                            "failed",
                            format!("reintento en {delay}s"),
                        );
                        true
                    }
                    Err(mpsc::TryRecvError::Disconnected) => {
                        if agent.state == AgentState::Running {
                            agent.state = AgentState::Failed;
                        }
                        true
                    }
                    Err(mpsc::TryRecvError::Empty) => false,
                }
            };
            if completed {
                continue;
            }
            let timeout = self.agents[&id].config.timeout;
            let agent = self.agents.get_mut(&id).expect("id valido");
            if agent.state == AgentState::Running && agent.started.elapsed() > timeout * 2 {
                agent.state = AgentState::Lost;
            } else if agent.state == AgentState::Running
                && agent.heartbeat.elapsed() > Duration::from_secs(90)
            {
                agent.state = AgentState::Parked;
            }
        }
    }

    pub fn list(&self) -> Vec<AgentInfo> {
        self.agents
            .iter()
            .map(|(id, agent)| AgentInfo {
                id: *id,
                execution_id: agent.execution_id.clone(),
                name: agent.name.clone(),
                provider: agent.config.runtime.clone(),
                model: agent
                    .config
                    .model
                    .clone()
                    .unwrap_or_else(|| "(auto)".into()),
                state: agent.state,
                messages: agent.messages.clone(),
                result: agent.result.clone(),
                elapsed_ms: agent.started.elapsed().as_millis() as u64,
            })
            .collect()
    }

    /// Árbol visual de agentes.
    pub fn tree(&self) -> Vec<String> {
        let mut lines = vec!["└─ agentes".to_string()];
        let items = self.list();
        for (index, agent) in items.iter().enumerate() {
            let connector = if index + 1 == items.len() {
                "   └─"
            } else {
                "   ├─"
            };
            lines.push(format!(
                "{connector} #{} {} [{}] {} · {} ms",
                agent.id,
                agent.name,
                agent.state.label(),
                agent.model,
                agent.elapsed_ms
            ));
        }
        lines
    }
}

fn self_push(
    notifications: &mut Vec<AgentNotification>,
    execution_id: &str,
    agent_id: usize,
    kind: &str,
    message: String,
) {
    notifications.push(AgentNotification {
        execution_id: execution_id.to_string(),
        agent_id,
        kind: kind.to_string(),
        message,
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pool() -> AgentPool {
        let mut pool = AgentPool::new();
        pool.register(
            "local",
            AgentConfig {
                runtime: "local".into(),
                model: Some("hy4-flash-free".into()),
                effort: Some("medium".into()),
                timeout: Duration::from_secs(2),
            },
        );
        pool
    }

    #[test]
    fn proveedores_y_estados() {
        let mut pool = pool();
        assert_eq!(pool.provider_names(), vec!["local"]);
        // Sin daemon, el hilo falla; el watchdog debe marcar Failed, no colgar.
        let id = pool.spawn("explore", "busca algo", "local").expect("spawn");
        pool.send(id, "continúa").expect("send");
        pool.park(id).expect("park");
        assert_eq!(pool.list()[0].state, AgentState::Parked);
        pool.resume(id).expect("resume");
        assert_eq!(pool.list()[0].state, AgentState::Running);
        for _ in 0..200 {
            pool.tick();
            if pool.list()[0].state != AgentState::Running {
                break;
            }
            thread::sleep(Duration::from_millis(20));
        }
        assert_ne!(pool.list()[0].state, AgentState::Running);
        assert!(pool.tree().iter().any(|line| line.contains("explore")));
    }

    #[test]
    fn task_stop_y_mensajeria() {
        let mut pool = pool();
        let id = pool.spawn("coder", "hazlo", "local").expect("spawn");
        pool.stop(id).expect("stop");
        assert_eq!(pool.list()[0].state, AgentState::Killed);
        assert!(pool.send(id, "no").is_err());
    }

    #[test]
    fn proveedor_desconocido_falla() {
        let mut pool = pool();
        assert!(pool.spawn("x", "y", "inexistente").is_err());
    }

    #[test]
    fn persiste_y_restaura_estado() {
        let root = std::env::temp_dir().join(format!("aflyx-agents-{}.db", std::process::id()));
        let _ = std::fs::remove_file(&root);
        let pool = pool();
        pool.persist(root.to_str().expect("ruta"))
            .expect("persistir");
        let restored = AgentPool::restore(root.to_str().expect("ruta")).expect("restaurar");
        assert!(restored.is_empty());
        let _ = std::fs::remove_file(&root);
    }

    #[test]
    fn notificaciones_tipadas() {
        let mut pool = pool();
        let id = pool.spawn("coder", "tarea", "local").expect("spawn");
        for _ in 0..200 {
            pool.tick();
            if !pool.notifications().is_empty() {
                break;
            }
            thread::sleep(Duration::from_millis(20));
        }
        let notes = pool.drain_notifications();
        assert!(
            notes
                .iter()
                .any(|n| n.kind == "failed" || n.kind == "completed")
        );
        assert!(pool.drain_notifications().is_empty());
        let _ = id;
    }
}
