//! Governed outbound MCP client. Uses the official rmcp client transports.
//! Per-server lazy connections are reused and reaped after five idle minutes; no
//! arbitrary command, shell expansion, or unapproved tool call is accepted.
use crate::config::{Config, McpServerConfig};
use anyhow::{bail, Context};
use rmcp::{
    model::{CallToolRequestParams, PaginatedRequestParams},
    service::{RoleClient, RunningService},
    transport::{
        streamable_http_client::StreamableHttpClientTransportConfig, StreamableHttpClientTransport,
        TokioChildProcess,
    },
    ServiceExt,
};
use serde_json::Value;
use std::{
    collections::HashMap,
    sync::{Mutex, OnceLock},
    time::{Duration, Instant},
};
use tokio::process::Command;

fn find<'a>(cfg: &'a Config, name: &str) -> anyhow::Result<&'a McpServerConfig> {
    cfg.mcp_servers
        .iter()
        .find(|s| s.name == name && s.enabled)
        .ok_or_else(|| anyhow::anyhow!("MCP server is not configured or disabled"))
}

async fn connect_stdio(
    cfg: &Config,
    spec: &McpServerConfig,
) -> anyhow::Result<RunningService<RoleClient, ()>> {
    let executable = spec.command.as_ref().context("missing stdio executable")?;
    let canonical = std::fs::canonicalize(executable)
        .with_context(|| format!("resolving MCP executable {}", executable.display()))?;
    if !canonical.is_file() {
        bail!("MCP executable is not a regular file");
    }
    let mut command = Command::new(&canonical);
    command
        .args(&spec.args)
        .current_dir(&cfg.workspace.root)
        .env_clear()
        .kill_on_drop(true);
    for key in &spec.pass_env {
        if let Some(value) = std::env::var_os(key) {
            command.env(key, value);
        }
    }
    let transport = TokioChildProcess::new(command)?;
    let client = ().serve(transport).await.context("MCP stdio initialize handshake failed")?;
    Ok(client)
}

async fn connect_http(spec: &McpServerConfig) -> anyhow::Result<RunningService<RoleClient, ()>> {
    let raw = spec.url.as_deref().context("missing MCP HTTP URL")?;
    let mut transport_config = StreamableHttpClientTransportConfig::with_uri(raw)
        .max_concurrent_requests(2)
        .max_json_response_size(1024 * 1024)
        .max_sse_event_size(1024 * 1024);
    if let Some(env_name) = &spec.bearer_token_env {
        let token = std::env::var(env_name)
            .with_context(|| format!("missing MCP bearer token environment variable {env_name}"))?;
        if token.is_empty() || token.bytes().any(|b| b.is_ascii_control()) {
            bail!("invalid MCP bearer token");
        }
        transport_config = transport_config.auth_header(token);
    }
    let transport = StreamableHttpClientTransport::from_config(transport_config);
    let client = ()
        .serve(transport)
        .await
        .context("MCP Streamable HTTP initialize handshake failed")?;
    Ok(client)
}

async fn connect(
    cfg: &Config,
    spec: &McpServerConfig,
) -> anyhow::Result<RunningService<RoleClient, ()>> {
    match spec.transport.as_str() {
        "stdio" => connect_stdio(cfg, spec).await,
        "streamable_http" => connect_http(spec).await,
        _ => bail!("unsupported MCP transport"),
    }
}

struct PoolEntry {
    client: std::sync::Arc<tokio::sync::Mutex<RunningService<RoleClient, ()>>>,
    last_used: Instant,
}
pub struct McpManager {
    cfg: std::sync::Arc<Config>,
    clients: tokio::sync::Mutex<HashMap<String, PoolEntry>>,
}
impl McpManager {
    pub fn new(cfg: std::sync::Arc<Config>) -> Self {
        Self {
            cfg,
            clients: tokio::sync::Mutex::new(HashMap::new()),
        }
    }

    async fn client(
        &self,
        name: &str,
    ) -> anyhow::Result<std::sync::Arc<tokio::sync::Mutex<RunningService<RoleClient, ()>>>> {
        let spec = (*find(&self.cfg, name)?).clone();
        // Never hold the pool lock across awaits: clone the entry and release it.
        let existing = {
            let mut clients = self.clients.lock().await;
            clients.get_mut(name).map(|entry| {
                entry.last_used = Instant::now();
                entry.client.clone()
            })
        };
        if let Some(client) = existing {
            let alive = !client.lock().await.is_closed();
            if alive {
                return Ok(client);
            }
            // The session is dead: drop it so the next call reconnects.
            let mut clients = self.clients.lock().await;
            if clients
                .get(name)
                .is_some_and(|entry| std::sync::Arc::ptr_eq(&entry.client, &client))
            {
                clients.remove(name);
            }
        }
        let connected = tokio::time::timeout(Duration::from_secs(15), connect(&self.cfg, &spec))
            .await
            .context("MCP connection timed out")?;
        let client = match connected {
            Ok(client) => std::sync::Arc::new(tokio::sync::Mutex::new(client)),
            Err(e) => {
                // A failed handshake must not leave a stale entry behind.
                self.discard_dead(name).await;
                return Err(e);
            }
        };
        self.clients.lock().await.insert(
            name.to_owned(),
            PoolEntry {
                client: client.clone(),
                last_used: Instant::now(),
            },
        );
        Ok(client)
    }

    /// Remove a pooled entry whose session is closed, without holding the pool
    /// lock across the per-client await.
    async fn discard_dead(&self, name: &str) {
        let client = self
            .clients
            .lock()
            .await
            .get(name)
            .map(|entry| entry.client.clone());
        let Some(client) = client else { return };
        let dead = match client.try_lock() {
            Ok(guard) => guard.is_closed(),
            Err(_) => false,
        };
        if dead {
            let mut clients = self.clients.lock().await;
            if clients
                .get(name)
                .is_some_and(|entry| std::sync::Arc::ptr_eq(&entry.client, &client))
            {
                clients.remove(name);
            }
        }
    }

    /// Drop inactive protocol sessions after five minutes. Child processes use kill_on_drop.
    pub async fn reap_idle(&self) -> usize {
        let mut clients = self.clients.lock().await;
        let before = clients.len();
        clients.retain(|_, entry| entry.last_used.elapsed() < Duration::from_secs(300));
        before - clients.len()
    }

    pub async fn list_servers(&self) -> Value {
        Value::Array(self.cfg.mcp_servers.iter().map(|s| serde_json::json!({
            "name":s.name,"transport":s.transport,"enabled":s.enabled,
            "allowed_tools":s.allowed_tools,"invocation_enabled":!s.allowed_tools.is_empty()
        })).collect())
    }

    pub async fn list_tools(&self, name: &str, cursor: Option<String>) -> anyhow::Result<Value> {
        let spec = find(&self.cfg, name)?;
        let cache_key = format!("{}:{}", name, cursor.as_deref().unwrap_or(""));
        if let Some(value) = cache_get(&cache_key) {
            return Ok(value);
        }
        let client = self.client(name).await?;
        let client = client.lock().await;
        let page = cursor.map(|cursor| PaginatedRequestParams::default().with_cursor(Some(cursor)));
        let result = tokio::time::timeout(Duration::from_secs(30), client.peer().list_tools(page))
            .await
            .context("MCP tools/list timed out")?
            .context("MCP tools/list failed")?;
        let next_cursor = result.next_cursor.clone();
        let mut total = 0usize;
        let mut tools = Vec::new();
        for tool in result.tools.into_iter().take(512) {
            let schema = serde_json::to_value(&tool.input_schema)?;
            let schema_bytes = serde_json::to_vec(&schema)?.len();
            let include_schema =
                schema_bytes <= 64 * 1024 && total.saturating_add(schema_bytes) <= 256 * 1024;
            if include_schema {
                total += schema_bytes;
            }
            let allowed = spec.allowed_tools.iter().any(|v| v == &tool.name);
            let name = tool.name.chars().take(128).collect::<String>();
            let description = tool
                .description
                .map(|v| v.chars().take(4096).collect::<String>());
            tools.push(serde_json::json!({
                "name":name,"description":description,
                "input_schema":if include_schema { schema } else { Value::Null },
                "schema_deferred":!include_schema,"allowed":allowed
            }));
        }
        let value = serde_json::json!({"server":name,"tools":tools,"next_cursor":next_cursor,"has_more":next_cursor.is_some(),"schema_bytes_included":total,"schema_budget_bytes":262144,"tool_limit":512,"invocation_requires_exact_allowlist":true});
        cache_put(&cache_key, value.clone());
        Ok(value)
    }

    pub async fn call_tool(
        &self,
        name: &str,
        tool_name: &str,
        arguments: Value,
    ) -> anyhow::Result<Value> {
        let spec = find(&self.cfg, name)?;
        if !spec.allowed_tools.iter().any(|v| v == tool_name) {
            bail!("MCP tool invocation denied: exact tool name is not in allowed_tools");
        }
        let arguments = match arguments {
            Value::Object(map) => map,
            _ => bail!("MCP tool arguments must be a JSON object"),
        };
        if serde_json::to_vec(&arguments)?.len() > 256 * 1024 {
            bail!("MCP tool arguments exceed 256 KiB");
        }
        let client = self.client(name).await?;
        let client = client.lock().await;
        let params = CallToolRequestParams::new(tool_name.to_owned()).with_arguments(arguments);
        let result = tokio::time::timeout(Duration::from_secs(60), client.peer().call_tool(params))
            .await
            .context("MCP tool call timed out")??;
        let output = serde_json::to_value(result)?;
        if serde_json::to_vec(&output)?.len() > 1024 * 1024 {
            bail!("MCP tool response exceeds 1 MiB");
        }
        Ok(output)
    }
}

struct CachedTools {
    created: Instant,
    value: Value,
}
fn tool_cache() -> &'static Mutex<HashMap<String, CachedTools>> {
    static CACHE: OnceLock<Mutex<HashMap<String, CachedTools>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}
fn cache_get(name: &str) -> Option<Value> {
    let mut cache = tool_cache().lock().ok()?;
    let entry = cache.get(name)?;
    if entry.created.elapsed() > Duration::from_secs(30) {
        cache.remove(name);
        return None;
    }
    Some(entry.value.clone())
}
fn cache_put(name: &str, value: Value) {
    if let Ok(mut cache) = tool_cache().lock() {
        if cache.len() >= 128 {
            if let Some(key) = cache.keys().next().cloned() {
                cache.remove(&key);
            }
        }
        cache.insert(
            name.to_owned(),
            CachedTools {
                created: Instant::now(),
                value,
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn server_lookup_requires_enabled_exact_name() {
        let cfg: Config = toml::from_str(
            r#"
            [server]
bind = "127.0.0.1:8787"
[storage]
database = "/tmp/a.sqlite"
[automation]
[budgets]
[[mcp_servers]]
name = "git"
enabled = false
command = "/usr/bin/git"
"#,
        )
        .unwrap();
        assert!(find(&cfg, "git").is_err());
        assert!(find(&cfg, "../git").is_err());
    }

    fn find_in_path(name: &str) -> std::path::PathBuf {
        std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default())
            .map(|dir| dir.join(name))
            .find(|p| p.is_file())
            .unwrap_or_else(|| panic!("{name} not found in PATH"))
    }

    #[tokio::test]
    async fn pool_lock_is_not_held_while_connecting() {
        // Un proceso que nunca habla MCP mantiene `connect` ocupado hasta que termina.
        #[cfg(windows)]
        let (program, args) = (
            find_in_path("cmd.exe"),
            vec!["/C".to_string(), "ping -n 3 127.0.0.1 >NUL".to_string()],
        );
        #[cfg(not(windows))]
        let (program, args) = (
            find_in_path("sh"),
            vec!["-c".to_string(), "sleep 2".to_string()],
        );
        let cfg: Config = toml::from_str(&format!(
            r#"
            [server]
bind = "127.0.0.1:8787"
[storage]
database = "/tmp/a.sqlite"
[automation]
[budgets]
[[mcp_servers]]
name = "slow"
enabled = true
command = {program:?}
args = {args:?}
"#
        ))
        .unwrap();
        let manager = McpManager::new(std::sync::Arc::new(cfg));
        let connect = manager.client("slow");
        let probe = async {
            tokio::time::sleep(Duration::from_millis(100)).await;
            // Adquiere el guard solo para comprobar que no está retenido y lo suelta
            // enseguida: retenerlo aquí bloquearía la limpieza de la entrada muerta.
            tokio::time::timeout(Duration::from_secs(1), manager.clients.lock())
                .await
                .map(drop)
        };
        let (connected, probe) = tokio::join!(connect, probe);
        assert!(
            connected.is_err(),
            "the fake server cannot complete a handshake"
        );
        assert!(probe.is_ok(), "the pool lock was held while connecting");
        assert!(manager.clients.lock().await.is_empty());
    }
}
