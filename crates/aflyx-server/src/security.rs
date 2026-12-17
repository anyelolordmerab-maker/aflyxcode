//! Native security policy endpoint: exposes sandbox policy, detected isolation backends
//! and the vendor configuration policy statements (without duplicating permission logic).

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use aflyx_sandbox::{SandboxConfig, canonical_workspace, detect_capabilities};
use axum::Json;
use axum::extract::{Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{MethodRouter, get};
use serde_json::json;

use crate::app::App;

fn ok(data: serde_json::Value) -> Response {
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
    vec![("/api/security/policy", get(policy))]
}

async fn policy(
    State(app): State<Arc<App>>,
    Query(query): Query<HashMap<String, String>>,
) -> Response {
    let raw_directory = query
        .get("directory")
        .cloned()
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| app.meta.cwd.clone());
    let root = match canonical_workspace(&PathBuf::from(&raw_directory)) {
        Ok(root) => root,
        Err(error) => return error(StatusCode::BAD_REQUEST, &error.to_string()),
    };
    let (config, policy_path) = match SandboxConfig::load(&root) {
        Ok(config) => config,
        Err(error) => return error(StatusCode::BAD_REQUEST, &error.to_string()),
    };
    let capabilities = detect_capabilities();
    let (statements, config_warning) = match aflyx_config::load::load_directory(&root) {
        Ok(entries) => (aflyx_config::policy::statements(&entries), None),
        Err(error) => (Vec::new(), Some(error.to_string())),
    };
    ok(json!({
        "directory": root.to_string_lossy(),
        "policyFile": policy_path.map(|p| p.to_string_lossy().into_owned()),
        "sandbox": config,
        "capabilities": capabilities,
        "vendorPolicy": {
            "source": "aflyx-config",
            "statements": statements,
            "warning": config_warning,
        }
    }))
}
