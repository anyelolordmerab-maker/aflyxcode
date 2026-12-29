use crate::{
    automation::AutomationSpec,
    models::{ChatResponse, Message},
    orchestrator::TaskSpec,
};
use rusqlite::{Connection, OptionalExtension, params};
use std::{
    path::Path,
    sync::{Arc, Mutex},
};
use uuid::Uuid;

#[derive(Clone)]
pub struct Store {
    conn: Arc<Mutex<Connection>>,
}
#[derive(Clone, Debug, serde::Serialize)]
pub struct TaskRecord {
    pub id: String,
    pub project_id: String,
    pub title: String,
    pub description: String,
    pub state: String,
    pub priority: i32,
    pub worker_id: Option<String>,
    pub attempts: u32,
    pub max_attempts: u32,
    pub budget_usd: f64,
    pub output: Option<String>,
    pub error: Option<String>,
}
#[derive(Clone, Debug)]
pub struct StoredJob {
    pub id: String,
    pub spec: AutomationSpec,
}

fn task_from_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<TaskRecord> {
    Ok(TaskRecord {
        id: r.get(0)?,
        project_id: r.get(1)?,
        title: r.get(2)?,
        description: r.get(3)?,
        state: r.get(4)?,
        priority: r.get(5)?,
        worker_id: r.get(6)?,
        attempts: r.get(7)?,
        max_attempts: r.get(8)?,
        budget_usd: r.get(9)?,
        output: r.get(10)?,
        error: r.get(11)?,
    })
}

impl Store {
    pub fn open(path: &Path) -> anyhow::Result<Self> {
        if let Some(p) = path.parent() {
            std::fs::create_dir_all(p)?;
            // Best effort: on Linux CI the database may live directly in a shared
            // directory such as /tmp, which is owned by root and cannot be chmod'ed.
            // The database file itself is still restricted below.
            let _ = restrict_permissions(p, 0o700);
        }
        let conn = Connection::open(path)?;
        restrict_permissions(path, 0o600)?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        // The WAL sidecars inherit the (possibly wider) umask, so tighten them too.
        for suffix in ["", "-wal", "-shm"] {
            let mut sidecar = path.as_os_str().to_os_string();
            sidecar.push(suffix);
            restrict_permissions(Path::new(&sidecar), 0o600)?;
        }
        conn.pragma_update(None, "foreign_keys", "ON")?;
        conn.execute_batch("PRAGMA busy_timeout=5000;
            CREATE TABLE IF NOT EXISTS events(id TEXT PRIMARY KEY, ts INTEGER NOT NULL, kind TEXT NOT NULL, payload TEXT NOT NULL);
            CREATE TABLE IF NOT EXISTS sessions(id TEXT PRIMARY KEY, created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL);
            CREATE TABLE IF NOT EXISTS messages(id TEXT PRIMARY KEY, session_id TEXT NOT NULL, role TEXT NOT NULL, content TEXT NOT NULL, created_at INTEGER NOT NULL, FOREIGN KEY(session_id) REFERENCES sessions(id));
            CREATE INDEX IF NOT EXISTS idx_messages_session ON messages(session_id, created_at);
            CREATE TABLE IF NOT EXISTS usage(id TEXT PRIMARY KEY, provider TEXT NOT NULL, input_tokens INTEGER NOT NULL, output_tokens INTEGER NOT NULL, cost_usd REAL NOT NULL, created_at INTEGER NOT NULL);
            CREATE TABLE IF NOT EXISTS budget_reservations(id TEXT PRIMARY KEY, amount_usd REAL NOT NULL, created_at INTEGER NOT NULL);
            CREATE TABLE IF NOT EXISTS automations(id TEXT PRIMARY KEY, spec TEXT NOT NULL, approved INTEGER NOT NULL, enabled INTEGER NOT NULL, next_run_at INTEGER NOT NULL, created_at INTEGER NOT NULL, last_error TEXT);
            CREATE INDEX IF NOT EXISTS idx_automations_due ON automations(enabled, approved, next_run_at);
            CREATE TABLE IF NOT EXISTS automation_runs(id TEXT PRIMARY KEY, automation_id TEXT NOT NULL, started_at INTEGER NOT NULL, finished_at INTEGER, exit_code INTEGER, stdout TEXT, stderr TEXT, FOREIGN KEY(automation_id) REFERENCES automations(id));
            CREATE TABLE IF NOT EXISTS tasks(id TEXT PRIMARY KEY, project_id TEXT NOT NULL, title TEXT NOT NULL, description TEXT NOT NULL, state TEXT NOT NULL, priority INTEGER NOT NULL, worker_id TEXT, attempts INTEGER NOT NULL, max_attempts INTEGER NOT NULL, budget_usd REAL NOT NULL, output TEXT, error TEXT, lease_until INTEGER, next_run_at INTEGER NOT NULL, created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL);
            CREATE TABLE IF NOT EXISTS task_dependencies(task_id TEXT NOT NULL, depends_on TEXT NOT NULL, PRIMARY KEY(task_id,depends_on), FOREIGN KEY(task_id) REFERENCES tasks(id), FOREIGN KEY(depends_on) REFERENCES tasks(id));
            CREATE INDEX IF NOT EXISTS idx_tasks_ready ON tasks(state,next_run_at,priority DESC,created_at);
            CREATE TABLE IF NOT EXISTS memories(id TEXT PRIMARY KEY, scope TEXT NOT NULL, scope_id TEXT NOT NULL, kind TEXT NOT NULL, content TEXT NOT NULL, source TEXT NOT NULL, confidence REAL NOT NULL, created_at INTEGER NOT NULL, expires_at INTEGER, superseded_by TEXT, forgotten_at INTEGER);
            CREATE INDEX IF NOT EXISTS idx_memories_scope ON memories(scope,scope_id,created_at DESC);
            CREATE INDEX IF NOT EXISTS idx_memories_expiry ON memories(expires_at);
            CREATE VIRTUAL TABLE IF NOT EXISTS messages_fts USING fts5(content,session_id,role,content='messages',content_rowid='rowid');
            CREATE TRIGGER IF NOT EXISTS messages_fts_insert AFTER INSERT ON messages BEGIN INSERT INTO messages_fts(rowid,content,session_id,role) VALUES(new.rowid,new.content,new.session_id,new.role); END;
            CREATE TRIGGER IF NOT EXISTS messages_fts_delete AFTER DELETE ON messages BEGIN DELETE FROM messages_fts WHERE rowid=old.rowid; END;
            CREATE TRIGGER IF NOT EXISTS messages_fts_update AFTER UPDATE ON messages BEGIN DELETE FROM messages_fts WHERE rowid=old.rowid; INSERT INTO messages_fts(rowid,content,session_id,role) VALUES(new.rowid,new.content,new.session_id,new.role); END;
            CREATE VIRTUAL TABLE IF NOT EXISTS memories_fts USING fts5(content,scope,scope_id,content='memories',content_rowid='rowid');
            CREATE TRIGGER IF NOT EXISTS memories_fts_insert AFTER INSERT ON memories BEGIN INSERT INTO memories_fts(rowid,content,scope,scope_id) VALUES(new.rowid,new.content,new.scope,new.scope_id); END;
            CREATE TRIGGER IF NOT EXISTS memories_fts_delete AFTER DELETE ON memories BEGIN INSERT INTO memories_fts(memories_fts,rowid,content,scope,scope_id) VALUES('delete',old.rowid,old.content,old.scope,old.scope_id); END;
            CREATE TRIGGER IF NOT EXISTS memories_fts_update AFTER UPDATE ON memories BEGIN INSERT INTO memories_fts(memories_fts,rowid,content,scope,scope_id) VALUES('delete',old.rowid,old.content,old.scope,old.scope_id); INSERT INTO memories_fts(rowid,content,scope,scope_id) VALUES(new.rowid,new.content,new.scope,new.scope_id); END;
            CREATE TABLE IF NOT EXISTS local_workflows(id TEXT PRIMARY KEY, spec TEXT NOT NULL, approved INTEGER NOT NULL DEFAULT 0, enabled INTEGER NOT NULL DEFAULT 0, next_run_at INTEGER NOT NULL DEFAULT 0, trigger_state TEXT, created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL);
            CREATE TABLE IF NOT EXISTS local_workflow_runs(id TEXT PRIMARY KEY, workflow_id TEXT NOT NULL, started_at INTEGER NOT NULL, finished_at INTEGER, success INTEGER, result_json TEXT, error TEXT, FOREIGN KEY(workflow_id) REFERENCES local_workflows(id));
            CREATE TABLE IF NOT EXISTS artifacts(id TEXT PRIMARY KEY, name TEXT NOT NULL, content TEXT NOT NULL, created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL);
            CREATE TABLE IF NOT EXISTS jobs(id TEXT PRIMARY KEY, status TEXT NOT NULL, payload TEXT NOT NULL, created_at INTEGER NOT NULL);
            CREATE TABLE IF NOT EXISTS machines(name TEXT PRIMARY KEY, status TEXT NOT NULL, created_at INTEGER NOT NULL);
            CREATE TABLE IF NOT EXISTS push_state(id TEXT PRIMARY KEY CHECK(id='global'), settings TEXT NOT NULL, updated_at INTEGER NOT NULL);
            CREATE TABLE IF NOT EXISTS space_state(id TEXT PRIMARY KEY CHECK(id='global'), content TEXT NOT NULL, subscribed INTEGER NOT NULL DEFAULT 0, updated_at INTEGER NOT NULL);
            CREATE TABLE IF NOT EXISTS projects(id TEXT PRIMARY KEY, name TEXT NOT NULL, path TEXT NOT NULL, status TEXT NOT NULL DEFAULT 'active', created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL);
            CREATE TABLE IF NOT EXISTS credentials(id TEXT PRIMARY KEY, provider TEXT NOT NULL, source TEXT NOT NULL, status TEXT NOT NULL DEFAULT 'inactive', created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL);
            CREATE TABLE IF NOT EXISTS session_meta(session_id TEXT NOT NULL, key TEXT NOT NULL, value TEXT NOT NULL, updated_at INTEGER NOT NULL, PRIMARY KEY(session_id,key));
            CREATE TABLE IF NOT EXISTS session_inbox(id TEXT PRIMARY KEY, session_id TEXT NOT NULL, status TEXT NOT NULL, payload TEXT NOT NULL, created_at INTEGER NOT NULL);
            CREATE TABLE IF NOT EXISTS session_forms(id TEXT PRIMARY KEY, session_id TEXT NOT NULL, status TEXT NOT NULL, payload TEXT NOT NULL, created_at INTEGER NOT NULL);
            CREATE TABLE IF NOT EXISTS session_permissions(id TEXT PRIMARY KEY, session_id TEXT NOT NULL, status TEXT NOT NULL, payload TEXT NOT NULL, created_at INTEGER NOT NULL);
            CREATE TABLE IF NOT EXISTS session_instructions(session_id TEXT NOT NULL, key TEXT NOT NULL, value TEXT NOT NULL, updated_at INTEGER NOT NULL, PRIMARY KEY(session_id,key));
            CREATE TABLE IF NOT EXISTS session_environment(session_id TEXT PRIMARY KEY, value TEXT NOT NULL, updated_at INTEGER NOT NULL);
            CREATE TABLE IF NOT EXISTS runtime_lock(id TEXT PRIMARY KEY CHECK(id='global'), owner TEXT NOT NULL, acquired_at INTEGER NOT NULL);
            CREATE INDEX IF NOT EXISTS idx_local_workflow_runs ON local_workflow_runs(workflow_id,started_at DESC);")?;
        let has_next_run: bool = conn.query_row("SELECT EXISTS(SELECT 1 FROM pragma_table_info('local_workflows') WHERE name='next_run_at')", [], |r| r.get(0))?;
        if !has_next_run {
            conn.execute(
                "ALTER TABLE local_workflows ADD COLUMN next_run_at INTEGER NOT NULL DEFAULT 0",
                [],
            )?;
        }
        let has_trigger_state: bool = conn.query_row("SELECT EXISTS(SELECT 1 FROM pragma_table_info('local_workflows') WHERE name='trigger_state')", [], |r| r.get(0))?;
        if !has_trigger_state {
            conn.execute(
                "ALTER TABLE local_workflows ADD COLUMN trigger_state TEXT",
                [],
            )?;
        }
        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
        })
    }
    pub fn event(&self, kind: &str, payload: &str) -> anyhow::Result<()> {
        let c = self
            .conn
            .lock()
            .map_err(|_| anyhow::anyhow!("database mutex poisoned"))?;
        c.execute(
            "INSERT INTO events(id,ts,kind,payload) VALUES(?1,unixepoch(),?2,?3)",
            params![Uuid::new_v4().to_string(), kind, payload],
        )?;
        Ok(())
    }
    /// Journal an event without failing the operation: callers use this only
    /// after the state change was committed, so a journal error is logged, not
    /// propagated.
    fn event_best_effort(&self, kind: &str, payload: &str) {
        if let Err(e) = self.event(kind, payload) {
            tracing::warn!(kind, error = %e, "failed to append event");
        }
    }
    /// Read a bounded, durable event-journal page using SQLite rowid as a monotonic cursor.
    pub fn list_events_since(
        &self,
        after: i64,
        limit: u32,
    ) -> anyhow::Result<Vec<serde_json::Value>> {
        let c = self
            .conn
            .lock()
            .map_err(|_| anyhow::anyhow!("database mutex poisoned"))?;
        let mut q = c.prepare(
            "SELECT rowid,ts,kind,payload FROM events WHERE rowid>?1 ORDER BY rowid ASC LIMIT ?2",
        )?;
        let rows = q.query_map(params![after.max(0), limit.clamp(1, 500)], |r| {
            Ok(serde_json::json!({"cursor":r.get::<_,i64>(0)?,"timestamp":r.get::<_,i64>(1)?,"kind":r.get::<_,String>(2)?,"payload":r.get::<_,String>(3)?}))
        })?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }

    fn set_meta(&self, session: &str, key: &str, value: &str) -> anyhow::Result<()> {
        let c = self
            .conn
            .lock()
            .map_err(|_| anyhow::anyhow!("database mutex poisoned"))?;
        c.execute(
            "INSERT INTO session_meta(session_id,key,value,updated_at) VALUES(?1,?2,?3,unixepoch())
             ON CONFLICT(session_id,key) DO UPDATE SET value=excluded.value, updated_at=unixepoch()",
            params![session, key, value],
        )?;
        Ok(())
    }

    #[allow(dead_code)] // API de sesión: se usa desde handlers y tests según el grupo.
    fn get_meta(&self, session: &str, key: &str) -> anyhow::Result<Option<String>> {
        let c = self
            .conn
            .lock()
            .map_err(|_| anyhow::anyhow!("database mutex poisoned"))?;
        c.query_row(
            "SELECT value FROM session_meta WHERE session_id=?1 AND key=?2",
            params![session, key],
            |row| row.get(0),
        )
        .optional()
        .map_err(Into::into)
    }

    pub fn update_session(
        &self,
        session: &str,
        patch: &serde_json::Value,
    ) -> anyhow::Result<serde_json::Value> {
        let Some(table) = patch.as_object() else {
            anyhow::bail!("update payload must be an object")
        };
        for (key, value) in table {
            self.set_meta(session, key, &value.to_string())?;
        }
        self.event_best_effort(
            "session.updated",
            &serde_json::json!({"session_id":session}).to_string(),
        );
        Ok(serde_json::json!({"id":session,"updated":table.len()}))
    }

    pub fn session_env(&self, session: &str) -> anyhow::Result<serde_json::Value> {
        let c = self
            .conn
            .lock()
            .map_err(|_| anyhow::anyhow!("database mutex poisoned"))?;
        let raw: Option<String> = c
            .query_row(
                "SELECT value FROM session_environment WHERE session_id=?1",
                [session],
                |row| row.get(0),
            )
            .optional()?;
        Ok(raw
            .and_then(|raw| serde_json::from_str(&raw).ok())
            .unwrap_or(serde_json::json!({})))
    }

    pub fn set_session_env(&self, session: &str, value: &serde_json::Value) -> anyhow::Result<()> {
        let c = self
            .conn
            .lock()
            .map_err(|_| anyhow::anyhow!("database mutex poisoned"))?;
        c.execute(
            "INSERT INTO session_environment(session_id,value,updated_at) VALUES(?1,?2,unixepoch())
             ON CONFLICT(session_id) DO UPDATE SET value=excluded.value, updated_at=unixepoch()",
            params![session, value.to_string()],
        )?;
        Ok(())
    }

    pub fn instruction_entries(&self, session: &str) -> anyhow::Result<Vec<serde_json::Value>> {
        let c = self
            .conn
            .lock()
            .map_err(|_| anyhow::anyhow!("database mutex poisoned"))?;
        let mut stmt = c.prepare(
            "SELECT key,value FROM session_instructions WHERE session_id=?1 ORDER BY key",
        )?;
        let rows = stmt.query_map([session], |row| {
            Ok(serde_json::json!({"key":row.get::<_,String>(0)?,"value":row.get::<_,String>(1)?}))
        })?;
        rows.collect::<std::result::Result<Vec<_>, _>>()
            .map_err(Into::into)
    }

    pub fn put_instruction(&self, session: &str, key: &str, value: &str) -> anyhow::Result<()> {
        let c = self
            .conn
            .lock()
            .map_err(|_| anyhow::anyhow!("database mutex poisoned"))?;
        c.execute(
            "INSERT INTO session_instructions(session_id,key,value,updated_at) VALUES(?1,?2,?3,unixepoch())
             ON CONFLICT(session_id,key) DO UPDATE SET value=excluded.value, updated_at=unixepoch()",
            params![session,key,value],
        )?;
        Ok(())
    }

    pub fn remove_instruction(&self, session: &str, key: &str) -> anyhow::Result<bool> {
        let c = self
            .conn
            .lock()
            .map_err(|_| anyhow::anyhow!("database mutex poisoned"))?;
        Ok(c.execute(
            "DELETE FROM session_instructions WHERE session_id=?1 AND key=?2",
            params![session, key],
        )? > 0)
    }

    pub fn add_inbox(&self, session: &str, payload: &serde_json::Value) -> anyhow::Result<String> {
        let id = Uuid::new_v4().to_string();
        let c = self
            .conn
            .lock()
            .map_err(|_| anyhow::anyhow!("database mutex poisoned"))?;
        c.execute(
            "INSERT INTO session_inbox(id,session_id,status,payload,created_at) VALUES(?1,?2,'pending',?3,unixepoch())",
            params![id,session,payload.to_string()],
        )?;
        Ok(id)
    }

    pub fn inbox(&self, session: &str) -> anyhow::Result<Vec<serde_json::Value>> {
        let c = self
            .conn
            .lock()
            .map_err(|_| anyhow::anyhow!("database mutex poisoned"))?;
        let mut stmt = c.prepare(
            "SELECT id,status,payload FROM session_inbox WHERE session_id=?1 ORDER BY created_at",
        )?;
        let rows = stmt.query_map([session], |row| {
            let payload: String = row.get(2)?;
            Ok(serde_json::json!({"id":row.get::<_,String>(0)?,"status":row.get::<_,String>(1)?,"payload":serde_json::from_str::<serde_json::Value>(&payload).unwrap_or(serde_json::Value::Null)}))
        })?;
        rows.collect::<std::result::Result<Vec<_>, _>>()
            .map_err(Into::into)
    }

    pub fn cancel_inbox(&self, session: &str, id: &str) -> anyhow::Result<bool> {
        let c = self
            .conn
            .lock()
            .map_err(|_| anyhow::anyhow!("database mutex poisoned"))?;
        Ok(c.execute(
            "DELETE FROM session_inbox WHERE session_id=?1 AND id=?2",
            params![session, id],
        )? > 0)
    }

    pub fn update_inbox(
        &self,
        session: &str,
        id: &str,
        patch: &serde_json::Value,
    ) -> anyhow::Result<bool> {
        let c = self
            .conn
            .lock()
            .map_err(|_| anyhow::anyhow!("database mutex poisoned"))?;
        Ok(c.execute(
            "UPDATE session_inbox SET payload=?3 WHERE session_id=?1 AND id=?2",
            params![session, id, patch.to_string()],
        )? > 0)
    }

    pub fn add_form(&self, session: &str, payload: &serde_json::Value) -> anyhow::Result<String> {
        let id = Uuid::new_v4().to_string();
        let c = self
            .conn
            .lock()
            .map_err(|_| anyhow::anyhow!("database mutex poisoned"))?;
        c.execute("INSERT INTO session_forms(id,session_id,status,payload,created_at) VALUES(?1,?2,'open',?3,unixepoch())", params![id,session,payload.to_string()])?;
        Ok(id)
    }

    pub fn forms(&self, session: &str) -> anyhow::Result<Vec<serde_json::Value>> {
        let c = self
            .conn
            .lock()
            .map_err(|_| anyhow::anyhow!("database mutex poisoned"))?;
        let mut stmt = c.prepare(
            "SELECT id,status,payload FROM session_forms WHERE session_id=?1 ORDER BY created_at",
        )?;
        let rows = stmt.query_map([session], |row| {
            let payload: String = row.get(2)?;
            Ok(serde_json::json!({"id":row.get::<_,String>(0)?,"status":row.get::<_,String>(1)?,"payload":serde_json::from_str::<serde_json::Value>(&payload).unwrap_or(serde_json::Value::Null)}))
        })?;
        rows.collect::<std::result::Result<Vec<_>, _>>()
            .map_err(Into::into)
    }

    #[allow(dead_code)] // Parte de la API de sesión; se usa desde handlers y tests.
    pub fn get_form(&self, session: &str, id: &str) -> anyhow::Result<Option<serde_json::Value>> {
        let c = self
            .conn
            .lock()
            .map_err(|_| anyhow::anyhow!("database mutex poisoned"))?;
        let raw: Option<String> = c
            .query_row(
                "SELECT payload FROM session_forms WHERE session_id=?1 AND id=?2",
                params![session, id],
                |row| row.get(0),
            )
            .optional()?;
        Ok(raw.and_then(|raw| {
            serde_json::from_str::<serde_json::Value>(&raw)
                .ok()
                .map(|value| {
                    let mut object = serde_json::Map::new();
                    object.insert("id".into(), serde_json::Value::String(id.to_string()));
                    object.insert("payload".into(), value);
                    serde_json::Value::Object(object)
                })
        }))
    }

    #[allow(dead_code)] // Parte de la API de sesión; se usa desde handlers y tests.
    pub fn cancel_form(&self, session: &str, id: &str) -> anyhow::Result<bool> {
        let c = self
            .conn
            .lock()
            .map_err(|_| anyhow::anyhow!("database mutex poisoned"))?;
        Ok(c.execute(
            "DELETE FROM session_forms WHERE session_id=?1 AND id=?2",
            params![session, id],
        )? > 0)
    }

    #[allow(dead_code)] // Parte de la API de sesión; se usa desde handlers y tests.
    pub fn reply_form(
        &self,
        session: &str,
        id: &str,
        answer: &serde_json::Value,
    ) -> anyhow::Result<bool> {
        let c = self
            .conn
            .lock()
            .map_err(|_| anyhow::anyhow!("database mutex poisoned"))?;
        Ok(c.execute(
            "UPDATE session_forms SET status='answered', payload=?3 WHERE session_id=?1 AND id=?2",
            params![session, id, answer.to_string()],
        )? > 0)
    }

    pub fn add_permission(
        &self,
        session: &str,
        payload: &serde_json::Value,
    ) -> anyhow::Result<String> {
        let id = Uuid::new_v4().to_string();
        let c = self
            .conn
            .lock()
            .map_err(|_| anyhow::anyhow!("database mutex poisoned"))?;
        c.execute("INSERT INTO session_permissions(id,session_id,status,payload,created_at) VALUES(?1,?2,'pending',?3,unixepoch())", params![id,session,payload.to_string()])?;
        Ok(id)
    }

    pub fn permissions(&self, session: &str) -> anyhow::Result<Vec<serde_json::Value>> {
        let c = self
            .conn
            .lock()
            .map_err(|_| anyhow::anyhow!("database mutex poisoned"))?;
        let mut stmt = c.prepare("SELECT id,status,payload FROM session_permissions WHERE session_id=?1 ORDER BY created_at")?;
        let rows = stmt.query_map([session], |row| {
            let payload: String = row.get(2)?;
            Ok(serde_json::json!({"id":row.get::<_,String>(0)?,"status":row.get::<_,String>(1)?,"payload":serde_json::from_str::<serde_json::Value>(&payload).unwrap_or(serde_json::Value::Null)}))
        })?;
        rows.collect::<std::result::Result<Vec<_>, _>>()
            .map_err(Into::into)
    }

    pub fn get_permission(
        &self,
        session: &str,
        id: &str,
    ) -> anyhow::Result<Option<serde_json::Value>> {
        let c = self
            .conn
            .lock()
            .map_err(|_| anyhow::anyhow!("database mutex poisoned"))?;
        let row: Option<(String, String)> = c
            .query_row(
                "SELECT status,payload FROM session_permissions WHERE session_id=?1 AND id=?2",
                params![session, id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        Ok(row.map(|(status,payload)| serde_json::json!({"id":id,"status":status,"payload":serde_json::from_str::<serde_json::Value>(&payload).unwrap_or(serde_json::Value::Null)})))
    }

    pub fn reply_permission(
        &self,
        session: &str,
        id: &str,
        reply: &serde_json::Value,
    ) -> anyhow::Result<bool> {
        let status = reply
            .get("reply")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("deny");
        let c = self
            .conn
            .lock()
            .map_err(|_| anyhow::anyhow!("database mutex poisoned"))?;
        Ok(c.execute(
            "UPDATE session_permissions SET status=?3, payload=?4 WHERE session_id=?1 AND id=?2",
            params![session, id, status, reply.to_string()],
        )? > 0)
    }

    #[allow(dead_code)] // Parte de la API de sesión; se usa desde handlers y tests.
    pub fn get_message(
        &self,
        session: &str,
        id: &str,
    ) -> anyhow::Result<Option<serde_json::Value>> {
        let c = self
            .conn
            .lock()
            .map_err(|_| anyhow::anyhow!("database mutex poisoned"))?;
        let row: Option<(String, String, String)> = c
            .query_row(
                "SELECT role,content,created_at FROM messages WHERE session_id=?1 AND id=?2",
                params![session, id],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .optional()?;
        Ok(row.map(|(role,content,created_at)| serde_json::json!({"id":id,"role":role,"content":content,"createdAt":created_at})))
    }

    pub fn create_session(&self, id: &str) -> anyhow::Result<serde_json::Value> {
        let c = self
            .conn
            .lock()
            .map_err(|_| anyhow::anyhow!("database mutex poisoned"))?;
        c.execute(
            "INSERT INTO sessions(id,created_at,updated_at) VALUES(?1,unixepoch(),unixepoch()) ON CONFLICT(id) DO NOTHING",
            [id],
        )?;
        Ok(serde_json::json!({"id":id,"createdAt":0,"updatedAt":0}))
    }

    pub fn session_exists(&self, session: &str) -> bool {
        self.conn
            .lock()
            .ok()
            .and_then(|c| {
                c.query_row("SELECT 1 FROM sessions WHERE id=?1", [session], |_| Ok(()))
                    .ok()
            })
            .is_some()
    }

    pub fn append_message(&self, session: &str, role: &str, content: &str) -> anyhow::Result<()> {
        let c = self
            .conn
            .lock()
            .map_err(|_| anyhow::anyhow!("database mutex poisoned"))?;
        c.execute(
            "INSERT INTO messages(id,session_id,role,content,created_at) VALUES(?1,?2,?3,?4,unixepoch())",
            rusqlite::params![uuid::Uuid::new_v4().to_string(), session, role, content],
        )?;
        c.execute(
            "UPDATE sessions SET updated_at=unixepoch() WHERE id=?1",
            [session],
        )?;
        Ok(())
    }

    pub fn fork_session(&self, source: &str, target: &str) -> anyhow::Result<usize> {
        let c = self
            .conn
            .lock()
            .map_err(|_| anyhow::anyhow!("database mutex poisoned"))?;
        c.execute(
            "INSERT INTO sessions(id,created_at,updated_at) SELECT ?1,unixepoch(),unixepoch() WHERE EXISTS(SELECT 1 FROM sessions WHERE id=?2)",
            rusqlite::params![target, source],
        )?;
        let copied = c.execute(
            "INSERT INTO messages(id,session_id,role,content,created_at)
             SELECT hex(randomblob(16)), ?1, role, content, unixepoch() FROM messages WHERE session_id=?2",
            rusqlite::params![target, source],
        )?;
        Ok(copied)
    }

    pub fn list_sessions(&self, limit: u32) -> anyhow::Result<Vec<serde_json::Value>> {
        let mut sessions: Vec<serde_json::Value> = {
            let c = self
                .conn
                .lock()
                .map_err(|_| anyhow::anyhow!("database mutex poisoned"))?;
            let mut stmt = c.prepare(
                "SELECT id, created_at, updated_at FROM sessions ORDER BY updated_at DESC LIMIT ?1",
            )?;
            let rows = stmt.query_map([limit], |row| {
                Ok(serde_json::json!({
                    "id": row.get::<_, String>(0)?,
                    "createdAt": row.get::<_, i64>(1)?,
                    "updatedAt": row.get::<_, i64>(2)?,
                }))
            })?;
            rows.collect::<std::result::Result<Vec<_>, _>>()?
        };
        for session in &mut sessions {
            if let Some(id) = session.get("id").and_then(|v| v.as_str()) {
                if let Ok(metadata) = self.session_metadata(id) {
                    if let Some(object) = session.as_object_mut() {
                        object.insert("metadata".into(), metadata);
                    }
                }
            }
        }
        Ok(sessions)
    }

    pub fn session_metadata(&self, session: &str) -> anyhow::Result<serde_json::Value> {
        let c = self
            .conn
            .lock()
            .map_err(|_| anyhow::anyhow!("database mutex poisoned"))?;
        let mut stmt =
            c.prepare("SELECT key,value FROM session_meta WHERE session_id=?1 ORDER BY key")?;
        let rows = stmt.query_map([session], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })?;
        let mut map = serde_json::Map::new();
        for row in rows {
            let (key, value) = row?;
            map.insert(
                key,
                serde_json::from_str(&value).unwrap_or(serde_json::Value::String(value)),
            );
        }
        Ok(serde_json::Value::Object(map))
    }

    /// Búsqueda híbrida de sesiones (FTS5 + LIKE): devuelve los mensajes
    /// que coinciden con el término, con su sesión y角色, ordenados por
    /// cercanía (FTS5 bm25) y fecha.
    #[allow(dead_code)]
    pub fn search_messages(
        &self,
        term: &str,
        limit: u32,
    ) -> anyhow::Result<Vec<serde_json::Value>> {
        let c = self
            .conn
            .lock()
            .map_err(|_| anyhow::anyhow!("database mutex poisoned"))?;
        let sql = "SELECT m.session_id, m.role, m.content, m.created_at, bm25(messages_fts) AS rank                    FROM messages_fts JOIN messages m ON m.rowid = messages_fts.rowid                    WHERE messages_fts MATCH ?1 ORDER BY rank, m.created_at DESC LIMIT ?2";
        let pattern = format!("\"{}\"*", term.replace('"', " "));
        let mut stmt = c.prepare(sql)?;
        let rows = stmt.query_map(rusqlite::params![pattern, limit], |row| {
            Ok(serde_json::json!({
                "sessionId": row.get::<_, String>(0)?,
                "role": row.get::<_, String>(1)?,
                "content": row.get::<_, String>(2)?,
                "createdAt": row.get::<_, i64>(3)?,
            }))
        })?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    pub fn list_messages(
        &self,
        session: &str,
        limit: u32,
    ) -> anyhow::Result<Vec<serde_json::Value>> {
        let c = self
            .conn
            .lock()
            .map_err(|_| anyhow::anyhow!("database mutex poisoned"))?;
        let mut stmt = c.prepare(
            "SELECT id, role, content, created_at FROM messages WHERE session_id=?1 ORDER BY created_at ASC, id ASC LIMIT ?2",
        )?;
        let rows = stmt.query_map(rusqlite::params![session, limit], |row| {
            Ok(serde_json::json!({
                "id": row.get::<_, String>(0)?,
                "role": row.get::<_, String>(1)?,
                "content": row.get::<_, String>(2)?,
                "createdAt": row.get::<_, i64>(3)?,
            }))
        })?;
        rows.collect::<std::result::Result<Vec<_>, _>>()
            .map_err(Into::into)
    }

    pub fn remove_session(&self, session: &str) -> anyhow::Result<bool> {
        let c = self
            .conn
            .lock()
            .map_err(|_| anyhow::anyhow!("database mutex poisoned"))?;
        let messages = c.execute("DELETE FROM messages WHERE session_id=?1", [session])?;
        let sessions = c.execute("DELETE FROM sessions WHERE id=?1", [session])?;
        Ok(sessions > 0 || messages > 0)
    }

    pub fn rename_session(&self, session: &str, name: &str) -> anyhow::Result<bool> {
        self.set_meta(session, "name", name)?;
        self.event_best_effort(
            "session.renamed",
            &serde_json::json!({"session_id":session,"name":name}).to_string(),
        );
        Ok(true)
    }

    pub fn session_stats(&self) -> anyhow::Result<serde_json::Value> {
        let c = self
            .conn
            .lock()
            .map_err(|_| anyhow::anyhow!("database mutex poisoned"))?;
        let sessions: i64 = c.query_row("SELECT COUNT(*) FROM sessions", [], |row| row.get(0))?;
        let messages: i64 = c.query_row("SELECT COUNT(*) FROM messages", [], |row| row.get(0))?;
        Ok(serde_json::json!({"sessions":sessions,"messages":messages}))
    }

    pub fn put_artifact(&self, id: &str, name: &str, content: &str) -> anyhow::Result<()> {
        let c = self
            .conn
            .lock()
            .map_err(|_| anyhow::anyhow!("database mutex poisoned"))?;
        c.execute(
            "INSERT INTO artifacts(id,name,content,created_at,updated_at) VALUES(?1,?2,?3,unixepoch(),unixepoch())
             ON CONFLICT(id) DO UPDATE SET name=excluded.name,content=excluded.content,updated_at=unixepoch()",
            params![id,name,content],
        )?;
        Ok(())
    }

    pub fn list_artifacts(&self) -> anyhow::Result<Vec<serde_json::Value>> {
        let c = self
            .conn
            .lock()
            .map_err(|_| anyhow::anyhow!("database mutex poisoned"))?;
        let mut stmt = c.prepare("SELECT id,name FROM artifacts ORDER BY created_at")?;
        let rows = stmt.query_map([], |row| {
            Ok(serde_json::json!({"id":row.get::<_,String>(0)?,"name":row.get::<_,String>(1)?}))
        })?;
        rows.collect::<std::result::Result<Vec<_>, _>>()
            .map_err(Into::into)
    }

    pub fn get_artifact(&self, id: &str) -> anyhow::Result<Option<serde_json::Value>> {
        let c = self
            .conn
            .lock()
            .map_err(|_| anyhow::anyhow!("database mutex poisoned"))?;
        let row: Option<(String, String)> = c
            .query_row(
                "SELECT name,content FROM artifacts WHERE id=?1",
                [id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        Ok(row.map(|(name, content)| serde_json::json!({"id":id,"name":name,"content":content})))
    }

    pub fn remove_artifact(&self, id: &str) -> anyhow::Result<bool> {
        let c = self
            .conn
            .lock()
            .map_err(|_| anyhow::anyhow!("database mutex poisoned"))?;
        Ok(c.execute("DELETE FROM artifacts WHERE id=?1", [id])? > 0)
    }

    pub fn add_job(&self, id: &str, payload: &serde_json::Value) -> anyhow::Result<()> {
        let c = self
            .conn
            .lock()
            .map_err(|_| anyhow::anyhow!("database mutex poisoned"))?;
        c.execute("INSERT OR REPLACE INTO jobs(id,status,payload,created_at) VALUES(?1,'pending',?2,unixepoch())", params![id,payload.to_string()])?;
        Ok(())
    }

    pub fn list_jobs(&self) -> anyhow::Result<Vec<serde_json::Value>> {
        let c = self
            .conn
            .lock()
            .map_err(|_| anyhow::anyhow!("database mutex poisoned"))?;
        let mut stmt = c.prepare("SELECT id,status,payload FROM jobs ORDER BY created_at")?;
        let rows = stmt.query_map([], |row| {
            let payload: String = row.get(2)?;
            Ok(serde_json::json!({"id":row.get::<_,String>(0)?,"status":row.get::<_,String>(1)?,"payload":serde_json::from_str::<serde_json::Value>(&payload).unwrap_or(serde_json::Value::Null)}))
        })?;
        rows.collect::<std::result::Result<Vec<_>, _>>()
            .map_err(Into::into)
    }

    pub fn cancel_job(&self, id: &str) -> anyhow::Result<bool> {
        let c = self
            .conn
            .lock()
            .map_err(|_| anyhow::anyhow!("database mutex poisoned"))?;
        Ok(c.execute("UPDATE jobs SET status='cancelled' WHERE id=?1", [id])? > 0)
    }

    pub fn add_machine(&self, name: &str) -> anyhow::Result<()> {
        let c = self
            .conn
            .lock()
            .map_err(|_| anyhow::anyhow!("database mutex poisoned"))?;
        c.execute("INSERT OR IGNORE INTO machines(name,status,created_at) VALUES(?1,'configured',unixepoch())", [name])?;
        Ok(())
    }

    pub fn list_machines(&self) -> anyhow::Result<Vec<serde_json::Value>> {
        let c = self
            .conn
            .lock()
            .map_err(|_| anyhow::anyhow!("database mutex poisoned"))?;
        let mut stmt = c.prepare("SELECT name,status FROM machines ORDER BY created_at")?;
        let rows = stmt.query_map([], |row| {
            Ok(serde_json::json!({"name":row.get::<_,String>(0)?,"status":row.get::<_,String>(1)?}))
        })?;
        rows.collect::<std::result::Result<Vec<_>, _>>()
            .map_err(Into::into)
    }

    pub fn remove_machine(&self, name: &str) -> anyhow::Result<bool> {
        let c = self
            .conn
            .lock()
            .map_err(|_| anyhow::anyhow!("database mutex poisoned"))?;
        Ok(c.execute("DELETE FROM machines WHERE name=?1", [name])? > 0)
    }

    pub fn set_push_settings(&self, settings: &serde_json::Value) -> anyhow::Result<()> {
        let c = self
            .conn
            .lock()
            .map_err(|_| anyhow::anyhow!("database mutex poisoned"))?;
        c.execute("INSERT INTO push_state(id,settings,updated_at) VALUES('global',?1,unixepoch()) ON CONFLICT(id) DO UPDATE SET settings=excluded.settings,updated_at=unixepoch()", [settings.to_string()])?;
        Ok(())
    }

    pub fn push_settings(&self) -> anyhow::Result<serde_json::Value> {
        let c = self
            .conn
            .lock()
            .map_err(|_| anyhow::anyhow!("database mutex poisoned"))?;
        let raw: Option<String> = c
            .query_row(
                "SELECT settings FROM push_state WHERE id='global'",
                [],
                |row| row.get(0),
            )
            .optional()?;
        Ok(raw
            .and_then(|raw| serde_json::from_str(&raw).ok())
            .unwrap_or(serde_json::Value::Object(serde_json::Map::new())))
    }

    pub fn space_write(&self, content: &str) -> anyhow::Result<()> {
        let c = self
            .conn
            .lock()
            .map_err(|_| anyhow::anyhow!("database mutex poisoned"))?;
        c.execute("INSERT INTO space_state(id,content,subscribed,updated_at) VALUES('global',?1,0,unixepoch()) ON CONFLICT(id) DO UPDATE SET content=excluded.content,updated_at=unixepoch()", [content])?;
        Ok(())
    }

    pub fn space_content(&self) -> anyhow::Result<String> {
        let c = self
            .conn
            .lock()
            .map_err(|_| anyhow::anyhow!("database mutex poisoned"))?;
        Ok(c.query_row(
            "SELECT content FROM space_state WHERE id='global'",
            [],
            |row| row.get(0),
        )
        .optional()?
        .unwrap_or_default())
    }

    pub fn space_subscribe(&self, subscribed: bool) -> anyhow::Result<()> {
        let c = self
            .conn
            .lock()
            .map_err(|_| anyhow::anyhow!("database mutex poisoned"))?;
        c.execute(
            "UPDATE space_state SET subscribed=?1,updated_at=unixepoch() WHERE id='global'",
            [if subscribed { 1 } else { 0 }],
        )?;
        Ok(())
    }

    pub fn upsert_project(
        &self,
        id: &str,
        name: &str,
        path: &str,
        status: &str,
    ) -> anyhow::Result<()> {
        let c = self
            .conn
            .lock()
            .map_err(|_| anyhow::anyhow!("database mutex poisoned"))?;
        c.execute(
            "INSERT INTO projects(id,name,path,status,created_at,updated_at) VALUES(?1,?2,?3,?4,unixepoch(),unixepoch())
             ON CONFLICT(id) DO UPDATE SET name=excluded.name,path=excluded.path,status=excluded.status,updated_at=unixepoch()",
            params![id, name, path, status],
        )?;
        Ok(())
    }

    pub fn list_projects(&self) -> anyhow::Result<Vec<serde_json::Value>> {
        let c = self
            .conn
            .lock()
            .map_err(|_| anyhow::anyhow!("database mutex poisoned"))?;
        let mut stmt = c.prepare("SELECT id,name,path,status FROM projects ORDER BY created_at")?;
        let rows = stmt.query_map([], |row| {
            Ok(serde_json::json!({
                "id":row.get::<_,String>(0)?,
                "name":row.get::<_,String>(1)?,
                "path":row.get::<_,String>(2)?,
                "status":row.get::<_,String>(3)?,
            }))
        })?;
        rows.collect::<std::result::Result<Vec<_>, _>>()
            .map_err(Into::into)
    }

    pub fn get_project(&self, id: &str) -> anyhow::Result<Option<serde_json::Value>> {
        let c = self
            .conn
            .lock()
            .map_err(|_| anyhow::anyhow!("database mutex poisoned"))?;
        let row: Option<(String, String, String, String)> = c
            .query_row(
                "SELECT id,name,path,status FROM projects WHERE id=?1",
                [id],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
            )
            .optional()?;
        Ok(row.map(|(id,name,path,status)| serde_json::json!({"id":id,"name":name,"path":path,"status":status})))
    }

    pub fn create_credential(&self, provider: &str, source: &str) -> anyhow::Result<String> {
        let id = Uuid::new_v4().to_string();
        let c = self
            .conn
            .lock()
            .map_err(|_| anyhow::anyhow!("database mutex poisoned"))?;
        c.execute(
            "INSERT INTO credentials(id,provider,source,status,created_at,updated_at) VALUES(?1,?2,?3,'inactive',unixepoch(),unixepoch())",
            params![id, provider, source],
        )?;
        Ok(id)
    }

    pub fn list_credentials(&self) -> anyhow::Result<Vec<serde_json::Value>> {
        let c = self
            .conn
            .lock()
            .map_err(|_| anyhow::anyhow!("database mutex poisoned"))?;
        let mut stmt =
            c.prepare("SELECT id,provider,source,status FROM credentials ORDER BY created_at")?;
        let rows = stmt.query_map([], |row| {
            Ok(serde_json::json!({
                "id":row.get::<_,String>(0)?,
                "provider":row.get::<_,String>(1)?,
                "source":row.get::<_,String>(2)?,
                "status":row.get::<_,String>(3)?,
            }))
        })?;
        rows.collect::<std::result::Result<Vec<_>, _>>()
            .map_err(Into::into)
    }

    pub fn update_credential(&self, id: &str, source: &str) -> anyhow::Result<bool> {
        let c = self
            .conn
            .lock()
            .map_err(|_| anyhow::anyhow!("database mutex poisoned"))?;
        Ok(c.execute(
            "UPDATE credentials SET source=?2,updated_at=unixepoch() WHERE id=?1",
            params![id, source],
        )? > 0)
    }

    pub fn activate_credential(&self, id: &str) -> anyhow::Result<bool> {
        let c = self
            .conn
            .lock()
            .map_err(|_| anyhow::anyhow!("database mutex poisoned"))?;
        c.execute(
            "UPDATE credentials SET status='inactive',updated_at=unixepoch()",
            [],
        )?;
        Ok(c.execute(
            "UPDATE credentials SET status='active',updated_at=unixepoch() WHERE id=?1",
            [id],
        )? > 0)
    }

    pub fn remove_credential(&self, id: &str) -> anyhow::Result<bool> {
        let c = self
            .conn
            .lock()
            .map_err(|_| anyhow::anyhow!("database mutex poisoned"))?;
        Ok(c.execute("DELETE FROM credentials WHERE id=?1", [id])? > 0)
    }

    pub fn clear_events(&self) -> anyhow::Result<usize> {
        let c = self
            .conn
            .lock()
            .map_err(|_| anyhow::anyhow!("database mutex poisoned"))?;
        Ok(c.execute("DELETE FROM events", [])?)
    }

    pub fn save_chat(
        &self,
        session: &str,
        messages: &[Message],
        response: &ChatResponse,
    ) -> anyhow::Result<()> {
        let mut c = self
            .conn
            .lock()
            .map_err(|_| anyhow::anyhow!("database mutex poisoned"))?;
        let tx = c.transaction()?;
        tx.execute("INSERT INTO sessions(id,created_at,updated_at) VALUES(?1,unixepoch(),unixepoch()) ON CONFLICT(id) DO UPDATE SET updated_at=unixepoch()", [session])?;
        for m in messages {
            let role = match m.role {
                crate::models::Role::System => "system",
                crate::models::Role::User => "user",
                crate::models::Role::Assistant => "assistant",
                crate::models::Role::Tool => "tool",
            };
            tx.execute("INSERT INTO messages(id,session_id,role,content,created_at) VALUES(?1,?2,?3,?4,unixepoch())", params![Uuid::new_v4().to_string(), session, role, m.content])?;
        }
        tx.execute("INSERT INTO messages(id,session_id,role,content,created_at) VALUES(?1,?2,'assistant',?3,unixepoch())", params![Uuid::new_v4().to_string(), session, response.content])?;
        tx.commit()?;
        Ok(())
    }
    pub fn record_usage(
        &self,
        id: &str,
        provider: &str,
        input: u64,
        output: u64,
        cost: f64,
    ) -> anyhow::Result<()> {
        let mut c = self
            .conn
            .lock()
            .map_err(|_| anyhow::anyhow!("database mutex poisoned"))?;
        let tx = c.transaction()?;
        tx.execute("INSERT OR REPLACE INTO usage(id,provider,input_tokens,output_tokens,cost_usd,created_at) VALUES(?1,?2,?3,?4,?5,unixepoch())",params![id,provider,input,output,cost])?;
        tx.execute("DELETE FROM budget_reservations WHERE id=?1", [id])?;
        tx.commit()?;
        Ok(())
    }
    pub fn daily_cost(&self) -> anyhow::Result<f64> {
        let c = self
            .conn
            .lock()
            .map_err(|_| anyhow::anyhow!("database mutex poisoned"))?;
        Ok(c.query_row("SELECT COALESCE(SUM(cost_usd),0) FROM usage WHERE created_at >= unixepoch('now','start of day')", [], |r| r.get(0))?)
    }
    pub fn reserve_budget(&self, id: &str, amount: f64, daily_limit: f64) -> anyhow::Result<bool> {
        let mut c = self
            .conn
            .lock()
            .map_err(|_| anyhow::anyhow!("database mutex poisoned"))?;
        let tx = c.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let spent:f64=tx.query_row("SELECT COALESCE(SUM(cost_usd),0) FROM usage WHERE created_at>=unixepoch('now','start of day')",[],|r|r.get(0))?;
        let reserved:f64=tx.query_row("SELECT COALESCE(SUM(amount_usd),0) FROM budget_reservations WHERE created_at>=unixepoch('now','start of day')",[],|r|r.get(0))?;
        if spent + reserved + amount > daily_limit {
            tx.rollback()?;
            return Ok(false);
        }
        tx.execute(
            "INSERT INTO budget_reservations(id,amount_usd,created_at) VALUES(?1,?2,unixepoch())",
            params![id, amount],
        )?;
        tx.commit()?;
        Ok(true)
    }
    pub fn release_budget(&self, id: &str) -> anyhow::Result<()> {
        let c = self
            .conn
            .lock()
            .map_err(|_| anyhow::anyhow!("database mutex poisoned"))?;
        c.execute("DELETE FROM budget_reservations WHERE id=?1", [id])?;
        Ok(())
    }

    pub fn save_memory(&self, draft: &crate::memory::MemoryDraft) -> anyhow::Result<String> {
        crate::memory::validate(draft)?;
        let id = crate::memory::new_id();
        let c = self
            .conn
            .lock()
            .map_err(|_| anyhow::anyhow!("database mutex poisoned"))?;
        c.execute("INSERT INTO memories(id,scope,scope_id,kind,content,source,confidence,created_at,expires_at) VALUES(?1,?2,?3,?4,?5,?6,?7,unixepoch(),?8)",params![id,draft.scope,draft.scope_id,crate::memory::kind_name(&draft.kind),draft.content,draft.source,draft.confidence,draft.expires_at])?;
        drop(c);
        self.event("memory.created", &id)?;
        Ok(id)
    }
    pub fn search_memories(
        &self,
        scope: &str,
        scope_id: &str,
        query: &str,
        limit: u32,
    ) -> anyhow::Result<Vec<crate::memory::MemoryRecord>> {
        let c = self
            .conn
            .lock()
            .map_err(|_| anyhow::anyhow!("database mutex poisoned"))?;
        let raw = query.trim();
        let cap = limit.clamp(1, 100);
        let fts_query = if raw.is_empty() {
            String::new()
        } else {
            format!("\"{}\"", raw)
        };
        let sql = if fts_query.is_empty() {
            "SELECT id,scope,scope_id,kind,content,source,confidence,created_at,expires_at FROM memories WHERE scope=?1 AND scope_id=?2 AND forgotten_at IS NULL AND (expires_at IS NULL OR expires_at>unixepoch()) ORDER BY confidence DESC,created_at DESC LIMIT ?3"
        } else {
            "SELECT m.id,m.scope,m.scope_id,m.kind,m.content,m.source,m.confidence,m.created_at,m.expires_at FROM memories_fts f JOIN memories m ON m.rowid=f.rowid WHERE memories_fts MATCH ?1 AND m.scope=?2 AND m.scope_id=?3 AND m.forgotten_at IS NULL AND (m.expires_at IS NULL OR m.expires_at>unixepoch()) ORDER BY m.confidence DESC,m.created_at DESC LIMIT ?4"
        };
        let mut q = c.prepare(sql)?;
        if fts_query.is_empty() {
            let rows = q.query_map(params![scope, scope_id, cap], Self::memory_row)?;
            Ok(rows.collect::<Result<Vec<_>, _>>()?)
        } else {
            let rows = q.query_map(params![fts_query, scope, scope_id, cap], Self::memory_row)?;
            Ok(rows.collect::<Result<Vec<_>, _>>()?)
        }
    }
    fn memory_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<crate::memory::MemoryRecord> {
        Ok(crate::memory::MemoryRecord {
            id: r.get(0)?,
            scope: r.get(1)?,
            scope_id: r.get(2)?,
            kind: r.get(3)?,
            content: r.get(4)?,
            source: r.get(5)?,
            confidence: r.get(6)?,
            created_at: r.get(7)?,
            expires_at: r.get(8)?,
        })
    }

    pub fn metrics_snapshot(&self) -> anyhow::Result<serde_json::Value> {
        let c = self
            .conn
            .lock()
            .map_err(|_| anyhow::anyhow!("database mutex poisoned"))?;
        let sessions: i64 = c.query_row("SELECT COUNT(*) FROM sessions", [], |r| r.get(0))?;
        let messages: i64 = c.query_row("SELECT COUNT(*) FROM messages", [], |r| r.get(0))?;
        let events: i64 = c.query_row("SELECT COUNT(*) FROM events", [], |r| r.get(0))?;
        let memories: i64 = c.query_row(
            "SELECT COUNT(*) FROM memories WHERE forgotten_at IS NULL",
            [],
            |r| r.get(0),
        )?;
        let mut tools: Vec<(String, i64)> = Vec::new();
        if let Ok(mut stmt) = c.prepare(
            "SELECT kind,COUNT(*) FROM events GROUP BY kind ORDER BY COUNT(*) DESC LIMIT 20",
        ) {
            if let Ok(rows) =
                stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))
            {
                for row in rows.flatten() {
                    tools.push(row);
                }
            }
        }
        Ok(serde_json::json!({
            "sessions": sessions,
            "messages": messages,
            "events": events,
            "memories": memories,
            "eventKinds": tools.into_iter().map(|(kind,count)| serde_json::json!({"kind":kind,"count":count})).collect::<Vec<_>>()
        }))
    }

    pub fn forget_memory(&self, id: &str) -> anyhow::Result<bool> {
        let c = self
            .conn
            .lock()
            .map_err(|_| anyhow::anyhow!("database mutex poisoned"))?;
        let n=c.execute("UPDATE memories SET forgotten_at=unixepoch(),content='[forgotten]' WHERE id=?1 AND forgotten_at IS NULL",[id])?;
        drop(c);
        if n > 0 {
            self.event("memory.forgotten", id)?;
        }
        Ok(n > 0)
    }

    pub fn create_local_workflow(
        &self,
        spec: &crate::local_automation::WorkflowSpec,
    ) -> anyhow::Result<String> {
        let id = Uuid::new_v4().to_string();
        let raw = serde_json::to_string(spec)?;
        let next_run = spec
            .next_run(chrono::Utc::now())
            .unwrap_or(None)
            .unwrap_or(0);
        let c = self
            .conn
            .lock()
            .map_err(|_| anyhow::anyhow!("database mutex poisoned"))?;
        c.execute("INSERT INTO local_workflows(id,spec,approved,enabled,next_run_at,created_at,updated_at) VALUES(?1,?2,0,0,?3,unixepoch(),unixepoch())",params![id,raw,next_run])?;
        drop(c);
        self.event("local_workflow.created", &id)?;
        Ok(id)
    }
    pub fn approve_local_workflow(&self, id: &str) -> anyhow::Result<bool> {
        let c = self
            .conn
            .lock()
            .map_err(|_| anyhow::anyhow!("database mutex poisoned"))?;
        let n=c.execute("UPDATE local_workflows SET approved=1,enabled=1,next_run_at=CASE WHEN json_extract(spec,'$.trigger.type')='startup' THEN unixepoch() ELSE next_run_at END,updated_at=unixepoch() WHERE id=?1",[id])?;
        Ok(n > 0)
    }
    pub fn arm_startup_local_workflows(&self, now: i64) -> anyhow::Result<u64> {
        let c = self
            .conn
            .lock()
            .map_err(|_| anyhow::anyhow!("database mutex poisoned"))?;
        let n=c.execute("UPDATE local_workflows SET next_run_at=?1,updated_at=?1 WHERE approved=1 AND enabled=1 AND json_extract(spec,'$.trigger.type')='startup'",[now])?;
        Ok(n as u64)
    }
    pub fn disable_local_workflow(&self, id: &str) -> anyhow::Result<bool> {
        let c = self
            .conn
            .lock()
            .map_err(|_| anyhow::anyhow!("database mutex poisoned"))?;
        let n = c.execute(
            "UPDATE local_workflows SET enabled=0,updated_at=unixepoch() WHERE id=?1",
            [id],
        )?;
        Ok(n > 0)
    }
    pub fn load_local_workflow(
        &self,
        id: &str,
    ) -> anyhow::Result<Option<crate::local_automation::WorkflowSpec>> {
        let c = self
            .conn
            .lock()
            .map_err(|_| anyhow::anyhow!("database mutex poisoned"))?;
        let raw: Option<String> = c
            .query_row(
                "SELECT spec FROM local_workflows WHERE id=?1 AND approved=1 AND enabled=1",
                [id],
                |r| r.get(0),
            )
            .optional()?;
        raw.map(|v| serde_json::from_str(&v).map_err(Into::into))
            .transpose()
    }
    pub fn list_local_workflows(&self) -> anyhow::Result<Vec<serde_json::Value>> {
        let c = self
            .conn
            .lock()
            .map_err(|_| anyhow::anyhow!("database mutex poisoned"))?;
        let mut q=c.prepare("SELECT id,spec,approved,enabled,created_at,updated_at FROM local_workflows ORDER BY created_at DESC LIMIT 200")?;
        let rows = q.query_map([], |r| {
            let raw: String = r.get(1)?;
            Ok((
                r.get::<_, String>(0)?,
                raw,
                r.get::<_, bool>(2)?,
                r.get::<_, bool>(3)?,
                r.get::<_, i64>(4)?,
                r.get::<_, i64>(5)?,
            ))
        })?;
        let mut out = Vec::new();
        for row in rows {
            let (id, raw, approved, enabled, created_at, updated_at) = row?;
            out.push(serde_json::json!({"id":id,"spec":serde_json::from_str::<serde_json::Value>(&raw)?,"approved":approved,"enabled":enabled,"created_at":created_at,"updated_at":updated_at}));
        }
        Ok(out)
    }
    pub fn list_local_workflow_runs(
        &self,
        id: &str,
        limit: u32,
    ) -> anyhow::Result<Vec<serde_json::Value>> {
        let c = self
            .conn
            .lock()
            .map_err(|_| anyhow::anyhow!("database mutex poisoned"))?;
        let mut q=c.prepare("SELECT id,started_at,finished_at,success,result_json,error FROM local_workflow_runs WHERE workflow_id=?1 ORDER BY started_at DESC LIMIT ?2")?;
        let rows = q.query_map(params![id, limit.clamp(1, 100)], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, i64>(1)?,
                r.get::<_, Option<i64>>(2)?,
                r.get::<_, Option<bool>>(3)?,
                r.get::<_, Option<String>>(4)?,
                r.get::<_, Option<String>>(5)?,
            ))
        })?;
        let mut out = Vec::new();
        for row in rows {
            let (run_id, started_at, finished_at, success, result, error) = row?;
            out.push(serde_json::json!({"run_id":run_id,"started_at":started_at,"finished_at":finished_at,"success":success,"result":result.map(|v|serde_json::from_str::<serde_json::Value>(&v).unwrap_or(serde_json::Value::Null)),"error":error}));
        }
        Ok(out)
    }
    pub fn begin_local_workflow_run(&self, id: &str) -> anyhow::Result<String> {
        let run = Uuid::new_v4().to_string();
        let mut c = self
            .conn
            .lock()
            .map_err(|_| anyhow::anyhow!("database mutex poisoned"))?;
        let tx = c.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let locked=tx.execute("INSERT OR IGNORE INTO runtime_lock(id,owner,acquired_at) VALUES('global',?1,unixepoch())",[&run])?;
        if locked == 0 {
            anyhow::bail!("local runtime is busy")
        }
        let n=tx.execute("INSERT INTO local_workflow_runs(id,workflow_id,started_at) SELECT ?1,id,unixepoch() FROM local_workflows WHERE id=?2 AND approved=1 AND enabled=1",params![run,id])?;
        if n == 0 {
            anyhow::bail!("workflow is missing, disabled or not approved")
        }
        tx.commit()?;
        drop(c);
        self.event_best_effort("local_workflow.started", &run);
        Ok(run)
    }
    pub fn finish_local_workflow_run(
        &self,
        run: &str,
        success: bool,
        result: &serde_json::Value,
        error: &str,
    ) -> anyhow::Result<()> {
        let mut c = self
            .conn
            .lock()
            .map_err(|_| anyhow::anyhow!("database mutex poisoned"))?;
        let tx = c.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        tx.execute("UPDATE local_workflow_runs SET finished_at=unixepoch(),success=?2,result_json=?3,error=?4 WHERE id=?1",params![run,success,serde_json::to_string(result)?,if error.is_empty(){None}else{Some(error)}])?;
        let workflow_id: Option<String> = tx
            .query_row(
                "SELECT workflow_id FROM local_workflow_runs WHERE id=?1",
                [run],
                |row| row.get(0),
            )
            .optional()?;
        if let Some(workflow_id) = workflow_id {
            let raw: Option<String> = tx
                .query_row(
                    "SELECT spec FROM local_workflows WHERE id=?1",
                    [&workflow_id],
                    |row| row.get(0),
                )
                .optional()?;
            if let Some(raw) = raw {
                if let Ok(spec) =
                    serde_json::from_str::<crate::local_automation::WorkflowSpec>(&raw)
                {
                    if let Ok(Some(next)) = spec.next_run(chrono::Utc::now()) {
                        tx.execute(
                            "UPDATE local_workflows SET next_run_at=?2,updated_at=unixepoch() WHERE id=?1",
                            params![workflow_id, next],
                        )?;
                    }
                }
            }
        }
        tx.execute(
            "DELETE FROM runtime_lock WHERE id='global' AND owner=?1",
            [run],
        )?;
        tx.commit()?;
        drop(c);
        // The run is already finished and the lock released: a failed journal
        // write must not report the whole operation as failed.
        self.event_best_effort(
            if success {
                "local_workflow.succeeded"
            } else {
                "local_workflow.failed"
            },
            run,
        );
        Ok(())
    }
    /// Deletes the global runtime lock if this run still owns it.
    pub fn release_runtime_lock(&self, run: &str) -> anyhow::Result<()> {
        let c = self
            .conn
            .lock()
            .map_err(|_| anyhow::anyhow!("database mutex poisoned"))?;
        c.execute(
            "DELETE FROM runtime_lock WHERE id='global' AND owner=?1",
            [run],
        )?;
        Ok(())
    }
    /// Poll a bounded page of approved file triggers. Fingerprints combine content and
    /// metadata; this is intentionally a bounded Android-friendly fallback,
    /// not a cryptographic content watcher. A changed file only queues a run; normal
    /// workflow approval, global runtime lock and executor policy still apply.
    pub fn poll_file_changed_workflows(
        &self,
        root: &Path,
        now: i64,
        max_items: u32,
    ) -> anyhow::Result<u64> {
        let root = std::fs::canonicalize(root)?;
        // Never hold the SQLite write transaction while reading user files. Fingerprinting
        // happens outside the DB lock; each result is then committed with a short transaction.
        let records = {
            let c = self
                .conn
                .lock()
                .map_err(|_| anyhow::anyhow!("database mutex poisoned"))?;
            let mut q=c.prepare("SELECT id,spec,trigger_state FROM local_workflows WHERE approved=1 AND enabled=1 AND json_extract(spec,'$.trigger.type')='file_changed' ORDER BY next_run_at ASC,created_at ASC LIMIT ?1")?;
            let rows = q.query_map([max_items.clamp(1, 32)], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, Option<String>>(2)?,
                ))
            })?;
            rows.collect::<Result<Vec<_>, _>>()?
        };
        let mut queued = 0u64;
        for (id, raw, observed_state) in records {
            let spec: crate::local_automation::WorkflowSpec = serde_json::from_str(&raw)?;
            let (path, poll_seconds) = match spec.trigger {
                crate::local_automation::Trigger::FileChanged { path, poll_seconds } => {
                    (path, poll_seconds)
                }
                _ => continue,
            };
            let fingerprint = match crate::local_automation::file_fingerprint(&root, &path) {
                Ok(v) => v,
                Err(error) => {
                    let c = self
                        .conn
                        .lock()
                        .map_err(|_| anyhow::anyhow!("database mutex poisoned"))?;
                    c.execute("UPDATE local_workflows SET next_run_at=?2,updated_at=unixepoch() WHERE id=?1 AND approved=1 AND enabled=1",params![id,now.saturating_add(poll_seconds as i64)])?;
                    tracing::warn!(workflow=%id,error=%error,"file trigger target is unavailable or outside policy; retrying on next poll");
                    continue;
                }
            };
            let previous: Option<serde_json::Value> = observed_state
                .as_deref()
                .and_then(|v| serde_json::from_str(v).ok());
            let last_poll = previous
                .as_ref()
                .and_then(|v| v.get("last_poll"))
                .and_then(serde_json::Value::as_i64)
                .unwrap_or(0);
            if now.saturating_sub(last_poll) < poll_seconds as i64 {
                continue;
            }
            let old = previous
                .as_ref()
                .and_then(|v| v.get("fingerprint"))
                .and_then(serde_json::Value::as_str);
            let changed = old.is_some_and(|v| v != fingerprint);
            let mut c = self
                .conn
                .lock()
                .map_err(|_| anyhow::anyhow!("database mutex poisoned"))?;
            let tx = c.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
            let current:Option<String>=tx.query_row("SELECT trigger_state FROM local_workflows WHERE id=?1 AND approved=1 AND enabled=1",[&id],|r|r.get(0)).optional()?.flatten();
            // Another poller may have advanced the baseline. Do not overwrite it with stale work.
            if current != observed_state {
                tx.rollback()?;
                continue;
            }
            let busy: bool = tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM runtime_lock WHERE id='global')",
                [],
                |r| r.get(0),
            )?;
            let next = if changed && !busy {
                now
            } else {
                now.saturating_add(poll_seconds as i64)
            };
            // Preserve the previous fingerprint while a change is pending/in progress. If
            // aflyxd crashes before completion, the changed file is detected again on restart.
            let state = if changed {
                observed_state.unwrap_or_else(||serde_json::json!({"fingerprint":old.unwrap_or_default(),"last_poll":last_poll}).to_string())
            } else {
                serde_json::json!({"fingerprint":fingerprint,"last_poll":now}).to_string()
            };
            tx.execute("UPDATE local_workflows SET trigger_state=?2,next_run_at=?3,updated_at=unixepoch() WHERE id=?1",params![id,state,next])?;
            tx.commit()?;
            drop(c);
            if changed && !busy {
                queued += 1;
            }
        }
        if queued > 0 {
            self.event("local_workflow.file_changed.queued", &queued.to_string())?;
        }
        Ok(queued)
    }

    /// Refresh the file trigger baseline before releasing the runtime lock. This prevents
    /// workflows that write their own watched file from immediately triggering themselves.
    pub fn rebase_file_trigger_after_run(
        &self,
        run: &str,
        fingerprint: &str,
        last_poll: i64,
        next_poll_at: i64,
    ) -> anyhow::Result<()> {
        let c = self
            .conn
            .lock()
            .map_err(|_| anyhow::anyhow!("database mutex poisoned"))?;
        let state =
            serde_json::json!({"fingerprint":fingerprint,"last_poll":last_poll}).to_string();
        c.execute("UPDATE local_workflows SET trigger_state=?2,next_run_at=?3,updated_at=unixepoch() WHERE id=(SELECT workflow_id FROM local_workflow_runs WHERE id=?1) AND json_extract(spec,'$.trigger.type')='file_changed' AND enabled=1",params![run,state,next_poll_at])?;
        Ok(())
    }

    pub fn claim_due_local_workflows(
        &self,
        now: i64,
    ) -> anyhow::Result<Vec<(String, crate::local_automation::WorkflowSpec, String)>> {
        let mut c = self
            .conn
            .lock()
            .map_err(|_| anyhow::anyhow!("database mutex poisoned"))?;
        let tx = c.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let mut q=tx.prepare("SELECT id,spec FROM local_workflows WHERE approved=1 AND enabled=1 AND next_run_at>0 AND next_run_at<=?1 AND NOT EXISTS(SELECT 1 FROM runtime_lock WHERE id='global') ORDER BY next_run_at LIMIT 1")?;
        let rows = q.query_map([now], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
        })?;
        let raw = rows.collect::<Result<Vec<_>, _>>()?;
        drop(q);
        let mut out = Vec::new();
        for (id, encoded) in raw {
            let spec: crate::local_automation::WorkflowSpec = serde_json::from_str(&encoded)?;
            let run = Uuid::new_v4().to_string();
            let locked = tx.execute(
                "INSERT OR IGNORE INTO runtime_lock(id,owner,acquired_at) VALUES('global',?1,?2)",
                params![run, now],
            )?;
            if locked == 0 {
                continue;
            }
            let now_dt = chrono::DateTime::from_timestamp(now, 0).unwrap_or_else(chrono::Utc::now);
            let next = spec.next_run(now_dt).unwrap_or(None).unwrap_or(0);
            let changed=tx.execute("UPDATE local_workflows SET next_run_at=?2,updated_at=unixepoch() WHERE id=?1 AND approved=1 AND enabled=1 AND next_run_at<=?3",params![id,next,now])?;
            if changed == 1 {
                tx.execute(
                    "INSERT INTO local_workflow_runs(id,workflow_id,started_at) VALUES(?1,?2,?3)",
                    params![run, id, now],
                )?;
                out.push((id, spec, run));
            } else {
                tx.execute(
                    "DELETE FROM runtime_lock WHERE id='global' AND owner=?1",
                    [&run],
                )?;
            }
        }
        tx.commit()?;
        drop(c);
        for (_, _, run) in &out {
            self.event_best_effort("local_workflow.started", run);
        }
        Ok(out)
    }
    pub fn recover_interrupted_local_workflows(
        &self,
        now: i64,
        stale_after: i64,
    ) -> anyhow::Result<u64> {
        let mut c = self
            .conn
            .lock()
            .map_err(|_| anyhow::anyhow!("database mutex poisoned"))?;
        let tx = c.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let mut q = tx.prepare("SELECT owner FROM runtime_lock WHERE acquired_at<?1")?;
        let owners = q
            .query_map([now - stale_after], |r| r.get::<_, String>(0))?
            .collect::<Result<Vec<_>, _>>()?;
        drop(q);
        for owner in &owners {
            tx.execute("UPDATE local_workflow_runs SET finished_at=?2,success=0,error='interrupted by server restart' WHERE id=?1 AND finished_at IS NULL",params![owner,now])?;
            tx.execute("UPDATE automation_runs SET finished_at=?2,exit_code=-1,stderr='interrupted by server restart' WHERE id=?1 AND finished_at IS NULL",params![owner,now])?;
            tx.execute("UPDATE local_workflows SET next_run_at=?2,updated_at=?2 WHERE approved=1 AND enabled=1 AND json_extract(spec,'$.trigger.type')='interval' AND EXISTS(SELECT 1 FROM local_workflow_runs r WHERE r.workflow_id=local_workflows.id AND r.id=?1 AND r.error='interrupted by server restart')",params![owner,now])?;
            tx.execute(
                "DELETE FROM runtime_lock WHERE id='global' AND owner=?1",
                [owner],
            )?;
        }
        tx.commit()?;
        drop(c);
        if !owners.is_empty() {
            self.event("runtime.recovered", &owners.len().to_string())?;
        }
        Ok(owners.len() as u64)
    }

    pub fn create_automation(&self, spec: &AutomationSpec) -> anyhow::Result<String> {
        let id = Uuid::new_v4().to_string();
        let raw = serde_json::to_string(spec)?;
        let c = self
            .conn
            .lock()
            .map_err(|_| anyhow::anyhow!("database mutex poisoned"))?;
        c.execute("INSERT INTO automations(id,spec,approved,enabled,next_run_at,created_at) VALUES(?1,?2,0,0,?3,unixepoch())", params![id,raw,spec.first_run_at])?;
        drop(c);
        self.event("automation.created", &id)?;
        Ok(id)
    }
    pub fn approve_automation(&self, id: &str) -> anyhow::Result<bool> {
        let c = self
            .conn
            .lock()
            .map_err(|_| anyhow::anyhow!("database mutex poisoned"))?;
        let n = c.execute(
            "UPDATE automations SET approved=1,enabled=1 WHERE id=?1",
            [id],
        )?;
        Ok(n > 0)
    }
    pub fn due_jobs(&self, now: i64) -> anyhow::Result<Vec<StoredJob>> {
        let c = self
            .conn
            .lock()
            .map_err(|_| anyhow::anyhow!("database mutex poisoned"))?;
        let mut q=c.prepare("SELECT id,spec FROM automations WHERE enabled=1 AND approved=1 AND next_run_at<=?1 AND NOT EXISTS(SELECT 1 FROM runtime_lock WHERE id='global') ORDER BY next_run_at LIMIT 1")?;
        let rows = q.query_map([now], |r| {
            let raw: String = r.get(1)?;
            let spec = serde_json::from_str(&raw).map_err(|e| {
                rusqlite::Error::FromSqlConversionFailure(
                    1,
                    rusqlite::types::Type::Text,
                    Box::new(e),
                )
            })?;
            Ok(StoredJob {
                id: r.get(0)?,
                spec,
            })
        })?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }
    pub fn get_job(&self, id: &str) -> anyhow::Result<Option<StoredJob>> {
        let c = self
            .conn
            .lock()
            .map_err(|_| anyhow::anyhow!("database mutex poisoned"))?;
        let mut q = c.prepare("SELECT id,spec FROM automations WHERE id=?1")?;
        let mut rows = q.query_map([id], |r| {
            let raw: String = r.get(1)?;
            let spec = serde_json::from_str(&raw).map_err(|e| {
                rusqlite::Error::FromSqlConversionFailure(
                    1,
                    rusqlite::types::Type::Text,
                    Box::new(e),
                )
            })?;
            Ok(StoredJob {
                id: r.get(0)?,
                spec,
            })
        })?;
        match rows.next() {
            Some(row) => Ok(Some(row?)),
            None => Ok(None),
        }
    }
    pub fn begin_run(&self, id: &str) -> anyhow::Result<String> {
        let run = Uuid::new_v4().to_string();
        let mut c = self
            .conn
            .lock()
            .map_err(|_| anyhow::anyhow!("database mutex poisoned"))?;
        let tx = c.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let locked=tx.execute("INSERT OR IGNORE INTO runtime_lock(id,owner,acquired_at) VALUES('global',?1,unixepoch())",[&run])?;
        if locked == 0 {
            anyhow::bail!("local runtime is busy")
        }
        tx.execute(
            "INSERT INTO automation_runs(id,automation_id,started_at) VALUES(?1,?2,unixepoch())",
            params![run, id],
        )?;
        tx.commit()?;
        Ok(run)
    }
    #[allow(clippy::too_many_arguments)] // Agrupar en struct cuando estabilice la API de automation
    pub fn finish_run(
        &self,
        run: &str,
        job: &str,
        exit: Option<i32>,
        out: &str,
        err: &str,
        next: i64,
        disable: bool,
    ) -> anyhow::Result<()> {
        let mut c = self
            .conn
            .lock()
            .map_err(|_| anyhow::anyhow!("database mutex poisoned"))?;
        let tx = c.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        tx.execute("UPDATE automation_runs SET finished_at=unixepoch(),exit_code=?2,stdout=?3,stderr=?4 WHERE id=?1",params![run,exit,out,err])?;
        tx.execute("UPDATE automations SET next_run_at=?2,enabled=CASE WHEN ?3 THEN 0 ELSE enabled END,last_error=?4 WHERE id=?1",params![job,next,disable,if err.is_empty(){None}else{Some(err)}])?;
        tx.execute(
            "DELETE FROM runtime_lock WHERE id='global' AND owner=?1",
            [run],
        )?;
        tx.commit()?;
        Ok(())
    }

    pub fn create_task(&self, spec: &TaskSpec) -> anyhow::Result<String> {
        let id = Uuid::new_v4().to_string();
        let mut c = self
            .conn
            .lock()
            .map_err(|_| anyhow::anyhow!("database mutex poisoned"))?;
        let tx = c.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        for dep in &spec.depends_on {
            let exists: bool = tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM tasks WHERE id=?1)",
                [dep],
                |r| r.get(0),
            )?;
            if !exists {
                anyhow::bail!("dependency task does not exist: {dep}")
            }
        }
        tx.execute("INSERT INTO tasks(id,project_id,title,description,state,priority,attempts,max_attempts,budget_usd,next_run_at,created_at,updated_at) VALUES(?1,?2,?3,?4,'queued',?5,0,?6,?7,unixepoch(),unixepoch(),unixepoch())",params![id,spec.project_id,spec.title,spec.description,spec.priority,spec.max_attempts,spec.budget_usd])?;
        for dep in &spec.depends_on {
            tx.execute(
                "INSERT INTO task_dependencies(task_id,depends_on) VALUES(?1,?2)",
                params![id, dep],
            )?;
        }
        tx.execute(
            "INSERT INTO events(id,ts,kind,payload) VALUES(?1,unixepoch(),'task.created',?2)",
            params![Uuid::new_v4().to_string(), id],
        )?;
        tx.commit()?;
        Ok(id)
    }
    pub fn claim_task(&self, worker: &str) -> anyhow::Result<Option<TaskRecord>> {
        let mut c = self
            .conn
            .lock()
            .map_err(|_| anyhow::anyhow!("database mutex poisoned"))?;
        let tx = c.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let id:Option<String>=tx.query_row("SELECT t.id FROM tasks t WHERE t.state='queued' AND t.next_run_at<=unixepoch() AND NOT EXISTS(SELECT 1 FROM task_dependencies d JOIN tasks p ON p.id=d.depends_on WHERE d.task_id=t.id AND p.state!='succeeded') ORDER BY t.priority DESC,t.created_at ASC LIMIT 1",[],|r|r.get(0)).optional()?;
        let Some(id) = id else {
            tx.commit()?;
            return Ok(None);
        };
        let changed=tx.execute("UPDATE tasks SET state='running',worker_id=?2,attempts=attempts+1,lease_until=unixepoch()+90,updated_at=unixepoch() WHERE id=?1 AND state='queued'",params![id,worker])?;
        if changed == 0 {
            tx.rollback()?;
            return Ok(None);
        }
        let record=tx.query_row("SELECT id,project_id,title,description,state,priority,worker_id,attempts,max_attempts,budget_usd,output,error FROM tasks WHERE id=?1",[&id],task_from_row)?;
        tx.execute(
            "INSERT INTO events(id,ts,kind,payload) VALUES(?1,unixepoch(),'task.claimed',?2)",
            params![Uuid::new_v4().to_string(), id],
        )?;
        tx.commit()?;
        Ok(Some(record))
    }
    pub fn finish_task(
        &self,
        id: &str,
        worker: &str,
        success: bool,
        output: &str,
        error: &str,
    ) -> anyhow::Result<()> {
        let mut c = self
            .conn
            .lock()
            .map_err(|_| anyhow::anyhow!("database mutex poisoned"))?;
        let tx = c.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let (attempts, max_attempts, owner): (u32, u32, Option<String>) = tx.query_row(
            "SELECT attempts,max_attempts,worker_id FROM tasks WHERE id=?1",
            [id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )?;
        if owner.as_deref() != Some(worker) {
            anyhow::bail!("task is not leased to this worker")
        }
        let state = if success {
            "succeeded"
        } else if attempts < max_attempts {
            "queued"
        } else {
            "failed"
        };
        let delay = if state == "queued" {
            (2_i64.pow(attempts.min(8))).min(300)
        } else {
            0
        };
        tx.execute("UPDATE tasks SET state=?2,worker_id=NULL,lease_until=NULL,output=?3,error=?4,next_run_at=unixepoch()+?5,updated_at=unixepoch() WHERE id=?1",params![id,state,output,if error.is_empty(){None}else{Some(error)},delay])?;
        tx.execute(
            "INSERT INTO events(id,ts,kind,payload) VALUES(?1,unixepoch(),?2,?3)",
            params![
                Uuid::new_v4().to_string(),
                if success {
                    "task.succeeded"
                } else if state == "queued" {
                    "task.retry_scheduled"
                } else {
                    "task.failed"
                },
                id
            ],
        )?;
        tx.commit()?;
        Ok(())
    }
    pub fn list_tasks(&self, limit: u32) -> anyhow::Result<Vec<TaskRecord>> {
        let c = self
            .conn
            .lock()
            .map_err(|_| anyhow::anyhow!("database mutex poisoned"))?;
        let mut q=c.prepare("SELECT id,project_id,title,description,state,priority,worker_id,attempts,max_attempts,budget_usd,output,error FROM tasks ORDER BY created_at DESC LIMIT ?1")?;
        let rows = q.query_map([limit], task_from_row)?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }

    pub fn heartbeat_task(&self, id: &str, worker: &str) -> anyhow::Result<bool> {
        let c = self
            .conn
            .lock()
            .map_err(|_| anyhow::anyhow!("database mutex poisoned"))?;
        let n=c.execute("UPDATE tasks SET lease_until=unixepoch()+90,updated_at=unixepoch() WHERE id=?1 AND state='running' AND worker_id=?2",params![id,worker])?;
        Ok(n > 0)
    }
    pub fn requeue_expired_tasks(&self) -> anyhow::Result<u64> {
        let c = self
            .conn
            .lock()
            .map_err(|_| anyhow::anyhow!("database mutex poisoned"))?;
        let n=c.execute("UPDATE tasks SET state=CASE WHEN attempts<max_attempts THEN 'queued' ELSE 'failed' END,worker_id=NULL,lease_until=NULL,error='worker lease expired',next_run_at=unixepoch()+5,updated_at=unixepoch() WHERE state='running' AND lease_until<unixepoch()",[])?;
        Ok(n as u64)
    }
}

/// Releases the global runtime lock if a run is abandoned without being
/// durably finished.
///
/// `finish_*_run` deletes the lock inside its transaction; this guard covers
/// the paths where finishing fails or is skipped, so one error cannot wedge
/// the runtime forever.
pub struct RuntimeLockGuard {
    store: Store,
    run: String,
    armed: bool,
}

impl RuntimeLockGuard {
    pub fn new(store: Store, run: String) -> Self {
        Self {
            store,
            run,
            armed: true,
        }
    }
    pub fn run_id(&self) -> &str {
        &self.run
    }
    /// Disarms the guard once the run was durably finished.
    pub fn completed(&mut self, finished: bool) {
        if finished {
            self.armed = false;
        }
    }
}

impl Drop for RuntimeLockGuard {
    fn drop(&mut self) {
        if !self.armed {
            return;
        }
        if let Err(e) = self.store.release_runtime_lock(&self.run) {
            tracing::error!(run = %self.run, error = %e, "failed to release runtime lock");
        }
    }
}

/// Tightens filesystem permissions (owner-only) on Unix; a no-op elsewhere.
fn restrict_permissions(path: &Path, mode: u32) -> anyhow::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        match std::fs::metadata(path) {
            Ok(_) => std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode))?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(e.into()),
        }
    }
    #[cfg(not(unix))]
    let _ = (path, mode);
    Ok(())
}

#[cfg(test)]
mod event_journal_tests {
    use super::*;
    #[test]
    fn event_cursor_is_monotonic_and_paginates() {
        let d = tempfile::tempdir().unwrap();
        let store = Store::open(&d.path().join("events.sqlite3")).unwrap();
        store.event("test.one", "a").unwrap();
        store.event("test.two", "b").unwrap();
        let first = store.list_events_since(0, 1).unwrap();
        assert_eq!(first.len(), 1);
        let cursor = first[0]["cursor"].as_i64().unwrap();
        let second = store.list_events_since(cursor, 10).unwrap();
        assert_eq!(second.len(), 1);
        assert!(second[0]["cursor"].as_i64().unwrap() > cursor);
        assert_eq!(second[0]["kind"], "test.two");
    }

    #[test]
    fn presupuesto_reserva_rechaza_por_limite_y_libera() {
        let d = tempfile::tempdir().unwrap();
        let store = Store::open(&d.path().join("budget.sqlite3")).unwrap();
        assert!(store.reserve_budget("uno", 3.0, 5.0).unwrap());
        assert!(!store.reserve_budget("dos", 3.0, 5.0).unwrap());
        store.release_budget("uno").unwrap();
        assert!(store.reserve_budget("dos", 3.0, 5.0).unwrap());
        assert!(!store.reserve_budget("tres", 3.0, 5.0).unwrap());
    }
}

#[cfg(test)]
mod file_trigger_tests {
    use super::*;
    use crate::local_automation::{Action, Trigger, WorkflowSpec};

    #[test]
    fn file_trigger_baselines_then_queues_only_after_change() {
        let dir = tempfile::tempdir().unwrap();
        let db = dir.path().join("aflyx.sqlite3");
        let root = dir.path().join("workspace");
        std::fs::create_dir_all(&root).unwrap();
        let watched = root.join("input.txt");
        std::fs::write(&watched, "one").unwrap();
        let store = Store::open(&db).unwrap();
        let spec = WorkflowSpec {
            name: "watch-input".into(),
            trigger: Trigger::FileChanged {
                path: "input.txt".into(),
                poll_seconds: 10,
            },
            actions: vec![Action::Delay { milliseconds: 1 }],
            max_runtime_seconds: 10,
            enabled: false,
        };
        let id = store.create_local_workflow(&spec).unwrap();
        assert!(store.approve_local_workflow(&id).unwrap());
        assert_eq!(
            store.poll_file_changed_workflows(&root, 100, 128).unwrap(),
            0
        ); // initial baseline
        std::thread::sleep(std::time::Duration::from_millis(5));
        std::fs::write(&watched, "one changed").unwrap();
        assert_eq!(
            store.poll_file_changed_workflows(&root, 111, 128).unwrap(),
            1
        );
        let due = store.claim_due_local_workflows(111).unwrap();
        assert_eq!(due.len(), 1);
        assert_eq!(due[0].0, id);
        let fp = crate::local_automation::file_fingerprint(&root, &watched).unwrap();
        store
            .rebase_file_trigger_after_run(&due[0].2, &fp, 111, 121)
            .unwrap();
        store
            .finish_local_workflow_run(&due[0].2, true, &serde_json::json!({}), "")
            .unwrap();
        assert_eq!(
            store.poll_file_changed_workflows(&root, 121, 128).unwrap(),
            0
        );
    }
}

#[cfg(test)]
mod runtime_lock_tests {
    use super::*;
    use crate::local_automation::{Action, Trigger, WorkflowSpec};

    fn store_with_workflow() -> (tempfile::TempDir, Store, String) {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("aflyx.sqlite3")).unwrap();
        let spec = WorkflowSpec {
            name: "lock-test".into(),
            trigger: Trigger::Interval { every_seconds: 60 },
            actions: vec![Action::Delay { milliseconds: 1 }],
            max_runtime_seconds: 10,
            enabled: false,
        };
        let id = store.create_local_workflow(&spec).unwrap();
        assert!(store.approve_local_workflow(&id).unwrap());
        (dir, store, id)
    }

    #[test]
    fn guard_releases_runtime_lock_when_a_run_is_abandoned() {
        let (_dir, store, id) = store_with_workflow();
        let run = store.begin_local_workflow_run(&id).unwrap();
        {
            // Dropped without completing: the lock must be released.
            let _guard = RuntimeLockGuard::new(store.clone(), run);
        }
        let second = store.begin_local_workflow_run(&id).unwrap();
        store
            .finish_local_workflow_run(&second, true, &serde_json::json!({}), "")
            .unwrap();
    }

    #[test]
    fn release_runtime_lock_only_removes_its_owner() {
        let (_dir, store, id) = store_with_workflow();
        let run = store.begin_local_workflow_run(&id).unwrap();
        store.release_runtime_lock("some-other-run").unwrap();
        assert!(store.begin_local_workflow_run(&id).is_err());
        store.release_runtime_lock(&run).unwrap();
        let second = store.begin_local_workflow_run(&id).unwrap();
        store
            .finish_local_workflow_run(&second, true, &serde_json::json!({}), "")
            .unwrap();
    }
}

#[cfg(test)]
mod memory_search_tests {
    use super::*;
    use crate::memory::{MemoryDraft, MemoryKind};

    fn draft(content: &str) -> MemoryDraft {
        MemoryDraft {
            scope: "project".into(),
            scope_id: "p".into(),
            kind: MemoryKind::ProjectFact,
            content: content.into(),
            source: "test".into(),
            confidence: 0.9,
            user_consented: true,
            expires_at: None,
        }
    }

    #[test]
    fn search_memories_treats_like_wildcards_literally() {
        let d = tempfile::tempdir().unwrap();
        let store = Store::open(&d.path().join("mem.sqlite3")).unwrap();
        for content in [
            "progress is 100% done",
            "progress is 100x done",
            "snake_case name",
            "snakeXcase name",
        ] {
            store.save_memory(&draft(content)).unwrap();
        }
        let percent = store.search_memories("project", "p", "100%", 10).unwrap();
        assert_eq!(percent.len(), 1);
        assert!(percent[0].content.contains("100% done"));
        let underscore = store
            .search_memories("project", "p", "snake_case", 10)
            .unwrap();
        assert_eq!(underscore.len(), 1);
        assert!(underscore[0].content.contains("snake_case"));
    }
}

#[cfg(test)]
mod permissions_tests {
    #[cfg(unix)]
    #[test]
    fn database_and_sidecars_are_owner_only() {
        use super::*;
        use std::os::unix::fs::PermissionsExt;
        let d = tempfile::tempdir().unwrap();
        let db = d.path().join("nested").join("aflyx.sqlite3");
        let _store = Store::open(&db).unwrap();
        let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(db.parent().unwrap()), 0o700);
        for suffix in ["", "-wal", "-shm"] {
            let mut p = db.as_os_str().to_os_string();
            p.push(suffix);
            let path = Path::new(&p);
            if path.exists() {
                assert_eq!(mode(path), 0o600, "{}", path.display());
            }
        }
    }

    #[test]
    fn sessions_list_messages_y_stats_reales() {
        use super::*;
        let dir = std::env::temp_dir().join(format!("aflyx-session-api-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let store = Store::open(&dir.join("db.sqlite")).expect("abrir store");
        let response = crate::models::ChatResponse {
            id: "r1".into(),
            provider: "local".into(),
            model: "test".into(),
            content: "respuesta".into(),
            usage: crate::models::Usage {
                input_tokens: 1,
                output_tokens: 2,
                cost_usd: 0.0,
                cost_is_estimate: true,
            },
            fallback_count: 0,
            tool_calls: Vec::new(),
        };
        let messages = vec![crate::models::Message {
            role: crate::models::Role::User,
            content: "hola".into(),
            ..Default::default()
        }];
        store
            .save_chat("s1", &messages, &response)
            .expect("guardar chat");
        assert_eq!(store.list_sessions(10).expect("listar").len(), 1);
        assert!(store.list_messages("s1", 10).expect("mensajes").len() >= 2);
        assert_eq!(store.session_stats().expect("stats")["sessions"], 1);
        assert!(store.rename_session("s1", "nombre").expect("renombrar"));
        assert!(
            store
                .create_session("s2")
                .expect("crear")
                .get("id")
                .is_some()
        );
        assert!(
            store
                .update_session("s2", &serde_json::json!({"title":"demo"}))
                .is_ok()
        );
        assert!(
            store
                .set_session_env("s2", &serde_json::json!({"PWD":"/tmp"}))
                .is_ok()
        );
        assert_eq!(store.session_env("s2").expect("env")["PWD"], "/tmp");
        store
            .put_instruction("s2", "style", "conciso")
            .expect("instrucción");
        assert_eq!(
            store
                .instruction_entries("s2")
                .expect("instrucciones")
                .len(),
            1
        );
        let inbox_id = store
            .add_inbox("s2", &serde_json::json!({"question":"q"}))
            .expect("inbox");
        assert_eq!(store.inbox("s2").expect("inbox list").len(), 1);
        assert!(
            store
                .update_inbox("s2", &inbox_id, &serde_json::json!({"question":"q2"}))
                .expect("update inbox")
        );
        assert!(store.cancel_inbox("s2", &inbox_id).expect("cancel inbox"));
        let form_id = store
            .add_form("s2", &serde_json::json!({"fields":[]}))
            .expect("form");
        assert!(store.get_form("s2", &form_id).expect("get form").is_some());
        assert!(
            store
                .reply_form("s2", &form_id, &serde_json::json!({"answer":"ok"}))
                .expect("reply form")
        );
        let permission_id = store
            .add_permission("s2", &serde_json::json!({"action":"bash"}))
            .expect("permission");
        assert!(
            store
                .get_permission("s2", &permission_id)
                .expect("get permission")
                .is_some()
        );
        assert!(
            store
                .reply_permission("s2", &permission_id, &serde_json::json!({"reply":"allow"}))
                .expect("reply permission")
        );
        assert_eq!(store.permissions("s2").expect("permissions").len(), 1);
        assert!(store.fork_session("s1", "s3").expect("fork") >= 2);
        assert!(store.remove_session("s1").expect("borrar"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
