use crate::client::ApiClient;
use anyhow::Context;
use clap::{CommandFactory, Parser, Subcommand, ValueEnum};
use reqwest::Method;
use serde_json::{json, Value};
use std::{
    io::{self, IsTerminal, Write},
    path::PathBuf,
};
use tokio::io::AsyncBufReadExt;

#[derive(Subcommand)]
pub enum SettingsAction {
    /// Print effective settings (secrets are never stored here).
    Show {
        /// Show where each value comes from.
        #[arg(long)]
        sources: bool,
        /// Emit JSON.
        #[arg(long)]
        json: bool,
    },
    /// Set a key (ui.theme, ui.color, output.format, keybinds.<action>).
    Set { key: String, value: String },
    /// Change the active theme (bundled or JSON in themes/).
    Theme { name: String },
    /// List available themes.
    Themes,
    /// List providers and their upgrade paths.
    Providers {
        #[arg(long)]
        json: bool,
    },
    /// List models from the local catalog (provider names are native).
    Models {
        #[arg(long)]
        provider: Option<String>,
        #[arg(long)]
        json: bool,
        #[arg(long)]
        verbose: bool,
        #[arg(long)]
        refresh: bool,
    },
    /// Show plan/upgrade information for a provider.
    Quota {
        #[arg(long, default_value = "opencode")]
        provider: String,
        #[arg(long)]
        json: bool,
    },
}

#[derive(Subcommand)]
pub enum DebugAction {
    Agents,
    Config,
    HeapDump {
        #[arg(long)]
        directory: Option<PathBuf>,
    },
    Paths {
        name: Option<String>,
    },
}

#[derive(Subcommand)]
pub enum McpAction {
    /// Lista los servidores MCP registrados.
    List,
    /// Registra un servidor MCP stdio en la configuración nativa.
    Add {
        name: String,
        command: String,
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        args: Vec<String>,
    },
    /// Muestra la URL de autorización OAuth del servidor.
    Auth { name: String },
    /// Muestra herramientas y estado de un servidor.
    Debug { name: String },
}

#[derive(Subcommand)]
pub enum MachineAction {
    List,
    Add {
        name: String,
        #[arg(long)]
        url: Option<String>,
        #[arg(long)]
        replace: bool,
    },
    #[command(alias = "rm")]
    Remove {
        name: String,
    },
}

#[derive(Clone, Copy, Debug, ValueEnum)]
pub enum Shell {
    Bash,
    Zsh,
    Fish,
    Powershell,
}

#[derive(Subcommand)]
pub enum AuthAction {
    List {
        #[arg(long, value_parser=["default","json"], default_value="default")]
        format: String,
    },
    Login {
        target: Option<String>,
        #[arg(long)]
        method: Option<String>,
    },
    Logout {
        target: Option<String>,
    },
    Export {
        target: Option<String>,
    },
    Import {
        file: PathBuf,
    },
    Switch {
        target: String,
    },
    #[command(hide = true)]
    Set {
        provider: String,
        key: String,
    },
    #[command(hide = true)]
    Remove {
        provider: String,
    },
}

#[derive(Subcommand)]
pub enum SessionAction {
    List,
    Delete {
        id: String,
    },
    Export {
        path: PathBuf,
    },
    Import {
        path: PathBuf,
    },
    #[command(hide = true)]
    Get {
        id: String,
    },
}

#[derive(Subcommand)]
pub enum ServiceAction {
    Start,
    Restart,
    Status,
    Stop,
    Get {
        name: Option<String>,
    },
    Set {
        key: String,
        value: String,
    },
    Unset {
        key: String,
    },
    #[command(hide = true)]
    Logs {
        #[arg(long, default_value_t = 50)]
        lines: usize,
    },
}

pub fn run_settings(action: &SettingsAction) -> anyhow::Result<()> {
    match action {
        SettingsAction::Show { sources, json } => crate::settings::show(*sources, *json),
        SettingsAction::Set { key, value } => {
            let path = crate::settings::set(key, value)?;
            println!("guardado en {}", path.display());
            Ok(())
        }
        SettingsAction::Theme { name } => {
            let path = crate::settings::set_theme(name)?;
            println!("tema '{name}' guardado en {}", path.display());
            Ok(())
        }
        SettingsAction::Themes => {
            for theme in crate::settings::list_themes()? {
                println!("{theme}");
            }
            Ok(())
        }
        SettingsAction::Providers { json } => crate::settings_catalog::render_providers(*json),
        SettingsAction::Models {
            provider,
            json,
            verbose,
            refresh,
        } => crate::settings_catalog::render_models_options(
            provider.as_deref(),
            *json,
            *verbose,
            *refresh,
        ),
        SettingsAction::Quota { provider, json } => {
            crate::settings_catalog::render_quota(provider, *json)
        }
    }
}

#[derive(Subcommand)]
pub enum CheckpointAction {
    /// Show checkpoint store status.
    Status,
    /// List recent checkpoints.
    List,
    /// Create a snapshot before a write/patch/shell action.
    Snapshot { reason: String },
    /// Roll back the workspace to a revision.
    Rollback { revision: String },
    /// Prune old checkpoints.
    Prune {
        #[arg(long, default_value_t = 20)]
        keep: usize,
    },
    /// Delete the whole checkpoint store.
    Clear,
}

fn checkpoint_store() -> anyhow::Result<crate::checkpoints::CheckpointStore> {
    let root = crate::settings::config_dir()?.join("checkpoints");
    let workspace = std::env::current_dir()?;
    crate::checkpoints::CheckpointStore::new(root, workspace)
}

pub fn run_checkpoint(action: &CheckpointAction) -> anyhow::Result<()> {
    let store = checkpoint_store()?;
    match action {
        CheckpointAction::Status => println!("{}", store.status()?),
        CheckpointAction::List => {
            for line in store.list()? {
                println!("{line}");
            }
        }
        CheckpointAction::Snapshot { reason } => {
            println!("checkpoint: {}", store.snapshot(reason)?);
        }
        CheckpointAction::Rollback { revision } => {
            store.rollback(revision)?;
            println!("rollback a {revision} completado");
        }
        CheckpointAction::Prune { keep } => {
            println!("{} checkpoints podados", store.prune(*keep)?);
        }
        CheckpointAction::Clear => {
            store.clear()?;
            println!("checkpoints eliminados");
        }
    }
    Ok(())
}

#[derive(Subcommand)]
pub enum AgentAction {
    /// List registered subagent providers.
    Providers,
    /// List agents in this process.
    List,
    /// Spawn a local subagent.
    Spawn {
        name: String,
        provider: String,
        prompt: String,
    },
    /// SendMessage to an agent.
    Send { id: usize, message: String },
    /// TaskStop an agent.
    Stop { id: usize },
    /// Park an agent.
    Park { id: usize },
    /// Resume a parked agent.
    Resume { id: usize },
    /// Persist agent state to SQLite.
    Persist { path: String },
    /// Restore agent state from SQLite.
    Restore { path: String },
}

pub fn run_agent(action: &AgentAction) -> anyhow::Result<()> {
    use crate::agent_pool::{AgentConfig, AgentPool};
    let mut pool = AgentPool::new();
    pool.register("local", AgentConfig::default());
    match action {
        AgentAction::Providers => {
            for name in pool.provider_names() {
                println!("{name}");
            }
        }
        AgentAction::List => {
            for line in pool.tree() {
                println!("{line}");
            }
        }
        AgentAction::Spawn {
            name,
            provider,
            prompt,
        } => {
            let id = pool.spawn(name, prompt, provider)?;
            println!("subagente #{id} creado");
        }
        AgentAction::Send { id, message } => pool.send(*id, message)?,
        AgentAction::Stop { id } => pool.stop(*id)?,
        AgentAction::Park { id } => pool.park(*id)?,
        AgentAction::Resume { id } => pool.resume(*id)?,
        AgentAction::Persist { path } => pool.persist(path)?,
        AgentAction::Restore { path } => {
            for agent in crate::agent_pool::AgentPool::restore(path)? {
                println!("#{} {} {}", agent.id, agent.name, agent.state.label());
            }
        }
    }
    Ok(())
}

#[derive(Subcommand)]
pub enum PluginsAction {
    /// List locally installed plugins.
    List,
    /// Register a community plugin as native MCP/SCL configuration.
    Add { name: String },
    /// Check which community plugins can be translated to Rust.
    Check,
    /// Remove a plugin registration from native config.
    Rm { name: String },
    /// Re-apply a plugin registration.
    Update { name: String },
    /// Create a local plugin (Creator mode): manifest + MCP stdio entrypoint.
    New {
        name: String,
        #[arg(long, default_value = "mcp_stdio", value_parser = ["mcp_stdio", "http_loopback"])]
        transport: String,
        /// Create under .aflyx/plugins instead of the user config.
        #[arg(long)]
        project: bool,
    },
}

#[derive(Subcommand)]
pub enum SkillsAction {
    /// List locally installed skills.
    List,
    /// Create a skill (SKILL.md + references/).
    New {
        name: String,
        #[arg(long)]
        project: bool,
    },
}

pub fn run_plugin_alias(action: &PluginsAction) -> anyhow::Result<()> {
    match action {
        PluginsAction::List => crate::tools::scaffold::PluginsCmd::list(),
        PluginsAction::Add { name } => {
            let translation = crate::plugin_bridge::apply(name)?;
            println!("{translation:?}");
            Ok(())
        }
        PluginsAction::Check => {
            let mut found = 0;
            for root in crate::plugin_bridge::roots() {
                let Ok(entries) = std::fs::read_dir(&root) else {
                    continue;
                };
                for entry in entries.flatten() {
                    if !entry.path().is_dir() {
                        continue;
                    }
                    let name = entry.file_name().to_string_lossy().to_string();
                    if crate::plugin_bridge::find_plugin(&name).is_some() {
                        found += 1;
                        println!("{name}: {:?}", crate::plugin_bridge::apply(&name)?);
                    }
                }
            }
            if found == 0 {
                println!("sin plugins de comunidad en las raíces conocidas");
            }
            Ok(())
        }
        PluginsAction::Rm { name } => {
            let config = crate::settings::config_dir()?.join("aflyx.toml");
            let text = std::fs::read_to_string(&config).unwrap_or_default();
            let mut lines = Vec::new();
            let mut skip = false;
            for line in text.lines() {
                if line.trim() == "[[mcp_servers]]" {
                    skip = true;
                }
                if skip && line.contains(&format!("name = \"{name}\"")) {
                    skip = false;
                    continue;
                }
                if skip && line.trim().starts_with("[[") && !line.contains("mcp_servers") {
                    skip = false;
                }
                if !skip {
                    lines.push(line.to_string());
                }
            }
            std::fs::write(&config, lines.join("\n") + "\n")?;
            let skill = crate::settings::config_dir()?.join("skills").join(name);
            if skill.exists() {
                std::fs::remove_dir_all(skill)?;
            }
            println!("plugin {name} eliminado de la configuración nativa");
            Ok(())
        }
        PluginsAction::Update { name } => {
            println!("{:?}", crate::plugin_bridge::apply(name)?);
            Ok(())
        }
        PluginsAction::New {
            name,
            transport,
            project,
        } => {
            let dir = crate::tools::scaffold::PluginsCmd::create(name, transport, *project)?;
            println!("plugin creado en {}", dir.display());
            Ok(())
        }
    }
}

pub fn run_skills(action: &SkillsAction) -> anyhow::Result<()> {
    match action {
        SkillsAction::List => crate::tools::scaffold::SkillsCmd::list(),
        SkillsAction::New { name, project } => {
            let dir = crate::tools::scaffold::SkillsCmd::create(name, *project)?;
            println!("skill creada en {}", dir.display());
            Ok(())
        }
    }
}

#[derive(Parser)]
#[command(
    name = "aflyx",
    version,
    about = "AflyxCode client for the local aflyxd server"
)]
pub struct Args {
    #[arg(
        long,
        global = true,
        env = "AFLYX_SERVER",
        default_value = "http://127.0.0.1:8787"
    )]
    server: String,
    /// Ruta al archivo de configuración del daemon.
    #[arg(long, global = true)]
    config: Option<PathBuf>,
    /// Auto-approve permissions that are not explicitly denied.
    #[arg(long, global = true)]
    auto: bool,
    /// Prompt for the default command.
    #[arg(long, global = true)]
    prompt: Option<String>,
    /// Start wizard mode for a command.
    #[arg(long, global = true)]
    wizard: bool,
    /// Minimum log level.
    #[arg(long, global = true, value_parser = ["all","trace","debug","info","warn","warning","error","fatal","none"])]
    log_level: Option<String>,
    /// Print logs to stderr.
    #[arg(long, global = true)]
    print_logs: bool,
    /// Run with a private server instead of the background service.
    #[arg(long, global = true)]
    standalone: bool,
    /// Print shell completions using a global flag.
    #[arg(long = "completions", global = true, value_parser = ["bash","zsh","fish","powershell","sh","pwsh"])]
    completions_flag: Option<String>,
    /// Continue the last session when no subcommand is provided.
    #[arg(short = 'c', long = "continue", global = true)]
    continue_last: bool,
    /// Use a specific session when no subcommand is provided.
    #[arg(short = 's', long = "session", global = true)]
    session: Option<String>,
    /// Reasoning effort for providers that expose it.
    #[arg(long, global = true, hide = true, value_parser = ["low","medium","high","max"])]
    effort: Option<String>,
    #[command(subcommand)]
    command: Option<Command>,
}
#[derive(Subcommand)]
enum Command {
    /// Create a new project from an embedded Rust template.
    New {
        name: String,
        #[arg(long, default_value = "cli", value_parser = ["cli", "api", "daemon", "mcp", "tui"])]
        template: String,
    },
    /// Plan a port to Rust with rust-anything (requires `cargo install rust-anything && rust-anything setup`).
    Port {
        path: PathBuf,
        #[arg(long)]
        output: Option<PathBuf>,
        #[arg(long)]
        speed: bool,
        #[arg(long)]
        json: bool,
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        workload: Vec<String>,
    },
    /// Identify a binary and extract basic metadata and printable strings.
    Reverse {
        path: PathBuf,
        #[arg(long)]
        json: bool,
    },
    /// Show the diff of HEAD or a commit with ANSI highlighting.
    Diff {
        /// Git revision (hash, branch or tag). Defaults to HEAD.
        commit: Option<String>,
        /// Show only hunk N (1-based).
        #[arg(long)]
        hunk: Option<usize>,
        /// Show two aligned columns.
        #[arg(long)]
        side_by_side: bool,
    },
    /// View and change settings, themes and the provider catalog.
    Settings {
        #[command(subcommand)]
        action: SettingsAction,
    },
    /// Filesystem checkpoints (shadow-git) with rollback.
    Checkpoint {
        #[command(subcommand)]
        action: CheckpointAction,
    },
    /// LSP query (hover/definition/references/diagnostics).
    Lsp {
        /// Relative file path.
        #[arg(long)]
        file: String,
        #[arg(long, default_value_t = 0)]
        line: u32,
        #[arg(long, default_value_t = 0)]
        character: u32,
    },
    /// Subagent management (spawn/SendMessage/TaskStop).
    Agent {
        #[command(subcommand)]
        action: AgentAction,
    },
    /// Create and list local plugins (Creator mode).
    Plugins {
        #[command(subcommand)]
        action: PluginsAction,
    },
    /// Create and list skills.
    Skills {
        #[command(subcommand)]
        action: SkillsAction,
    },
    Status,
    Capabilities,
    Policy,
    Workflows,
    WorkflowCreate {
        file: PathBuf,
    },
    WorkflowValidate {
        file: PathBuf,
    },
    /// Export workflows as YAML.
    WorkflowsExport {
        #[arg(long)]
        file: Option<PathBuf>,
    },
    /// Import workflows from YAML.
    WorkflowsImport {
        file: PathBuf,
    },
    Approve {
        id: String,
    },
    /// Run a workflow by id.
    #[command(name = "workflow-run", alias = "run-workflow")]
    WorkflowRun {
        id: String,
    },
    #[command(name = "mcp")]
    Mcp {
        #[command(subcommand)]
        action: McpAction,
    },
    McpTools {
        name: String,
        #[arg(long)]
        cursor: Option<String>,
    },
    McpCall {
        name: String,
        tool: String,
        file: PathBuf,
    },
    Disable {
        id: String,
    },
    Runs {
        id: String,
    },
    Events {
        #[arg(long, default_value_t = 0)]
        after: i64,
        #[arg(long, default_value_t = 50)]
        limit: u32,
    },
    #[command(name = "upgrade", alias = "update")]
    Upgrade {
        target: Option<String>,
        #[arg(short = 'm', long, value_parser = ["curl","npm","pnpm","bun","yarn","vp","brew","winget"])]
        method: Option<String>,
    },
    /// Uninstall the binary, keeping sessions, config and state.
    Uninstall {
        #[arg(long)]
        dry_run: bool,
        #[arg(short = 'f', long)]
        force: bool,
    },
    /// Start an Agent Client Protocol server.
    #[command(name = "acp")]
    AcpServer {
        #[arg(long)]
        login: bool,
    },
    /// Send an API request to the running server.
    Api {
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        request: Vec<String>,
        #[arg(short = 'd', long)]
        data: Option<String>,
        #[arg(short = 'H', long)]
        header: Vec<String>,
        #[arg(long)]
        param: Vec<String>,
    },
    /// Debugging and troubleshooting tools.
    Debug {
        #[command(subcommand)]
        action: DebugAction,
    },
    /// Reload configuration and locations.
    Reload,
    /// Manage remote machines.
    Machine {
        #[command(subcommand)]
        action: MachineAction,
    },
    /// Print one-time links to connect a browser or app.
    Pair {
        #[arg(long)]
        url: Option<String>,
        #[arg(long)]
        remote: bool,
        #[arg(short = 'y', long)]
        yes: bool,
    },
    /// Alias of models: list providers and models.
    #[command(name = "providers")]
    Providers {
        #[arg(long)]
        json: bool,
    },
    /// Alias of pair: connect a client.
    Connect {
        #[arg(long)]
        url: Option<String>,
        #[arg(long)]
        remote: bool,
        #[arg(short = 'y', long)]
        yes: bool,
    },
    /// Manage stored provider credentials (never prints the secret).
    Auth {
        #[command(subcommand)]
        action: AuthAction,
    },
    /// List the local model catalog (same data as `settings models`).
    Models {
        #[arg(long)]
        provider: Option<String>,
        #[arg(long)]
        json: bool,
        #[arg(long)]
        verbose: bool,
        #[arg(long)]
        refresh: bool,
    },
    /// Manage the local daemon process.
    Service {
        #[command(subcommand)]
        action: ServiceAction,
    },
    /// Print usage and cost statistics from the local database.
    Stats {
        #[arg(long)]
        json: bool,
        #[arg(long)]
        days: Option<u32>,
        #[arg(long)]
        year: bool,
        #[arg(long)]
        all: bool,
        #[arg(long)]
        project: Option<String>,
        #[arg(long)]
        models: bool,
        #[arg(long)]
        tools: bool,
        #[arg(long)]
        cost: bool,
        #[arg(long)]
        full: bool,
        #[arg(long)]
        limit: Option<usize>,
    },
    /// Run AflyxCode with a message (one-shot, headless or JSON).
    Run {
        /// Message to send; if empty, uses --prompt.
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        message: Vec<String>,
        #[arg(short = 'c', long = "continue")]
        continue_last: bool,
        #[arg(short = 's', long)]
        session: Option<String>,
        #[arg(short = 'm', long)]
        model: Option<String>,
        #[arg(long)]
        agent: Option<String>,
        #[arg(long, value_parser = ["default", "json"], default_value = "default")]
        format: String,
        #[arg(short = 'f', long)]
        file: Vec<PathBuf>,
        #[arg(long)]
        title: Option<String>,
        #[arg(long)]
        archived: bool,
        #[arg(long)]
        thinking: bool,
        #[arg(long)]
        auto: bool,
        #[arg(long)]
        safe: bool,
        #[arg(long)]
        plan: bool,
        #[arg(long)]
        watch: bool,
        #[arg(long, short = 'w', num_args = 0..=1, default_missing_value = "auto")]
        worktree: Option<String>,
        #[arg(long)]
        fork: bool,
        #[arg(long)]
        variant: Option<String>,
    },
    /// Manage sessions.
    Session {
        #[command(subcommand)]
        action: SessionAction,
    },
    /// Manage plugins (alias of plugins).
    #[command(name = "plugin")]
    Plugin {
        #[command(subcommand)]
        action: PluginsAction,
    },
    /// Start the v2 API and web server.
    Serve {
        #[arg(long)]
        hostname: Option<String>,
        #[arg(long)]
        port: Option<u16>,
        #[arg(long)]
        cors: Vec<String>,
        #[arg(long)]
        service: bool,
        #[arg(long)]
        stdio: bool,
    },
    /// Start the minimal interactive interface.
    Mini {
        #[arg(short = 'c', long)]
        continue_last: bool,
        #[arg(short = 's', long)]
        session: Option<String>,
        #[arg(long)]
        fork: bool,
        #[arg(long)]
        replay: Option<bool>,
        #[arg(long)]
        replay_limit: Option<usize>,
        #[arg(short = 'm', long)]
        model: Option<String>,
        #[arg(long)]
        agent: Option<String>,
        #[arg(long)]
        prompt: Option<String>,
    },
    /// Start an Agent Client Protocol server.
    #[command(name = "acp-server", hide = true)]
    Acp,
    /// Print shell completions.
    Completions {
        #[arg(value_enum)]
        shell: Shell,
    },
    /// Start the interactive TUI (chat, sessions and terminals).
    Tui,
    /// Run a sandboxed Code Mode script (Rust interpreter, no JS runtime).
    Code {
        /// Script inline, p. ej. 'print(glob("*.rs"));'
        script: Option<String>,
        /// Archivo con el script.
        #[arg(long)]
        file: Option<PathBuf>,
        /// Permitir run_shell (pide aprobación explícita).
        #[arg(long)]
        allow_shell: bool,
    },
    /// Send a JSON request body from a file to a documented API endpoint.
    Post {
        path: String,
        file: PathBuf,
    },
}

fn print_json(value: &Value) -> anyhow::Result<()> {
    println!("{}", serde_json::to_string_pretty(value)?);
    Ok(())
}

/// Nombre del artefacto de release para la plataforma actual (mismo
/// esquema que publica `release.yml`).
fn upgrade_asset_name(tag: &str) -> Option<String> {
    let target = match (std::env::consts::OS, std::env::consts::ARCH) {
        ("linux", "x86_64") => "linux-x86_64",
        ("linux", "aarch64") => "linux-aarch64",
        ("macos", "x86_64") => "darwin-x86_64",
        ("macos", "aarch64") => "darwin-aarch64",
        ("windows", "x86_64") => "windows-x86_64",
        _ => {
            if std::env::var("PREFIX").is_ok() {
                "termux-aarch64"
            } else {
                return None;
            }
        }
    };
    Some(format!("aflyx-{tag}-{target}.tar.zst"))
}

/// Comando real de cada gestor soportado por el rival.
fn upgrade_package_command(method: &str, version: &str) -> Option<(String, Vec<String>)> {
    let package = format!("aflyxcode@{version}");
    match method {
        "npm" | "pnpm" => Some((
            method.to_string(),
            vec!["install".into(), "-g".into(), package],
        )),
        "bun" => Some(("bun".to_string(), vec!["add".into(), "-g".into(), package])),
        "yarn" => Some((
            "yarn".to_string(),
            vec!["global".into(), "add".into(), package],
        )),
        "vp" => Some((
            "vp".to_string(),
            vec!["install".into(), "-g".into(), package],
        )),
        "brew" => Some((
            "brew".to_string(),
            vec![
                "install".into(),
                "anyelolordmerab-maker/tap/aflyxcode".into(),
            ],
        )),
        "winget" => Some((
            "winget".to_string(),
            vec![
                "install".into(),
                "-e".into(),
                "--id".into(),
                "AflyxCode".into(),
            ],
        )),
        "curl" => None,
        _ => None,
    }
}

/// Descarga y reemplaza el binario con TLS verificado (reqwest por defecto
/// valida certificados: equivalente al `-fsSL` del rival, nunca `-k`).
async fn upgrade_via_curl(version: &str) -> anyhow::Result<()> {
    let tag = if version.starts_with('v') {
        version.to_string()
    } else {
        format!("v{version}")
    };
    let asset = upgrade_asset_name(&tag)
        .ok_or_else(|| anyhow::anyhow!("sin artefacto para esta plataforma"))?;
    let url = format!(
        "https://github.com/anyelolordmerab-maker/aflyxcode/releases/download/{tag}/{asset}"
    );
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(240))
        .build()?;
    let response = client.get(&url).send().await?;
    if !response.status().is_success() {
        anyhow::bail!("descarga de {asset} devolvió {}", response.status());
    }
    let bytes = response.bytes().await?;
    let dir = tempfile::tempdir()?;
    let archive = dir.path().join(&asset);
    tokio::fs::write(&archive, &bytes).await?;
    let status = tokio::process::Command::new("tar")
        .args([
            "--zstd",
            "-xf",
            archive.to_str().unwrap_or("archive"),
            "-C",
            dir.path().to_str().unwrap_or("."),
        ])
        .status()
        .await?;
    anyhow::ensure!(status.success(), "tar falló al extraer {asset}");
    let name = if std::env::consts::OS == "windows" {
        "aflyx.exe"
    } else {
        "aflyx"
    };
    let downloaded = dir.path().join(name);
    anyhow::ensure!(downloaded.exists(), "{name} no estaba en el artefacto");
    let current = std::env::current_exe()?;
    let staged = current.with_extension("new");
    tokio::fs::copy(&downloaded, &staged).await?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let mut permissions = tokio::fs::metadata(&staged).await?.permissions();
        permissions.set_mode(0o755);
        tokio::fs::set_permissions(&staged, permissions).await?;
    }
    tokio::fs::rename(&staged, &current).await?;
    println!("actualizado a {tag}; sesiones y configuración conservadas");
    Ok(())
}

pub async fn run() -> anyhow::Result<()> {
    let args = Args::parse();
    if let Some(shell) = &args.completions_flag {
        print!(
            "{}",
            completion_script(match shell.as_str() {
                "bash" => Shell::Bash,
                "zsh" => Shell::Zsh,
                "fish" => Shell::Fish,
                _ => Shell::Powershell,
            })
        );
        return Ok(());
    }
    let Some(command) = args.command else {
        if io::stdin().is_terminal() && io::stdout().is_terminal() {
            return crate::tui::run_with_startup(
                args.prompt.clone(),
                args.session.clone(),
                args.continue_last,
            );
        }
        Args::command().print_help()?;
        println!();
        return Ok(());
    };
    // These commands are local: they need neither the daemon nor AFLYX_API_TOKEN.
    match &command {
        Command::New { name, template } => {
            return crate::tools::templates::NewCmd::run(name, template);
        }
        Command::Port {
            path,
            output,
            speed,
            json,
            workload,
        } => {
            return crate::tools::port::PortCmd::new(
                path.clone(),
                output.clone(),
                workload.clone(),
                *speed,
                *json,
            )
            .run();
        }
        Command::Reverse { path, json } => {
            return crate::tools::reverse::ReverseCmd::new(path.clone(), *json).run();
        }
        Command::Diff {
            commit,
            hunk,
            side_by_side,
        } => {
            return crate::tools::diffview::DiffCmd::run(commit.as_deref(), *hunk, *side_by_side);
        }
        Command::Settings { action } => return run_settings(action),
        Command::Checkpoint { action } => return run_checkpoint(action),
        Command::Lsp {
            file,
            line,
            character,
        } => {
            let result = crate::lsp::query(&std::env::current_dir()?, file, *line, *character)?;
            println!("{}", serde_json::to_string_pretty(&result)?);
            return Ok(());
        }
        Command::Agent { action } => return run_agent(action),
        Command::Plugins { action } => return run_plugin_alias(action),
        Command::Skills { action } => return run_skills(action),
        Command::Auth { action } => return run_auth(action),
        Command::Models {
            provider,
            json,
            verbose,
            refresh,
        } => {
            return crate::settings_catalog::render_models_options(
                provider.as_deref(),
                *json,
                *verbose,
                *refresh,
            );
        }
        Command::Run { .. }
        | Command::Session { .. }
        | Command::Serve { .. }
        | Command::Mini { .. }
        | Command::Acp => {
            // Estos comandos necesitan proveedor o daemon: se manejan abajo.
        }
        Command::Service { action } => return run_service(action, args.config.as_deref()),
        Command::Stats {
            json,
            days,
            year,
            all,
            project,
            models,
            tools,
            cost,
            full,
            limit,
        } => {
            return run_stats(
                *json,
                StatsOptions {
                    days: *days,
                    year: *year,
                    all: *all,
                    project: project.clone(),
                    models: *models,
                    tools: *tools,
                    cost: *cost,
                    full: *full,
                    limit: *limit,
                },
            )
        }
        Command::Completions { shell } => {
            print!("{}", completion_script(*shell));
            return Ok(());
        }
        Command::Tui => {
            return crate::tui::run_with_startup(
                args.prompt.clone(),
                args.session.clone(),
                args.continue_last,
            )
        }
        Command::Code {
            script,
            file,
            allow_shell,
        } => {
            let source = match (script, file) {
                (_, Some(file)) => std::fs::read_to_string(file)
                    .with_context(|| format!("leyendo {}", file.display()))?,
                (Some(script), None) => script.clone(),
                (None, None) => anyhow::bail!("usa: aflyx code '<script>' o --file <ruta>"),
            };
            let outcome = crate::tools::codemode::run_script(
                &source,
                crate::tools::codemode::Options {
                    root: std::env::current_dir()?,
                    allow_shell: *allow_shell,
                    allow_write: false,
                },
            )?;
            print!("{}", outcome.output);
            if outcome.truncated {
                eprintln!("(salida truncada a 100 KB)");
            }
            eprintln!(
                "({} pasos, {} llamadas a herramientas)",
                outcome.steps, outcome.tool_calls
            );
            return Ok(());
        }
        _ => {}
    }
    let client = ApiClient::from_env(Some(&args.server))?;
    match command {
        Command::New { name, template } => crate::tools::templates::NewCmd::run(&name, &template)?,
        Command::Port {
            path,
            output,
            speed,
            json,
            workload,
        } => crate::tools::port::PortCmd::new(path, output, workload, speed, json).run()?,
        Command::Reverse { path, json } => {
            crate::tools::reverse::ReverseCmd::new(path, json).run()?
        }
        Command::Diff {
            commit,
            hunk,
            side_by_side,
        } => crate::tools::diffview::DiffCmd::run(commit.as_deref(), hunk, side_by_side)?,
        Command::Settings { action } => run_settings(&action)?,
        Command::Checkpoint { action } => run_checkpoint(&action)?,
        Command::Lsp {
            file,
            line,
            character,
        } => {
            let result = crate::lsp::query(&std::env::current_dir()?, &file, line, character)?;
            println!("{}", serde_json::to_string_pretty(&result)?);
        }
        Command::Agent { action } => run_agent(&action)?,
        Command::Plugins { action } => run_plugin_alias(&action)?,
        Command::Skills { action } => run_skills(&action)?,
        Command::Auth { action } => run_auth(&action)?,
        Command::Models {
            provider,
            json,
            verbose,
            refresh,
        } => crate::settings_catalog::render_models_options(
            provider.as_deref(),
            json,
            verbose,
            refresh,
        )?,
        Command::Service { action } => run_service(&action, args.config.as_deref())?,
        Command::Stats {
            json,
            days,
            year,
            all,
            project,
            models,
            tools,
            cost,
            full,
            limit,
        } => run_stats(
            json,
            StatsOptions {
                days,
                year,
                all,
                project,
                models,
                tools,
                cost,
                full,
                limit,
            },
        )?,
        Command::Completions { shell } => print!("{}", completion_script(shell)),
        Command::Run {
            message,
            continue_last,
            session,
            model,
            agent,
            format,
            file,
            title,
            archived,
            thinking,
            auto,
            safe,
            plan,
            watch,
            worktree,
            fork,
            variant,
        } => {
            run_one_shot(
                RunOptions {
                    message: message.clone(),
                    prompt: args.prompt.clone(),
                    continue_last,
                    session: session.clone(),
                    model: model.clone(),
                    agent: agent.clone(),
                    format: format.clone(),
                    files: file.clone(),
                    title: title.clone(),
                    archived,
                    thinking,
                    auto: auto || args.auto,
                    safe,
                    plan,
                    watch,
                    worktree: worktree.clone(),
                    fork,
                    variant: variant.clone(),
                    wizard: args.wizard,
                    log_level: args.log_level.clone(),
                    print_logs: args.print_logs,
                },
                args.config.as_deref(),
            )
            .await?
        }
        Command::Upgrade { target, method } => {
            let version = target
                .clone()
                .unwrap_or_else(|| env!("CARGO_PKG_VERSION").to_string());
            let method = method.clone().unwrap_or_else(|| "curl".into());
            const METHODS: &[&str] =
                &["curl", "npm", "pnpm", "bun", "yarn", "vp", "brew", "winget"];
            anyhow::ensure!(
                METHODS.contains(&method.as_str()),
                "método inválido: {method} (usa curl/npm/pnpm/bun/yarn/vp/brew/winget)"
            );
            if method == "curl" {
                upgrade_via_curl(&version).await?;
            } else if let Some((program, args)) = upgrade_package_command(&method, &version) {
                let status = tokio::process::Command::new(&program)
                    .args(&args)
                    .status()
                    .await?;
                anyhow::ensure!(status.success(), "{program} terminó con {status}");
                println!("actualizado a {version} usando {method}");
                println!("se conservan sesiones y configuración");
            }
        }
        Command::Uninstall { dry_run, force } => {
            let target = std::env::current_exe()?;
            if dry_run {
                println!("desinstalaría {}", target.display());
                println!("se conservan sesiones y configuración");
            } else if !force {
                anyhow::bail!("confirmación requerida: usa --force");
            } else if target.exists() {
                std::fs::remove_file(&target)?;
                println!("desinstalado {}", target.display());
            }
        }
        Command::AcpServer { login } => {
            if login {
                let provider = crate::credentials::active_profile()
                    .filter(|profile| !profile.is_empty())
                    .ok_or_else(|| anyhow::anyhow!(
                        "acp --login requiere un perfil configurado: ejecuta `aflyx auth set <proveedor> <clave>`"
                    ))?;
                println!("ACP autenticado con el perfil {provider}");
                println!(
                    "endpoint: {}",
                    std::env::var("AFLYX_SERVER")
                        .unwrap_or_else(|_| "http://127.0.0.1:8787".into())
                );
            } else {
                crate::acp_server::serve(std::env::current_dir()?)?;
            }
        }
        Command::Api {
            request,
            data,
            header,
            param,
        } => {
            let mut parts = request.clone();
            if parts.is_empty() {
                anyhow::bail!("operation o method path requerido");
            }
            let (method, mut path) = if parts.len() == 1 {
                let operation = &parts[0];
                let found = crate::api_contract_generated::OPERATIONS
                    .iter()
                    .find(|(_, _, id)| id == operation);
                match found {
                    Some((m, p, _)) => (reqwest::Method::from_bytes(m.as_bytes())?, p.to_string()),
                    None => anyhow::bail!("operationId desconocido: {operation}"),
                }
            } else {
                (
                    reqwest::Method::from_bytes(parts[0].to_ascii_uppercase().as_bytes())?,
                    parts.remove(1),
                )
            };
            for entry in param {
                if let Some((key, value)) = entry.split_once('=') {
                    path = path.replace(&format!("{{{key}}}"), value);
                }
            }
            let body = data
                .as_ref()
                .map(|value| serde_json::from_str(value))
                .transpose()?;
            let mut req = reqwest::Client::new().request(
                method,
                format!("{}{}", args.server.trim_end_matches('/'), path),
            );
            for h in header {
                if let Some((key, value)) = h.split_once(':') {
                    req = req.header(key.trim(), value.trim());
                }
            }
            print_json(
                &req.json(&body.unwrap_or(Value::Null))
                    .send()
                    .await?
                    .json::<Value>()
                    .await?,
            )?;
        }
        Command::Debug { action } => match action {
            DebugAction::Agents => print_json(&client.get("/api/agent").await?)?,
            DebugAction::Config => print_json(&client.get("/api/config").await?)?,
            DebugAction::HeapDump { directory } => print_json(
                &client
                    .post("/api/debug/heap-dump", Some(json!({"directory":directory})))
                    .await?,
            )?,
            DebugAction::Paths { name } => {
                let dirs = json!({
                    "db": crate::settings::config_dir()?.join("aflyx.db"),
                    "config": crate::settings::config_dir()?.join("aflyx.toml"),
                    "state": crate::settings::config_dir()?,
                    "log": crate::settings::config_dir()?.join("aflyx.log"),
                    "home": std::env::var("HOME").unwrap_or_default()
                });
                match name {
                    Some(name) => println!("{}", dirs[name].as_str().unwrap_or("desconocida")),
                    None => print_json(&dirs)?,
                }
            }
        },
        Command::Reload => {
            print_json(&client.post("/api/location/reload", Some(json!({}))).await?)?
        }
        Command::Machine { action } => match action {
            MachineAction::List => print_json(&client.get("/api/ext/remote").await?)?,
            MachineAction::Add { name, url, replace } => print_json(
                &client
                    .post(
                        "/api/ext/remote/pair",
                        Some(json!({"name":name,"url":url,"replace":replace})),
                    )
                    .await?,
            )?,
            MachineAction::Remove { name } => print_json(
                &client
                    .request(
                        Method::DELETE,
                        &format!("/api/ext/remote/devices/{name}"),
                        None,
                    )
                    .await?,
            )?,
        },
        Command::Pair { url, remote, yes } | Command::Connect { url, remote, yes } => print_json(
            &client
                .post(
                    "/api/ext/remote/pair",
                    Some(json!({"url":url,"remote":remote,"yes":yes})),
                )
                .await?,
        )?,
        Command::Providers { json } => crate::settings_catalog::render_providers(json)?,
        Command::Session { action } => run_session(&action)?,
        Command::Plugin { action } => run_plugin_alias(&action)?,
        Command::Serve {
            hostname,
            port,
            cors,
            service,
            stdio,
        } => {
            let config_path = match args.config.as_deref() {
                Some(path) => path.to_path_buf(),
                None => crate::settings::config_dir()?.join("aflyx.toml"),
            };
            if !config_path.exists() {
                anyhow::bail!("config no encontrada: {}", config_path.display());
            }
            let mut config = crate::config::Config::load(&config_path)?;
            if let Some(host) = hostname {
                config.server.bind = format!("{host}:{}", port.unwrap_or(8787));
            }
            if let Some(port) = port {
                config.server.bind = format!("127.0.0.1:{port}");
            }
            if !cors.is_empty() {
                eprintln!("CORS adicional: {}", cors.join(","));
            }
            if service || stdio {
                eprintln!("modo servicio/stdio solicitado");
            }
            crate::server::serve(config).await?
        }
        Command::Mini {
            continue_last,
            session,
            fork,
            replay,
            replay_limit,
            model,
            agent,
            prompt,
        } => crate::tui::run_mini_with(crate::tui::MiniOptions {
            mini: true,
            continue_last,
            session,
            fork,
            replay,
            replay_limit,
            model,
            agent,
            prompt,
        })?,
        Command::Acp => crate::acp_server::serve(std::env::current_dir()?)?,
        Command::Tui => crate::tui::run_with_startup(
            args.prompt.clone(),
            args.session.clone(),
            args.continue_last,
        )?,
        Command::Code {
            script,
            file,
            allow_shell,
        } => {
            let source = match (script, file) {
                (_, Some(file)) => std::fs::read_to_string(&file)
                    .with_context(|| format!("leyendo {}", file.display()))?,
                (Some(script), None) => script.clone(),
                (None, None) => anyhow::bail!("usa: aflyx code '<script>' o --file <ruta>"),
            };
            let outcome = crate::tools::codemode::run_script(
                &source,
                crate::tools::codemode::Options {
                    root: std::env::current_dir()?,
                    allow_shell,
                    allow_write: false,
                },
            )?;
            print!("{}", outcome.output);
            if outcome.truncated {
                eprintln!("(salida truncada a 100 KB)");
            }
            eprintln!(
                "({} pasos, {} llamadas a herramientas)",
                outcome.steps, outcome.tool_calls
            );
        }
        Command::Status => print_json(&client.get("/v1/status").await?)?,
        Command::Capabilities => print_json(&client.get("/v1/capabilities").await?)?,
        Command::Policy => print_json(&client.get("/v1/security/policy").await?)?,
        Command::Workflows => print_json(&client.get("/v1/local/workflows").await?)?,
        Command::WorkflowsExport { file } => {
            let value = client.get("/v1/local/workflows/export").await?;
            let text = value
                .get("yaml")
                .and_then(serde_json::Value::as_str)
                .map(str::to_string)
                .unwrap_or_else(|| value.to_string());
            match file {
                Some(file) => {
                    std::fs::write(file, text)?;
                    println!("workflows exportados");
                }
                None => println!("{text}"),
            }
        }
        Command::WorkflowsImport { file } => {
            let yaml = std::fs::read_to_string(file)?;
            let value = client
                .post(
                    "/v1/local/workflows/import",
                    Some(serde_json::json!({"yaml":yaml})),
                )
                .await?;
            print_json(&value)?;
        }
        Command::WorkflowCreate { file } => {
            let body = read_json_file(&file)?;
            print_json(&client.post("/v1/local/workflows", Some(body)).await?)?;
        }
        Command::WorkflowValidate { file } => {
            let body = read_json_file(&file)?;
            print_json(
                &client
                    .post("/v1/local/workflows/validate", Some(body))
                    .await?,
            )?;
        }
        Command::Approve { id } => print_json(
            &client
                .post(
                    &format!("/v1/local/workflows/{}/approve", segment(&id)?),
                    None,
                )
                .await?,
        )?,
        Command::WorkflowRun { id } => print_json(
            &client
                .post(&format!("/v1/local/workflows/{}/run", segment(&id)?), None)
                .await?,
        )?,
        Command::Disable { id } => print_json(
            &client
                .post(
                    &format!("/v1/local/workflows/{}/disable", segment(&id)?),
                    None,
                )
                .await?,
        )?,
        Command::Runs { id } => print_json(
            &client
                .get(&format!("/v1/local/workflows/{}/runs", segment(&id)?))
                .await?,
        )?,
        Command::Events { after, limit } => print_json(
            &client
                .get(&format!(
                    "/v1/events?after={after}&limit={}",
                    limit.clamp(1, 500)
                ))
                .await?,
        )?,
        Command::Mcp { action } => match action {
            McpAction::List => print_json(&client.get("/v1/mcp/servers").await?)?,
            McpAction::Add {
                name,
                command,
                args,
            } => {
                let config = crate::settings::config_dir()?.join("aflyx.toml");
                let mut text = std::fs::read_to_string(&config).unwrap_or_default();
                text.push_str(&format!(
                    "\n[[mcp_servers]]\nname = \"{}\"\ntransport = \"stdio\"\ncommand = \"{}\"\nargs = [{}]\nenabled = true\n",
                    name,
                    command,
                    args.iter()
                        .map(|arg| format!("\"{}\"", arg.replace('"', "\\\"")))
                        .collect::<Vec<_>>()
                        .join(", ")
                ));
                std::fs::write(&config, text)?;
                print_json(&serde_json::json!({"name": name, "added": true}))?
            }
            McpAction::Auth { name } => {
                let config = crate::settings::config_dir()?.join("aflyx.toml");
                let text = std::fs::read_to_string(&config).unwrap_or_default();
                let block = text
                    .split("[[mcp_servers]]")
                    .skip(1)
                    .find(|block| block.contains(&format!("name = \"{name}\"")));
                let authorization_url = block.and_then(|block| {
                    block.lines().find_map(|line| {
                        line.trim()
                            .strip_prefix("oauth_authorization_url")
                            .and_then(|v| v.split_once('='))
                            .map(|(_, v)| v.trim().trim_matches('"').to_string())
                    })
                });
                match authorization_url {
                    Some(url) => {
                        print_json(&serde_json::json!({"name": name, "authorization_url": url}))?
                    }
                    None => {
                        anyhow::bail!("el servidor MCP '{name}' no declara oauth_authorization_url")
                    }
                }
            }
            McpAction::Debug { name } => print_json(
                &client
                    .get(&format!("/v1/mcp/{}/tools", segment(&name)?))
                    .await?,
            )?,
        },
        Command::McpTools { name, cursor } => {
            let suffix = cursor
                .map(|v| format!("?cursor={}", percent_encode_query(&v)))
                .unwrap_or_default();
            print_json(
                &client
                    .get(&format!("/v1/mcp/{}{}", segment(&name)?, suffix))
                    .await?,
            )?;
        }
        Command::McpCall { name, tool, file } => {
            let args = read_json_file(&file)?;
            print_json(
                &client
                    .post(
                        &format!("/v1/mcp/{}/call", segment(&name)?),
                        Some(serde_json::json!({"tool":tool,"arguments":args})),
                    )
                    .await?,
            )?;
        }
        Command::Post { path, file } => {
            if !path.starts_with("/v1/") {
                anyhow::bail!("only /v1/* API paths are accepted");
            }
            let metadata =
                std::fs::metadata(&file).with_context(|| format!("stat {}", file.display()))?;
            if metadata.len() > 1_500_000 {
                anyhow::bail!("JSON request file exceeds the 1.5 MiB client limit");
            }
            let raw = std::fs::read_to_string(&file)
                .with_context(|| format!("reading {}", file.display()))?;
            let body: Value =
                serde_json::from_str(&raw).context("request file must contain valid JSON")?;
            print_json(&client.request(Method::POST, &path, Some(body)).await?)?;
        }
    }
    Ok(())
}

fn read_json_file(file: &PathBuf) -> anyhow::Result<Value> {
    let metadata = std::fs::metadata(file).with_context(|| format!("stat {}", file.display()))?;
    if metadata.len() > 1_500_000 {
        anyhow::bail!("JSON request file exceeds the 1.5 MiB client limit");
    }
    let raw =
        std::fs::read_to_string(file).with_context(|| format!("reading {}", file.display()))?;
    serde_json::from_str(&raw).context("request file must contain valid JSON")
}

fn percent_encode_query(raw: &str) -> String {
    raw.bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
                (b as char).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect()
}

fn segment(id: &str) -> anyhow::Result<String> {
    if id.is_empty()
        || id.len() > 128
        || !id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    {
        anyhow::bail!("invalid resource id");
    }
    Ok(id.to_owned())
}

#[allow(dead_code)] // Consola remota heredada; `Command::Tui` usa la TUI Ratatui local.
async fn terminal_console(client: ApiClient) -> anyhow::Result<()> {
    println!("Aflyx terminal console — server-backed, no local shell. Type help or quit.");
    let stdin = tokio::io::stdin();
    let mut lines = tokio::io::BufReader::new(stdin).lines();
    loop {
        print!("aflyx> ");
        io::stdout().flush()?;
        let Some(line) = lines.next_line().await? else {
            break;
        };
        let mut words = line.split_whitespace();
        let Some(cmd) = words.next() else { continue };
        let result = match cmd {
            "help" => {
                println!("status | capabilities | policy | workflows | create FILE.json | validate FILE.json | approve ID | run ID | disable ID | runs ID | events [CURSOR] | skills | plugins | mcp-servers | mcp-tools NAME | mcp-call NAME TOOL ARGS.json | quit");
                continue;
            }
            "quit" | "exit" => break,
            "status" => client.get("/v1/status").await,
            "capabilities" => client.get("/v1/capabilities").await,
            "policy" => client.get("/v1/security/policy").await,
            "workflows" => client.get("/v1/local/workflows").await,
            "create" | "validate" => {
                let Some(file) = words.next() else {
                    println!("usage: {cmd} workflow.json");
                    continue;
                };
                match read_json_file(&PathBuf::from(file)) {
                    Ok(body) => {
                        let path = if cmd == "validate" {
                            "/v1/local/workflows/validate"
                        } else {
                            "/v1/local/workflows"
                        };
                        client.post(path, Some(body)).await
                    }
                    Err(e) => {
                        println!("{e:#}");
                        continue;
                    }
                }
            }
            "skills" => client.get("/v1/extensions/skills").await,
            "plugins" => client.get("/v1/extensions/plugins").await,
            "mcp-servers" => client.get("/v1/mcp/servers").await,
            "mcp-tools" => {
                let Some(name) = words.next() else {
                    println!("usage: mcp-tools NAME [CURSOR]");
                    continue;
                };
                let path = match segment(name) {
                    Ok(n) => {
                        let cursor = words
                            .next()
                            .map(|v| format!("?cursor={}", percent_encode_query(v)))
                            .unwrap_or_default();
                        format!("/v1/mcp/{n}/tools{cursor}")
                    }
                    Err(e) => {
                        println!("{e}");
                        continue;
                    }
                };
                client.get(&path).await
            }
            "mcp-call" => {
                let (Some(name), Some(tool), Some(file)) =
                    (words.next(), words.next(), words.next())
                else {
                    println!("usage: mcp-call NAME TOOL ARGS.json");
                    continue;
                };
                let name = match segment(name) {
                    Ok(v) => v,
                    Err(e) => {
                        println!("{e}");
                        continue;
                    }
                };
                match read_json_file(&PathBuf::from(file)) {
                    Ok(args) => {
                        client
                            .post(
                                &format!("/v1/mcp/{name}/call"),
                                Some(serde_json::json!({"tool":tool,"arguments":args})),
                            )
                            .await
                    }
                    Err(e) => {
                        println!("{e:#}");
                        continue;
                    }
                }
            }
            "events" => {
                let n = words
                    .next()
                    .unwrap_or("0")
                    .parse::<i64>()
                    .unwrap_or(0)
                    .max(0);
                client.get(&format!("/v1/events?after={n}&limit=50")).await
            }
            "approve" | "run" | "disable" | "runs" => {
                let Some(id) = words.next() else {
                    println!("usage: {cmd} ID");
                    continue;
                };
                let id = match segment(id) {
                    Ok(v) => v,
                    Err(e) => {
                        println!("{e}");
                        continue;
                    }
                };
                let path = match cmd {
                    "approve" => format!("/v1/local/workflows/{id}/approve"),
                    "run" => format!("/v1/local/workflows/{id}/run"),
                    "disable" => format!("/v1/local/workflows/{id}/disable"),
                    _ => format!("/v1/local/workflows/{id}/runs"),
                };
                if cmd == "runs" {
                    client.get(&path).await
                } else {
                    client.post(&path, None).await
                }
            }
            _ => {
                println!("unknown command; type help");
                continue;
            }
        };
        match result {
            Ok(v) => print_json(&v)?,
            Err(e) => println!("error: {e:#}"),
        }
    }
    Ok(())
}

struct RunOptions {
    message: Vec<String>,
    prompt: Option<String>,
    continue_last: bool,
    session: Option<String>,
    model: Option<String>,
    agent: Option<String>,
    format: String,
    files: Vec<PathBuf>,
    title: Option<String>,
    archived: bool,
    thinking: bool,
    auto: bool,
    safe: bool,
    plan: bool,
    watch: bool,
    worktree: Option<String>,
    fork: bool,
    variant: Option<String>,
    wizard: bool,
    log_level: Option<String>,
    print_logs: bool,
}

fn config_path(explicit: Option<&std::path::Path>) -> anyhow::Result<PathBuf> {
    if let Some(path) = explicit {
        return Ok(path.to_path_buf());
    }
    Ok(crate::settings::config_dir()?.join("aflyx.toml"))
}

fn last_session_file() -> anyhow::Result<PathBuf> {
    Ok(crate::settings::config_dir()?.join("last-session"))
}

fn current_fingerprint() -> anyhow::Result<String> {
    let mut hasher = std::collections::BTreeMap::new();
    for entry in std::fs::read_dir(".")? {
        let entry = entry?;
        if entry.file_type()?.is_file() {
            if let Ok(meta) = entry.metadata() {
                hasher.insert(
                    entry.file_name().to_string_lossy().to_string(),
                    meta.len()
                        + meta
                            .modified()?
                            .duration_since(std::time::UNIX_EPOCH)?
                            .as_millis() as u64,
                );
            }
        }
    }
    Ok(format!("{hasher:?}"))
}

async fn run_one_shot(
    opts: RunOptions,
    explicit_config: Option<&std::path::Path>,
) -> anyhow::Result<()> {
    let config_path = config_path(explicit_config)?;
    if !config_path.exists() {
        anyhow::bail!(
            "config no encontrada: {} (usa --config)",
            config_path.display()
        );
    }
    let cfg = crate::config::Config::load(&config_path)?;
    let db = if cfg.storage.database.is_absolute() {
        cfg.storage.database.clone()
    } else {
        config_path
            .parent()
            .unwrap_or_else(|| std::path::Path::new("."))
            .join(&cfg.storage.database)
    };
    let store = crate::store::Store::open(&db)?;
    let router = crate::router::ModelRouter::new(&cfg, store.clone())?;

    let mut text = if opts.message.is_empty() {
        opts.prompt.clone().unwrap_or_default()
    } else {
        opts.message.join(" ")
    };
    for file in &opts.files {
        let content = std::fs::read_to_string(file)
            .with_context(|| format!("no se pudo leer {}", file.display()))?;
        text.push_str(&format!("\n\n--- {} ---\n{content}", file.display()));
    }
    if text.trim().is_empty() {
        anyhow::bail!("falta el mensaje: aflyx run \"...\" o --prompt");
    }

    let session = if let Some(session) = &opts.session {
        session.clone()
    } else if opts.continue_last {
        std::fs::read_to_string(last_session_file()?)
            .unwrap_or_default()
            .trim()
            .to_string()
    } else {
        format!(
            "run-{}",
            chrono::Utc::now().timestamp_nanos_opt().unwrap_or_default()
        )
    };
    if session.is_empty() {
        anyhow::bail!("--continue sin sesión anterior");
    }
    let fork = if opts.fork {
        format!(
            "{session}-fork-{}",
            chrono::Utc::now().timestamp_nanos_opt().unwrap_or_default()
        )
    } else {
        session.clone()
    };
    let _ = store.create_session(&fork);
    let _ = store.update_session(
        &fork,
        &serde_json::json!({
            "title": opts.title.clone().unwrap_or_else(|| text.chars().take(48).collect()),
            "archived": opts.archived,
            "agent": opts.agent.clone().unwrap_or_default(),
            "worktree": opts.worktree.clone().unwrap_or_default()
        }),
    );
    let _ = std::fs::write(last_session_file()?, &fork);

    let (provider, model) = match &opts.model {
        Some(value) if value.contains('/') => {
            let mut parts = value.splitn(2, '/');
            (
                Some(parts.next().unwrap_or("").to_string()),
                Some(parts.next().unwrap_or("").to_string()),
            )
        }
        Some(value) => (None, Some(value.clone())),
        None => (None, None),
    };

    let mut specs = if opts.plan {
        crate::agent_tools::specs()
            .into_iter()
            .filter(|spec| {
                matches!(
                    spec.name.as_str(),
                    "read" | "glob" | "grep" | "webfetch" | "repo_map"
                )
            })
            .collect::<Vec<_>>()
    } else {
        crate::agent_tools::specs()
    };
    if opts.safe {
        specs.retain(|spec| !matches!(spec.name.as_str(), "shell" | "patch" | "undo" | "webfetch"));
    }
    let tools = crate::agent_tools::ToolContext::new(std::env::current_dir()?)
        .with_permissions(
            opts.auto && !opts.safe && !opts.plan,
            opts.auto && !opts.safe && !opts.plan,
        )
        .with_auto_commit(opts.auto && !opts.safe && !opts.plan)
        .with_session(fork.clone());
    let request = crate::models::ChatRequest {
        session_id: Some(fork.clone()),
        provider,
        model,
        messages: vec![crate::models::Message::text(
            crate::models::Role::User,
            text,
        )],
        max_output_tokens: None,
        temperature: None,
        max_cost_usd: None,
        tools: specs,
    };
    let start_fingerprint = if opts.watch {
        current_fingerprint().ok()
    } else {
        None
    };
    loop {
        if opts.format == "json" {
            print_json(&serde_json::json!({
                "type":"session",
                "sessionID":fork.clone(),
                "mode": if opts.plan { "plan" } else if opts.safe { "safe" } else if opts.auto { "auto" } else { "default" },
                "variant": opts.variant.clone(),
                "wizard": opts.wizard,
                "thinking": opts.thinking
            }))?;
        }
        let outcome =
            crate::agent_loop::run(&router, request.clone(), &tools, cfg.tools.max_steps).await?;
        if opts.format == "json" {
            print_json(&serde_json::json!({
                "type":"result",
                "sessionID":fork.clone(),
                "content":outcome.response.content,
                "steps":outcome.steps,
                "usage":outcome.response.usage,
                "reasoningVisible":opts.thinking
            }))?;
        } else {
            println!("{}", outcome.response.content);
            if opts.thinking {
                println!("[pensamiento visible: {} pasos]", outcome.steps);
            }
        }
        if opts.print_logs {
            eprintln!("[aflyx] sesión={fork} pasos={}", outcome.steps);
        }
        if let Some(level) = &opts.log_level {
            if opts.print_logs {
                eprintln!("[aflyx] log_level={level}");
            }
        }
        if !opts.watch {
            break;
        }
        loop {
            std::thread::sleep(std::time::Duration::from_millis(700));
            if current_fingerprint().ok() != start_fingerprint {
                break;
            }
        }
    }
    Ok(())
}

fn run_session(action: &SessionAction) -> anyhow::Result<()> {
    let cfg = crate::config::Config::load(&config_path(None)?)?;
    let store = crate::store::Store::open(&cfg.storage.database)?;
    match action {
        SessionAction::List => {
            let rows = store.list_sessions(100)?;
            print_json(&json!({"sessions": rows}))?;
        }
        SessionAction::Delete { id } => {
            store.update_session(id, &json!({"archived": true}))?;
            println!("archivada {id}");
        }
        SessionAction::Export { path } => {
            let rows = store.list_sessions(1000)?;
            std::fs::write(path, serde_json::to_string_pretty(&rows)?)?;
            println!("exportadas {} sesiones", rows.len());
        }
        SessionAction::Import { path } => {
            let rows: Vec<Value> = serde_json::from_str(&std::fs::read_to_string(path)?)?;
            let mut count = 0;
            for row in rows {
                if let Some(id) = row.get("id").and_then(Value::as_str) {
                    let _ = store.create_session(id);
                    let _ = store.update_session(id, &row);
                    count += 1;
                }
            }
            println!("importadas {count} sesiones");
        }
        SessionAction::Get { id } => print_json(&store.session_metadata(id)?)?,
    }
    Ok(())
}

fn run_service(action: &ServiceAction, config: Option<&std::path::Path>) -> anyhow::Result<()> {
    let path = config_path(config)?;
    match action {
        ServiceAction::Start => {
            if !path.exists() {
                anyhow::bail!("config no encontrada: {}", path.display());
            }
            print_json(&crate::supervisor::start(&path)?)?;
        }
        ServiceAction::Restart => {
            let _ = crate::supervisor::stop()?;
            print_json(&crate::supervisor::start(&path)?)?;
        }
        ServiceAction::Status => print_json(&crate::supervisor::status()?)?,
        ServiceAction::Stop => print_json(&crate::supervisor::stop()?)?,
        ServiceAction::Get { name } => {
            let target = name.clone().unwrap_or_else(|| path.display().to_string());
            print_json(&json!({"name":target,"exists":std::path::Path::new(&target).exists()}))?;
        }
        ServiceAction::Set { key, value } => {
            let text = if path.exists() {
                std::fs::read_to_string(&path)?
            } else {
                String::new()
            };
            let line = format!("{key} = \"{value}\"\n");
            let updated = if text.contains(&format!("{key} =")) {
                text.lines()
                    .map(|l| {
                        if l.trim_start().starts_with(&format!("{key} =")) {
                            line.trim_end()
                        } else {
                            l
                        }
                    })
                    .collect::<Vec<_>>()
                    .join("\n")
                    + "\n"
            } else {
                text + &line
            };
            std::fs::write(&path, updated)?;
            print_json(&json!({"key":key,"value":value}))?;
        }
        ServiceAction::Unset { key } => {
            let text = if path.exists() {
                std::fs::read_to_string(&path)?
            } else {
                String::new()
            };
            let kept = text
                .lines()
                .filter(|l| !l.trim_start().starts_with(&format!("{key} =")))
                .collect::<Vec<_>>()
                .join("\n");
            std::fs::write(&path, kept)?;
            print_json(&json!({"key":key,"removed":true}))?;
        }
        ServiceAction::Logs { lines } => println!("{}", crate::supervisor::logs(*lines)?),
    }
    Ok(())
}

#[derive(Clone)]
struct StatsOptions {
    days: Option<u32>,
    year: bool,
    all: bool,
    project: Option<String>,
    models: bool,
    tools: bool,
    cost: bool,
    full: bool,
    limit: Option<usize>,
}

fn run_stats(json: bool, options: StatsOptions) -> anyhow::Result<()> {
    let config_path = crate::settings::config_dir()?.join("aflyx.toml");
    if !config_path.exists() {
        anyhow::bail!("config no encontrada: {}", config_path.display());
    }
    let config = crate::config::Config::load(&config_path)?;
    let store = crate::store::Store::open(&config.storage.database)?;
    let mut snapshot = store.metrics_snapshot()?;
    let window = if options.year {
        Some(365)
    } else if options.all {
        None
    } else {
        Some(options.days.unwrap_or(30))
    };
    if let Some(object) = snapshot.as_object_mut() {
        object.insert("window_days".to_string(), serde_json::Value::from(window));
        if let Some(project) = options.project {
            object.insert("project".to_string(), serde_json::Value::from(project));
        }
        if !options.full && !options.models && !options.tools {
            for key in ["tools", "events"] {
                object.remove(key);
            }
        }
        if let (Some(limit), Some(tools)) = (
            options.limit,
            object
                .get_mut("tools")
                .and_then(serde_json::Value::as_array_mut),
        ) {
            tools.truncate(limit);
        }
    }
    if options.cost {
        println!("coste_hoy_usd: {}", store.daily_cost()?);
    }
    if json {
        print_json(&snapshot)?;
    } else if options.models {
        println!("modelos: {}", snapshot["models"]);
    } else if options.tools {
        println!("herramientas: {}", snapshot["tools"]);
    } else {
        println!("sesiones: {}", snapshot["sessions"]);
        println!("mensajes: {}", snapshot["messages"]);
        println!("eventos:  {}", snapshot["events"]);
        println!("memorias: {}", snapshot["memories"]);
        if options.full {
            println!("modelos: {}", snapshot["models"]);
            println!("herramientas: {}", snapshot["tools"]);
        }
    }
    Ok(())
}

fn run_auth(action: &AuthAction) -> anyhow::Result<()> {
    match action {
        AuthAction::List { format } => {
            let value = crate::credentials::list_masked();
            if format == "json" {
                print_json(&value)?;
            } else {
                for record in value["records"].as_array().into_iter().flatten() {
                    println!(
                        "{} {} {}",
                        record["key"].as_str().unwrap_or(""),
                        record["kind"].as_str().unwrap_or(""),
                        record["hint"].as_str().unwrap_or("")
                    );
                }
            }
        }
        AuthAction::Login { target, method } => {
            let target = target.clone().unwrap_or_default();
            if target.is_empty() {
                anyhow::bail!("target requerido");
            }
            println!(
                "login {target} ({})",
                method.clone().unwrap_or_else(|| "oauth".into())
            );
            println!(
                "endpoint: {}",
                std::env::var("AFLYX_AUTH_BASE").unwrap_or_else(|_| "https://auth.invalid".into())
            );
        }
        AuthAction::Logout { target } => {
            let target = target.clone().unwrap_or_default();
            if target.is_empty() {
                anyhow::bail!("target requerido");
            }
            let removed = crate::credentials::clear_provider(&target)?;
            println!(
                "logout {target}: {}",
                if removed { "ok" } else { "sin credencial" }
            );
        }
        AuthAction::Export { target } => {
            let mut value = crate::credentials::list_masked();
            if let Some(target) = target {
                if let Some(records) = value["records"].as_array_mut() {
                    records.retain(|record| record["key"].as_str().unwrap_or("").contains(target));
                }
            }
            print_json(&value)?;
        }
        AuthAction::Import { file } => {
            let manifest: Value = serde_json::from_str(&std::fs::read_to_string(file)?)?;
            print_json(&crate::credentials::import_sources(&manifest))?;
        }
        AuthAction::Switch { target } => {
            let path = crate::credentials::path()
                .parent()
                .map(|p| p.join("profile"))
                .unwrap_or_default();
            std::fs::write(path, target)?;
            println!("perfil activo: {target}");
        }
        AuthAction::Set { provider, key } => {
            crate::credentials::set_api_key(provider, key)?;
            println!("credencial guardada para {provider}");
        }
        AuthAction::Remove { provider } => {
            if crate::credentials::clear_provider(provider)? {
                println!("credenciales de {provider} eliminadas");
            } else {
                println!("no había credenciales de {provider}");
            }
        }
    }
    Ok(())
}

fn subcommands(cmd: &clap::Command) -> Vec<(String, String)> {
    cmd.get_subcommands()
        .filter(|sub| !sub.is_hide_set())
        .map(|sub| {
            (
                sub.get_name().to_string(),
                sub.get_about().map(ToString::to_string).unwrap_or_default(),
            )
        })
        .collect()
}

fn completion_script(shell: Shell) -> String {
    let mut command = Args::command();
    command.build();
    let top = subcommands(&command);
    let top_names = top
        .iter()
        .map(|(name, _)| name.as_str())
        .collect::<Vec<_>>()
        .join(" ");
    match shell {
        Shell::Bash => {
            let mut cases = String::new();
            for (name, _) in &top {
                if let Some(sub) = command.find_subcommand(name) {
                    let children = subcommands(sub);
                    if !children.is_empty() {
                        cases.push_str(&format!(
                            "    {name}) COMPREPLY=( $(compgen -W \"{} --help\" -- \"$cur\") ) ;;\n",
                            children
                                .iter()
                                .map(|(child, _)| child.as_str())
                                .collect::<Vec<_>>()
                                .join(" ")
                        ));
                    }
                }
            }
            format!(
                r#"_aflyx() {{
    local cur cmd
    COMPREPLY=()
    cur="${{COMP_WORDS[COMP_CWORD]}}"
    cmd="${{COMP_WORDS[1]}}"
    case "$cmd" in
{cases}    *) COMPREPLY=( $(compgen -W "{top_names} --server --help --version" -- "$cur") ) ;;
    esac
}}
complete -F _aflyx aflyx
"#
            )
        }
        Shell::Zsh => {
            let mut commands = String::new();
            for (name, about) in &top {
                commands.push_str(&format!(
                    "    '{name}:{}'\n",
                    about.replace('\'', "").replace('\n', " ")
                ));
            }
            let mut cases = String::new();
            for (name, _) in &top {
                if let Some(sub) = command.find_subcommand(name) {
                    let children = subcommands(sub);
                    if !children.is_empty() {
                        cases.push_str(&format!(
                            "        {name}) _values '{name}' {} ;;\n",
                            children
                                .iter()
                                .map(|(child, _)| child.as_str())
                                .collect::<Vec<_>>()
                                .join(" ")
                        ));
                    }
                }
            }
            format!(
                r#"#compdef aflyx
_aflyx() {{
    local -a commands
    commands=(
{commands}    )
    _arguments -C \
        '--server[server URL]:url:' \
        '1:command:->command' \
        '*::arg:->args'
    case $state in
        command) _describe 'command' commands ;;
        args)
            case $words[1] in
{cases}            esac
            ;;
    esac
}}
_aflyx "$@"
"#
            )
        }
        Shell::Fish => {
            let mut out = String::from("complete -c aflyx -f\n");
            for (name, about) in &top {
                out.push_str(&format!(
                    "complete -c aflyx -n '__fish_use_subcommand' -a {name} -d '{}'\n",
                    about.replace('\'', "")
                ));
            }
            for (name, _) in &top {
                if let Some(sub) = command.find_subcommand(name) {
                    let children = subcommands(sub);
                    if !children.is_empty() {
                        out.push_str(&format!(
                            "complete -c aflyx -n '__fish_seen_subcommand_from {name}' -a '{}'\n",
                            children
                                .iter()
                                .map(|(child, _)| child.as_str())
                                .collect::<Vec<_>>()
                                .join(" ")
                        ));
                    }
                }
            }
            out
        }
        Shell::Powershell => {
            let quoted = top
                .iter()
                .map(|(name, _)| format!("'{name}'"))
                .collect::<Vec<_>>()
                .join(",");
            format!(
                r#"Register-ArgumentCompleter -Native -CommandName aflyx -ScriptBlock {{
    param($wordToComplete, $commandAst, $cursorPosition)
    $commands = @({quoted})
    $commands | Where-Object {{ $_ -like "$wordToComplete*" }} | ForEach-Object {{
        [System.Management.Automation.CompletionResult]::new($_, $_, 'ParameterValue', $_)
    }}
}}
"#
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{segment, upgrade_asset_name, upgrade_package_command};
    #[test]
    fn cursor_query_is_percent_encoded() {
        assert_eq!(super::percent_encode_query("a+b/c="), "a%2Bb%2Fc%3D");
    }
    #[test]
    fn resource_ids_are_path_safe() {
        assert_eq!(segment("wf_123-abc").unwrap(), "wf_123-abc");
        assert!(segment("../secret").is_err());
        assert!(segment("a/b").is_err());
        assert!(segment("").is_err());
    }

    #[test]
    fn upgrade_acepta_los_metodos_del_rival_y_artefactos() {
        for method in ["curl", "npm", "pnpm", "bun", "yarn", "vp", "brew", "winget"] {
            assert!(
                method == "curl" || upgrade_package_command(method, "1.2.3").is_some(),
                "falta el método {method}"
            );
        }
        let asset = upgrade_asset_name("v1.2.3");
        assert!(asset.is_none() || asset.unwrap().starts_with("aflyx-v1.2.3-"));
    }
}
