//! Semantic import of legacy AflyxCode records into the vendor-backed domains.
use aflyx_storage::Database;
use anyhow::Result;
use rusqlite::{OptionalExtension, params};
use std::path::Path;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LegacyWorkflowImportReport {
    pub source: String,
    pub workflows_imported: u64,
    pub runs_imported: u64,
    pub already_imported: bool,
}

/// Imports the old local_workflows and local_workflow_runs tables into the
/// current workflow domain, validating every spec before committing any row.
pub fn import_legacy_workflows(
    destination: &Database,
    source: &Path,
) -> Result<LegacyWorkflowImportReport> {
    anyhow::ensure!(
        source.is_file(),
        "legacy database does not exist: {}",
        source.display()
    );
    let source = source.canonicalize()?;
    if destination.path.exists() {
        anyhow::ensure!(
            source != destination.path.canonicalize()?,
            "source and destination databases must differ"
        );
    }
    let source_key = source.to_string_lossy().into_owned();
    destination.with(|connection| {
        connection.execute(
            "ATTACH DATABASE ?1 AS aflyx_legacy_workflows",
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
                "SELECT primary_count, relation_count FROM aflyx_legacy_domain_imports
                 WHERE source_path=?1 AND domain='workflows'",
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

        let exists: bool = connection.query_row(
            "SELECT EXISTS(SELECT 1 FROM aflyx_legacy_workflows.sqlite_master
             WHERE type='table' AND name='local_workflows')",
            [],
            |row| row.get(0),
        )?;
        if !exists {
            connection.execute(
                "INSERT INTO aflyx_legacy_domain_imports
                 VALUES (?1,'workflows',?2,0,0)",
                params![source_key, aflyx_schema::id::now_ms() as i64],
            )?;
            return Ok(LegacyWorkflowImportReport {
                source: source_key.clone(),
                workflows_imported: 0,
                runs_imported: 0,
                already_imported: false,
            });
        }

        let mut statement = connection.prepare(
            "SELECT id, spec, approved, enabled, next_run_at, trigger_state, created_at, updated_at
             FROM aflyx_legacy_workflows.local_workflows ORDER BY id",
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
        let mut workflows = Vec::new();
        for row in rows {
            let (id, spec, approved, enabled, next_run, trigger_state, created, updated) = row?;
            let parsed = crate::spec::WorkflowSpec::parse(&spec).map_err(|error| {
                anyhow::anyhow!("legacy workflow {id} cannot be migrated: {error}")
            })?;
            let graph_json = parsed
                .graph
                .as_ref()
                .map(serde_json::to_string)
                .transpose()?
                .unwrap_or_default();
            let secret_refs = serde_json::to_string(&parsed.secrets)?;
            workflows.push((
                id,
                spec,
                approved,
                enabled,
                next_run,
                trigger_state,
                created,
                updated,
                graph_json,
                secret_refs,
            ));
        }
        drop(statement);

        for (
            id,
            spec,
            approved,
            enabled,
            next_run,
            trigger_state,
            created,
            updated,
            graph_json,
            secret_refs,
        ) in &workflows
        {
            let created_ms = created.saturating_mul(1000);
            let updated_ms = updated.saturating_mul(1000);
            connection.execute(
                "INSERT INTO aflyx_local_workflow
                 (id,spec,approved,enabled,next_run_at,trigger_state,time_created,time_updated,
                  directory,revision,graph_json,approved_revision,secret_refs)
                 VALUES (?1,?2,?3,?4,?5,?6,?7,?8,'',1,?9,?10,?11)",
                params![
                    id,
                    spec,
                    approved,
                    enabled,
                    next_run.saturating_mul(1000),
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
                secret_refs,
                graph_json,
                updated_ms,
            )?;
        }

        let has_runs: bool = connection.query_row(
            "SELECT EXISTS(SELECT 1 FROM aflyx_legacy_workflows.sqlite_master
             WHERE type='table' AND name='local_workflow_runs')",
            [],
            |row| row.get(0),
        )?;
        let mut run_count = 0_i64;
        if has_runs {
            let mut statement = connection.prepare(
                "SELECT id,workflow_id,started_at,finished_at,success,result_json,error
                 FROM aflyx_legacy_workflows.local_workflow_runs ORDER BY id",
            )?;
            let rows = statement.query_map([], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, i64>(2)?,
                    row.get::<_, Option<i64>>(3)?,
                    row.get::<_, Option<i64>>(4)?,
                    row.get::<_, Option<String>>(5)?,
                    row.get::<_, Option<String>>(6)?,
                ))
            })?;
            for row in rows {
                let (id, workflow_id, started, finished, success, result, error) = row?;
                if !workflows.iter().any(|workflow| workflow.0 == workflow_id) {
                    anyhow::bail!(
                        "legacy workflow run {id} references missing workflow {workflow_id}"
                    );
                }
                connection.execute(
                    "INSERT INTO aflyx_local_workflow_run
                     (id,workflow_id,started_at,finished_at,success,result_json,error)
                     VALUES (?1,?2,?3,?4,?5,?6,?7)",
                    params![
                        id,
                        workflow_id,
                        started.saturating_mul(1000),
                        finished.map(|value| value.saturating_mul(1000)),
                        success,
                        result,
                        error
                    ],
                )?;
                run_count += 1;
            }
        }
        connection.execute(
            "INSERT INTO aflyx_legacy_domain_imports
             VALUES (?1,'workflows',?2,?3,?4)",
            params![
                source_key,
                aflyx_schema::id::now_ms() as i64,
                workflows.len() as i64,
                run_count
            ],
        )?;
        Ok(LegacyWorkflowImportReport {
            source: source_key.clone(),
            workflows_imported: workflows.len() as u64,
            runs_imported: run_count as u64,
            already_imported: false,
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

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LegacyMemoryImportReport {
    pub source: String,
    pub memories_imported: u64,
    pub already_imported: bool,
}

/// Imports the legacy memory journal into the vendor-backed memory table.
///
/// IDs, scopes, content, confidence, provenance, expiry, supersession and
/// forgotten tombstones are retained. Embeddings are deliberately not copied:
/// the old store has none, and the vendor's deterministic fallback can be
/// regenerated lazily without pretending that an embedding model was used.
pub fn import_legacy_memories(
    destination: &Database,
    source: &Path,
) -> Result<LegacyMemoryImportReport> {
    anyhow::ensure!(
        source.is_file(),
        "legacy database does not exist: {}",
        source.display()
    );
    let source = source.canonicalize()?;
    if destination.path.exists() {
        anyhow::ensure!(
            source != destination.path.canonicalize()?,
            "source and destination databases must differ"
        );
    }
    let source_key = source.to_string_lossy().into_owned();
    destination.with(|connection| {
        connection.execute(
            "ATTACH DATABASE ?1 AS aflyx_legacy_memories",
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
                "SELECT primary_count FROM aflyx_legacy_domain_imports
                 WHERE source_path=?1 AND domain='memories'",
                params![source_key],
                |row| row.get::<_, i64>(0),
            )
            .optional()?;
        if let Some(count) = previous {
            return Ok(LegacyMemoryImportReport {
                source: source_key.clone(),
                memories_imported: count.max(0) as u64,
                already_imported: true,
            });
        }

        let exists: bool = connection.query_row(
            "SELECT EXISTS(SELECT 1 FROM aflyx_legacy_memories.sqlite_master
             WHERE type='table' AND name='memories')",
            [],
            |row| row.get(0),
        )?;
        if !exists {
            connection.execute(
                "INSERT INTO aflyx_legacy_domain_imports
                 VALUES (?1,'memories',?2,0,0)",
                params![source_key, aflyx_schema::id::now_ms() as i64],
            )?;
            return Ok(LegacyMemoryImportReport {
                source: source_key.clone(),
                memories_imported: 0,
                already_imported: false,
            });
        }

        let mut statement = connection.prepare(
            "SELECT id,scope,scope_id,kind,content,source,confidence,created_at,
                    expires_at,superseded_by,forgotten_at
             FROM aflyx_legacy_memories.memories ORDER BY id",
        )?;
        let rows = statement.query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
                row.get::<_, String>(4)?,
                row.get::<_, String>(5)?,
                row.get::<_, f64>(6)?,
                row.get::<_, i64>(7)?,
                row.get::<_, Option<i64>>(8)?,
                row.get::<_, Option<String>>(9)?,
                row.get::<_, Option<i64>>(10)?,
            ))
        })?;
        let mut memories = Vec::new();
        for row in rows {
            let memory = row?;
            anyhow::ensure!(
                !memory.0.trim().is_empty()
                    && !memory.1.trim().is_empty()
                    && !memory.2.trim().is_empty()
                    && !memory.3.trim().is_empty()
                    && !memory.5.trim().is_empty()
                    && memory.4.len() <= 1_000_000
                    && !memory.4.contains('\0')
                    && memory.6.is_finite()
                    && (0.0..=1.0).contains(&memory.6),
                "legacy memory {} violates the vendor memory storage contract",
                memory.0
            );
            memories.push(memory);
        }
        drop(statement);

        use sha2::{Digest, Sha256};
        for (
            id,
            scope,
            scope_id,
            kind,
            content,
            source_name,
            confidence,
            created,
            expires,
            superseded_by,
            forgotten,
        ) in &memories
        {
            let hash = hex::encode(Sha256::digest(content.as_bytes()));
            connection.execute(
                "INSERT INTO aflyx_memory
                 (id,scope,scope_id,kind,content,source,confidence,time_created,
                  expires_at,superseded_by,forgotten_at,content_hash,embedding,embedding_model)
                 VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,NULL,'')",
                params![
                    id,
                    scope,
                    scope_id,
                    kind,
                    content,
                    source_name,
                    confidence,
                    created.saturating_mul(1000),
                    expires.map(|value| value.saturating_mul(1000)),
                    superseded_by,
                    forgotten.map(|value| value.saturating_mul(1000)),
                    hash
                ],
            )?;
        }
        connection.execute(
            "INSERT INTO aflyx_legacy_domain_imports
             VALUES (?1,'memories',?2,?3,0)",
            params![
                source_key,
                aflyx_schema::id::now_ms() as i64,
                memories.len() as i64
            ],
        )?;
        Ok(LegacyMemoryImportReport {
            source: source_key.clone(),
            memories_imported: memories.len() as u64,
            already_imported: false,
        })
    });

    let detached = destination.with(|connection| {
        connection.execute_batch("DETACH DATABASE aflyx_legacy_memories")?;
        Ok(())
    });
    match (imported, detached) {
        (Ok(report), Ok(())) => Ok(report),
        (Err(error), _) => Err(error),
        (Ok(_), Err(error)) => Err(error.into()),
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LegacyEventImportReport {
    pub source: String,
    pub events_imported: u64,
    pub already_imported: bool,
}

/// Archives the old global event journal in the vendor event store.
///
/// The legacy journal has no domain aggregate identity. Its rows are therefore
/// placed in a dedicated, deterministic archive aggregate and are never treated
/// as replayable session/domain events. The original rowid cursor and payload
/// are embedded in event.data so legacy consumers can be adapted without loss.
pub fn import_legacy_events(
    destination: &Database,
    source: &Path,
) -> Result<LegacyEventImportReport> {
    anyhow::ensure!(
        source.is_file(),
        "legacy database does not exist: {}",
        source.display()
    );
    let source = source.canonicalize()?;
    if destination.path.exists() {
        anyhow::ensure!(
            source != destination.path.canonicalize()?,
            "source and destination databases must differ"
        );
    }
    let source_key = source.to_string_lossy().into_owned();
    destination.with(|connection| {
        connection.execute(
            "ATTACH DATABASE ?1 AS aflyx_legacy_events",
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
                "SELECT primary_count FROM aflyx_legacy_domain_imports
                 WHERE source_path=?1 AND domain='events'",
                params![source_key],
                |row| row.get::<_, i64>(0),
            )
            .optional()?;
        if let Some(count) = previous {
            return Ok(LegacyEventImportReport {
                source: source_key.clone(),
                events_imported: count.max(0) as u64,
                already_imported: true,
            });
        }

        let exists: bool = connection.query_row(
            "SELECT EXISTS(SELECT 1 FROM aflyx_legacy_events.sqlite_master
             WHERE type='table' AND name='events')",
            [],
            |row| row.get(0),
        )?;
        if !exists {
            connection.execute(
                "INSERT INTO aflyx_legacy_domain_imports
                 VALUES (?1,'events',?2,0,0)",
                params![source_key, aflyx_schema::id::now_ms() as i64],
            )?;
            return Ok(LegacyEventImportReport {
                source: source_key.clone(),
                events_imported: 0,
                already_imported: false,
            });
        }

        use sha2::{Digest, Sha256};
        let aggregate_id = format!(
            "legacy-runtime-{}",
            hex::encode(Sha256::digest(source_key.as_bytes()))
        );
        let mut statement = connection.prepare(
            "SELECT rowid,id,ts,kind,payload
             FROM aflyx_legacy_events.events ORDER BY rowid ASC",
        )?;
        let rows = statement.query_map([], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, i64>(2)?,
                row.get::<_, String>(3)?,
                row.get::<_, String>(4)?,
            ))
        })?;
        let mut events = Vec::new();
        for row in rows {
            let event = row?;
            anyhow::ensure!(
                !event.1.trim().is_empty() && !event.3.trim().is_empty(),
                "legacy event at cursor {} has an empty id or kind",
                event.0
            );
            events.push(event);
        }
        drop(statement);

        if !events.is_empty() {
            connection.execute(
                "INSERT OR IGNORE INTO event_sequence (aggregate_id,seq,owner_id)
                 VALUES (?1,0,NULL)",
                params![aggregate_id],
            )?;
        }
        let mut sequence = 0_i64;
        for (cursor, id, timestamp, kind, payload) in &events {
            sequence += 1;
            let data = serde_json::json!({
                "legacy_cursor": cursor,
                "legacy_payload": payload
            })
            .to_string();
            connection.execute(
                "INSERT INTO event (id,aggregate_id,seq,created,type,data)
                 VALUES (?1,?2,?3,?4,?5,?6)",
                params![
                    id,
                    aggregate_id,
                    sequence,
                    timestamp.saturating_mul(1000),
                    kind,
                    data
                ],
            )?;
        }
        if !events.is_empty() {
            connection.execute(
                "UPDATE event_sequence SET seq=?2 WHERE aggregate_id=?1",
                params![aggregate_id, sequence],
            )?;
        }
        connection.execute(
            "INSERT INTO aflyx_legacy_domain_imports
             VALUES (?1,'events',?2,?3,0)",
            params![
                source_key,
                aflyx_schema::id::now_ms() as i64,
                events.len() as i64
            ],
        )?;
        Ok(LegacyEventImportReport {
            source: source_key.clone(),
            events_imported: events.len() as u64,
            already_imported: false,
        })
    });

    let detached = destination.with(|connection| {
        connection.execute_batch("DETACH DATABASE aflyx_legacy_events")?;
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

    #[test]
    fn imports_legacy_workflows_and_runs_into_vendor_domain_idempotently() {
        let directory = tempfile::tempdir().unwrap();
        let source = directory.path().join("legacy-workflows.sqlite");
        let destination_path = directory.path().join("vendor.sqlite");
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
        source_db.execute(
            "INSERT INTO local_workflows VALUES (?1,?2,1,0,0,NULL,100,120)",
            params![
                "legacy-workflow",
                r#"{"name":"legacy","trigger":{"type":"manual"},"actions":[{"kind":"delay","milliseconds":1}],"max_runtime_seconds":30,"enabled":false}"#
            ],
        ).unwrap();
        source_db.execute(
            "INSERT INTO local_workflow_runs VALUES ('legacy-run','legacy-workflow',110,115,1,'{}',NULL)",
            [],
        ).unwrap();
        drop(source_db);

        let destination = Database::open(&destination_path, directory.path()).unwrap();
        let first = import_legacy_workflows(&destination, &source).unwrap();
        assert_eq!(first.workflows_imported, 1);
        assert_eq!(first.runs_imported, 1);
        assert!(!first.already_imported);

        let migrated: (String, i64, i64) = destination.with(|connection| {
            connection.query_row(
                "SELECT id,time_created,time_updated FROM aflyx_local_workflow WHERE id='legacy-workflow'",
                [],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
        }).unwrap();
        assert_eq!(migrated, ("legacy-workflow".to_string(), 100_000, 120_000));

        let version_count: i64 = destination
            .with(|connection| {
                connection.query_row(
                "SELECT COUNT(*) FROM aflyx_workflow_version WHERE workflow_id='legacy-workflow'",
                [],
                |row| row.get(0),
            )
            })
            .unwrap();
        assert_eq!(version_count, 1);

        let second = import_legacy_workflows(&destination, &source).unwrap();
        assert!(second.already_imported);
        assert_eq!(second.workflows_imported, 1);

        let original = rusqlite::Connection::open(&source).unwrap();
        let count: i64 = original
            .query_row("SELECT COUNT(*) FROM local_workflows", [], |row| row.get(0))
            .unwrap();
        assert_eq!(count, 1);
    }

    #[test]
    fn imports_legacy_memories_preserving_identity_tombstones_and_expiry_idempotently() {
        let directory = tempfile::tempdir().unwrap();
        let source = directory.path().join("legacy-memory.sqlite");
        let destination_path = directory.path().join("vendor-memory.sqlite");
        let source_db = rusqlite::Connection::open(&source).unwrap();
        source_db
            .execute_batch(
                "CREATE TABLE memories(
                id TEXT PRIMARY KEY, scope TEXT NOT NULL, scope_id TEXT NOT NULL,
                kind TEXT NOT NULL, content TEXT NOT NULL, source TEXT NOT NULL,
                confidence REAL NOT NULL, created_at INTEGER NOT NULL, expires_at INTEGER,
                superseded_by TEXT, forgotten_at INTEGER
             );",
            )
            .unwrap();
        source_db.execute(
            "INSERT INTO memories VALUES
             ('memory-active','project','repo-1','decision','Use vendor storage','user_explicit',0.9,100,200,NULL,NULL),
             ('memory-forgotten','user','user','preference','[forgotten]','user_explicit',1.0,110,NULL,NULL,120)",
            [],
        ).unwrap();
        drop(source_db);

        let destination = Database::open(&destination_path, directory.path()).unwrap();
        let first = import_legacy_memories(&destination, &source).unwrap();
        assert_eq!(first.memories_imported, 2);
        assert!(!first.already_imported);

        let rows: Vec<(String, String, i64, Option<i64>, Option<i64>, String)> = destination
            .with(|connection| {
                let mut statement = connection.prepare(
                    "SELECT id,content,time_created,expires_at,forgotten_at,content_hash
                     FROM aflyx_memory ORDER BY id",
                )?;
                statement
                    .query_map([], |row| {
                        Ok((
                            row.get(0)?,
                            row.get(1)?,
                            row.get(2)?,
                            row.get(3)?,
                            row.get(4)?,
                            row.get(5)?,
                        ))
                    })?
                    .collect()
            })
            .unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].0, "memory-active");
        assert_eq!(rows[0].2, 100_000);
        assert_eq!(rows[0].3, Some(200_000));
        assert_eq!(rows[0].4, None);
        assert_eq!(rows[1].0, "memory-forgotten");
        assert_eq!(rows[1].1, "[forgotten]");
        assert_eq!(rows[1].4, Some(120_000));
        assert_eq!(rows[0].5.len(), 64);

        let second = import_legacy_memories(&destination, &source).unwrap();
        assert!(second.already_imported);
        assert_eq!(second.memories_imported, 2);

        let original = rusqlite::Connection::open(&source).unwrap();
        let count: i64 = original
            .query_row("SELECT COUNT(*) FROM memories", [], |row| row.get(0))
            .unwrap();
        assert_eq!(count, 2);
    }

    #[test]
    fn imports_legacy_events_as_non_replayable_vendor_archive_idempotently() {
        let directory = tempfile::tempdir().unwrap();
        let source = directory.path().join("legacy-events.sqlite");
        let destination_path = directory.path().join("vendor-events.sqlite");
        let source_db = rusqlite::Connection::open(&source).unwrap();
        source_db
            .execute_batch(
                "CREATE TABLE events(
                id TEXT PRIMARY KEY, ts INTEGER NOT NULL, kind TEXT NOT NULL, payload TEXT NOT NULL
             );",
            )
            .unwrap();
        source_db
            .execute(
                "INSERT INTO events VALUES
             ('event-1',100,'session.updated','{\"session_id\":\"s1\"}'),
             ('event-2',101,'task.completed','task-1')",
                [],
            )
            .unwrap();
        drop(source_db);

        let destination = Database::open(&destination_path, directory.path()).unwrap();
        let first = import_legacy_events(&destination, &source).unwrap();
        assert_eq!(first.events_imported, 2);
        assert!(!first.already_imported);

        let rows: Vec<(String, i64, String, String)> = destination
            .with(|connection| {
                let mut statement =
                    connection.prepare("SELECT id,seq,type,data FROM event ORDER BY seq")?;
                statement
                    .query_map([], |row| {
                        Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
                    })?
                    .collect()
            })
            .unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].0, "event-1");
        assert_eq!(rows[0].1, 1);
        assert_eq!(rows[0].2, "session.updated");
        let data: serde_json::Value = serde_json::from_str(&rows[0].3).unwrap();
        assert_eq!(data["legacy_cursor"], 1);
        assert_eq!(data["legacy_payload"], "{\"session_id\":\"s1\"}");

        let second = import_legacy_events(&destination, &source).unwrap();
        assert!(second.already_imported);
        assert_eq!(second.events_imported, 2);
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LegacySessionEnvironmentImportReport {
    pub source: String,
    pub environments_imported: u64,
    pub invalid_rows: u64,
    pub preserved_existing: u64,
    pub already_imported: bool,
}

/// Imports legacy session environments into the vendor session-environment KV namespace.
/// Existing vendor values win; malformed legacy JSON is counted and remains recoverable in the
/// untouched source database and its row-preserving archive.
pub fn import_legacy_session_environments(
    destination: &Database,
    source: &Path,
) -> Result<LegacySessionEnvironmentImportReport> {
    anyhow::ensure!(
        source.is_file(),
        "legacy database does not exist: {}",
        source.display()
    );
    let source = source.canonicalize()?;
    if destination.path.exists() {
        anyhow::ensure!(
            source != destination.path.canonicalize()?,
            "source and destination databases must differ"
        );
    }
    let source_key = source.to_string_lossy().into_owned();
    destination.with(|connection| {
        connection.execute(
            "ATTACH DATABASE ?1 AS aflyx_legacy_environments",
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
                "SELECT primary_count, relation_count FROM aflyx_legacy_domain_imports
                 WHERE source_path=?1 AND domain='session_environments'",
                params![source_key],
                |row| Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?)),
            )
            .optional()?;
        if let Some((count, invalid)) = previous {
            return Ok(LegacySessionEnvironmentImportReport {
                source: source_key.clone(),
                environments_imported: count.max(0) as u64,
                invalid_rows: invalid.max(0) as u64,
                preserved_existing: 0,
                already_imported: true,
            });
        }

        let exists: bool = connection.query_row(
            "SELECT EXISTS(SELECT 1 FROM aflyx_legacy_environments.sqlite_master
             WHERE type='table' AND name='session_environment')",
            [],
            |row| row.get(0),
        )?;
        if !exists {
            connection.execute(
                "INSERT INTO aflyx_legacy_domain_imports
                 VALUES (?1,'session_environments',?2,0,0)",
                params![source_key, aflyx_schema::id::now_ms() as i64],
            )?;
            return Ok(LegacySessionEnvironmentImportReport {
                source: source_key.clone(),
                environments_imported: 0,
                invalid_rows: 0,
                preserved_existing: 0,
                already_imported: false,
            });
        }

        let mut statement = connection.prepare(
            "SELECT session_id, value, updated_at
             FROM aflyx_legacy_environments.session_environment ORDER BY session_id",
        )?;
        let rows = statement.query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, i64>(2)?,
            ))
        })?;
        let mut imported_count = 0_u64;
        let mut invalid_count = 0_u64;
        let mut preserved_count = 0_u64;
        for row in rows {
            let (session_id, raw, updated_at) = row?;
            let variables: std::collections::HashMap<String, String> =
                match serde_json::from_str(&raw) {
                    Ok(value) => value,
                    Err(_) => {
                        invalid_count += 1;
                        continue;
                    }
                };
            let key = format!("aflyx/session-environment/{session_id}");
            let value = serde_json::to_string(&variables)?;
            let updated_ms = updated_at.saturating_mul(1000);
            let changed = connection.execute(
                "INSERT INTO kv (key,value,time_created,time_updated)
                 VALUES (?1,?2,?3,?3) ON CONFLICT(key) DO NOTHING",
                params![key, value, updated_ms],
            )?;
            if changed == 1 {
                imported_count += 1;
            } else {
                preserved_count += 1;
            }
        }
        drop(statement);
        connection.execute(
            "INSERT INTO aflyx_legacy_domain_imports
             VALUES (?1,'session_environments',?2,?3,?4)",
            params![
                source_key,
                aflyx_schema::id::now_ms() as i64,
                imported_count as i64,
                invalid_count as i64
            ],
        )?;
        Ok(LegacySessionEnvironmentImportReport {
            source: source_key.clone(),
            environments_imported: imported_count,
            invalid_rows: invalid_count,
            preserved_existing: preserved_count,
            already_imported: false,
        })
    });

    let detached = destination.with(|connection| {
        connection.execute_batch("DETACH DATABASE aflyx_legacy_environments")?;
        Ok(())
    });
    match (imported, detached) {
        (Ok(report), Ok(())) => Ok(report),
        (Err(error), _) => Err(error),
        (Ok(_), Err(error)) => Err(error.into()),
    }
}

#[cfg(test)]
mod session_environment_import_tests {
    use super::*;
    use rusqlite::Connection;
    use std::collections::HashMap;

    #[test]
    fn imports_valid_rows_once_and_never_overwrites_vendor_values() {
        let directory = tempfile::tempdir().unwrap();
        let source = directory.path().join("legacy.sqlite");
        let connection = Connection::open(&source).unwrap();
        connection
            .execute_batch(
                "CREATE TABLE session_environment (
                    session_id TEXT PRIMARY KEY,
                    value TEXT NOT NULL,
                    updated_at INTEGER NOT NULL
                );
                INSERT INTO session_environment VALUES
                    ('ses-vendor-wins', '{\"LEGACY\":\"old\"}', 10),
                    ('ses-import', '{\"PATH\":\"/legacy/bin\"}', 11),
                    ('ses-invalid', 'not-json', 12);",
            )
            .unwrap();
        drop(connection);

        let destination = Database::memory().unwrap();
        destination
            .session_environment_set(
                "ses-vendor-wins",
                &HashMap::from([("VENDOR".to_string(), "current".to_string())]),
            )
            .unwrap();

        let report = import_legacy_session_environments(&destination, &source).unwrap();
        assert_eq!(report.environments_imported, 1);
        assert_eq!(report.invalid_rows, 1);
        assert_eq!(report.preserved_existing, 1);
        assert!(!report.already_imported);
        assert_eq!(
            destination
                .session_environment_get("ses-vendor-wins")
                .unwrap(),
            Some(HashMap::from([(
                "VENDOR".to_string(),
                "current".to_string()
            )]))
        );
        assert_eq!(
            destination.session_environment_get("ses-import").unwrap(),
            Some(HashMap::from([(
                "PATH".to_string(),
                "/legacy/bin".to_string()
            )]))
        );
        assert_eq!(
            destination.session_environment_get("ses-invalid").unwrap(),
            None
        );

        let repeated = import_legacy_session_environments(&destination, &source).unwrap();
        assert!(repeated.already_imported);
        assert_eq!(repeated.environments_imported, 1);
        assert_eq!(repeated.invalid_rows, 1);
    }
}
