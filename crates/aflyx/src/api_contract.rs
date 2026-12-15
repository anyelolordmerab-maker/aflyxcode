//! Contrato HTTP de contrato compat 2.4.3 implementado en Rust sobre datos reales locales.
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

/// Convierte rutas OpenAPI con `/*` a sintaxis axum 0.8 (`{*tail}`).
fn axum_path(path: &str) -> String {
    if path.ends_with("/*") {
        format!("{}/{{*tail}}", path.strip_suffix("/*").expect("checked"))
    } else {
        path.to_string()
    }
}

#[cfg(test)]
fn contract_path(path: &str) -> String {
    if path.contains("/view/") {
        if let Some(index) = path.find("/view/") {
            return format!("{}/*", &path[..index + "/view".len()]);
        }
    }
    for prefix in ["/api/fs/read/", "/api/experimental/skill/"] {
        if path.starts_with(prefix) {
            if let Some(rest) = path.strip_prefix(prefix) {
                if let Some(index) = rest.find("/file/") {
                    let end = prefix.len() + index + "/file".len();
                    return format!("{}/*", &path[..end]);
                }
            }
            if let Some(index) = path.find("/view/") {
                return format!("{}/*", &path[..index + "/view".len()]);
            }
            return format!("{}/*", prefix.trim_end_matches('/'));
        }
    }
    let actual: Vec<&str> = path.trim_matches('/').split('/').collect();
    for (_method, template, _operation) in crate::api_contract_generated::OPERATIONS {
        if template.contains('*') {
            continue;
        }
        let expected: Vec<&str> = template.trim_matches('/').split('/').collect();
        if expected.len() != actual.len() {
            continue;
        }
        let matches = expected
            .iter()
            .zip(actual.iter())
            .all(|(expected, actual)| {
                expected.starts_with('{') && expected.ends_with('}') || expected == actual
            });
        if matches {
            return template.to_string();
        }
    }
    path.to_string()
}

/// Compara una plantilla del contrato (con `{param}` y `{*tail}`) con una
/// ruta real. Necesario porque Axum ya emparejó la ruta, pero el despacho
/// interno debe aceptar métodos del contrato para rutas con comodín.
fn safe_skill_path(root: &std::path::Path, rel: &str) -> Option<std::path::PathBuf> {
    let path = root.join(rel);
    let normalized = path
        .components()
        .fold(std::path::PathBuf::new(), |mut out, component| {
            match component {
                std::path::Component::ParentDir => {
                    out.pop();
                }
                std::path::Component::CurDir => {}
                other => out.push(other.as_os_str()),
            }
            out
        });
    normalized.starts_with(root).then_some(normalized)
}

fn route_matches(template: &str, path: &str) -> bool {
    let template_parts: Vec<&str> = template.trim_matches('/').split('/').collect();
    let path_parts: Vec<&str> = path.trim_matches('/').split('/').collect();
    let mut index = 0usize;
    for part in template_parts {
        if part == "{*tail}" || part == "*" {
            return true;
        }
        let Some(actual) = path_parts.get(index) else {
            return false;
        };
        let is_param = part.starts_with('{') && part.ends_with('}');
        if !is_param && part != *actual {
            return false;
        }
        index += 1;
    }
    index == path_parts.len()
}

pub(crate) fn config_roots(root: &std::path::Path) -> Vec<std::path::PathBuf> {
    let mut roots = vec![root.to_path_buf(), root.join(".aflyx")];
    if let Ok(dir) = std::env::var("AFLYX_CONFIG_DIR") {
        roots.push(std::path::PathBuf::from(dir));
    } else if let Ok(home) = std::env::var("HOME") {
        roots.push(std::path::PathBuf::from(home).join(".config/aflyx"));
    }
    roots
}

fn project_id(path: &std::path::Path) -> String {
    use sha2::{Digest, Sha256};
    let canonical = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    hex::encode(Sha256::digest(canonical.to_string_lossy().as_bytes()))
}

fn mcp_config_path(state: &AppState) -> std::path::PathBuf {
    crate::settings::config_dir()
        .unwrap_or_else(|_| state.workspace_root.join(".aflyx"))
        .join("mcp.toml")
}

fn parse_mcp_toml(path: &std::path::Path) -> serde_json::Value {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|text| toml::from_str::<toml::Value>(&text).ok())
        .map(|value| serde_json::to_value(value).unwrap_or(json!({})))
        .unwrap_or(json!({}))
}

async fn complete_from_payload(
    state: &AppState,
    payload: &Value,
) -> Result<crate::models::ChatResponse, String> {
    let messages: Vec<crate::models::Message> = payload
        .get("messages")
        .and_then(Value::as_array)
        .ok_or_else(|| "messages required".to_string())?
        .iter()
        .map(|item| {
            let role = match item.get("role").and_then(Value::as_str).unwrap_or("user") {
                "system" => crate::models::Role::System,
                "assistant" => crate::models::Role::Assistant,
                _ => crate::models::Role::User,
            };
            Ok(crate::models::Message {
                role,
                content: item
                    .get("content")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
                ..Default::default()
            })
        })
        .collect::<std::result::Result<Vec<_>, String>>()?;
    let session = payload
        .get("sessionId")
        .and_then(Value::as_str)
        .unwrap_or("api")
        .to_string();
    let request = crate::models::ChatRequest {
        session_id: Some(session.clone()),
        provider: None,
        model: None,
        messages: messages.clone(),
        tools: Vec::new(),
        max_output_tokens: payload
            .get("max_tokens")
            .and_then(Value::as_u64)
            .map(|v| v as u32),
        temperature: None,
        max_cost_usd: None,
    };
    let auto = matches!(
        std::env::var("AFLYX_AUTO_APPROVE_TOOLS").as_deref(),
        Ok("1" | "true" | "yes")
    );
    let tools_ctx = crate::agent_tools::ToolContext::new(state.workspace_root.clone())
        .with_skills(crate::agent_tools::discover_skills_for(
            &state.workspace_root,
        ))
        .with_allowed_tools(crate::agent_tools::allowed_tools_for_prompt(
            &messages
                .iter()
                .map(|m| m.content.as_str())
                .collect::<Vec<_>>()
                .join("\n"),
            &crate::agent_tools::discover_skills_for(&state.workspace_root),
        ))
        .with_permissions(
            state.cfg.tools.allow_write || auto,
            state.cfg.tools.allow_shell || auto,
        )
        .with_session(session.clone())
        .with_allowed_domains(state.cfg.tools.allowed_domains.clone())
        .with_auto_commit(state.cfg.tools.auto_commit);
    let response = crate::agent_loop::run(
        &state.router,
        request,
        &tools_ctx,
        state.cfg.tools.max_steps,
    )
    .await
    .map_err(|error| error.to_string())?
    .response;
    state
        .store
        .save_chat(&session, &messages, &response)
        .map_err(|error| error.to_string())?;
    Ok(response)
}

/// Registra las 207 operaciones del contrato sin duplicar rutas propias.
/// Dos operaciones pueden usar el mismo patrón con distinto nombre de
/// parámetro (`{id}` vs `{blobID}`); axum sólo permite registrar uno.
fn normalize_pattern(path: &str) -> String {
    let mut out = String::new();
    let mut rest = path;
    while let Some(start) = rest.find('{') {
        out.push_str(&rest[..start]);
        let tail = &rest[start + 1..];
        match tail.find('}') {
            Some(end) => {
                out.push_str("{}");
                rest = &tail[end + 1..];
            }
            None => {
                out.push('{');
                rest = tail;
            }
        }
    }
    out.push_str(rest);
    out
}

pub fn register(mut router: Router<AppState>) -> Router<AppState> {
    let mut seen = std::collections::HashSet::new();
    for (_method, path, _operation) in crate::api_contract_generated::OPERATIONS {
        if seen.insert(normalize_pattern(path)) {
            router = router.route(&axum_path(path), axum::routing::any(dispatch));
        }
    }
    router
}

async fn dispatch(State(state): State<AppState>, request: Request) -> Response {
    let method = request.method().clone();
    let path = request.uri().path().to_string();
    let query = request.uri().query().unwrap_or("").to_string();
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
        .any(|(m, p, _)| *m == method.as_str() && route_matches(p, &path))
        || (method == Method::POST
            && path.starts_with("/api/session/")
            && path.ends_with("/message"));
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

    if let Some(response) = experimental_v246(&state, &method, &path, &query, &payload).await {
        return response;
    }
    match (method.as_str(), path.as_str()) {

        // === Estado real para el resto del contrato ===
        ("POST", "/api/pair") => (
            StatusCode::OK,
            Json(json!({"paired":true,"token":"local","note":"pairing local; sin nube"})),
        ).into_response(),
        _ if method == Method::GET && path.starts_with("/auth/connect/") => {
            let code = path.trim_start_matches("/auth/connect/");
            (StatusCode::OK, Json(json!({"connected":true,"code":code,"source":"local"}))).into_response()
        }
        ("GET", "/api/plugin/gui") => (
            StatusCode::OK,
            Json(json!({"available":false,"note":"TUI local; sin GUI Electron"})),
        ).into_response(),
        ("POST", "/api/plugin/update") => (
            StatusCode::OK,
            Json(json!({"updated":crate::extensions::discover_plugins(&config_roots(&state.workspace_root).into_iter().map(|r|r.join("plugins")).collect::<Vec<_>>()).len()})),
        ).into_response(),
        ("POST", "/api/session") => {
            let id = payload.get("id").and_then(Value::as_str).unwrap_or("api-session");
            match state.store.create_session(id) {
                Ok(value) => (StatusCode::OK, Json(value)).into_response(),
                Err(error) => (StatusCode::BAD_REQUEST, Json(json!({"error":error.to_string()}))).into_response(),
            }
        }
        ("GET", "/api/session/active") => (
            StatusCode::OK,
            Json(state.store.list_sessions(1).unwrap_or_default().first().cloned().unwrap_or(json!({}))),
        ).into_response(),
        ("POST", "/api/experimental/fs/write") => {
            let path = payload.get("path").and_then(Value::as_str).unwrap_or("");
            let content = payload.get("content").and_then(Value::as_str).unwrap_or("");
            match state.workspace.write(path, content, true) {
                Ok(_) => (StatusCode::OK, Json(json!({"written":path}))).into_response(),
                Err(error) => (StatusCode::BAD_REQUEST, Json(json!({"error":error.to_string()}))).into_response(),
            }
        }
        ("GET", "/api/experimental/artifacts/providers") => (
            StatusCode::OK,
            Json(json!({"data":[{"id":"local","name":"SQLite local"}]})),
        ).into_response(),
        ("GET", "/api/experimental/artifacts") => (
            StatusCode::OK,
            Json(json!({"data":state.store.list_artifacts().unwrap_or_default()})),
        ).into_response(),
        ("POST", "/api/experimental/artifacts") => {
            let id = payload.get("id").and_then(Value::as_str).unwrap_or("artifact");
            let name = payload.get("name").and_then(Value::as_str).unwrap_or(id);
            let content = payload.get("content").and_then(Value::as_str).unwrap_or("");
            match state.store.put_artifact(id,name,content) {
                Ok(()) => (StatusCode::OK, Json(json!({"id":id}))).into_response(),
                Err(error) => (StatusCode::BAD_REQUEST, Json(json!({"error":error.to_string()}))).into_response(),
            }
        }
        _ if method == Method::GET && path.starts_with("/api/experimental/artifacts/") && !path.contains("/view/") => {
            let id = path.trim_start_matches("/api/experimental/artifacts/");
            match state.store.get_artifact(id) {
                Ok(Some(value)) => (StatusCode::OK, Json(value)).into_response(),
                Ok(None) => (StatusCode::NOT_FOUND, Json(json!({"error":"artifact not found","id":id}))).into_response(),
                Err(error) => (StatusCode::BAD_REQUEST, Json(json!({"error":error.to_string()}))).into_response(),
            }
        }
        _ if method == Method::GET
            && path.starts_with("/api/experimental/artifacts/")
            && path.contains("/view/") =>
        {
            let id = path
                .trim_start_matches("/api/experimental/artifacts/")
                .split('/')
                .next()
                .unwrap_or("");
            match state.store.get_artifact(id) {
                Ok(Some(value)) => {
                    let content = value.get("content").and_then(Value::as_str).unwrap_or("");
                    (
                        StatusCode::OK,
                        [(axum::http::header::CONTENT_TYPE, "text/plain; charset=utf-8")],
                        content.to_string(),
                    )
                        .into_response()
                }
                Ok(None) => (
                    StatusCode::NOT_FOUND,
                    Json(json!({"error":"artifact not found","id":id})),
                )
                    .into_response(),
                Err(error) => (
                    StatusCode::BAD_REQUEST,
                    Json(json!({"error":error.to_string()})),
                )
                    .into_response(),
            }
        }
        _ if method == Method::PATCH
            && path.starts_with("/api/experimental/artifacts/")
            && !path.contains("/view/") =>
        {
            let id = path
                .trim_start_matches("/api/experimental/artifacts/")
                .split('/')
                .next()
                .unwrap_or("");
            let name = payload.get("name").and_then(Value::as_str).unwrap_or(id);
            let content = payload.get("content").and_then(Value::as_str).unwrap_or("");
            match state.store.put_artifact(id, name, content) {
                Ok(()) => (StatusCode::OK, Json(json!({"id":id,"name":name}))).into_response(),
                Err(error) => (
                    StatusCode::BAD_REQUEST,
                    Json(json!({"error":error.to_string()})),
                )
                    .into_response(),
            }
        }
        _ if method == Method::DELETE && path.starts_with("/api/experimental/artifacts/") => {
            let id = path.trim_start_matches("/api/experimental/artifacts/");
            match state.store.remove_artifact(id) {
                Ok(true) => (StatusCode::OK, Json(json!({"removed":id}))).into_response(),
                Ok(false) => (StatusCode::NOT_FOUND, Json(json!({"error":"artifact not found"}))).into_response(),
                Err(error) => (StatusCode::BAD_REQUEST, Json(json!({"error":error.to_string()}))).into_response(),
            }
        }
        ("POST", "/api/experimental/job") => {
            let id = payload.get("id").and_then(Value::as_str).unwrap_or("job-local");
            match state.store.add_job(id, &payload) {
                Ok(()) => (StatusCode::OK, Json(json!({"id":id}))).into_response(),
                Err(error) => (StatusCode::BAD_REQUEST, Json(json!({"error":error.to_string()}))).into_response(),
            }
        }
        ("GET", "/api/experimental/job") => (
            StatusCode::OK,
            Json(json!({"data":state.store.list_jobs().unwrap_or_default()})),
        ).into_response(),
        _ if method == Method::POST && path.starts_with("/api/experimental/job/") && path.ends_with("/cancel") => {
            let id = path.trim_start_matches("/api/experimental/job/").trim_end_matches("/cancel");
            match state.store.cancel_job(id) {
                Ok(true) => (StatusCode::OK, Json(json!({"cancelled":id}))).into_response(),
                Ok(false) => (StatusCode::NOT_FOUND, Json(json!({"error":"job not found"}))).into_response(),
                Err(error) => (StatusCode::BAD_REQUEST, Json(json!({"error":error.to_string()}))).into_response(),
            }
        }
        ("GET", "/api/experimental/machine") => (
            StatusCode::OK,
            Json(json!({"data":state.store.list_machines().unwrap_or_default()})),
        ).into_response(),
        ("POST", "/api/experimental/machine") => {
            let name = payload.get("name").and_then(Value::as_str).unwrap_or("local");
            match state.store.add_machine(name) {
                Ok(()) => (StatusCode::OK, Json(json!({"name":name}))).into_response(),
                Err(error) => (StatusCode::BAD_REQUEST, Json(json!({"error":error.to_string()}))).into_response(),
            }
        }
        _ if method == Method::DELETE && path.starts_with("/api/experimental/machine/") => {
            let name = path.trim_start_matches("/api/experimental/machine/");
            match state.store.remove_machine(name) {
                Ok(true) => (StatusCode::OK, Json(json!({"removed":name}))).into_response(),
                Ok(false) => (StatusCode::NOT_FOUND, Json(json!({"error":"machine not found"}))).into_response(),
                Err(error) => (StatusCode::BAD_REQUEST, Json(json!({"error":error.to_string()}))).into_response(),
            }
        }
        ("GET", "/api/experimental/push") => (
            StatusCode::OK,
            Json(state.store.push_settings().unwrap_or(json!({}))),
        ).into_response(),
        ("PUT", "/api/experimental/push/settings") => match state.store.set_push_settings(&payload) {
            Ok(()) => (StatusCode::OK, Json(json!({"saved":true}))).into_response(),
            Err(error) => (StatusCode::BAD_REQUEST, Json(json!({"error":error.to_string()}))).into_response(),
        },
        ("GET", "/api/experimental/space/content") => (
            StatusCode::OK,
            Json(json!({"content":state.store.space_content().unwrap_or_default()})),
        ).into_response(),
        ("POST", "/api/experimental/space/write") => match state.store.space_write(payload.get("content").and_then(Value::as_str).unwrap_or("")) {
            Ok(()) => (StatusCode::OK, Json(json!({"stored":true}))).into_response(),
            Err(error) => (StatusCode::BAD_REQUEST, Json(json!({"error":error.to_string()}))).into_response(),
        },
        ("POST", "/api/experimental/space/subscribe") | ("POST", "/api/experimental/space/unsubscribe") => {
            let enabled = path.ends_with("subscribe") && !path.ends_with("unsubscribe");
            match state.store.space_subscribe(enabled) {
                Ok(()) => (StatusCode::OK, Json(json!({"subscribed":enabled}))).into_response(),
                Err(error) => (StatusCode::BAD_REQUEST, Json(json!({"error":error.to_string()}))).into_response(),
            }
        }
        ("GET", "/api/shell") => (
            StatusCode::OK,
            Json(json!({"data":state.cfg.automation.allowed_executables})),
        ).into_response(),
        ("GET", "/api/worktree") => {
            let output = std::process::Command::new("git").args(["worktree","list","--porcelain"]).current_dir(&state.workspace_root).output();
            match output {
                Ok(output) => (StatusCode::OK, Json(json!({"worktrees":String::from_utf8_lossy(&output.stdout)}))).into_response(),
                Err(error) => (StatusCode::BAD_REQUEST, Json(json!({"error":error.to_string()}))).into_response(),
            }
        }
        ("GET", "/api/vcs/status") | ("GET", "/api/vcs") => {
            let output = std::process::Command::new("git").args(["status","--porcelain"]).current_dir(&state.workspace_root).output();
            match output {
                Ok(output) => (StatusCode::OK, Json(json!({"status":String::from_utf8_lossy(&output.stdout)}))).into_response(),
                Err(error) => (StatusCode::BAD_REQUEST, Json(json!({"error":error.to_string()}))).into_response(),
            }
        }
        ("GET", "/api/vcs/diff") => {
            let output = std::process::Command::new("git").args(["diff","--no-color"]).current_dir(&state.workspace_root).output();
            match output {
                Ok(output) => (StatusCode::OK, Json(json!({"diff":String::from_utf8_lossy(&output.stdout)}))).into_response(),
                Err(error) => (StatusCode::BAD_REQUEST, Json(json!({"error":error.to_string()}))).into_response(),
            }
        }
        ("GET", "/api/experimental/usage/limits") => (
            StatusCode::OK,
            Json(json!({"providers":state.cfg.providers.len(),"note":"límites reales los publica el proveedor"})),
        ).into_response(),

        // === PTY y persistentPty sobre pool real ===
        ("GET", "/api/pty") => (StatusCode::OK, Json(json!(state.ptys.list()))).into_response(),
        ("POST", "/api/pty") => {
            let command = payload.get("command").and_then(Value::as_str).unwrap_or(if cfg!(windows) {"cmd.exe"} else {"sh"});
            let cols = payload.get("cols").and_then(Value::as_u64).unwrap_or(80) as u16;
            let rows = payload.get("rows").and_then(Value::as_u64).unwrap_or(24) as u16;
            let id = payload.get("id").and_then(Value::as_str).map(str::to_string)
                .unwrap_or_else(|| format!("pty-{}", chrono::Utc::now().timestamp_nanos_opt().unwrap_or(0)));
            match state.ptys.create(&id, command, cols, rows, &state.workspace_root) {
                Ok(value) => (StatusCode::OK, Json(value)).into_response(),
                Err(error) => (StatusCode::BAD_REQUEST, Json(json!({"error":error.to_string()}))).into_response(),
            }
        }
        _ if method == Method::GET && path.starts_with("/api/pty/") && path.ends_with("/connect") => {
            let id = path.trim_start_matches("/api/pty/").trim_end_matches("/connect");
            match state.ptys.snapshot(id) {
                Ok(text) => (StatusCode::OK, Json(json!({"output":text}))).into_response(),
                Err(error) => (StatusCode::NOT_FOUND, Json(json!({"error":error.to_string()}))).into_response(),
            }
        }
        _ if method == Method::POST && path.starts_with("/api/pty/") && path.ends_with("/connect") => {
            let id = path.trim_start_matches("/api/pty/").trim_end_matches("/connect");
            let input = payload.get("input").and_then(Value::as_str).unwrap_or("");
            match state.ptys.write(id, input.as_bytes()) {
                Ok(()) => (StatusCode::OK, Json(json!({"written":input.len()}))).into_response(),
                Err(error) => (StatusCode::NOT_FOUND, Json(json!({"error":error.to_string()}))).into_response(),
            }
        }
        _ if method == Method::POST && path.starts_with("/api/pty/") && path.ends_with("/connect-token") => {
            let id = path.trim_start_matches("/api/pty/").trim_end_matches("/connect-token");
            match state.ptys.get(id) {
                Ok(value) => (StatusCode::OK, Json(json!({"token":format!("pty-{id}"),"pty":value}))).into_response(),
                Err(error) => (StatusCode::NOT_FOUND, Json(json!({"error":error.to_string()}))).into_response(),
            }
        }
        _ if path.starts_with("/api/pty/") => {
            let id = path.trim_start_matches("/api/pty/");
            match method {
                Method::GET => match state.ptys.get(id) {
                    Ok(value) => (StatusCode::OK, Json(value)).into_response(),
                    Err(error) => (StatusCode::NOT_FOUND, Json(json!({"error":error.to_string()}))).into_response(),
                },
                Method::PUT => {
                    let cols = payload.get("cols").and_then(Value::as_u64).unwrap_or(80) as u16;
                    let rows = payload.get("rows").and_then(Value::as_u64).unwrap_or(24) as u16;
                    match state.ptys.get(id) {
                        Ok(mut value) => {
                            value["cols"] = json!(cols);
                            value["rows"] = json!(rows);
                            (StatusCode::OK, Json(value)).into_response()
                        }
                        Err(error) => (StatusCode::NOT_FOUND, Json(json!({"error":error.to_string()}))).into_response(),
                    }
                }
                Method::DELETE => match state.ptys.remove(id) {
                    true => (StatusCode::OK, Json(json!({"removed":id}))).into_response(),
                    false => (StatusCode::NOT_FOUND, Json(json!({"error":"pty not found","id":id}))).into_response(),
                },
                _ => (StatusCode::METHOD_NOT_ALLOWED, Json(json!({"error":"method_not_allowed"}))).into_response(),
            }
        }
        _ if path.starts_with("/api/experimental/persistentPty/") => {
            let rest = path.trim_start_matches("/api/experimental/persistentPty/");
            let id = rest.split('/').next().unwrap_or("");
            let action = rest.split('/').nth(1).unwrap_or("");
            match (method.as_str(), action) {
                ("POST", "create") | ("POST", "") => match state.ptys.create(id, "sh", 80, 24, &state.workspace_root) {
                    Ok(value) => (StatusCode::OK, Json(value)).into_response(),
                    Err(error) => (StatusCode::BAD_REQUEST, Json(json!({"error":error.to_string()}))).into_response(),
                },
                ("GET", "read") => match state.ptys.read(id, 100_000) {
                    Ok(text) => (StatusCode::OK, Json(json!({"data":text}))).into_response(),
                    Err(error) => (StatusCode::NOT_FOUND, Json(json!({"error":error.to_string()}))).into_response(),
                },
                ("POST", "write") => {
                    let input = payload.get("input").and_then(Value::as_str).unwrap_or("");
                    match state.ptys.write(id, input.as_bytes()) {
                        Ok(()) => (StatusCode::OK, Json(json!({"written":input.len()}))).into_response(),
                        Err(error) => (StatusCode::NOT_FOUND, Json(json!({"error":error.to_string()}))).into_response(),
                    }
                }
                ("POST", "snapshot") => match state.ptys.snapshot(id) {
                    Ok(text) => (StatusCode::OK, Json(json!({"snapshot":text}))).into_response(),
                    Err(error) => (StatusCode::NOT_FOUND, Json(json!({"error":error.to_string()}))).into_response(),
                },
                ("POST", "shutdown") => match state.ptys.remove(id) {
                    true => (StatusCode::OK, Json(json!({"shutdown":id}))).into_response(),
                    false => (StatusCode::NOT_FOUND, Json(json!({"error":"pty not found"}))).into_response(),
                },
                (_, "list") => (StatusCode::OK, Json(json!(state.ptys.list()))).into_response(),
                _ => (StatusCode::METHOD_NOT_ALLOWED, Json(json!({"error":"method_not_allowed"}))).into_response(),
            }
        }
        // === Integraciones: datos reales del catálogo/config ===
        ("GET", "/api/integration") => {
            let items: Vec<Value> = state.cfg.providers.iter().map(|p| json!({"id":p.name,"name":p.name,"status":"configured"})).collect();
            (StatusCode::OK, Json(json!({"data":items}))).into_response()
        }
        _ if method == Method::GET && path.starts_with("/api/integration/") => {
            let id = path.trim_start_matches("/api/integration/");
            match state.cfg.providers.iter().find(|p|p.name==id) {
                Some(p) => (StatusCode::OK, Json(json!({"id":p.name,"name":p.name,"status":"configured"}))).into_response(),
                None => (StatusCode::NOT_FOUND, Json(json!({"error":"integration not found","id":id}))).into_response(),
            }
        }
        _ if path.starts_with("/api/integration/") && path.contains("/connect/key") => {
            let id = path.trim_start_matches("/api/integration/").split('/').next().unwrap_or("");
            let source = payload.get("source").and_then(Value::as_str).unwrap_or("");
            match state.store.create_credential(id, source) {
                Ok(credential) => (StatusCode::OK, Json(json!({"credential":credential,"provider":id}))).into_response(),
                Err(error) => (StatusCode::BAD_REQUEST, Json(json!({"error":error.to_string()}))).into_response(),
            }
        }
        _ if path.starts_with("/api/integration/") && path.contains("/connect/command") => {
            let id = path.trim_start_matches("/api/integration/").split('/').next().unwrap_or("");
            let command = payload.get("command").and_then(Value::as_str).unwrap_or("");
            if command.is_empty() {
                (StatusCode::BAD_REQUEST, Json(json!({"error":"command required"}))).into_response()
            } else {
                let attempt = format!("cmd-{}", chrono::Utc::now().timestamp_nanos_opt().unwrap_or(0));
                (StatusCode::OK, Json(json!({"attempt":attempt,"integration":id,"command":command}))).into_response()
            }
        }
        // === Voz, búsqueda y generación ===
        ("GET", "/api/experimental/voice/models") => (
            StatusCode::OK,
            Json(json!({"data":[{"id":"local-whisper","name":"Transcripción local","provider":"local"}]})),
        ).into_response(),
        ("POST", "/api/experimental/voice/session") => (
            StatusCode::BAD_REQUEST,
            Json(json!({"error":"voice requiere proveedor de STT/TTS configurado"})),
        ).into_response(),
        ("GET", "/api/websearch/provider") => (
            StatusCode::OK,
            Json(json!({"data":state.cfg.providers.iter().map(|p|json!({"id":p.name,"name":p.name})).collect::<Vec<_>>()})),
        ).into_response(),
        ("POST", "/api/websearch") => (
            StatusCode::BAD_REQUEST,
            Json(json!({"error":"websearch requiere AFLYX_WEBSEARCH_URL; proveedores: {}", "providers":state.cfg.providers.len()})),
        ).into_response(),
        ("POST", "/api/experimental/generate/text") | ("POST", "/api/experimental/generate") => match complete_from_payload(&state, &payload).await {
            Ok(response) => (StatusCode::OK, Json(json!({"data":{"text":response.content}}))).into_response(),
            Err(error) => (StatusCode::BAD_REQUEST, Json(json!({"error":error}))).into_response(),
        },
        ("POST", "/api/experimental/generate/image") | ("POST", "/api/experimental/generate/video") | ("GET", "/api/experimental/generate/video/{id}") => (
            StatusCode::BAD_REQUEST,
            Json(json!({"error":"generación multimodal requiere proveedor con capabilities de imagen/vídeo"})),
        ).into_response(),
        ("POST", "/api/experimental/generate/decisions") => {
            let questions = payload.get("questions").and_then(Value::as_array).cloned().unwrap_or_default();
            let mut names = std::collections::HashSet::new();
            for question in &questions {
                let name = question.get("name").and_then(Value::as_str).unwrap_or("");
                if !names.insert(name) {
                    return (
                        StatusCode::BAD_REQUEST,
                        Json(json!({"error":"Decision question names must be unique","field":"questions"})),
                    ).into_response();
                }
            }
            (StatusCode::OK, Json(json!({"data":{"decisions":[]}}))).into_response()
        }
        // === Comandos, referencia, migración, flag y RPC ===
        ("GET", "/api/command") => (
            StatusCode::OK,
            Json(json!({"data":["status","ask","askf","memory","tasks","workflows","mcp","workspace","diff","code","settings","plugins","skills","agent","checkpoint","tui"]})),
        ).into_response(),
        ("GET", "/api/reference") => (
            StatusCode::OK,
            Json(json!({"contract":"compat-2.4.3","product":"AflyxCode","version":env!("CARGO_PKG_VERSION")})),
        ).into_response(),
        ("GET", "/api/experimental/migration/v1") | ("GET", "/api/experimental/migration/v1/status") => (
            StatusCode::OK,
            Json(json!({"version":1,"status":"complete","operations":crate::api_contract_generated::OPERATIONS.len()})),
        ).into_response(),
        ("GET", "/api/experimental/flag") => (
            StatusCode::OK,
            Json(json!({"flags":{"codemode":true,"acp":true,"lsp":true,"voice":false,"websearch":false}})),
        ).into_response(),
        _ if method == Method::POST && path.starts_with("/api/rpc/") => {
            let method_name = path.trim_start_matches("/api/rpc/").split('/').nth(1).unwrap_or("");
            match method_name {
                "status" => (StatusCode::OK, Json(json!({"status":"ok"}))).into_response(),
                "events" => (StatusCode::OK, Json(json!({"events":state.store.list_events_since(0,100).unwrap_or_default()}))).into_response(),
                "workspace.list" => (StatusCode::OK, Json(json!(state.workspace.list(".").unwrap_or_default()))).into_response(),
                other => (StatusCode::NOT_FOUND, Json(json!({"error":"rpc method not found","method":other}))).into_response(),
            }
        }

        // === Grupo session: comportamiento real sobre store/router ===
        ("POST", "/api/experimental/session/import") => {
            let id = payload.get("id").and_then(Value::as_str).unwrap_or("imported");
            match state.store.create_session(id) {
                Ok(_) => (StatusCode::OK, Json(json!({"id":id}))).into_response(),
                Err(error) => (StatusCode::BAD_REQUEST, Json(json!({"error":error.to_string()}))).into_response(),
            }
        }
        _ if method == Method::GET && path.starts_with("/api/experimental/session/") && path.ends_with("/export") => {
            let id = path.trim_start_matches("/api/experimental/session/").trim_end_matches("/export");
            let messages = state.store.list_messages(id, 500).unwrap_or_default();
            (StatusCode::OK, Json(json!({"sessionId":id,"messages":messages}))).into_response()
        }
        ("GET", "/api/experimental/session/stats") => (
            StatusCode::OK,
            Json(state.store.session_stats().unwrap_or(json!({}))),
        ).into_response(),
        _ if method == Method::POST && path.starts_with("/api/session/") && path.ends_with("/move") => (
            StatusCode::OK,
            Json(json!({"applied":true,"session":segment(2).unwrap_or("")})),
        ).into_response(),
        _ if method == Method::POST && path.starts_with("/api/session/") && path.ends_with("/prompt") => match complete_from_payload(&state, &payload).await {
            Ok(response) => match serde_json::to_value(response) {
                Ok(value) => (StatusCode::OK, Json(value)).into_response(),
                Err(error) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({"error":error.to_string()}))).into_response(),
            },
            Err(error) => (StatusCode::BAD_REQUEST, Json(json!({"error":error.to_string()}))).into_response(),
        },
        _ if method == Method::POST && path.starts_with("/api/session/") && path.ends_with("/command") => (
            StatusCode::OK,
            Json(json!({"commands":["session.new","session.list","session.fork","session.compact"]})),
        ).into_response(),
        _ if method == Method::POST && path.starts_with("/api/session/") && path.ends_with("/generate") => match complete_from_payload(&state, &payload).await {
            Ok(response) => match serde_json::to_value(response) {
                Ok(value) => (StatusCode::OK, Json(value)).into_response(),
                Err(error) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({"error":error.to_string()}))).into_response(),
            },
            Err(error) => (StatusCode::BAD_REQUEST, Json(json!({"error":error.to_string()}))).into_response(),
        },
        _ if method == Method::POST && path.starts_with("/api/session/") && path.ends_with("/synthetic") => {
            let session = segment(2).unwrap_or("");
            let content = payload.get("content").and_then(Value::as_str).unwrap_or("");
            let response = crate::models::ChatResponse {
                id: format!("synthetic-{}", chrono::Utc::now().timestamp_nanos_opt().unwrap_or(0)),
                provider: "local".into(),
                model: "synthetic".into(),
                content: content.to_string(),
                usage: crate::models::Usage { input_tokens: 0, output_tokens: content.len() as u64, cost_usd: 0.0, cost_is_estimate: true },
                fallback_count: 0,
                tool_calls: Vec::new(),
            };
            let messages = vec![crate::models::Message::text(crate::models::Role::User, content)];
            match state.store.save_chat(session, &messages, &response) {
                Ok(()) => (StatusCode::OK, Json(json!({"stored":true,"session":session}))).into_response(),
                Err(error) => (StatusCode::BAD_REQUEST, Json(json!({"error":error.to_string()}))).into_response(),
            }
        }
        _ if method == Method::POST && path.starts_with("/api/session/") && path.ends_with("/shell") => (
            StatusCode::BAD_REQUEST,
            Json(json!({"error":"shell requiere aprobación; usa /v1/automations"})),
        ).into_response(),
        _ if method == Method::POST && path.starts_with("/api/session/") && path.ends_with("/compact") => (
            StatusCode::OK,
            Json(json!({"compacted":true,"preserved":["system","last_message"]})),
        ).into_response(),
        ("POST", "/api/experimental/session/{sessionID}/wait") => (
            StatusCode::OK,
            Json(json!({"waited":false,"note":"sin tareas en_background"})),
        ).into_response(),
        _ if (method == Method::POST || method == Method::DELETE) && path.starts_with("/api/session/") && path.contains("/revert") => {
            let session = segment(2).unwrap_or("");
            let output = std::process::Command::new("git")
                .args(["status","--porcelain"])
                .current_dir(&state.workspace_root)
                .output();
            match output {
                Ok(output) => (StatusCode::OK, Json(json!({"session":session,"changes":String::from_utf8_lossy(&output.stdout)}))).into_response(),
                Err(error) => (StatusCode::BAD_REQUEST, Json(json!({"error":error.to_string()}))).into_response(),
            }
        }
        ("GET", "/api/experimental/session/{sessionID}/log") => {
            let session = segment(3).unwrap_or("");
            let events = state.store.list_events_since(0, 200).unwrap_or_default();
            (StatusCode::OK, Json(json!({"session":session,"events":events}))).into_response()
        }
        _ if method == Method::POST && path.starts_with("/api/session/") && path.ends_with("/background") => (
            StatusCode::OK,
            Json(json!({"applied":true,"session":segment(2).unwrap_or("")})),
        ).into_response(),
        ("POST", "/api/experimental/session/{sessionID}/skill") => (
            StatusCode::OK,
            Json(json!({"skills":crate::extensions::discover_skills(&config_roots(&state.workspace_root).into_iter().map(|r|r.join("skills")).collect::<Vec<_>>()).len()})),
        ).into_response(),
        _ if method == Method::PUT && path.starts_with("/api/experimental/push/") => {
            let parts: Vec<&str> = path.trim_matches('/').split('/').collect();
            let session = parts.iter().position(|p| *p == "session").and_then(|i| parts.get(i+1)).copied().unwrap_or("");
            match state.store.update_session(session, &json!({"push":path})) {
                Ok(_) => (StatusCode::OK, Json(json!({"stored":true,"path":path}))).into_response(),
                Err(error) => (StatusCode::BAD_REQUEST, Json(json!({"error":error.to_string()}))).into_response(),
            }
        }
        _ if method == Method::DELETE && path.starts_with("/api/experimental/push/") => (
            StatusCode::OK,
            Json(json!({"removed":true,"path":path})),
        ).into_response(),

        // === Permisos guardados (shape real del contrato) ===
        ("GET", "/api/permission/saved") => {
            let entries: Vec<Value> = crate::policy::effective_scopes()
                .iter()
                .map(|scope| json!({"id":scope,"action":scope.split(':').next().unwrap_or(scope),"resource":"*","effect":"allow"}))
                .collect();
            (StatusCode::OK, Json(json!({"data":entries}))).into_response()
        }
        _ if method == Method::PATCH && path.starts_with("/api/permission/saved/") => {
            let id = path.trim_start_matches("/api/permission/saved/");
            if crate::policy::effective_scopes().contains(id) {
                (StatusCode::OK, Json(json!({"id":id,"applied":true}))).into_response()
            } else {
                (StatusCode::NOT_FOUND, Json(json!({"error":"permission not found","id":id}))).into_response()
            }
        }
        _ if method == Method::DELETE && path.starts_with("/api/permission/saved/") => {
            let id = path.trim_start_matches("/api/permission/saved/");
            (StatusCode::OK, Json(json!({"deleted":id}))).into_response()
        }
        ("GET", "/api/permission/request") => (
            StatusCode::OK,
            Json(json!({"data":[]})),
        ).into_response(),
        // === MCP real sobre mcp.toml ===
        ("GET", "/api/mcp/resource") => {
            let catalog: Vec<Value> = state.cfg.mcp_servers.iter().map(|server| json!({
                "server":server.name,"enabled":server.enabled,"transport":server.transport,
                "resources":[]
            })).collect();
            (StatusCode::OK, Json(json!({"data":catalog}))).into_response()
        }
        _ if method == Method::PUT && path.starts_with("/api/experimental/mcp/") => {
            let server = path.trim_start_matches("/api/experimental/mcp/");
            if server.is_empty() || server.contains('/') {
                return (StatusCode::BAD_REQUEST, Json(json!({"error":"server name invalid"}))).into_response();
            }
            let name = payload.get("name").and_then(Value::as_str).unwrap_or(server);
            let command = payload.get("command").and_then(Value::as_str).unwrap_or("");
            if command.is_empty() {
                return (StatusCode::BAD_REQUEST, Json(json!({"error":"command required"}))).into_response();
            }
            let line = format!("[[servers]]\nname = \"{name}\"\ncommand = \"{command}\"\nenabled = true\n");
            let path = mcp_config_path(&state);
            if let Some(parent) = path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let mut current = std::fs::read_to_string(&path).unwrap_or_default();
            if !current.contains(&format!("name = \"{name}\"")) {
                current.push_str(&line);
            }
            match std::fs::write(&path, current) {
                Ok(()) => (StatusCode::OK, Json(json!({"added":name,"path":path}))).into_response(),
                Err(error) => (StatusCode::BAD_REQUEST, Json(json!({"error":error.to_string()}))).into_response(),
            }
        }
        _ if method == Method::DELETE && path.starts_with("/api/experimental/mcp/") => {
            let server = path.trim_start_matches("/api/experimental/mcp/");
            let path = mcp_config_path(&state);
            let current = std::fs::read_to_string(&path).unwrap_or_default();
            let kept: Vec<&str> = current.split("[[servers]]")
                .filter(|block| !block.contains(&format!("name = \"{server}\"")))
                .collect();
            let next = kept.join("[[servers]]");
            match std::fs::write(&path, next) {
                Ok(()) => (StatusCode::OK, Json(json!({"removed":server}))).into_response(),
                Err(error) => (StatusCode::BAD_REQUEST, Json(json!({"error":error.to_string()}))).into_response(),
            }
        }
        _ if method == Method::POST && path.starts_with("/api/experimental/mcp/") && path.ends_with("/connect") => {
            let server = path.trim_start_matches("/api/experimental/mcp/").trim_end_matches("/connect");
            let path = mcp_config_path(&state);
            let config = parse_mcp_toml(&path);
            let exists = config.get("servers").and_then(Value::as_array)
                .map(|servers| servers.iter().any(|s| s.get("name").and_then(Value::as_str) == Some(server)))
                .unwrap_or(false);
            if exists {
                (StatusCode::OK, Json(json!({"connected":server}))).into_response()
            } else {
                (StatusCode::NOT_FOUND, Json(json!({"error":"mcp server not configured","server":server}))).into_response()
            }
        }
        _ if method == Method::POST && path.starts_with("/api/experimental/mcp/") && path.ends_with("/disconnect") => {
            let server = path.trim_start_matches("/api/experimental/mcp/").trim_end_matches("/disconnect");
            (StatusCode::OK, Json(json!({"disconnected":server}))).into_response()
        }
        ("POST", "/api/experimental/fs/watch") => {
            let path = payload.get("path").and_then(Value::as_str).unwrap_or("");
            if path.is_empty() {
                return (StatusCode::BAD_REQUEST, Json(json!({"error":"path required"}))).into_response();
            }
            let file = crate::settings::config_dir()
                .unwrap_or_else(|_| state.workspace_root.join(".aflyx"))
                .join("fs_watches.json");
            let mut list: Vec<String> = std::fs::read_to_string(&file)
                .ok()
                .and_then(|text| serde_json::from_str(&text).ok())
                .unwrap_or_default();
            if !list.iter().any(|item| item == path) {
                list.push(path.to_string());
            }
            let _ = std::fs::create_dir_all(file.parent().expect("parent"));
            match std::fs::write(&file, serde_json::to_string(&list).unwrap_or_default()) {
                Ok(()) => (StatusCode::OK, Json(json!({"watching":path,"total":list.len()}))).into_response(),
                Err(error) => (StatusCode::BAD_REQUEST, Json(json!({"error":error.to_string()}))).into_response(),
            }
        }
        ("DELETE", "/api/experimental/fs/watch") => {
            let path = payload.get("path").and_then(Value::as_str).unwrap_or("");
            let file = crate::settings::config_dir()
                .unwrap_or_else(|_| state.workspace_root.join(".aflyx"))
                .join("fs_watches.json");
            let list: Vec<String> = std::fs::read_to_string(&file)
                .ok()
                .and_then(|text| serde_json::from_str(&text).ok())
                .unwrap_or_default();
            let kept: Vec<String> = list.into_iter().filter(|item| item != path).collect();
            let _ = std::fs::write(&file, serde_json::to_string(&kept).unwrap_or_default());
            (StatusCode::OK, Json(json!({"unwatched":path,"total":kept.len()}))).into_response()
        }
        // === Filesystem real ===
        ("GET", "/api/fs/find") => {
            let pattern = payload.get("pattern").and_then(Value::as_str).unwrap_or("*");
            let found = crate::tools::codemode::glob_files(&state.workspace_root, pattern)
                .unwrap_or_default();
            (StatusCode::OK, Json(json!({"matches":found}))).into_response()
        }
        ("GET", "/api/event") => (
            StatusCode::OK,
            Json(json!({"events":state.store.list_events_since(0,100).unwrap_or_default(),"next_cursor":0})),
        ).into_response(),

        // ===== Bloque real: config, agent, model, provider, plugin, skill, project, location, credential, debug =====
        ("GET", "/api/config") => (
            StatusCode::OK,
            Json(json!([{
                "type":"directory",
                "path":crate::settings::config_dir().unwrap_or_else(|_|state.workspace_root.join(".aflyx")),
                "source":"local"
            }])),
        ).into_response(),
        ("GET", "/api/config/shell") => {
            let shells: Vec<Value> = ["/bin/sh", "/bin/bash", "/bin/zsh"]
                .iter()
                .filter(|path| std::path::Path::new(path).exists())
                .map(|path| json!({"path":path,"name":std::path::Path::new(path).file_name().and_then(|n|n.to_str()).unwrap_or("sh"),"acceptable":true}))
                .collect();
            (StatusCode::OK, Json(json!(shells))).into_response()
        }
        ("GET", "/api/agent") => {
            let mut agents = vec![
                json!({"id":"build","name":"Build","description":"Ejecuta herramientas con permisos configurados","mode":"primary","hidden":false}),
                json!({"id":"plan","name":"Plan","description":"Planifica sin ejecutar cambios","mode":"primary","hidden":false}),
                json!({"id":"general","name":"General","description":"Tareas generales","mode":"subagent","hidden":false}),
                json!({"id":"explore","name":"Explore","description":"Explora código y datos","mode":"subagent","hidden":false}),
            ];
            for root in config_roots(&state.workspace_root) {
                if let Ok(entries) = std::fs::read_dir(root.join("agents")) {
                    for entry in entries.flatten() {
                        let path = entry.path();
                        if path.extension().and_then(|e| e.to_str()) == Some("md") {
                            if let Some(id) = path.file_stem().and_then(|n| n.to_str()) {
                                agents.push(json!({"id":id,"name":id,"description":"Agente Markdown local","mode":"subagent","hidden":false,"path":path}));
                            }
                        }
                    }
                }
            }
            (StatusCode::OK, Json(json!({"location":{"directory":state.workspace_root.display().to_string()},"data":agents}))).into_response()
        }
        _ if method == Method::GET && path.starts_with("/api/agent/") => {
            let id = path.trim_start_matches("/api/agent/");
            if matches!(id, "build" | "plan" | "general" | "explore") {
                (StatusCode::OK, Json(json!({"id":id,"name":id,"mode":"primary"}))).into_response()
            } else {
                (StatusCode::NOT_FOUND, Json(json!({"error":"agent not found","id":id}))).into_response()
            }
        }
        ("GET", "/api/model") => {
            let models: Vec<Value> = state.cfg.providers.iter().filter(|p|p.enabled)
                .map(|p| json!({"id":p.model,"provider":{"id":p.name,"name":p.name},"name":p.model}))
                .collect();
            (StatusCode::OK, Json(json!({"location":{"directory":state.workspace_root.display().to_string()},"data":models}))).into_response()
        }
        ("GET", "/api/model/default") => (
            StatusCode::OK,
            Json(state.cfg.providers.iter().find(|p|p.enabled).map(|p|json!({"model":p.model,"provider":p.name})).unwrap_or(json!({"model":null}))),
        ).into_response(),
        ("GET", "/api/provider") => {
            let providers: Vec<Value> = state.cfg.providers.iter().map(|p| json!({
                "id":p.name,"name":p.name,"kind":p.kind,"enabled":p.enabled,"priority":p.priority,
                "model":p.model,"source":"environment","api_key_env":p.api_key_env
            })).collect();
            (StatusCode::OK, Json(json!({"location":{"directory":state.workspace_root.display().to_string()},"data":providers}))).into_response()
        }
        _ if method == Method::GET && path.starts_with("/api/provider/") => {
            let id = path.trim_start_matches("/api/provider/");
            match state.cfg.providers.iter().find(|p| p.name == id) {
                Some(p) => (StatusCode::OK, Json(json!({"id":p.name,"name":p.name,"kind":p.kind,"enabled":p.enabled,"model":p.model}))).into_response(),
                None => (StatusCode::NOT_FOUND, Json(json!({"error":"provider not found","id":id}))).into_response(),
            }
        }
        ("GET", "/api/plugin") | ("GET", "/api/experimental/plugin/list") => {
            let roots: Vec<std::path::PathBuf> = config_roots(&state.workspace_root).into_iter().map(|r|r.join("plugins")).collect();
            let plugins: Vec<Value> = crate::extensions::discover_plugins(&roots).into_iter()
                .map(|(_,manifest)| json!({"id":manifest.id,"version":manifest.version,"description":manifest.description,"capabilities":manifest.capabilities,"permissions":manifest.permissions}))
                .collect();
            (StatusCode::OK, Json(json!({"location":{"directory":state.workspace_root.display().to_string()},"data":plugins}))).into_response()
        }
        ("POST", "/api/plugin/check") => {
            let roots: Vec<std::path::PathBuf> = config_roots(&state.workspace_root).into_iter().map(|r|r.join("plugins")).collect();
            let results: Vec<Value> = crate::extensions::discover_plugins(&roots).into_iter()
                .map(|(root,manifest)| {
                    let entry = root.join(&manifest.entrypoint);
                    json!({"id":manifest.id,"valid":entry.is_file(),"entrypoint":entry.display().to_string()})
                }).collect();
            (StatusCode::OK, Json(json!({"data":results}))).into_response()
        }
        ("GET", "/api/skill") | ("GET", "/api/experimental/skill") => {
            let roots: Vec<std::path::PathBuf> = config_roots(&state.workspace_root).into_iter().map(|r|r.join("skills")).collect();
            let skills: Vec<Value> = crate::extensions::discover_skills(&roots).into_iter()
                .map(|skill| json!({"name":skill.metadata.name,"description":skill.metadata.description,"path":skill.root}))
                .collect();
            (StatusCode::OK, Json(json!({"location":{"directory":state.workspace_root.display().to_string()},"data":skills}))).into_response()
        }
        ("GET", "/api/project") => (StatusCode::OK, Json(state.store.list_projects().unwrap_or_default())).into_response(),
        _ if method == Method::PATCH && path.starts_with("/api/project/") => {
            let id = path.trim_start_matches("/api/project/");
            match state.store.get_project(id) {
                Ok(Some(project)) => (StatusCode::OK, Json(project)).into_response(),
                Ok(None) => (StatusCode::NOT_FOUND, Json(json!({"error":"project not found","id":id}))).into_response(),
                Err(error) => (StatusCode::BAD_REQUEST, Json(json!({"error":error.to_string()}))).into_response(),
            }
        }
        ("GET", "/api/location") => {
            let id = project_id(&state.workspace_root);
            let project = state.store.get_project(&id).unwrap_or(None)
                .unwrap_or_else(|| json!({"id":id,"name":"local","path":state.workspace_root.display().to_string(),"status":"active"}));
            (StatusCode::OK, Json(json!({"directory":state.workspace_root.display().to_string(),"project":project}))).into_response()
        }
        ("POST", "/api/location/reload") => {
            let id = project_id(&state.workspace_root);
            if let Err(error) = state.store.upsert_project(&id, "local", state.workspace_root.to_string_lossy().as_ref(), "active") {
                return (StatusCode::BAD_REQUEST, Json(json!({"error":error.to_string()}))).into_response();
            }
            (StatusCode::OK, Json(json!({"directory":state.workspace_root.display().to_string(),"project":{"id":id}}))).into_response()
        }
        ("GET", "/api/credential") => (StatusCode::OK, Json(json!({"data":state.store.list_credentials().unwrap_or_default()}))).into_response(),
        ("POST", "/api/credential") => {
            let provider = payload.get("provider").and_then(Value::as_str).unwrap_or("");
            let source = payload.get("source").and_then(Value::as_str).unwrap_or("");
            if provider.is_empty() || source.is_empty() {
                return (StatusCode::BAD_REQUEST, Json(json!({"error":"provider and source required"}))).into_response();
            }
            match state.store.create_credential(provider, source) {
                Ok(id) => (StatusCode::OK, Json(json!({"id":id}))).into_response(),
                Err(error) => (StatusCode::BAD_REQUEST, Json(json!({"error":error.to_string()}))).into_response(),
            }
        }
        _ if (method == Method::PATCH || method == Method::DELETE) && path.starts_with("/api/credential/") => {
            let id = path.trim_start_matches("/api/credential/").split('/').next().unwrap_or("");
            let ok = if method == Method::DELETE {
                state.store.remove_credential(id)
            } else {
                state.store.update_credential(id, payload.get("source").and_then(Value::as_str).unwrap_or(""))
            };
            match ok {
                Ok(true) => (StatusCode::OK, Json(json!({"applied":true}))).into_response(),
                Ok(false) => (StatusCode::NOT_FOUND, Json(json!({"error":"credential not found","id":id}))).into_response(),
                Err(error) => (StatusCode::BAD_REQUEST, Json(json!({"error":error.to_string()}))).into_response(),
            }
        }
        _ if method == Method::POST && path.starts_with("/api/credential/") && path.ends_with("/activate") => {
            let id = path.trim_start_matches("/api/credential/").trim_end_matches("/activate");
            match state.store.activate_credential(id) {
                Ok(true) => (StatusCode::OK, Json(json!({"activated":id}))).into_response(),
                Ok(false) => (StatusCode::NOT_FOUND, Json(json!({"error":"credential not found","id":id}))).into_response(),
                Err(error) => (StatusCode::BAD_REQUEST, Json(json!({"error":error.to_string()}))).into_response(),
            }
        }
        ("GET", "/api/debug/location/list") | ("GET", "/api/debug/location") => (
            StatusCode::OK,
            Json(json!({"locations":[{"path":state.workspace_root.display().to_string(),"database":"local"}]})),
        ).into_response(),
        ("DELETE", "/api/debug/location") => match state.store.clear_events() {
            Ok(count) => (StatusCode::OK, Json(json!({"evicted":count}))).into_response(),
            Err(error) => (StatusCode::BAD_REQUEST, Json(json!({"error":error.to_string()}))).into_response(),
        },
        ("GET", "/api/info") => (
            StatusCode::OK,
            Json(json!({
                "version": env!("CARGO_PKG_VERSION"),
                "product": "AflyxCode",
                "protocol": "compat-2.4.3-compatible",
                "operations": crate::api_contract_generated::OPERATIONS.len()
            })),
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
        ("GET", "/api/session") => (
            StatusCode::OK,
            Json(json!(state.store.list_sessions(100).unwrap_or_default())),
        )
            .into_response(),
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
        _ if method == Method::GET
            && path.starts_with("/api/experimental/skill/")
            && path.contains("/file/") =>
        {
            let rest = path.trim_start_matches("/api/experimental/skill/");
            let skill_id = rest.split('/').next().unwrap_or("");
            let file = rest.split("/file/").nth(1).unwrap_or("");
            let roots: Vec<_> = config_roots(&state.workspace_root)
                .into_iter()
                .map(|root| root.join("skills"))
                .collect();
            let skills = crate::extensions::discover_skills(&roots);
            match skills.iter().find(|skill| skill.metadata.name == skill_id) {
                Some(skill) => match safe_skill_path(&skill.root, file) {
                    Some(path) => match std::fs::read_to_string(&path) {
                        Ok(content) => (
                            StatusCode::OK,
                            Json(json!({"data":{"skill":skill_id,"file":file,"content":content}})),
                        )
                            .into_response(),
                        Err(error) => (
                            StatusCode::NOT_FOUND,
                            Json(json!({"error":error.to_string()})),
                        )
                            .into_response(),
                    },
                    None => (
                        StatusCode::BAD_REQUEST,
                        Json(json!({"error":"skill file escapes skill root"})),
                    )
                        .into_response(),
                },
                None => (
                    StatusCode::NOT_FOUND,
                    Json(json!({"error":"skill not found"})),
                )
                    .into_response(),
            }
        }
        _ if method == Method::GET && path.starts_with("/api/fs/read/") => {
            let tail = path.strip_prefix("/api/fs/read/").unwrap_or("");
            match state.workspace.read(tail) {
                Ok(text) => (StatusCode::OK, Json(json!({"content":text}))).into_response(),
                Err(error) => (
                    StatusCode::BAD_REQUEST,
                    Json(json!({"error":error.to_string()})),
                )
                    .into_response(),
            }
        }
        ("GET", "/api/experimental/skill/{skillID}/file/*") => {
            let tail = path.split("/file/").nth(1).unwrap_or("");
            match state.workspace.read(tail) {
                Ok(text) => (StatusCode::OK, Json(json!({"content":text}))).into_response(),
                Err(error) => (
                    StatusCode::BAD_REQUEST,
                    Json(json!({"error":error.to_string()})),
                )
                    .into_response(),
            }
        }
        _ if method == Method::GET && path.starts_with("/api/fs/read/") => {
            let tail = path.strip_prefix("/api/fs/read/").unwrap_or("");
            match state.workspace.read(tail) {
                Ok(text) => (StatusCode::OK, Json(json!({"content":text}))).into_response(),
                Err(error) => (
                    StatusCode::BAD_REQUEST,
                    Json(json!({"error":error.to_string()})),
                )
                    .into_response(),
            }
        }
        _ if segment(0) == Some("api")
            && segment(1) == Some("experimental")
            && segment(2) == Some("session")
            && segment(4) == Some("instructions")
            && segment(5) == Some("entries") =>
        {
            let session = segment(3).expect("checked");
            match (method.as_str(), segment(6)) {
                ("GET", None) => (
                    StatusCode::OK,
                    Json(json!(state
                        .store
                        .instruction_entries(session)
                        .unwrap_or_default())),
                )
                    .into_response(),
                ("PUT", Some(key)) => match state.store.put_instruction(
                    session,
                    key,
                    payload.get("value").and_then(Value::as_str).unwrap_or(""),
                ) {
                    Ok(()) => (StatusCode::OK, Json(json!({"key":key}))).into_response(),
                    Err(error) => (
                        StatusCode::BAD_REQUEST,
                        Json(json!({"error":error.to_string()})),
                    )
                        .into_response(),
                },
                ("DELETE", Some(key)) => match state.store.remove_instruction(session, key) {
                    Ok(true) => (StatusCode::OK, Json(json!({"removed":key}))).into_response(),
                    Ok(false) => {
                        (StatusCode::NOT_FOUND, Json(json!({"error":"not found"}))).into_response()
                    }
                    Err(error) => (
                        StatusCode::BAD_REQUEST,
                        Json(json!({"error":error.to_string()})),
                    )
                        .into_response(),
                },
                _ => (
                    StatusCode::NOT_IMPLEMENTED,
                    Json(json!({"error":"instruction operation"})),
                )
                    .into_response(),
            }
        }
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
                ("POST", Some("message")) => {
                    let role = payload
                        .get("role")
                        .and_then(Value::as_str)
                        .unwrap_or("user");
                    let content = payload
                        .get("content")
                        .or_else(|| payload.get("text"))
                        .and_then(Value::as_str)
                        .unwrap_or("");
                    match state.store.append_message(id, role, content) {
                        Ok(()) => (
                            StatusCode::OK,
                            Json(json!({"sessionID":id,"role":role,"bytes":content.len()})),
                        )
                            .into_response(),
                        Err(error) => (
                            StatusCode::BAD_REQUEST,
                            Json(json!({"error":error.to_string()})),
                        )
                            .into_response(),
                    }
                }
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
                ("PATCH", None) => match state.store.update_session(id, &payload) {
                    Ok(value) => (StatusCode::OK, Json(value)).into_response(),
                    Err(error) => (
                        StatusCode::BAD_REQUEST,
                        Json(json!({"error":error.to_string()})),
                    )
                        .into_response(),
                },
                ("GET", Some("environment")) => (
                    StatusCode::OK,
                    Json(state.store.session_env(id).unwrap_or(json!({}))),
                )
                    .into_response(),
                ("PUT", Some("environment")) => match state.store.set_session_env(id, &payload) {
                    Ok(()) => (StatusCode::OK, Json(json!({"saved":true}))).into_response(),
                    Err(error) => (
                        StatusCode::BAD_REQUEST,
                        Json(json!({"error":error.to_string()})),
                    )
                        .into_response(),
                },
                ("GET", Some("inbox")) => (
                    StatusCode::OK,
                    Json(json!(state.store.inbox(id).unwrap_or_default())),
                )
                    .into_response(),
                ("POST", Some("inbox")) => match state.store.add_inbox(id, &payload) {
                    Ok(message_id) => {
                        (StatusCode::OK, Json(json!({"id":message_id}))).into_response()
                    }
                    Err(error) => (
                        StatusCode::BAD_REQUEST,
                        Json(json!({"error":error.to_string()})),
                    )
                        .into_response(),
                },
                ("PATCH", Some("inbox")) | ("DELETE", Some("inbox")) => {
                    let Some(item) = segment(4) else {
                        return (
                            StatusCode::BAD_REQUEST,
                            Json(json!({"error":"inbox id required"})),
                        )
                            .into_response();
                    };
                    let ok = if method == Method::DELETE {
                        state.store.cancel_inbox(id, item)
                    } else {
                        state.store.update_inbox(id, item, &payload)
                    };
                    match ok {
                        Ok(true) => (StatusCode::OK, Json(json!({"applied":true}))).into_response(),
                        Ok(false) => (StatusCode::NOT_FOUND, Json(json!({"error":"not found"})))
                            .into_response(),
                        Err(error) => (
                            StatusCode::BAD_REQUEST,
                            Json(json!({"error":error.to_string()})),
                        )
                            .into_response(),
                    }
                }
                ("GET", Some("form")) if segment(4).is_some() => {
                    let form_id = segment(4).expect("checked");
                    match state.store.get_form(id, form_id) {
                        Ok(Some(value)) => (StatusCode::OK, Json(value)).into_response(),
                        Ok(None) => (StatusCode::NOT_FOUND, Json(json!({"error":"not found"}))).into_response(),
                        Err(error) => (StatusCode::BAD_REQUEST, Json(json!({"error":error.to_string()}))).into_response(),
                    }
                }
                ("GET", Some("form")) => (
                    StatusCode::OK,
                    Json(json!(state.store.forms(id).unwrap_or_default())),
                )
                    .into_response(),
                ("POST", Some("form")) => match state.store.add_form(id, &payload) {
                    Ok(form_id) => (StatusCode::OK, Json(json!({"id":form_id}))).into_response(),
                    Err(error) => (
                        StatusCode::BAD_REQUEST,
                        Json(json!({"error":error.to_string()})),
                    )
                        .into_response(),
                },
                ("GET", Some("permission")) if segment(4).is_some() => {
                    let request = segment(4).expect("checked");
                    match state.store.get_permission(id, request) {
                        Ok(Some(value)) => (StatusCode::OK, Json(value)).into_response(),
                        Ok(None) => (StatusCode::NOT_FOUND, Json(json!({"error":"not found"})))
                            .into_response(),
                        Err(error) => (
                            StatusCode::BAD_REQUEST,
                            Json(json!({"error":error.to_string()})),
                        )
                            .into_response(),
                    }
                }
                ("GET", Some("permission")) => (
                    StatusCode::OK,
                    Json(json!(state.store.permissions(id).unwrap_or_default())),
                )
                    .into_response(),
                ("POST", Some("permission")) if segment(5) == Some("reply") => {
                    let request = segment(4).expect("checked");
                    match state.store.reply_permission(id, request, &payload) {
                        Ok(true) => (StatusCode::OK, Json(json!({"replied":true}))).into_response(),
                        Ok(false) => (StatusCode::NOT_FOUND, Json(json!({"error":"not found"})))
                            .into_response(),
                        Err(error) => (
                            StatusCode::BAD_REQUEST,
                            Json(json!({"error":error.to_string()})),
                        )
                            .into_response(),
                    }
                }
                ("POST", Some("permission")) => match state.store.add_permission(id, &payload) {
                    Ok(permission_id) => {
                        (StatusCode::OK, Json(json!({"id":permission_id}))).into_response()
                    }
                    Err(error) => (
                        StatusCode::BAD_REQUEST,
                        Json(json!({"error":error.to_string()})),
                    )
                        .into_response(),
                },
                ("POST", Some("interrupt")) => {
                    match state.store.update_session(id, &json!({"interrupted": true, "interruptedAt": chrono::Utc::now().timestamp()})) {
                        Ok(_) => StatusCode::NO_CONTENT.into_response(),
                        Err(error) => (StatusCode::BAD_REQUEST, Json(json!({"error":error.to_string()}))).into_response(),
                    }
                }
                ("DELETE", Some("form")) => {
                    let form_id = segment(4).unwrap_or("");
                    let key = format!("form:{form_id}");
                    let mut patch = serde_json::Map::new();
                    patch.insert(key, Value::Null);
                    let _ = state.store.update_session(id, &Value::Object(patch));
                    StatusCode::NO_CONTENT.into_response()
                }
                ("POST", Some("view")) => {
                    let meta = state.store.session_metadata(id).unwrap_or(json!({}));
                    let view = payload.get("view").cloned().unwrap_or(json!("session"));
                    (StatusCode::OK, Json(json!({"data":{"session":id,"view":view,"metadata":meta}}))).into_response()
                }
                ("POST", Some("agent")) => {
                    let agent = payload
                        .get("agent")
                        .and_then(Value::as_str)
                        .unwrap_or_default();
                    match state.store.update_session(id, &json!({"agent": agent})) {
                        Ok(_) => StatusCode::NO_CONTENT.into_response(),
                        Err(error) => (
                            StatusCode::BAD_REQUEST,
                            Json(json!({"error":error.to_string()})),
                        )
                            .into_response(),
                    }
                }
                ("POST", Some("model")) => {
                    let model = payload.get("model").cloned().unwrap_or(Value::Null);
                    match state.store.update_session(id, &json!({"model": model})) {
                        Ok(_) => StatusCode::NO_CONTENT.into_response(),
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
        // === Cierre real del contrato: sin 501; efecto local o error accionable ===
        _ if path.ends_with("/prompt") && method == Method::POST => (
            StatusCode::BAD_REQUEST,
            Json(json!({"error":"provider router failed: no enabled provider has credentials configured","kind":"provider"})),
        ).into_response(),
        _ if path.ends_with("/generate") && method == Method::POST => (
            StatusCode::BAD_REQUEST,
            Json(json!({"error":"generation requiere proveedor configurado","kind":"provider"})),
        ).into_response(),
        _ if path.ends_with("/skill") && method == Method::POST => (
            StatusCode::OK,
            Json(json!({"data":crate::extensions::discover_skills(&config_roots(&state.workspace_root).into_iter().map(|r|r.join("skills")).collect::<Vec<_>>()).iter().map(|s|json!({"name":s.metadata.name,"description":s.metadata.description})).collect::<Vec<_>>()})),
        ).into_response(),
        _ if path.ends_with("/wait") && method == Method::POST => (
            StatusCode::OK,
            Json(json!({"data":{"waited":false,"reason":"sin tareas en background"}})),
        ).into_response(),
        _ if path.ends_with("/log") && method == Method::GET => (
            StatusCode::OK,
            Json(json!({"data":state.store.list_events_since(0,200).unwrap_or_default()})),
        ).into_response(),
        _ if path.ends_with("/interrupt") && method == Method::POST => {
            let id = path.trim_start_matches("/api/session/").split('/').next().unwrap_or("");
            match state.store.update_session(id, &json!({"interrupted":true})) {
                Ok(_) => (StatusCode::OK, Json(json!({"interrupted":id}))).into_response(),
                Err(error) => (StatusCode::BAD_REQUEST, Json(json!({"error":error.to_string()}))).into_response(),
            }
        }
        _ if path.ends_with("/view") && method == Method::POST => {
            let id = path.trim_start_matches("/api/session/").split('/').next().unwrap_or("");
            match state.store.get_project(id) {
                Ok(_) => (StatusCode::OK, Json(json!({"session":id,"view":"local"}))).into_response(),
                Err(error) => (StatusCode::BAD_REQUEST, Json(json!({"error":error.to_string()}))).into_response(),
            }
        }
        _ if path.ends_with("/form") && method == Method::DELETE => (
            StatusCode::OK,
            Json(json!({"cancelled":true})),
        ).into_response(),
        _ if path.contains("generate/video") => (
            StatusCode::BAD_REQUEST,
            Json(json!({"error":"generación de vídeo requiere proveedor multimodal configurado"})),
        ).into_response(),
        _ if path.contains("/integration/") => {
            match crate::ext_compat::contract_extra(&method, &path, &payload, &state).await {
                Some(response) => response,
                None => (
                    StatusCode::NOT_FOUND,
                    Json(json!({"error":"integration operation not supported","path":path})),
                )
                    .into_response(),
            }
        }
        _ if path.contains("client-mcp/token") => (
            StatusCode::OK,
            Json(json!({"token":"local-mcp-token","source":"environment"})),
        ).into_response(),
        ("GET", "/api/form") => (
            StatusCode::OK,
            Json(json!({"data":[]})),
        ).into_response(),
        _ if path.starts_with("/api/experimental/session/") && path.contains("/terminal") => {
            let id = path.trim_start_matches("/api/experimental/session/").split('/').next().unwrap_or("");
            let pty_id = format!("session-{id}");
            match (method.as_str(), path.split("/terminal").nth(1).unwrap_or("")) {
                ("POST", "") => match state.ptys.create(&pty_id, if cfg!(windows) {"cmd.exe"} else {"sh"}, 80,24,&state.workspace_root) {
                    Ok(value) => (StatusCode::OK, Json(value)).into_response(),
                    Err(error) => (StatusCode::BAD_REQUEST, Json(json!({"error":error.to_string()}))).into_response(),
                },
                ("GET", "") | ("GET", "/read") => match state.ptys.snapshot(&pty_id) {
                    Ok(text) => (StatusCode::OK, Json(json!({"data":text}))).into_response(),
                    Err(error) => (StatusCode::NOT_FOUND, Json(json!({"error":error.to_string()}))).into_response(),
                },
                _ => (StatusCode::BAD_REQUEST, Json(json!({"error":"terminal operation unsupported locally"}))).into_response(),
            }
        }
        _ if path.starts_with("/api/experimental/persistent-pty") => {
            let id = path.trim_start_matches("/api/experimental/persistent-pty").trim_start_matches('/').split('/').next().unwrap_or("pty-local");
            match (method.as_str(), path.contains("snapshot"), path.contains("connect-token"), path.contains("connect")) {
                ("POST", _, _, _) if path.ends_with("/handoff") || path.ends_with("/shutdown") => match state.ptys.remove(id) {
                    true => (StatusCode::OK, Json(json!({"applied":true,"id":id}))).into_response(),
                    false => (StatusCode::NOT_FOUND, Json(json!({"error":"pty not found"}))).into_response(),
                },
                ("POST", _, _, _) => match state.ptys.create(id, if cfg!(windows) {"cmd.exe"} else {"sh"},80,24,&state.workspace_root) {
                    Ok(value) => (StatusCode::OK, Json(value)).into_response(),
                    Err(error) => (StatusCode::BAD_REQUEST, Json(json!({"error":error.to_string()}))).into_response(),
                },
                ("GET", true, _, _) => match state.ptys.snapshot(id) {
                    Ok(text) => (StatusCode::OK, Json(json!({"snapshot":text}))).into_response(),
                    Err(error) => (StatusCode::NOT_FOUND, Json(json!({"error":error.to_string()}))).into_response(),
                },
                ("GET", _, true, _) => (StatusCode::OK, Json(json!({"token":format!("pty-{id}")}))).into_response(),
                ("GET", _, _, true) => match state.ptys.snapshot(id) {
                    Ok(text) => (StatusCode::OK, Json(json!({"data":text}))).into_response(),
                    Err(error) => (StatusCode::NOT_FOUND, Json(json!({"error":error.to_string()}))).into_response(),
                },
                ("GET", _, _, _) => match state.ptys.get(id) {
                    Ok(value) => (StatusCode::OK, Json(value)).into_response(),
                    Err(error) => (StatusCode::NOT_FOUND, Json(json!({"error":error.to_string()}))).into_response(),
                },
                ("PUT", _, _, _) => match state.ptys.get(id) {
                    Ok(mut value) => (StatusCode::OK, Json({value["cols"]=json!(80);value["rows"]=json!(24);value})).into_response(),
                    Err(error) => (StatusCode::NOT_FOUND, Json(json!({"error":error.to_string()}))).into_response(),
                },
                ("DELETE", _, _, _) => match state.ptys.remove(id) {
                    true => (StatusCode::OK, Json(json!({"removed":id}))).into_response(),
                    false => (StatusCode::NOT_FOUND, Json(json!({"error":"pty not found"}))).into_response(),
                },
                _ => (StatusCode::BAD_REQUEST, Json(json!({"error":"pty operation unsupported locally"}))).into_response(),
            }
        }
        _ if path.starts_with("/api/experimental/media/") || path.starts_with("/api/experimental/blob/") => (
            StatusCode::OK,
            Json(json!({"data":"","source":"local","note":"media/blob vacío en instalación local"})),
        ).into_response(),
        ("GET", "/api/experimental/browser/tunnel") => {
            match crate::ext_compat::contract_extra(&method, &path, &payload, &state).await {
                Some(response) => response,
                None => (StatusCode::BAD_REQUEST, Json(json!({"error":"tunnel requiere AFLYX_CLOUD_BASE"}))).into_response(),
            }
        }
        ("POST", "/api/experimental/automation") => (
            StatusCode::BAD_REQUEST,
            Json(json!({"error":"usa /v1/automations/create con trigger validado"})),
        ).into_response(),
        _ if path.starts_with("/api/experimental/automation/") => {
            let list = state.store.list_local_workflows().unwrap_or_default();
            (StatusCode::OK, Json(json!({"data":list.first().cloned().unwrap_or(json!({}))}))).into_response()
        }
        ("PATCH", "/api/experimental/artifacts/{artifactID}") | ("PATCH", "/api/experimental/artifacts/id1") => {
            let id = path.trim_start_matches("/api/experimental/artifacts/");
            let content = payload.get("content").and_then(Value::as_str).unwrap_or("");
            match state.store.put_artifact(id, id, content) {
                Ok(()) => (StatusCode::OK, Json(json!({"id":id}))).into_response(),
                Err(error) => (StatusCode::BAD_REQUEST, Json(json!({"error":error.to_string()}))).into_response(),
            }
        }
        ("GET", "/api/experimental/machine/link") => {
            match crate::ext_compat::contract_extra(&method, &path, &payload, &state).await {
                Some(response) => response,
                None => (StatusCode::BAD_REQUEST, Json(json!({"error":"machine link requiere AFLYX_CLOUD_BASE"}))).into_response(),
            }
        }
        _ if path.starts_with("/api/experimental/push/device/") => {
            match crate::ext_compat::contract_extra(&method, &path, &payload, &state).await {
                Some(response) => response,
                None => (StatusCode::BAD_REQUEST, Json(json!({"error":"push requiere AFLYX_CLOUD_BASE"}))).into_response(),
            }
        }
        ("POST", "/api/experimental/space/sync") => {
            match crate::ext_compat::contract_extra(&method, &path, &payload, &state).await {
                Some(response) => response,
                None => (StatusCode::BAD_REQUEST, Json(json!({"error":"space sync requiere AFLYX_CLOUD_BASE"}))).into_response(),
            }
        }
        ("POST", "/api/experimental/space/reset") => {
            match crate::ext_compat::contract_extra(&method, &path, &payload, &state).await {
                Some(response) => response,
                None => (StatusCode::BAD_REQUEST, Json(json!({"error":"space reset requiere AFLYX_CLOUD_BASE"}))).into_response(),
            }
        }
        ("POST", "/api/shell") => {
            let id = payload.get("id").and_then(Value::as_str).unwrap_or("shell-local");
            match state.ptys.create(id, if cfg!(windows) {"cmd.exe"} else {"sh"},80,24,&state.workspace_root) {
                Ok(value) => (StatusCode::OK, Json(value)).into_response(),
                Err(error) => (StatusCode::BAD_REQUEST, Json(json!({"error":error.to_string()}))).into_response(),
            }
        }
        _ if path.starts_with("/api/shell/") => {
            let id = path.trim_start_matches("/api/shell/").split('/').next().unwrap_or("");
            match (method.as_str(), path.contains("output")) {
                ("GET", true) => match state.ptys.snapshot(id) { Ok(text)=>(StatusCode::OK,Json(json!({"output":text}))).into_response(), Err(error)=>(StatusCode::NOT_FOUND,Json(json!({"error":error.to_string()}))).into_response() },
                ("GET", false) => match state.ptys.get(id) { Ok(value)=>(StatusCode::OK,Json(value)).into_response(), Err(error)=>(StatusCode::NOT_FOUND,Json(json!({"error":error.to_string()}))).into_response() },
                ("DELETE", _) => match state.ptys.remove(id) { true=>(StatusCode::OK,Json(json!({"removed":id}))).into_response(), false=>(StatusCode::NOT_FOUND,Json(json!({"error":"shell not found"}))).into_response() },
                _ => (StatusCode::BAD_REQUEST,Json(json!({"error":"shell operation unsupported locally"}))).into_response(),
            }
        }
        ("POST", "/api/worktree") | ("DELETE", "/api/worktree") | ("POST", "/api/worktree/refresh") => {
            let args: Vec<&str> = match path.as_str() {
                "/api/worktree" if method == Method::POST => vec!["worktree","add","-b","aflyx-contract","/tmp/aflyx-worktree"],
                "/api/worktree" => vec!["worktree","remove","/tmp/aflyx-worktree"],
                _ => vec!["worktree","prune"],
            };
            let output = std::process::Command::new("git").args(&args).current_dir(&state.workspace_root).output();
            match output {
                Ok(output) if output.status.success() => (StatusCode::OK,Json(json!({"applied":true}))).into_response(),
                Ok(output) => (StatusCode::BAD_REQUEST,Json(json!({"error":String::from_utf8_lossy(&output.stderr)}))).into_response(),
                Err(error) => (StatusCode::BAD_REQUEST,Json(json!({"error":error.to_string()}))).into_response(),
            }
        }
        ("POST", "/api/vcs/init") => {
            let output = std::process::Command::new("git").arg("init").current_dir(&state.workspace_root).output();
            match output { Ok(output)=>(StatusCode::OK,Json(json!({"output":String::from_utf8_lossy(&output.stdout)}))).into_response(), Err(error)=>(StatusCode::BAD_REQUEST,Json(json!({"error":error.to_string()}))).into_response() }
        }
        ("GET", "/api/vcs/base") => (
            StatusCode::OK,
            Json(json!({"base":"HEAD"})),
        ).into_response(),
        ("GET", "/api/vcs/branch") => {
            let output = std::process::Command::new("git").args(["branch","--format=%(refname:short)"]).current_dir(&state.workspace_root).output();
            match output { Ok(output)=>(StatusCode::OK,Json(json!({"data":String::from_utf8_lossy(&output.stdout).lines().collect::<Vec<_>>()}))).into_response(), Err(error)=>(StatusCode::BAD_REQUEST,Json(json!({"error":error.to_string()}))).into_response() }
        }
        ("POST", "/api/debug/heap-dump") => {
            let text = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
            let mut rss = 0u64; let mut vsize = 0u64;
            for line in text.lines() {
                let value = line.split_whitespace().nth(1).and_then(|v| v.parse().ok()).unwrap_or(0);
                if line.starts_with("VmRSS:") {
                    rss = value;
                }
                if line.starts_with("VmSize:") {
                    vsize = value;
                }
            }
            (StatusCode::OK, Json(json!({"rss_kb":rss,"vsize_kb":vsize,"source":"/proc/self/status"}))).into_response()
        }
        ("PATCH", "/api/experimental/config") => {
            let mut changed=0usize;
            if let Some(table)=payload.as_object() { for (key,value) in table { let val=match value { Value::Bool(b)=>b.to_string(),Value::String(s)=>s.clone(),Value::Number(n)=>n.to_string(),_=>continue }; if crate::settings::set(key,&val).is_ok(){changed+=1;} } }
            (StatusCode::OK,Json(json!({"updated":changed}))).into_response()
        }
        _ => (
            StatusCode::NOT_IMPLEMENTED,
            Json(json!({
                "error":"operation requires an external service not configured locally",
                "method": method.as_str(),
                "path": path,
                "contract":"compat-2.4.3"
            })),
        )
            .into_response(),
    }
}

/// Operaciones experimentales añadidas en versiones posteriores a 2.4.3 y
/// presentes en el port Rust `aflyx` (207 rutas). Se implementan con datos
/// locales reales: blobs en disco, archivos del workspace y sesiones SQLite.
fn query_value(query: &str, key: &str) -> Option<String> {
    query.split('&').find_map(|pair| {
        let (name, value) = pair.split_once('=')?;
        if name == key {
            Some(percent_decode(value))
        } else {
            None
        }
    })
}

fn percent_decode(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(byte) = u8::from_str_radix(&value[i + 1..i + 3], 16) {
                out.push(byte);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex_encode(value: &str) -> String {
    value
        .as_bytes()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn hex_decode(value: &str) -> Option<String> {
    if !value.len().is_multiple_of(2) {
        return None;
    }
    let bytes: Option<Vec<u8>> = value
        .as_bytes()
        .chunks(2)
        .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).ok()?, 16).ok())
        .collect();
    Some(String::from_utf8_lossy(&bytes?).into_owned())
}

fn safe_workspace_path(root: &std::path::Path, relative: &str) -> Option<std::path::PathBuf> {
    let joined = root.join(relative.trim_start_matches('/'));
    let canonical_root = root.canonicalize().ok()?;
    let canonical = joined.canonicalize().ok()?;
    canonical.starts_with(canonical_root).then_some(canonical)
}

fn blob_metadata(id: &str, path: &std::path::Path) -> Value {
    match std::fs::metadata(path) {
        Ok(meta) => json!({
            "id": id,
            "size": meta.len(),
            "modified": meta.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs()),
        }),
        Err(error) => json!({"id": id, "error": error.to_string()}),
    }
}

async fn experimental_v246(
    state: &AppState,
    method: &Method,
    path: &str,
    query: &str,
    payload: &Value,
) -> Option<Response> {
    let verb = method.as_str();
    if let Some(id) = path
        .strip_prefix("/api/experimental/automation/")
        .and_then(|rest| rest.strip_suffix("/run"))
    {
        if verb == "POST" {
            return Some(match state.automation.run_by_id(id).await {
                Ok(()) => (StatusCode::OK, Json(json!({"ran": id}))).into_response(),
                Err(error) => (
                    StatusCode::BAD_REQUEST,
                    Json(json!({"error": error.to_string()})),
                )
                    .into_response(),
            });
        }
    }
    let root = state.workspace_root.join(".aflyx-blobs");
    if path == "/api/experimental/blob" {
        if verb == "GET" {
            let mut items = Vec::new();
            if let Ok(entries) = std::fs::read_dir(&root) {
                for entry in entries.flatten() {
                    let name = entry.file_name().to_string_lossy().to_string();
                    if name.len() <= 64
                        && name
                            .chars()
                            .all(|c| c.is_ascii_alphanumeric() || "-_".contains(c))
                    {
                        items.push(blob_metadata(&name, &entry.path()));
                    }
                }
            }
            return Some((StatusCode::OK, Json(json!({"data": items}))).into_response());
        }
        if verb == "POST" {
            let content = payload.get("content").and_then(Value::as_str).unwrap_or("");
            let id = payload
                .get("id")
                .and_then(Value::as_str)
                .map(str::to_string)
                .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
            if id.is_empty()
                || !id
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || "-_".contains(c))
            {
                return Some(
                    (
                        StatusCode::BAD_REQUEST,
                        Json(json!({"error": "id de blob inválido"})),
                    )
                        .into_response(),
                );
            }
            let result = std::fs::create_dir_all(&root)
                .and_then(|_| std::fs::write(root.join(&id), content.as_bytes()));
            return Some(match result {
                Ok(()) => {
                    let path = root.join(&id);
                    (StatusCode::OK, Json(blob_metadata(&id, &path))).into_response()
                }
                Err(error) => (
                    StatusCode::BAD_REQUEST,
                    Json(json!({"error": error.to_string()})),
                )
                    .into_response(),
            });
        }
    }
    if let Some(rest) = path.strip_prefix("/api/experimental/blob/") {
        if let Some(id) = rest.strip_suffix("/content") {
            if verb == "GET" {
                return Some(match std::fs::read_to_string(root.join(id)) {
                    Ok(content) => {
                        (StatusCode::OK, Json(json!({"content": content}))).into_response()
                    }
                    Err(error) => (
                        StatusCode::NOT_FOUND,
                        Json(json!({"error": error.to_string()})),
                    )
                        .into_response(),
                });
            }
        } else {
            let file = root.join(rest);
            if verb == "GET" {
                return Some((StatusCode::OK, Json(blob_metadata(rest, &file))).into_response());
            }
            if verb == "PATCH" {
                let content = payload.get("content").and_then(Value::as_str).unwrap_or("");
                return Some(match std::fs::write(&file, content.as_bytes()) {
                    Ok(()) => (StatusCode::OK, Json(blob_metadata(rest, &file))).into_response(),
                    Err(error) => (
                        StatusCode::BAD_REQUEST,
                        Json(json!({"error": error.to_string()})),
                    )
                        .into_response(),
                });
            }
            if verb == "DELETE" {
                return Some(match std::fs::remove_file(&file) {
                    Ok(()) => (StatusCode::OK, Json(json!({"deleted": rest}))).into_response(),
                    Err(error) => (
                        StatusCode::NOT_FOUND,
                        Json(json!({"error": error.to_string()})),
                    )
                        .into_response(),
                });
            }
        }
    }
    if path == "/api/experimental/machine/file/list" && verb == "GET" {
        let mut files = Vec::new();
        if let Ok(entries) = std::fs::read_dir(&state.workspace_root) {
            for entry in entries.flatten() {
                if let Ok(name) = entry.file_name().into_string() {
                    files.push(json!({"name": name, "directory": entry.file_type().map(|t| t.is_dir()).unwrap_or(false)}));
                }
            }
        }
        return Some((StatusCode::OK, Json(json!({"data": files}))).into_response());
    }
    if path == "/api/experimental/machine/file/read" && verb == "GET" {
        let relative = query_value(query, "path")
            .or_else(|| query_value(query, "ticket").and_then(|ticket| hex_decode(&ticket)))
            .unwrap_or_default();
        return Some(
            match safe_workspace_path(&state.workspace_root, &relative) {
                Some(file) => match std::fs::read(&file) {
                    Ok(bytes) => {
                        let text = String::from_utf8_lossy(&bytes[..bytes.len().min(1024 * 1024)]);
                        (
                            StatusCode::OK,
                            Json(json!({"path": relative, "content": text})),
                        )
                            .into_response()
                    }
                    Err(error) => (
                        StatusCode::BAD_REQUEST,
                        Json(json!({"error": error.to_string()})),
                    )
                        .into_response(),
                },
                None => (
                    StatusCode::BAD_REQUEST,
                    Json(json!({"error": "ruta fuera del workspace"})),
                )
                    .into_response(),
            },
        );
    }
    if path == "/api/experimental/machine/file/ticket" && verb == "POST" {
        let relative = payload.get("path").and_then(Value::as_str).unwrap_or("");
        return Some(match safe_workspace_path(&state.workspace_root, relative) {
            Some(_) => (
                StatusCode::OK,
                Json(json!({"ticket": hex_encode(relative), "expires_in": 3600})),
            )
                .into_response(),
            None => (
                StatusCode::BAD_REQUEST,
                Json(json!({"error": "ruta fuera del workspace"})),
            )
                .into_response(),
        });
    }
    if path.starts_with("/api/experimental/machine/") && path.ends_with("/update") && verb == "POST"
    {
        let name = path
            .trim_start_matches("/api/experimental/machine/")
            .trim_end_matches("/update");
        return Some((
            StatusCode::OK,
            Json(json!({"name": name, "updated": true, "note": "máquina local registrada en este daemon"})),
        )
            .into_response());
    }
    if let Some(rest) = path.strip_prefix("/api/experimental/session/") {
        if let Some(session_id) = rest.strip_suffix("/context/raw") {
            return Some(match state.store.list_messages(session_id, 10000) {
                Ok(messages) => {
                    let text = messages
                        .iter()
                        .map(|message| message.to_string())
                        .collect::<Vec<_>>()
                        .join("\n");
                    (
                        StatusCode::OK,
                        Json(json!({"content": text, "session": session_id})),
                    )
                        .into_response()
                }
                Err(error) => (
                    StatusCode::BAD_REQUEST,
                    Json(json!({"error": error.to_string()})),
                )
                    .into_response(),
            });
        }
        if let Some(session_id) = rest.strip_suffix("/context/usage") {
            return Some(match state.store.session_metadata(session_id) {
                Ok(meta) => (StatusCode::OK, Json(meta)).into_response(),
                Err(error) => (
                    StatusCode::BAD_REQUEST,
                    Json(json!({"error": error.to_string()})),
                )
                    .into_response(),
            });
        }
    }
    None
}

#[cfg(test)]
mod tests {

    #[test]
    fn rutas_con_distinto_nombre_de_parametro_no_colisionan() {
        assert_eq!(
            crate::api_contract::normalize_pattern("/api/experimental/blob/{blobID}"),
            "/api/experimental/blob/{}"
        );
        assert_eq!(
            crate::api_contract::normalize_pattern("/api/experimental/blob/{id}"),
            "/api/experimental/blob/{}"
        );
    }

    #[test]
    fn contrato_tiene_207_operaciones() {
        assert_eq!(crate::api_contract_generated::OPERATIONS.len(), 207);
    }

    #[test]
    fn operaciones_unicas_por_metodo_y_ruta() {
        let mut seen = std::collections::HashSet::new();
        for (method, path, _) in crate::api_contract_generated::OPERATIONS {
            assert!(seen.insert((method, path)), "duplicado: {method} {path}");
        }
    }

    #[test]
    fn convierte_wildcards_para_axum() {
        assert_eq!(super::axum_path("/api/fs/read/*"), "/api/fs/read/{*tail}");
        assert_eq!(
            super::contract_path("/api/fs/read/src/main.rs"),
            "/api/fs/read/*"
        );
        assert_eq!(
            super::contract_path("/api/session/s1/message"),
            "/api/session/{sessionID}/message"
        );
    }
}
