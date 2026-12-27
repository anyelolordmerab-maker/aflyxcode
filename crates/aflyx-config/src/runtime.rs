//! Aflyx process-level settings embedded in the canonical vendor location config.
//!
//! The upstream Info schema remains intact; Aflyx-only runtime controls live under the reserved
//! top-level "aflyx" namespace so the config loader, merge rules and file permissions stay unified.

use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

use crate::decode::Decode;
use serde_json::Value;

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct AflyxRuntime {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub server: Option<ServerSettings>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub storage: Option<StorageSettings>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub workspace: Option<WorkspaceSettings>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub automation: Option<AutomationSettings>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub budgets: Option<BudgetSettings>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tools: Option<ToolsSettings>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mcp: Option<McpSettings>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub provider_priority: Option<IndexMap<String, i32>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub provider_pricing_source: Option<IndexMap<String, String>>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ServerSettings {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bind: Option<String>,
    /// Name of the environment variable containing the server bearer/password secret.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub api_token_env: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct StorageSettings {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub database: Option<PathBuf>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct WorkspaceSettings {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub root: Option<PathBuf>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct AutomationSettings {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tick_seconds: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub allowed_executables: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub allowed_termux_commands: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_runtime_seconds: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct BudgetSettings {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub daily_usd: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ToolsSettings {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_steps: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub allowed_domains: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub auto_commit: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct McpSettings {
    /// Legacy exact tool allowlists are retained until the vendor permission adapter enforces them.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub allowed_tools: Option<IndexMap<String, Vec<String>>>,
}

impl Decode for AflyxRuntime {
    fn decode(value: &Value) -> Option<Self> {
        serde_json::from_value(value.clone()).ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aflyx_runtime_extension_round_trips_without_losing_paths_or_policy() {
        let value = serde_json::json!({
            "server": { "bind": "127.0.0.1:8787", "api_token_env": "AFLYX_API_TOKEN" },
            "storage": { "database": "/var/lib/aflyx/aflyx.db" },
            "workspace": { "root": "/work/project" },
            "automation": {
                "tick_seconds": 5,
                "allowed_executables": ["cargo", "git"],
                "allowed_termux_commands": [],
                "max_runtime_seconds": 900
            },
            "budgets": { "daily_usd": 12.5 },
            "tools": { "max_steps": 16, "allowed_domains": ["example.com"], "auto_commit": false },
            "mcp": { "allowed_tools": { "filesystem": ["read_file"] } },
            "provider_priority": { "openai-compatible": 10 }
        });
        let decoded = AflyxRuntime::decode(&value).unwrap();
        let encoded = serde_json::to_value(decoded).unwrap();
        assert_eq!(encoded, value);
    }
}


// ---------------------------------------------------------------------------------------------
// One-time migration from the retired aflyx.toml process configuration.
// ---------------------------------------------------------------------------------------------

use anyhow::{Context, bail};
use std::collections::{BTreeSet, HashMap};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::net::SocketAddr;
use std::path::Path;

#[derive(Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct LegacyConfig {
    server: LegacyServer,
    storage: LegacyStorage,
    workspace: LegacyWorkspace,
    automation: LegacyAutomation,
    budgets: LegacyBudget,
    providers: Vec<LegacyProvider>,
    mcp_servers: Vec<LegacyMcpServer>,
    tools: LegacyTools,
}

impl Default for LegacyConfig {
    fn default() -> Self {
        Self {
            server: LegacyServer::default(),
            storage: LegacyStorage::default(),
            workspace: LegacyWorkspace::default(),
            automation: LegacyAutomation::default(),
            budgets: LegacyBudget::default(),
            providers: Vec::new(),
            mcp_servers: Vec::new(),
            tools: LegacyTools::default(),
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct LegacyServer {
    bind: String,
    api_token_env: String,
}
impl Default for LegacyServer {
    fn default() -> Self {
        Self { bind: "127.0.0.1:8787".into(), api_token_env: "AFLYX_API_TOKEN".into() }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct LegacyStorage { database: PathBuf }
impl Default for LegacyStorage {
    fn default() -> Self { Self { database: PathBuf::from("./.aflyx/aflyx.sqlite3") } }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct LegacyWorkspace { root: PathBuf }
impl Default for LegacyWorkspace {
    fn default() -> Self { Self { root: PathBuf::from(".") } }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct LegacyAutomation {
    tick_seconds: u64,
    allowed_executables: Vec<String>,
    allowed_termux_commands: Vec<String>,
    max_runtime_seconds: u64,
}
impl Default for LegacyAutomation {
    fn default() -> Self {
        Self {
            tick_seconds: 5,
            allowed_executables: ["cargo","git","node","npm","bun","python3"].into_iter().map(str::to_string).collect(),
            allowed_termux_commands: Vec::new(),
            max_runtime_seconds: 900,
        }
    }
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
struct LegacyBudget { daily_usd: f64 }

#[derive(Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct LegacyTools {
    allow_write: bool,
    allow_shell: bool,
    max_steps: usize,
    allowed_domains: Vec<String>,
    auto_commit: bool,
}
impl Default for LegacyTools {
    fn default() -> Self {
        Self { allow_write: false, allow_shell: false, max_steps: 16, allowed_domains: Vec::new(), auto_commit: false }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct LegacyProvider {
    name: String,
    kind: String,
    base_url: String,
    api_key_env: String,
    model: String,
    pricing_mode: String,
    pricing_source: String,
    priority: i32,
    enabled: bool,
    input_usd_per_million: f64,
    output_usd_per_million: f64,
}
impl Default for LegacyProvider {
    fn default() -> Self {
        Self {
            name: String::new(), kind: "openai_compatible".into(), base_url: String::new(),
            api_key_env: String::new(), model: String::new(), pricing_mode: "unknown".into(),
            pricing_source: String::new(), priority: 0, enabled: false,
            input_usd_per_million: 0.0, output_usd_per_million: 0.0,
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct LegacyMcpServer {
    name: String,
    transport: String,
    enabled: bool,
    command: Option<PathBuf>,
    args: Vec<String>,
    pass_env: Vec<String>,
    allowed_tools: Vec<String>,
    url: Option<String>,
    bearer_token_env: Option<String>,
}
impl Default for LegacyMcpServer {
    fn default() -> Self {
        Self {
            name: String::new(), transport: "stdio".into(), enabled: false, command: None,
            args: Vec::new(), pass_env: Vec::new(), allowed_tools: Vec::new(),
            url: None, bearer_token_env: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LegacyConfigMigrationReport {
    pub destination: PathBuf,
    pub providers_migrated: usize,
    pub mcp_servers_migrated: usize,
    pub enabled_provider: Option<String>,
    pub migrated_fields: Vec<String>,
    pub transformed_fields: Vec<String>,
    pub pending_fields: Vec<String>,
    pub warnings: Vec<String>,
}

fn valid_env_name(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 128
        && value.bytes().all(|byte| byte.is_ascii_uppercase() || byte.is_ascii_digit() || byte == b'_')
}

fn loopback_host(host: &str) -> bool {
    let host = host.strip_prefix('[').and_then(|value| value.strip_suffix(']')).unwrap_or(host);
    host.eq_ignore_ascii_case("localhost")
        || host.parse::<std::net::IpAddr>().is_ok_and(|ip| ip.is_loopback())
}

fn validate_secure_url(value: &str, label: &str, allow_query: bool) -> anyhow::Result<()> {
    let url = url::Url::parse(value).with_context(|| format!("{label} URL is invalid"))?;
    let host = url.host_str().unwrap_or_default();
    anyhow::ensure!(
        url.scheme() == "https" || (url.scheme() == "http" && loopback_host(host)),
        "{label} URL must use HTTPS except loopback"
    );
    anyhow::ensure!(
        url.username().is_empty() && url.password().is_none() && url.fragment().is_none(),
        "{label} URL cannot contain credentials or fragments"
    );
    anyhow::ensure!(allow_query || url.query().is_none(), "{label} URL cannot contain query parameters");
    Ok(())
}

fn resolve_legacy_path(path: PathBuf, base: &Path) -> PathBuf {
    if path.is_absolute() { path } else { base.join(path) }
}

fn validate_legacy(config: &LegacyConfig, env: &HashMap<String, String>) -> anyhow::Result<()> {
    let address: SocketAddr = config.server.bind.parse().context("server.bind must be a socket address")?;
    anyhow::ensure!(address.ip().is_loopback(), "non-loopback bind is disabled; use a separately authenticated TLS gateway");
    anyhow::ensure!(valid_env_name(&config.server.api_token_env), "server.api_token_env is invalid");
    let token = env
        .get(&config.server.api_token_env)
        .cloned()
        .or_else(|| std::env::var(&config.server.api_token_env).ok())
        .unwrap_or_default();
    anyhow::ensure!(
        token.len() >= 32 && token.bytes().all(|byte| byte.is_ascii_graphic()),
        "{} must be configured with at least 32 characters",
        config.server.api_token_env
    );
    anyhow::ensure!(config.automation.tick_seconds > 0 && config.automation.max_runtime_seconds > 0, "automation timing values must be positive");
    anyhow::ensure!(config.automation.tick_seconds <= 86_400 && config.automation.max_runtime_seconds <= 86_400, "automation tick/runtime cannot exceed one day");
    for (label, values) in [
        ("automation.allowed_executables", &config.automation.allowed_executables),
        ("automation.allowed_termux_commands", &config.automation.allowed_termux_commands),
    ] {
        anyhow::ensure!(values.len() <= 128, "{label} exceeds 128 entries");
        let mut names = BTreeSet::new();
        for name in values {
            anyhow::ensure!(
                !name.is_empty() && name.len() <= 128
                    && name.bytes().all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b'.' | b'+')),
                "{label} contains an unsafe executable name"
            );
            anyhow::ensure!(names.insert(name), "{label} contains duplicate entry {name}");
        }
    }
    anyhow::ensure!(config.budgets.daily_usd.is_finite() && config.budgets.daily_usd >= 0.0, "budgets.daily_usd must be finite and non-negative");
    anyhow::ensure!(config.tools.max_steps > 0 && config.tools.max_steps <= 10_000, "tools.max_steps must be between 1 and 10000");
    anyhow::ensure!(config.mcp_servers.len() <= 16, "at most 16 MCP servers may be configured");

    let mut provider_names = BTreeSet::new();
    for provider in &config.providers {
        anyhow::ensure!(
            !provider.name.is_empty() && provider.name.len() <= 64
                && provider.name.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_'),
            "provider names must be 1..=64 portable ASCII characters"
        );
        anyhow::ensure!(provider_names.insert(provider.name.clone()), "duplicate provider name: {}", provider.name);
        anyhow::ensure!(matches!(provider.kind.as_str(), "openai_compatible" | "anthropic" | "gemini"), "provider {} has unsupported kind {}", provider.name, provider.kind);
        anyhow::ensure!(valid_env_name(&provider.api_key_env), "provider {} api_key_env is invalid", provider.name);
        anyhow::ensure!(!provider.model.trim().is_empty(), "provider {} requires a model", provider.name);
        anyhow::ensure!(provider.input_usd_per_million.is_finite() && provider.output_usd_per_million.is_finite()
            && provider.input_usd_per_million >= 0.0 && provider.output_usd_per_million >= 0.0,
            "provider {} prices must be finite and non-negative", provider.name);
        if provider.enabled {
            anyhow::ensure!(!provider.base_url.is_empty(), "enabled provider {} requires base_url", provider.name);
            validate_secure_url(&provider.base_url, &format!("provider {}", provider.name), true)?;
            match provider.pricing_mode.as_str() {
                "known" if provider.input_usd_per_million > 0.0 || provider.output_usd_per_million > 0.0 => {}
                "free" if provider.input_usd_per_million == 0.0 && provider.output_usd_per_million == 0.0 => {}
                "unknown" => bail!("provider {} has unknown pricing; set known rates or explicitly mark genuinely free", provider.name),
                _ => bail!("provider {} pricing_mode and token rates are inconsistent", provider.name),
            }
        }
    }

    let mut mcp_names = BTreeSet::new();
    for server in &config.mcp_servers {
        anyhow::ensure!(
            !server.name.is_empty() && server.name.len() <= 64
                && server.name.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_'),
            "MCP server names must be 1..=64 portable ASCII characters"
        );
        anyhow::ensure!(mcp_names.insert(server.name.clone()), "duplicate MCP server name: {}", server.name);
        anyhow::ensure!(matches!(server.transport.as_str(), "stdio" | "streamable_http"), "MCP server {} has unsupported transport", server.name);
        anyhow::ensure!(server.allowed_tools.len() <= 128
            && server.allowed_tools.iter().all(|tool| !tool.trim().is_empty() && tool.len() <= 128 && !tool.contains('*')),
            "MCP allowed_tools for {} must be exact names and at most 128 entries", server.name);
        anyhow::ensure!(server.pass_env.len() <= 32 && server.pass_env.iter().all(|name| valid_env_name(name)),
            "MCP pass_env for {} contains invalid names or exceeds 32 entries", server.name);
        if let Some(name) = &server.bearer_token_env {
            anyhow::ensure!(valid_env_name(name), "MCP bearer_token_env for {} is invalid", server.name);
        }
        if server.transport == "stdio" {
            let command = server.command.as_ref().context("stdio MCP server requires an absolute command")?;
            anyhow::ensure!(command.is_absolute(), "MCP stdio command for {} must be absolute", server.name);
            anyhow::ensure!(server.args.len() <= 64 && server.args.iter().all(|arg| arg.len() <= 4096), "MCP args for {} exceed bounds", server.name);
            anyhow::ensure!(server.url.is_none() && server.bearer_token_env.is_none(), "stdio MCP server {} cannot define HTTP fields", server.name);
            if server.enabled {
                let resolved = fs::canonicalize(command).with_context(|| format!("resolving MCP executable for {}", server.name))?;
                anyhow::ensure!(resolved.is_file(), "MCP command for {} is not a regular file", server.name);
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    anyhow::ensure!(fs::metadata(&resolved)?.permissions().mode() & 0o111 != 0, "MCP command for {} is not executable", server.name);
                }
            }
        } else {
            anyhow::ensure!(server.command.is_none() && server.args.is_empty() && server.pass_env.is_empty(),
                "HTTP MCP server {} cannot define stdio fields", server.name);
            let url = server.url.as_deref().context("HTTP MCP server requires url")?;
            validate_secure_url(url, &format!("MCP server {}", server.name), false)?;
        }
    }
    for domain in &config.tools.allowed_domains {
        anyhow::ensure!(!domain.trim().is_empty() && domain.len() <= 253
            && !domain.chars().any(char::is_whitespace)
            && !domain.contains('/') && !domain.contains('*'),
            "tools.allowed_domains contains an invalid domain");
        let parsed = url::Url::parse(&format!("https://{domain}"))
            .context("tools.allowed_domains contains an invalid host")?;
        anyhow::ensure!(
            parsed.host_str().is_some()
                && parsed.username().is_empty()
                && parsed.password().is_none()
                && parsed.port().is_none()
                && parsed.path() == "/"
                && parsed.query().is_none()
                && parsed.fragment().is_none(),
            "tools.allowed_domains entries must be hostnames without ports or paths"
        );
    }
    Ok(())
}

fn provider_package(kind: &str) -> &'static str {
    match kind {
        "openai_compatible" => "@ai-sdk/openai-compatible",
        "anthropic" => "@ai-sdk/anthropic",
        "gemini" => "@ai-sdk/google",
        _ => unreachable!("provider kind validated"),
    }
}

/// Convert the legacy TOML into one vendor Info document without writing files.
/// Existing secrets are never read into the document; only environment variable names are retained.
pub fn convert_legacy_toml(
    raw: &str,
    source: &Path,
    env: &HashMap<String, String>,
) -> anyhow::Result<(Value, LegacyConfigMigrationReport)> {
    let mut config: LegacyConfig = toml::from_str(raw).context("parsing legacy Aflyx TOML")?;
    if let Some(value) = env.get("AFLYX_BIND") { config.server.bind = value.clone(); }
    if let Some(value) = env.get("AFLYX_DATABASE") { config.storage.database = value.into(); }
    if let Some(value) = env.get("AFLYX_WORKSPACE") { config.workspace.root = value.into(); }

    let parent = source.parent().filter(|path| !path.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let base = fs::canonicalize(parent).unwrap_or(std::env::current_dir()?);
    config.storage.database = resolve_legacy_path(config.storage.database, &base);
    config.workspace.root = resolve_legacy_path(config.workspace.root, &base);
    anyhow::ensure!(config.workspace.root.is_absolute() && config.workspace.root.is_dir(),
        "workspace.root must resolve to an existing absolute directory");
    validate_legacy(&config, env)?;

    let mut root = serde_json::Map::new();
    root.insert("$schema".into(), Value::String("https://aflyxcode.pages.dev/schema/config.json".into()));
    let mut providers = serde_json::Map::new();
    let mut provider_priority = IndexMap::new();
    let mut provider_pricing_source = IndexMap::new();
    for provider in &config.providers {
        let mut model = serde_json::Map::new();
        model.insert("name".into(), Value::String(provider.model.clone()));
        model.insert("disabled".into(), Value::Bool(!provider.enabled));
        if provider.pricing_mode == "known" || provider.pricing_mode == "free" {
            model.insert("cost".into(), serde_json::json!({
                "input": provider.input_usd_per_million,
                "output": provider.output_usd_per_million
            }));
        }
        let mut models = serde_json::Map::new();
        models.insert(provider.model.clone(), Value::Object(model));
        providers.insert(provider.name.clone(), serde_json::json!({
            "name": provider.name,
            "env": [provider.api_key_env],
            "package": provider_package(&provider.kind),
            "settings": { "baseURL": provider.base_url },
            "models": models
        }));
        provider_priority.insert(provider.name.clone(), provider.priority);
        if !provider.pricing_source.is_empty() {
            provider_pricing_source.insert(provider.name.clone(), provider.pricing_source.clone());
        }
    }
    if !providers.is_empty() {
        root.insert("providers".into(), Value::Object(providers));
    }
    let enabled_provider = config.providers.iter().enumerate()
        .filter(|(_, provider)| provider.enabled)
        .max_by_key(|(index, provider)| (provider.priority, *index))
        .map(|(_, provider)| provider);
    if let Some(provider) = enabled_provider {
        root.insert("model".into(), serde_json::json!({
            "providerID": provider.name,
            "model": provider.model
        }));
    }

    let mut mcp_servers = serde_json::Map::new();
    let mut allowed_tools = IndexMap::new();
    for server in &config.mcp_servers {
        allowed_tools.insert(server.name.clone(), server.allowed_tools.clone());
        let value = if server.transport == "stdio" {
            let mut command = vec![server.command.as_ref().unwrap().to_string_lossy().into_owned()];
            command.extend(server.args.clone());
            let environment: serde_json::Map<String, Value> = server.pass_env.iter()
                .map(|name| (name.clone(), Value::String(format!("{{env:{name}}}"))))
                .collect();
            serde_json::json!({
                "type": "local",
                "command": command,
                "cwd": config.workspace.root.to_string_lossy(),
                "environment": environment,
                "disabled": !server.enabled
            })
        } else {
            let mut headers = serde_json::Map::new();
            if let Some(name) = &server.bearer_token_env {
                headers.insert("Authorization".into(), Value::String(format!("Bearer {{env:{name}}}")));
            }
            serde_json::json!({
                "type": "remote",
                "url": server.url,
                "headers": headers,
                "disabled": !server.enabled
            })
        };
        mcp_servers.insert(server.name.clone(), value);
    }
    if !mcp_servers.is_empty() {
        root.insert("mcp".into(), serde_json::json!({ "servers": mcp_servers }));
    }

    root.insert("automations".into(), Value::Bool(true));
    let mut permission_rules = vec![
        serde_json::json!({
            "action": "edit",
            "resource": "*",
            "effect": if config.tools.allow_write { "allow" } else { "ask" }
        }),
        serde_json::json!({
            "action": "shell",
            "resource": "*",
            "effect": if config.tools.allow_shell { "allow" } else { "ask" }
        }),
    ];
    if !config.tools.allowed_domains.is_empty() {
        // A non-empty legacy allowlist becomes an explicit webfetch deny-by-default policy.
        permission_rules.push(serde_json::json!({
            "action": "webfetch", "resource": "*", "effect": "deny"
        }));
        let mut origins = BTreeSet::new();
        for domain in &config.tools.allowed_domains {
            let https = url::Url::parse(&format!("https://{domain}"))?;
            let http = url::Url::parse(&format!("http://{domain}"))?;
            origins.insert(https.origin().ascii_serialization());
            origins.insert(http.origin().ascii_serialization());
        }
        for origin in origins {
            permission_rules.push(serde_json::json!({
                "action": "webfetch", "resource": origin, "effect": "allow"
            }));
            permission_rules.push(serde_json::json!({
                "action": "webfetch", "resource": format!("{origin}/*"), "effect": "allow"
            }));
        }
    }
    root.insert("permissions".into(), Value::Array(permission_rules));

    let extension = AflyxRuntime {
        server: Some(ServerSettings {
            bind: Some(config.server.bind.clone()),
            api_token_env: Some(config.server.api_token_env.clone()),
        }),
        storage: Some(StorageSettings { database: Some(config.storage.database.clone()) }),
        workspace: Some(WorkspaceSettings { root: Some(config.workspace.root.clone()) }),
        automation: Some(AutomationSettings {
            tick_seconds: Some(config.automation.tick_seconds),
            allowed_executables: Some(config.automation.allowed_executables.clone()),
            allowed_termux_commands: Some(config.automation.allowed_termux_commands.clone()),
            max_runtime_seconds: Some(config.automation.max_runtime_seconds),
        }),
        budgets: Some(BudgetSettings { daily_usd: Some(config.budgets.daily_usd) }),
        tools: Some(ToolsSettings {
            max_steps: Some(config.tools.max_steps),
            allowed_domains: Some(config.tools.allowed_domains.clone()),
            auto_commit: Some(config.tools.auto_commit),
        }),
        mcp: Some(McpSettings { allowed_tools: Some(allowed_tools) }),
        provider_priority: Some(provider_priority),
        provider_pricing_source: Some(provider_pricing_source),
    };
    root.insert("aflyx".into(), serde_json::to_value(extension)?);

    let info = crate::schema::Info::from_value(&Value::Object(root.clone()))
        .context("legacy settings could not be represented by the vendor config schema")?;
    let document = info.to_value();
    Ok((
        document,
        LegacyConfigMigrationReport {
            destination: PathBuf::new(),
            providers_migrated: config.providers.len(),
            mcp_servers_migrated: config.mcp_servers.len(),
            enabled_provider: enabled_provider.map(|provider| provider.name.clone()),
            migrated_fields: vec![
                "server.bind".into(),
                "server.api_token_env".into(),
                "storage.database".into(),
                "workspace.root".into(),
                "automation.tick_seconds".into(),
                "automation.allowed_executables".into(),
                "automation.allowed_termux_commands".into(),
                "automation.max_runtime_seconds".into(),
                "budgets.daily_usd".into(),
                "providers".into(),
                "mcp_servers".into(),
                "tools.allow_write".into(),
                "tools.allow_shell".into(),
                "tools.max_steps".into(),
                "tools.allowed_domains".into(),
                "tools.auto_commit".into(),
            ],
            transformed_fields: vec![
                "providers.kind -> vendor package".into(),
                "providers.priority -> default model + aflyx.provider_priority".into(),
                "providers.pricing_source -> aflyx.provider_pricing_source".into(),
                "mcp_servers.pass_env -> vendor environment placeholders".into(),
                "mcp_servers.bearer_token_env -> Authorization header placeholder".into(),
                "tools.allowed_domains -> webfetch deny-by-default permission rules".into(),
                "tools.allow_write/allow_shell -> vendor allow/ask rules".into(),
            ],
            pending_fields: vec![
                "budgets.daily_usd: persisted; enforcement pending".into(),
                "tools.auto_commit: persisted; enforcement pending".into(),
                "mcp_servers.allowed_tools: persisted; enforcement pending".into(),
            ],
            warnings: vec![
                "Daily budget, auto_commit and MCP per-tool allowlists are preserved but not yet enforced.".into(),
                "Scheduler polling is capped at the vendor 30-second lease ceiling.".into(),
            ],
        },
    ))
}

/// Atomically create the canonical global vendor config from a legacy TOML file.
/// Existing vendor config is never overwritten; the source TOML remains untouched.
pub fn migrate_legacy_file(source: &Path, destination: &Path) -> anyhow::Result<LegacyConfigMigrationReport> {
    anyhow::ensure!(source.is_file(), "legacy config does not exist: {}", source.display());
    let json_config = destination.with_file_name("aflyx.json");
    anyhow::ensure!(
        !destination.exists() && !json_config.exists(),
        "vendor config already exists; refusing to overwrite or shadow it: {}",
        destination.parent().unwrap_or(Path::new(".")).display()
    );
    let raw = fs::read_to_string(source).with_context(|| format!("reading {}", source.display()))?;
    let env: HashMap<String, String> = std::env::vars().collect();
    let (document, mut report) = convert_legacy_toml(&raw, source, &env)?;
    let bytes = serde_json::to_vec_pretty(&document)?;
    write_private_atomic(destination, &bytes)?;
    report.destination = destination.to_path_buf();
    Ok(report)
}

fn write_private_atomic(path: &Path, bytes: &[u8]) -> anyhow::Result<()> {
    let parent = path.parent().context("config destination has no parent directory")?;
    fs::create_dir_all(parent)?;
    let temporary = parent.join(format!(".aflyx-config-migrate-{}-{}.tmp", std::process::id(), uuid::Uuid::new_v4()));
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let result = (|| -> anyhow::Result<()> {
        let mut file = options.open(&temporary)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&temporary, path)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(path, fs::Permissions::from_mode(0o600))?;
        }
        Ok(())
    })();
    if result.is_err() { let _ = fs::remove_file(&temporary); }
    result
}


/// Merge an overlay into this process-level settings document. Objects merge recursively; a
/// value present in the higher-priority file replaces the lower-priority value.
pub fn overlay(mut self, other: AflyxRuntime) -> AflyxRuntime {
    let mut base = serde_json::to_value(&self).unwrap_or(Value::Null);
    let incoming = serde_json::to_value(other).unwrap_or(Value::Null);
    merge_json(&mut base, incoming);
    self = serde_json::from_value(base).unwrap_or_default();
    self
}

fn merge_json(base: &mut Value, incoming: Value) {
    match (base, incoming) {
        (Value::Object(base), Value::Object(incoming)) => {
            for (key, value) in incoming {
                match base.get_mut(&key) {
                    Some(existing) => merge_json(existing, value),
                    None => { base.insert(key, value); }
                }
            }
        }
        (base, incoming) => *base = incoming,
    }
}

/// Load only the global Aflyx extension. Project-level config cannot change process bind/database
/// settings. aflyx.jsonc overlays aflyx.json, matching the vendor config precedence.
pub fn load_global(config_dir: &Path) -> anyhow::Result<Option<AflyxRuntime>> {
    let mut settings: Option<AflyxRuntime> = None;
    for name in crate::discovery::NAMES {
        let path = config_dir.join(name);
        match crate::load::load_file(&path)? {
            Some(crate::schema::Entry::Document { info, .. }) => {
                if let Some(extension) = info.aflyx {
                    settings = Some(match settings {
                        Some(current) => current.overlay(extension),
                        None => extension,
                    });
                }
            }
            Some(crate::schema::Entry::Directory { .. }) => {
                bail!("global config path is a directory: {}", path.display());
            }
            None if path.exists() => {
                bail!("global vendor config exists but could not be parsed: {}", path.display());
            }
            None => {}
        }
    }
    Ok(settings)
}


#[cfg(test)]
mod migration_tests {
    use super::*;

    #[test]
    fn legacy_toml_maps_into_vendor_fields_and_preserves_aflyx_extension() {
        let directory = tempfile::tempdir().unwrap();
        let source = directory.path().join("aflyx.toml");
        let raw = r#"
[server]
bind = "127.0.0.1:8787"
api_token_env = "AFLYX_API_TOKEN"

[storage]
database = ".aflyx/aflyx.sqlite3"

[workspace]
root = "."

[automation]
tick_seconds = 5
allowed_executables = ["cargo", "git"]
allowed_termux_commands = []
max_runtime_seconds = 900

[budgets]
daily_usd = 12.5

[tools]
allow_write = false
allow_shell = false
max_steps = 16
allowed_domains = ["example.com"]
auto_commit = false

[[providers]]
name = "openai-compatible"
kind = "openai_compatible"
base_url = "https://api.example.com/v1"
api_key_env = "TEST_API_KEY"
model = "test-model"
pricing_mode = "known"
pricing_source = "test-catalog"
priority = 10
enabled = true
input_usd_per_million = 1.0
output_usd_per_million = 2.0

[[mcp_servers]]
name = "filesystem"
transport = "stdio"
enabled = false
command = "/bin/echo"
args = ["ready"]
pass_env = ["HOME"]
allowed_tools = ["read_file"]
"#;
        let env = HashMap::from([("AFLYX_API_TOKEN".to_string(), "a".repeat(40))]);
        let (document, report) =
            convert_legacy_toml(raw, &source, &env).expect("legacy config should migrate");
        assert_eq!(report.providers_migrated, 1);
        assert_eq!(report.mcp_servers_migrated, 1);
        assert_eq!(report.enabled_provider.as_deref(), Some("openai-compatible"));
        assert!(report.migrated_fields.iter().any(|field| field == "server.bind"));
        assert!(report.transformed_fields.iter().any(|field| field.starts_with("tools.allowed_domains")));
        assert!(report.pending_fields.iter().any(|field| field.starts_with("budgets.daily_usd")));
        assert_eq!(document["model"]["providerID"], "openai-compatible");
        assert_eq!(document["providers"]["openai-compatible"]["env"][0], "TEST_API_KEY");
        assert_eq!(document["mcp"]["servers"]["filesystem"]["type"], "local");
        assert_eq!(document["permissions"][0]["effect"], "ask");
        assert!(document["permissions"].as_array().unwrap().iter().any(|rule| {
            rule["action"] == "webfetch" && rule["resource"] == "*" && rule["effect"] == "deny"
        }));
        assert!(document["permissions"].as_array().unwrap().iter().any(|rule| {
            rule["action"] == "webfetch"
                && rule["resource"] == "https://example.com/*"
                && rule["effect"] == "allow"
        }));
        assert_eq!(document["aflyx"]["server"]["api_token_env"], "AFLYX_API_TOKEN");
        assert_eq!(document["aflyx"]["mcp"]["allowed_tools"]["filesystem"][0], "read_file");
        assert_eq!(document["aflyx"]["budgets"]["daily_usd"], 12.5);
    }

    #[test]
    fn global_runtime_loader_reads_only_global_config_and_preserves_extension() {
        let directory = tempfile::tempdir().unwrap();
        let json_config = directory.path().join("aflyx.json");
        let jsonc_config = directory.path().join("aflyx.jsonc");
        fs::write(
            &json_config,
            r#"{
                "aflyx": {
                    "server": { "bind": "127.0.0.1:8787" },
                    "storage": { "database": "/tmp/aflyx.sqlite3" }
                }
            }"#,
        )
        .unwrap();
        fs::write(
            &jsonc_config,
            r#"{
                "aflyx": {
                    "server": { "api_token_env": "AFLYX_API_TOKEN" },
                    "tools": { "max_steps": 42 }
                }
            }"#,
        )
        .unwrap();
        let loaded = load_global(directory.path()).unwrap().unwrap();
        assert_eq!(
            loaded.server.as_ref().and_then(|value| value.bind.as_deref()),
            Some("127.0.0.1:8787")
        );
        assert_eq!(
            loaded.server.and_then(|value| value.api_token_env).as_deref(),
            Some("AFLYX_API_TOKEN")
        );
        assert_eq!(
            loaded.storage.and_then(|value| value.database).as_deref(),
            Some(Path::new("/tmp/aflyx.sqlite3"))
        );
        assert_eq!(loaded.tools.and_then(|value| value.max_steps), Some(42));


    #[test]
    fn legacy_parser_rejects_unknown_keys_instead_of_dropping_them() {
        let directory = tempfile::tempdir().unwrap();
        let source = directory.path().join("aflyx.toml");
        let raw = r#"
[server]
bind = "127.0.0.1:8787"
api_token_env = "AFLYX_API_TOKEN"
unexpected_security_mode = "permissive"
"#;
        let env = HashMap::from([("AFLYX_API_TOKEN".to_string(), "a".repeat(40))]);
        assert!(convert_legacy_toml(raw, &source, &env).is_err());
    }

    #[test]
    fn migrated_config_file_is_private() {
        let directory = tempfile::tempdir().unwrap();
        let destination = directory.path().join("aflyx.jsonc");
        write_private_atomic(&destination, br#"{"aflyx":{}}"#).unwrap();
        assert_eq!(fs::read(&destination).unwrap(), br#"{"aflyx":{}}"#);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(fs::metadata(&destination).unwrap().permissions().mode() & 0o777, 0o600);
        }
    }
    }
}
