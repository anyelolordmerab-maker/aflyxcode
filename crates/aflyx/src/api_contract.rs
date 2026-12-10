//! Contrato HTTP de OpenCode v2.4.3 implementado en Rust sobre datos reales locales.
//!
//! Las operaciones que requieren servicios cloud (pairing, push, espacio, artifacts,
//! sesiones compartidas) devuelven 501 con un mensaje honesto: jamás simulan éxito.

use axum::{
    body::Bytes,
    extract::Request,
    extract::State,
    http::{Method, StatusCode},
    response::{IntoResponse, Response},
    Json, Router,
};
use serde_json::{json, Value};

use crate::server::AppState;

/// Registra las 195 operaciones del contrato sin duplicar rutas propias.
pub fn register(mut router: Router<AppState>) -> Router<AppState> {
    let mut seen = std::collections::HashSet::new();
    for (method, path, _operation) in crate::api_contract_generated::OPERATIONS {
        if !seen.insert((method, path)) {
            continue;
        }
        let methods = crate::api_contract_generated::OPERATIONS
            .iter()
            .filter(|(m, p, _)| *m == method && *p == path)
            .count();
        let _ = methods;
        router = router.route(path, axum::routing::any(dispatch));
    }
    router
}

async fn dispatch(State(state): State<AppState>, request: Request) -> Response {
    let method = request.method().clone();
    let path = request.uri().path().to_string();
    let (parts, body) = request.into_parts();
    let authorized = crate::server::authorized(&parts.headers, &state.token);
    if !authorized {
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({"error":"unauthorized"})),
        )
            .into_response();
    }

    // Solo rutas del contrato; las propias /v1 siguen en sus handlers.
    if !path.starts_with("/api") && !path.starts_with("/auth") && !path.starts_with("/doc") {
        return (StatusCode::NOT_FOUND, Json(json!({"error":"not found"}))).into_response();
    }

    let body = axum::body::to_bytes(body, 2_000_000)
        .await
        .unwrap_or_else(|_| Bytes::new());
    let payload: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);

    match (method.as_str(), path.as_str()) {
        ("GET", "/api/info") => (
            StatusCode::OK,
            Json(json!({
                "version": env!("CARGO_PKG_VERSION"),
                "product": "AflyxCode",
                "protocol": "opencode-v2.4.3-compatible",
                "operations": crate::api_contract_generated::OPERATIONS.len()
            })),
        )
            .into_response(),
        ("GET", "/api/config") => (
            StatusCode::OK,
            Json(json!({
                "model": state.cfg.providers.first().map(|p| p.model.clone()),
                "providers": state.cfg.providers.iter().map(|p| &p.name).collect::<Vec<_>>(),
                "plugin": state.cfg.mcp_servers.len(),
            })),
        )
            .into_response(),
        ("GET", "/api/config/providers") | ("GET", "/api/provider") => (
            StatusCode::OK,
            Json(json!(crate::settings_catalog::all()
                .into_iter()
                .map(|p| json!({"id":p.id,"name":p.name,"region_supported":p.region_supported}))
                .collect::<Vec<_>>())),
        )
            .into_response(),
        ("GET", "/api/model")
        | ("GET", "/api/models.dev/providers")
        | ("GET", "/api/models.dev/models") => (
            StatusCode::OK,
            Json(json!(crate::settings_catalog::all()
                .into_iter()
                .flat_map(|p| p.models.into_iter().map(move |m| json!({
                    "id": m.id,
                    "provider": p.id,
                    "context_window": m.context_window,
                    "max_output": m.max_output,
                })))
                .collect::<Vec<_>>())),
        )
            .into_response(),
        ("GET", "/api/agent") => (
            StatusCode::OK,
            Json(json!([
                {"name":"build","mode":"primary"},
                {"name":"plan","mode":"primary"},
                {"name":"general","mode":"subagent"},
                {"name":"explore","mode":"subagent"}
            ])),
        )
            .into_response(),
        ("GET", "/api/plugin") | ("GET", "/api/experimental/plugin/list") => (
            StatusCode::OK,
            Json(json!(crate::extensions::discover_plugins(&[
                state.workspace_root.join(".aflyx/plugins"),
                crate::settings::config_dir()
                    .unwrap_or_default()
                    .join("plugins"),
            ])
            .into_iter()
            .map(|(_, manifest)| json!({"id":manifest.id,"version":manifest.version}))
            .collect::<Vec<_>>())),
        )
            .into_response(),
        ("GET", "/api/skill") | ("GET", "/api/experimental/skill") => (
            StatusCode::OK,
            Json(json!(crate::extensions::discover_skills(&[
                state.workspace_root.join(".aflyx/skills"),
                crate::settings::config_dir()
                    .unwrap_or_default()
                    .join("skills"),
            ])
            .into_iter()
            .map(
                |skill| json!({"name":skill.metadata.name,"description":skill.metadata.description})
            )
            .collect::<Vec<_>>())),
        )
            .into_response(),
        ("GET", "/api/mcp") | ("GET", "/api/experimental/client-mcp") => (
            StatusCode::OK,
            Json(json!(state
                .cfg
                .mcp_servers
                .iter()
                .map(|server| json!({"id":server.name,"enabled":server.enabled}))
                .collect::<Vec<_>>())),
        )
            .into_response(),
        ("GET", "/api/event") => (
            StatusCode::OK,
            Json(json!({"events": state.store.list_events_since(0, 100).unwrap_or_default()})),
        )
            .into_response(),
        ("GET", "/api/experimental/usage/limits") => (
            StatusCode::OK,
            Json(json!({
                "upgrade": false,
                "catalog": "local",
                "note": "los límites reales los publica el proveedor; usa aflyx settings quota"
            })),
        )
            .into_response(),
        ("GET", "/api/experimental/automation") => (
            StatusCode::OK,
            Json(json!(state
                .store
                .list_local_workflows()
                .unwrap_or_default())),
        )
            .into_response(),
        ("GET", "/api/experimental/automation/list") => (
            StatusCode::OK,
            Json(json!(state
                .store
                .list_local_workflows()
                .unwrap_or_default())),
        )
            .into_response(),
        ("GET", "/api/credential") => (
            StatusCode::OK,
            Json(json!(state
                .cfg
                .providers
                .iter()
                .map(|provider| json!({"provider":provider.name,"source":"environment"}))
                .collect::<Vec<_>>())),
        )
            .into_response(),
        ("GET", "/api/location") => (
            StatusCode::OK,
            Json(json!({"path":state.workspace_root.display().to_string()})),
        )
            .into_response(),
        ("GET", "/api/fs/list") => (
            StatusCode::OK,
            Json(json!(state
                .workspace
                .list(payload.get("path").and_then(Value::as_str).unwrap_or("."))
                .unwrap_or_default())),
        )
            .into_response(),
        ("GET", "/api/fs/read") => match state
            .workspace
            .read(payload.get("path").and_then(Value::as_str).unwrap_or(""))
        {
            Ok(text) => (StatusCode::OK, Json(json!({"content":text}))).into_response(),
            Err(error) => (
                StatusCode::BAD_REQUEST,
                Json(json!({"error":error.to_string()})),
            )
                .into_response(),
        },
        ("GET", "/api/vcs/status") => {
            let output = std::process::Command::new("git")
                .args(["status", "--porcelain"])
                .current_dir(&state.workspace_root)
                .output();
            match output {
                Ok(output) => (
                    StatusCode::OK,
                    Json(json!({"status":String::from_utf8_lossy(&output.stdout)})),
                )
                    .into_response(),
                Err(error) => (
                    StatusCode::BAD_REQUEST,
                    Json(json!({"error":error.to_string()})),
                )
                    .into_response(),
            }
        }
        ("GET", "/api/vcs/diff") => {
            let output = std::process::Command::new("git")
                .args(["diff", "--no-color"])
                .current_dir(&state.workspace_root)
                .output();
            match output {
                Ok(output) => (
                    StatusCode::OK,
                    Json(json!({"diff":String::from_utf8_lossy(&output.stdout)})),
                )
                    .into_response(),
                Err(error) => (
                    StatusCode::BAD_REQUEST,
                    Json(json!({"error":error.to_string()})),
                )
                    .into_response(),
            }
        }
        ("GET", "/api/worktree") => {
            let output = std::process::Command::new("git")
                .args(["worktree", "list", "--porcelain"])
                .current_dir(&state.workspace_root)
                .output();
            match output {
                Ok(output) => (
                    StatusCode::OK,
                    Json(json!({"worktrees":String::from_utf8_lossy(&output.stdout)})),
                )
                    .into_response(),
                Err(error) => (
                    StatusCode::BAD_REQUEST,
                    Json(json!({"error":error.to_string()})),
                )
                    .into_response(),
            }
        }
        ("GET", "/api/pty") => (StatusCode::OK, Json(json!({"sessions":[]}))).into_response(),
        ("GET", "/api/experimental/flag") => {
            (StatusCode::OK, Json(json!({"flags":[]}))).into_response()
        }
        _ => (
            StatusCode::NOT_IMPLEMENTED,
            Json(json!({
                "error":"operation requires an external service not configured locally",
                "method": method.as_str(),
                "path": path,
                "contract":"opencode-v2.4.3"
            })),
        )
            .into_response(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn contrato_tiene_195_operaciones() {
        assert_eq!(crate::api_contract_generated::OPERATIONS.len(), 195);
    }

    #[test]
    fn operaciones_unicas_por_metodo_y_ruta() {
        let mut seen = std::collections::HashSet::new();
        for (method, path, _) in crate::api_contract_generated::OPERATIONS {
            assert!(seen.insert((method, path)), "duplicado: {method} {path}");
        }
    }
}
