//! Workflows durables sobre SQLite del vendor: especificación validada, aprobación,
//! programación y registro de ejecuciones.

use aflyx_storage::Database;
use anyhow::Result;
use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};

use crate::error::{self};
use crate::spec::WorkflowSpec;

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

const WORKFLOW_COLS: &str =
    "id, spec, approved, enabled, next_run_at, trigger_state, time_created, time_updated";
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

pub fn create_workflow(db: &Database, spec: &str, enabled: bool) -> Result<Workflow> {
    invalid_spec(spec)?;
    let id = aflyx_schema::id::ascending("wf");
    let ts = now();
    let workflow = Workflow {
        id,
        spec: spec.to_string(),
        approved: false,
        enabled,
        next_run_at: 0,
        trigger_state: None,
        time_created: ts,
        time_updated: ts,
    };
    db.with(|c| {
        c.execute(
            "INSERT INTO aflyx_local_workflow \
             (id, spec, approved, enabled, next_run_at, trigger_state, time_created, time_updated) \
             VALUES (?1, ?2, 0, ?3, 0, NULL, ?4, ?4)",
            params![workflow.id, workflow.spec, enabled as i64, ts],
        )
    })?;
    Ok(workflow)
}

pub fn update_workflow_spec(db: &Database, id: &str, spec: &str) -> Result<bool> {
    invalid_spec(spec)?;
    let ts = now();
    let changed = db.with(|c| {
        // Cambiar la especificación invalida la aprobación anterior y la programación.
        c.execute(
            "UPDATE aflyx_local_workflow \
             SET spec = ?2, approved = 0, next_run_at = 0, trigger_state = NULL, time_updated = ?3 \
             WHERE id = ?1",
            params![id, spec, ts],
        )
    })?;
    Ok(changed > 0)
}

pub fn approve_workflow(db: &Database, id: &str, approved: bool) -> Result<bool> {
    let ts = now();
    db.immediate(|c| {
        let row: Option<(String, i64)> = c
            .query_row(
                "SELECT spec, enabled FROM aflyx_local_workflow WHERE id = ?1",
                params![id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        let Some((source, enabled)) = row else {
            return Ok(false);
        };
        let spec = invalid_spec(&source)?;
        let next_run_at = scheduled_at(&spec, enabled != 0, approved, ts)?;
        let changed = c.execute(
            "UPDATE aflyx_local_workflow \
             SET approved = ?2, next_run_at = ?3, trigger_state = NULL, time_updated = ?4 \
             WHERE id = ?1",
            params![id, approved as i64, next_run_at, ts],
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
        c.execute(
            "INSERT INTO aflyx_local_workflow_run \
             (id, workflow_id, started_at, finished_at, success, result_json, error) \
             VALUES (?1, ?2, ?3, NULL, NULL, NULL, NULL)",
            params![run_id, workflow_id, ts],
        )?;
        Ok(run_id)
    })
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
    let changed = db.with(|c| {
        c.execute(
            "UPDATE aflyx_local_workflow_run \
             SET finished_at = ?2, success = ?3, result_json = ?4, error = ?5 \
             WHERE id = ?1 AND finished_at IS NULL",
            params![id, now(), success as i64, result_json, error_text],
        )
    })?;
    Ok(changed > 0)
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
    fn validation_approval_and_schedule_are_durable() {
        let db = Database::memory().unwrap();
        assert!(
            create_workflow(&db, "name: bad\ntrigger: {type: manual}\nactions: []", true).is_err()
        );
        let created = create_workflow(&db, SPEC, true).unwrap();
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

    #[test]
    fn run_lifecycle_only_finishes_once() {
        let db = Database::memory().unwrap();
        let wf = create_workflow(&db, SPEC, true).unwrap();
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
}
