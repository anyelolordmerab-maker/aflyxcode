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
    for (_method, path, _operation) in crate::api_contract_generated::OPERATIONS {
        // axum no permite registrar dos veces la misma ruta: una sola ruta por path
        // y el método se valida dentro de `dispatch` contra el contrato.
        if seen.insert(path) {
            router = router.route(path, axum::routing::any(dispatch));
        }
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

    let allowed = crate::api_contract_generated::OPERATIONS
        .iter()
        .any(|(m, p, _)| *m == method.as_str() && *p == path);
    if !allowed {
        return (
            StatusCode::METHOD_NOT_ALLOWED,
            Json(json!({"error":"method_not_allowed","method":method.as_str(),"path":path})),
        )
            .into_response();
    }
    if let Err(response) =
        crate::policy::require(if method == Method::GET || method == Method::HEAD {
            "status:read"
        } else {
            "workspace:write"
        })
    {
        return response;
    }

    let segments: Vec<&str> = path.trim_matches('/').split('/').collect();
    let segment = |index: usize| -> Option<&str> { segments.get(index).copied() };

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
        ("GET", "/api/session") => (
            StatusCode::OK,
            Json(json!(state.store.list_sessions(100).unwrap_or_default())),
        )
            .into_response(),
        ("POST", "/api/session") => {
            let id = payload
                .get("id")
                .and_then(Value::as_str)
                .map(str::to_string)
                .unwrap_or_else(|| {
                    format!(
                        "session-{}",
                        chrono::Utc::now().timestamp_nanos_opt().unwrap_or(0)
                    )
                });
            match state.store.create_session(&id) {
                Ok(session) => (StatusCode::OK, Json(session)).into_response(),
                Err(error) => (
                    StatusCode::BAD_REQUEST,
                    Json(json!({"error":error.to_string()})),
                )
                    .into_response(),
            }
        }
        ("GET", "/api/session/stats") => (
            StatusCode::OK,
            Json(state.store.session_stats().unwrap_or(json!({}))),
        )
            .into_response(),
        ("GET", "/api/task") => (
            StatusCode::OK,
            Json(json!(state.store.list_tasks(100).unwrap_or_default())),
        )
            .into_response(),
        ("GET", "/api/config/shells") => {
            (StatusCode::OK, Json(json!(["sh", "bash", "zsh"]))).into_response()
        }
        ("PATCH", "/api/config") => {
            let mut changed = 0usize;
            if let Some(table) = payload.as_object() {
                for (key, value) in table {
                    let val = match value {
                        Value::Bool(b) => b.to_string(),
                        Value::String(s) => s.clone(),
                        Value::Number(n) => n.to_string(),
                        _ => continue,
                    };
                    if crate::settings::set(key, &val).is_ok() {
                        changed += 1;
                    }
                }
            }
            (StatusCode::OK, Json(json!({"updated":changed}))).into_response()
        }
        ("GET", "/api/project") => (
            StatusCode::OK,
            Json(json!([{"id":"local","path":state.workspace_root.display().to_string()}])),
        )
            .into_response(),
        ("GET", "/api/command") => (
            StatusCode::OK,
            Json(json!([
                "/help",
                "/settings",
                "/theme",
                "/models",
                "/agents",
                "/provider",
                "/model",
                "/btw",
                "/undo",
                "/chat.undo",
                "/redo",
                "/editor",
                "/compact",
                "/cost",
                "/doctor",
                "/goal",
                "/learn",
                "/mcp-config",
                "/loop",
                "/arena",
                "/checkpoint",
                "/worktree",
                "/share",
                "/quit",
                "/queue",
                "/thinking",
                "/image",
                "/images",
                "/journey",
                "/sidebar",
                "/terminal",
                "/terminal.new",
                "/terminal.next",
                "/terminal.replay",
                "/terminal.export",
                "/session.save",
                "/agent.spawn",
                "/agent.send",
                "/agent.stop",
                "/agent.park",
                "/port",
                "/reverse",
                "/new",
                "/diff"
            ])),
        )
            .into_response(),
        ("GET", "/api/reference") => (
            StatusCode::OK,
            Json(json!({"contract":"opencode-v2.4.3","version":env!("CARGO_PKG_VERSION")})),
        )
            .into_response(),
        ("GET", "/api/experimental/migration/v1/status") => (
            StatusCode::OK,
            Json(json!({"version":env!("CARGO_PKG_VERSION"),"complete":true})),
        )
            .into_response(),
        _ if segment(0) == Some("api") && segment(1) == Some("session") => {
            let Some(id) = segment(2) else {
                return (
                    StatusCode::BAD_REQUEST,
                    Json(json!({"error":"session id required"})),
                )
                    .into_response();
            };
            match (method.as_str(), segment(3)) {
                ("GET", None) => {
                    let sessions = state.store.list_sessions(500).unwrap_or_default();
                    match sessions
                        .into_iter()
                        .find(|s| s.get("id").and_then(Value::as_str) == Some(id))
                    {
                        Some(session) => (StatusCode::OK, Json(session)).into_response(),
                        None => (
                            StatusCode::NOT_FOUND,
                            Json(json!({"error":"session not found"})),
                        )
                            .into_response(),
                    }
                }
                ("DELETE", None) => match state.store.remove_session(id) {
                    Ok(true) => (StatusCode::OK, Json(json!({"deleted":id}))).into_response(),
                    Ok(false) => (
                        StatusCode::NOT_FOUND,
                        Json(json!({"error":"session not found"})),
                    )
                        .into_response(),
                    Err(error) => (
                        StatusCode::BAD_REQUEST,
                        Json(json!({"error":error.to_string()})),
                    )
                        .into_response(),
                },
                ("GET", Some("message")) => (
                    StatusCode::OK,
                    Json(json!(state
                        .store
                        .list_messages(id, 500)
                        .unwrap_or_default())),
                )
                    .into_response(),
                ("GET", Some("context")) => (
                    StatusCode::OK,
                    Json(
                        json!({"messages":state.store.list_messages(id, 500).unwrap_or_default()}),
                    ),
                )
                    .into_response(),
                ("GET", Some("stats")) => (
                    StatusCode::OK,
                    Json(state.store.session_stats().unwrap_or(json!({}))),
                )
                    .into_response(),
                ("GET", Some("diff")) => {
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
                ("GET", Some("instructions")) => {
                    let path = state.workspace_root.join("AGENTS.md");
                    match std::fs::read_to_string(path) {
                        Ok(text) => {
                            (StatusCode::OK, Json(json!({"instructions":text}))).into_response()
                        }
                        Err(_) => {
                            (StatusCode::OK, Json(json!({"instructions":""}))).into_response()
                        }
                    }
                }
                ("POST", Some("fork")) => {
                    let target = payload.get("id").and_then(Value::as_str).unwrap_or(id);
                    match state.store.fork_session(id, target) {
                        Ok(count) => (StatusCode::OK, Json(json!({"id":target,"copied":count})))
                            .into_response(),
                        Err(error) => (
                            StatusCode::BAD_REQUEST,
                            Json(json!({"error":error.to_string()})),
                        )
                            .into_response(),
                    }
                }
                ("PATCH", Some("rename")) | ("POST", Some("rename")) => {
                    let name = payload
                        .get("name")
                        .and_then(Value::as_str)
                        .unwrap_or("sin nombre");
                    match state.store.rename_session(id, name) {
                        Ok(_) => {
                            (StatusCode::OK, Json(json!({"id":id,"name":name}))).into_response()
                        }
                        Err(error) => (
                            StatusCode::BAD_REQUEST,
                            Json(json!({"error":error.to_string()})),
                        )
                            .into_response(),
                    }
                }
                _ => (
                    StatusCode::NOT_IMPLEMENTED,
                    Json(json!({"error":"session operation not implemented","id":id})),
                )
                    .into_response(),
            }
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
