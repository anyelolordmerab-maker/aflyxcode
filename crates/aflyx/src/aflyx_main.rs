mod cli;
mod client;
mod settings;
mod settings_catalog;
mod tools;
#[tokio::main]
async fn main() -> anyhow::Result<()> {
    cli::run().await
}
