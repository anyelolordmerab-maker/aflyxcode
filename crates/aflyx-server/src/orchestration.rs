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
use axum::routing::{MethodRouter, get, patch, post};
use chrono::Utc;
use serde_json::{Value, json};

use crate::app::App;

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
        ("/api/workflow/validate", post(validate_workflow)),
        ("/api/workflow/export", get(export_workflows)),
        ("/api/workflow/import", post(import_workflows)),
        (
            "/api/workflow/{id}",
            get(get_workflow)
                .patch(update_workflow)
                .delete(delete_workflow),
        ),
        ("/api/workflow/{id}/runs", get(list_workflow_runs)),
        ("/api/workflow/{id}/run", post(start_workflow_run)),
        ("/api/workflow-runs/{id}", patch(finish_workflow_run)),
        ("/api/task", get(list_tasks).post(create_task)),
        ("/api/task/claim", post(claim_task)),
        ("/api/task/{id}", get(get_task)),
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
        ("/api/memory/{id}", get(get_memory).delete(forget_memory)),
        ("/api/memory/{id}/supersede", patch(supersede_memory)),
        ("/api/cron/next", get(cron_next)),
    ]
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
        Ok(w) => ok(json!(w)),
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
    if body.get("spec").is_none() && body.get("approved").is_none() && body.get("enabled").is_none()
    {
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
        Ok(Some(w)) => ok(json!(w)),
        Ok(None) => error(StatusCode::NOT_FOUND, "workflow not found"),
        Err(e) => domain_or_internal(e),
    }
}

async fn delete_workflow(State(app): State<Arc<App>>, Path(id): Path<String>) -> Response {
    match aflyx_orchestration::workflows::delete_workflow(&app.db, &id) {
        Ok(true) => ok(json!({ "deleted": true })),
        Ok(false) => error(StatusCode::NOT_FOUND, "workflow not found"),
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
    let executed = app
        .backend
        .execute_workflow(id.clone(), run_id.clone(), session_id, directory)
        .await;
    match executed {
        Ok(result) => {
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
        Ok(true) => ok(json!({ "updated": true })),
        Ok(false) => error(StatusCode::CONFLICT, "workflow run is already finished"),
        Err(e) => domain_or_internal(e),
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
        Ok(task) => ok(json!(task)),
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
        Ok(task) => ok(json!(task)),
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
        Ok(true) => ok(json!({ "updated": true })),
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
        Ok(true) => ok(json!({ "updated": true })),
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
        Ok(mem) => ok(json!(mem)),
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
        Ok(true) => ok(json!({ "forgotten": true })),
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
        Ok(true) => ok(json!({ "superseded": true })),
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
