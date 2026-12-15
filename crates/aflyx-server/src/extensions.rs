//! Operaciones propias de AflyxCode montadas dentro del router del servidor vendor.
//!
//! Comparten `App`, autenticación, CORS, permisos y la única base SQLite del backend.
//! No hay un segundo servidor ni un espacio `/v1` paralelo.

use std::collections::HashMap;
use std::sync::Arc;

use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{MethodRouter, get, patch, post};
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

fn features(app: &App) -> Result<&aflyx_features::Features, Response> {
    app.features.get().map(|f| f.as_ref()).ok_or_else(|| {
        error(
            StatusCode::SERVICE_UNAVAILABLE,
            "features backend unavailable",
        )
    })
}

fn internal(e: impl std::fmt::Display) -> Response {
    tracing::error!(error = %e, "aflyx extension operation failed");
    error(StatusCode::INTERNAL_SERVER_ERROR, "internal error")
}

fn parse_bool(value: Option<&String>) -> bool {
    matches!(value.map(String::as_str), Some("1" | "true" | "yes"))
}

fn parse_limit(query: &HashMap<String, String>, default: u32) -> u32 {
    query
        .get("limit")
        .and_then(|v| v.parse::<u32>().ok())
        .unwrap_or(default)
}

/// Rutas de extensión propias que `router::api_router` fusiona con las operaciones vendor.
pub(crate) fn routes() -> Vec<(&'static str, MethodRouter<Arc<App>>)> {
    vec![
        (
            "/api/experimental/aflyx/workflow",
            get(list_workflows).post(create_workflow),
        ),
        (
            "/api/experimental/aflyx/workflow/{id}",
            get(get_workflow)
                .patch(update_workflow)
                .delete(delete_workflow),
        ),
        (
            "/api/experimental/aflyx/workflow/{id}/runs",
            get(list_workflow_runs),
        ),
        (
            "/api/experimental/aflyx/workflow/{id}/run",
            post(start_workflow_run),
        ),
        (
            "/api/experimental/aflyx/workflow/{id}/execute",
            post(execute_workflow),
        ),
        (
            "/api/experimental/aflyx/workflow-runs/{id}",
            patch(finish_workflow_run),
        ),
        (
            "/api/experimental/aflyx/task",
            get(list_tasks).post(create_task),
        ),
        ("/api/experimental/aflyx/task/{id}", get(get_task)),
        ("/api/experimental/aflyx/task/claim", post(claim_task)),
        (
            "/api/experimental/aflyx/task/{id}/complete",
            post(complete_task),
        ),
        ("/api/experimental/aflyx/task/{id}/fail", post(fail_task)),
        (
            "/api/experimental/aflyx/task/{id}/dependencies",
            get(list_dependencies)
                .post(add_dependency)
                .delete(remove_dependency),
        ),
        (
            "/api/experimental/aflyx/memory",
            get(list_or_search_memory).post(remember_memory),
        ),
        (
            "/api/experimental/aflyx/memory/{id}",
            get(get_memory).delete(forget_memory),
        ),
        (
            "/api/experimental/aflyx/memory/{id}/supersede",
            patch(supersede_memory),
        ),
    ]
}

async fn list_workflows(State(app): State<Arc<App>>) -> Response {
    let features = match features(&app) {
        Ok(f) => f,
        Err(r) => return r,
    };
    match aflyx_features::workflows::list_workflows(features.db()) {
        Ok(rows) => ok(json!(rows)),
        Err(e) => internal(e),
    }
}

async fn create_workflow(State(app): State<Arc<App>>, Json(body): Json<Value>) -> Response {
    let features = match features(&app) {
        Ok(f) => f,
        Err(r) => return r,
    };
    let Some(spec) = body.get("spec").and_then(Value::as_str) else {
        return error(StatusCode::BAD_REQUEST, "spec is required");
    };
    let enabled = body
        .get("enabled")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    match aflyx_features::workflows::create_workflow(features.db(), spec, enabled) {
        Ok(w) => ok(json!(w)),
        Err(e) => internal(e),
    }
}

async fn get_workflow(State(app): State<Arc<App>>, Path(id): Path<String>) -> Response {
    let features = match features(&app) {
        Ok(f) => f,
        Err(r) => return r,
    };
    match aflyx_features::workflows::get_workflow(features.db(), &id) {
        Ok(Some(w)) => ok(json!(w)),
        Ok(None) => error(StatusCode::NOT_FOUND, "workflow not found"),
        Err(e) => internal(e),
    }
}

async fn update_workflow(
    State(app): State<Arc<App>>,
    Path(id): Path<String>,
    Json(body): Json<Value>,
) -> Response {
    let features = match features(&app) {
        Ok(f) => f,
        Err(r) => return r,
    };
    let db = features.db();
    if let Some(spec) = body.get("spec").and_then(Value::as_str) {
        match aflyx_features::workflows::update_workflow_spec(db, &id, spec) {
            Ok(true) => {}
            Ok(false) => return error(StatusCode::NOT_FOUND, "workflow not found"),
            Err(e) => return internal(e),
        }
    }
    if let Some(approved) = body.get("approved").and_then(Value::as_bool) {
        match aflyx_features::workflows::approve_workflow(db, &id, approved) {
            Ok(true) => {}
            Ok(false) => return error(StatusCode::NOT_FOUND, "workflow not found"),
            Err(e) => return internal(e),
        }
    }
    if let Some(enabled) = body.get("enabled").and_then(Value::as_bool) {
        match aflyx_features::workflows::set_workflow_enabled(db, &id, enabled) {
            Ok(true) => {}
            Ok(false) => return error(StatusCode::NOT_FOUND, "workflow not found"),
            Err(e) => return internal(e),
        }
    }
    match aflyx_features::workflows::get_workflow(db, &id) {
        Ok(Some(w)) => ok(json!(w)),
        Ok(None) => error(StatusCode::NOT_FOUND, "workflow not found"),
        Err(e) => internal(e),
    }
}

async fn delete_workflow(State(app): State<Arc<App>>, Path(id): Path<String>) -> Response {
    let features = match features(&app) {
        Ok(f) => f,
        Err(r) => return r,
    };
    match aflyx_features::workflows::delete_workflow(features.db(), &id) {
        Ok(true) => ok(json!({ "deleted": true })),
        Ok(false) => error(StatusCode::NOT_FOUND, "workflow not found"),
        Err(e) => internal(e),
    }
}

async fn list_workflow_runs(
    State(app): State<Arc<App>>,
    Path(id): Path<String>,
    Query(query): Query<HashMap<String, String>>,
) -> Response {
    let features = match features(&app) {
        Ok(f) => f,
        Err(r) => return r,
    };
    match aflyx_features::workflows::list_runs(features.db(), &id, parse_limit(&query, 50)) {
        Ok(rows) => ok(json!(rows)),
        Err(e) => internal(e),
    }
}

async fn start_workflow_run(State(app): State<Arc<App>>, Path(id): Path<String>) -> Response {
    let features = match features(&app) {
        Ok(f) => f,
        Err(r) => return r,
    };
    let db = features.db();
    match aflyx_features::workflows::get_workflow(db, &id) {
        Ok(None) => return error(StatusCode::NOT_FOUND, "workflow not found"),
        Err(e) => return internal(e),
        Ok(Some(w)) if !w.approved => {
            return error(StatusCode::CONFLICT, "workflow requires approval");
        }
        Ok(Some(_)) => {}
    }
    match aflyx_features::workflows::start_run(db, &id) {
        Ok(run) => ok(json!({ "id": run })),
        Err(e) => internal(e),
    }
}

async fn execute_workflow(State(app): State<Arc<App>>, Path(id): Path<String>) -> Response {
    let features = match features(&app) {
        Ok(f) => f,
        Err(r) => return r,
    };
    match aflyx_features::workflows::get_workflow(features.db(), &id) {
        Ok(None) => return error(StatusCode::NOT_FOUND, "workflow not found"),
        Ok(Some(w)) if !w.approved => {
            return error(StatusCode::CONFLICT, "workflow requires approval");
        }
        Ok(Some(_)) => {}
        Err(e) => return internal(e),
    }
    // Política fail-closed: sin ejecutables ni comandos Termux permitidos por
    // ahora; solo acciones de archivo/delay dentro del workspace del servidor.
    let policy = aflyx_features::workflow_engine::RuntimePolicy {
        workspace_root: std::path::PathBuf::from(&app.meta.cwd),
        allowed_executables: Vec::new(),
        allowed_termux_commands: Vec::new(),
        max_runtime_seconds: 300,
        max_actions: 32,
    };
    match aflyx_features::workflows::execute_stored(features.db(), &id, &policy).await {
        Ok(result) => ok(json!(result)),
        Err(e) => error(StatusCode::BAD_REQUEST, &e.to_string()),
    }
}

async fn finish_workflow_run(
    State(app): State<Arc<App>>,
    Path(id): Path<String>,
    Json(body): Json<Value>,
) -> Response {
    let features = match features(&app) {
        Ok(f) => f,
        Err(r) => return r,
    };
    let success = body
        .get("success")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let result = body.get("result").cloned();
    let error_text = body.get("error").and_then(Value::as_str);
    match aflyx_features::workflows::finish_run(features.db(), &id, success, result, error_text) {
        Ok(true) => ok(json!({ "updated": true })),
        Ok(false) => error(StatusCode::NOT_FOUND, "workflow run not found"),
        Err(e) => internal(e),
    }
}

async fn list_tasks(
    State(app): State<Arc<App>>,
    Query(query): Query<HashMap<String, String>>,
) -> Response {
    let features = match features(&app) {
        Ok(f) => f,
        Err(r) => return r,
    };
    let Some(project_id) = query.get("project_id") else {
        return error(StatusCode::BAD_REQUEST, "project_id is required");
    };
    match aflyx_features::tasks::list_tasks(
        features.db(),
        project_id,
        query.get("state").map(String::as_str),
    ) {
        Ok(rows) => ok(json!(rows)),
        Err(e) => internal(e),
    }
}

async fn create_task(State(app): State<Arc<App>>, Json(body): Json<Value>) -> Response {
    let features = match features(&app) {
        Ok(f) => f,
        Err(r) => return r,
    };
    let Some(project_id) = body.get("project_id").and_then(Value::as_str) else {
        return error(StatusCode::BAD_REQUEST, "project_id is required");
    };
    let Some(title) = body.get("title").and_then(Value::as_str) else {
        return error(StatusCode::BAD_REQUEST, "title is required");
    };
    let description = body
        .get("description")
        .and_then(Value::as_str)
        .unwrap_or("");
    let priority = body.get("priority").and_then(Value::as_i64).unwrap_or(0);
    let max_attempts = body
        .get("max_attempts")
        .and_then(Value::as_i64)
        .unwrap_or(3);
    match aflyx_features::tasks::create_task(
        features.db(),
        project_id,
        title,
        description,
        priority,
        max_attempts,
    ) {
        Ok(task) => ok(json!(task)),
        Err(e) => internal(e),
    }
}

async fn get_task(State(app): State<Arc<App>>, Path(id): Path<String>) -> Response {
    let features = match features(&app) {
        Ok(f) => f,
        Err(r) => return r,
    };
    match aflyx_features::tasks::get_task(features.db(), &id) {
        Ok(Some(task)) => ok(json!(task)),
        Ok(None) => error(StatusCode::NOT_FOUND, "task not found"),
        Err(e) => internal(e),
    }
}

async fn claim_task(State(app): State<Arc<App>>, Json(body): Json<Value>) -> Response {
    let features = match features(&app) {
        Ok(f) => f,
        Err(r) => return r,
    };
    let Some(worker_id) = body.get("worker_id").and_then(Value::as_str) else {
        return error(StatusCode::BAD_REQUEST, "worker_id is required");
    };
    let lease_ms = body
        .get("lease_ms")
        .and_then(Value::as_i64)
        .unwrap_or(60_000);
    match aflyx_features::tasks::claim_next_task(features.db(), worker_id, lease_ms) {
        Ok(task) => ok(json!(task)),
        Err(e) => internal(e),
    }
}

async fn complete_task(
    State(app): State<Arc<App>>,
    Path(id): Path<String>,
    Json(body): Json<Value>,
) -> Response {
    let features = match features(&app) {
        Ok(f) => f,
        Err(r) => return r,
    };
    let output = body.get("output").and_then(Value::as_str);
    match aflyx_features::tasks::complete_task(features.db(), &id, output) {
        Ok(true) => ok(json!({ "updated": true })),
        Ok(false) => error(StatusCode::NOT_FOUND, "task not found"),
        Err(e) => internal(e),
    }
}

async fn fail_task(
    State(app): State<Arc<App>>,
    Path(id): Path<String>,
    Json(body): Json<Value>,
) -> Response {
    let features = match features(&app) {
        Ok(f) => f,
        Err(r) => return r,
    };
    let Some(message) = body.get("error").and_then(Value::as_str) else {
        return error(StatusCode::BAD_REQUEST, "error is required");
    };
    let retry_at = body.get("retry_at").and_then(Value::as_i64);
    match aflyx_features::tasks::fail_task(features.db(), &id, message, retry_at) {
        Ok(true) => ok(json!({ "updated": true })),
        Ok(false) => error(StatusCode::NOT_FOUND, "task not found"),
        Err(e) => internal(e),
    }
}

async fn list_dependencies(State(app): State<Arc<App>>, Path(id): Path<String>) -> Response {
    let features = match features(&app) {
        Ok(f) => f,
        Err(r) => return r,
    };
    match aflyx_features::tasks::dependencies(features.db(), &id) {
        Ok(rows) => ok(json!(rows)),
        Err(e) => internal(e),
    }
}

async fn add_dependency(
    State(app): State<Arc<App>>,
    Path(id): Path<String>,
    Json(body): Json<Value>,
) -> Response {
    let features = match features(&app) {
        Ok(f) => f,
        Err(r) => return r,
    };
    let Some(depends_on) = body.get("depends_on").and_then(Value::as_str) else {
        return error(StatusCode::BAD_REQUEST, "depends_on is required");
    };
    match aflyx_features::tasks::add_dependency(features.db(), &id, depends_on) {
        Ok(changed) => ok(json!({ "changed": changed })),
        Err(e) => internal(e),
    }
}

async fn remove_dependency(
    State(app): State<Arc<App>>,
    Path(id): Path<String>,
    Query(query): Query<HashMap<String, String>>,
) -> Response {
    let features = match features(&app) {
        Ok(f) => f,
        Err(r) => return r,
    };
    let Some(depends_on) = query.get("depends_on") else {
        return error(StatusCode::BAD_REQUEST, "depends_on is required");
    };
    match aflyx_features::tasks::remove_dependency(features.db(), &id, depends_on) {
        Ok(changed) => ok(json!({ "changed": changed })),
        Err(e) => internal(e),
    }
}

async fn remember_memory(State(app): State<Arc<App>>, Json(body): Json<Value>) -> Response {
    let features = match features(&app) {
        Ok(f) => f,
        Err(r) => return r,
    };
    let Some(scope) = body.get("scope").and_then(Value::as_str) else {
        return error(StatusCode::BAD_REQUEST, "scope is required");
    };
    let Some(scope_id) = body.get("scope_id").and_then(Value::as_str) else {
        return error(StatusCode::BAD_REQUEST, "scope_id is required");
    };
    let Some(content) = body.get("content").and_then(Value::as_str) else {
        return error(StatusCode::BAD_REQUEST, "content is required");
    };
    let kind = body.get("kind").and_then(Value::as_str).unwrap_or("fact");
    let source = body.get("source").and_then(Value::as_str).unwrap_or("user");
    let confidence = body
        .get("confidence")
        .and_then(Value::as_f64)
        .unwrap_or(1.0);
    let expires_at = body.get("expires_at").and_then(Value::as_i64);
    match aflyx_features::memory::remember(
        features.db(),
        scope,
        scope_id,
        kind,
        content,
        source,
        confidence,
        expires_at,
    ) {
        Ok(mem) => ok(json!(mem)),
        Err(e) => internal(e),
    }
}

async fn list_or_search_memory(
    State(app): State<Arc<App>>,
    Query(query): Query<HashMap<String, String>>,
) -> Response {
    let features = match features(&app) {
        Ok(f) => f,
        Err(r) => return r,
    };
    let limit = parse_limit(&query, 50);
    if let Some(search) = query.get("search").filter(|q| !q.is_empty()) {
        return match aflyx_features::memory::search_memories(
            features.db(),
            search,
            query.get("scope").map(String::as_str),
            query.get("scope_id").map(String::as_str),
            limit,
        ) {
            Ok(rows) => ok(json!(rows)),
            Err(e) => internal(e),
        };
    }
    let (Some(scope), Some(scope_id)) = (query.get("scope"), query.get("scope_id")) else {
        return error(StatusCode::BAD_REQUEST, "scope and scope_id are required");
    };
    match aflyx_features::memory::list_memories(
        features.db(),
        scope,
        scope_id,
        parse_bool(query.get("include_forgotten")),
        limit,
    ) {
        Ok(rows) => ok(json!(rows)),
        Err(e) => internal(e),
    }
}

async fn get_memory(State(app): State<Arc<App>>, Path(id): Path<String>) -> Response {
    let features = match features(&app) {
        Ok(f) => f,
        Err(r) => return r,
    };
    match aflyx_features::memory::get_memory(features.db(), &id) {
        Ok(Some(mem)) => ok(json!(mem)),
        Ok(None) => error(StatusCode::NOT_FOUND, "memory not found"),
        Err(e) => internal(e),
    }
}

async fn forget_memory(State(app): State<Arc<App>>, Path(id): Path<String>) -> Response {
    let features = match features(&app) {
        Ok(f) => f,
        Err(r) => return r,
    };
    match aflyx_features::memory::forget_memory(features.db(), &id) {
        Ok(true) => ok(json!({ "forgotten": true })),
        Ok(false) => error(StatusCode::NOT_FOUND, "memory not found"),
        Err(e) => internal(e),
    }
}

async fn supersede_memory(
    State(app): State<Arc<App>>,
    Path(id): Path<String>,
    Json(body): Json<Value>,
) -> Response {
    let features = match features(&app) {
        Ok(f) => f,
        Err(r) => return r,
    };
    let Some(new_id) = body.get("new_id").and_then(Value::as_str) else {
        return error(StatusCode::BAD_REQUEST, "new_id is required");
    };
    match aflyx_features::memory::supersede_memory(features.db(), &id, new_id) {
        Ok(true) => ok(json!({ "superseded": true })),
        Ok(false) => error(StatusCode::NOT_FOUND, "memory not found"),
        Err(e) => internal(e),
    }
}
