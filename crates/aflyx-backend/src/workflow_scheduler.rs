//! Durable scheduler for native workflows (`interval`, `cron`, `startup`, `file_changed`).
//!
//! Claims due work atomically through `aflyx_orchestration::workflows::claim_due_workflows`
//! and executes each claimed workflow through the real vendor Engine/runner/tools/sandbox.

use std::sync::{Arc, Weak};
use std::time::Duration;

use aflyx_orchestration::workflows::{self, ClaimedWorkflow};
use chrono::Utc;

use crate::engine::Engine;

fn now_ms() -> i64 {
    Utc::now().timestamp_millis()
}

async fn execute_claimed(engine: &Arc<Engine>, claimed: ClaimedWorkflow) {
    let db = &engine.app.db;
    let workflow_id = claimed.workflow.id.clone();
    let directory = claimed.workflow.directory.clone();
    let run_id = match workflows::start_run(db, &workflow_id) {
        Ok(run_id) => run_id,
        Err(error) => {
            tracing::warn!(workflow = %workflow_id, %error, "workflow scheduler could not start run");
            return;
        }
    };
    let drop_trigger = claimed.spec.trigger.clone();
    let drop_files: Vec<String> = if let aflyx_orchestration::spec::Trigger::DropFolder {
        path,
        ..
    } = &drop_trigger
    {
        let root =
            aflyx_sandbox::confinement::canonical_workspace(std::path::Path::new(&directory)).ok();
        root.and_then(|root| aflyx_sandbox::confinement::resolve_from_canonical(&root, path).ok())
            .and_then(|dir| std::fs::read_dir(dir).ok())
            .map(|entries| {
                entries
                    .flatten()
                    .filter(|entry| entry.file_type().map(|t| t.is_file()).unwrap_or(false))
                    .filter_map(|entry| entry.file_name().into_string().ok())
                    .collect()
            })
            .unwrap_or_default()
    } else {
        Vec::new()
    };
    let executed = engine
        .execute_workflow_native(&workflow_id, &run_id, None, &directory)
        .await;
    match executed {
        Ok(result) => {
            let success = result.success;
            let error_text = result.error.clone();
            let result_json = serde_json::to_value(&result).ok();
            if let Err(error) =
                workflows::finish_run(db, &run_id, success, result_json, error_text.as_deref())
            {
                tracing::error!(workflow_run = %run_id, %error, "failed to persist scheduled workflow run");
            } else {
                if success {
                    if let aflyx_orchestration::spec::Trigger::DropFolder { path, .. } =
                        &drop_trigger
                    {
                        match aflyx_orchestration::runs::archive_drop_files(
                            &directory,
                            &workflow_id,
                            path,
                            &drop_files,
                        ) {
                            Ok(archived) if !archived.is_empty() => tracing::info!(
                                workflow = %workflow_id,
                                count = archived.len(),
                                "drop_folder files archived"
                            ),
                            Ok(_) => {}
                            Err(error) => {
                                tracing::warn!(workflow = %workflow_id, %error, "drop_folder archive failed")
                            }
                        }
                    }
                }
                tracing::info!(
                    workflow = %workflow_id,
                    workflow_run = %run_id,
                    success,
                    "scheduled workflow finished"
                );
            }
        }
        Err(message) => {
            if let Err(error) = workflows::finish_run(db, &run_id, false, None, Some(&message)) {
                tracing::error!(workflow_run = %run_id, %error, "failed to persist failed scheduled workflow run");
            } else {
                tracing::warn!(workflow = %workflow_id, workflow_run = %run_id, %message, "scheduled workflow failed");
            }
        }
    }
}

/// Run one scheduler pass: claim due workflows and execute each one end-to-end.
/// Returns how many workflows were executed.
pub async fn tick(engine: &Arc<Engine>, now: i64) -> anyhow::Result<usize> {
    let claimed = workflows::claim_due_workflows(&engine.app.db, now)?;
    let count = claimed.len();
    for item in claimed {
        execute_claimed(engine, item).await;
    }
    Ok(count)
}

/// Spawn the background workflow scheduler for a server process. Re-arms `startup`
/// workflows (once per process) and polls due triggers every second (configurable with
/// `AFLYX_WORKFLOW_SCHEDULER_MS`, minimum 25 ms).
pub fn start(engine: &Arc<Engine>) {
    if engine.runner.is_none() {
        tracing::debug!("workflow scheduler disabled: server has no session runner");
        return;
    }
    match workflows::arm_startup_triggers(&engine.app.db, now_ms()) {
        Ok(armed) if armed > 0 => tracing::info!(count = armed, "armed startup workflows"),
        Ok(_) => {}
        Err(error) => tracing::warn!(%error, "failed to arm startup workflows"),
    }
    let poll_ms = std::env::var("AFLYX_WORKFLOW_SCHEDULER_MS")
        .ok()
        .and_then(|value| value.parse::<u64>().ok())
        .filter(|value| *value > 0)
        .unwrap_or(1_000)
        .max(25);
    let weak: Weak<Engine> = Arc::downgrade(engine);
    tokio::spawn(async move {
        let mut ticker = tokio::time::interval(Duration::from_millis(poll_ms));
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            ticker.tick().await;
            let Some(engine) = weak.upgrade() else {
                break;
            };
            if let Err(error) = tick(&engine, now_ms()).await {
                tracing::warn!(%error, "workflow scheduler tick failed");
            }
        }
    });
}
