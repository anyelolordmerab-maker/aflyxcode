//! Native context plan endpoint backed by `.aflyx/context.md` and workspace sources.

use std::collections::HashMap;
use std::sync::Arc;

use aflyx_orchestration::context::{ContextPlanRequest, plan_context};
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

fn error(status: StatusCode, message: &str) -> Response {
    (
        status,
        Json(json!({ "error": { "code": status.as_u16(), "message": message } })),
    )
        .into_response()
}

pub(crate) fn routes() -> Vec<(&'static str, MethodRouter<Arc<App>>)> {
    vec![("/api/context/plan", get(get_plan).post(post_plan))]
}

fn parse_budget(raw: &str) -> Result<usize, Response> {
    raw.parse::<usize>()
        .map_err(|_| error(StatusCode::BAD_REQUEST, "budgetBytes must be an integer"))
}

async fn get_plan(
    State(app): State<Arc<App>>,
    Query(query): Query<HashMap<String, String>>,
) -> Response {
    let budget_bytes = match query
        .get("budgetBytes")
        .or_else(|| query.get("budget_bytes"))
    {
        Some(raw) => match parse_budget(raw) {
            Ok(value) => Some(value),
            Err(response) => return response,
        },
        None => None,
    };
    let request = ContextPlanRequest {
        directory: query
            .get("directory")
            .cloned()
            .or_else(|| Some(app.meta.cwd.clone())),
        budget_bytes,
        files: Vec::new(),
        create: false,
        overwrite: false,
    };
    respond(&request)
}

async fn post_plan(State(app): State<Arc<App>>, body: Bytes) -> Response {
    let value: Value = if body.is_empty() {
        json!({})
    } else {
        match serde_json::from_slice(&body) {
            Ok(value) => value,
            Err(_) => return error(StatusCode::BAD_REQUEST, "invalid JSON body"),
        }
    };
    let Some(object) = value.as_object() else {
        return error(StatusCode::BAD_REQUEST, "JSON body must be an object");
    };
    let string_field = |key: &str| -> Result<Option<String>, Response> {
        match object.get(key) {
            None | Some(Value::Null) => Ok(None),
            Some(Value::String(value)) => Ok(Some(value.clone())),
            Some(_) => Err(error(
                StatusCode::BAD_REQUEST,
                &format!("{key} must be a string"),
            )),
        }
    };
    let bool_field = |key: &str, default: bool| -> Result<bool, Response> {
        match object.get(key) {
            None | Some(Value::Null) => Ok(default),
            Some(Value::Bool(value)) => Ok(*value),
            Some(_) => Err(error(
                StatusCode::BAD_REQUEST,
                &format!("{key} must be a boolean"),
            )),
        }
    };
    let directory = match string_field("directory") {
        Ok(value) => value.or_else(|| Some(app.meta.cwd.clone())),
        Err(response) => return response,
    };
    let budget_bytes = match object.get("budgetBytes") {
        None | Some(Value::Null) => None,
        Some(Value::Number(number)) => match number.as_u64() {
            Some(value) => Some(value as usize),
            None => {
                return error(
                    StatusCode::BAD_REQUEST,
                    "budgetBytes must be a non-negative integer",
                );
            }
        },
        Some(_) => return error(StatusCode::BAD_REQUEST, "budgetBytes must be an integer"),
    };
    let mut files = Vec::new();
    if let Some(value) = object.get("files") {
        match value.as_array() {
            Some(items) => {
                for item in items {
                    match item.as_str() {
                        Some(text) => files.push(text.to_string()),
                        None => {
                            return error(StatusCode::BAD_REQUEST, "files entries must be strings");
                        }
                    }
                }
            }
            None => return error(StatusCode::BAD_REQUEST, "files must be an array"),
        }
    }
    let create = match bool_field("create", false) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let overwrite = match bool_field("overwrite", false) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let request = ContextPlanRequest {
        directory,
        budget_bytes,
        files,
        create,
        overwrite,
    };
    respond(&request)
}

fn respond(request: &ContextPlanRequest) -> Response {
    match plan_context(request) {
        Ok(plan) => match serde_json::to_value(&plan) {
            Ok(value) => ok(value),
            Err(error) => error(StatusCode::INTERNAL_SERVER_ERROR, &error.to_string()),
        },
        Err(message) => error(StatusCode::BAD_REQUEST, &message),
    }
}
