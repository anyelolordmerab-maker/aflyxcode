#![allow(dead_code)] // este binario comparte módulos con el daemon
mod acp;
mod acp_server;
mod agent_loop;
mod agent_pool;
mod agent_tools;
mod api_contract;
mod api_contract_generated;
mod automation;
mod checkpoints;
mod cli;
mod client;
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
mod keymap;
mod local_automation;
mod lsp;
mod mcp;
mod mcp_auth;
mod mcp_client;
mod memory;
mod models;
mod monetization;
mod orchestrator;
mod pairing;
mod platform;
mod plugin_bridge;
mod policy;
#[allow(dead_code)]
mod prompt;
mod providers;
mod pty_pool;
mod qr;
mod repo_map;
mod router;
mod sandbox;
mod secrets;
mod server;
mod session_phases;
mod settings;
mod settings_catalog;
mod skill_layer;
mod store;
mod supervisor;
mod telemetry;
mod tool_registry;
mod tools;
mod tui;
#[allow(dead_code)]
mod util_exact;
#[allow(dead_code)]
mod util_locale;
#[allow(dead_code)]
mod util_paths;
mod voice;
mod workflow_authoring;
mod workflows_io;
mod workspace;
#[tokio::main]
async fn main() -> anyhow::Result<()> {
    cli::run().await
}
