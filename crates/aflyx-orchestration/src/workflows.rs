//! Workflows durables sobre SQLite del vendor: especificación validada, aprobación,
//! programación y registro de ejecuciones.

use aflyx_storage::Database;
use anyhow::Result;
use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};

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
    time_created, time_updated, directory";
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

pub fn create_workflow(
    db: &Database,
    spec: &str,
    enabled: bool,
    directory: &str,
) -> Result<Workflow> {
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
        directory: directory.to_string(),
    };
    db.with(|c| {
        c.execute(
            "INSERT INTO aflyx_local_workflow \
             (id, spec, approved, enabled, next_run_at, trigger_state, time_created, time_updated, directory) \
             VALUES (?1, ?2, 0, ?3, 0, NULL, ?4, ?4, ?5)",
            params![workflow.id, workflow.spec, enabled as i64, ts, directory],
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

/// Fingerprint of a workspace file used by `file_changed` triggers.
fn file_fingerprint(
    workspace: &str,
    relative: &std::path::Path,
) -> std::result::Result<String, String> {
    use std::io::Read;
    if workspace.trim().is_empty() {
        return Err("workflow has no workspace directory".to_string());
    }
    let root = aflyx_sandbox::confinement::canonical_workspace(std::path::Path::new(workspace))
        .map_err(|error| error.to_string())?;
    let path = aflyx_sandbox::confinement::resolve_from_canonical(&root, relative)
        .map_err(|error| error.to_string())?;
    match std::fs::metadata(&path) {
        Ok(metadata) if metadata.is_file() => {
            let mut file = std::fs::File::open(&path).map_err(|error| error.to_string())?;
            let mut hasher = 0xcbf2_9ce4_8422_2325u64;
            let mut buffer = [0u8; 8192];
            let mut total = 0usize;
            loop {
                let read = file.read(&mut buffer).map_err(|error| error.to_string())?;
                if read == 0 {
                    break;
                }
                total = total.saturating_add(read);
                for byte in &buffer[..read] {
                    hasher ^= u64::from(*byte);
                    hasher = hasher.wrapping_mul(0x100_0000_01b3);
                }
                if total >= 4 * 1024 * 1024 {
                    let meta = format!("{}:{}", total, metadata.len());
                    return Ok(format!("file:{:x}:{meta}", hasher));
                }
            }
            Ok(format!("file:{:x}:{total}", hasher))
        }
        Ok(_) => Ok("other".to_string()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok("missing".to_string()),
        Err(error) => Ok(format!("error:{:?}", error.kind())),
    }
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
                Trigger::FileChanged { path, poll_seconds } => {
                    let poll_ms = i64::try_from(*poll_seconds)
                        .unwrap_or(60)
                        .saturating_mul(1000)
                        .max(1000);
                    match file_fingerprint(&workflow.directory, path) {
                        Ok(fingerprint) => {
                            let previous = stored_fingerprint(workflow.trigger_state.as_deref());
                            let should_run = previous
                                .as_deref()
                                .is_some_and(|previous| previous != fingerprint);
                            let state =
                                serde_json::json!({ "fingerprint": fingerprint }).to_string();
                            let next = now_ms.saturating_add(poll_ms);
                            let changed = c.execute(
                                "UPDATE aflyx_local_workflow \
                                 SET next_run_at = ?3, trigger_state = ?4, time_updated = ?5 \
                                 WHERE id = ?1 AND next_run_at = ?2",
                                params![workflow.id, old_next, next, state, now_ms],
                            )?;
                            if changed > 0 && should_run {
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
            }
        }
        Ok(claimed)
    })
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
}
