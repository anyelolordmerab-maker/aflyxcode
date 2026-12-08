mod cli;
mod client;
mod tools;
#[tokio::main]
async fn main() -> anyhow::Result<()> {
    cli::run().await
}
