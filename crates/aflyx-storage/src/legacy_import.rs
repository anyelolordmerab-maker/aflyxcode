//! Row-preserving, non-destructive snapshot import for the pre-vendor AflyxCode SQLite store.
//!
//! The legacy schema is not structurally compatible with the vendor schema. This importer therefore
//! preserves every user table as an isolated `aflyx_legacy_*` archive table and records the source schema SQL in the canonical database.
//! It deliberately does not pretend that archived rows are already mapped to vendor domain records.
//! The source database is never modified or deleted.

use std::path::Path;

use rusqlite::{OptionalExtension, params};

use crate::Database;

const ATTACH_ALIAS: &str = "aflyx_legacy_source";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LegacyImportReport {
    pub source: String,
    pub table_count: usize,
    pub row_count: u64,
    pub already_imported: bool,
}

/// Copy all user tables from a legacy AflyxCode SQLite database into namespaced archive tables.
///
/// The operation is atomic in the destination database and idempotent by canonical source path.
/// Existing destination tables are never overwritten. The original database remains untouched.
/// Row values and source schema definitions are archived; indexes, triggers and constraints are not
/// recreated on archive tables. A later domain migration must map rows into vendor tables explicitly.
pub fn import_legacy_database(
    destination: &Database,
    source: &Path,
) -> anyhow::Result<LegacyImportReport> {
    anyhow::ensure!(
        source.is_file(),
        "legacy database does not exist: {}",
        source.display()
    );
    anyhow::ensure!(
        destination.path.as_path() != Path::new(":memory:"),
        "legacy import requires a persistent destination database"
    );
    let source = source.canonicalize()?;
    if destination.path.exists() {
        let target = destination.path.canonicalize()?;
        anyhow::ensure!(
            source != target,
            "source and destination databases must differ"
        );
    }
    let source_key = source.to_string_lossy().into_owned();
    let source_sql = source_key.clone();

    destination.with(|connection| {
        connection.execute(
            "ATTACH DATABASE ?1 AS aflyx_legacy_source",
            params![source_sql],
        )?;
        Ok(())
    })?;

    let imported = destination.immediate(|connection| {
        connection.execute_batch(
            "CREATE TABLE IF NOT EXISTS aflyx_legacy_imports (
                source_path TEXT PRIMARY KEY,
                imported_at_ms INTEGER NOT NULL,
                table_count INTEGER NOT NULL,
                row_count INTEGER NOT NULL
            )",
        )?;

        let previous = connection
            .query_row(
                "SELECT table_count, row_count FROM aflyx_legacy_imports WHERE source_path = ?1",
                params![source_key],
                |row| Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?)),
            )
            .optional()?;
        if let Some((table_count, row_count)) = previous {
            return Ok(LegacyImportReport {
                source: source_key.clone(),
                table_count: table_count.max(0) as usize,
                row_count: row_count.max(0) as u64,
                already_imported: true,
            });
        }

        let schema_exists: bool = connection.query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name='aflyx_legacy_schema')",
            [],
            |row| row.get(0),
        )?;
        anyhow::ensure!(!schema_exists, "refusing to overwrite legacy schema archive");
        connection.execute_batch(
            "CREATE TABLE aflyx_legacy_schema AS
             SELECT type, name, tbl_name, sql
             FROM aflyx_legacy_source.sqlite_master
             WHERE name NOT LIKE 'sqlite_%'
             ORDER BY type, name",
        )?;

        let tables = {
            let mut statement = connection.prepare(
                "SELECT name FROM aflyx_legacy_source.sqlite_master
                 WHERE type = 'table' AND name NOT LIKE 'sqlite_%'
                 ORDER BY name",
            )?;
            let rows = statement.query_map([], |row| row.get::<_, String>(0))?;
            rows.collect::<rusqlite::Result<Vec<_>>>()?
        };
        let mut total_rows = 0i64;
        for table in &tables {
            let escaped = table.replace('"', "\"\"");
            let archived = format!("aflyx_legacy_{table}");
            let archived_escaped = archived.replace('"', "\"\"");
            let exists: bool = connection.query_row(
                "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name=?1)",
                params![archived],
                |row| row.get(0),
            )?;
            anyhow::ensure!(
                !exists,
                "refusing to overwrite existing archive table {archived}"
            );

            connection.execute_batch(&format!(
                "CREATE TABLE \"{archived_escaped}\" AS
                 SELECT * FROM {ATTACH_ALIAS}.\"{escaped}\""
            ))?;
            let count: i64 = connection.query_row(
                &format!("SELECT COUNT(*) FROM \"{archived_escaped}\""),
                [],
                |row| row.get(0),
            )?;
            total_rows = total_rows.saturating_add(count);
        }

        connection.execute(
            "INSERT INTO aflyx_legacy_imports
             (source_path, imported_at_ms, table_count, row_count)
             VALUES (?1, ?2, ?3, ?4)",
            params![
                source_key,
                crate::db::now_ms(),
                tables.len() as i64,
                total_rows
            ],
        )?;

        Ok(LegacyImportReport {
            source: source_key.clone(),
            table_count: tables.len(),
            row_count: total_rows.max(0) as u64,
            already_imported: false,
        })
    });

    let detached = destination.with(|connection| {
        connection.execute_batch("DETACH DATABASE aflyx_legacy_source")?;
        Ok(())
    });

    match (imported, detached) {
        (Ok(report), Ok(())) => Ok(report),
        (Err(error), _) => Err(error),
        (Ok(_), Err(error)) => Err(error.into()),
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LegacyTaskImportReport {
    pub source: String,
    pub tasks_imported: u64,
    pub dependencies_imported: u64,
    pub already_imported: bool,
}

/// Semantically migrate the old task queue into the vendor task tables, preserving task IDs,
/// dependency edges, budget, attempts and ownership. Legacy timestamps are seconds; vendor
/// timestamps are milliseconds. The source database is attached read-only by convention and
/// is never updated or removed.
pub fn import_legacy_tasks(
    destination: &Database,
    source: &Path,
) -> anyhow::Result<LegacyTaskImportReport> {
    anyhow::ensure!(
        source.is_file(),
        "legacy database does not exist: {}",
        source.display()
    );
    anyhow::ensure!(
        destination.path.as_path() != Path::new(":memory:"),
        "legacy task import requires a persistent destination database"
    );
    let source = source.canonicalize()?;
    if destination.path.exists() {
        let target = destination.path.canonicalize()?;
        anyhow::ensure!(
            source != target,
            "source and destination databases must differ"
        );
    }
    let source_key = source.to_string_lossy().into_owned();

    destination.with(|connection| {
        connection.execute(
            "ATTACH DATABASE ?1 AS aflyx_legacy_source",
            params![source_key],
        )?;
        Ok(())
    })?;

    let imported = destination.immediate(|connection| {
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
                 WHERE source_path = ?1 AND domain = 'tasks'",
                params![source_key],
                |row| Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?)),
            )
            .optional()?;
        if let Some((tasks, dependencies)) = previous {
            return Ok(LegacyTaskImportReport {
                source: source_key.clone(),
                tasks_imported: tasks.max(0) as u64,
                dependencies_imported: dependencies.max(0) as u64,
                already_imported: true,
            });
        }

        let has_tasks: bool = connection.query_row(
            "SELECT EXISTS(
                SELECT 1 FROM aflyx_legacy_source.sqlite_master
                WHERE type = 'table' AND name = 'tasks'
            )",
            [],
            |row| row.get(0),
        )?;
        if !has_tasks {
            connection.execute(
                "INSERT INTO aflyx_legacy_domain_imports
                 (source_path, domain, imported_at_ms, primary_count, relation_count)
                 VALUES (?1, 'tasks', ?2, 0, 0)",
                params![source_key, crate::db::now_ms()],
            )?;
            return Ok(LegacyTaskImportReport {
                source: source_key.clone(),
                tasks_imported: 0,
                dependencies_imported: 0,
                already_imported: false,
            });
        }

        let unsupported: i64 = connection.query_row(
            "SELECT COUNT(*) FROM aflyx_legacy_source.tasks
             WHERE state NOT IN ('queued', 'pending', 'running', 'succeeded', 'done', 'failed', 'cancelled')",
            [],
            |row| row.get(0),
        )?;
        anyhow::ensure!(
            unsupported == 0,
            "legacy task import found {unsupported} unsupported task states"
        );

        connection.execute_batch(
            "INSERT INTO aflyx_task
             (id, project_id, title, description, state, priority, worker_id, attempts,
              max_attempts, budget_usd, output, error, lease_until, next_run_at,
              time_created, time_updated)
             SELECT id, project_id, title, description,
                    CASE state
                      WHEN 'queued' THEN 'pending'
                      WHEN 'succeeded' THEN 'done'
                      ELSE state
                    END,
                    priority, worker_id, attempts, max_attempts, budget_usd,
                    output, error,
                    CASE WHEN lease_until IS NULL THEN NULL ELSE lease_until * 1000 END,
                    next_run_at * 1000,
                    created_at * 1000,
                    updated_at * 1000
             FROM aflyx_legacy_source.tasks",
        )?;

        let has_dependencies: bool = connection.query_row(
            "SELECT EXISTS(
                SELECT 1 FROM aflyx_legacy_source.sqlite_master
                WHERE type = 'table' AND name = 'task_dependencies'
            )",
            [],
            |row| row.get(0),
        )?;
        if has_dependencies {
            connection.execute_batch(
                "INSERT INTO aflyx_task_dependency (task_id, depends_on)
                 SELECT task_id, depends_on
                 FROM aflyx_legacy_source.task_dependencies",
            )?;
        }

        let tasks: i64 = connection.query_row(
            "SELECT COUNT(*) FROM aflyx_legacy_source.tasks",
            [],
            |row| row.get(0),
        )?;
        let dependencies: i64 = if has_dependencies {
            connection.query_row(
                "SELECT COUNT(*) FROM aflyx_legacy_source.task_dependencies",
                [],
                |row| row.get(0),
            )?
        } else {
            0
        };
        connection.execute(
            "INSERT INTO aflyx_legacy_domain_imports
             (source_path, domain, imported_at_ms, primary_count, relation_count)
             VALUES (?1, 'tasks', ?2, ?3, ?4)",
            params![source_key, crate::db::now_ms(), tasks, dependencies],
        )?;

        Ok(LegacyTaskImportReport {
            source: source_key.clone(),
            tasks_imported: tasks.max(0) as u64,
            dependencies_imported: dependencies.max(0) as u64,
            already_imported: false,
        })
    });

    let detached = destination.with(|connection| {
        connection.execute_batch("DETACH DATABASE aflyx_legacy_source")?;
        Ok(())
    });

    match (imported, detached) {
        (Ok(report), Ok(())) => Ok(report),
        (Err(error), _) => Err(error),
        (Ok(_), Err(error)) => Err(error.into()),
    }
}

/// Read-only inventory of legacy session state before any semantic migration is attempted.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LegacySessionInspectionReport {
    pub source: String,
    pub sessions: u64,
    pub messages: u64,
    pub orphan_messages: u64,
    pub user_messages: u64,
    pub assistant_messages: u64,
    pub tool_messages: u64,
    pub system_messages: u64,
    pub unknown_role_messages: u64,
    pub sessions_with_location_hint: u64,
    pub sessions_without_location_hint: u64,
    pub metadata_rows: u64,
    pub inbox_rows: u64,
    pub form_rows: u64,
    pub permission_rows: u64,
    pub instruction_rows: u64,
    pub environment_rows: u64,
    pub orphan_inbox_rows: u64,
    pub orphan_form_rows: u64,
    pub orphan_permission_rows: u64,
    pub orphan_instruction_rows: u64,
    pub orphan_environment_rows: u64,
    pub malformed_inbox_json: u64,
    pub malformed_form_json: u64,
    pub malformed_permission_json: u64,
    pub malformed_environment_json: u64,
    /// Extra rows that make a session metadata key ambiguous (same session_id + key).
    pub duplicate_metadata_entries: u64,
    /// Extra rows that make a session instruction key ambiguous (same session_id + key).
    pub duplicate_instruction_entries: u64,
}

/// Inspect legacy session data without changing either database.
///
/// Location hints are counted only for explicit metadata keys (directory, cwd,
/// working_dir, working_directory, project_path); this function does not infer a
/// session's historical directory from the current process or workspace.
pub fn inspect_legacy_sessions(
    destination: &Database,
    source: &Path,
) -> anyhow::Result<LegacySessionInspectionReport> {
    anyhow::ensure!(
        source.is_file(),
        "legacy database does not exist: {}",
        source.display()
    );
    anyhow::ensure!(
        destination.path.as_path() != Path::new(":memory:"),
        "legacy session inspection requires a persistent destination database"
    );
    let source = source.canonicalize()?;
    if destination.path.exists() {
        let target = destination.path.canonicalize()?;
        anyhow::ensure!(
            source != target,
            "source and destination databases must differ"
        );
    }
    let source_key = source.to_string_lossy().into_owned();
    destination.with(|connection| {
        connection.execute(
            "ATTACH DATABASE ?1 AS aflyx_legacy_source",
            params![source_key],
        )?;
        Ok(())
    })?;

    let inspected = destination.with(|connection| {
        let has_table = |table: &str| -> rusqlite::Result<bool> {
            connection.query_row(
                "SELECT EXISTS(SELECT 1 FROM aflyx_legacy_source.sqlite_master WHERE type='table' AND name=?1)",
                [table],
                |row| row.get(0),
            )
        };
        let count = |table: &str| -> rusqlite::Result<u64> {
            if !has_table(table)? {
                return Ok(0);
            }
            let sql = format!("SELECT COUNT(*) FROM aflyx_legacy_source.\"{table}\"");
            Ok(connection.query_row(&sql, [], |row| row.get::<_, i64>(0))?.max(0) as u64)
        };

        let sessions = count("sessions")?;
        let messages = count("messages")?;
        let orphan_messages = if has_table("messages")? && has_table("sessions")? {
            connection.query_row(
                "SELECT COUNT(*) FROM aflyx_legacy_source.messages m
                 LEFT JOIN aflyx_legacy_source.sessions s ON s.id = m.session_id
                 WHERE s.id IS NULL",
                [],
                |row| row.get::<_, i64>(0),
            )?.max(0) as u64
        } else {
            messages
        };
        let role_count = |role: &str| -> rusqlite::Result<u64> {
            if !has_table("messages")? {
                return Ok(0);
            }
            Ok(connection.query_row(
                "SELECT COUNT(*) FROM aflyx_legacy_source.messages WHERE lower(role) = ?1",
                [role],
                |row| row.get::<_, i64>(0),
            )?.max(0) as u64)
        };
        let user_messages = role_count("user")?;
        let assistant_messages = role_count("assistant")?;
        let tool_messages = role_count("tool")?;
        let system_messages = role_count("system")?;
        let known_roles = user_messages + assistant_messages + tool_messages + system_messages;
        let unknown_role_messages = messages.saturating_sub(known_roles);
        let sessions_with_location_hint = if has_table("sessions")? && has_table("session_meta")? {
            connection.query_row(
                "SELECT COUNT(DISTINCT s.id) FROM aflyx_legacy_source.sessions s
                 JOIN aflyx_legacy_source.session_meta m ON m.session_id = s.id
                 WHERE lower(m.key) IN ('directory','cwd','working_dir','working_directory','project_path')
                   AND trim(m.value) <> ''",
                [],
                |row| row.get::<_, i64>(0),
            )?.max(0) as u64
        } else {
            0
        };
        let auxiliary = |table: &str| count(table);
        let orphan_auxiliary = |table: &str| -> rusqlite::Result<u64> {
            if !has_table(table)? || !has_table("sessions")? {
                return Ok(0);
            }
            let sql = format!(
                "SELECT COUNT(*) FROM aflyx_legacy_source.\"{table}\" t
                 LEFT JOIN aflyx_legacy_source.sessions s ON s.id = t.session_id
                 WHERE s.id IS NULL"
            );
            Ok(connection.query_row(&sql, [], |row| row.get::<_, i64>(0))?.max(0) as u64)
        };
        let duplicate_session_keys = |table: &str| -> rusqlite::Result<u64> {
            if !has_table(table)? {
                return Ok(0);
            }
            let sql = format!(
                "SELECT COALESCE(SUM(entry_count - 1), 0) FROM (
                    SELECT COUNT(*) AS entry_count
                    FROM aflyx_legacy_source.\"{table}\"
                    GROUP BY session_id, key
                    HAVING COUNT(*) > 1
                )"
            );
            Ok(connection.query_row(&sql, [], |row| row.get::<_, i64>(0))?.max(0) as u64)
        };
        let malformed_json = |table: &str, column: &str| -> rusqlite::Result<u64> {
            if !has_table(table)? {
                return Ok(0);
            }
            let sql = format!("SELECT \"{column}\" FROM aflyx_legacy_source.\"{table}\"");
            let mut statement = connection.prepare(&sql)?;
            let rows = statement.query_map([], |row| row.get::<_, String>(0))?;
            let mut malformed = 0u64;
            for row in rows {
                let value = row?;
                if serde_json::from_str::<serde_json::Value>(&value).is_err() {
                    malformed = malformed.saturating_add(1);
                }
            }
            Ok(malformed)
        };
        Ok(LegacySessionInspectionReport {
            source: source_key.clone(),
            sessions,
            messages,
            orphan_messages,
            user_messages,
            assistant_messages,
            tool_messages,
            system_messages,
            unknown_role_messages,
            sessions_with_location_hint,
            sessions_without_location_hint: sessions.saturating_sub(sessions_with_location_hint),
            metadata_rows: auxiliary("session_meta")?,
            inbox_rows: auxiliary("session_inbox")?,
            form_rows: auxiliary("session_forms")?,
            permission_rows: auxiliary("session_permissions")?,
            instruction_rows: auxiliary("session_instructions")?,
            environment_rows: auxiliary("session_environment")?,
            orphan_inbox_rows: orphan_auxiliary("session_inbox")?,
            orphan_form_rows: orphan_auxiliary("session_forms")?,
            orphan_permission_rows: orphan_auxiliary("session_permissions")?,
            orphan_instruction_rows: orphan_auxiliary("session_instructions")?,
            orphan_environment_rows: orphan_auxiliary("session_environment")?,
            malformed_inbox_json: malformed_json("session_inbox", "payload")?,
            malformed_form_json: malformed_json("session_forms", "payload")?,
            malformed_permission_json: malformed_json("session_permissions", "payload")?,
            malformed_environment_json: malformed_json("session_environment", "value")?,
            duplicate_metadata_entries: duplicate_session_keys("session_meta")?,
            duplicate_instruction_entries: duplicate_session_keys("session_instructions")?,
        })
    });

    let detached = destination.with(|connection| {
        connection.execute_batch("DETACH DATABASE aflyx_legacy_source")?;
        Ok(())
    });
    match (inspected, detached) {
        (Ok(report), Ok(())) => Ok(report),
        (Err(error), _) => Err(error),
        (Ok(_), Err(error)) => Err(error.into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn inspects_legacy_sessions_without_mutating_source_or_destination() {
        let directory = tempfile::tempdir().unwrap();
        let source = directory.path().join("legacy-session-inspection.sqlite");
        let destination_path = directory.path().join("vendor-session-inspection.sqlite");
        let source_db = rusqlite::Connection::open(&source).unwrap();
        source_db.execute_batch(
            "CREATE TABLE sessions(id TEXT PRIMARY KEY, created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL);
             CREATE TABLE messages(id TEXT PRIMARY KEY, session_id TEXT NOT NULL, role TEXT NOT NULL, content TEXT NOT NULL, created_at INTEGER NOT NULL);
             CREATE TABLE session_meta(session_id TEXT NOT NULL, key TEXT NOT NULL, value TEXT NOT NULL, updated_at INTEGER NOT NULL);
             CREATE TABLE session_inbox(id TEXT PRIMARY KEY, session_id TEXT NOT NULL, status TEXT NOT NULL, payload TEXT NOT NULL, created_at INTEGER NOT NULL);
             CREATE TABLE session_forms(id TEXT PRIMARY KEY, session_id TEXT NOT NULL, status TEXT NOT NULL, payload TEXT NOT NULL, created_at INTEGER NOT NULL);
             CREATE TABLE session_permissions(id TEXT PRIMARY KEY, session_id TEXT NOT NULL, status TEXT NOT NULL, payload TEXT NOT NULL, created_at INTEGER NOT NULL);
             CREATE TABLE session_instructions(session_id TEXT NOT NULL, key TEXT NOT NULL, value TEXT NOT NULL, updated_at INTEGER NOT NULL);
             CREATE TABLE session_environment(session_id TEXT PRIMARY KEY, value TEXT NOT NULL, updated_at INTEGER NOT NULL);
             INSERT INTO sessions VALUES ('s1', 10, 20), ('s2', 30, 40);
             INSERT INTO messages VALUES ('m1','s1','user','hello',11), ('m2','s1','assistant','hi',12), ('m3','missing','tool','{}',13), ('m4','s2','other','x',14);
             INSERT INTO session_meta VALUES ('s1','cwd','/workspace',20), ('s1','cwd','/other-workspace',21);
             INSERT INTO session_inbox VALUES ('i1','s1','pending','{}',20);
             INSERT INTO session_forms VALUES ('f1','s1','open','{}',20);
             INSERT INTO session_permissions VALUES ('p1','s1','pending','{}',20);
             INSERT INTO session_instructions VALUES ('s1','system','Be safe',20);
             INSERT INTO session_environment VALUES ('s1','{}',20), ('missing','not-json',21);
             INSERT INTO session_inbox VALUES ('i-orphan','missing','pending','not-json',21);
             INSERT INTO session_forms VALUES ('f-orphan','missing','open','not-json',21);
             INSERT INTO session_permissions VALUES ('p-orphan','missing','pending','not-json',21);
             INSERT INTO session_instructions VALUES ('missing','orphan','x',21), ('s1','system','Second instruction',22);",
        ).unwrap();
        drop(source_db);

        let destination = Database::open(&destination_path, directory.path()).unwrap();
        let report = inspect_legacy_sessions(&destination, &source).unwrap();
        assert_eq!(report.sessions, 2);
        assert_eq!(report.messages, 4);
        assert_eq!(report.orphan_messages, 1);
        assert_eq!(report.user_messages, 1);
        assert_eq!(report.assistant_messages, 1);
        assert_eq!(report.tool_messages, 1);
        assert_eq!(report.unknown_role_messages, 1);
        assert_eq!(report.sessions_with_location_hint, 1);
        assert_eq!(report.sessions_without_location_hint, 1);
        assert_eq!(report.metadata_rows, 2);
        assert_eq!(report.duplicate_metadata_entries, 1);
        assert_eq!(report.inbox_rows, 2);
        assert_eq!(report.form_rows, 2);
        assert_eq!(report.permission_rows, 2);
        assert_eq!(report.instruction_rows, 3);
        assert_eq!(report.duplicate_instruction_entries, 1);
        assert_eq!(report.environment_rows, 2);
        assert_eq!(report.orphan_inbox_rows, 1);
        assert_eq!(report.orphan_form_rows, 1);
        assert_eq!(report.orphan_permission_rows, 1);
        assert_eq!(report.orphan_instruction_rows, 1);
        assert_eq!(report.orphan_environment_rows, 1);
        assert_eq!(report.malformed_inbox_json, 1);
        assert_eq!(report.malformed_form_json, 1);
        assert_eq!(report.malformed_permission_json, 1);
        assert_eq!(report.malformed_environment_json, 1);

        let source_db = rusqlite::Connection::open(&source).unwrap();
        let remaining: i64 = source_db
            .query_row("SELECT COUNT(*) FROM messages", [], |row| row.get(0))
            .unwrap();
        assert_eq!(remaining, 4);
        let destination_tables: i64 = destination.with(|connection| {
            connection.query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name LIKE 'aflyx_legacy_%'",
                [],
                |row| row.get(0),
            )
        }).unwrap();
        assert_eq!(destination_tables, 0);
    }

    #[test]
    fn imports_legacy_tasks_into_vendor_schema_preserving_ids_and_relations() {
        let directory = tempfile::tempdir().unwrap();
        let source = directory.path().join("legacy-tasks.sqlite");
        let destination_path = directory.path().join("vendor-tasks.sqlite");
        let source_db = rusqlite::Connection::open(&source).unwrap();
        source_db.execute_batch(
            "CREATE TABLE tasks(
                id TEXT PRIMARY KEY, project_id TEXT NOT NULL, title TEXT NOT NULL,
                description TEXT NOT NULL, state TEXT NOT NULL, priority INTEGER NOT NULL,
                worker_id TEXT, attempts INTEGER NOT NULL, max_attempts INTEGER NOT NULL,
                budget_usd REAL NOT NULL, output TEXT, error TEXT, lease_until INTEGER,
                next_run_at INTEGER NOT NULL, created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL
             );
             CREATE TABLE task_dependencies(
                task_id TEXT NOT NULL, depends_on TEXT NOT NULL,
                PRIMARY KEY(task_id, depends_on)
             );
             INSERT INTO tasks VALUES
                ('legacy-1','project','parent','desc','succeeded',4,NULL,1,3,2.5,'done',NULL,NULL,0,100,120),
                ('legacy-2','project','child','desc','queued',3,NULL,0,2,5.0,NULL,NULL,NULL,0,110,130);
             INSERT INTO task_dependencies VALUES ('legacy-2','legacy-1');",
        ).unwrap();
        drop(source_db);

        let destination = Database::open(&destination_path, directory.path()).unwrap();
        let first = import_legacy_tasks(&destination, &source).unwrap();
        assert_eq!(first.tasks_imported, 2);
        assert_eq!(first.dependencies_imported, 1);
        assert!(!first.already_imported);

        let parent: (String, i64, f64) = destination
            .with(|connection| {
                connection.query_row(
                    "SELECT state, time_created, budget_usd FROM aflyx_task WHERE id='legacy-1'",
                    [],
                    |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
                )
            })
            .unwrap();
        assert_eq!(parent, ("done".to_string(), 100_000, 2.5));

        let dependency: String = destination
            .with(|connection| {
                connection.query_row(
                    "SELECT depends_on FROM aflyx_task_dependency WHERE task_id='legacy-2'",
                    [],
                    |row| row.get(0),
                )
            })
            .unwrap();
        assert_eq!(dependency, "legacy-1");

        let second = import_legacy_tasks(&destination, &source).unwrap();
        assert!(second.already_imported);
        assert_eq!(second.tasks_imported, 2);

        let original = rusqlite::Connection::open(&source).unwrap();
        let count: i64 = original
            .query_row("SELECT COUNT(*) FROM tasks", [], |row| row.get(0))
            .unwrap();
        assert_eq!(count, 2);
    }

    #[test]
    fn imports_legacy_tables_without_modifying_source_and_is_idempotent() {
        let directory = tempfile::tempdir().unwrap();
        let source = directory.path().join("legacy.sqlite");
        let destination_path = directory.path().join("vendor.sqlite");

        let source_db = rusqlite::Connection::open(&source).unwrap();
        source_db
            .execute_batch(
                "CREATE TABLE tasks(id TEXT PRIMARY KEY, title TEXT NOT NULL);
                 INSERT INTO tasks VALUES ('task-1', 'preserve me');",
            )
            .unwrap();
        drop(source_db);

        let destination = Database::open(&destination_path, directory.path()).unwrap();
        let first = import_legacy_database(&destination, &source).unwrap();
        assert_eq!(first.table_count, 1);
        assert_eq!(first.row_count, 1);
        assert!(!first.already_imported);

        let archived: String = destination
            .with(|connection| {
                connection.query_row(
                    "SELECT title FROM aflyx_legacy_tasks WHERE id='task-1'",
                    [],
                    |row| row.get(0),
                )
            })
            .unwrap();
        assert_eq!(archived, "preserve me");
        let schema_sql: String = destination
            .with(|connection| {
                connection.query_row(
                    "SELECT sql FROM aflyx_legacy_schema WHERE name='tasks'",
                    [],
                    |row| row.get(0),
                )
            })
            .unwrap();
        assert!(schema_sql.contains("CREATE TABLE tasks"));

        let second = import_legacy_database(&destination, &source).unwrap();
        assert!(second.already_imported);
        assert_eq!(second.table_count, 1);

        let original = rusqlite::Connection::open(&source).unwrap();
        let count: i64 = original
            .query_row("SELECT COUNT(*) FROM tasks", [], |row| row.get(0))
            .unwrap();
        assert_eq!(count, 1);
        let _ = fs::metadata(source).unwrap();
    }
}
