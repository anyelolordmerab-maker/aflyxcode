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
    anyhow::ensure!(source.is_file(), "legacy database does not exist: {}", source.display());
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
            let parsed = crate::spec::WorkflowSpec::parse(&spec)
                .map_err(|error| anyhow::anyhow!("legacy workflow {id} cannot be migrated: {error}"))?;
            let graph_json = parsed
                .graph
                .as_ref()
                .map(serde_json::to_string)
                .transpose()?
                .unwrap_or_default();
            let secret_refs = serde_json::to_string(&parsed.secrets)?;
            workflows.push((
                id, spec, approved, enabled, next_run, trigger_state,
                created, updated, graph_json, secret_refs,
            ));
        }
        drop(statement);

        for (id, spec, approved, enabled, next_run, trigger_state, created, updated,
             graph_json, secret_refs) in &workflows {
            let created_ms = created.saturating_mul(1000);
            let updated_ms = updated.saturating_mul(1000);
            connection.execute(
                "INSERT INTO aflyx_local_workflow
                 (id,spec,approved,enabled,next_run_at,trigger_state,time_created,time_updated,
                  directory,revision,graph_json,approved_revision,secret_refs)
                 VALUES (?1,?2,?3,?4,?5,?6,?7,?8,'',1,?9,?10,?11)",
                params![
                    id, spec, approved, enabled, next_run.saturating_mul(1000),
                    trigger_state, created_ms, updated_ms, graph_json,
                    if *approved != 0 { 1 } else { 0 }, secret_refs
                ],
            )?;
            crate::runs::insert_version_tx(
                connection, id, 1, spec, secret_refs, graph_json, updated_ms,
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


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn imports_legacy_workflows_and_runs_into_vendor_domain_idempotently() {
        let directory = tempfile::tempdir().unwrap();
        let source = directory.path().join("legacy-workflows.sqlite");
        let destination_path = directory.path().join("vendor.sqlite");
        let source_db = rusqlite::Connection::open(&source).unwrap();
        source_db.execute_batch(
            "CREATE TABLE local_workflows(
                id TEXT PRIMARY KEY, spec TEXT NOT NULL, approved INTEGER NOT NULL,
                enabled INTEGER NOT NULL, next_run_at INTEGER NOT NULL, trigger_state TEXT,
                created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL
             );
             CREATE TABLE local_workflow_runs(
                id TEXT PRIMARY KEY, workflow_id TEXT NOT NULL, started_at INTEGER NOT NULL,
                finished_at INTEGER, success INTEGER, result_json TEXT, error TEXT
             );",
        ).unwrap();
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

        let version_count: i64 = destination.with(|connection| {
            connection.query_row(
                "SELECT COUNT(*) FROM aflyx_workflow_version WHERE workflow_id='legacy-workflow'",
                [],
                |row| row.get(0),
            )
        }).unwrap();
        assert_eq!(version_count, 1);

        let second = import_legacy_workflows(&destination, &source).unwrap();
        assert!(second.already_imported);
        assert_eq!(second.workflows_imported, 1);

        let original = rusqlite::Connection::open(&source).unwrap();
        let count: i64 = original.query_row("SELECT COUNT(*) FROM local_workflows", [], |row| row.get(0)).unwrap();
        assert_eq!(count, 1);
    }
}



#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LegacyMemoryImportReport {
    pub source: String,
    pub memories_imported: u64,
    pub already_imported: bool,
}

/// Migrate legacy memory rows into the vendor-backed Aflyx memory domain.
///
/// The old API only persisted records after explicit-consent validation. The old schema did not
/// persist a separate consent column, so the original source/kind/content are retained verbatim.
/// Legacy timestamps are Unix seconds; vendor timestamps are milliseconds. IDs, scope, expiry,
/// supersession and forgotten state are preserved. The source database is never modified.
pub fn import_legacy_memories(
    destination: &Database,
    source: &Path,
) -> Result<LegacyMemoryImportReport> {
    anyhow::ensure!(source.is_file(), "legacy database does not exist: {}", source.display());
    anyhow::ensure!(
        destination.path.as_path() != Path::new(":memory:"),
        "legacy memory import requires a persistent destination database"
    );
    let source = source.canonicalize()?;
    if destination.path.exists() {
        let target = destination.path.canonicalize()?;
        anyhow::ensure!(source != target, "source and destination databases must differ");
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
                 WHERE source_path = ?1 AND domain = 'memories'",
                params![source_key],
                |row| row.get::<_, i64>(0),
            )
            .optional()?;
        if let Some(memories) = previous {
            return Ok(LegacyMemoryImportReport {
                source: source_key.clone(),
                memories_imported: memories.max(0) as u64,
                already_imported: true,
            });
        }

        let exists: bool = connection.query_row(
            "SELECT EXISTS(
                SELECT 1 FROM aflyx_legacy_memories.sqlite_master
                WHERE type = 'table' AND name = 'memories'
            )",
            [],
            |row| row.get(0),
        )?;
        if !exists {
            connection.execute(
                "INSERT INTO aflyx_legacy_domain_imports
                 (source_path, domain, imported_at_ms, primary_count, relation_count)
                 VALUES (?1, 'memories', ?2, 0, 0)",
                params![source_key, aflyx_schema::id::now_ms() as i64],
            )?;
            return Ok(LegacyMemoryImportReport {
                source: source_key.clone(),
                memories_imported: 0,
                already_imported: false,
            });
        }

        let legacy = {
            let mut statement = connection.prepare(
                "SELECT id, scope, scope_id, kind, content, source, confidence,
                        created_at, expires_at, superseded_by, forgotten_at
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
            rows.collect::<rusqlite::Result<Vec<_>>>()?
        };

        // Validate the entire source set before inserting anything. A record that cannot be
        // represented by the vendor contract blocks this domain migration instead of truncating it.
        for (id, scope, scope_id, kind, content, source, confidence, _, _, _, _) in &legacy {
            for (value, label, max) in [
                (id, "memory id", 200usize),
                (scope, "memory scope", 64usize),
                (scope_id, "memory scope_id", 200usize),
                (kind, "memory kind", 64usize),
                (source, "memory source", 64usize),
            ] {
                anyhow::ensure!(
                    !value.trim().is_empty()
                        && value.len() <= max
                        && !value.chars().any(char::is_control),
                    "legacy {label} for record {id} cannot be represented without loss"
                );
            }
            anyhow::ensure!(
                !content.trim().is_empty() && content.len() <= 1_000_000 && !content.contains('\0'),
                "legacy memory content for record {id} violates the vendor content contract"
            );
            anyhow::ensure!(
                confidence.is_finite() && (0.0..=1.0).contains(confidence),
                "legacy memory confidence for record {id} is invalid"
            );
        }

        for (id, scope, scope_id, kind, content, source, confidence, created, expires, superseded, forgotten) in &legacy {
            let created_ms = created.saturating_mul(1000);
            let expires_ms = expires.map(|value| value.saturating_mul(1000));
            let forgotten_ms = forgotten.map(|value| value.saturating_mul(1000));
            let hash = crate::memory::content_hash(content);
            let active = forgotten_ms.is_none() && superseded.is_none();
            let encoded = if active {
                let vector = crate::vector::fallback_embedding(content);
                Some(crate::vector::encode_vector(&vector).map_err(anyhow::Error::msg)?)
            } else {
                None
            };
            let model = if active { crate::vector::FALLBACK_MODEL } else { "" };
            connection.execute(
                "INSERT INTO aflyx_memory
                 (id,scope,scope_id,kind,content,source,confidence,time_created,expires_at,
                  superseded_by,forgotten_at,content_hash,embedding,embedding_model)
                 VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14)",
                params![
                    id, scope, scope_id, kind, content, source, confidence, created_ms,
                    expires_ms, superseded, forgotten_ms, hash, encoded, model
                ],
            )?;
            if let Some(embedding) = encoded {
                let dimension = (embedding.len() / 4) as i64;
                connection.execute(
                    "INSERT INTO aflyx_memory_hash
                     (memory_id,model,content_hash,dim,embedding,updated_at)
                     VALUES (?1,?2,?3,?4,?5,?6)",
                    params![
                        id,
                        crate::vector::FALLBACK_MODEL,
                        hash,
                        dimension,
                        embedding,
                        created_ms
                    ],
                )?;
            }
        }

        let count = legacy.len() as i64;
        connection.execute(
            "INSERT INTO aflyx_legacy_domain_imports
             (source_path,domain,imported_at_ms,primary_count,relation_count)
             VALUES (?1,'memories',?2,?3,0)",
            params![source_key, aflyx_schema::id::now_ms() as i64, count],
        )?;
        Ok(LegacyMemoryImportReport {
            source: source_key.clone(),
            memories_imported: count.max(0) as u64,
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


#[cfg(test)]
mod legacy_memory_tests {
    use super::*;

    #[test]
    fn imports_legacy_memories_preserving_identity_lifecycle_and_timestamps() {
        let directory = tempfile::tempdir().unwrap();
        let source = directory.path().join("legacy-memory.sqlite");
        let destination_path = directory.path().join("vendor-memory.sqlite");
        let source_db = rusqlite::Connection::open(&source).unwrap();
        source_db.execute_batch(
            "CREATE TABLE memories(
                id TEXT PRIMARY KEY, scope TEXT NOT NULL, scope_id TEXT NOT NULL,
                kind TEXT NOT NULL, content TEXT NOT NULL, source TEXT NOT NULL,
                confidence REAL NOT NULL, created_at INTEGER NOT NULL, expires_at INTEGER,
                superseded_by TEXT, forgotten_at INTEGER
             );
             INSERT INTO memories VALUES
                ('mem-active','project','repo','decision','keep rust','user_explicit',0.9,100,200,NULL,NULL),
                ('mem-old','project','repo','decision','old choice','user_explicit',0.8,90,NULL,'mem-new',NULL),
                ('mem-new','project','repo','decision','new choice','user_explicit',1.0,110,NULL,NULL,NULL),
                ('mem-forgotten','project','repo','decision','[forgotten]','user_explicit',0.7,80,NULL,NULL,120);",
        ).unwrap();
        drop(source_db);

        let destination = Database::open(&destination_path, directory.path()).unwrap();
        let first = import_legacy_memories(&destination, &source).unwrap();
        assert_eq!(first.memories_imported, 4);
        assert!(!first.already_imported);

        let active: (String, i64, Option<i64>, String) = destination.with(|connection| {
            connection.query_row(
                "SELECT id,time_created,expires_at,source FROM aflyx_memory WHERE id='mem-active'",
                [],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
            )
        }).unwrap();
        assert_eq!(active, ("mem-active".into(), 100_000, Some(200_000), "user_explicit".into()));

        let old: (Option<String>, Option<i64>) = destination.with(|connection| {
            connection.query_row(
                "SELECT superseded_by,forgotten_at FROM aflyx_memory WHERE id='mem-old'",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
        }).unwrap();
        assert_eq!(old, (Some("mem-new".into()), None));

        let forgotten: Option<i64> = destination.with(|connection| {
            connection.query_row(
                "SELECT forgotten_at FROM aflyx_memory WHERE id='mem-forgotten'",
                [],
                |row| row.get(0),
            )
        }).unwrap();
        assert_eq!(forgotten, Some(120_000));

        let indexed: i64 = destination.with(|connection| {
            connection.query_row(
                "SELECT COUNT(*) FROM aflyx_memory_hash",
                [],
                |row| row.get(0),
            )
        }).unwrap();
        assert_eq!(indexed, 2);

        let second = import_legacy_memories(&destination, &source).unwrap();
        assert!(second.already_imported);
        assert_eq!(second.memories_imported, 4);

        let original = rusqlite::Connection::open(&source).unwrap();
        let count: i64 = original.query_row("SELECT COUNT(*) FROM memories", [], |row| row.get(0)).unwrap();
        assert_eq!(count, 4);
    }
}



#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LegacyEventImportReport {
    pub source: String,
    pub events_imported: u64,
    pub already_imported: bool,
}

/// Preserve the old global event journal in the vendor event table under its own aggregate.
/// These are not session events: they are deliberately not decoded as SessionEvent or projected
/// into session state. Original IDs, rowid cursors, type, raw payload and timestamps are retained.
pub fn import_legacy_events(
    destination: &Database,
    source: &Path,
) -> Result<LegacyEventImportReport> {
    anyhow::ensure!(source.is_file(), "legacy database does not exist: {}", source.display());
    anyhow::ensure!(
        destination.path.as_path() != Path::new(":memory:"),
        "legacy event import requires a persistent destination database"
    );
    let source = source.canonicalize()?;
    if destination.path.exists() {
        let target = destination.path.canonicalize()?;
        anyhow::ensure!(source != target, "source and destination databases must differ");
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
                 WHERE source_path = ?1 AND domain = 'events'",
                params![source_key],
                |row| row.get::<_, i64>(0),
            )
            .optional()?;
        if let Some(events) = previous {
            return Ok(LegacyEventImportReport {
                source: source_key.clone(),
                events_imported: events.max(0) as u64,
                already_imported: true,
            });
        }

        let exists: bool = connection.query_row(
            "SELECT EXISTS(
                SELECT 1 FROM aflyx_legacy_events.sqlite_master
                WHERE type = 'table' AND name = 'events'
            )",
            [],
            |row| row.get(0),
        )?;
        if !exists {
            connection.execute(
                "INSERT INTO aflyx_legacy_domain_imports
                 (source_path,domain,imported_at_ms,primary_count,relation_count)
                 VALUES (?1,'events',?2,0,0)",
                params![source_key, aflyx_schema::id::now_ms() as i64],
            )?;
            return Ok(LegacyEventImportReport {
                source: source_key.clone(),
                events_imported: 0,
                already_imported: false,
            });
        }

        let legacy = {
            let mut statement = connection.prepare(
                "SELECT rowid,id,ts,kind,payload
                 FROM aflyx_legacy_events.events ORDER BY rowid",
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
            rows.collect::<rusqlite::Result<Vec<_>>>()?
        };

        for (cursor, id, timestamp, kind, payload) in &legacy {
            anyhow::ensure!(
                *cursor > 0
                    && !id.trim().is_empty()
                    && id.len() <= 200
                    && !id.chars().any(char::is_control),
                "legacy event at cursor {cursor} has an invalid id"
            );
            anyhow::ensure!(
                !kind.trim().is_empty()
                    && kind.len() <= 200
                    && !kind.chars().any(char::is_control),
                "legacy event {id} has an invalid type"
            );
            anyhow::ensure!(
                payload.len() <= 8 * 1024 * 1024 && !payload.contains('\0'),
                "legacy event {id} payload exceeds the migration safety limit"
            );
        }

        let aggregate = crate::events::AGGREGATE_ID;
        let existing_events: i64 = connection.query_row(
            "SELECT COUNT(*) FROM event WHERE aggregate_id = ?1",
            params![aggregate],
            |row| row.get(0),
        )?;
        let existing_sequence: Option<i64> = connection
            .query_row(
                "SELECT seq FROM event_sequence WHERE aggregate_id = ?1",
                params![aggregate],
                |row| row.get(0),
            )
            .optional()?;
        anyhow::ensure!(
            existing_events == 0 && existing_sequence.is_none(),
            "legacy events must be imported before new global domain events are published"
        );
        if let Some((max_cursor,)) = legacy.last().map(|(cursor, _, _, _, _)| (*cursor,)) {
            connection.execute(
                "INSERT INTO event_sequence (aggregate_id,seq,owner_id)
                 VALUES (?1,?2,NULL)
                 ON CONFLICT(aggregate_id) DO UPDATE SET seq=max(seq,excluded.seq)",
                params![aggregate, max_cursor],
            )?;
        }

        for (cursor, id, timestamp, kind, payload) in &legacy {
            let data = serde_json::json!({
                "legacyTimestampSeconds": timestamp,
                "legacyTimestampMs": timestamp.saturating_mul(1000),
                "legacyPayload": payload
            });
            connection.execute(
                "INSERT INTO event (id,aggregate_id,seq,type,data)
                 VALUES (?1,?2,?3,?4,?5)",
                params![id, aggregate, cursor, kind, data.to_string()],
            )?;
        }

        let count = legacy.len() as i64;
        connection.execute(
            "INSERT INTO aflyx_legacy_domain_imports
             (source_path,domain,imported_at_ms,primary_count,relation_count)
             VALUES (?1,'events',?2,?3,0)",
            params![source_key, aflyx_schema::id::now_ms() as i64, count],
        )?;
        Ok(LegacyEventImportReport {
            source: source_key.clone(),
            events_imported: count.max(0) as u64,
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
mod legacy_event_tests {
    use super::*;

    #[test]
    fn imports_global_events_as_non_session_vendor_aggregate() {
        let directory = tempfile::tempdir().unwrap();
        let source = directory.path().join("legacy-events.sqlite");
        let destination_path = directory.path().join("vendor-events.sqlite");
        let source_db = rusqlite::Connection::open(&source).unwrap();
        source_db.execute_batch(
            "CREATE TABLE events(
                id TEXT PRIMARY KEY, ts INTEGER NOT NULL, kind TEXT NOT NULL, payload TEXT NOT NULL
             );
             INSERT INTO events VALUES
                ('event-1',100,'memory.created','mem-1'),
                ('event-2',110,'task.created','task-1');",
        ).unwrap();
        drop(source_db);

        let destination = Database::open(&destination_path, directory.path()).unwrap();
        let first = import_legacy_events(&destination, &source).unwrap();
        assert_eq!(first.events_imported, 2);
        assert!(!first.already_imported);

        let rows: Vec<(String, i64, String, String)> = destination.with(|connection| {
            let mut statement = connection.prepare(
                "SELECT aggregate_id,seq,type,data FROM event ORDER BY seq",
            )?;
            let rows = statement.query_map([], |row| {
                Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
            })?;
            rows.collect()
        }).unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].0, crate::events::AGGREGATE_ID);
        assert_eq!(rows[0].1, 1);
        assert_eq!(rows[0].2, "memory.created");
        let data: serde_json::Value = serde_json::from_str(&rows[0].3).unwrap();
        assert_eq!(data["legacyTimestampSeconds"], 100);
        assert_eq!(data["legacyPayload"], "mem-1");

        let second = import_legacy_events(&destination, &source).unwrap();
        assert!(second.already_imported);
        assert_eq!(second.events_imported, 2);

        let next = crate::events::append(
            &destination,
            "task.updated",
            &serde_json::json!({ "id": "task-2" }),
        )
        .unwrap();
        assert_eq!(next, 3);

        let original = rusqlite::Connection::open(&source).unwrap();
        let count: i64 = original.query_row("SELECT COUNT(*) FROM events", [], |row| row.get(0)).unwrap();
        assert_eq!(count, 2);
    }
}



#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LegacyTaskImportReport {
    pub source: String,
    pub tasks_imported: u64,
    pub dependencies_imported: u64,
    pub already_imported: bool,
}

/// Semantically migrate the old task queue into the vendor task domain.
/// This mapping belongs to orchestration, not storage: it owns task states and dependency edges.
pub fn import_legacy_tasks(
    destination: &Database,
    source: &Path,
) -> Result<LegacyTaskImportReport> {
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
            "ATTACH DATABASE ?1 AS aflyx_legacy_tasks",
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
                SELECT 1 FROM aflyx_legacy_tasks.sqlite_master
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
                params![source_key, aflyx_schema::id::now_ms() as i64],
            )?;
            return Ok(LegacyTaskImportReport {
                source: source_key.clone(),
                tasks_imported: 0,
                dependencies_imported: 0,
                already_imported: false,
            });
        }

        let unsupported: i64 = connection.query_row(
            "SELECT COUNT(*) FROM aflyx_legacy_tasks.tasks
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
             FROM aflyx_legacy_tasks.tasks",
        )?;

        let has_dependencies: bool = connection.query_row(
            "SELECT EXISTS(
                SELECT 1 FROM aflyx_legacy_tasks.sqlite_master
                WHERE type = 'table' AND name = 'task_dependencies'
            )",
            [],
            |row| row.get(0),
        )?;
        if has_dependencies {
            connection.execute_batch(
                "INSERT INTO aflyx_task_dependency (task_id, depends_on)
                 SELECT task_id, depends_on
                 FROM aflyx_legacy_tasks.task_dependencies",
            )?;
        }

        let tasks: i64 = connection.query_row(
            "SELECT COUNT(*) FROM aflyx_legacy_tasks.tasks",
            [],
            |row| row.get(0),
        )?;
        let dependencies: i64 = if has_dependencies {
            connection.query_row(
                "SELECT COUNT(*) FROM aflyx_legacy_tasks.task_dependencies",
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
            params![source_key, aflyx_schema::id::now_ms() as i64, tasks, dependencies],
        )?;

        Ok(LegacyTaskImportReport {
            source: source_key.clone(),
            tasks_imported: tasks.max(0) as u64,
            dependencies_imported: dependencies.max(0) as u64,
            already_imported: false,
        })
    });

    let detached = destination.with(|connection| {
        connection.execute_batch("DETACH DATABASE aflyx_legacy_tasks")?;
        Ok(())
    });
    match (imported, detached) {
        (Ok(report), Ok(())) => Ok(report),
        (Err(error), _) => Err(error),
        (Ok(_), Err(error)) => Err(error.into()),
    }
}

#[cfg(test)]
mod legacy_task_tests {
    use super::*;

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
}
