mod agent_pool;
mod checkpoints;
mod cli;
mod client;
mod cron;
mod hooks;
mod lsp;
mod settings;
mod settings_catalog;
mod tools;
mod tui;
#[tokio::main]
async fn main() -> anyhow::Result<()> {
    cli::run().await
}
