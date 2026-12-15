//! Cola de tareas local portada a la base del vendor.

use aflyx_storage::Database;
use anyhow::{Context, Result};
use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};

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

fn now() -> i64 {
    aflyx_schema::id::now_ms() as i64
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
        max_attempts: max_attempts.max(1),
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
    })
    .context("crear tarea")?;
    Ok(task)
}

pub fn get_task(db: &Database, id: &str) -> Result<Option<Task>> {
    db.with(|c| {
        c.query_row(
            &format!("SELECT {TASK_COLS} FROM aflyx_task WHERE id = ?1"),
            params![id],
            task_from_row,
        )
        .optional()
    })
    .context("leer tarea")
}

pub fn list_tasks(db: &Database, project_id: &str, state: Option<&str>) -> Result<Vec<Task>> {
    db.with(|c| {
        let mut stmt = c.prepare(&format!(
            "SELECT {TASK_COLS} FROM aflyx_task \
             WHERE project_id = ?1 AND (?2 IS NULL OR state = ?2) \
             ORDER BY priority DESC, time_created ASC, id ASC"
        ))?;
        let rows = stmt.query_map(params![project_id, state], task_from_row)?;
        rows.collect::<rusqlite::Result<Vec<_>>>()
    })
    .context("listar tareas")
}

/// Reclama la siguiente tarea lista para un worker. Respeta dependencias pendientes.
pub fn claim_next_task(db: &Database, worker_id: &str, lease_ms: i64) -> Result<Option<Task>> {
    let ts = now();
    let lease_until = ts.saturating_add(lease_ms.max(1_000));
    let id: Option<String> = db.with(|c| {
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
        if let Some(id) = &candidate {
            c.execute(
                "UPDATE aflyx_task SET state = 'running', worker_id = ?2, attempts = attempts + 1, \
                 lease_until = ?3, error = NULL, time_updated = ?1 WHERE id = ?4 AND state IN ('pending','running')",
                params![ts, worker_id, lease_until, id.as_str()],
            )?;
        }
        Ok(candidate)
    })?;
    match id {
        Some(id) => get_task(db, &id),
        None => Ok(None),
    }
}

pub fn complete_task(db: &Database, id: &str, output: Option<&str>) -> Result<bool> {
    let changed = db.with(|c| {
        c.execute(
            "UPDATE aflyx_task SET state = 'done', output = ?2, error = NULL, lease_until = NULL, \
             time_updated = ?3 WHERE id = ?1",
            params![id, output, now()],
        )
    })?;
    Ok(changed > 0)
}

pub fn fail_task(db: &Database, id: &str, error: &str, retry_at: Option<i64>) -> Result<bool> {
    let ts = now();
    let changed = db.with(|c| {
        if let Some(retry_at) = retry_at {
            c.execute(
                "UPDATE aflyx_task SET state = CASE WHEN attempts >= max_attempts THEN 'failed' ELSE 'pending' END, \
                 error = ?2, lease_until = NULL, next_run_at = ?3, time_updated = ?4 WHERE id = ?1",
                params![id, error, retry_at, ts],
            )
        } else {
            c.execute(
                "UPDATE aflyx_task SET state = 'failed', error = ?2, lease_until = NULL, time_updated = ?3 WHERE id = ?1",
                params![id, error, ts],
            )
        }
    })?;
    Ok(changed > 0)
}

pub fn add_dependency(db: &Database, task_id: &str, depends_on: &str) -> Result<bool> {
    let changed = db.with(|c| {
        c.execute(
            "INSERT OR IGNORE INTO aflyx_task_dependency (task_id, depends_on) VALUES (?1, ?2)",
            params![task_id, depends_on],
        )
    })?;
    Ok(changed > 0)
}

pub fn remove_dependency(db: &Database, task_id: &str, depends_on: &str) -> Result<bool> {
    let changed = db.with(|c| {
        c.execute(
            "DELETE FROM aflyx_task_dependency WHERE task_id = ?1 AND depends_on = ?2",
            params![task_id, depends_on],
        )
    })?;
    Ok(changed > 0)
}

pub fn dependencies(db: &Database, task_id: &str) -> Result<Vec<String>> {
    db.with(|c| {
        let mut stmt = c.prepare(
            "SELECT depends_on FROM aflyx_task_dependency WHERE task_id = ?1 ORDER BY depends_on ASC",
        )?;
        let rows = stmt.query_map(params![task_id], |r| r.get::<_, String>(0))?;
        rows.collect::<rusqlite::Result<Vec<_>>>()
    })
    .context("leer dependencias de tarea")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn task_queue_respects_dependencies_and_lease() {
        let db = Database::memory().unwrap();
        let first = create_task(&db, "proj", "first", "", 10, 2).unwrap();
        let second = create_task(&db, "proj", "second", "", 5, 2).unwrap();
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
        assert!(remove_dependency(&db, &second.id, &first.id).unwrap());
    }
}
