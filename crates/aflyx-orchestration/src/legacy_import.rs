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
