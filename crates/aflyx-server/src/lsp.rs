//! Native LSP status/query routes backed by `aflyx-lsp` (pure-Rust JSON-RPC client).

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use aflyx_lsp::LspQuery;
use axum::Json;
use axum::body::Bytes;
use axum::extract::{Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{MethodRouter, get};
use serde_json::{Value, json};

use crate::app::App;

fn ok(data: Value) -> Response {
    (StatusCode::OK, Json(json!({ "data": data }))).into_response()
}

fn error_response(status: StatusCode, message: &str) -> Response {
    (
        status,
        Json(json!({ "error": { "code": status.as_u16(), "message": message } })),
    )
        .into_response()
}

pub(crate) fn routes() -> Vec<(&'static str, MethodRouter<Arc<App>>)> {
    vec![
        ("/api/lsp", get(status)),
        ("/api/lsp/query", axum::routing::post(query)),
    ]
}

fn query_directory(app: &App, query: &HashMap<String, String>) -> String {
    query
        .get("directory")
        .cloned()
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| app.meta.cwd.clone())
}

async fn status(
    State(app): State<Arc<App>>,
    Query(query): Query<HashMap<String, String>>,
) -> Response {
    let directory = query_directory(&app, &query);
    if directory.contains('\0') {
        return error_response(
            StatusCode::BAD_REQUEST,
            "directory contains an invalid character",
        );
    }
    let manager = app.lsp.clone();
    let path = PathBuf::from(directory);
    match tokio::task::spawn_blocking(move || manager.status(&path)).await {
        Ok(Ok(value)) => ok(value),
        Ok(Err(error)) => error_response(StatusCode::BAD_REQUEST, &error.to_string()),
        Err(error) => error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            &format!("LSP status task failed: {error}"),
        ),
    }
}

async fn query(State(app): State<Arc<App>>, body: Bytes) -> Response {
    let value: Value = if body.is_empty() {
        json!({})
    } else {
        match serde_json::from_slice(&body) {
            Ok(value) => value,
            Err(_) => return error_response(StatusCode::BAD_REQUEST, "invalid JSON body"),
        }
    };
    let Some(object) = value.as_object() else {
        return error_response(StatusCode::BAD_REQUEST, "JSON body must be an object");
    };
    let string_field = |key: &str| -> Result<Option<String>, Response> {
        match object.get(key) {
            None | Some(Value::Null) => Ok(None),
            Some(Value::String(value)) => Ok(Some(value.clone())),
            Some(_) => Err(error_response(
                StatusCode::BAD_REQUEST,
                &format!("{key} must be a string"),
            )),
        }
    };
    let position_field = |key: &str| -> Result<Option<u32>, Response> {
        match object.get(key) {
            None | Some(Value::Null) => Ok(None),
            Some(Value::Number(number)) => match number.as_u64() {
                Some(value) if value >= 1 && value <= u32::MAX as u64 => Ok(Some(value as u32)),
                _ => Err(error_response(
                    StatusCode::BAD_REQUEST,
                    &format!("{key} must be an integer >= 1"),
                )),
            },
            Some(_) => Err(error_response(
                StatusCode::BAD_REQUEST,
                &format!("{key} must be an integer >= 1"),
            )),
        }
    };
    let directory = match string_field("directory") {
        Ok(Some(value)) if !value.trim().is_empty() => value,
        Ok(_) => app.meta.cwd.clone(),
        Err(response) => return response,
    };
    if directory.contains('\0') {
        return error_response(
            StatusCode::BAD_REQUEST,
            "directory contains an invalid character",
        );
    }
    let operation = match string_field("operation") {
        Ok(Some(value)) if !value.trim().is_empty() => value,
        Ok(_) => return error_response(StatusCode::BAD_REQUEST, "operation is required"),
        Err(response) => return response,
    };
    let path = match string_field("path") {
        Ok(Some(value)) if !value.trim().is_empty() => value,
        Ok(_) => return error_response(StatusCode::BAD_REQUEST, "path is required"),
        Err(response) => return response,
    };
    let line = match position_field("line") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let character = match position_field("character") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let server = match string_field("server") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let extra_query = match string_field("query") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let request = LspQuery {
        operation,
        path,
        line,
        character,
        server,
        query: extra_query,
    };
    let manager = app.lsp.clone();
    let workspace = PathBuf::from(directory);
    match tokio::task::spawn_blocking(move || manager.query(&workspace, &request)).await {
        Ok(Ok(value)) => ok(value),
        Ok(Err(error)) => error_response(StatusCode::BAD_REQUEST, &error.to_string()),
        Err(error) => error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            &format!("LSP query task failed: {error}"),
        ),
    }
}
