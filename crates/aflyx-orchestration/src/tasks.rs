//! Cola de tareas durable sobre SQLite del vendor.
//!
//! Reclama con transacción `IMMEDIATE`, respeta dependencias (sin ciclos), renovación
//! por lease y límite de intentos; un lease vencido sin intentos disponibles pasa a
//! `failed` en lugar de quedar colgado.

use aflyx_storage::Database;
use anyhow::Result;
use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};

use crate::error::{self};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Task {
    pub id: String,
    pub project_id: String,
    pub title: String,
    pub description: String,
    pub state: String,
    pub priority: i64,
    pub worker_id: Option<String>,
    pub attempts: i64,
    pub max_attempts: i64,
    pub budget_usd: f64,
    pub output: Option<String>,
    pub error: Option<String>,
    pub lease_until: Option<i64>,
    pub next_run_at: i64,
    pub time_created: i64,
    pub time_updated: i64,
}

const TASK_COLS: &str = "id, project_id, title, description, state, priority, worker_id, attempts, \
max_attempts, budget_usd, output, error, lease_until, next_run_at, time_created, time_updated";

const MAX_TITLE: usize = 200;
const MAX_DESCRIPTION: usize = 20_000;
const MAX_OUTPUT: usize = 1024 * 1024;
const MAX_ERROR: usize = 4_096;
const MIN_LEASE_MS: i64 = 1_000;
const MAX_LEASE_MS: i64 = 86_400_000;

fn now() -> i64 {
    aflyx_schema::id::now_ms() as i64
}

fn validate_text(value: &str, label: &str, max: usize, allow_empty: bool) -> Result<()> {
    if (!allow_empty && value.trim().is_empty()) || value.len() > max || value.contains('\0') {
        return Err(error::invalid(format!(
            "{label} must be {}{max} bytes without NUL",
            if allow_empty { "at most " } else { "1..=" }
        )));
    }
    Ok(())
}

fn task_from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<Task> {
    Ok(Task {
        id: row.get(0)?,
        project_id: row.get(1)?,
        title: row.get(2)?,
        description: row.get(3)?,
        state: row.get(4)?,
        priority: row.get(5)?,
        worker_id: row.get(6)?,
        attempts: row.get(7)?,
        max_attempts: row.get(8)?,
        budget_usd: row.get(9)?,
        output: row.get(10)?,
        error: row.get(11)?,
        lease_until: row.get(12)?,
        next_run_at: row.get(13)?,
        time_created: row.get(14)?,
        time_updated: row.get(15)?,
    })
}

pub fn create_task(
    db: &Database,
    project_id: &str,
    title: &str,
    description: &str,
    priority: i64,
    max_attempts: i64,
) -> Result<Task> {
    validate_text(project_id, "project_id", 200, false)?;
    validate_text(title, "title", MAX_TITLE, false)?;
    validate_text(description, "description", MAX_DESCRIPTION, true)?;
    if !(-1_000_000..=1_000_000).contains(&priority) {
        return Err(error::invalid(
            "priority must be between -1000000 and 1000000",
        ));
    }
    if !(1..=100).contains(&max_attempts) {
        return Err(error::invalid("max_attempts must be between 1 and 100"));
    }
    let id = aflyx_schema::id::ascending("tsk");
    let ts = now();
    let task = Task {
        id,
        project_id: project_id.to_string(),
        title: title.to_string(),
        description: description.to_string(),
        state: "pending".to_string(),
        priority,
        worker_id: None,
        attempts: 0,
        max_attempts,
        budget_usd: 0.0,
        output: None,
        error: None,
        lease_until: None,
        next_run_at: 0,
        time_created: ts,
        time_updated: ts,
    };
    db.with(|c| {
        c.execute(
            "INSERT INTO aflyx_task \
             (id, project_id, title, description, state, priority, worker_id, attempts, max_attempts, \
              budget_usd, output, error, lease_until, next_run_at, time_created, time_updated) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, NULL, 0, ?7, 0, NULL, NULL, NULL, 0, ?8, ?8)",
            params![
                task.id,
                task.project_id,
                task.title,
                task.description,
                task.state,
                task.priority,
                task.max_attempts,
                ts
            ],
        )
    })?;
    Ok(task)
}

/// Lists tasks across projects for the compatibility adapter.
pub fn list_all_tasks(db: &Database, state: Option<&str>) -> Result<Vec<Task>> {
    if let Some(state) = state {
        validate_state(state)?;
    }
    db.with(|c| {
        let mut stmt = c.prepare(&format!(
            "SELECT {TASK_COLS} FROM aflyx_task \
             WHERE (?1 IS NULL OR state = ?1) \
             ORDER BY time_created DESC, id DESC LIMIT 200"
        ))?;
        let rows = stmt.query_map(params![state], task_from_row)?;
        rows.collect::<rusqlite::Result<Vec<_>>>()
    })
    .map_err(Into::into)
}

/// Legacy-compatible task creation, persisted in the vendor task tables in one transaction.
pub fn create_task_with_options(
    db: &Database,
    project_id: &str,
    title: &str,
    description: &str,
    priority: i64,
    max_attempts: i64,
    budget_usd: f64,
    depends_on: &[String],
) -> Result<Task> {
    validate_text(project_id, "project_id", 200, false)?;
    validate_text(title, "title", MAX_TITLE, false)?;
    validate_text(description, "description", MAX_DESCRIPTION, true)?;
    if !(-1_000_000..=1_000_000).contains(&priority) {
        return Err(error::invalid(
            "priority must be between -1000000 and 1000000",
        ));
    }
    if !(1..=100).contains(&max_attempts) {
        return Err(error::invalid("max_attempts must be between 1 and 100"));
    }
    if !budget_usd.is_finite() || budget_usd < 0.0 {
        return Err(error::invalid("budget_usd must be finite and non-negative"));
    }
    if depends_on.len() > 100 {
        return Err(error::invalid("a task may have at most 100 dependencies"));
    }
    let mut unique = std::collections::HashSet::new();
    for dependency in depends_on {
        validate_text(dependency, "depends_on", 200, false)?;
        if !unique.insert(dependency) {
            return Err(error::invalid(format!(
                "duplicate dependency: {dependency}"
            )));
        }
    }

    let id = aflyx_schema::id::ascending("tsk");
    let ts = now();
    db.immediate(|c| {
        for dependency in depends_on {
            let exists: Option<i64> = c
                .query_row(
                    "SELECT 1 FROM aflyx_task WHERE id = ?1",
                    params![dependency],
                    |row| row.get(0),
                )
                .optional()?;
            if exists.is_none() {
                return Err(error::not_found(format!("dependency task not found: {dependency}")));
            }
        }
        c.execute(
            "INSERT INTO aflyx_task \
             (id, project_id, title, description, state, priority, worker_id, attempts, max_attempts, \
              budget_usd, output, error, lease_until, next_run_at, time_created, time_updated) \
             VALUES (?1, ?2, ?3, ?4, 'pending', ?5, NULL, 0, ?6, ?7, NULL, NULL, NULL, 0, ?8, ?8)",
            params![id, project_id, title, description, priority, max_attempts, budget_usd, ts],
        )?;
        for dependency in depends_on {
            c.execute(
                "INSERT INTO aflyx_task_dependency (task_id, depends_on) VALUES (?1, ?2)",
                params![id, dependency],
            )?;
        }
        let task = c.query_row(
            &format!("SELECT {TASK_COLS} FROM aflyx_task WHERE id = ?1"),
            params![id],
            task_from_row,
        )?;
        Ok(task)
    })
    .map_err(Into::into)
}

/// Extend a running task's lease only for its current owner.
pub fn heartbeat_task(db: &Database, id: &str, worker_id: &str, lease_ms: i64) -> Result<bool> {
    validate_text(id, "task id", 200, false)?;
    validate_text(worker_id, "worker_id", 200, false)?;
    if !(MIN_LEASE_MS..=MAX_LEASE_MS).contains(&lease_ms) {
        return Err(error::invalid(format!(
            "lease_ms must be between {MIN_LEASE_MS} and {MAX_LEASE_MS}"
        )));
    }
    let ts = now();
    db.with(|c| {
        let changed = c.execute(
            "UPDATE aflyx_task SET lease_until = ?3, time_updated = ?4 \
             WHERE id = ?1 AND state = 'running' AND worker_id = ?2",
            params![id, worker_id, ts.saturating_add(lease_ms), ts],
        )?;
        Ok(changed > 0)
    })
    .map_err(Into::into)
}

pub fn get_task(db: &Database, id: &str) -> Result<Option<Task>> {
    validate_text(id, "task id", 200, false)?;
    db.with(|c| {
        c.query_row(
            &format!("SELECT {TASK_COLS} FROM aflyx_task WHERE id = ?1"),
            params![id],
            task_from_row,
        )
        .optional()
    })
    .map_err(Into::into)
}

pub fn list_tasks(db: &Database, project_id: &str, state: Option<&str>) -> Result<Vec<Task>> {
    validate_text(project_id, "project_id", 200, false)?;
    if let Some(state) = state {
        validate_state(state)?;
    }
    db.with(|c| {
        let mut stmt = c.prepare(&format!(
            "SELECT {TASK_COLS} FROM aflyx_task \
             WHERE project_id = ?1 AND (?2 IS NULL OR state = ?2) \
             ORDER BY priority DESC, time_created ASC, id ASC"
        ))?;
        let rows = stmt.query_map(params![project_id, state], task_from_row)?;
        rows.collect::<rusqlite::Result<Vec<_>>>()
    })
    .map_err(Into::into)
}

fn validate_state(state: &str) -> Result<()> {
    if matches!(
        state,
        "pending" | "running" | "done" | "failed" | "cancelled"
    ) {
        Ok(())
    } else {
        Err(error::invalid(format!("unknown task state: {state}")))
    }
}

/// Reclama la siguiente tarea lista para un worker. Respeta dependencias pendientes
/// y expira leases vencidos de forma atómica.
pub fn claim_next_task(db: &Database, worker_id: &str, lease_ms: i64) -> Result<Option<Task>> {
    validate_text(worker_id, "worker_id", 200, false)?;
    if !(MIN_LEASE_MS..=MAX_LEASE_MS).contains(&lease_ms) {
        return Err(error::invalid(format!(
            "lease_ms must be between {MIN_LEASE_MS} and {MAX_LEASE_MS}"
        )));
    }
    let ts = now();
    let lease_until = ts.saturating_add(lease_ms);
    db.immediate(|c| {
        // Un lease vencido que ya agotó sus intentos no puede volver a la cola.
        c.execute(
            "UPDATE aflyx_task \
             SET state = 'failed', \
                 error = COALESCE(error, 'lease expired; max attempts reached'), \
                 lease_until = NULL, next_run_at = 0, time_updated = ?1 \
             WHERE state = 'running' AND lease_until IS NOT NULL AND lease_until < ?1 \
               AND attempts >= max_attempts",
            params![ts],
        )?;

        for _ in 0..4 {
            let candidate: Option<String> = c
                .query_row(
                    "SELECT t.id FROM aflyx_task t \
                     WHERE (t.state = 'pending' OR (t.state = 'running' AND t.lease_until IS NOT NULL AND t.lease_until < ?1)) \
                       AND t.next_run_at <= ?1 \
                       AND t.attempts < t.max_attempts \
                       AND NOT EXISTS ( \
                         SELECT 1 FROM aflyx_task_dependency d \
                         JOIN aflyx_task dep ON dep.id = d.depends_on \
                         WHERE d.task_id = t.id AND dep.state != 'done' \
                       ) \
                     ORDER BY t.priority DESC, t.next_run_at ASC, t.time_created ASC, t.id ASC \
                     LIMIT 1",
                    params![ts],
                    |r| r.get::<_, String>(0),
                )
                .optional()?;
            let Some(id) = candidate else {
                return Ok(None);
            };
            let changed = c.execute(
                "UPDATE aflyx_task \
                 SET state = 'running', worker_id = ?2, attempts = attempts + 1, \
                     lease_until = ?3, error = NULL, time_updated = ?1 \
                 WHERE id = ?4 \
                   AND (state = 'pending' OR (state = 'running' AND lease_until IS NOT NULL AND lease_until < ?1)) \
                   AND attempts < max_attempts",
                params![ts, worker_id, lease_until, id],
            )?;
            if changed == 1 {
                let task = c.query_row(
                    &format!("SELECT {TASK_COLS} FROM aflyx_task WHERE id = ?1"),
                    params![id],
                    task_from_row,
                )?;
                return Ok(Some(task));
            }
        }
        Ok(None)
    })
}

pub fn complete_task(db: &Database, id: &str, output: Option<&str>) -> Result<bool> {
    complete_task_owned(db, id, None, output)
}

pub fn complete_task_owned(
    db: &Database,
    id: &str,
    worker_id: Option<&str>,
    output: Option<&str>,
) -> Result<bool> {
    validate_text(id, "task id", 200, false)?;
    if let Some(worker) = worker_id {
        validate_text(worker, "worker_id", 200, false)?;
    }
    if let Some(output) = output {
        validate_text(output, "output", MAX_OUTPUT, true)?;
    }
    let ts = now();
    let changed = db.with(|c| {
        c.execute(
            "UPDATE aflyx_task SET state = 'done', output = ?2, error = NULL, lease_until = NULL, \
             time_updated = ?3 \
             WHERE id = ?1 AND state = 'running' AND (?4 IS NULL OR worker_id = ?4)",
            params![id, output, ts, worker_id],
        )
    })?;
    if changed > 0 {
        return Ok(true);
    }
    match get_task(db, id)? {
        None => Err(error::not_found("task not found")),
        Some(task) if task.state != "running" => Err(error::conflict(format!(
            "task is {} and cannot be completed",
            task.state
        ))),
        Some(_) => Err(error::conflict("task is leased by another worker")),
    }
}

pub fn fail_task(db: &Database, id: &str, error_text: &str, retry_at: Option<i64>) -> Result<bool> {
    fail_task_owned(db, id, None, error_text, retry_at)
}

pub fn fail_task_owned(
    db: &Database,
    id: &str,
    worker_id: Option<&str>,
    error_text: &str,
    retry_at: Option<i64>,
) -> Result<bool> {
    validate_text(id, "task id", 200, false)?;
    if let Some(worker) = worker_id {
        validate_text(worker, "worker_id", 200, false)?;
    }
    validate_text(error_text, "error", MAX_ERROR, false)?;
    if let Some(retry_at) = retry_at {
        if retry_at < 0 {
            return Err(error::invalid("retry_at cannot be negative"));
        }
    }
    let ts = now();
    let changed = db.with(|c| {
        c.execute(
            "UPDATE aflyx_task \
             SET state = CASE WHEN attempts >= max_attempts THEN 'failed' ELSE 'pending' END, \
                 error = ?2, lease_until = NULL, \
                 next_run_at = CASE WHEN attempts >= max_attempts THEN 0 ELSE COALESCE(?3, ?4) END, \
                 time_updated = ?4 \
             WHERE id = ?1 AND state = 'running' AND (?5 IS NULL OR worker_id = ?5)",
            params![id, error_text, retry_at, ts, worker_id],
        )
    })?;
    if changed > 0 {
        return Ok(true);
    }
    match get_task(db, id)? {
        None => Err(error::not_found("task not found")),
        Some(task) if task.state != "running" => Err(error::conflict(format!(
            "task is {} and cannot be failed",
            task.state
        ))),
        Some(_) => Err(error::conflict("task is leased by another worker")),
    }
}

/// Reintenta una tarea fallida/cancelada: la devuelve a `pending` con intentos a cero.
pub fn retry_task(db: &Database, id: &str) -> Result<bool> {
    let ts = now();
    db.with(|c| {
        let changed = c.execute(
            "UPDATE aflyx_task SET state = 'pending', attempts = 0, worker_id = NULL, \
             error = NULL, lease_until = NULL, next_run_at = 0, time_updated = ?2 \
             WHERE id = ?1 AND state IN ('failed', 'cancelled')",
            params![id, ts],
        )?;
        Ok(changed > 0)
    })
}

pub fn add_dependency(db: &Database, task_id: &str, depends_on: &str) -> Result<bool> {
    validate_text(task_id, "task id", 200, false)?;
    validate_text(depends_on, "depends_on", 200, false)?;
    if task_id == depends_on {
        return Err(error::invalid("task cannot depend on itself"));
    }
    db.immediate(|c| {
        let task_state: Option<String> = c
            .query_row(
                "SELECT state FROM aflyx_task WHERE id = ?1",
                params![task_id],
                |r| r.get(0),
            )
            .optional()?;
        let Some(task_state) = task_state else {
            return Err(error::not_found("task not found"));
        };
        if task_state != "pending" {
            return Err(error::conflict(format!(
                "dependencies can only change while task is pending (is {task_state})"
            )));
        }
        let dep_exists: Option<i64> = c
            .query_row(
                "SELECT 1 FROM aflyx_task WHERE id = ?1",
                params![depends_on],
                |r| r.get(0),
            )
            .optional()?;
        if dep_exists.is_none() {
            return Err(error::not_found("dependency task not found"));
        }
        let creates_cycle: Option<i64> = c
            .query_row(
                "WITH RECURSIVE reachable(id) AS ( \
                   SELECT depends_on FROM aflyx_task_dependency WHERE task_id = ?1 \
                   UNION \
                   SELECT d.depends_on FROM aflyx_task_dependency d \
                   JOIN reachable r ON d.task_id = r.id \
                 ) SELECT 1 FROM reachable WHERE id = ?2 LIMIT 1",
                params![depends_on, task_id],
                |r| r.get(0),
            )
            .optional()?;
        if creates_cycle.is_some() {
            return Err(error::invalid("dependency would create a cycle"));
        }
        let changed = c.execute(
            "INSERT OR IGNORE INTO aflyx_task_dependency (task_id, depends_on) VALUES (?1, ?2)",
            params![task_id, depends_on],
        )?;
        Ok(changed > 0)
    })
}

pub fn remove_dependency(db: &Database, task_id: &str, depends_on: &str) -> Result<bool> {
    validate_text(task_id, "task id", 200, false)?;
    validate_text(depends_on, "depends_on", 200, false)?;
    db.immediate(|c| {
        let state: Option<String> = c
            .query_row(
                "SELECT state FROM aflyx_task WHERE id = ?1",
                params![task_id],
                |r| r.get(0),
            )
            .optional()?;
        let Some(state) = state else {
            return Err(error::not_found("task not found"));
        };
        if state != "pending" {
            return Err(error::conflict(format!(
                "dependencies can only change while task is pending (is {state})"
            )));
        }
        let changed = c.execute(
            "DELETE FROM aflyx_task_dependency WHERE task_id = ?1 AND depends_on = ?2",
            params![task_id, depends_on],
        )?;
        Ok(changed > 0)
    })
}

pub fn dependencies(db: &Database, task_id: &str) -> Result<Vec<String>> {
    validate_text(task_id, "task id", 200, false)?;
    db.immediate(|c| {
        let exists: Option<i64> = c
            .query_row(
                "SELECT 1 FROM aflyx_task WHERE id = ?1",
                params![task_id],
                |r| r.get(0),
            )
            .optional()?;
        if exists.is_none() {
            return Err(error::not_found("task not found"));
        }
        let mut stmt = c.prepare(
            "SELECT depends_on FROM aflyx_task_dependency WHERE task_id = ?1 ORDER BY depends_on ASC",
        )?;
        let rows = stmt.query_map(params![task_id], |r| r.get::<_, String>(0))?;
        let list = rows.collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(list)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn task_queue_respects_dependencies_and_lease() {
        let db = Database::memory().unwrap();
        let first = create_task(&db, "proj", "first", "", 10, 2).unwrap();
        let second = create_task(&db, "proj", "second", "", 5, 1).unwrap();
        assert!(add_dependency(&db, &second.id, &first.id).unwrap());
        assert_eq!(
            dependencies(&db, &second.id).unwrap(),
            vec![first.id.clone()]
        );

        let claimed = claim_next_task(&db, "w1", 60_000)
            .unwrap()
            .expect("first task");
        assert_eq!(claimed.id, first.id);
        assert_eq!(claimed.state, "running");
        assert!(claim_next_task(&db, "w2", 60_000).unwrap().is_none());

        assert!(complete_task(&db, &first.id, Some("ok")).unwrap());
        let next = claim_next_task(&db, "w1", 60_000)
            .unwrap()
            .expect("second task");
        assert_eq!(next.id, second.id);
        assert!(fail_task(&db, &second.id, "boom", None).unwrap());
        assert_eq!(get_task(&db, &second.id).unwrap().unwrap().state, "failed");
        assert_eq!(list_tasks(&db, "proj", Some("failed")).unwrap().len(), 1);
    }

    #[test]
    fn rejects_cycles_self_dependencies_and_bad_states() {
        let db = Database::memory().unwrap();
        let a = create_task(&db, "p", "a", "", 0, 3).unwrap();
        let b = create_task(&db, "p", "b", "", 0, 3).unwrap();
        let c = create_task(&db, "p", "c", "", 0, 3).unwrap();
        assert!(add_dependency(&db, &a.id, &a.id).is_err());
        assert!(add_dependency(&db, &a.id, "missing").is_err());
        assert!(add_dependency(&db, &b.id, &a.id).unwrap());
        assert!(add_dependency(&db, &c.id, &b.id).unwrap());
        assert!(add_dependency(&db, &a.id, &c.id).is_err());
        assert!(!add_dependency(&db, &b.id, &a.id).unwrap());
        assert!(create_task(&db, "p", "x", "", 0, 0).is_err());
        assert!(create_task(&db, "p", "", "", 0, 1).is_err());
        assert!(claim_next_task(&db, "w", 10).is_err());
        assert!(complete_task(&db, &a.id, None).is_err());
    }

    #[test]
    fn lease_expiry_requeues_or_fails_and_checks_owner() {
        let db = Database::memory().unwrap();
        let task = create_task(&db, "p", "job", "", 0, 2).unwrap();
        let claimed = claim_next_task(&db, "w1", 1_000).unwrap().unwrap();
        assert_eq!(claimed.attempts, 1);
        assert!(complete_task_owned(&db, &task.id, Some("w2"), None).is_err());
        assert!(fail_task_owned(&db, &task.id, Some("w2"), "no", None).is_err());
        // Forzar vencimiento del lease.
        db.with(|c| {
            c.execute(
                "UPDATE aflyx_task SET lease_until = 1, time_updated = 1 WHERE id = ?1",
                params![task.id],
            )
        })
        .unwrap();
        let reclaimed = claim_next_task(&db, "w2", 1_000).unwrap().unwrap();
        assert_eq!(reclaimed.id, task.id);
        assert_eq!(reclaimed.attempts, 2);
        assert_eq!(reclaimed.worker_id.as_deref(), Some("w2"));
        // Al agotar intentos y vencer el lease, falla en vez de quedar colgada.
        db.with(|c| {
            c.execute(
                "UPDATE aflyx_task SET lease_until = 1 WHERE id = ?1",
                params![task.id],
            )
        })
        .unwrap();
        assert!(claim_next_task(&db, "w3", 1_000).unwrap().is_none());
        let failed = get_task(&db, &task.id).unwrap().unwrap();
        assert_eq!(failed.state, "failed");
        assert!(failed.error.unwrap().contains("max attempts"));
    }

    #[test]
    fn legacy_task_adapter_uses_vendor_rows_dependencies_budget_and_heartbeat() {
        let db = Database::memory().unwrap();
        let dependency = create_task(&db, "project", "dependency", "", 0, 3).unwrap();
        let task = create_task_with_options(
            &db,
            "project",
            "legacy task",
            "description",
            7,
            4,
            12.5,
            std::slice::from_ref(&dependency.id),
        )
        .unwrap();
        assert_eq!(task.budget_usd, 12.5);
        assert_eq!(
            dependencies(&db, &task.id).unwrap(),
            vec![dependency.id.clone()]
        );
        assert_eq!(list_all_tasks(&db, None).unwrap().len(), 2);

        assert!(
            create_task_with_options(
                &db,
                "project",
                "invalid",
                "",
                0,
                3,
                0.0,
                &["missing".to_string()]
            )
            .is_err()
        );
        assert_eq!(list_all_tasks(&db, None).unwrap().len(), 2);

        // Complete the prerequisite so the dependent task becomes claimable.
        claim_next_task(&db, "worker", 60_000).unwrap().unwrap();
        complete_task(&db, &dependency.id, Some("done")).unwrap();
        let claimed = claim_next_task(&db, "worker", 60_000).unwrap().unwrap();
        assert_eq!(claimed.id, task.id);
        assert!(!heartbeat_task(&db, &task.id, "other-worker", 90_000).unwrap());
        assert!(heartbeat_task(&db, &task.id, "worker", 90_000).unwrap());
        assert!(
            get_task(&db, &task.id)
                .unwrap()
                .unwrap()
                .lease_until
                .unwrap()
                > now()
        );
    }

    #[test]
    fn fail_with_retry_redelivers_until_max_attempts() {
        let db = Database::memory().unwrap();
        let task = create_task(&db, "p", "retry", "", 0, 1).unwrap();
        claim_next_task(&db, "w", 60_000).unwrap().unwrap();
        assert!(fail_task(&db, &task.id, "boom", Some(0)).unwrap());
        let failed = get_task(&db, &task.id).unwrap().unwrap();
        assert_eq!(failed.state, "failed");
        assert_eq!(failed.attempts, 1);
    }
}
