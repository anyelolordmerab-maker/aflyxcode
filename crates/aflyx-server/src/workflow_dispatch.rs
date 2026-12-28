//! Canonical workflow-run dispatcher used by every transport adapter (HTTP, MCP, etc.).
//!
//! This owns run completion, approval handoff, persistence and event publication so callers
//! cannot accidentally create transport-specific execution semantics.

use aflyx_orchestration::{runs, workflows};
use aflyx_storage::Database;
use serde_json::{Value, json};

use crate::NativeBackend;

/// A heartbeat must stop if its dispatcher future is cancelled or unwinds.
struct AbortOnDrop(tokio::task::JoinHandle<()>);

impl AbortOnDrop {
    fn abort(&self) {
        self.0.abort();
    }
}

impl Drop for AbortOnDrop {
    fn drop(&mut self) {
        self.0.abort();
    }
}

fn pending_approval(db: &Database, run_id: &str) -> anyhow::Result<Option<runs::Approval>> {
    let mut pending = runs::list_approvals(db, Some("pending"), Some(run_id), None, 5)?;
    Ok((!pending.is_empty()).then(|| pending.remove(0)))
}

/// Execute a run that has already been claimed with workflows::start_run.
///
/// The function is deliberately transport-neutral. It is the only supported path for
/// adapters to execute an Aflyx DAG run: it publishes lifecycle events, preserves pending
/// approval checkpoints, and durably records terminal success/failure in the vendor database.
pub async fn dispatch_created_workflow_run<B: NativeBackend + ?Sized>(
    db: &Database,
    backend: &B,
    workflow_id: &str,
    run_id: &str,
    session_id: Option<String>,
    directory: String,
) -> Result<Value, String> {
    workflows::resume_run_lease(db, workflow_id, run_id)
        .map_err(|error| format!("cannot acquire workflow run lease: {error}"))?
        .then_some(())
        .ok_or_else(|| "workflow run lease is missing or no longer owned by this run".to_string())?;

    backend.publish_event(
        "workflow.run.started",
        json!({ "id": run_id, "workflowId": workflow_id, "directory": directory }),
    );

    let heartbeat_db = db.clone();
    let heartbeat_run_id = run_id.to_string();
    let heartbeat_workflow_id = workflow_id.to_string();
    let heartbeat = AbortOnDrop(tokio::spawn(async move {
        let mut interval = tokio::time::interval(std::time::Duration::from_secs(20));
        interval.tick().await;
        loop {
            interval.tick().await;
            match workflows::heartbeat_run(
                &heartbeat_db,
                &heartbeat_workflow_id,
                &heartbeat_run_id,
            ) {
                Ok(true) => {}
                Ok(false) => break,
                Err(error) => {
                    tracing::error!(workflow_run = %heartbeat_run_id, error = %error, "workflow lease heartbeat failed");
                    break;
                }
            }
        }
    }));

    let execution = backend
        .execute_workflow(
            workflow_id.to_string(),
            run_id.to_string(),
            session_id,
            directory,
        )
        .await;
    heartbeat.abort();

    match execution {
        Ok(result) => {
            let approval = match pending_approval(db, run_id) {
                Ok(approval) => approval,
                Err(error) => {
                    let message = format!("cannot inspect workflow approvals: {error}");
                    let _ = workflows::finish_run(db, run_id, false, None, Some(&message));
                    return Err(message);
                }
            };
            if let Some(approval) = approval {
                let waiting = match workflows::wait_for_approval(db, workflow_id, run_id) {
                    Ok(waiting) => waiting,
                    Err(error) => {
                        let message = format!("cannot persist workflow approval lease: {error}");
                        let _ = workflows::finish_run(db, run_id, false, None, Some(&message));
                        return Err(message);
                    }
                };
                if !waiting {
                    let message = "workflow approval handoff lost its durable run lease".to_string();
                    let _ = workflows::finish_run(db, run_id, false, None, Some(&message));
                    return Err(message);
                }
                backend.publish_event(
                    "workflow.approval.requested",
                    json!({ "runId": run_id, "workflowId": workflow_id, "approval": approval }),
                );
                let mut data = serde_json::to_value(&result).unwrap_or_else(|_| json!({}));
                if let Some(object) = data.as_object_mut() {
                    object.insert("id".to_string(), json!(run_id));
                    object.insert("status".to_string(), json!("waiting_approval"));
                    object.insert("approval".to_string(), json!(approval));
                }
                return Ok(data);
            }

            let success = result.success;
            let error_text = result.error.clone();
            let result_json = serde_json::to_value(&result).ok();
            if let Err(error) = workflows::finish_run(
                db,
                run_id,
                success,
                result_json.clone(),
                error_text.as_deref(),
            ) {
                tracing::error!(workflow_run = %run_id, error = %error, "failed to persist workflow run");
            }
            if success {
                backend.publish_event(
                    "workflow.run.succeeded",
                    json!({ "id": run_id, "workflowId": workflow_id }),
                );
            } else {
                backend.publish_event(
                    "workflow.run.failed",
                    json!({ "id": run_id, "workflowId": workflow_id, "error": error_text }),
                );
            }
            let mut data = result_json.unwrap_or_else(|| json!({}));
            if let Some(object) = data.as_object_mut() {
                object.insert("id".to_string(), json!(run_id));
            }
            Ok(data)
        }
        Err(message) => {
            if let Err(error) = workflows::finish_run(db, run_id, false, None, Some(&message)) {
                tracing::error!(workflow_run = %run_id, error = %error, "failed to persist failed workflow run");
            }
            backend.publish_event(
                "workflow.run.failed",
                json!({ "id": run_id, "workflowId": workflow_id, "error": message }),
            );
            Err(message)
        }
    }
}
