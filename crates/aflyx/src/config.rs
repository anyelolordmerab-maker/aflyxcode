use anyhow::{Context, bail};
use serde::Deserialize;
use std::{
    env, fs,
    net::SocketAddr,
    path::{Path, PathBuf},
};

#[derive(Clone, Debug, Deserialize)]
pub struct Config {
    pub server: ServerConfig,
    pub storage: StorageConfig,
    #[serde(default)]
    pub workspace: WorkspaceConfig,
    pub automation: AutomationConfig,
    pub budgets: BudgetConfig,
    #[serde(default)]
    pub providers: Vec<ProviderConfig>,
    #[serde(default)]
    pub mcp_servers: Vec<McpServerConfig>,
    #[serde(default)]
    pub tools: ToolsConfig,
}
#[derive(Clone, Debug, Deserialize)]
pub struct ToolsConfig {
    /// Permite write/edit/patch sin aprobación interactiva.
    #[serde(default)]
    pub allow_write: bool,
    /// Permite shell/background sin aprobación interactiva.
    #[serde(default)]
    pub allow_shell: bool,
    #[serde(default = "default_max_steps")]
    pub max_steps: usize,
    /// Dominios permitidos para webfetch (vacío = sin restricción).
    #[serde(default)]
    pub allowed_domains: Vec<String>,
    /// Auto-commit por tool-call de escritura (undo semántico disponible).
    #[serde(default)]
    pub auto_commit: bool,
}
impl Default for ToolsConfig {
    fn default() -> Self {
        Self {
            allow_write: false,
            allow_shell: false,
            max_steps: default_max_steps(),
            allowed_domains: Vec::new(),
            auto_commit: false,
        }
    }
}
fn default_max_steps() -> usize {
    16
}
#[derive(Clone, Debug, Deserialize)]
pub struct ServerConfig {
    pub bind: String,
    #[serde(default = "default_token_env")]
    pub api_token_env: String,
}
#[derive(Clone, Debug, Deserialize)]
pub struct StorageConfig {
    pub database: PathBuf,
}
#[derive(Clone, Debug, Deserialize)]
pub struct WorkspaceConfig {
    #[serde(default = "default_workspace_root")]
    pub root: PathBuf,
}
impl Default for WorkspaceConfig {
    fn default() -> Self {
        Self {
            root: default_workspace_root(),
        }
    }
}
fn default_workspace_root() -> PathBuf {
    PathBuf::from(".")
}
#[derive(Clone, Debug, Deserialize)]
pub struct AutomationConfig {
    #[serde(default = "default_tick")]
    pub tick_seconds: u64,
    #[serde(default = "default_allowlist")]
    pub allowed_executables: Vec<String>,
    #[serde(default)]
    pub allowed_termux_commands: Vec<String>,
    #[serde(default = "default_runtime")]
    pub max_runtime_seconds: u64,
}
#[derive(Clone, Debug, Deserialize)]
pub struct McpServerConfig {
    pub name: String,
    #[serde(default = "default_mcp_transport")]
    pub transport: String,
    #[serde(default)]
    pub enabled: bool,
    /// Absolute executable path for stdio servers. Shell command strings are never parsed.
    #[serde(default)]
    pub command: Option<PathBuf>,
    #[serde(default)]
    pub args: Vec<String>,
    /// Names of host environment variables explicitly forwarded to the child.
    #[serde(default)]
    pub pass_env: Vec<String>,
    /// Exact tool names permitted for invocation. Empty means list-only.
    #[serde(default)]
    pub allowed_tools: Vec<String>,
    /// Streamable HTTP endpoint. HTTPS is required except loopback HTTP.
    #[serde(default)]
    pub url: Option<String>,
    /// Environment variable containing an optional bearer token for HTTP transport.
    #[serde(default)]
    pub bearer_token_env: Option<String>,
}
fn default_mcp_transport() -> String {
    "stdio".into()
}

#[derive(Clone, Debug, Deserialize)]
pub struct BudgetConfig {
    #[serde(default)]
    pub daily_usd: f64,
}
#[derive(Clone, Debug, Deserialize)]
pub struct ProviderConfig {
    pub name: String,
    pub kind: String,
    pub base_url: String,
    pub api_key_env: String,
    pub model: String,
    #[serde(default = "default_pricing_mode")]
    pub pricing_mode: String,
    #[allow(dead_code)] // Consumido por el proveedor de precios cuando se active; se conserva por compatibilidad de config
    #[serde(default)]
    pub pricing_source: String,
    #[serde(default)]
    pub priority: i32,
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub input_usd_per_million: f64,
    #[serde(default)]
    pub output_usd_per_million: f64,
}
fn default_token_env() -> String {
    "AFLYX_API_TOKEN".into()
}
fn default_tick() -> u64 {
    5
}
fn default_pricing_mode() -> String {
    "unknown".into()
}
fn default_runtime() -> u64 {
    900
}
/// Loopback hosts allowed to use plain HTTP. Accepts both the bracketed IPv6
/// form serialized in URLs (`[::1]`) and the bare form (`::1`).
fn is_loopback_host(host: &str) -> bool {
    let host = host
        .strip_prefix('[')
        .and_then(|h| h.strip_suffix(']'))
        .unwrap_or(host);
    host.eq_ignore_ascii_case("localhost")
        || host
            .parse::<std::net::IpAddr>()
            .is_ok_and(|ip| ip.is_loopback())
}

/// Provider endpoints must be HTTPS (plain HTTP only for loopback) and must not
/// smuggle credentials or fragments into the URL.
fn validate_provider_base_url(provider: &ProviderConfig) -> anyhow::Result<()> {
    let base = reqwest::Url::parse(&provider.base_url)
        .with_context(|| format!("provider {} base_url is invalid", provider.name))?;
    let host = base.host_str().unwrap_or_default();
    if base.scheme() != "https" && !(base.scheme() == "http" && is_loopback_host(host)) {
        bail!(
            "provider {} base_url must use HTTPS except loopback",
            provider.name
        );
    }
    if base.username() != "" || base.password().is_some() || base.fragment().is_some() {
        bail!(
            "provider {} base_url cannot contain credentials or fragments",
            provider.name
        );
    }
    Ok(())
}
fn default_allowlist() -> Vec<String> {
    vec![
        "cargo".into(),
        "git".into(),
        "node".into(),
        "npm".into(),
        "bun".into(),
        "python3".into(),
    ]
}

impl Config {
    pub fn load(path: &Path) -> anyhow::Result<Self> {
        let raw =
            fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
        let mut cfg: Self = toml::from_str(&raw).context("parsing TOML")?;
        if let Ok(bind) = env::var("AFLYX_BIND") {
            cfg.server.bind = bind;
        }
        if let Ok(db) = env::var("AFLYX_DATABASE") {
            cfg.storage.database = db.into();
        }
        if let Ok(root) = env::var("AFLYX_WORKSPACE") {
            cfg.workspace.root = root.into();
        }
        let parent = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        let base = fs::canonicalize(parent).unwrap_or(env::current_dir()?);
        if cfg.storage.database.is_relative() {
            cfg.storage.database = base.join(&cfg.storage.database);
        }
        if cfg.workspace.root.is_relative() {
            cfg.workspace.root = base.join(&cfg.workspace.root);
        }
        Ok(cfg)
    }
    pub fn validate(&self) -> anyhow::Result<()> {
        let addr: SocketAddr = self
            .server
            .bind
            .parse()
            .context("server.bind must be a socket address")?;
        if !self.workspace.root.is_absolute() || !self.workspace.root.is_dir() {
            bail!("workspace.root must resolve to an existing absolute directory");
        }
        if env::var(&self.server.api_token_env)
            .unwrap_or_default()
            .len()
            < 32
        {
            bail!(
                "{} must be configured with at least 32 characters, even for loopback; the browser and local clients share this API boundary",
                self.server.api_token_env
            );
        }
        if !addr.ip().is_loopback() {
            bail!(
                "non-loopback bind is disabled in this build; use loopback and a separately authenticated TLS gateway until multi-user identity, CSRF and rate limiting are implemented"
            );
        }
        if self.automation.tick_seconds == 0 || self.automation.max_runtime_seconds == 0 {
            bail!("automation timing values must be positive");
        }
        if self.automation.tick_seconds > 86_400 || self.automation.max_runtime_seconds > 86_400 {
            bail!("automation tick/runtime cannot exceed one day");
        }
        if self.budgets.daily_usd < 0.0 {
            bail!("budgets.daily_usd cannot be negative");
        }
        if self.mcp_servers.len() > 16 {
            bail!("at most 16 MCP servers may be configured (lazy process pool bound)");
        }
        let mut mcp_names = std::collections::BTreeSet::new();
        for server in &self.mcp_servers {
            if server.name.is_empty()
                || server.name.len() > 64
                || !server
                    .name
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
            {
                bail!("MCP server names must be 1..=64 portable ASCII characters");
            }
            if !mcp_names.insert(server.name.clone()) {
                bail!("duplicate MCP server name: {}", server.name);
            }
            if !matches!(server.transport.as_str(), "stdio" | "streamable_http") {
                bail!("MCP server {} has unsupported transport", server.name);
            }
            if server.transport == "stdio" {
                let command = server.command.as_ref().ok_or_else(|| {
                    anyhow::anyhow!("MCP stdio server {} requires command", server.name)
                })?;
                if !command.is_absolute() {
                    bail!(
                        "MCP stdio command for {} must be an absolute path",
                        server.name
                    );
                }
                if server.args.len() > 64 || server.args.iter().any(|a| a.len() > 4096) {
                    bail!("MCP stdio args for {} exceed bounds", server.name);
                }
                if server.enabled {
                    let resolved = fs::canonicalize(command)
                        .with_context(|| format!("resolving MCP executable for {}", server.name))?;
                    if !resolved.is_file() {
                        bail!("MCP command for {} is not a regular file", server.name);
                    }
                    #[cfg(unix)]
                    {
                        use std::os::unix::fs::PermissionsExt;
                        if fs::metadata(&resolved)?.permissions().mode() & 0o111 == 0 {
                            bail!("MCP command for {} is not executable", server.name);
                        }
                    }
                }
                if server.url.is_some() || server.bearer_token_env.is_some() {
                    bail!(
                        "MCP stdio server {} cannot define HTTP url or bearer token",
                        server.name
                    );
                }
            } else {
                if server.command.is_some()
                    || !server.args.is_empty()
                    || !server.pass_env.is_empty()
                {
                    bail!(
                        "MCP HTTP server {} cannot define stdio command, args or pass_env",
                        server.name
                    );
                }
                let raw = server.url.as_deref().ok_or_else(|| {
                    anyhow::anyhow!("MCP HTTP server {} requires url", server.name)
                })?;
                let url = reqwest::Url::parse(raw)?;
                let host = url.host_str().unwrap_or_default();
                if url.scheme() != "https" && !(url.scheme() == "http" && is_loopback_host(host)) {
                    bail!(
                        "MCP HTTP server {} must use HTTPS except loopback",
                        server.name
                    );
                }
                if url.username() != ""
                    || url.password().is_some()
                    || url.fragment().is_some()
                    || url.query().is_some()
                {
                    bail!(
                        "MCP URL cannot contain credentials, query parameters or fragments; use bearer_token_env"
                    );
                }
            }
            if server
                .allowed_tools
                .iter()
                .any(|t| t.trim().is_empty() || t.len() > 128 || t.contains('*'))
            {
                bail!(
                    "MCP allowed_tools for {} must contain exact tool names",
                    server.name
                );
            }
            if server.pass_env.len() > 32
                || server.pass_env.iter().any(|k| {
                    k.is_empty()
                        || !k
                            .bytes()
                            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_')
                })
            {
                bail!(
                    "MCP pass_env for {} contains invalid variable names or exceeds 32 entries",
                    server.name
                );
            }
            if server.bearer_token_env.as_ref().is_some_and(|k| {
                k.is_empty()
                    || !k
                        .bytes()
                        .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_')
            }) {
                bail!("MCP bearer_token_env for {} is invalid", server.name);
            }
            if server.allowed_tools.len() > 128 {
                bail!("MCP allowed_tools for {} exceeds 128 entries", server.name);
            }
        }
        for p in &self.providers {
            if p.enabled && (p.name.is_empty() || p.model.is_empty() || p.base_url.is_empty()) {
                bail!("enabled providers need name, base_url and model");
            }
            if p.input_usd_per_million < 0.0 || p.output_usd_per_million < 0.0 {
                bail!("provider prices cannot be negative");
            }
            if p.enabled {
                validate_provider_base_url(p)?;
                match p.pricing_mode.as_str() {
                    "known" if p.input_usd_per_million > 0.0 || p.output_usd_per_million > 0.0 => {}
                    "free" if p.input_usd_per_million == 0.0 && p.output_usd_per_million == 0.0 => {
                    }
                    "unknown" => bail!(
                        "provider {} has unknown pricing; set pricing_mode=known with rates or pricing_mode=free only when genuinely free",
                        p.name
                    ),
                    _ => bail!(
                        "provider {} pricing_mode and token rates are inconsistent",
                        p.name
                    ),
                }
            }
        }
        Ok(())
    }
    pub fn api_token(&self) -> Option<String> {
        env::var(&self.server.api_token_env)
            .ok()
            .filter(|v| !v.is_empty())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn provider(base_url: &str) -> ProviderConfig {
        ProviderConfig {
            name: "test".into(),
            kind: "openai_compatible".into(),
            base_url: base_url.into(),
            api_key_env: "TEST_KEY".into(),
            model: "m".into(),
            pricing_mode: "free".into(),
            pricing_source: String::new(),
            priority: 0,
            enabled: true,
            input_usd_per_million: 0.0,
            output_usd_per_million: 0.0,
        }
    }

    #[test]
    fn provider_base_url_requires_https_except_loopback() {
        assert!(validate_provider_base_url(&provider("https://api.example.com/v1")).is_ok());
        assert!(validate_provider_base_url(&provider("http://127.0.0.1:8080/v1")).is_ok());
        assert!(validate_provider_base_url(&provider("http://[::1]:8080/v1")).is_ok());
        assert!(validate_provider_base_url(&provider("http://api.example.com/v1")).is_err());
        assert!(validate_provider_base_url(&provider("ftp://api.example.com/v1")).is_err());
    }

    #[test]
    fn provider_base_url_rejects_credentials_and_fragments() {
        assert!(
            validate_provider_base_url(&provider("https://user:pass@api.example.com/v1")).is_err()
        );
        assert!(validate_provider_base_url(&provider("https://user@api.example.com/v1")).is_err());
        assert!(validate_provider_base_url(&provider("https://api.example.com/v1#frag")).is_err());
    }

    #[test]
    fn loopback_hosts_include_bracketed_ipv6() {
        assert!(is_loopback_host("[::1]"));
        assert!(is_loopback_host("::1"));
        assert!(is_loopback_host("localhost"));
        assert!(is_loopback_host("LOCALHOST"));
        assert!(is_loopback_host("127.0.0.1"));
        assert!(is_loopback_host("127.0.0.2"));
        assert!(!is_loopback_host("example.com"));
        assert!(!is_loopback_host("[2001:db8::1]"));
    }
}
