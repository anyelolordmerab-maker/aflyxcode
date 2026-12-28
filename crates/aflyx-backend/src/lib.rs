//! `aflyx_server::Backend` implemented over `aflyx_core::App` (spec 06): every HTTP operation maps to
//! a core service, a direct storage/git/config call, or a documented `TODO(core)` stub.

pub mod automations;
pub mod backend;
pub mod blobs;
mod browser_tunnel;
pub mod catalog;
mod client_mcp;
pub mod embeddings;
pub mod engine;
pub mod file_watch;
pub mod fs;
pub mod fuzzy;
pub mod locations;
pub mod machines;
pub mod notify;
pub mod persistent;
pub mod plugins;
pub mod pty_handoff;
pub mod sessions;
pub mod shells;
pub mod spaces;
pub mod stats;
pub mod store;
pub mod util;
pub mod vcs_watch;
pub mod workflow_graph;
pub mod workflow_scheduler;

use std::sync::Arc;

use aflyx_core::app::App;
pub use engine::Engine;

/// Build the backend Engine over the supplied canonical App/runner graph.
///
/// Used by the runtime composition root for non-HTTP adapters. The same initialization path
/// is used by the HTTP server; callers must not construct Engine directly.
pub fn build_engine(
    app: Arc<App>,
    runner: Option<Arc<aflyx_core::runner::Engine>>,
) -> Arc<Engine> {
    engine(app, runner)
}

fn engine(app: Arc<App>, runner: Option<Arc<aflyx_core::runner::Engine>>) -> Arc<Engine> {
    match runner {
        Some(r) => {
            if r.app.coordinator.get().is_none() {
                r.install();
            }
            Engine::with_runner(r)
        }
        None => Engine::new(app),
    }
}

/// Bind the HTTP server and mark it ready (the app is already built). Pass the core session
/// runner to enable execution, the model catalog and integrations over its services (it is
/// installed as the app's coordinator if no coordinator is set yet).
pub async fn run_server(
    app: Arc<App>,
    runner: Option<Arc<aflyx_core::runner::Engine>>,
    opts: aflyx_server::ServerOptions,
) -> anyhow::Result<aflyx_server::RunningServer> {
    Ok(start(app, runner, opts).await?.0)
}

/// [`run_server`] that also returns the engine, so the CLI can call
/// [`Engine::prepare_pty_handoff`] on service stop/restart.
/// Initialize vendor backend services for an adapter that does not bind HTTP.
///
/// The supplied Engine must come from the canonical runtime composition root. This installs
/// plugins, process services and durable schedulers exactly as the HTTP server does.
pub async fn initialize(
    engine: &Arc<Engine>,
    opts: &aflyx_server::ServerOptions,
) {
    plugins::install(engine, opts);
    engine.app.plugins.local.enable();
    if engine.runner.is_some() {
        engine.app.plugins.local.follow_rebuilds();
    }
    let pty = engine.persistent().await.clone();
    engine.shell().attach_daemon(pty);
}

/// Start process-owned vendor background services for an adapter-only runtime.
pub fn start_background_services(engine: &Arc<Engine>) {
    start_v1_import(engine);
    start_models_refresh(engine);
    start_project_sweep(engine);
    if let Some(runner) = &engine.runner {
        runner.videos.run();
    }
    automations::start(engine);
    workflow_scheduler::start(engine);
    tokio::spawn(engine.app.search_build.clone().run());
}

/// Bind the HTTP server and mark it ready (the app is already built). Pass the core session
/// runner to enable execution, the model catalog and integrations over its services (it is
/// installed as the app's coordinator if no coordinator is set yet).
pub async fn run_server(
    app: Arc<App>,
    runner: Option<Arc<aflyx_core::runner::Engine>>,
    opts: aflyx_server::ServerOptions,
) -> anyhow::Result<aflyx_server::RunningServer> {
    Ok(start(app, runner, opts).await?.0)
}

/// [`run_server`] that also returns the engine, so the CLI can call
/// [`Engine::prepare_pty_handoff`] on service stop/restart.
pub async fn start(
    app: Arc<App>,
    runner: Option<Arc<aflyx_core::runner::Engine>>,
    opts: aflyx_server::ServerOptions,
) -> anyhow::Result<(aflyx_server::RunningServer, Arc<Engine>)> {
    let engine = engine(app, runner);
    initialize(&engine, &opts).await;
    let server =
        aflyx_server::serve(engine.clone() as Arc<dyn aflyx_server::Backend>, opts).await?;
    server.set_ready();
    start_background_services(&engine);
    Ok((server, engine))
}

/// Installs the pinned `aflyx-pty` binary in the background when it is missing, so the managed service runs
/// later shell commands in the process daemon (upstream embeds the binary).
pub async fn prefetch_pty(engine: &Arc<Engine>) {
    engine.persistent().await.prefetch();
}

/// Restart continuity (`installRestartContinuity`): resume sessions whose execution claim survived the last
/// process. Only the managed service (`serve --service`) owns it; `--standalone`, `--stdio` and plain
/// `serve` never resume.
pub fn resume_suspended(engine: &Arc<Engine>) {
    let Some(r) = engine.runner.clone() else {
        return;
    };
    tokio::spawn(async move {
        match r.resume_suspended().await {
            Ok(n) if n > 0 => tracing::info!(count = n, "resumed suspended sessions"),
            Ok(_) => {}
            Err(e) => tracing::warn!(error = %e, "failed to resume suspended sessions"),
        }
    });
}

/// Start the models.dev background refresh (`ModelsDev.layer`: when the catalog is first needed, then every
/// 5 minutes, unless `AFLYX_DISABLE_MODELS_FETCH` is set). A refresh that changed the catalog publishes
/// `models-dev.refreshed` server-wide, then the models.dev plugin of every loaded location reloads its
/// integrations and providers (`integration.updated`, `provider.updated`, and `model.updated` from the
/// model State that follows providers). Catalogs rebuild on their next read, since they are keyed by
/// the models.dev data they were built from.
pub fn start_models_refresh(engine: &Arc<Engine>) {
    let models_dev = engine.models().models_dev.clone();
    if !models_dev.options().fetch {
        return;
    }
    let mut refreshed = models_dev.subscribe();
    models_dev.refresh_on_first_use();
    // Upstream builds the models.dev service, and forks its refresh, when the first location boots.
    let pending = Arc::downgrade(&models_dev);
    engine.locations.on_build(Arc::new(move || {
        if let Some(models_dev) = pending.upgrade() {
            models_dev.start_pending_refresh();
        }
    }));
    let engine = Arc::downgrade(engine);
    tokio::spawn(async move {
        loop {
            match refreshed.recv().await {
                Ok(()) | Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {}
                Err(tokio::sync::broadcast::error::RecvError::Closed) => return,
            }
            let Some(engine) = engine.upgrade() else {
                return;
            };
            engine
                .app
                .bus
                .publish("models-dev.refreshed", serde_json::json!({}), None);
            for directory in engine.locations.keys() {
                let at = aflyx_schema::types::LocationRef {
                    directory,
                    workspace_id: None,
                };
                for kind in ["integration.updated", "provider.updated", "model.updated"] {
                    engine
                        .app
                        .bus
                        .publish(kind, serde_json::json!({}), Some(at.clone()));
                }
            }
        }
    });
}

/// Start the hourly project archive sweep (`Project.sweepNode`): once at startup, then an hour after each run.
fn start_project_sweep(engine: &Arc<Engine>) {
    let engine = Arc::downgrade(engine);
    tokio::spawn(async move {
        loop {
            let Some(strong) = engine.upgrade() else {
                return;
            };
            let bus = strong.app.bus.clone();
            drop(strong);
            match tokio::task::spawn_blocking(move || aflyx_core::project::sweep(&bus)).await {
                Ok(Ok(())) => {}
                Ok(Err(e)) => tracing::error!(error = %e, "Project archive sweep failed"),
                Err(e) => tracing::error!(error = %e, "Project archive sweep failed"),
            }
            tokio::time::sleep(std::time::Duration::from_millis(
                aflyx_core::project::SWEEP_INTERVAL_MS as u64,
            ))
            .await;
        }
    });
}

/// Start the background V1 → V2 history import (`V1Migration.layer`, `server/src/routes.ts:188`). It runs on its
/// own thread, one transaction per session; nothing waits for it. Status: `GET /api/experimental/migration/v1`.
fn start_v1_import(engine: &Engine) {
    let importer = aflyx_core::v1_import::Importer::global();
    importer.start(engine.app.db.clone(), engine.app.global.data.clone());
}

/// Build the router without binding (tests / embedding).
pub fn router(
    app: Arc<App>,
    runner: Option<Arc<aflyx_core::runner::Engine>>,
    opts: &aflyx_server::ServerOptions,
) -> anyhow::Result<(axum::Router, aflyx_server::RouterHandle)> {
    let engine = engine(app, runner);
    plugins::install(&engine, opts);
    aflyx_server::router(engine as Arc<dyn aflyx_server::Backend>, opts)
}
pub mod workflows;
