//! Workflows durables sobre SQLite del vendor: especificación validada, aprobación,
//! programación y registro de ejecuciones.

use aflyx_storage::Database;
use anyhow::Result;
use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::error::{self};
use crate::spec::{Trigger, WorkflowSpec};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Workflow {
    pub id: String,
    pub spec: String,
    pub approved: bool,
    pub enabled: bool,
    pub next_run_at: i64,
    pub trigger_state: Option<String>,
    pub time_created: i64,
    pub time_updated: i64,
    pub directory: String,
    #[serde(default)]
    pub revision: i64,
    #[serde(default)]
    pub graph_json: String,
    #[serde(default)]
    pub approved_revision: i64,
    #[serde(default)]
    pub secret_refs: String,
}

/// Workflow due for execution whose schedule has already been advanced atomically.
#[derive(Debug, Clone)]
pub struct ClaimedWorkflow {
    pub workflow: Workflow,
    pub spec: WorkflowSpec,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WorkflowRun {
    pub id: String,
    pub workflow_id: String,
    pub started_at: i64,
    pub finished_at: Option<i64>,
    pub success: Option<bool>,
    pub result_json: Option<String>,
    pub error: Option<String>,
}

const WORKFLOW_COLS: &str = "id, spec, approved, enabled, next_run_at, trigger_state, \
    time_created, time_updated, directory, revision, graph_json, approved_revision, secret_refs";
const RUN_COLS: &str = "id, workflow_id, started_at, finished_at, success, result_json, error";

fn now() -> i64 {
    aflyx_schema::id::now_ms() as i64
}

fn workflow_from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<Workflow> {
    Ok(Workflow {
        id: row.get(0)?,
        spec: row.get(1)?,
        approved: row.get::<_, i64>(2)? != 0,
        enabled: row.get::<_, i64>(3)? != 0,
        next_run_at: row.get(4)?,
        trigger_state: row.get(5)?,
        time_created: row.get(6)?,
        time_updated: row.get(7)?,
        directory: row.get(8)?,
        revision: row.get(9)?,
        graph_json: row.get(10)?,
        approved_revision: row.get(11)?,
        secret_refs: row.get(12)?,
    })
}

fn run_from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<WorkflowRun> {
    Ok(WorkflowRun {
        id: row.get(0)?,
        workflow_id: row.get(1)?,
        started_at: row.get(2)?,
        finished_at: row.get(3)?,
        success: row.get::<_, Option<i64>>(4)?.map(|v| v != 0),
        result_json: row.get(5)?,
        error: row.get(6)?,
    })
}

fn invalid_spec(source: &str) -> Result<WorkflowSpec> {
    WorkflowSpec::parse(source).map_err(|e| error::invalid(e))
}

fn scheduled_at(spec: &WorkflowSpec, enabled: bool, approved: bool, now_ms: i64) -> Result<i64> {
    if !enabled || !approved {
        return Ok(0);
    }
    spec.next_run_at(now_ms)
        .map(|next| next.unwrap_or(0))
        .map_err(error::invalid)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LegacyWorkflowImportReport {
    pub source: String,
    pub workflows_imported: u64,
    pub runs_imported: u64,
    pub already_imported: bool,
}

/// Import legacy local workflows and run history into the vendor-owned tables. Specs must pass
/// the vendor WorkflowSpec validator before any rows are committed. IDs and approval state are
/// preserved; legacy second-based timestamps are converted to milliseconds.
pub fn import_legacy_workflows(
    db: &Database,
    source: &std::path::Path,
) -> Result<LegacyWorkflowImportReport> {
    anyhow::ensure!(
        source.is_file(),
        "legacy database does not exist: {}",
        source.display()
    );
    anyhow::ensure!(
        db.path.as_path() != std::path::Path::new(":memory:"),
        "legacy workflow import requires a persistent destination database"
    );
    let source = source.canonicalize()?;
    if db.path.exists() {
        let target = db.path.canonicalize()?;
        anyhow::ensure!(
            source != target,
            "source and destination databases must differ"
        );
    }
    let source_key = source.to_string_lossy().into_owned();
    db.with(|connection| {
        connection.execute(
            "ATTACH DATABASE ?1 AS aflyx_legacy_source",
            params![source_key],
        )?;
        Ok(())
    })?;

    let imported = db.immediate(|connection| {
        connection.execute_batch(
            "CREATE TABLE IF NOT EXISTS aflyx_legacy_domain_imports (
                source_path TEXT NOT NULL,
                domain TEXT NOT NULL,
                imported_at_ms INTEGER NOT NULL,
                primary_count INTEGER NOT NULL,
                relation_count INTEGER NOT NULL,
                PRIMARY KEY(source_path, domain)
            )",
        )?;
        let previous = connection
            .query_row(
                "SELECT primary_count, relation_count
                 FROM aflyx_legacy_domain_imports
                 WHERE source_path = ?1 AND domain = 'workflows'",
                params![source_key],
                |row| Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?)),
            )
            .optional()?;
        if let Some((workflows, runs)) = previous {
            return Ok(LegacyWorkflowImportReport {
                source: source_key.clone(),
                workflows_imported: workflows.max(0) as u64,
                runs_imported: runs.max(0) as u64,
                already_imported: true,
            });
        }

        let has_workflows: bool = connection.query_row(
            "SELECT EXISTS(
                SELECT 1 FROM aflyx_legacy_source.sqlite_master
                WHERE type = 'table' AND name = 'local_workflows'
            )",
            [],
            |row| row.get(0),
        )?;
        if !has_workflows {
            connection.execute(
                "INSERT INTO aflyx_legacy_domain_imports
                 (source_path, domain, imported_at_ms, primary_count, relation_count)
                 VALUES (?1, 'workflows', ?2, 0, 0)",
                params![source_key, aflyx_storage::db::now_ms()],
            )?;
            return Ok(LegacyWorkflowImportReport {
                source: source_key.clone(),
                workflows_imported: 0,
                runs_imported: 0,
                already_imported: false,
            });
        }

        let legacy_workflows = {
            let mut statement = connection.prepare(
                "SELECT id, spec, approved, enabled, next_run_at, trigger_state, created_at, updated_at
                 FROM aflyx_legacy_source.local_workflows ORDER BY id",
            )?;
            let rows = statement.query_map([], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, i64>(2)?,
                    row.get::<_, i64>(3)?,
                    row.get::<_, i64>(4)?,
                    row.get::<_, Option<String>>(5)?,
                    row.get::<_, i64>(6)?,
                    row.get::<_, i64>(7)?,
                ))
            })?;
            rows.collect::<rusqlite::Result<Vec<_>>>()?
        };

        for (id, spec, approved, enabled, next_run_at, trigger_state, created_at, updated_at)
            in &legacy_workflows
        {
            let parsed = WorkflowSpec::parse(spec).map_err(|error| {
                anyhow::anyhow!("legacy workflow {id} cannot be migrated by vendor validator: {error}")
            })?;
            let graph_json = graph_json_for(&parsed);
            let secret_refs = secret_refs_for(&parsed);
            let created_ms = created_at.saturating_mul(1000);
            let updated_ms = updated_at.saturating_mul(1000);
            connection.execute(
                "INSERT INTO aflyx_local_workflow
                 (id, spec, approved, enabled, next_run_at, trigger_state, time_created,
                  time_updated, directory, revision, graph_json, approved_revision, secret_refs)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, '', 1, ?9, ?10, ?11)",
                params![
                    id,
                    spec,
                    approved,
                    enabled,
                    next_run_at.saturating_mul(1000),
                    trigger_state,
                    created_ms,
                    updated_ms,
                    graph_json,
                    if *approved != 0 { 1 } else { 0 },
                    secret_refs
                ],
            )?;
            crate::runs::insert_version_tx(
                connection,
                id,
                1,
                spec,
                &secret_refs,
                &graph_json,
                created_ms,
            )?;
        }

        let has_runs: bool = connection.query_row(
            "SELECT EXISTS(
                SELECT 1 FROM aflyx_legacy_source.sqlite_master
                WHERE type = 'table' AND name = 'local_workflow_runs'
            )",
            [],
            |row| row.get(0),
        )?;
        if has_runs {
            connection.execute_batch(
                "INSERT INTO aflyx_local_workflow_run
                 (id, workflow_id, started_at, finished_at, success, result_json, error)
                 SELECT id, workflow_id, started_at * 1000,
                        CASE WHEN finished_at IS NULL THEN NULL ELSE finished_at * 1000 END,
                        success, result_json, error
                 FROM aflyx_legacy_source.local_workflow_runs",
            )?;
        }

        let runs: i64 = if has_runs {
            connection.query_row(
                "SELECT COUNT(*) FROM aflyx_legacy_source.local_workflow_runs",
                [],
                |row| row.get(0),
            )?
        } else {
            0
        };
        connection.execute(
            "INSERT INTO aflyx_legacy_domain_imports
             (source_path, domain, imported_at_ms, primary_count, relation_count)
             VALUES (?1, 'workflows', ?2, ?3, ?4)",
            params![
                source_key,
                aflyx_storage::db::now_ms(),
                legacy_workflows.len() as i64,
                runs
            ],
        )?;

        Ok(LegacyWorkflowImportReport {
            source: source_key.clone(),
            workflows_imported: legacy_workflows.len() as u64,
            runs_imported: runs.max(0) as u64,
            already_imported: false,
        })
    });

    let detached = db.with(|connection| {
        connection.execute_batch("DETACH DATABASE aflyx_legacy_source")?;
        Ok(())
    });

    match (imported, detached) {
        (Ok(report), Ok(())) => Ok(report),
        (Err(error), _) => Err(error),
        (Ok(_), Err(error)) => Err(error.into()),
    }
}

/// Atomically import a validated bundle. Imported workflows remain disabled and unapproved,
/// matching the legacy product's mandatory human-approval gate.
pub fn import_workflow_specs(db: &Database, items: &[(String, String)]) -> Result<Vec<String>> {
    anyhow::ensure!(items.len() <= 500, "workflow bundle exceeds 500 entries");
    let mut prepared = Vec::with_capacity(items.len());
    for (spec, directory) in items {
        let parsed = invalid_spec(spec)?;
        anyhow::ensure!(
            directory.is_empty() || std::path::Path::new(directory).is_dir(),
            "workflow directory does not exist: {directory}"
        );
        prepared.push((
            spec.clone(),
            directory.clone(),
            graph_json_for(&parsed),
            secret_refs_for(&parsed),
        ));
    }
    let ids = prepared
        .iter()
        .map(|_| aflyx_schema::id::ascending("wf"))
        .collect::<Vec<_>>();
    db.immediate(|connection| {
        let mut inserted = Vec::with_capacity(prepared.len());
        for ((spec, directory, graph_json, secret_refs), id) in prepared.iter().zip(&ids) {
            let ts = now();
            connection.execute(
                "INSERT INTO aflyx_local_workflow
                 (id, spec, approved, enabled, next_run_at, trigger_state, time_created,
                  time_updated, directory, revision, graph_json, approved_revision, secret_refs)
                 VALUES (?1, ?2, 0, 0, 0, NULL, ?3, ?3, ?4, 1, ?5, 0, ?6)",
                params![id, spec, ts, directory, graph_json, secret_refs],
            )?;
            crate::runs::insert_version_tx(connection, id, 1, spec, secret_refs, graph_json, ts)?;
            inserted.push(id.clone());
        }
        Ok(inserted)
    })
}

pub fn list_workflows(db: &Database) -> Result<Vec<Workflow>> {
    db.with(|c| {
        let mut stmt = c.prepare(&format!(
            "SELECT {WORKFLOW_COLS} FROM aflyx_local_workflow ORDER BY time_created DESC, id DESC"
        ))?;
        let rows = stmt.query_map([], workflow_from_row)?;
        rows.collect::<rusqlite::Result<Vec<_>>>()
    })
    .map_err(Into::into)
}

pub fn get_workflow(db: &Database, id: &str) -> Result<Option<Workflow>> {
    db.with(|c| {
        c.query_row(
            &format!("SELECT {WORKFLOW_COLS} FROM aflyx_local_workflow WHERE id = ?1"),
            params![id],
            workflow_from_row,
        )
        .optional()
    })
    .map_err(Into::into)
}

pub fn spec_hash(spec: &str) -> String {
    use sha2::{Digest, Sha256};
    hex::encode(Sha256::digest(spec.as_bytes()))
}

fn graph_json_for(spec: &WorkflowSpec) -> String {
    spec.graph
        .as_ref()
        .and_then(|graph| serde_json::to_string(graph).ok())
        .unwrap_or_default()
}

fn secret_refs_for(spec: &WorkflowSpec) -> String {
    serde_json::to_string(&spec.secrets).unwrap_or_else(|_| "[]".to_string())
}

pub fn create_workflow(
    db: &Database,
    spec: &str,
    enabled: bool,
    directory: &str,
) -> Result<Workflow> {
    let parsed = invalid_spec(spec)?;
    let id = aflyx_schema::id::ascending("wf");
    let ts = now();
    let graph_json = graph_json_for(&parsed);
    let secret_refs = secret_refs_for(&parsed);
    let workflow = Workflow {
        id: id.clone(),
        spec: spec.to_string(),
        approved: false,
        enabled,
        next_run_at: 0,
        trigger_state: None,
        time_created: ts,
        time_updated: ts,
        directory: directory.to_string(),
        revision: 1,
        graph_json: graph_json.clone(),
        approved_revision: 0,
        secret_refs: secret_refs.clone(),
    };
    db.immediate(|c| {
        c.execute(
            "INSERT INTO aflyx_local_workflow \
             (id, spec, approved, enabled, next_run_at, trigger_state, time_created, time_updated, directory, revision, graph_json, approved_revision, secret_refs) \
             VALUES (?1, ?2, 0, ?3, 0, NULL, ?4, ?4, ?5, 1, ?6, 0, ?7)",
            params![
                workflow.id,
                workflow.spec,
                enabled as i64,
                ts,
                directory,
                graph_json,
                secret_refs
            ],
        )?;
        crate::runs::insert_version_tx(c, &id, 1, spec, &secret_refs, &graph_json, ts)?;
        Ok(())
    })?;
    Ok(workflow)
}

/// Atomically inserts a batch of already-reviewed workflow specs as disabled and unapproved.
pub fn create_workflows_unapproved(
    db: &Database,
    items: &[(String, String)],
) -> Result<Vec<Workflow>> {
    let mut workflows = Vec::with_capacity(items.len());
    for (spec, directory) in items {
        let parsed = invalid_spec(spec)?;
        let id = aflyx_schema::id::ascending("wf");
        let ts = now();
        let graph_json = graph_json_for(&parsed);
        let secret_refs = secret_refs_for(&parsed);
        workflows.push(Workflow {
            id,
            spec: spec.clone(),
            approved: false,
            enabled: false,
            next_run_at: 0,
            trigger_state: None,
            time_created: ts,
            time_updated: ts,
            directory: directory.clone(),
            revision: 1,
            graph_json,
            approved_revision: 0,
            secret_refs,
        });
    }

    db.immediate(|connection| {
        for workflow in &workflows {
            connection.execute(
                "INSERT INTO aflyx_local_workflow \
                 (id, spec, approved, enabled, next_run_at, trigger_state, time_created, time_updated, directory, revision, graph_json, approved_revision, secret_refs) \
                 VALUES (?1, ?2, 0, 0, 0, NULL, ?3, ?3, ?4, 1, ?5, 0, ?6)",
                params![
                    workflow.id,
                    workflow.spec,
                    workflow.time_created,
                    workflow.directory,
                    workflow.graph_json,
                    workflow.secret_refs
                ],
            )?;
            crate::runs::insert_version_tx(
                connection,
                &workflow.id,
                1,
                &workflow.spec,
                &workflow.secret_refs,
                &workflow.graph_json,
                workflow.time_created,
            )?;
        }
        Ok(())
    })?;
    Ok(workflows)
}

/// Guarda un grafo DAG editado desde el canvas, conservando el resto de la spec.
/// Incrementa la revisión y deja el workflow pendiente de aprobación.
pub fn update_workflow_graph(db: &Database, id: &str, graph: Value) -> Result<Option<Workflow>> {
    let Some(workflow) = get_workflow(db, id)? else {
        return Ok(None);
    };
    let mut spec = crate::spec::WorkflowSpec::parse(&workflow.spec).map_err(error::invalid)?;
    let parsed: crate::graph::WorkflowGraph = serde_json::from_value(graph)
        .map_err(|e| error::invalid(format!("invalid workflow graph: {e}")))?;
    parsed
        .validate()
        .map_err(|e| error::invalid(format!("workflow graph: {e}")))?;
    spec.graph = Some(parsed);
    let yaml = serde_yaml::to_string(&spec)
        .map_err(|e| error::invalid(format!("cannot serialize workflow spec: {e}")))?;
    if !update_workflow_spec(db, id, &yaml)? {
        return Ok(None);
    }
    get_workflow(db, id)
}

pub fn update_workflow_spec(db: &Database, id: &str, spec: &str) -> Result<bool> {
    let parsed = invalid_spec(spec)?;
    let ts = now();
    let graph_json = graph_json_for(&parsed);
    let secret_refs = secret_refs_for(&parsed);
    db.immediate(|c| {
        let current: Option<i64> = c
            .query_row(
                "SELECT revision FROM aflyx_local_workflow WHERE id = ?1",
                params![id],
                |r| r.get(0),
            )
            .optional()?;
        let Some(revision) = current else {
            return Ok(false);
        };
        let next_revision = revision.saturating_add(1).max(1);
        // Cambiar la especificación invalida la aprobación anterior y la programación.
        let changed = c.execute(
            "UPDATE aflyx_local_workflow \
             SET spec = ?2, approved = 0, approved_revision = 0, next_run_at = 0, trigger_state = NULL, \
                 revision = ?3, graph_json = ?4, secret_refs = ?5, time_updated = ?6 \
             WHERE id = ?1",
            params![id, spec, next_revision, graph_json, secret_refs, ts],
        )?;
        if changed > 0 {
            crate::runs::insert_version_tx(
                c,
                id,
                next_revision,
                spec,
                &secret_refs,
                &graph_json,
                ts,
            )?;
        }
        Ok(changed > 0)
    })
}

/// Restaura una versión histórica creando una revisión nueva (nunca reescribe historia).
pub fn restore_workflow_version(
    db: &Database,
    workflow_id: &str,
    revision: i64,
) -> Result<Option<Workflow>> {
    let ts = now();
    db.immediate(|c| {
        let target: Option<(String, String, String)> = c
            .query_row(
                "SELECT spec, graph_json, secret_refs FROM aflyx_workflow_version \
                 WHERE workflow_id = ?1 AND revision = ?2",
                params![workflow_id, revision],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?;
        let Some((spec, graph_json, secret_refs)) = target else {
            return Ok(None);
        };
        invalid_spec(&spec)?;
        let current: Option<i64> = c
            .query_row(
                "SELECT revision FROM aflyx_local_workflow WHERE id = ?1",
                params![workflow_id],
                |r| r.get(0),
            )
            .optional()?;
        let Some(current) = current else {
            return Ok(None);
        };
        let next_revision = current.saturating_add(1).max(1);
        c.execute(
            "UPDATE aflyx_local_workflow \
             SET spec = ?2, approved = 0, approved_revision = 0, next_run_at = 0, trigger_state = NULL, \
                 revision = ?3, graph_json = ?4, secret_refs = ?5, time_updated = ?6 \
             WHERE id = ?1",
            params![
                workflow_id,
                spec,
                next_revision,
                graph_json,
                secret_refs,
                ts
            ],
        )?;
        crate::runs::insert_version_tx(
            c,
            workflow_id,
            next_revision,
            &spec,
            &secret_refs,
            &graph_json,
            ts,
        )?;
        Ok(c.query_row(
            &format!("SELECT {WORKFLOW_COLS} FROM aflyx_local_workflow WHERE id = ?1"),
            params![workflow_id],
            workflow_from_row,
        )
        .optional()?)
    })
    .map_err(Into::into)
}

pub fn approve_workflow(db: &Database, id: &str, approved: bool) -> Result<bool> {
    let ts = now();
    db.immediate(|c| {
        let row: Option<(String, i64, i64)> = c
            .query_row(
                "SELECT spec, enabled, revision FROM aflyx_local_workflow WHERE id = ?1",
                params![id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?;
        let Some((source, enabled, revision)) = row else {
            return Ok(false);
        };
        let spec = invalid_spec(&source)?;
        let next_run_at = scheduled_at(&spec, enabled != 0, approved, ts)?;
        let approved_revision = if approved { revision } else { 0 };
        let changed = c.execute(
            "UPDATE aflyx_local_workflow \
             SET approved = ?2, approved_revision = ?5, next_run_at = ?3, trigger_state = NULL, time_updated = ?4 \
             WHERE id = ?1",
            params![id, approved as i64, next_run_at, ts, approved_revision],
        )?;
        Ok(changed > 0)
    })
}

/// Legacy approval semantics: approving a workflow also enables it. Both changes and the
/// resulting schedule are committed atomically in the vendor workflow row.
pub fn approve_and_enable_workflow(db: &Database, id: &str) -> Result<bool> {
    let ts = now();
    db.immediate(|c| {
        let row: Option<(String, i64)> = c
            .query_row(
                "SELECT spec, revision FROM aflyx_local_workflow WHERE id = ?1",
                params![id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        let Some((source, revision)) = row else {
            return Ok(false);
        };
        let spec = invalid_spec(&source)?;
        let next_run_at = scheduled_at(&spec, true, true, ts)?;
        let changed = c.execute(
            "UPDATE aflyx_local_workflow
             SET approved = 1, enabled = 1, approved_revision = ?2,
                 next_run_at = ?3, trigger_state = NULL, time_updated = ?4
             WHERE id = ?1",
            params![id, revision, next_run_at, ts],
        )?;
        Ok(changed > 0)
    })
}

pub fn set_workflow_enabled(db: &Database, id: &str, enabled: bool) -> Result<bool> {
    let ts = now();
    db.immediate(|c| {
        let row: Option<(String, i64)> = c
            .query_row(
                "SELECT spec, approved FROM aflyx_local_workflow WHERE id = ?1",
                params![id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        let Some((source, approved)) = row else {
            return Ok(false);
        };
        let spec = invalid_spec(&source)?;
        let next_run_at = scheduled_at(&spec, enabled, approved != 0, ts)?;
        let changed = c.execute(
            "UPDATE aflyx_local_workflow \
             SET enabled = ?2, next_run_at = ?3, trigger_state = NULL, time_updated = ?4 \
             WHERE id = ?1",
            params![id, enabled as i64, next_run_at, ts],
        )?;
        Ok(changed > 0)
    })
}

pub fn delete_workflow(db: &Database, id: &str) -> Result<bool> {
    let changed = db.with(|c| {
        c.execute(
            "DELETE FROM aflyx_local_workflow WHERE id = ?1",
            params![id],
        )
    })?;
    Ok(changed > 0)
}

/// Fingerprint SHA-256 en streaming (sin tope de tamaño) con caché por metadatos.
/// `previous` es el `trigger_state` JSON guardado: si tamaño/mtime/ruta no cambiaron,
/// se reutiliza el hash sin releer el fichero (caché path+mtime+size).
fn file_fingerprint(
    workspace: &str,
    relative: &std::path::Path,
    previous: Option<&str>,
) -> std::result::Result<String, String> {
    use sha2::{Digest, Sha256};
    use std::io::Read;
    if workspace.trim().is_empty() {
        return Err("workflow has no workspace directory".to_string());
    }
    let root = aflyx_sandbox::confinement::canonical_workspace(std::path::Path::new(workspace))
        .map_err(|error| error.to_string())?;
    let path = aflyx_sandbox::confinement::resolve_from_canonical(&root, relative)
        .map_err(|error| error.to_string())?;
    let metadata = match std::fs::metadata(&path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Ok("missing".to_string());
        }
        Err(error) => return Ok(format!("error:{:?}", error.kind())),
    };
    if !metadata.is_file() {
        return Ok("other".to_string());
    }
    let size = metadata.len();
    let mtime_ms = metadata
        .modified()
        .ok()
        .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0);
    let cached = previous
        .and_then(|state| serde_json::from_str::<serde_json::Value>(state).ok())
        .and_then(|state| {
            let same_path = state.get("path").and_then(serde_json::Value::as_str)
                == Some(relative.to_string_lossy().as_ref());
            let same_meta = state.get("size").and_then(serde_json::Value::as_u64) == Some(size)
                && state.get("mtime_ms").and_then(serde_json::Value::as_u64) == Some(mtime_ms);
            if same_path && same_meta {
                state
                    .get("fingerprint")
                    .and_then(serde_json::Value::as_str)
                    .map(str::to_string)
            } else {
                None
            }
        });
    if let Some(fingerprint) = cached {
        return Ok(fingerprint);
    }
    let mut file = std::fs::File::open(&path).map_err(|error| error.to_string())?;
    let mut hasher = Sha256::new();
    let mut buffer = [0u8; 32 * 1024];
    let mut total: u64 = 0;
    loop {
        let read = file.read(&mut buffer).map_err(|error| error.to_string())?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
        total = total.saturating_add(read as u64);
    }
    Ok(format!(
        "file:sha256:{}:{total}",
        hex::encode(hasher.finalize())
    ))
}

fn file_state_json(
    relative: &std::path::Path,
    path: &std::path::Path,
    fingerprint: &str,
) -> String {
    let metadata = std::fs::metadata(path).ok();
    let size = metadata.as_ref().map(|m| m.len()).unwrap_or(0);
    let mtime_ms = metadata
        .as_ref()
        .and_then(|m| m.modified().ok())
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);
    serde_json::json!({
        "fingerprint": fingerprint,
        "path": relative.to_string_lossy(),
        "size": size,
        "mtime_ms": mtime_ms,
    })
    .to_string()
}

/// Fingerprint de un trigger con estado persistido (Git o drop_folder).
fn trigger_fingerprint(
    workflow: &Workflow,
    trigger: &Trigger,
    previous: Option<&str>,
) -> std::result::Result<String, String> {
    match trigger {
        Trigger::FileChanged { path, .. } => file_fingerprint(&workflow.directory, path, previous),
        Trigger::Git { branch, paths, .. } => {
            git_fingerprint(&workflow.directory, branch.as_deref(), paths)
        }
        Trigger::DropFolder { path, .. } => drop_folder_fingerprint(&workflow.directory, path),
        _ => Err("trigger has no fingerprint".into()),
    }
}

fn git_fingerprint(
    workspace: &str,
    branch: Option<&str>,
    paths: &[std::path::PathBuf],
) -> std::result::Result<String, String> {
    use sha2::{Digest, Sha256};
    if workspace.trim().is_empty() {
        return Err("workflow has no workspace directory".into());
    }
    let root = aflyx_sandbox::confinement::canonical_workspace(std::path::Path::new(workspace))
        .map_err(|error| error.to_string())?;
    let git =
        aflyx_sandbox::confinement::resolve_from_canonical(&root, std::path::Path::new(".git"))
            .map_err(|error| error.to_string())?;
    let head = match std::fs::read_to_string(git.join("HEAD")) {
        Ok(head) => head.trim().to_string(),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Ok("no-git".to_string());
        }
        Err(error) => return Err(format!("git HEAD: {error}")),
    };
    let current_branch = head.strip_prefix("ref: refs/heads/").map(str::to_string);
    if let Some(expected) = branch {
        if current_branch.as_deref() != Some(expected) {
            return Ok("branch-mismatch".to_string());
        }
    }
    let mut hasher = Sha256::new();
    hasher.update(head.as_bytes());
    if let Some(reference) = head.strip_prefix("ref: ") {
        let ref_path = git.join(reference.trim());
        match std::fs::read_to_string(&ref_path) {
            Ok(value) => hasher.update(value.trim().as_bytes()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                if let Ok(packed) = std::fs::read_to_string(git.join("packed-refs")) {
                    for line in packed.lines() {
                        if line.ends_with(reference.trim()) {
                            hasher.update(line.as_bytes());
                            break;
                        }
                    }
                }
            }
            Err(error) => return Err(format!("git ref: {error}")),
        }
    }
    for relative in paths {
        let path = aflyx_sandbox::confinement::resolve_from_canonical(&root, relative)
            .map_err(|error| error.to_string())?;
        let mut file = match std::fs::File::open(&path) {
            Ok(file) => file,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                hasher.update(b"missing:");
                continue;
            }
            Err(error) => return Err(format!("git trigger path: {error}")),
        };
        use std::io::Read;
        let mut buffer = [0u8; 16 * 1024];
        loop {
            let read = file.read(&mut buffer).map_err(|error| error.to_string())?;
            if read == 0 {
                break;
            }
            hasher.update(&buffer[..read]);
        }
    }
    Ok(format!("git:{}", hex::encode(hasher.finalize())))
}

fn drop_folder_fingerprint(
    workspace: &str,
    relative: &std::path::Path,
) -> std::result::Result<String, String> {
    use sha2::{Digest, Sha256};
    if workspace.trim().is_empty() {
        return Err("workflow has no workspace directory".into());
    }
    let root = aflyx_sandbox::confinement::canonical_workspace(std::path::Path::new(workspace))
        .map_err(|error| error.to_string())?;
    let path = aflyx_sandbox::confinement::resolve_from_canonical(&root, relative)
        .map_err(|error| error.to_string())?;
    let mut entries = Vec::new();
    match std::fs::read_dir(&path) {
        Ok(read_dir) => {
            for entry in read_dir.flatten() {
                let metadata = match entry.metadata() {
                    Ok(metadata) if metadata.is_file() => metadata,
                    _ => continue,
                };
                let modified = metadata
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                    .map(|d| d.as_millis() as u64)
                    .unwrap_or(0);
                entries.push(format!(
                    "{}:{}:{}",
                    entry.file_name().to_string_lossy(),
                    metadata.len(),
                    modified
                ));
            }
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Ok("missing".to_string());
        }
        Err(error) => return Err(format!("drop_folder: {error}")),
    }
    entries.sort();
    let mut hasher = Sha256::new();
    for entry in &entries {
        hasher.update(entry.as_bytes());
        hasher.update(b"\n");
    }
    Ok(format!("drop:{}", hex::encode(hasher.finalize())))
}

fn stored_fingerprint(state: Option<&str>) -> Option<String> {
    let value: serde_json::Value = serde_json::from_str(state?).ok()?;
    value
        .get("fingerprint")
        .and_then(serde_json::Value::as_str)
        .map(str::to_string)
}

/// Re-arm `startup` workflows for a new server process. A startup workflow runs once
/// per process; after claiming it `next_run_at` returns to 0 so it does not loop.
pub fn arm_startup_triggers(db: &Database, now_ms: i64) -> Result<usize> {
    let rows = list_workflows(db)?;
    let mut armed = 0usize;
    for workflow in rows {
        if !workflow.enabled || !workflow.approved {
            continue;
        }
        let Ok(spec) = WorkflowSpec::parse(&workflow.spec) else {
            continue;
        };
        if !matches!(spec.trigger, Trigger::Startup) {
            continue;
        }
        let changed = db.with(|c| {
            c.execute(
                "UPDATE aflyx_local_workflow \
                 SET next_run_at = ?2, trigger_state = NULL, time_updated = ?2 \
                 WHERE id = ?1 AND approved = 1 AND enabled = 1",
                params![workflow.id, now_ms],
            )
        })?;
        armed += changed;
    }
    Ok(armed)
}

/// Atomically claim due workflows and advance their schedule before returning them.
/// Supports every trigger kind: interval, cron, startup (one-shot per process) and
/// file_changed (content fingerprint polling with an initial baseline poll).
pub fn claim_due_workflows(db: &Database, now_ms: i64) -> Result<Vec<ClaimedWorkflow>> {
    db.immediate(|c| {
        let mut stmt = c.prepare(&format!(
            "SELECT {WORKFLOW_COLS} FROM aflyx_local_workflow \
             WHERE approved = 1 AND enabled = 1 AND next_run_at > 0 AND next_run_at <= ?1 \
             ORDER BY next_run_at ASC, id ASC LIMIT 64"
        ))?;
        let candidates = stmt
            .query_map(params![now_ms], workflow_from_row)?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        drop(stmt);
        let mut claimed = Vec::new();
        for workflow in candidates {
            let old_next = workflow.next_run_at;
            let spec = match WorkflowSpec::parse(&workflow.spec) {
                Ok(spec) => spec,
                Err(_) => {
                    // A corrupt row must never keep firing; park it for explicit repair.
                    c.execute(
                        "UPDATE aflyx_local_workflow \
                         SET next_run_at = 0, trigger_state = ?3, time_updated = ?4 \
                         WHERE id = ?1 AND next_run_at = ?2",
                        params![
                            workflow.id,
                            old_next,
                            "{\"error\":\"invalid workflow spec\"}",
                            now_ms
                        ],
                    )?;
                    continue;
                }
            };
            match &spec.trigger {
                Trigger::Manual => {
                    c.execute(
                        "UPDATE aflyx_local_workflow SET next_run_at = 0, time_updated = ?3 \
                         WHERE id = ?1 AND next_run_at = ?2",
                        params![workflow.id, old_next, now_ms],
                    )?;
                }
                Trigger::Startup => {
                    let changed = c.execute(
                        "UPDATE aflyx_local_workflow \
                         SET next_run_at = 0, trigger_state = NULL, time_updated = ?3 \
                         WHERE id = ?1 AND next_run_at = ?2",
                        params![workflow.id, old_next, now_ms],
                    )?;
                    if changed > 0 {
                        claimed.push(ClaimedWorkflow { workflow, spec });
                    }
                }
                Trigger::Interval { .. } | Trigger::Cron { .. } => {
                    let next = match spec.next_run_at(now_ms) {
                        Ok(Some(next)) => next,
                        Ok(None) => 0,
                        Err(_) => 0,
                    };
                    let changed = c.execute(
                        "UPDATE aflyx_local_workflow \
                         SET next_run_at = ?3, time_updated = ?4 \
                         WHERE id = ?1 AND next_run_at = ?2",
                        params![workflow.id, old_next, next, now_ms],
                    )?;
                    if changed > 0 {
                        claimed.push(ClaimedWorkflow { workflow, spec });
                    }
                }
                Trigger::FileChanged { .. } | Trigger::Git { .. } | Trigger::DropFolder { .. } => {
                    let poll_seconds = match &spec.trigger {
                        Trigger::FileChanged { poll_seconds, .. }
                        | Trigger::Git { poll_seconds, .. }
                        | Trigger::DropFolder { poll_seconds, .. } => *poll_seconds,
                        _ => 60,
                    };
                    let poll_ms = i64::try_from(poll_seconds)
                        .unwrap_or(60)
                        .saturating_mul(1000)
                        .max(1000);
                    match trigger_fingerprint(
                        &workflow,
                        &spec.trigger,
                        workflow.trigger_state.as_deref(),
                    ) {
                        Ok(fingerprint) => {
                            let previous = stored_fingerprint(workflow.trigger_state.as_deref());
                            let should_run = previous.as_deref().is_some_and(|previous| {
                                previous != fingerprint
                                    && !(previous == "missing" && fingerprint == "other")
                            });
                            let state = match &spec.trigger {
                                Trigger::FileChanged { path, .. } => {
                                    state_json_for_file(&workflow.directory, path, &fingerprint)
                                }
                                _ => serde_json::json!({ "fingerprint": fingerprint }).to_string(),
                            };
                            let next = now_ms.saturating_add(poll_ms);
                            let changed = c.execute(
                                "UPDATE aflyx_local_workflow \
                                 SET next_run_at = ?3, trigger_state = ?4, time_updated = ?5 \
                                 WHERE id = ?1 AND next_run_at = ?2",
                                params![workflow.id, old_next, next, state, now_ms],
                            )?;
                            if changed > 0 && should_run {
                                crate::runs::record_trigger_event_tx(
                                    c,
                                    &workflow.id,
                                    match &spec.trigger {
                                        Trigger::Git { .. } => "git",
                                        Trigger::DropFolder { .. } => "drop_folder",
                                        _ => "file_changed",
                                    },
                                    &fingerprint,
                                    None,
                                    now_ms,
                                )?;
                                claimed.push(ClaimedWorkflow { workflow, spec });
                            }
                        }
                        Err(error) => {
                            let state = serde_json::json!({ "error": error }).to_string();
                            let changed = c.execute(
                                "UPDATE aflyx_local_workflow \
                                 SET next_run_at = 0, trigger_state = ?3, time_updated = ?4 \
                                 WHERE id = ?1 AND next_run_at = ?2",
                                params![workflow.id, old_next, state, now_ms],
                            )?;
                            let _ = changed;
                        }
                    }
                }
                Trigger::Webhook { .. } | Trigger::Event { .. } => {
                    c.execute(
                        "UPDATE aflyx_local_workflow SET next_run_at = 0, time_updated = ?3 \
                         WHERE id = ?1 AND next_run_at = ?2",
                        params![workflow.id, old_next, now_ms],
                    )?;
                }
            }
        }
        Ok(claimed)
    })
}

fn state_json_for_file(workspace: &str, relative: &std::path::Path, fingerprint: &str) -> String {
    if let Ok(root) =
        aflyx_sandbox::confinement::canonical_workspace(std::path::Path::new(workspace))
    {
        if let Ok(path) = aflyx_sandbox::confinement::resolve_from_canonical(&root, relative) {
            return file_state_json(relative, &path, fingerprint);
        }
    }
    serde_json::json!({ "fingerprint": fingerprint }).to_string()
}

const RUN_LEASE_STALE_MS: i64 = 120_000;

/// Create a manual run and acquire its cross-process workflow lease atomically.
/// A waiting-approval lease is never expired automatically: it must be resumed or cancelled.
pub fn start_run(db: &Database, workflow_id: &str) -> Result<String> {
    let run_id = aflyx_schema::id::ascending("wfr");
    let ts = now();
    db.immediate(|c| {
        let exists: Option<i64> = c
            .query_row(
                "SELECT 1 FROM aflyx_local_workflow WHERE id = ?1",
                params![workflow_id],
                |r| r.get(0),
            )
            .optional()?;
        if exists.is_none() {
            return Err(error::not_found("workflow not found"));
        }

        let active: Option<(String, String, i64)> = c
            .query_row(
                "SELECT run_id, state, heartbeat_at FROM aflyx_workflow_run_lease WHERE workflow_id = ?1",
                params![workflow_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?;
        if let Some((active_run, state, heartbeat)) = active {
            if matches!(state.as_str(), "created" | "running")
                && heartbeat < ts.saturating_sub(RUN_LEASE_STALE_MS)
            {
                c.execute(
                    "UPDATE aflyx_local_workflow_run
                     SET finished_at = ?2, success = 0, error = 'run lease expired after owner process stopped'
                     WHERE id = ?1 AND finished_at IS NULL",
                    params![active_run, ts],
                )?;
                c.execute(
                    "DELETE FROM aflyx_workflow_run_lease WHERE workflow_id = ?1 AND run_id = ?2",
                    params![workflow_id, active_run],
                )?;
            } else {
                anyhow::bail!(
                    "workflow already has an active run ({state}): {active_run}"
                );
            }
        }

        c.execute(
            "INSERT INTO aflyx_local_workflow_run
             (id, workflow_id, started_at, finished_at, success, result_json, error)
             VALUES (?1, ?2, ?3, NULL, NULL, NULL, NULL)",
            params![run_id, workflow_id, ts],
        )?;
        c.execute(
            "INSERT INTO aflyx_workflow_run_lease (workflow_id, run_id, state, heartbeat_at)
             VALUES (?1, ?2, 'created', ?3)",
            params![workflow_id, run_id, ts],
        )?;
        Ok(run_id)
    })
}

/// Refresh the lease while a workflow is actively executing.
pub fn heartbeat_run(db: &Database, workflow_id: &str, run_id: &str) -> Result<bool> {
    let changed = db.with(|c| {
        c.execute(
            "UPDATE aflyx_workflow_run_lease SET heartbeat_at = ?3
             WHERE workflow_id = ?1 AND run_id = ?2 AND state = 'running'",
            params![workflow_id, run_id, now()],
        )
    })?;
    Ok(changed > 0)
}

/// Keep the workflow exclusively claimed while an approval is pending.
pub fn wait_for_approval(db: &Database, workflow_id: &str, run_id: &str) -> Result<bool> {
    let changed = db.with(|c| {
        c.execute(
            "UPDATE aflyx_workflow_run_lease SET state = 'waiting_approval', heartbeat_at = ?3
             WHERE workflow_id = ?1 AND run_id = ?2",
            params![workflow_id, run_id, now()],
        )
    })?;
    Ok(changed > 0)
}

/// Claim a newly created run or resume an approval-paused run. A running lease cannot be claimed twice.
pub fn resume_run_lease(db: &Database, workflow_id: &str, run_id: &str) -> Result<bool> {
    let changed = db.with(|c| {
        c.execute(
            "UPDATE aflyx_workflow_run_lease SET state = 'running', heartbeat_at = ?3
             WHERE workflow_id = ?1 AND run_id = ?2 AND state IN ('created', 'waiting_approval')",
            params![workflow_id, run_id, now()],
        )
    })?;
    Ok(changed > 0)
}

pub fn finish_run(
    db: &Database,
    id: &str,
    success: bool,
    result: Option<serde_json::Value>,
    error_text: Option<&str>,
) -> Result<bool> {
    let result_json = match result {
        Some(value) => Some(serde_json::to_string(&value).map_err(|e| anyhow::anyhow!(e))?),
        None => None,
    };
    db.immediate(|c| {
        let changed = c.execute(
            "UPDATE aflyx_local_workflow_run
             SET finished_at = ?2, success = ?3, result_json = ?4, error = ?5
             WHERE id = ?1 AND finished_at IS NULL",
            params![id, now(), success as i64, result_json, error_text],
        )?;
        if changed > 0 {
            c.execute(
                "DELETE FROM aflyx_workflow_run_lease WHERE run_id = ?1",
                params![id],
            )?;
        }
        Ok(changed > 0)
    })
}

pub fn get_run(db: &Database, id: &str) -> Result<Option<WorkflowRun>> {
    db.with(|c| {
        c.query_row(
            &format!("SELECT {RUN_COLS} FROM aflyx_local_workflow_run WHERE id = ?1"),
            params![id],
            run_from_row,
        )
        .optional()
    })
    .map_err(Into::into)
}

pub fn list_runs(db: &Database, workflow_id: &str, limit: u32) -> Result<Vec<WorkflowRun>> {
    let limit = limit.clamp(1, 500) as i64;
    db.with(|c| {
        let exists: Option<i64> = c
            .query_row(
                "SELECT 1 FROM aflyx_local_workflow WHERE id = ?1",
                params![workflow_id],
                |r| r.get(0),
            )
            .optional()?;
        if exists.is_none() {
            return Ok(Vec::new());
        }
        let mut stmt = c.prepare(&format!(
            "SELECT {RUN_COLS} FROM aflyx_local_workflow_run \
             WHERE workflow_id = ?1 ORDER BY started_at DESC, id DESC LIMIT ?2"
        ))?;
        let rows = stmt.query_map(params![workflow_id, limit], run_from_row)?;
        rows.collect::<rusqlite::Result<Vec<_>>>()
    })
    .map_err(Into::into)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SPEC: &str = r#"
name: demo
trigger: { type: interval, every_seconds: 60 }
actions:
  - kind: delay
    milliseconds: 1
"#;

    #[test]
    fn imports_legacy_workflows_and_runs_into_vendor_domain() {
        let directory = tempfile::tempdir().unwrap();
        let source = directory.path().join("legacy-workflows.sqlite");
        let destination_path = directory.path().join("vendor-workflows.sqlite");
        let source_db = rusqlite::Connection::open(&source).unwrap();
        source_db
            .execute_batch(
                "CREATE TABLE local_workflows(
                id TEXT PRIMARY KEY, spec TEXT NOT NULL, approved INTEGER NOT NULL,
                enabled INTEGER NOT NULL, next_run_at INTEGER NOT NULL, trigger_state TEXT,
                created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL
             );
             CREATE TABLE local_workflow_runs(
                id TEXT PRIMARY KEY, workflow_id TEXT NOT NULL, started_at INTEGER NOT NULL,
                finished_at INTEGER, success INTEGER, result_json TEXT, error TEXT
             );",
            )
            .unwrap();
        source_db
            .execute(
                "INSERT INTO local_workflows VALUES (?1, ?2, 1, 1, 123, ?3, 100, 110)",
                rusqlite::params!["legacy-workflow-1", SPEC, r#"{"fingerprint":"legacy"}"#,],
            )
            .unwrap();
        source_db.execute(
            "INSERT INTO local_workflow_runs VALUES ('legacy-run-1', 'legacy-workflow-1', 200, 250, 1, '{}', NULL)",
            [],
        ).unwrap();
        drop(source_db);

        let db = aflyx_storage::Database::open(&destination_path, directory.path()).unwrap();
        let first = import_legacy_workflows(&db, &source).unwrap();
        assert_eq!(first.workflows_imported, 1);
        assert_eq!(first.runs_imported, 1);
        assert!(!first.already_imported);

        let workflow = get_workflow(&db, "legacy-workflow-1").unwrap().unwrap();
        assert!(workflow.approved && workflow.enabled);
        assert_eq!(workflow.next_run_at, 123_000);
        assert_eq!(workflow.time_created, 100_000);
        assert_eq!(workflow.revision, 1);
        assert_eq!(workflow.approved_revision, 1);
        assert_eq!(
            workflow.trigger_state.as_deref(),
            Some(r#"{"fingerprint":"legacy"}"#)
        );

        let run = get_run(&db, "legacy-run-1").unwrap().unwrap();
        assert_eq!(run.started_at, 200_000);
        assert_eq!(run.finished_at, Some(250_000));
        assert_eq!(run.success, Some(true));

        let versions: i64 = db
            .with(|connection| {
                connection.query_row(
                "SELECT COUNT(*) FROM aflyx_workflow_version WHERE workflow_id='legacy-workflow-1'",
                [],
                |row| row.get(0),
            )
            })
            .unwrap();
        assert_eq!(versions, 1);

        let second = import_legacy_workflows(&db, &source).unwrap();
        assert!(second.already_imported);
        assert_eq!(second.workflows_imported, 1);
    }

    #[test]
    fn workflow_bundle_import_is_atomic_and_requires_fresh_approval() {
        let db = Database::memory().unwrap();
        let invalid = "name: bad\ntrigger: {type: manual}\nactions: []".to_string();
        assert!(
            import_workflow_specs(
                &db,
                &[(SPEC.to_string(), String::new()), (invalid, String::new())],
            )
            .is_err()
        );
        assert!(list_workflows(&db).unwrap().is_empty());

        let ids = import_workflow_specs(&db, &[(SPEC.to_string(), String::new())]).unwrap();
        assert_eq!(ids.len(), 1);
        let workflow = get_workflow(&db, &ids[0]).unwrap().unwrap();
        assert!(!workflow.approved);
        assert!(!workflow.enabled);
        assert_eq!(workflow.revision, 1);
        assert_eq!(
            crate::runs::list_workflow_versions(&db, &workflow.id, 10)
                .unwrap()
                .len(),
            1
        );
    }

    #[test]
    fn validation_approval_and_schedule_are_durable() {
        let db = Database::memory().unwrap();
        assert!(
            create_workflow(
                &db,
                "name: bad\ntrigger: {type: manual}\nactions: []",
                true,
                ""
            )
            .is_err()
        );
        let created = create_workflow(&db, SPEC, true, "").unwrap();
        assert!(!created.approved);
        assert_eq!(created.next_run_at, 0);

        let approved = approve_workflow(&db, &created.id, true).unwrap();
        assert!(approved);
        let workflow = get_workflow(&db, &created.id).unwrap().unwrap();
        assert!(workflow.approved && workflow.enabled);
        assert!(workflow.next_run_at > 0);

        // Cambiar la spec exige aprobar de nuevo y limpia la programación.
        assert!(update_workflow_spec(&db, &created.id, SPEC).unwrap());
        let updated = get_workflow(&db, &created.id).unwrap().unwrap();
        assert!(!updated.approved);
        assert_eq!(updated.next_run_at, 0);

        // Deshabilitar congela la programación; habilitar sin aprobar no programa.
        assert!(set_workflow_enabled(&db, &created.id, true).unwrap());
        assert_eq!(
            get_workflow(&db, &created.id).unwrap().unwrap().next_run_at,
            0
        );
        assert!(approve_workflow(&db, &created.id, true).unwrap());
        assert!(set_workflow_enabled(&db, &created.id, false).unwrap());
        assert_eq!(
            get_workflow(&db, &created.id).unwrap().unwrap().next_run_at,
            0
        );
        assert!(approve_workflow(&db, &created.id, false).unwrap());
        assert!(delete_workflow(&db, &created.id).unwrap());
        assert!(get_workflow(&db, &created.id).unwrap().is_none());
    }

    fn approved(db: &Database, spec: &str, directory: &str) -> Workflow {
        let workflow = create_workflow(db, spec, true, directory).unwrap();
        assert!(approve_workflow(db, &workflow.id, true).unwrap());
        get_workflow(db, &workflow.id).unwrap().unwrap()
    }

    fn force_next(db: &Database, id: &str, next: i64) {
        db.with(|c| {
            c.execute(
                "UPDATE aflyx_local_workflow SET next_run_at = ?2 WHERE id = ?1",
                params![id, next],
            )
        })
        .unwrap();
    }

    #[test]
    fn claim_due_workflows_runs_interval_startup_and_parks_manual_and_corrupt() {
        let db = Database::memory().unwrap();

        let interval = approved(&db, SPEC, "");
        force_next(&db, &interval.id, 1_000);
        let claimed = claim_due_workflows(&db, 2_000).unwrap();
        assert_eq!(claimed.len(), 1);
        assert_eq!(claimed[0].workflow.id, interval.id);
        assert_eq!(
            get_workflow(&db, &interval.id)
                .unwrap()
                .unwrap()
                .next_run_at,
            62_000
        );
        assert!(claim_due_workflows(&db, 2_000).unwrap().is_empty());

        let startup_spec = r#"
name: boot
trigger: { type: startup }
actions:
  - kind: delay
    milliseconds: 1
"#;
        let startup = approved(&db, startup_spec, "");
        assert!(arm_startup_triggers(&db, 3_000).unwrap() >= 1);
        let claimed = claim_due_workflows(&db, 3_000).unwrap();
        assert!(claimed.iter().any(|item| item.workflow.id == startup.id));
        let after = get_workflow(&db, &startup.id).unwrap().unwrap();
        assert_eq!(after.next_run_at, 0);
        assert!(
            claim_due_workflows(&db, 3_000)
                .unwrap()
                .iter()
                .all(|item| item.workflow.id != startup.id)
        );
        // A new server process re-arms startup once.
        assert!(arm_startup_triggers(&db, 4_000).unwrap() >= 1);
        let again = claim_due_workflows(&db, 4_000).unwrap();
        assert!(again.iter().any(|item| item.workflow.id == startup.id));
        assert!(
            claim_due_workflows(&db, 4_000)
                .unwrap()
                .iter()
                .all(|item| item.workflow.id != startup.id)
        );

        let manual_spec = r#"
name: only-manual
trigger: { type: manual }
actions:
  - kind: delay
    milliseconds: 1
"#;
        let manual = approved(&db, manual_spec, "");
        assert_eq!(manual.next_run_at, 0);
        force_next(&db, &manual.id, 1_000);
        let claimed = claim_due_workflows(&db, 2_000).unwrap();
        assert!(claimed.iter().all(|item| item.workflow.id != manual.id));
        assert_eq!(
            get_workflow(&db, &manual.id).unwrap().unwrap().next_run_at,
            0
        );

        let broken = create_workflow(&db, SPEC, true, "").unwrap();
        assert!(approve_workflow(&db, &broken.id, true).unwrap());
        db.with(|c| {
            c.execute(
                "UPDATE aflyx_local_workflow SET spec = 'not: [valid', next_run_at = 1000 WHERE id = ?1",
                params![broken.id],
            )
        })
        .unwrap();
        let claimed = claim_due_workflows(&db, 2_000).unwrap();
        assert!(claimed.iter().all(|item| item.workflow.id != broken.id));
        let parked = get_workflow(&db, &broken.id).unwrap().unwrap();
        assert_eq!(parked.next_run_at, 0);
        assert!(
            parked
                .trigger_state
                .unwrap()
                .contains("invalid workflow spec")
        );

        let disabled = approved(&db, SPEC, "");
        assert!(set_workflow_enabled(&db, &disabled.id, false).unwrap());
        force_next(&db, &disabled.id, 1_000);
        assert!(
            claim_due_workflows(&db, 2_000)
                .unwrap()
                .iter()
                .all(|item| item.workflow.id != disabled.id)
        );
    }

    #[test]
    fn file_changed_trigger_baselines_then_runs_only_on_changes() {
        let dir = tempfile::tempdir().unwrap();
        let workspace = dir.path().to_string_lossy().into_owned();
        std::fs::write(dir.path().join("watched.txt"), "one").unwrap();
        let spec = r#"
name: watch
trigger: { type: file_changed, path: watched.txt, poll_seconds: 10 }
actions:
  - kind: delay
    milliseconds: 1
"#;
        let db = Database::memory().unwrap();
        let workflow = approved(&db, spec, &workspace);
        let first = workflow.next_run_at;
        assert!(first > 0);

        // First due poll records the baseline and does not execute.
        force_next(&db, &workflow.id, 1_000);
        assert!(claim_due_workflows(&db, 2_000).unwrap().is_empty());
        let state = get_workflow(&db, &workflow.id).unwrap().unwrap();
        assert_eq!(state.next_run_at, 12_000);
        assert!(
            state
                .trigger_state
                .as_deref()
                .unwrap()
                .contains("\"fingerprint\":\"file:")
        );

        // Unchanged file: rescheduled, no execution.
        force_next(&db, &workflow.id, 12_000);
        assert!(claim_due_workflows(&db, 12_000).unwrap().is_empty());
        assert_eq!(
            get_workflow(&db, &workflow.id)
                .unwrap()
                .unwrap()
                .next_run_at,
            22_000
        );

        // Content change: executes once and stores the new fingerprint.
        std::fs::write(dir.path().join("watched.txt"), "two").unwrap();
        force_next(&db, &workflow.id, 22_000);
        let claimed = claim_due_workflows(&db, 22_000).unwrap();
        assert_eq!(claimed.len(), 1);
        assert_eq!(claimed[0].workflow.id, workflow.id);
        let claimed_state = get_workflow(&db, &workflow.id).unwrap().unwrap();
        assert_eq!(claimed_state.next_run_at, 32_000);
        force_next(&db, &workflow.id, 32_000);
        assert!(claim_due_workflows(&db, 32_000).unwrap().is_empty());

        // Missing workspace fails closed: parked instead of polling forever.
        let bad = approved(&db, spec, "/definitely/missing/workspace");
        force_next(&db, &bad.id, 1_000);
        assert!(claim_due_workflows(&db, 2_000).unwrap().is_empty());
        let parked = get_workflow(&db, &bad.id).unwrap().unwrap();
        assert_eq!(parked.next_run_at, 0);
        assert!(parked.trigger_state.unwrap().contains("error"));
    }

    #[test]
    fn run_lifecycle_only_finishes_once() {
        let db = Database::memory().unwrap();
        let wf = create_workflow(&db, SPEC, true, "").unwrap();
        assert!(!approve_workflow(&db, "missing", true).unwrap());
        let run = start_run(&db, &wf.id).unwrap();
        assert!(get_run(&db, &run).unwrap().unwrap().finished_at.is_none());
        assert!(finish_run(&db, &run, true, Some(serde_json::json!({"ok": true})), None).unwrap());
        assert!(!finish_run(&db, &run, false, None, Some("again")).unwrap());
        let finished = get_run(&db, &run).unwrap().unwrap();
        assert_eq!(finished.success, Some(true));
        assert!(finished.finished_at.is_some());
        assert!(!list_runs(&db, &wf.id, 10).unwrap().is_empty());
        assert!(start_run(&db, "missing").is_err());
    }

    #[test]
    fn manual_runs_are_exclusive_and_approval_holds_the_lease() {
        let db = Database::memory().unwrap();
        let wf = create_workflow(&db, SPEC, true, "").unwrap();
        let first = start_run(&db, &wf.id).unwrap();

        assert!(start_run(&db, &wf.id).is_err());
        assert!(wait_for_approval(&db, &wf.id, &first).unwrap());
        assert!(start_run(&db, &wf.id).is_err());

        assert!(resume_run_lease(&db, &wf.id, &first).unwrap());
        assert!(!resume_run_lease(&db, &wf.id, &first).unwrap());
        assert!(heartbeat_run(&db, &wf.id, &first).unwrap());
        assert!(finish_run(&db, &first, true, None, None).unwrap());

        let second = start_run(&db, &wf.id).unwrap();
        assert_ne!(first, second);
        assert!(finish_run(&db, &second, true, None, None).unwrap());
    }

    #[test]
    fn stale_running_lease_is_recovered_after_process_crash() {
        let db = Database::memory().unwrap();
        let wf = create_workflow(&db, SPEC, true, "").unwrap();
        let abandoned = start_run(&db, &wf.id).unwrap();
        db.with(|c| {
            c.execute(
                "UPDATE aflyx_workflow_run_lease SET heartbeat_at = ?2 WHERE run_id = ?1",
                params![abandoned, now() - RUN_LEASE_STALE_MS - 1],
            )
        })
        .unwrap();

        let next = start_run(&db, &wf.id).unwrap();
        assert_ne!(abandoned, next);
        let recovered = get_run(&db, &abandoned).unwrap().unwrap();
        assert_eq!(recovered.success, Some(false));
        assert!(
            recovered
                .error
                .as_deref()
                .unwrap_or_default()
                .contains("lease expired")
        );
        assert!(finish_run(&db, &next, true, None, None).unwrap());
    }
}
