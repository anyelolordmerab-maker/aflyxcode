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
/// Row values and source schema definitions are archived; indexes, triggers and constraints are not\n/// recreated on archive tables. A later domain migration must map rows into vendor tables explicitly.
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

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
        assert_eq!(archived, "preserve me");\n        let schema_sql: String = destination\n            .with(|connection| {\n                connection.query_row(\n                    "SELECT sql FROM aflyx_legacy_schema WHERE name='tasks'",\n                    [],\n                    |row| row.get(0),\n                )\n            })\n            .unwrap();\n        assert!(schema_sql.contains("CREATE TABLE tasks"));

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
