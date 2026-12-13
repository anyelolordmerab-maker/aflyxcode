#![allow(dead_code)] // este binario comparte módulos con el daemon
mod agent_pool;
mod automation;
mod checkpoints;
mod cli;
mod client;
mod config;
mod credentials;
mod cron;
mod hooks;
mod local_automation;
mod lsp;
mod memory;
mod models;
mod orchestrator;
mod platform;
mod settings;
mod settings_catalog;
mod store;
mod supervisor;
mod tools;
mod tui;
#[tokio::main]
async fn main() -> anyhow::Result<()> {
    cli::run().await
}
