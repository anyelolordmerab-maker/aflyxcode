//! Operaciones propias de AflyxCode montadas dentro del router del servidor vendor.
//!
//! Comparten `App`, autenticación, CORS, permisos, el Engine y la única base SQLite
//! del backend. No hay un segundo servidor ni un espacio `/v1` paralelo.

use std::collections::HashMap;
use std::path::Path as FsPath;
use std::sync::Arc;

use aflyx_orchestration::error::{self, Kind};
use aflyx_orchestration::spec::WorkflowSpec;
use axum::Json;
use axum::body::Bytes;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::response::sse::{Event as SseEvent, KeepAlive, Sse};
use axum::routing::{MethodRouter, get, patch, post};
use chrono::Utc;
use futures::stream::{self, StreamExt};
use std::convert::Infallible;
use std::time::Duration;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::app::App;


#[derive(Debug, Default, Deserialize)]
struct LegacyEventQuery {
    after: Option<i64>,
    limit: Option<u32>,
    kind: Option<String>,
}

/// Compatibility page over the canonical vendor event aggregate. The route is protected by the
/// server's process authentication gate; the old Store journal is no longer queried.
async fn legacy_event_feed(
    State(app): State<Arc<App>>,
    Query(query): Query<LegacyEventQuery>,
) -> Response {
    match aflyx_orchestration::events::list_since(
        &app.db,
        query.after.unwrap_or(0),
        query.limit.unwrap_or(100),
        query.kind.as_deref(),
    ) {
        Ok(page) => (
            StatusCode::OK,
            Json(json!({
                "events": page.events,
                "next_cursor": page.next_cursor
            })),
        )
            .into_response(),
        Err(error) => internal(error),
    }
}

/// Resumable SSE adapter for the old /v1 event feed. Filtering advances the cursor even when a
/// scanned page has no matching event, avoiding a busy loop on irrelevant event kinds.
async fn legacy_event_stream(
    State(app): State<Arc<App>>,
    headers: axum::http::HeaderMap,
    Query(query): Query<LegacyEventQuery>,
) -> Response {
    let initial = headers
        .get("last-event-id")
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.trim().parse::<i64>().ok())
        .or(query.after)
        .unwrap_or(0)
        .max(0);
    let kind = query.kind;
    let db = app.db.clone();
    let ready = SseEvent::default()
        .event("ready")
        .json_data(json!({ "cursor": initial, "replay": true }))
        .unwrap_or_else(|_| SseEvent::default().event("ready").data("{}"));
    let stream = stream::once(async move { Ok::<_, Infallible>(ready) }).chain(
        stream::unfold((db, initial, kind), |(db, mut after, kind)| async move {
            loop {
                match aflyx_orchestration::events::list_since(
                    &db,
                    after,
                    100,
                    kind.as_deref(),
                ) {
                    Ok(page) if !page.events.is_empty() => {
                        let next = page.next_cursor;
                        let event = SseEvent::default()
                            .id(next.to_string())
                            .json_data(json!({ "events": page.events, "cursor": next }))
                            .unwrap_or_else(|_| SseEvent::default().data("{\"events\":[]}"));
                        return Some((Ok::<_, Infallible>(event), (db, next, kind)));
                    }
                    Ok(page) if page.next_cursor > after => {
                        after = page.next_cursor;
                    }
                    Ok(_) => tokio::time::sleep(Duration::from_millis(300)).await,
                    Err(error) => {
                        tracing::warn!(error = %error, "legacy event stream read failed");
                        tokio::time::sleep(Duration::from_millis(300)).await;
                    }
                }
            }
        }),
    );
    Sse::new(stream)
        .keep_alive(KeepAlive::new().interval(Duration::from_secs(15)))
        .into_response()
}

fn ok(data: Value) -> Response {
    (StatusCode::OK, Json(json!({ "data": data }))).into_response()
}

fn error(status: StatusCode, message: &str) -> Response {
    (
        status,
        Json(json!({ "error": { "code": status.as_u16(), "message": message } })),
    )
        .into_response()
}

fn bad(message: &str) -> Response {
    error(StatusCode::BAD_REQUEST, message)
}

fn internal(e: impl std::fmt::Display) -> Response {
    tracing::error!(error = %e, "aflyx orchestration operation failed");
    error(StatusCode::INTERNAL_SERVER_ERROR, "internal error")
}

fn domain_or_internal(e: anyhow::Error) -> Response {
    if let Some(domain) = error::domain(&e) {
        let status = match domain.kind {
            Kind::Invalid => StatusCode::BAD_REQUEST,
            Kind::NotFound => StatusCode::NOT_FOUND,
            Kind::Conflict => StatusCode::CONFLICT,
        };
        return error(status, &domain.message);
    }
    internal(e)
}

fn optional_bool(body: &Value, key: &str) -> Result<Option<bool>, Response> {
    match body.get(key) {
        None => Ok(None),
        Some(value) => value
            .as_bool()
            .map(Some)
            .ok_or_else(|| bad(&format!("{key} must be a boolean"))),
    }
}

fn optional_str<'a>(body: &'a Value, key: &str) -> Result<Option<&'a str>, Response> {
    match body.get(key) {
        None => Ok(None),
        Some(value) => value
            .as_str()
            .map(Some)
            .ok_or_else(|| bad(&format!("{key} must be a string"))),
    }
}

fn optional_i64(body: &Value, key: &str) -> Result<Option<i64>, Response> {
    match body.get(key) {
        None => Ok(None),
        Some(value) => value
            .as_i64()
            .map(Some)
            .ok_or_else(|| bad(&format!("{key} must be an integer"))),
    }
}

fn optional_f64(body: &Value, key: &str) -> Result<Option<f64>, Response> {
    match body.get(key) {
        None => Ok(None),
        Some(value) => value
            .as_f64()
            .map(Some)
            .ok_or_else(|| bad(&format!("{key} must be a number"))),
    }
}

fn parse_limit(query: &HashMap<String, String>, default: u32) -> Result<u32, Response> {
    match query.get("limit") {
        None => Ok(default),
        Some(raw) => raw
            .parse::<u32>()
            .ok()
            .filter(|v| (1..=500).contains(v))
            .ok_or_else(|| bad("limit must be an integer between 1 and 500")),
    }
}

fn parse_body(body: &Bytes) -> Result<Value, Response> {
    if body.is_empty() {
        return Ok(json!({}));
    }
    let value: Value = serde_json::from_slice(body).map_err(|_| bad("invalid JSON body"))?;
    if !value.is_object() {
        return Err(bad("JSON body must be an object"));
    }
    Ok(value)
}

/// Rutas propias que `router::api_router` fusiona con las operaciones vendor.
pub(crate) fn routes() -> Vec<(&'static str, MethodRouter<Arc<App>>)> {
    vec![
        ("/api/workflow", get(list_workflows).post(create_workflow)),
        ("/v1/events", get(legacy_event_feed)),
        ("/v1/events/stream", get(legacy_event_stream)),
        ("/v1/event", get(legacy_event_stream)),
        // Legacy local-workflow contract backed by the vendor workflow domain and database.
        ("/v1/local/workflows", get(legacy_list_workflows).post(legacy_create_workflow)),
        ("/v1/local/workflows/validate", post(legacy_validate_workflow)),
        ("/v1/local/workflows/export", get(legacy_export_workflows)),
        ("/v1/local/workflows/import", post(legacy_import_workflows)),
        ("/v1/local/workflows/{id}/runs", get(legacy_workflow_runs)),
        ("/v1/local/workflows/{id}/approve", post(legacy_approve_workflow)),
        ("/v1/local/workflows/{id}/disable", post(legacy_disable_workflow)),
        ("/v1/local/workflows/{id}/run", post(start_workflow_run)),
        ("/api/workflow/validate", post(validate_workflow)),
        ("/api/workflow/export", get(export_workflows)),
        ("/api/workflow/import", post(import_workflows)),
        (
            "/api/workflow/{id}",
            get(get_workflow)
                .patch(update_workflow)
                .delete(delete_workflow),
        ),
        ("/api/workflow/{id}/graph", post(update_workflow_graph)),
        ("/api/workflow/{id}/canvas", get(workflow_canvas)),
        ("/api/workflow/{id}/runs", get(list_workflow_runs)),
        ("/api/workflow/{id}/run", post(start_workflow_run)),
        (
            "/api/workflow-runs/{id}",
            get(get_workflow_run).patch(finish_workflow_run),
        ),
        ("/api/workflow-run/{id}", get(get_workflow_run)),
        ("/api/task", get(list_tasks).post(create_task)),
        // Temporary wire-compatibility routes; all handlers use aflyx_task and the vendor Database.
        ("/v1/tasks", get(legacy_list_tasks).post(legacy_create_task)),
        ("/v1/tasks/claim", post(legacy_claim_task)),
        ("/v1/tasks/{id}/heartbeat", post(legacy_heartbeat_task)),
        ("/v1/tasks/{id}/complete", post(legacy_complete_task)),
        ("/api/task/claim", post(claim_task)),
        ("/api/task/board", get(task_board)),
        ("/api/task/{id}", get(get_task)),
        ("/api/task/{id}/retry", post(retry_task)),
        ("/api/task/{id}/complete", post(complete_task)),
        ("/api/task/{id}/fail", post(fail_task)),
        (
            "/api/task/{id}/dependencies",
            get(list_dependencies)
                .post(add_dependency)
                .delete(remove_dependency),
        ),
        (
            "/api/memory",
            get(list_or_search_memory).post(remember_memory),
        ),
        (
            "/api/memory/{id}",
            get(get_memory).delete(forget_memory).patch(update_memory),
        ),
        ("/api/memory/{id}/supersede", patch(supersede_memory)),
        ("/api/memory/inject-preview", post(memory_inject_preview)),
        ("/api/memory/reindex", post(memory_reindex)),
        ("/api/cron/next", get(cron_next)),
        ("/api/workflow/{id}/versions", get(list_workflow_versions)),
        (
            "/api/workflow/{id}/versions/{revision}",
            get(get_workflow_version),
        ),
        (
            "/api/workflow/{id}/versions/{revision}/restore",
            post(restore_workflow_version),
        ),
        (
            "/api/workflow/{id}/version-diff",
            get(workflow_version_diff),
        ),
        (
            "/api/workflow/{id}/webhook/issue",
            post(issue_workflow_webhook),
        ),
        ("/api/workflow/{id}/webhook", get(get_workflow_webhook)),
        ("/api/workflow/{id}/events", get(list_workflow_events)),
        ("/api/workflow-run/{id}/nodes", get(list_run_nodes)),
        ("/api/workflow-run/{id}/checkpoint", get(get_run_checkpoint)),
        ("/api/workflow-run/{id}/cancel", post(cancel_workflow_run)),
        ("/api/workflow-run/{id}/retry", post(retry_workflow_run)),
        ("/api/workflow/events", post(emit_workflow_event)),
        ("/api/approval", get(list_approvals)),
        ("/api/approval/{id}", get(get_approval)),
        ("/api/approval/{id}/approve", post(approve_approval)),
        ("/api/approval/{id}/deny", post(deny_approval)),
        (
            "/api/approval/{id}/request-change",
            post(request_approval_change),
        ),
        ("/api/approval/{id}/context", get(approval_context)),
        ("/api/webhook/{path}/{token}", post(receive_webhook)),
        ("/api/memory/hybrid", post(search_memory_hybrid)),
    ]
}

fn legacy_workflow_json(workflow: &aflyx_orchestration::workflows::Workflow) -> Value {
    let spec = serde_yaml::from_str::<Value>(&workflow.spec)
        .unwrap_or_else(|_| Value::String(workflow.spec.clone()));
    json!({
        "id": workflow.id,
        "spec": spec,
        "approved": workflow.approved,
        "enabled": workflow.enabled,
        "next_run_at": workflow.next_run_at / 1000,
        "trigger_state": workflow.trigger_state,
        "created_at": workflow.time_created / 1000,
        "updated_at": workflow.time_updated / 1000,
    })
}

async fn legacy_list_workflows(State(app): State<Arc<App>>) -> Response {
    match aflyx_orchestration::workflows::list_workflows(&app.db) {
        Ok(rows) => Json(json!({
            "workflows": rows.iter().map(legacy_workflow_json).collect::<Vec<_>>()
        })).into_response(),
        Err(e) => domain_or_internal(e),
    }
}

async fn legacy_create_workflow(State(app): State<Arc<App>>, body: Bytes) -> Response {
    let body = match parse_body(&body) {
        Ok(body) => body,
        Err(response) => return response,
    };
    let spec = match serde_json::to_string(&body) {
        Ok(spec) => spec,
        Err(e) => return internal(e),
    };
    let parsed = match WorkflowSpec::parse(&spec) {
        Ok(parsed) => parsed,
        Err(e) => return bad(&e),
    };
    match aflyx_orchestration::workflows::create_workflow(
        &app.db,
        &spec,
        false,
        &app.meta.cwd,
    ) {
        Ok(workflow) => (
            StatusCode::CREATED,
            Json(json!({
                "id": workflow.id,
                "state": "pending_approval",
                "actions": parsed.actions.len(),
            })),
        ).into_response(),
        Err(e) => domain_or_internal(e),
    }
}

async fn legacy_validate_workflow(body: Bytes) -> Response {
    let body = match parse_body(&body) {
        Ok(body) => body,
        Err(response) => return response,
    };
    match serde_json::to_string(&body)
        .map_err(anyhow::Error::from)
        .and_then(|spec| WorkflowSpec::parse(&spec).map_err(anyhow::Error::msg))
    {
        Ok(parsed) => Json(json!({
            "valid": true,
            "will_be_created_as": "pending_approval",
            "approval_required": true,
            "actions": parsed.actions.len(),
            "trigger": parsed.trigger,
        })).into_response(),
        Err(e) => Json(json!({"valid":false,"error":e.to_string()}))
            .into_response(),
    }
}

async fn legacy_workflow_runs(
    State(app): State<Arc<App>>,
    Path(id): Path<String>,
) -> Response {
    match aflyx_orchestration::workflows::list_runs(&app.db, &id, 50) {
        Ok(rows) => {
            let runs: Vec<Value> = rows.into_iter().map(|mut run| {
                run.started_at /= 1000;
                run.finished_at = run.finished_at.map(|time| time / 1000);
                serde_json::to_value(run).unwrap_or(Value::Null)
            }).collect();
            Json(json!({"workflow_id":id,"runs":runs})).into_response()
        }
        Err(e) => domain_or_internal(e),
    }
}

async fn legacy_approve_workflow(
    State(app): State<Arc<App>>,
    Path(id): Path<String>,
) -> Response {
    match aflyx_orchestration::workflows::approve_and_enable_workflow(&app.db, &id) {
        Ok(true) => Json(json!({"id":id,"approved":true,"enabled":true})).into_response(),
        Ok(false) => error(StatusCode::NOT_FOUND, "workflow not found"),
        Err(e) => domain_or_internal(e),
    }
}

async fn legacy_disable_workflow(
    State(app): State<Arc<App>>,
    Path(id): Path<String>,
) -> Response {
    match aflyx_orchestration::workflows::set_workflow_enabled(&app.db, &id, false) {
        Ok(true) => Json(json!({"id":id,"enabled":false})).into_response(),
        Ok(false) => error(StatusCode::NOT_FOUND, "workflow not found"),
        Err(e) => domain_or_internal(e),
    }
}

async fn legacy_export_workflows(State(app): State<Arc<App>>) -> Response {
    let rows = match aflyx_orchestration::workflows::list_workflows(&app.db) {
        Ok(rows) => rows,
        Err(e) => return domain_or_internal(e),
    };
    let workflows: Vec<Value> = rows.into_iter()
        .filter_map(|workflow| serde_yaml::from_str::<Value>(&workflow.spec).ok())
        .collect();
    let bundle = json!({"version":1,"workflows":workflows});
    match serde_yaml::to_string(&bundle) {
        Ok(yaml) => Json(json!({"yaml":yaml})).into_response(),
        Err(e) => internal(e),
    }
}

async fn legacy_import_workflows(
    State(app): State<Arc<App>>,
    body: Bytes,
) -> Response {
    let body = match parse_body(&body) {
        Ok(body) => body,
        Err(response) => return response,
    };
    let Some(yaml) = body.get("yaml").and_then(Value::as_str) else {
        return bad("yaml is required");
    };
    let bundle: serde_yaml::Value = match serde_yaml::from_str(yaml) {
        Ok(bundle) => bundle,
        Err(e) => return bad(&format!("invalid workflow YAML: {e}")),
    };
    let Some(mapping) = bundle.as_mapping() else {
        return bad("workflow bundle must be an object");
    };
    let version = mapping.get(&serde_yaml::Value::String("version".into()))
        .and_then(serde_yaml::Value::as_u64);
    if version != Some(1) {
        return bad("unsupported workflow bundle version");
    }
    let Some(items) = mapping.get(&serde_yaml::Value::String("workflows".into()))
        .and_then(serde_yaml::Value::as_sequence) else {
        return bad("workflows must be an array");
    };
    let mut prepared = Vec::with_capacity(items.len());
    for item in items {
        let spec = match serde_json::to_string(item) {
            Ok(spec) => spec,
            Err(e) => return bad(&format!("invalid workflow entry: {e}")),
        };
        if let Err(e) = WorkflowSpec::parse(&spec) {
            return bad(&format!("invalid workflow entry: {e}"));
        }
        prepared.push((spec, app.meta.cwd.clone()));
    }
    match aflyx_orchestration::workflows::import_workflow_specs(&app.db, &prepared) {
        Ok(ids) => Json(json!({"imported":ids})).into_response(),
        Err(e) => domain_or_internal(e),
    }
}

async fn list_workflows(State(app): State<Arc<App>>) -> Response {
    match aflyx_orchestration::workflows::list_workflows(&app.db) {
        Ok(rows) => ok(json!(rows)),
        Err(e) => domain_or_internal(e),
    }
}

/// Resolve the workspace directory a workflow is bound to. Defaults to the server
/// working directory; when provided it must be an existing directory and is stored
/// canonicalized. `Err(None)` means the value had the wrong type; `Err(Some(response))`
/// is a ready-to-return validation error.
fn resolve_directory(app: &App, body: &Value) -> Result<String, Option<Response>> {
    let raw = match body.get("directory") {
        None | Some(Value::Null) => None,
        Some(Value::String(value)) => Some(value.trim().to_string()),
        Some(_) => return Err(None),
    };
    let directory = match raw {
        Some(value) if !value.is_empty() => value,
        _ => app.meta.cwd.clone(),
    };
    if directory.contains('\0') {
        return Err(Some(bad("directory contains an invalid character")));
    }
    let path = FsPath::new(&directory);
    if !path.is_dir() {
        return Err(Some(bad("directory does not exist")));
    }
    match std::fs::canonicalize(path) {
        Ok(canonical) => Ok(canonical.to_string_lossy().into_owned()),
        Err(_) => Err(Some(bad("directory cannot be resolved"))),
    }
}

async fn validate_workflow(State(_app): State<Arc<App>>, Json(body): Json<Value>) -> Response {
    let Some(spec) = body.get("spec").and_then(Value::as_str) else {
        return bad("spec is required");
    };
    match WorkflowSpec::parse(spec) {
        Ok(parsed) => {
            let next_run_at = parsed
                .next_run_at(Utc::now().timestamp_millis())
                .map_err(|e| bad(&e))
                .and_then(|next| match next {
                    Some(ms) => Ok(json!(ms)),
                    None => Ok(Value::Null),
                });
            match next_run_at {
                Ok(next_run_at) => ok(json!({
                    "valid": true,
                    "name": parsed.name,
                    "actions": parsed.actions.len(),
                    "max_runtime_seconds": parsed.max_runtime_seconds,
                    "next_run_at": next_run_at,
                })),
                Err(response) => response,
            }
        }
        Err(e) => bad(&e),
    }
}

async fn export_workflows(State(app): State<Arc<App>>) -> Response {
    match aflyx_orchestration::workflows::list_workflows(&app.db) {
        Ok(rows) => {
            let items: Vec<Value> = rows
                .into_iter()
                .map(|w| {
                    json!({
                        "spec": w.spec,
                        "enabled": w.enabled,
                        "directory": w.directory,
                    })
                })
                .collect();
            ok(json!({ "workflows": items }))
        }
        Err(e) => domain_or_internal(e),
    }
}

async fn import_workflows(State(app): State<Arc<App>>, Json(body): Json<Value>) -> Response {
    let items = body
        .get("workflows")
        .and_then(Value::as_array)
        .or_else(|| body.as_array());
    let Some(items) = items else {
        return bad("workflows must be an array");
    };
    if items.len() > 512 {
        return bad("too many workflows to import");
    }
    let mut parsed = Vec::with_capacity(items.len());
    for (index, item) in items.iter().enumerate() {
        let Some(spec) = item.get("spec").and_then(Value::as_str) else {
            return bad(&format!("workflows[{index}].spec is required"));
        };
        if let Err(e) = WorkflowSpec::parse(spec) {
            return bad(&format!("workflows[{index}]: {e}"));
        }
        let enabled = match item.get("enabled") {
            None => false,
            Some(value) => match value.as_bool() {
                Some(value) => value,
                None => return bad(&format!("workflows[{index}].enabled must be a boolean")),
            },
        };
        let directory = match resolve_directory(&app, item) {
            Ok(directory) => directory,
            Err(response) => {
                return match response {
                    Some(response) => response,
                    None => bad(&format!("workflows[{index}].directory is invalid")),
                };
            }
        };
        parsed.push((spec.to_string(), enabled, directory));
    }
    let mut created = Vec::with_capacity(parsed.len());
    for (spec, enabled, directory) in parsed {
        match aflyx_orchestration::workflows::create_workflow(&app.db, &spec, enabled, &directory) {
            Ok(w) => created.push(w),
            Err(e) => return domain_or_internal(e),
        }
    }
    ok(json!({ "workflows": created }))
}

async fn create_workflow(State(app): State<Arc<App>>, Json(body): Json<Value>) -> Response {
    let Some(spec) = body.get("spec").and_then(Value::as_str) else {
        return bad("spec is required");
    };
    let enabled = match optional_bool(&body, "enabled") {
        Ok(Some(value)) => value,
        Ok(None) => match WorkflowSpec::parse(spec) {
            Ok(parsed) => parsed.enabled,
            Err(e) => return bad(&e),
        },
        Err(response) => return response,
    };
    let directory = match resolve_directory(&app, &body) {
        Ok(directory) => directory,
        Err(Some(response)) => return response,
        Err(None) => return bad("directory does not exist"),
    };
    match aflyx_orchestration::workflows::create_workflow(&app.db, spec, enabled, &directory) {
        Ok(workflow) => {
            app.backend.publish_event("workflow.created", json!({
                "id": workflow.id, "revision": workflow.revision, "enabled": workflow.enabled,
            }));
            ok(json!(workflow))
        }
        Err(e) => domain_or_internal(e),
    }
}

fn legacy_actions_graph(actions: &[aflyx_orchestration::spec::Action]) -> Value {
    let mut nodes = Vec::with_capacity(actions.len());
    let mut edges = Vec::new();
    for (index, action) in actions.iter().enumerate() {
        let id = format!("n{}", index + 1);
        nodes.push(json!({
            "id": id,
            "kind": "action",
            "config": { "action": action },
        }));
        if index > 0 {
            edges.push(json!({ "from": format!("n{index}"), "to": id }));
        }
    }
    json!({ "version": 2, "nodes": nodes, "edges": edges })
}

async fn workflow_canvas(State(app): State<Arc<App>>, Path(id): Path<String>) -> Response {
    let db = &app.db;
    let workflow = match aflyx_orchestration::workflows::get_workflow(db, &id) {
        Ok(Some(workflow)) => workflow,
        Ok(None) => return error(StatusCode::NOT_FOUND, "workflow not found"),
        Err(e) => return domain_or_internal(e),
    };
    let spec = match aflyx_orchestration::spec::WorkflowSpec::parse(&workflow.spec) {
        Ok(spec) => spec,
        Err(e) => return error(StatusCode::CONFLICT, &e),
    };
    let name = spec.name.clone();
    let graph = match spec.graph {
        Some(graph) => serde_json::to_value(graph).unwrap_or(Value::Null),
        None => legacy_actions_graph(&spec.actions),
    };
    let versions =
        aflyx_orchestration::runs::list_workflow_versions(db, &id, 10).unwrap_or_default();
    ok(json!({
        "workflow": workflow,
        "name": name,
        "graph": graph,
        "pendingApproval": !workflow.approved,
        "versions": versions,
    }))
}

async fn update_workflow_graph(
    State(app): State<Arc<App>>,
    Path(id): Path<String>,
    Json(body): Json<Value>,
) -> Response {
    let graph = body.get("graph").cloned().unwrap_or(body);
    if !graph.is_object() {
        return bad("graph must be an object");
    }
    match aflyx_orchestration::workflows::update_workflow_graph(&app.db, &id, graph) {
        Ok(Some(workflow)) => {
            let _ = aflyx_orchestration::runs::cancel_pending_approvals_for_workflow(&app.db, &id);
            app.backend.publish_event(
                "workflow.version.created",
                json!({
                    "id": workflow.id,
                    "revision": workflow.revision,
                    "approved": workflow.approved,
                }),
            );
            ok(json!(workflow))
        }
        Ok(None) => error(StatusCode::NOT_FOUND, "workflow not found"),
        Err(e) => domain_or_internal(e),
    }
}

async fn get_workflow(State(app): State<Arc<App>>, Path(id): Path<String>) -> Response {
    match aflyx_orchestration::workflows::get_workflow(&app.db, &id) {
        Ok(Some(w)) => ok(json!(w)),
        Ok(None) => error(StatusCode::NOT_FOUND, "workflow not found"),
        Err(e) => domain_or_internal(e),
    }
}

async fn update_workflow(
    State(app): State<Arc<App>>,
    Path(id): Path<String>,
    Json(body): Json<Value>,
) -> Response {
    let db = &app.db;
    if body.get("spec").is_none() && body.get("approved").is_none() && body.get("enabled").is_none() {
        return bad("no updatable fields (spec, approved, enabled)");
    }
    let spec = match optional_str(&body, "spec") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let approved = match optional_bool(&body, "approved") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let enabled = match optional_bool(&body, "enabled") {
        Ok(value) => value,
        Err(response) => return response,
    };
    if let Some(spec) = spec {
        match aflyx_orchestration::workflows::update_workflow_spec(db, &id, spec) {
            Ok(true) => {}
            Ok(false) => return error(StatusCode::NOT_FOUND, "workflow not found"),
            Err(e) => return domain_or_internal(e),
        }
    }
    if let Some(approved) = approved {
        match aflyx_orchestration::workflows::approve_workflow(db, &id, approved) {
            Ok(true) => {}
            Ok(false) => return error(StatusCode::NOT_FOUND, "workflow not found"),
            Err(e) => return domain_or_internal(e),
        }
    }
    if let Some(enabled) = enabled {
        match aflyx_orchestration::workflows::set_workflow_enabled(db, &id, enabled) {
            Ok(true) => {}
            Ok(false) => return error(StatusCode::NOT_FOUND, "workflow not found"),
            Err(e) => return domain_or_internal(e),
        }
    }
    match aflyx_orchestration::workflows::get_workflow(db, &id) {
        Ok(Some(workflow)) => {
            app.backend.publish_event("workflow.updated", json!({
                "id": workflow.id, "revision": workflow.revision,
                "approved": workflow.approved, "enabled": workflow.enabled,
            }));
            ok(json!(workflow))
        }
        Ok(None) => error(StatusCode::NOT_FOUND, "workflow not found"),
        Err(e) => domain_or_internal(e),
    }
}

async fn delete_workflow(State(app): State<Arc<App>>, Path(id): Path<String>) -> Response {
    match aflyx_orchestration::workflows::delete_workflow(&app.db, &id) {
        Ok(true) => {
            app.backend.publish_event("workflow.deleted", json!({ "id": id }));
            ok(json!({ "deleted": true }))
        }
        Ok(false) => error(StatusCode::NOT_FOUND, "workflow not found"),
        Err(e) => domain_or_internal(e),
    }
}

async fn finish_workflow_run(
    State(app): State<Arc<App>>,
    Path(id): Path<String>,
    Json(body): Json<Value>,
) -> Response {
    let Some(success) = body.get("success").and_then(Value::as_bool) else {
        return bad("success is required and must be a boolean");
    };
    let result = body.get("result").cloned();
    let error_text = match optional_str(&body, "error") {
        Ok(value) => value,
        Err(response) => return response,
    };
    match aflyx_orchestration::workflows::get_run(&app.db, &id) {
        Ok(None) => return error(StatusCode::NOT_FOUND, "workflow run not found"),
        Err(e) => return domain_or_internal(e),
        Ok(Some(run)) if run.finished_at.is_some() => {
            return error(StatusCode::CONFLICT, "workflow run is already finished");
        }
        Ok(Some(_)) => {}
    }
    match aflyx_orchestration::workflows::finish_run(&app.db, &id, success, result, error_text) {
        Ok(true) => {
            app.backend.publish_event(
                if success { "workflow.run.succeeded" } else { "workflow.run.failed" },
                json!({ "id": id, "success": success }),
            );
            ok(json!({ "updated": true }))
        }
        Ok(false) => error(StatusCode::CONFLICT, "workflow run is already finished"),
        Err(e) => domain_or_internal(e),
    }
}

async fn list_workflow_runs(
    State(app): State<Arc<App>>,
    Path(id): Path<String>,
    Query(query): Query<HashMap<String, String>>,
) -> Response {
    let limit = match parse_limit(&query, 50) {
        Ok(limit) => limit,
        Err(response) => return response,
    };
    match aflyx_orchestration::workflows::get_workflow(&app.db, &id) {
        Ok(None) => return error(StatusCode::NOT_FOUND, "workflow not found"),
        Err(e) => return domain_or_internal(e),
        Ok(Some(_)) => {}
    }
    match aflyx_orchestration::workflows::list_runs(&app.db, &id, limit) {
        Ok(rows) => ok(json!(rows)),
        Err(e) => domain_or_internal(e),
    }
}

async fn start_workflow_run(
    State(app): State<Arc<App>>,
    Path(id): Path<String>,
    body: Bytes,
) -> Response {
    let body = match parse_body(&body) {
        Ok(body) => body,
        Err(response) => return response,
    };
    let db = &app.db;
    let workflow = match aflyx_orchestration::workflows::get_workflow(db, &id) {
        Ok(None) => return error(StatusCode::NOT_FOUND, "workflow not found"),
        Err(e) => return domain_or_internal(e),
        Ok(Some(w)) if !w.approved => {
            return error(StatusCode::CONFLICT, "workflow requires approval");
        }
        Ok(Some(w)) if !w.enabled => {
            return error(StatusCode::CONFLICT, "workflow is disabled");
        }
        Ok(Some(w)) => w,
    };
    let requested = match optional_str(&body, "directory") {
        Ok(Some(value)) => value.trim().to_string(),
        Ok(None) => String::new(),
        Err(response) => return response,
    };
    let directory = if !requested.is_empty() {
        requested
    } else if !workflow.directory.trim().is_empty() {
        workflow.directory.clone()
    } else {
        app.meta.cwd.clone()
    };
    if !FsPath::new(&directory).is_dir() {
        return bad("directory does not exist");
    }
    let session_id = match optional_str(&body, "session_id") {
        Ok(value) => value
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string),
        Err(response) => return response,
    };
    let run_id = match aflyx_orchestration::workflows::start_run(db, &id) {
        Ok(run_id) => run_id,
        Err(e) => return domain_or_internal(e),
    };
    execute_created_run(app, id, run_id, session_id, directory).await
}

async fn execute_created_run(
    app: Arc<App>,
    workflow_id: String,
    run_id: String,
    session_id: Option<String>,
    directory: String,
) -> Response {
    let db = &app.db;
    app.backend.publish_event(
        "workflow.run.started",
        json!({
            "id": run_id,
            "workflowId": workflow_id,
            "directory": directory,
        }),
    );
    let executed = app
        .backend
        .execute_workflow(workflow_id.clone(), run_id.clone(), session_id, directory)
        .await;
    match executed {
        Ok(result) => {
            if let Ok(Some(approval)) = pending_approval(db, &run_id) {
                app.backend.publish_event(
                    "workflow.approval.requested",
                    json!({
                        "runId": run_id,
                        "workflowId": workflow_id,
                        "approval": approval,
                    }),
                );
                let result_json = serde_json::to_value(&result).ok();
                let mut data = result_json.unwrap_or_else(|| json!({}));
                if let Some(object) = data.as_object_mut() {
                    object.insert("id".to_string(), json!(run_id));
                    object.insert("status".to_string(), json!("waiting_approval"));
                    object.insert("approval".to_string(), json!(approval));
                }
                return ok(data);
            }
            let success = result.success;
            let error_text = result.error.clone();
            let result_json = serde_json::to_value(&result).ok();
            if let Err(e) = aflyx_orchestration::workflows::finish_run(
                db,
                &run_id,
                success,
                result_json.clone(),
                error_text.as_deref(),
            ) {
                tracing::error!(workflow_run = %run_id, error = %e, "failed to persist workflow run");
            }
            if success {
                app.backend.publish_event(
                    "workflow.run.succeeded",
                    json!({"id": run_id, "workflowId": workflow_id}),
                );
            } else {
                app.backend.publish_event(
                    "workflow.run.failed",
                    json!({
                        "id": run_id,
                        "workflowId": workflow_id,
                        "error": error_text,
                    }),
                );
            }
            let mut data = result_json.unwrap_or_else(|| json!({}));
            if let Some(object) = data.as_object_mut() {
                object.insert("id".to_string(), json!(run_id));
            }
            ok(data)
        }
        Err(message) => {
            if let Err(e) =
                aflyx_orchestration::workflows::finish_run(db, &run_id, false, None, Some(&message))
            {
                tracing::error!(workflow_run = %run_id, error = %e, "failed to persist failed workflow run");
            }
            app.backend.publish_event(
                "workflow.run.failed",
                json!({
                    "id": run_id,
                    "workflowId": workflow_id,
                    "error": message,
                }),
            );
            let status = if message.contains("directory")
                || message.contains("session")
                || message.contains("not approved")
                || message.contains("disabled")
                || message.contains("not found")
            {
                StatusCode::BAD_REQUEST
            } else {
                StatusCode::INTERNAL_SERVER_ERROR
            };
            error(status, &message)
        }
    }
}

async fn list_tasks(
    State(app): State<Arc<App>>,
    Query(query): Query<HashMap<String, String>>,
) -> Response {
    let Some(project_id) = query.get("project_id") else {
        return bad("project_id is required");
    };
    match aflyx_orchestration::tasks::list_tasks(
        &app.db,
        project_id,
        query.get("state").map(String::as_str),
    ) {
        Ok(rows) => ok(json!(rows)),
        Err(e) => domain_or_internal(e),
    }
}

async fn create_task(State(app): State<Arc<App>>, Json(body): Json<Value>) -> Response {
    let Some(project_id) = body.get("project_id").and_then(Value::as_str) else {
        return bad("project_id is required");
    };
    let Some(title) = body.get("title").and_then(Value::as_str) else {
        return bad("title is required");
    };
    let description = match optional_str(&body, "description") {
        Ok(value) => value.unwrap_or(""),
        Err(response) => return response,
    };
    let priority = match optional_i64(&body, "priority") {
        Ok(value) => value.unwrap_or(0),
        Err(response) => return response,
    };
    let max_attempts = match optional_i64(&body, "max_attempts") {
        Ok(value) => value.unwrap_or(3),
        Err(response) => return response,
    };
    match aflyx_orchestration::tasks::create_task(
        &app.db,
        project_id,
        title,
        description,
        priority,
        max_attempts,
    ) {
        Ok(task) => {
            app.backend.publish_event("task.created", json!({
                "id": task.id, "projectId": task.project_id, "title": task.title,
            }));
            ok(json!(task))
        }
        Err(e) => domain_or_internal(e),
    }
}

fn legacy_task_json(task: &aflyx_orchestration::tasks::Task) -> Value {
    let mut value = serde_json::to_value(task).unwrap_or(Value::Null);
    if let Some(object) = value.as_object_mut() {
        if object.get("state").and_then(Value::as_str) == Some("pending") {
            object.insert("state".to_string(), json!("queued"));
        } else if object.get("state").and_then(Value::as_str) == Some("done") {
            object.insert("state".to_string(), json!("succeeded"));
        }
        object.insert("created_at".to_string(), json!(task.time_created / 1000));
        object.insert("updated_at".to_string(), json!(task.time_updated / 1000));
        object.insert(
            "lease_until".to_string(),
            task.lease_until.map(|time| json!(time / 1000)).unwrap_or(Value::Null),
        );
        object.insert("next_run_at".to_string(), json!(task.next_run_at / 1000));
        object.remove("time_created");
        object.remove("time_updated");
    }
    value
}

async fn legacy_list_tasks(
    State(app): State<Arc<App>>,
    Query(query): Query<HashMap<String, String>>,
) -> Response {
    let state = query.get("state").map(String::as_str).map(|state| match state {
        "queued" => "pending",
        "succeeded" => "done",
        other => other,
    });
    let rows = if let Some(project_id) = query.get("project_id") {
        aflyx_orchestration::tasks::list_tasks(&app.db, project_id, state)
    } else {
        aflyx_orchestration::tasks::list_all_tasks(&app.db, state)
    };
    match rows {
        Ok(tasks) => Json(json!({
            "tasks": tasks.iter().map(legacy_task_json).collect::<Vec<_>>()
        })).into_response(),
        Err(e) => domain_or_internal(e),
    }
}

async fn legacy_create_task(State(app): State<Arc<App>>, body: Bytes) -> Response {
    let body = match parse_body(&body) {
        Ok(body) => body,
        Err(response) => return response,
    };
    let Some(title) = body.get("title").and_then(Value::as_str) else {
        return bad("title is required");
    };
    let description = match optional_str(&body, "description") {
        Ok(value) => value.unwrap_or(""),
        Err(response) => return response,
    };
    let project_id = body.get("project_id").and_then(Value::as_str)
        .filter(|value| !value.trim().is_empty()).unwrap_or("default");
    let priority = match optional_i64(&body, "priority") {
        Ok(value) => value.unwrap_or(0),
        Err(response) => return response,
    };
    let max_attempts = match optional_i64(&body, "max_attempts") {
        Ok(value) => value.unwrap_or(3),
        Err(response) => return response,
    };
    let budget_usd = match optional_f64(&body, "budget_usd") {
        Ok(value) => value.unwrap_or(0.0),
        Err(response) => return response,
    };
    let depends_on = match body.get("depends_on") {
        None => Vec::new(),
        Some(Value::Array(values)) => {
            let mut out = Vec::with_capacity(values.len());
            for value in values {
                let Some(value) = value.as_str() else {
                    return bad("depends_on entries must be strings");
                };
                out.push(value.to_string());
            }
            out
        }
        Some(_) => return bad("depends_on must be an array"),
    };
    match aflyx_orchestration::tasks::create_task_with_options(
        &app.db, project_id, title, description, priority, max_attempts, budget_usd, &depends_on,
    ) {
        Ok(task) => {
            app.backend.publish_event("task.created", json!({
                "id": task.id, "projectId": task.project_id, "title": task.title,
            }));
            (
                StatusCode::CREATED,
                Json(json!({"id":task.id,"state":"queued"})),
            ).into_response()
        }
        Err(e) => domain_or_internal(e),
    }
}

async fn legacy_claim_task(State(app): State<Arc<App>>, body: Bytes) -> Response {
    let body = match parse_body(&body) {
        Ok(body) => body,
        Err(response) => return response,
    };
    let Some(worker_id) = body.get("worker_id").and_then(Value::as_str) else {
        return bad("worker_id is required");
    };
    match aflyx_orchestration::tasks::claim_next_task(&app.db, worker_id, 90_000) {
        Ok(task) => {
            if let Some(task) = task {
                app.backend.publish_event("task.claimed", json!({
                    "id": task.id, "workerId": worker_id,
                }));
                Json(json!({"task":legacy_task_json(&task)})).into_response()
            } else {
                Json(json!({"task":Value::Null})).into_response()
            }
        }
        Err(e) => domain_or_internal(e),
    }
}

async fn legacy_heartbeat_task(
    State(app): State<Arc<App>>,
    Path(id): Path<String>,
    body: Bytes,
) -> Response {
    let body = match parse_body(&body) {
        Ok(body) => body,
        Err(response) => return response,
    };
    let Some(worker_id) = body.get("worker_id").and_then(Value::as_str) else {
        return bad("worker_id is required");
    };
    match aflyx_orchestration::tasks::heartbeat_task(&app.db, &id, worker_id, 90_000) {
        Ok(true) => Json(json!({"id":id,"lease_extended":true})).into_response(),
        Ok(false) => error(StatusCode::CONFLICT, "worker does not own active task lease"),
        Err(e) => domain_or_internal(e),
    }
}

async fn legacy_complete_task(
    State(app): State<Arc<App>>,
    Path(id): Path<String>,
    body: Bytes,
) -> Response {
    let body = match parse_body(&body) {
        Ok(body) => body,
        Err(response) => return response,
    };
    let Some(worker_id) = body.get("worker_id").and_then(Value::as_str) else {
        return bad("worker_id is required");
    };
    let success = match optional_bool(&body, "success") {
        Ok(value) => value.unwrap_or(true),
        Err(response) => return response,
    };
    let output = match optional_str(&body, "output") {
        Ok(value) => value.unwrap_or(""),
        Err(response) => return response,
    };
    let result = if success {
        aflyx_orchestration::tasks::complete_task_owned(&app.db, &id, Some(worker_id), Some(output))
    } else {
        let message = match optional_str(&body, "error") {
            Ok(value) => value.unwrap_or("task failed"),
            Err(response) => return response,
        };
        aflyx_orchestration::tasks::fail_task_owned(&app.db, &id, Some(worker_id), message, None)
    };
    match result {
        Ok(true) => {
            app.backend.publish_event(
                if success { "task.completed" } else { "task.failed" },
                json!({"id":id,"workerId":worker_id}),
            );
            Json(json!({"id":id,"accepted":true})).into_response()
        }
        Ok(false) => error(StatusCode::NOT_FOUND, "task not found"),
        Err(e) => domain_or_internal(e),
    }
}

async fn get_task(State(app): State<Arc<App>>, Path(id): Path<String>) -> Response {
    match aflyx_orchestration::tasks::get_task(&app.db, &id) {
        Ok(Some(task)) => ok(json!(task)),
        Ok(None) => error(StatusCode::NOT_FOUND, "task not found"),
        Err(e) => domain_or_internal(e),
    }
}

async fn claim_task(State(app): State<Arc<App>>, Json(body): Json<Value>) -> Response {
    let Some(worker_id) = body.get("worker_id").and_then(Value::as_str) else {
        return bad("worker_id is required");
    };
    let lease_ms = match optional_i64(&body, "lease_ms") {
        Ok(value) => value.unwrap_or(60_000),
        Err(response) => return response,
    };
    match aflyx_orchestration::tasks::claim_next_task(&app.db, worker_id, lease_ms) {
        Ok(task) => {
            if let Some(task) = &task {
                app.backend.publish_event("task.claimed", json!({
                    "id": task.id, "workerId": worker_id,
                }));
            }
            ok(json!(task))
        }
        Err(e) => domain_or_internal(e),
    }
}

async fn complete_task(
    State(app): State<Arc<App>>,
    Path(id): Path<String>,
    Json(body): Json<Value>,
) -> Response {
    let output = match optional_str(&body, "output") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let worker_id = match optional_str(&body, "worker_id") {
        Ok(value) => value,
        Err(response) => return response,
    };
    match aflyx_orchestration::tasks::complete_task_owned(&app.db, &id, worker_id, output) {
        Ok(true) => {
            app.backend.publish_event("task.completed", json!({ "id": id }));
            ok(json!({ "updated": true }))
        }
        Ok(false) => error(StatusCode::NOT_FOUND, "task not found"),
        Err(e) => domain_or_internal(e),
    }
}

async fn fail_task(
    State(app): State<Arc<App>>,
    Path(id): Path<String>,
    Json(body): Json<Value>,
) -> Response {
    let Some(message) = body.get("error").and_then(Value::as_str) else {
        return bad("error is required");
    };
    let retry_at = match optional_i64(&body, "retry_at") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let worker_id = match optional_str(&body, "worker_id") {
        Ok(value) => value,
        Err(response) => return response,
    };
    match aflyx_orchestration::tasks::fail_task_owned(&app.db, &id, worker_id, message, retry_at) {
        Ok(true) => {
            app.backend.publish_event("task.failed", json!({ "id": id, "error": message }));
            ok(json!({ "updated": true }))
        }
        Ok(false) => error(StatusCode::NOT_FOUND, "task not found"),
        Err(e) => domain_or_internal(e),
    }
}

async fn list_dependencies(State(app): State<Arc<App>>, Path(id): Path<String>) -> Response {
    match aflyx_orchestration::tasks::dependencies(&app.db, &id) {
        Ok(rows) => ok(json!(rows)),
        Err(e) => domain_or_internal(e),
    }
}

async fn add_dependency(
    State(app): State<Arc<App>>,
    Path(id): Path<String>,
    Json(body): Json<Value>,
) -> Response {
    let Some(depends_on) = body.get("depends_on").and_then(Value::as_str) else {
        return bad("depends_on is required");
    };
    match aflyx_orchestration::tasks::add_dependency(&app.db, &id, depends_on) {
        Ok(changed) => ok(json!({ "changed": changed })),
        Err(e) => domain_or_internal(e),
    }
}

async fn remove_dependency(
    State(app): State<Arc<App>>,
    Path(id): Path<String>,
    Query(query): Query<HashMap<String, String>>,
) -> Response {
    let Some(depends_on) = query.get("depends_on") else {
        return bad("depends_on is required");
    };
    match aflyx_orchestration::tasks::remove_dependency(&app.db, &id, depends_on) {
        Ok(changed) => ok(json!({ "changed": changed })),
        Err(e) => domain_or_internal(e),
    }
}

async fn remember_memory(State(app): State<Arc<App>>, Json(body): Json<Value>) -> Response {
    let Some(scope) = body.get("scope").and_then(Value::as_str) else {
        return bad("scope is required");
    };
    let Some(scope_id) = body.get("scope_id").and_then(Value::as_str) else {
        return bad("scope_id is required");
    };
    let Some(content) = body.get("content").and_then(Value::as_str) else {
        return bad("content is required");
    };
    let kind = match optional_str(&body, "kind") {
        Ok(value) => value.unwrap_or("fact"),
        Err(response) => return response,
    };
    let source = match optional_str(&body, "source") {
        Ok(value) => value.unwrap_or("user"),
        Err(response) => return response,
    };
    let confidence = match optional_f64(&body, "confidence") {
        Ok(value) => value.unwrap_or(1.0),
        Err(response) => return response,
    };
    let expires_at = match optional_i64(&body, "expires_at") {
        Ok(value) => value,
        Err(response) => return response,
    };
    match aflyx_orchestration::memory::remember(
        &app.db, scope, scope_id, kind, content, source, confidence, expires_at,
    ) {
        Ok(mem) => {
            app.backend.publish_event("memory.created", json!({
                "id": mem.id, "scope": mem.scope, "scopeId": mem.scope_id, "kind": mem.kind,
            }));
            ok(json!(mem))
        },
        Err(e) => domain_or_internal(e),
    }
}

async fn list_or_search_memory(
    State(app): State<Arc<App>>,
    Query(query): Query<HashMap<String, String>>,
) -> Response {
    let limit = match parse_limit(&query, 50) {
        Ok(limit) => limit,
        Err(response) => return response,
    };
    if let Some(search) = query.get("search").filter(|q| !q.is_empty()) {
        return match aflyx_orchestration::memory::search_memories(
            &app.db,
            search,
            query.get("scope").map(String::as_str),
            query.get("scope_id").map(String::as_str),
            limit,
        ) {
            Ok(rows) => ok(json!(rows)),
            Err(e) => domain_or_internal(e),
        };
    }
    let (Some(scope), Some(scope_id)) = (query.get("scope"), query.get("scope_id")) else {
        return bad("scope and scope_id are required");
    };
    let include_forgotten = matches!(
        query.get("include_forgotten").map(String::as_str),
        Some("1" | "true" | "yes")
    );
    match aflyx_orchestration::memory::list_memories(
        &app.db,
        scope,
        scope_id,
        include_forgotten,
        limit,
    ) {
        Ok(rows) => ok(json!(rows)),
        Err(e) => domain_or_internal(e),
    }
}

async fn get_memory(State(app): State<Arc<App>>, Path(id): Path<String>) -> Response {
    match aflyx_orchestration::memory::get_memory(&app.db, &id) {
        Ok(Some(mem)) => ok(json!(mem)),
        Ok(None) => error(StatusCode::NOT_FOUND, "memory not found"),
        Err(e) => domain_or_internal(e),
    }
}

async fn forget_memory(State(app): State<Arc<App>>, Path(id): Path<String>) -> Response {
    match aflyx_orchestration::memory::forget_memory(&app.db, &id) {
        Ok(true) => {
            app.backend.publish_event("memory.forgotten", json!({ "id": id }));
            ok(json!({ "forgotten": true }))
        },
        Ok(false) => error(StatusCode::NOT_FOUND, "memory not found"),
        Err(e) => domain_or_internal(e),
    }
}

async fn supersede_memory(
    State(app): State<Arc<App>>,
    Path(id): Path<String>,
    Json(body): Json<Value>,
) -> Response {
    let Some(new_id) = body.get("new_id").and_then(Value::as_str) else {
        return bad("new_id is required");
    };
    match aflyx_orchestration::memory::supersede_memory(&app.db, &id, new_id) {
        Ok(true) => {
            app.backend.publish_event("memory.superseded", json!({ "id": id, "newId": new_id }));
            ok(json!({ "superseded": true }))
        },
        Ok(false) => error(StatusCode::NOT_FOUND, "memory not found"),
        Err(e) => domain_or_internal(e),
    }
}

async fn cron_next(Query(query): Query<HashMap<String, String>>) -> Response {
    let Some(expression) = query.get("expression").filter(|v| !v.is_empty()) else {
        return bad("expression is required");
    };
    let timezone = query.get("timezone").map(String::as_str).unwrap_or("UTC");
    let trigger = match aflyx_orchestration::cron::CronTrigger::parse(expression, timezone) {
        Ok(trigger) => trigger,
        Err(e) => return bad(&format!("invalid cron expression: {e}")),
    };
    match trigger.next_after(Utc::now()) {
        Ok(next) => ok(json!({
            "next": next.to_rfc3339(),
            "next_ms": next.timestamp_millis(),
            "timezone": timezone,
        })),
        Err(e) => bad(&format!("invalid cron expression: {e}")),
    }
}

fn pending_approval(
    db: &aflyx_storage::Database,
    run_id: &str,
) -> anyhow::Result<Option<aflyx_orchestration::runs::Approval>> {
    let mut pending =
        aflyx_orchestration::runs::list_approvals(db, Some("pending"), Some(run_id), None, 5)?;
    Ok((!pending.is_empty()).then(|| pending.remove(0)))
}

async fn list_workflow_versions(
    State(app): State<Arc<App>>,
    Path(id): Path<String>,
    Query(query): Query<HashMap<String, String>>,
) -> Response {
    let limit = query
        .get("limit")
        .and_then(|value| value.parse::<u32>().ok())
        .unwrap_or(50);
    match aflyx_orchestration::runs::list_workflow_versions(&app.db, &id, limit) {
        Ok(rows) => ok(json!(rows)),
        Err(e) => domain_or_internal(e),
    }
}

async fn get_workflow_version(
    State(app): State<Arc<App>>,
    Path((id, revision)): Path<(String, i64)>,
) -> Response {
    match aflyx_orchestration::runs::get_workflow_version(&app.db, &id, revision) {
        Ok(Some(version)) => ok(json!(version)),
        Ok(None) => error(StatusCode::NOT_FOUND, "workflow version not found"),
        Err(e) => domain_or_internal(e),
    }
}

async fn restore_workflow_version(
    State(app): State<Arc<App>>,
    Path((id, revision)): Path<(String, i64)>,
) -> Response {
    match aflyx_orchestration::workflows::restore_workflow_version(&app.db, &id, revision) {
        Ok(Some(workflow)) => {
            let _ = aflyx_orchestration::runs::cancel_pending_approvals_for_workflow(&app.db, &id);
            ok(json!(workflow))
        }
        Ok(None) => error(StatusCode::NOT_FOUND, "workflow or version not found"),
        Err(e) => domain_or_internal(e),
    }
}

async fn workflow_version_diff(
    State(app): State<Arc<App>>,
    Path(id): Path<String>,
    Query(query): Query<HashMap<String, String>>,
) -> Response {
    let (Some(from), Some(to)) = (
        query
            .get("from")
            .and_then(|value| value.parse::<i64>().ok()),
        query.get("to").and_then(|value| value.parse::<i64>().ok()),
    ) else {
        return bad("from and to revisions are required");
    };
    match aflyx_orchestration::runs::version_diff(&app.db, &id, from, to) {
        Ok(Some(diff)) => ok(diff),
        Ok(None) => error(StatusCode::NOT_FOUND, "workflow or version not found"),
        Err(e) => domain_or_internal(e),
    }
}

async fn issue_workflow_webhook(State(app): State<Arc<App>>, Path(id): Path<String>) -> Response {
    match aflyx_orchestration::runs::issue_webhook(&app.db, &id) {
        Ok(Some((token, path))) => ok(json!({
            "token": token,
            "path": path,
            "url": format!("/api/webhook/{path}/{token}"),
            "notice": "El token se muestra una sola vez; en la base solo queda su SHA-256."
        })),
        Ok(None) => error(StatusCode::NOT_FOUND, "workflow not found"),
        Err(e) => domain_or_internal(e),
    }
}

async fn get_workflow_webhook(State(app): State<Arc<App>>, Path(id): Path<String>) -> Response {
    match aflyx_orchestration::runs::webhook_info(&app.db, &id) {
        Ok(Some(info)) => ok(info),
        Ok(None) => error(
            StatusCode::NOT_FOUND,
            "webhook is not configured for this workflow",
        ),
        Err(e) => domain_or_internal(e),
    }
}

async fn list_workflow_events(
    State(app): State<Arc<App>>,
    Path(id): Path<String>,
    Query(query): Query<HashMap<String, String>>,
) -> Response {
    let limit = query
        .get("limit")
        .and_then(|value| value.parse::<u32>().ok())
        .unwrap_or(50);
    match aflyx_orchestration::runs::list_trigger_events(&app.db, &id, limit) {
        Ok(events) => ok(json!(events)),
        Err(e) => domain_or_internal(e),
    }
}

async fn list_run_nodes(State(app): State<Arc<App>>, Path(id): Path<String>) -> Response {
    match aflyx_orchestration::runs::list_node_runs(&app.db, &id) {
        Ok(nodes) => ok(json!({ "runId": id, "nodes": nodes })),
        Err(e) => domain_or_internal(e),
    }
}

async fn get_run_checkpoint(State(app): State<Arc<App>>, Path(id): Path<String>) -> Response {
    match aflyx_orchestration::runs::get_checkpoint(&app.db, &id) {
        Ok(Some(checkpoint)) => ok(json!(checkpoint)),
        Ok(None) => error(StatusCode::NOT_FOUND, "run has no suspended checkpoint"),
        Err(e) => domain_or_internal(e),
    }
}

async fn list_approvals(
    State(app): State<Arc<App>>,
    Query(query): Query<HashMap<String, String>>,
) -> Response {
    let limit = query
        .get("limit")
        .and_then(|value| value.parse::<u32>().ok())
        .unwrap_or(100);
    match aflyx_orchestration::runs::list_approvals(
        &app.db,
        query.get("status").map(String::as_str),
        query.get("run_id").map(String::as_str),
        query.get("workflow_id").map(String::as_str),
        limit,
    ) {
        Ok(rows) => ok(json!(rows)),
        Err(e) => domain_or_internal(e),
    }
}

async fn get_approval(State(app): State<Arc<App>>, Path(id): Path<String>) -> Response {
    match aflyx_orchestration::runs::get_approval(&app.db, &id) {
        Ok(Some(approval)) => ok(json!(approval)),
        Ok(None) => error(StatusCode::NOT_FOUND, "approval not found"),
        Err(e) => domain_or_internal(e),
    }
}

async fn decide_approval_route(app: Arc<App>, id: String, approve: bool, body: &Bytes) -> Response {
    let body = match parse_body(body) {
        Ok(body) => body,
        Err(response) => return response,
    };
    let reason = match optional_str(&body, "reason") {
        Ok(value) => value.map(str::to_string),
        Err(response) => return response,
    };
    let decided_by = match optional_str(&body, "decided_by") {
        Ok(value) => value.map(str::to_string),
        Err(response) => return response,
    };
    if reason.as_ref().is_some_and(|r| r.len() > 1000) {
        return bad("reason exceeds 1000 bytes");
    }
    let db = &app.db;
    match aflyx_orchestration::runs::decide_approval(
        db,
        &id,
        approve,
        reason.as_deref(),
        decided_by.as_deref().or(Some("user")),
    ) {
        Ok(aflyx_orchestration::runs::ApprovalDecision::NotFound) => {
            error(StatusCode::NOT_FOUND, "approval not found")
        }
        Ok(aflyx_orchestration::runs::ApprovalDecision::AlreadyDecided(approval)) => {
            let (status, message) = if approval.status == "cancelled" && approve {
                (
                    StatusCode::CONFLICT,
                    "approval invalidated: the workflow revision changed",
                )
            } else {
                (StatusCode::CONFLICT, "approval was already decided")
            };
            (status, Json(json!({ "error": { "code": status.as_u16(), "message": message, "approval": approval } }))).into_response()
        }
        Ok(aflyx_orchestration::runs::ApprovalDecision::Decided(approval)) => {
            let decided_event = json!({
                "id": approval.id,
                "approvalId": approval.id,
                "workflowId": approval.workflow_id,
                "runId": approval.run_id,
                "decision": if approve { "approved" } else { "denied" },
                "reason": approval.reason,
                "decidedBy": approval.decided_by,
            });
            app.backend
                .publish_event("workflow.approval.decided", decided_event);
            if !approve {
                let _ = aflyx_orchestration::runs::clear_checkpoint(db, &approval.run_id);
                let _ = aflyx_orchestration::workflows::finish_run(
                    db,
                    &approval.run_id,
                    false,
                    None,
                    Some("approval denied by user"),
                );
                app.backend.publish_event(
                    "workflow.run.failed",
                    json!({
                        "id": approval.run_id,
                        "workflowId": approval.workflow_id,
                        "error": "approval denied by user",
                    }),
                );
                return ok(json!({ "approval": approval, "status": "denied" }));
            }
            let checkpoint = match aflyx_orchestration::runs::get_checkpoint(db, &approval.run_id) {
                Ok(Some(checkpoint)) => checkpoint,
                Ok(None) => {
                    let _ = aflyx_orchestration::workflows::finish_run(
                        db,
                        &approval.run_id,
                        false,
                        None,
                        Some("approval checkpoint is missing"),
                    );
                    return error(
                        StatusCode::CONFLICT,
                        "approval checkpoint is missing or already resumed",
                    );
                }
                Err(e) => return domain_or_internal(e),
            };
            let checkpoint_json = match serde_json::to_string(&checkpoint) {
                Ok(json) => json,
                Err(e) => return internal(e),
            };
            match app.backend.resume_workflow(checkpoint_json).await {
                Ok(result) => {
                    if let Ok(Some(next)) = pending_approval(db, &approval.run_id) {
                        app.backend.publish_event(
                            "workflow.approval.requested",
                            json!({
                                "runId": approval.run_id,
                                "workflowId": approval.workflow_id,
                                "approval": next,
                            }),
                        );
                        let result_json = serde_json::to_value(&result).ok();
                        return ok(json!({
                            "approval": approval,
                            "status": "waiting_approval",
                            "nextApproval": next,
                            "result": result_json,
                        }));
                    }
                    let _ = aflyx_orchestration::runs::clear_checkpoint(db, &approval.run_id);
                    let result_json = serde_json::to_value(&result).ok();
                    if let Err(e) = aflyx_orchestration::workflows::finish_run(
                        db,
                        &approval.run_id,
                        result.success,
                        result_json.clone(),
                        result.error.as_deref(),
                    ) {
                        tracing::error!(run = %approval.run_id, %e, "failed to finish resumed run");
                    }
                    if result.success {
                        app.backend.publish_event(
                            "workflow.run.succeeded",
                            json!({
                                "id": approval.run_id,
                                "workflowId": approval.workflow_id,
                            }),
                        );
                    } else {
                        app.backend.publish_event(
                            "workflow.run.failed",
                            json!({
                                "id": approval.run_id,
                                "workflowId": approval.workflow_id,
                                "error": result.error,
                            }),
                        );
                    }
                    ok(json!({
                        "approval": approval,
                        "status": if result.success { "approved" } else { "failed" },
                        "result": result_json,
                    }))
                }
                Err(message) => {
                    let _ = aflyx_orchestration::workflows::finish_run(
                        db,
                        &approval.run_id,
                        false,
                        None,
                        Some(&message),
                    );
                    app.backend.publish_event(
                        "workflow.run.failed",
                        json!({
                            "id": approval.run_id,
                            "workflowId": approval.workflow_id,
                            "error": message,
                        }),
                    );
                    error(StatusCode::INTERNAL_SERVER_ERROR, &message)
                }
            }
        }
        Err(e) => domain_or_internal(e),
    }
}

async fn approve_approval(
    State(app): State<Arc<App>>,
    Path(id): Path<String>,
    body: Bytes,
) -> Response {
    decide_approval_route(app, id, true, &body).await
}

async fn deny_approval(
    State(app): State<Arc<App>>,
    Path(id): Path<String>,
    body: Bytes,
) -> Response {
    decide_approval_route(app, id, false, &body).await
}

/// Ejecuta un workflow disparado por evento/webhook y respeta la suspensión por aprobación.
async fn execute_triggered(
    app: &Arc<App>,
    workflow_id: &str,
    directory: &str,
    session_id: Option<String>,
) -> Result<Value, (StatusCode, String)> {
    let db = &app.db;
    let run_id = aflyx_orchestration::workflows::start_run(db, workflow_id)
        .map_err(|e| (StatusCode::CONFLICT, e.to_string()))?;
    app.backend.publish_event(
        "workflow.run.started",
        json!({"id": run_id, "workflowId": workflow_id, "directory": directory}),
    );
    match app
        .backend
        .execute_workflow(
            workflow_id.to_string(),
            run_id.clone(),
            session_id,
            directory.to_string(),
        )
        .await
    {
        Ok(result) => {
            if let Ok(Some(approval)) = pending_approval(db, &run_id) {
                app.backend.publish_event(
                    "workflow.approval.requested",
                    json!({
                        "runId": run_id,
                        "workflowId": workflow_id,
                        "approval": approval,
                    }),
                );
                return Ok(json!({
                    "runId": run_id,
                    "status": "waiting_approval",
                    "approval": approval,
                    "workflowId": workflow_id,
                }));
            }
            let result_json = serde_json::to_value(&result).ok();
            let _ = aflyx_orchestration::workflows::finish_run(
                db,
                &run_id,
                result.success,
                result_json.clone(),
                result.error.as_deref(),
            );
            if result.success {
                app.backend.publish_event(
                    "workflow.run.succeeded",
                    json!({"id": run_id, "workflowId": workflow_id}),
                );
            } else {
                app.backend.publish_event(
                    "workflow.run.failed",
                    json!({
                        "id": run_id,
                        "workflowId": workflow_id,
                        "error": result.error,
                    }),
                );
            }
            Ok(json!({
                "runId": run_id,
                "success": result.success,
                "result": result_json,
                "workflowId": workflow_id,
            }))
        }
        Err(message) => {
            let _ = aflyx_orchestration::workflows::finish_run(
                db,
                &run_id,
                false,
                None,
                Some(&message),
            );
            app.backend.publish_event(
                "workflow.run.failed",
                json!({"id": run_id, "workflowId": workflow_id, "error": message}),
            );
            Err((StatusCode::INTERNAL_SERVER_ERROR, message))
        }
    }
}

async fn receive_webhook(
    State(app): State<Arc<App>>,
    Path((path, token)): Path<(String, String)>,
    _body: Bytes,
) -> Response {
    let workflow_id = match aflyx_orchestration::runs::resolve_webhook(&app.db, &path, &token) {
        Ok(Some(workflow_id)) => workflow_id,
        Ok(None) => return error(StatusCode::NOT_FOUND, "webhook not found"),
        Err(e) => return domain_or_internal(e),
    };
    let workflow = match aflyx_orchestration::workflows::get_workflow(&app.db, &workflow_id) {
        Ok(Some(workflow)) => workflow,
        Ok(None) => return error(StatusCode::NOT_FOUND, "workflow not found"),
        Err(e) => return domain_or_internal(e),
    };
    if !workflow.approved || !workflow.enabled {
        return error(StatusCode::CONFLICT, "workflow is not approved/enabled");
    }
    let directory = if workflow.directory.trim().is_empty() {
        app.meta.cwd.clone()
    } else {
        workflow.directory.clone()
    };
    match execute_triggered(&app, &workflow_id, &directory, None).await {
        Ok(data) => ok(data),
        Err((status, message)) => error(status, &message),
    }
}

async fn emit_workflow_event(State(app): State<Arc<App>>, Json(body): Json<Value>) -> Response {
    let Some(topic) = body.get("topic").and_then(Value::as_str) else {
        return bad("topic is required");
    };
    let event_id = match optional_str(&body, "event_id") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let payload = body.get("payload").cloned().unwrap_or_else(|| json!({}));
    let claimed = match aflyx_orchestration::runs::claim_event_workflows(
        &app.db,
        topic,
        event_id,
        &payload,
        Utc::now().timestamp_millis(),
    ) {
        Ok(rows) => rows,
        Err(e) => return domain_or_internal(e),
    };
    let mut runs = Vec::new();
    for workflow in claimed {
        let directory = if workflow.directory.trim().is_empty() {
            app.meta.cwd.clone()
        } else {
            workflow.directory.clone()
        };
        match execute_triggered(&app, &workflow.id, &directory, None).await {
            Ok(data) => runs.push(data),
            Err((_, message)) => runs.push(json!({
                "workflowId": workflow.id,
                "success": false,
                "error": message,
            })),
        }
    }
    ok(json!({ "topic": topic, "matched": runs.len(), "runs": runs }))
}
async fn search_memory_hybrid(State(app): State<Arc<App>>, Json(body): Json<Value>) -> Response {
    let Some(query) = body.get("query").and_then(Value::as_str) else {
        return bad("query is required");
    };
    let scope = match optional_str(&body, "scope") {
        Ok(value) => value.map(str::to_string),
        Err(response) => return response,
    };
    let scope_id = match optional_str(&body, "scope_id") {
        Ok(value) => value.map(str::to_string),
        Err(response) => return response,
    };
    let inject_location = match optional_str(&body, "location_key") {
        Ok(Some(value)) if !value.trim().is_empty() => value.to_string(),
        Ok(_) => scope_id.clone().unwrap_or_default(),
        Err(response) => return response,
    };
    let limit = body
        .get("limit")
        .and_then(Value::as_u64)
        .unwrap_or(10)
        .clamp(1, 100) as u32;
    let semantic = body
        .get("semantic_weight")
        .or_else(|| body.get("semanticWeight"))
        .and_then(Value::as_f64)
        .unwrap_or(0.65) as f32;
    let lexical = body
        .get("lexical_weight")
        .or_else(|| body.get("lexicalWeight"))
        .and_then(Value::as_f64)
        .unwrap_or(0.35) as f32;
    match app
        .backend
        .search_memory_hybrid(query.to_string(), scope, scope_id, limit, semantic, lexical)
        .await
    {
        Ok(mut data) => {
            // Marca qué resultados entrarían en el bloque acotado que se inyecta en prompts
            // para esta ubicación (mismos scopes y límite que la inyección real).
            let injected_ids: Vec<String> =
                aflyx_orchestration::memory::injection_hits(&app.db, query, &inject_location, 3)
                    .map(|hits| hits.into_iter().map(|hit| hit.memory.id).collect())
                    .unwrap_or_default();
            if let Some(hits) = data.get_mut("hits").and_then(Value::as_array_mut) {
                for hit in hits {
                    let id = hit.get("id").and_then(Value::as_str).unwrap_or("");
                    let injected = injected_ids.iter().any(|known| known == id);
                    if let Some(object) = hit.as_object_mut() {
                        object.insert("injected".to_string(), json!(injected));
                    }
                }
            }
            if let Some(object) = data.as_object_mut() {
                object.insert("injectedIds".to_string(), json!(injected_ids));
            }
            ok(data)
        }
        Err(message) => internal(message),
    }
}
async fn get_workflow_run(State(app): State<Arc<App>>, Path(id): Path<String>) -> Response {
    match aflyx_orchestration::workflows::get_run(&app.db, &id) {
        Ok(Some(run)) => ok(json!(run)),
        Ok(None) => error(StatusCode::NOT_FOUND, "workflow run not found"),
        Err(e) => domain_or_internal(e),
    }
}

async fn cancel_workflow_run(State(app): State<Arc<App>>, Path(id): Path<String>) -> Response {
    match aflyx_orchestration::workflows::get_run(&app.db, &id) {
        Ok(None) => return error(StatusCode::NOT_FOUND, "workflow run not found"),
        Err(e) => return domain_or_internal(e),
        Ok(Some(_)) => {}
    }
    let cancelled = app.backend.cancel_workflow_run(&id);
    ok(json!({ "id": id, "cancelled": cancelled }))
}

async fn retry_workflow_run(
    State(app): State<Arc<App>>,
    Path(id): Path<String>,
    body: Bytes,
) -> Response {
    let body = match parse_body(&body) {
        Ok(body) => body,
        Err(response) => return response,
    };
    let db = &app.db;
    let run = match aflyx_orchestration::workflows::get_run(db, &id) {
        Ok(Some(run)) => run,
        Ok(None) => return error(StatusCode::NOT_FOUND, "workflow run not found"),
        Err(e) => return domain_or_internal(e),
    };
    let workflow = match aflyx_orchestration::workflows::get_workflow(db, &run.workflow_id) {
        Ok(Some(workflow)) => workflow,
        Ok(None) => return error(StatusCode::NOT_FOUND, "workflow not found"),
        Err(e) => return domain_or_internal(e),
    };
    if !workflow.approved {
        return error(StatusCode::CONFLICT, "workflow requires approval");
    }
    if !workflow.enabled {
        return error(StatusCode::CONFLICT, "workflow is disabled");
    }
    let requested = match optional_str(&body, "directory") {
        Ok(Some(value)) => value.trim().to_string(),
        Ok(None) => String::new(),
        Err(response) => return response,
    };
    let directory = if !requested.is_empty() {
        requested
    } else if !workflow.directory.trim().is_empty() {
        workflow.directory.clone()
    } else {
        app.meta.cwd.clone()
    };
    if !FsPath::new(&directory).is_dir() {
        return bad("directory does not exist");
    }
    let session_id = match optional_str(&body, "session_id") {
        Ok(value) => value
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string),
        Err(response) => return response,
    };
    let run_id = match aflyx_orchestration::workflows::start_run(db, &workflow.id) {
        Ok(run_id) => run_id,
        Err(e) => return domain_or_internal(e),
    };
    execute_created_run(app, workflow.id, run_id, session_id, directory).await
}

async fn request_approval_change(
    State(app): State<Arc<App>>,
    Path(id): Path<String>,
    Json(body): Json<Value>,
) -> Response {
    let reason = body
        .get("reason")
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or("");
    if reason.is_empty() || reason.len() > 1000 {
        return bad("reason is required (1..=1000 bytes)");
    }
    let decided_by = body
        .get("decided_by")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let db = &app.db;
    match aflyx_orchestration::runs::request_approval_change(db, &id, Some(reason), decided_by) {
        Ok(aflyx_orchestration::runs::ApprovalDecision::NotFound) => {
            error(StatusCode::NOT_FOUND, "approval not found")
        }
        Ok(aflyx_orchestration::runs::ApprovalDecision::AlreadyDecided(approval)) => {
            error(StatusCode::CONFLICT, "approval is already decided")
        }
        Ok(aflyx_orchestration::runs::ApprovalDecision::Decided(approval)) => {
            let _ = aflyx_orchestration::runs::clear_checkpoint(db, &approval.run_id);
            let message = format!("approval changes requested: {reason}");
            if let Err(e) = aflyx_orchestration::workflows::finish_run(
                db,
                &approval.run_id,
                false,
                None,
                Some(&message),
            ) {
                tracing::error!(run = %approval.run_id, %e, "failed to finish changes-requested run");
            }
            app.backend.publish_event(
                "workflow.approval.decided",
                json!({
                    "id": approval.id,
                    "approvalId": approval.id,
                    "workflowId": approval.workflow_id,
                    "runId": approval.run_id,
                    "decision": "changes_requested",
                    "reason": reason,
                    "decidedBy": approval.decided_by,
                }),
            );
            app.backend.publish_event(
                "workflow.run.failed",
                json!({
                    "id": approval.run_id,
                    "workflowId": approval.workflow_id,
                    "error": message,
                }),
            );
            ok(json!({
                "approval": approval,
                "status": "changes_requested",
            }))
        }
        Err(e) => domain_or_internal(e),
    }
}

async fn approval_context(State(app): State<Arc<App>>, Path(id): Path<String>) -> Response {
    let db = &app.db;
    let approval = match aflyx_orchestration::runs::get_approval(db, &id) {
        Ok(Some(approval)) => approval,
        Ok(None) => return error(StatusCode::NOT_FOUND, "approval not found"),
        Err(e) => return domain_or_internal(e),
    };
    let workflow = aflyx_orchestration::workflows::get_workflow(db, &approval.workflow_id)
        .ok()
        .flatten();
    let run = aflyx_orchestration::workflows::get_run(db, &approval.run_id)
        .ok()
        .flatten();
    let node_runs =
        aflyx_orchestration::runs::list_node_runs(db, &approval.run_id).unwrap_or_default();
    let revision_diff = if approval.revision > 1 {
        aflyx_orchestration::runs::version_diff(
            db,
            &approval.workflow_id,
            approval.revision - 1,
            approval.revision,
        )
        .ok()
        .flatten()
    } else {
        None
    };
    ok(json!({
        "approval": approval,
        "workflow": workflow,
        "run": run,
        "nodeRuns": node_runs,
        "revisionDiff": revision_diff,
    }))
}

async fn update_memory(
    State(app): State<Arc<App>>,
    Path(id): Path<String>,
    Json(body): Json<Value>,
) -> Response {
    let content = match optional_str(&body, "content") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let kind = match optional_str(&body, "kind") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let confidence = match optional_f64(&body, "confidence") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let set_expires = body.get("expires_at").is_some();
    let expires_at = match optional_i64(&body, "expires_at") {
        Ok(value) => value,
        Err(response) => return response,
    };
    match aflyx_orchestration::memory::update_memory(
        &app.db,
        &id,
        content.as_deref(),
        kind.as_deref(),
        confidence,
        set_expires,
        expires_at,
    ) {
        Ok(Some(memory)) => {
            app.backend.publish_event("memory.updated", json!({
                "id": memory.id, "scope": memory.scope, "scopeId": memory.scope_id,
                "kind": memory.kind,
            }));
            ok(json!(memory))
        },
        Ok(None) => error(StatusCode::NOT_FOUND, "memory not found"),
        Err(e) => domain_or_internal(e),
    }
}

async fn memory_inject_preview(State(app): State<Arc<App>>, Json(body): Json<Value>) -> Response {
    let Some(query) = body
        .get("query")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|q| !q.is_empty())
    else {
        return bad("query is required");
    };
    let location = body
        .get("location_key")
        .or_else(|| body.get("locationKey"))
        .or_else(|| body.get("scope_id"))
        .and_then(Value::as_str)
        .unwrap_or("");
    let limit = body
        .get("limit")
        .and_then(Value::as_u64)
        .unwrap_or(3)
        .clamp(1, 8) as usize;
    match aflyx_orchestration::memory::injection_block(&app.db, query, location, limit) {
        Ok((block, hits)) => {
            let ids: Vec<String> = hits.iter().map(|hit| hit.memory.id.clone()).collect();
            let items: Vec<Value> = hits
                .iter()
                .map(|hit| {
                    json!({
                        "id": hit.memory.id,
                        "content": hit.memory.content,
                        "scope": hit.memory.scope,
                        "scopeId": hit.memory.scope_id,
                        "kind": hit.memory.kind,
                        "confidence": hit.memory.confidence,
                        "score": hit.score,
                        "injected": true,
                    })
                })
                .collect();
            ok(json!({
                "locationKey": location,
                "block": block,
                "hits": items,
                "injectedIds": ids,
            }))
        }
        Err(e) => domain_or_internal(e),
    }
}

async fn memory_reindex(State(app): State<Arc<App>>) -> Response {
    match aflyx_orchestration::memory::reindex_memories(&app.db) {
        Ok(stats) => ok(json!({
            "checked": stats.checked,
            "reindexed": stats.reindexed,
            "prunedHashes": stats.pruned_hashes,
        })),
        Err(e) => domain_or_internal(e),
    }
}

async fn task_board(
    State(app): State<Arc<App>>,
    Query(query): Query<HashMap<String, String>>,
) -> Response {
    let Some(project_id) = query.get("project_id") else {
        return bad("project_id is required");
    };
    let rows = match aflyx_orchestration::tasks::list_tasks(
        &app.db,
        project_id,
        query.get("state").map(String::as_str),
    ) {
        Ok(rows) => rows,
        Err(e) => return domain_or_internal(e),
    };
    let mut tasks = Vec::with_capacity(rows.len());
    for task in rows {
        let deps = aflyx_orchestration::tasks::dependencies(&app.db, &task.id).unwrap_or_default();
        let mut value = match serde_json::to_value(&task) {
            Ok(value) => value,
            Err(e) => return internal(e),
        };
        if let Some(object) = value.as_object_mut() {
            object.insert("dependencies".to_string(), json!(deps));
        }
        tasks.push(value);
    }
    ok(json!({
        "projectId": project_id,
        "tasks": tasks,
    }))
}

async fn retry_task(State(app): State<Arc<App>>, Path(id): Path<String>) -> Response {
    match aflyx_orchestration::tasks::retry_task(&app.db, &id) {
        Ok(true) => {
            app.backend.publish_event("task.retry_scheduled", json!({ "id": id }));
            ok(json!({ "id": id, "retried": true }))
        },
        Ok(false) => error(
            StatusCode::CONFLICT,
            "task not found or not retryable (state must be failed or cancelled)",
        ),
        Err(e) => domain_or_internal(e),
    }
}
