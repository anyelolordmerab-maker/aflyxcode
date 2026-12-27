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
    Ok(Runtime { app, runner })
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
    aflyx_backend::start(
        runtime.app.clone(),
        Some(runtime.runner.clone()),
        options,
    )
    .await
}

/// Shut down process-owned plugin and model transports after the server has stopped accepting
/// requests. Callers remain responsible for stopping the RunningServer first.
pub async fn shutdown(runtime: &Runtime) {
    runtime.app.plugins.shutdown().await;
    runtime.app.model_transport.shutdown().await;
}


/// Result of an explicit, non-destructive migration from the old AflyxCode SQLite store.
/// This report intentionally lists only domains whose semantic mappings are implemented.
#[derive(Clone, Debug)]
pub struct LegacyDomainImportReport {
    pub archive: aflyx_storage::legacy_import::LegacyImportReport,
    pub tasks: aflyx_orchestration::legacy_import::LegacyTaskImportReport,
    pub workflows: aflyx_orchestration::legacy_import::LegacyWorkflowImportReport,
    pub memories: aflyx_orchestration::legacy_import::LegacyMemoryImportReport,
    pub events: aflyx_orchestration::legacy_import::LegacyEventImportReport,
}

/// Import the legacy SQLite database into this runtime's canonical vendor database.
///
/// This is deliberately explicit: runtime construction never imports or mutates legacy data.
/// The raw snapshot is archived first; semantic domain migrations then run transactionally and
/// idempotently per domain. The original source file is never changed or deleted. If a later
/// domain fails, rerunning this operation safely skips domains already committed.
pub fn import_legacy_domains(
    runtime: &Runtime,
    source: &std::path::Path,
) -> anyhow::Result<LegacyDomainImportReport> {
    let destination = &runtime.app.db;
    let archive = aflyx_storage::legacy_import::import_legacy_database(destination, source)?;
    let tasks = aflyx_orchestration::legacy_import::import_legacy_tasks(destination, source)?;
    let workflows =
        aflyx_orchestration::legacy_import::import_legacy_workflows(destination, source)?;
    let memories =
        aflyx_orchestration::legacy_import::import_legacy_memories(destination, source)?;
    let events = aflyx_orchestration::legacy_import::import_legacy_events(destination, source)?;
    Ok(LegacyDomainImportReport {
        archive,
        tasks,
        workflows,
        memories,
        events,
    })
}
