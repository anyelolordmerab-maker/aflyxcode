//! Row-preserving, non-destructive snapshot import for the pre-vendor AflyxCode SQLite store.
//!
//! The legacy schema is not structurally compatible with the vendor schema. This importer therefore
//! preserves every user table as an isolated `aflyx_legacy_*` archive table and records the source schema SQL in the canonical database.
//! It deliberately does not pretend that archived rows are already mapped to vendor domain records.
//! The source database is never modified or deleted.

use std::path::Path;

use rusqlite::{params, OptionalExtension};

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
    anyhow::ensure!(source.is_file(), "legacy database does not exist: {}", source.display());
    anyhow::ensure!(
        destination.path.as_path() != Path::new(":memory:"),
        "legacy import requires a persistent destination database"
    );
    let source = source.canonicalize()?;
    if destination.path.exists() {
        let target = destination.path.canonicalize()?;
        anyhow::ensure!(source != target, "source and destination databases must differ");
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

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LegacyWorkflowImportReport {
    pub source: String,
    pub workflows_imported: u64,
    pub runs_imported: u64,
    pub already_imported: bool,
}

/// Migrate legacy workflow definitions and execution history into AflyxCode's
/// vendor-database workflow domain. Specs are deserialized and revalidated against
/// the current schema; unsupported legacy actions abort the entire transaction.
pub fn import_legacy_workflows(
    destination: &Database,
    source: &Path,
) -> anyhow::Result<LegacyWorkflowImportReport> {
    anyhow::ensure!(source.is_file(), "legacy database does not exist: {}", source.display());
    let source = source.canonicalize()?;
    if destination.path.exists() {
        anyhow::ensure!(source != destination.path.canonicalize()?, "source and destination databases must differ");
    }
    let source_key = source.to_string_lossy().into_owned();
    destination.with(|connection| {
        connection.execute("ATTACH DATABASE ?1 AS aflyx_legacy_workflows", params![source_key])?;
        Ok(())
    })?;

    let imported = destination.immediate(|connection| {
        connection.execute_batch(
            "CREATE TABLE IF NOT EXISTS aflyx_legacy_domain_imports (
                source_path TEXT NOT NULL, domain TEXT NOT NULL, imported_at_ms INTEGER NOT NULL,
                primary_count INTEGER NOT NULL, relation_count INTEGER NOT NULL,
                PRIMARY KEY(source_path, domain)
            )",
        )?;
        let previous = connection.query_row(
            "SELECT primary_count, relation_count FROM aflyx_legacy_domain_imports
             WHERE source_path=?1 AND domain='workflows'",
            params![source_key],
            |row| Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?)),
        ).optional()?;
        if let Some((workflows, runs)) = previous {
            return Ok(LegacyWorkflowImportReport {
                source: source_key.clone(),
                workflows_imported: workflows.max(0) as u64,
                runs_imported: runs.max(0) as u64,
                already_imported: true,
            });
        }

        let exists: bool = connection.query_row(
            "SELECT EXISTS(SELECT 1 FROM aflyx_legacy_workflows.sqlite_master
             WHERE type='table' AND name='workflows')",
            [], |row| row.get(0),
        )?;
        if !exists {
            connection.execute(
                "INSERT INTO aflyx_legacy_domain_imports VALUES (?1,'workflows',?2,0,0)",
                params![source_key, crate::db::now_ms()],
            )?;
            return Ok(LegacyWorkflowImportReport {
                source: source_key.clone(), workflows_imported: 0, runs_imported: 0,
                already_imported: false,
            });
        }

        let mut statement = connection.prepare(
            "SELECT id, spec, approved, enabled, next_run_at, trigger_state,
                    time_created, time_updated, directory
             FROM aflyx_legacy_workflows.workflows ORDER BY id",
        )?;
        let rows = statement.query_map([], |row| Ok((
            row.get::<_, String>(0)?, row.get::<_, String>(1)?, row.get::<_, i64>(2)?,
            row.get::<_, i64>(3)?, row.get::<_, i64>(4)?, row.get::<_, Option<String>>(5)?,
            row.get::<_, i64>(6)?, row.get::<_, i64>(7)?, row.get::<_, String>(8)?,
        )))?;
        let mut workflows = Vec::new();
        for row in rows {
            let (id, spec, approved, enabled, next_run_at, trigger_state, created, updated, directory) = row?;
            let parsed = aflyx_orchestration::spec::WorkflowSpec::parse(&spec)
                .map_err(|error| anyhow::anyhow!("legacy workflow {id} cannot be migrated: {error}"))?;
            let graph_json = parsed.graph.as_ref()
                .map(serde_json::to_string).transpose()?.unwrap_or_default();
            let secret_refs = serde_json::to_string(&parsed.secrets)?;
            workflows.push((id, spec, approved, enabled, next_run_at, trigger_state, created,
                updated, directory, graph_json, secret_refs));
        }
        drop(statement);

        for (id, spec, approved, enabled, next_run_at, trigger_state, created, updated,
             directory, graph_json, secret_refs) in &workflows {
            connection.execute(
                "INSERT INTO aflyx_local_workflow
                 (id,spec,approved,enabled,next_run_at,trigger_state,time_created,time_updated,
                  directory,revision,graph_json,approved_revision,secret_refs)
                 VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,1,?10,?11,?12)",
                params![id,spec,approved,enabled,next_run_at,trigger_state,created,updated,
                    directory,graph_json,if *approved != 0 { 1 } else { 0 },secret_refs],
            )?;
            aflyx_orchestration::runs::insert_version_tx(
                connection, id, 1, spec, secret_refs, graph_json, *updated,
            )?;
        }

        let has_runs: bool = connection.query_row(
            "SELECT EXISTS(SELECT 1 FROM aflyx_legacy_workflows.sqlite_master
             WHERE type='table' AND name='workflow_runs')",
            [], |row| row.get(0),
        )?;
        let mut runs = 0_i64;
        if has_runs {
            let mut statement = connection.prepare(
                "SELECT id, workflow_id, started_at, finished_at, success, result_json, error
                 FROM aflyx_legacy_workflows.workflow_runs ORDER BY id",
            )?;
            let rows = statement.query_map([], |row| Ok((
                row.get::<_, String>(0)?, row.get::<_, String>(1)?, row.get::<_, i64>(2)?,
                row.get::<_, Option<i64>>(3)?, row.get::<_, Option<i64>>(4)?,
                row.get::<_, Option<String>>(5)?, row.get::<_, Option<String>>(6)?,
            )))?;
            for row in rows {
                let (id, workflow_id, started, finished, success, result, error) = row?;
                let parent_exists = workflows.iter().any(|workflow| workflow.0 == workflow_id);
                if !parent_exists {
                    anyhow::bail!("legacy workflow run {id} references missing workflow {workflow_id}");
                }
                connection.execute(
                    "INSERT INTO aflyx_local_workflow_run
                     (id,workflow_id,started_at,finished_at,success,result_json,error)
                     VALUES (?1,?2,?3,?4,?5,?6,?7)",
                    params![id,workflow_id,started,finished,success,result,error],
                )?;
                runs += 1;
            }
        }
        connection.execute(
            "INSERT INTO aflyx_legacy_domain_imports
             VALUES (?1,'workflows',?2,?3,?4)",
            params![source_key, crate::db::now_ms(), workflows.len() as i64, runs],
        )?;
        Ok(LegacyWorkflowImportReport {
            source: source_key.clone(), workflows_imported: workflows.len() as u64,
            runs_imported: runs as u64, already_imported: false,
        })
    });

    let detached = destination.with(|connection| {
        connection.execute_batch("DETACH DATABASE aflyx_legacy_workflows")?;
        Ok(())
    });
    match (imported, detached) {
        (Ok(report), Ok(())) => Ok(report),
        (Err(error), _) => Err(error),
        (Ok(_), Err(error)) => Err(error.into()),
    }
}

/// Semantically migrate the old task queue into the vendor task tables, preserving task IDs,
/// dependency edges, budget, attempts and ownership. Legacy timestamps are seconds; vendor
/// timestamps are milliseconds. The source database is attached read-only by convention and
/// is never updated or removed.
pub fn import_legacy_tasks(
    destination: &Database,
    source: &Path,
) -> anyhow::Result<LegacyTaskImportReport> {
    anyhow::ensure!(source.is_file(), "legacy database does not exist: {}", source.display());
    anyhow::ensure!(
        destination.path.as_path() != Path::new(":memory:"),
        "legacy task import requires a persistent destination database"
    );
    let source = source.canonicalize()?;
    if destination.path.exists() {
        let target = destination.path.canonicalize()?;
        anyhow::ensure!(source != target, "source and destination databases must differ");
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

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

        let parent: (String, i64, f64) = destination.with(|connection| {
            connection.query_row(
                "SELECT state, time_created, budget_usd FROM aflyx_task WHERE id='legacy-1'",
                [],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
        }).unwrap();
        assert_eq!(parent, ("done".to_string(), 100_000, 2.5));

        let dependency: String = destination.with(|connection| {
            connection.query_row(
                "SELECT depends_on FROM aflyx_task_dependency WHERE task_id='legacy-2'",
                [],
                |row| row.get(0),
            )
        }).unwrap();
        assert_eq!(dependency, "legacy-1");

        let second = import_legacy_tasks(&destination, &source).unwrap();
        assert!(second.already_imported);
        assert_eq!(second.tasks_imported, 2);

        let original = rusqlite::Connection::open(&source).unwrap();
        let count: i64 = original.query_row("SELECT COUNT(*) FROM tasks", [], |row| row.get(0)).unwrap();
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
