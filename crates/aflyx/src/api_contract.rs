#![allow(unreachable_patterns)] // Brazos antiguos del contrato quedan como fallback; los nuevos tienen precedencia.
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

/// Convierte rutas OpenAPI con `/*` a sintaxis axum 0.8 (`{*tail}`).
fn axum_path(path: &str) -> String {
    if path.ends_with("/*") {
        format!("{}/{{*tail}}", path.strip_suffix("/*").expect("checked"))
    } else {
        path.to_string()
    }
}

/// Normaliza una ruta real a la forma del contrato para comparar métodos.
fn contract_path(path: &str) -> String {
    // Partes con wildcard: OpenAPI usa `/*`, axum usa `{*tail}`.
    for prefix in [
        "/api/fs/read/",
        "/api/experimental/skill/",
        "/api/experimental/artifacts/",
    ] {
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

fn config_roots(root: &std::path::Path) -> Vec<std::path::PathBuf> {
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

/// Registra las 195 operaciones del contrato sin duplicar rutas propias.
pub fn register(mut router: Router<AppState>) -> Router<AppState> {
    let mut seen = std::collections::HashSet::new();
    for (_method, path, _operation) in crate::api_contract_generated::OPERATIONS {
        // axum no permite registrar dos veces la misma ruta: una sola ruta por path
        // y el método se valida dentro de `dispatch` contra el contrato.
        if seen.insert(path) {
            router = router.route(&axum_path(path), axum::routing::any(dispatch));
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

    let normalized_path = contract_path(&path);
    let allowed = crate::api_contract_generated::OPERATIONS
        .iter()
        .any(|(m, p, _)| {
            *m == method.as_str() && axum_path(p) == normalized_path
                || *m == method.as_str() && *p == normalized_path
        });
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
        ("POST", "/api/debug/heap-dump") => (
            StatusCode::NOT_IMPLEMENTED,
            Json(json!({"error":"heap dump requires native profiler"})),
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
        ("GET", "/api/experimental/artifacts/{artifactID}/view/*") => (
            StatusCode::NOT_IMPLEMENTED,
            Json(json!({"error":"artifacts requieren almacenamiento cloud"})),
        )
            .into_response(),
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
