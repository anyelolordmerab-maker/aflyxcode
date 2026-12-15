//! Definiciones locales de workflows y su historial de ejecuciones.
//!
//! Las tablas `aflyx_local_workflow` y `aflyx_local_workflow_run` viven en la base
//! del vendor. El motor de automatizaciones del vendor consume este repositorio.

use aflyx_storage::Database;
use anyhow::{Context, Result};
use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Workflow {
    pub id: String,
    /// Especificación YAML o JSON original del workflow.
    pub spec: String,
    pub approved: bool,
    pub enabled: bool,
    pub next_run_at: i64,
    pub trigger_state: Option<String>,
    pub time_created: i64,
    pub time_updated: i64,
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
    })
}

const WORKFLOW_COLS: &str =
    "id, spec, approved, enabled, next_run_at, trigger_state, time_created, time_updated";

pub fn list_workflows(db: &Database) -> Result<Vec<Workflow>> {
    db.with(|c| {
        let mut stmt = c.prepare(&format!(
            "SELECT {WORKFLOW_COLS} FROM aflyx_local_workflow ORDER BY time_created ASC, id ASC"
        ))?;
        let rows = stmt.query_map([], workflow_from_row)?;
        rows.collect::<rusqlite::Result<Vec<_>>>()
    })
    .context("listar workflows")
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
    .context("leer workflow")
}

pub fn create_workflow(db: &Database, spec: &str, enabled: bool) -> Result<Workflow> {
    let id = aflyx_schema::id::ascending("wfl");
    let ts = now();
    db.with(|c| {
        c.execute(
            "INSERT INTO aflyx_local_workflow \
             (id, spec, approved, enabled, next_run_at, trigger_state, time_created, time_updated) \
             VALUES (?1, ?2, 0, ?3, 0, NULL, ?4, ?4)",
            params![id, spec, enabled as i64, ts],
        )
    })
    .context("crear workflow")?;
    Ok(Workflow {
        id,
        spec: spec.to_string(),
        approved: false,
        enabled,
        next_run_at: 0,
        trigger_state: None,
        time_created: ts,
        time_updated: ts,
    })
}

pub fn update_workflow_spec(db: &Database, id: &str, spec: &str) -> Result<bool> {
    let changed = db.with(|c| {
        c.execute(
            "UPDATE aflyx_local_workflow SET spec = ?2, approved = 0, time_updated = ?3 WHERE id = ?1",
            params![id, spec, now()],
        )
    })?;
    Ok(changed > 0)
}

pub fn approve_workflow(db: &Database, id: &str, approved: bool) -> Result<bool> {
    let changed = db.with(|c| {
        c.execute(
            "UPDATE aflyx_local_workflow SET approved = ?2, time_updated = ?3 WHERE id = ?1",
            params![id, approved as i64, now()],
        )
    })?;
    Ok(changed > 0)
}

pub fn set_workflow_enabled(db: &Database, id: &str, enabled: bool) -> Result<bool> {
    let changed = db.with(|c| {
        c.execute(
            "UPDATE aflyx_local_workflow SET enabled = ?2, time_updated = ?3 WHERE id = ?1",
            params![id, enabled as i64, now()],
        )
    })?;
    Ok(changed > 0)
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

pub fn start_run(db: &Database, workflow_id: &str) -> Result<String> {
    let id = aflyx_schema::id::ascending("wlr");
    db.with(|c| {
        c.execute(
            "INSERT INTO aflyx_local_workflow_run (id, workflow_id, started_at) VALUES (?1, ?2, ?3)",
            params![id, workflow_id, now()],
        )
    })?;
    Ok(id)
}

pub fn finish_run(
    db: &Database,
    id: &str,
    success: bool,
    result: Option<Value>,
    error: Option<&str>,
) -> Result<bool> {
    let result_json = result.map(|v| v.to_string());
    let changed = db.with(|c| {
        c.execute(
            "UPDATE aflyx_local_workflow_run \
             SET finished_at = ?2, success = ?3, result_json = ?4, error = ?5 WHERE id = ?1",
            params![id, now(), success as i64, result_json, error],
        )
    })?;
    Ok(changed > 0)
}

pub fn list_runs(db: &Database, workflow_id: &str, limit: u32) -> Result<Vec<WorkflowRun>> {
    let limit = limit.clamp(1, 500) as i64;
    db.with(|c| {
        let mut stmt = c.prepare(
            "SELECT id, workflow_id, started_at, finished_at, success, result_json, error \
             FROM aflyx_local_workflow_run WHERE workflow_id = ?1 \
             ORDER BY started_at DESC, id DESC LIMIT ?2",
        )?;
        let rows = stmt.query_map(params![workflow_id, limit], |r| {
            Ok(WorkflowRun {
                id: r.get(0)?,
                workflow_id: r.get(1)?,
                started_at: r.get(2)?,
                finished_at: r.get(3)?,
                success: r.get::<_, Option<i64>>(4)?.map(|v| v != 0),
                result_json: r.get(5)?,
                error: r.get(6)?,
            })
        })?;
        rows.collect::<rusqlite::Result<Vec<_>>>()
    })
    .context("listar ejecuciones de workflow")
}

/// Ejecuta la especificación YAML almacenada con el motor local y registra el run.
///
/// La política la decide el servidor/CLI; nunca se acepta una lista de binarios
/// permitidos desde la petición HTTP. Si el workflow no está aprobado o el spec es
/// inválido, falla sin ejecutar acciones.
pub async fn execute_stored(
    db: &Database,
    workflow_id: &str,
    policy: &crate::workflow_engine::RuntimePolicy,
) -> Result<crate::workflow_engine::WorkflowResult> {
    let workflow =
        get_workflow(db, workflow_id)?.ok_or_else(|| anyhow::anyhow!("workflow not found"))?;
    if !workflow.approved {
        anyhow::bail!("workflow requires approval");
    }
    let spec: crate::workflow_engine::WorkflowSpec =
        serde_yaml::from_str(&workflow.spec).context("invalid workflow spec")?;
    let run_id = start_run(db, workflow_id)?;
    match crate::workflow_engine::execute(&spec, policy).await {
        Ok(mut result) => {
            result.run_id = run_id.clone();
            let value = serde_json::to_value(&result).context("serialize workflow result")?;
            finish_run(db, &run_id, result.success, Some(value), None)?;
            Ok(result)
        }
        Err(e) => {
            let message = e.to_string();
            finish_run(db, &run_id, false, None, Some(&message))?;
            Err(e)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn workflow_lifecycle_and_runs() {
        let db = Database::memory().unwrap();
        let wf = create_workflow(&db, "name: demo\non: manual\n", false).unwrap();
        assert!(!wf.approved);
        assert_eq!(list_workflows(&db).unwrap().len(), 1);
        assert!(approve_workflow(&db, &wf.id, true).unwrap());
        let got = get_workflow(&db, &wf.id).unwrap().unwrap();
        assert!(got.approved);
        assert!(update_workflow_spec(&db, &wf.id, "name: demo2\n").unwrap());
        assert!(!get_workflow(&db, &wf.id).unwrap().unwrap().approved);

        let run = start_run(&db, &wf.id).unwrap();
        assert!(finish_run(&db, &run, true, Some(serde_json::json!({"ok": true})), None).unwrap());
        let runs = list_runs(&db, &wf.id, 10).unwrap();
        assert_eq!(runs.len(), 1);
        assert_eq!(runs[0].success, Some(true));
        assert!(delete_workflow(&db, &wf.id).unwrap());
        assert!(get_workflow(&db, &wf.id).unwrap().is_none());
    }
}
