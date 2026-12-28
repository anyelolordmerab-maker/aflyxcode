//! Canonical workflow-run dispatcher used by every transport adapter (HTTP, MCP, etc.).
//!
//! This owns run completion, approval handoff, persistence and event publication so callers
//! cannot accidentally create transport-specific execution semantics.

use aflyx_orchestration::{runs, workflows};
use aflyx_storage::Database;
use serde_json::{Value, json};

use crate::NativeBackend;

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
    backend.publish_event(
        "workflow.run.started",
        json!({ "id": run_id, "workflowId": workflow_id, "directory": directory }),
    );

    match backend
        .execute_workflow(
            workflow_id.to_string(),
            run_id.to_string(),
            session_id,
            directory,
        )
        .await
    {
        Ok(result) => {
            if let Ok(Some(approval)) = pending_approval(db, run_id) {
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
