//! CLI compatibility facade over the canonical AflyxCode runtime.
//!
//! Runtime construction and server lifecycle live in aflyx-runtime so future entry points cannot
//! accidentally build a second App, runner, or database.

pub use aflyx_runtime::Runtime;

pub fn build(global: &aflyx_util::Global) -> anyhow::Result<Runtime> {
    aflyx_runtime::build(global)
}

pub fn build_with_database(
    global: &aflyx_util::Global,
    database_path: &std::path::Path,
) -> anyhow::Result<Runtime> {
    aflyx_runtime::build_with_database(global, database_path)
}

/// Bind the canonical HTTP API and return its engine for persistent-PTY handoff.
pub async fn serve(
    runtime: &Runtime,
    options: aflyx_server::ServerOptions,
) -> anyhow::Result<(
    aflyx_server::RunningServer,
    std::sync::Arc<aflyx_backend::Engine>,
)> {
    aflyx_runtime::serve(runtime, options).await
}

/// Stop process-owned transports after the server has stopped accepting requests.
pub async fn shutdown(runtime: &Runtime) {
    aflyx_runtime::shutdown(runtime).await;
}
