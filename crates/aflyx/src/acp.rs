//! Stable ACP v1 process connector diagnostic. The full persistent session bridge
//! is intentionally separate; this command proves that a configured child speaks ACP.
use agent_client_protocol::{schema::ProtocolVersion, v1::schema::InitializeRequest};
use agent_client_protocol::{AcpAgent, Client};

pub async fn probe(args: Vec<String>) -> anyhow::Result<()> {
    if args.is_empty() {
        anyhow::bail!("usage: aflyxd acp-probe -- <agent-command> [args...]");
    }
    let agent = AcpAgent::from_args(args)?;
    Client
        .v1()
        .name("aflyxd")
        .connect_with(agent, async |cx| {
            let response = cx
                .send_request(InitializeRequest::new(ProtocolVersion::V1))
                .block_task()
                .await?;
            tracing::info!(?response, "ACP v1 agent initialized successfully");
            Ok(())
        })
        .await?;
    Ok(())
}
