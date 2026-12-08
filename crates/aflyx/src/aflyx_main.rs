mod cli;
mod client;
#[tokio::main]
async fn main() -> anyhow::Result<()> {
    cli::run().await
}
