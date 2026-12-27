//! Explicit migration commands. These run offline against the canonical local database.
use std::path::Path;

use aflyx_util::Global;

use crate::cli::parse::Input;
use crate::commands::pretty;
use crate::term::{EOL, write_stdout};

pub async fn legacy(global: &Global, input: &Input) -> anyhow::Result<i32> {
    let source = input
        .str("source")
        .filter(|value| !value.trim().is_empty())
        .ok_or_else(|| anyhow::anyhow!("legacy database path is required"))?;
    let source_path = Path::new(&source);
    anyhow::ensure!(
        source_path.is_file(),
        "legacy database does not exist: {}",
        source_path.display()
    );

    let runtime = aflyx_runtime::build(global)?;
    let report = aflyx_runtime::import_legacy_domains(&runtime, source_path)?;
    let output = serde_json::json!({
        "source": report.archive.source,
        "archive": {
            "tables": report.archive.table_count,
            "rows": report.archive.row_count,
            "alreadyImported": report.archive.already_imported
        },
        "tasks": {
            "imported": report.tasks.tasks_imported,
            "dependencies": report.tasks.dependencies_imported,
            "alreadyImported": report.tasks.already_imported
        },
        "workflows": {
            "imported": report.workflows.workflows_imported,
            "runs": report.workflows.runs_imported,
            "alreadyImported": report.workflows.already_imported
        },
        "memories": {
            "imported": report.memories.memories_imported,
            "alreadyImported": report.memories.already_imported
        },
        "events": {
            "imported": report.events.events_imported,
            "alreadyImported": report.events.already_imported,
            "aggregate": "aflyx:global-events",
            "sessionProjection": false
        },
        "pendingDomains": ["automations", "credentials", "configuration", "security"]
    });
    write_stdout(&format!("{}{EOL}", pretty(&output)));
    Ok(0)
}


/// Convert the old process TOML into the canonical vendor config. This is a separate, explicit
/// operation from database migration; it never edits or deletes the source TOML.
pub async fn legacy_config(global: &Global, input: &Input) -> anyhow::Result<i32> {
    let source = input
        .str("source")
        .filter(|value| !value.trim().is_empty())
        .ok_or_else(|| anyhow::anyhow!("legacy config path is required"))?;
    let source_path = Path::new(&source);
    let destination = global.config.join("aflyx.jsonc");
    let report = aflyx_config::runtime::migrate_legacy_file(source_path, &destination)?;
    let output = serde_json::json!({
        "source": source_path.display().to_string(),
        "destination": report.destination.display().to_string(),
        "providersMigrated": report.providers_migrated,
        "mcpServersMigrated": report.mcp_servers_migrated,
        "enabledProvider": report.enabled_provider,
        "migratedFields": report.migrated_fields,
        "transformedFields": report.transformed_fields,
        "pendingFields": report.pending_fields,
        "warnings": report.warnings
    });
    write_stdout(&format!("{}{EOL}", pretty(&output)));
    Ok(0)
}
