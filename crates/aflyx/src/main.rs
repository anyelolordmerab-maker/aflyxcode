mod acp;
mod acp_server;
mod agent_loop;
mod agent_tools;
mod api_contract;
mod api_contract_generated;
mod automation;
mod config;
mod context_engine;
mod credentials;
mod cron;
mod dashboard;
mod error;
mod ext_compat;
mod extensions;
#[allow(dead_code)]
mod fuzzy;
mod hooks;
mod local_automation;
mod lsp;
mod mcp;
mod mcp_auth;
mod mcp_client;
mod memory;
mod models;
mod monetization;
mod orchestrator;
#[allow(dead_code)]
mod pairing;
mod platform;
#[allow(dead_code)]
mod plugin_bridge;
mod policy;
#[allow(dead_code)]
mod prompt;
mod providers;
mod pty_pool;
mod repo_map;
mod router;
mod sandbox;
mod secrets;
mod server;
#[allow(dead_code)]
mod session_phases;
mod settings;
mod settings_catalog;
#[allow(dead_code)]
mod skill_layer;
mod store;
mod supervisor;
mod telemetry;
mod tool_registry;
mod tools;
#[allow(dead_code)]
mod util_exact;
#[allow(dead_code)]
mod util_locale;
#[allow(dead_code)]
mod util_paths;
mod workflow_authoring;
mod workflows_io;
mod workspace;

use anyhow::Context;
use clap::{Parser, Subcommand};
use config::Config;
use std::path::PathBuf;
use tracing_subscriber::EnvFilter;

#[derive(Parser)]
#[command(
    name = "aflyxd",
    version,
    about = "AflyxCode durable agent and automation server"
)]
struct Args {
    #[arg(long, default_value = "./aflyx.toml", global = true)]
    config: PathBuf,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    Serve,
    Doctor,
    Mcp,
    /// Run the ACP v1 stdio server for IDE clients.
    Acp,
    /// Initialize an external ACP agent using the official stable v1 SDK.
    AcpProbe {
        #[arg(required = true, trailing_var_arg = true)]
        command: Vec<String>,
    },
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();
    let args = Args::parse();
    let cfg = Config::load(&args.config).context("loading Aflyx configuration")?;
    cfg.validate()?;
    match args.command {
        Command::Doctor => {
            println!("AflyxCode configuration: valid");
            println!("Database: {}", cfg.storage.database.display());
            println!("Workspace: {}", cfg.workspace.root.display());
            println!(
                "Enabled providers: {}",
                cfg.providers.iter().filter(|p| p.enabled).count()
            );
            println!(
                "Automation executable allowlist: {} entries",
                cfg.automation.allowed_executables.len()
            );
            println!(
                "Termux:API command allowlist: {} entries",
                cfg.automation.allowed_termux_commands.len()
            );
        }
        Command::Serve => server::serve(cfg).await?,
        Command::Mcp => {
            let root = cfg.workspace.root.clone();
            mcp::serve_stdio(root, cfg.storage.database.clone(), cfg.automation.clone()).await?;
        }
        Command::Acp => acp_server::serve(cfg.workspace.root.clone())?,
        Command::AcpProbe { command } => acp::probe(command).await?,
    }
    Ok(())
}
