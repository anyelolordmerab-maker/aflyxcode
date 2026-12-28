//! The single composition root for AflyxCode's modular runtime.
//!
//! Entry points (CLI, service and compatibility launchers) must obtain their App, runner and
//! server engine from this crate. They must not open a second database or construct a parallel
//! agent/server state graph.

use std::sync::Arc;

use aflyx_core::app::App;
use aflyx_util::Global;

/// One process-wide application graph: one database, App, and session runner.
pub struct Runtime {
    pub app: Arc<App>,
    pub runner: Arc<aflyx_core::runner::Engine>,
    /// The one backend Engine for this process. All protocol adapters share this instance.
    backend: tokio::sync::OnceCell<Arc<aflyx_backend::Engine>>,
}

/// Open the channel database and construct the core runtime + session runner.
pub fn build(global: &Global) -> anyhow::Result<Runtime> {
    build_with_database(
        global,
        &global.database(aflyx_util::version::CHANNEL),
    )
}

/// Construct the same runtime using an explicitly selected database path. This is the migration
/// seam for legacy configuration: callers must validate and authorize the path before invoking it.
pub fn build_with_database(
    global: &Global,
    database_path: &std::path::Path,
) -> anyhow::Result<Runtime> {
    // The certificate store is read while the database opens; HTTP clients need it preloaded.
    aflyx_util::http::preload();
    let db = aflyx_storage::Database::open(database_path, &global.data)?;
    let app = App::new(global.clone(), db, aflyx_util::version::VERSION);
    let services = aflyx_core::services::default_services(&app);
    let runner = aflyx_core::runner::Engine::new(app.clone(), &services);
    Ok(Runtime {
        app,
        runner,
        backend: tokio::sync::OnceCell::new(),
    })
}

/// Construct the canonical backend engine for non-HTTP adapters such as MCP STDIO.
///
/// This uses the exact App and runner owned by Runtime. It does not open another database,
/// construct another runner, or start a second server.
pub async fn backend(runtime: &Runtime) -> Arc<aflyx_backend::Engine> {
    runtime
        .backend
        .get_or_init(|| async {
            let engine =
                aflyx_backend::build_engine(runtime.app.clone(), Some(runtime.runner.clone()));
            aflyx_backend::initialize(&engine, &aflyx_server::ServerOptions::default()).await;
            aflyx_backend::start_background_services(&engine);
            engine
        })
        .await
        .clone()
}

/// Start the canonical server over this runtime. All HTTP/API adapters must be mounted by the
/// server/backend composition; callers must not create another App, database, or runner.
pub async fn serve(
    runtime: &Runtime,
    options: aflyx_server::ServerOptions,
) -> anyhow::Result<(
    aflyx_server::RunningServer,
    Arc<aflyx_backend::Engine>,
)> {
    let engine = backend(runtime).await;
    let server = aflyx_backend::serve_engine(engine.clone(), options).await?;
    Ok((server, engine))
}

/// Shut down process-owned plugin and model transports after the server has stopped accepting
/// requests. Callers remain responsible for stopping the RunningServer first.
pub async fn shutdown(runtime: &Runtime) {
    runtime.app.plugins.shutdown().await;
    runtime.app.model_transport.shutdown().await;
}

/// Auditable result of the explicit legacy database migration. The archive is preserved even
/// when a domain importer rejects malformed or unsupported rows.
#[derive(Debug)]
pub struct LegacyMigrationReport {
    pub archive: aflyx_storage::legacy_import::LegacyImportReport,
    pub tasks: aflyx_storage::legacy_import::LegacyTaskImportReport,
    pub workflows: aflyx_orchestration::legacy_import::LegacyWorkflowImportReport,
    pub memories: aflyx_orchestration::legacy_import::LegacyMemoryImportReport,
    pub events: aflyx_orchestration::legacy_import::LegacyEventImportReport,
    pub session_environments:
        aflyx_orchestration::legacy_import::LegacySessionEnvironmentImportReport,
}

/// Explicitly archive a legacy SQLite database, then migrate every currently supported semantic
/// domain into the vendor database. This is never called implicitly during runtime startup.
/// Re-running is safe: each domain importer is idempotent and existing vendor values win.
pub fn import_legacy_data(
    runtime: &Runtime,
    source: &std::path::Path,
) -> anyhow::Result<LegacyMigrationReport> {
    let destination = &runtime.app.db;
    let archive = aflyx_storage::legacy_import::import_legacy_database(destination, source)?;
    let tasks = aflyx_storage::legacy_import::import_legacy_tasks(destination, source)?;
    let workflows =
        aflyx_orchestration::legacy_import::import_legacy_workflows(destination, source)?;
    let memories =
        aflyx_orchestration::legacy_import::import_legacy_memories(destination, source)?;
    let events = aflyx_orchestration::legacy_import::import_legacy_events(destination, source)?;
    let session_environments =
        aflyx_orchestration::legacy_import::import_legacy_session_environments(destination, source)?;
    Ok(LegacyMigrationReport {
        archive,
        tasks,
        workflows,
        memories,
        events,
        session_environments,
    })
}
