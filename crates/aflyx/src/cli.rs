use crate::client::ApiClient;
use anyhow::Context;
use clap::{CommandFactory, Parser, Subcommand, ValueEnum};
use reqwest::Method;
use serde_json::Value;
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
pub enum AuthAction {
    /// List stored credentials, masked.
    List,
    /// Store an API key for a provider.
    Set { provider: String, key: String },
    /// Remove all credentials for a provider.
    Remove { provider: String },
}

#[derive(Subcommand)]
pub enum SessionAction {
    /// List sessions from the local database.
    List {
        #[arg(long)]
        json: bool,
    },
    /// Show a session transcript.
    Get { id: String },
    /// Delete a session.
    Delete { id: String },
}

#[derive(Subcommand)]
pub enum ServiceAction {
    /// Start the daemon in background.
    Start,
    /// Stop the daemon by pidfile.
    Stop,
    /// Show whether the daemon is running.
    Status,
    /// Show the last log lines.
    Logs {
        #[arg(long, default_value_t = 50)]
        lines: usize,
    },
}

#[derive(Clone, Copy, Debug, ValueEnum)]
pub enum Shell {
    Bash,
    Zsh,
    Fish,
    Powershell,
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
        SettingsAction::Models { provider, json } => {
            crate::settings_catalog::render_models(provider.as_deref(), *json)
        }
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
    #[arg(long, global = true, value_parser = ["bash","zsh","fish","powershell"])]
    completions_flag: Option<String>,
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
    McpServers,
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
    },
    /// Run AflyxCode with a message (one-shot, headless or JSON).
    Run {
        /// Message to send; if empty, uses --prompt.
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        message: Vec<String>,
        #[arg(short = 'c', long)]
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
    Serve,
    /// Start the minimal interactive interface.
    Mini,
    /// Start an Agent Client Protocol server.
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
            return crate::tui::run();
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
        Command::Models { provider, json } => {
            return crate::settings_catalog::render_models(provider.as_deref(), *json);
        }
        Command::Run { .. }
        | Command::Session { .. }
        | Command::Serve
        | Command::Mini
        | Command::Acp => {
            // Estos comandos necesitan proveedor o daemon: se manejan abajo.
        }
        Command::Service { action } => return run_service(action, args.config.as_deref()),
        Command::Stats { json } => return run_stats(*json),
        Command::Completions { shell } => {
            print!("{}", completion_script(*shell));
            return Ok(());
        }
        Command::Tui => return crate::tui::run(),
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
        Command::Models { provider, json } => {
            crate::settings_catalog::render_models(provider.as_deref(), json)?
        }
        Command::Service { action } => run_service(&action, args.config.as_deref())?,
        Command::Stats { json } => run_stats(json)?,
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
                    continue_last: continue_last,
                    session: session.clone(),
                    model: model.clone(),
                    agent: agent.clone(),
                    format: format.clone(),
                    files: file.clone(),
                    title: title.clone(),
                    archived: archived,
                    thinking: thinking,
                    auto: auto || args.auto,
                    safe: safe,
                    plan: plan,
                    watch: watch,
                    worktree: worktree.clone(),
                    fork: fork,
                    variant: variant.clone(),
                    wizard: args.wizard,
                    log_level: args.log_level.clone(),
                    print_logs: args.print_logs,
                },
                args.config.as_deref(),
            )
            .await?
        }
        Command::Session { action } => run_session(&action)?,
        Command::Plugin { action } => run_plugin_alias(&action)?,
        Command::Serve => {
            let config = match args.config.as_deref() {
                Some(path) => path.to_path_buf(),
                None => crate::settings::config_dir()?.join("aflyx.toml"),
            };
            if !config.exists() {
                anyhow::bail!("config no encontrada: {}", config.display());
            }
            crate::server::serve(crate::config::Config::load(&config)?).await?
        }
        Command::Mini => crate::tui::run_mini()?,
        Command::Acp => crate::acp_server::serve(std::env::current_dir()?)?,
        Command::Tui => crate::tui::run()?,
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
        Command::McpServers => print_json(&client.get("/v1/mcp/servers").await?)?,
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
    let config_path = config_path(None)?;
    let cfg = crate::config::Config::load(&config_path)?;
    let store = crate::store::Store::open(&cfg.storage.database)?;
    match action {
        SessionAction::List { json } => {
            let rows = store.list_sessions(100)?;
            if *json {
                print_json(&serde_json::json!({"sessions": rows}))?;
            } else {
                for row in rows {
                    println!("{}", row["id"].as_str().unwrap_or(""));
                }
            }
        }
        SessionAction::Get { id } => print_json(&store.session_metadata(id)?)?,
        SessionAction::Delete { id } => {
            store.update_session(id, &serde_json::json!({"archived": true}))?;
            println!("archivada {id}");
        }
    }
    Ok(())
}

fn run_service(action: &ServiceAction, config: Option<&std::path::Path>) -> anyhow::Result<()> {
    let config_path = match config {
        Some(path) => path.to_path_buf(),
        None => crate::settings::config_dir()?.join("aflyx.toml"),
    };
    match action {
        ServiceAction::Start => {
            if !config_path.exists() {
                anyhow::bail!(
                    "config no encontrada: {} (usa --config)",
                    config_path.display()
                );
            }
            print_json(&crate::supervisor::start(&config_path)?)?;
        }
        ServiceAction::Stop => print_json(&crate::supervisor::stop()?)?,
        ServiceAction::Status => print_json(&crate::supervisor::status()?)?,
        ServiceAction::Logs { lines } => println!("{}", crate::supervisor::logs(*lines)?),
    }
    Ok(())
}

fn run_stats(json: bool) -> anyhow::Result<()> {
    let config_path = crate::settings::config_dir()?.join("aflyx.toml");
    if !config_path.exists() {
        anyhow::bail!("config no encontrada: {}", config_path.display());
    }
    let config = crate::config::Config::load(&config_path)?;
    let store = crate::store::Store::open(&config.storage.database)?;
    let snapshot = store.metrics_snapshot()?;
    if json {
        print_json(&snapshot)?;
    } else {
        println!("sesiones: {}", snapshot["sessions"]);
        println!("mensajes: {}", snapshot["messages"]);
        println!("eventos:  {}", snapshot["events"]);
        println!("memorias: {}", snapshot["memories"]);
    }
    Ok(())
}

fn run_auth(action: &AuthAction) -> anyhow::Result<()> {
    match action {
        AuthAction::List => print_json(&crate::credentials::list_masked())?,
        AuthAction::Set { provider, key } => {
            crate::credentials::set_api_key(provider, key)?;
            println!("credencial guardada para {provider}");
            println!("archivo: {}", crate::credentials::path().display());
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
    use super::segment;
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
}
