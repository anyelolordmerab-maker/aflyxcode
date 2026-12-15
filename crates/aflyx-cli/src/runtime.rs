//! Builds the in-process server runtime: database → `aflyx_core::app::App` → session runner →
//! `aflyx_backend` HTTP server (which also resumes suspended sessions at boot).

use std::sync::Arc;

use aflyx_core::app::App;
use aflyx_util::Global;

pub struct Runtime {
    pub app: Arc<App>,
    pub runner: Arc<aflyx_core::runner::Engine>,
}

/// Open the channel database and construct the core runtime + session runner.
pub fn build(global: &Global) -> anyhow::Result<Runtime> {
    // The certificate store is read while the database opens; the HTTP clients below need it.
    aflyx_util::http::preload();
    let db = aflyx_storage::Database::open(
        &global.database(aflyx_util::version::CHANNEL),
        &global.data,
    )?;
    let app = App::new(global.clone(), db, aflyx_util::version::VERSION);
    let services = aflyx_core::services::default_services(&app);
    let runner = aflyx_core::runner::Engine::new(app.clone(), &services);
    Ok(Runtime { app, runner })
}

/// Bind the HTTP API for the runtime (marks it ready). `aflyx_backend::start` adopts an inherited
/// `AFLYX_PTY_HANDOFF` at boot; the returned engine serves
/// `POST /api/experimental/persistent-pty/handoff` (`Engine::prepare_pty_handoff`), which the
/// client side of `service stop/restart`/version replacement calls before terminating this process
/// and then passes to the replacement contender through `AFLYX_PTY_HANDOFF` (`service.rs`).
pub async fn serve(
    rt: &Runtime,
    opts: aflyx_server::ServerOptions,
) -> anyhow::Result<(
    aflyx_server::RunningServer,
    std::sync::Arc<aflyx_backend::Engine>,
)> {
    aflyx_backend::start(rt.app.clone(), Some(rt.runner.clone()), opts).await
}
