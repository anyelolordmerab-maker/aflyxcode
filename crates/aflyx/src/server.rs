use crate::{
    automation::{AutomationEngine, AutomationSpec},
    config::Config,
    models::ChatRequest,
    orchestrator::{Orchestrator, TaskSpec},
    router::ModelRouter,
    store::Store,
    workspace::Workspace,
};
use axum::{
    extract::State,
    http::{HeaderMap, StatusCode},
    response::Response,
    response::{
        sse::{Event, KeepAlive, Sse},
        IntoResponse,
    },
    routing::{get, post},
    Json, Router,
};
use futures::{stream, StreamExt};
use serde_json::{json, Value};
use std::{net::SocketAddr, path::PathBuf, sync::Arc, time::Duration};

#[derive(Clone)]
pub(crate) struct AppState {
    pub(crate) cfg: Arc<Config>,
    pub(crate) store: Store,
    pub(crate) router: ModelRouter,
    pub(crate) automation: AutomationEngine,
    pub(crate) workspace: Workspace,
    pub(crate) workspace_root: PathBuf,
    pub(crate) orchestrator: Orchestrator,
    pub(crate) workflow_slots: Arc<tokio::sync::Semaphore>,
    pub(crate) chat_slots: Arc<tokio::sync::Semaphore>,
    pub(crate) mcp_slots: Arc<tokio::sync::Semaphore>,
    pub(crate) mcp: std::sync::Arc<crate::mcp_client::McpManager>,
    pub(crate) token: Option<String>,
    pub(crate) ptys: crate::pty_pool::PtyPool,
}
pub(crate) fn authorized(headers: &HeaderMap, token: &Option<String>) -> bool {
    let host_ok = headers
        .get(axum::http::header::HOST)
        .and_then(|v| v.to_str().ok())
        .and_then(|h| reqwest::Url::parse(&format!("http://{h}")).ok())
        .and_then(|u| u.host_str().map(str::to_owned))
        .is_some_and(|h| {
            h.eq_ignore_ascii_case("localhost") || h == "127.0.0.1" || h == "[::1]" || h == "::1"
        });
    host_ok
        && token
            .as_deref()
            .is_some_and(|t| crate::policy::token_matches(headers, t))
}

fn tools_authorized(headers: &HeaderMap, state: &AppState) -> Result<(), Response> {
    if !authorized(headers, &state.token) {
        return Err((
            StatusCode::UNAUTHORIZED,
            Json(json!({"error":"unauthorized"})),
        )
            .into_response());
    }
    crate::policy::require("tools:run")
}
fn scope(scope: &str) -> Result<(), axum::response::Response> {
    crate::policy::require(scope)
}
/// Maps an internal failure to a generic 500 response, logging the details
/// instead of exposing them to the client.
fn internal_error(e: impl std::fmt::Display) -> axum::response::Response {
    tracing::error!(error = %e, "request failed");
    (
        StatusCode::INTERNAL_SERVER_ERROR,
        Json(json!({"error":"internal error"})),
    )
        .into_response()
}
async fn security_policy(State(s): State<AppState>, headers: HeaderMap) -> impl IntoResponse {
    if !authorized(&headers, &s.token) {
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({"error":"unauthorized"})),
        )
            .into_response();
    }
    if let Err(r) = scope("status:read") {
        return r;
    }
    let scopes = crate::policy::configured_scopes();
    (StatusCode::OK,Json(json!({"mode":"single_user_bearer","scopes":scopes,"multi_user":false,"remote_bind":false,"default_is_read_only":true}))).into_response()
}
#[derive(Debug, serde::Deserialize)]
pub struct EventQuery {
    #[serde(default)]
    pub kind: Option<String>,
}

/// `Last-Event-ID`: reanuda desde el último cursor entregado.
fn last_event_id(headers: &HeaderMap) -> i64 {
    headers
        .get("last-event-id")
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.trim().parse::<i64>().ok())
        .unwrap_or(0)
}

async fn event_stream(
    State(s): State<AppState>,
    headers: HeaderMap,
    axum::extract::Query(query): axum::extract::Query<EventQuery>,
) -> impl IntoResponse {
    if !authorized(&headers, &s.token) {
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({"error":"unauthorized"})),
        )
            .into_response();
    }
    if let Err(r) = scope("events:read") {
        return r;
    }
    let initial = last_event_id(&headers);
    let kind_filter = query.kind.clone();
    let store = s.store.clone();
    let ready = Event::default()
        .event("ready")
        .json_data(json!({"cursor":initial, "replay":true}))
        .unwrap_or_else(|_| Event::default().event("ready").data("{}"));
    let stream = stream::once(async move { Ok::<_, std::convert::Infallible>(ready) }).chain(
        stream::unfold(initial, move |after| {
            let kind_filter = kind_filter.clone();
            let store = store.clone();
            async move {
                loop {
                    match store.list_events_since(after, 100) {
                        Ok(mut events) if !events.is_empty() => {
                            if let Some(kind) = &kind_filter {
                                events.retain(|value| {
                                    value.get("kind").and_then(Value::as_str) == Some(kind.as_str())
                                        || value.get("type").and_then(Value::as_str)
                                            == Some(kind.as_str())
                                        || kind == "all"
                                });
                            }
                            if events.is_empty() {
                                tokio::time::sleep(Duration::from_millis(300)).await;
                                continue;
                            }
                            let next = events
                                .last()
                                .and_then(|v| v.get("cursor"))
                                .and_then(Value::as_i64)
                                .unwrap_or(after);
                            let event = Event::default()
                                .id(next.to_string())
                                .json_data(json!({"events":events,"cursor":next}))
                                .unwrap_or_else(|_| Event::default().data("{\"events\":[]}"));
                            return Some((Ok::<_, std::convert::Infallible>(event), next));
                        }
                        Ok(_) => {}
                        Err(error) => {
                            tracing::warn!("event stream: {error}");
                        }
                    }
                    tokio::time::sleep(Duration::from_millis(300)).await;
                }
            }
        }),
    );
    Sse::new(stream)
        .keep_alive(KeepAlive::new().interval(Duration::from_secs(15)))
        .into_response()
}

async fn event_feed(
    State(s): State<AppState>,
    headers: HeaderMap,
    axum::extract::Query(q): axum::extract::Query<std::collections::HashMap<String, String>>,
) -> impl IntoResponse {
    if !authorized(&headers, &s.token) {
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({"error":"unauthorized"})),
        )
            .into_response();
    }
    if let Err(r) = scope("events:read") {
        return r;
    }
    let after = q
        .get("after")
        .and_then(|v| v.parse::<i64>().ok())
        .unwrap_or(0);
    let limit = q
        .get("limit")
        .and_then(|v| v.parse::<u32>().ok())
        .unwrap_or(100)
        .clamp(1, 500);
    match s.store.list_events_since(after, limit) {
        Ok(events) => {
            let next = events
                .last()
                .and_then(|v| v.get("cursor"))
                .and_then(Value::as_i64)
                .unwrap_or(after);
            (
                StatusCode::OK,
                Json(json!({"events":events,"next_cursor":next})),
            )
                .into_response()
        }
        Err(e) => internal_error(e),
    }
}
async fn health() -> Json<Value> {
    Json(json!({"ok":true,"service":"aflyxd","version":env!("CARGO_PKG_VERSION")}))
}
async fn capabilities(State(s): State<AppState>, headers: HeaderMap) -> impl IntoResponse {
    if !authorized(&headers, &s.token) {
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({"error":"unauthorized"})),
        )
            .into_response();
    }
    if let Err(r) = scope("status:read") {
        return r;
    }
    let scopes = crate::policy::configured_scopes();
    (StatusCode::OK,Json(json!({
        "service":"aflyxd", "version":env!("CARGO_PKG_VERSION"),
        "security":{"mode":"single_user_bearer","multi_user":false,"remote_bind":false,"default_read_only":true},
        "capabilities":{"local_workflows":true,"workflow_preflight":true,"unix_process_group_termination":cfg!(unix),"file_changed_trigger":"bounded_content_metadata_polling","mcp_server":"stdio","mcp_client":true,"mcp_transports":["stdio","streamable_http"],"mcp_tool_invocation":"exact_allowlist_and_mcp:call_scope","mcp_tool_catalog_ttl_seconds":30,"acp":"probe_only","plugin_runtime":false,"skills_discovery":true,"workspace_write_requires_approval":true},
        "limits":{"http_body_bytes":2097152,"chat_concurrency":2,"mcp_concurrency":4,"workflow_actions":32,"file_watchers_per_tick":32,"file_watch_max_bytes":1048576,"file_watch_poll_seconds":{"min":10,"max":3600}},
        "granted_scopes":scopes,
        "workspace_root":s.workspace_root
    }))).into_response()
}
async fn status(State(s): State<AppState>, headers: HeaderMap) -> impl IntoResponse {
    if !authorized(&headers, &s.token) {
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({"error":"unauthorized"})),
        )
            .into_response();
    }
    if let Err(r) = scope("status:read") {
        return r;
    }
    let cost = s.store.daily_cost().unwrap_or(0.0);
    (StatusCode::OK,Json(json!({"ok":true,"daily_cost_usd":cost,"daily_budget_usd":s.cfg.budgets.daily_usd,"provider_count":s.cfg.providers.iter().filter(|p|p.enabled).count()}))).into_response()
}

async fn workflows_export(State(s): State<AppState>, headers: HeaderMap) -> impl IntoResponse {
    if let Err(response) = tools_authorized(&headers, &s) {
        return response;
    }
    match crate::workflows_io::export(&s.store) {
        Ok(yaml) => (StatusCode::OK, Json(json!({"yaml":yaml}))).into_response(),
        Err(error) => (
            StatusCode::BAD_REQUEST,
            Json(json!({"error":error.to_string()})),
        )
            .into_response(),
    }
}

async fn workflows_import(
    State(s): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<serde_json::Value>,
) -> impl IntoResponse {
    if let Err(response) = tools_authorized(&headers, &s) {
        return response;
    }
    let yaml = body
        .get("yaml")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("")
        .to_string();
    let policy = crate::local_automation::RuntimePolicy {
        workspace_root: s.workspace_root.clone(),
        allowed_executables: s.cfg.automation.allowed_executables.clone(),
        allowed_termux_commands: s.cfg.automation.allowed_termux_commands.clone(),
        max_runtime_seconds: s.cfg.automation.max_runtime_seconds,
        max_actions: 32,
    };
    match crate::workflows_io::import(&s.store, &policy, &yaml) {
        Ok(ids) => (StatusCode::OK, Json(json!({"imported":ids}))).into_response(),
        Err(error) => (
            StatusCode::BAD_REQUEST,
            Json(json!({"error":error.to_string()})),
        )
            .into_response(),
    }
}

async fn lsp_query(
    State(s): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<serde_json::Value>,
) -> impl IntoResponse {
    if !authorized(&headers, &s.token) {
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({"error":"unauthorized"})),
        )
            .into_response();
    }
    let Some(file) = body.get("file").and_then(serde_json::Value::as_str) else {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({"error":"file required"})),
        )
            .into_response();
    };
    let line = body
        .get("line")
        .and_then(serde_json::Value::as_u64)
        .unwrap_or(0) as u32;
    let character = body
        .get("character")
        .and_then(serde_json::Value::as_u64)
        .unwrap_or(0) as u32;
    match crate::lsp::query(&s.workspace_root, file, line, character) {
        Ok(result) => match serde_json::to_value(result) {
            Ok(value) => (StatusCode::OK, Json(value)).into_response(),
            Err(error) => (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({"error":error.to_string()})),
            )
                .into_response(),
        },
        Err(error) => (
            StatusCode::BAD_REQUEST,
            Json(json!({"error":error.to_string()})),
        )
            .into_response(),
    }
}

/// Herramientas de desarrollo expuestas como API (mismo motor que CLI/TUI).
async fn tools_capabilities(State(s): State<AppState>, headers: HeaderMap) -> impl IntoResponse {
    if let Err(response) = tools_authorized(&headers, &s) {
        return response;
    }
    (StatusCode::OK, Json(crate::tools::api::capabilities())).into_response()
}

async fn tools_port(
    State(s): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<serde_json::Value>,
) -> impl IntoResponse {
    if let Err(response) = tools_authorized(&headers, &s) {
        return response;
    }
    let Some(path) = body.get("path").and_then(serde_json::Value::as_str) else {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({"error":"path required"})),
        )
            .into_response();
    };
    let path = match s.workspace.resolve_path(path) {
        Ok(path) => path,
        Err(error) => {
            return (
                StatusCode::BAD_REQUEST,
                Json(json!({"error":format!("path outside workspace: {error}")})),
            )
                .into_response()
        }
    };
    match crate::tools::api::port_plan(path.to_string_lossy().as_ref(), true) {
        Ok(plan) => match serde_json::from_str::<serde_json::Value>(&plan) {
            Ok(value) => (StatusCode::OK, Json(value)).into_response(),
            Err(_) => (StatusCode::OK, Json(json!({"plan":plan}))).into_response(),
        },
        Err(error) => (
            StatusCode::BAD_REQUEST,
            Json(json!({"error":error.to_string()})),
        )
            .into_response(),
    }
}

async fn tools_reverse(
    State(s): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<serde_json::Value>,
) -> impl IntoResponse {
    if let Err(response) = tools_authorized(&headers, &s) {
        return response;
    }
    let Some(path) = body.get("path").and_then(serde_json::Value::as_str) else {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({"error":"path required"})),
        )
            .into_response();
    };
    let path = match s.workspace.resolve_path(path) {
        Ok(path) => path,
        Err(error) => {
            return (
                StatusCode::BAD_REQUEST,
                Json(json!({"error":format!("path outside workspace: {error}")})),
            )
                .into_response()
        }
    };
    match crate::tools::api::reverse_file(path.to_string_lossy().as_ref()) {
        Ok(value) => (StatusCode::OK, Json(value)).into_response(),
        Err(error) => (
            StatusCode::BAD_REQUEST,
            Json(json!({"error":error.to_string()})),
        )
            .into_response(),
    }
}

async fn tools_diff(
    State(s): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<serde_json::Value>,
) -> impl IntoResponse {
    if let Err(response) = tools_authorized(&headers, &s) {
        return response;
    }
    let commit = body.get("commit").and_then(serde_json::Value::as_str);
    let hunk = body
        .get("hunk")
        .and_then(serde_json::Value::as_u64)
        .map(|v| v as usize);
    let side_by_side = body
        .get("side_by_side")
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(false);
    match crate::tools::api::diff(commit, hunk, side_by_side) {
        Ok(text) => (
            StatusCode::OK,
            Json(json!({"diff":text, "side_by_side":side_by_side})),
        )
            .into_response(),
        Err(error) => (
            StatusCode::BAD_REQUEST,
            Json(json!({"error":error.to_string()})),
        )
            .into_response(),
    }
}

async fn tools_new(
    State(s): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<serde_json::Value>,
) -> impl IntoResponse {
    if let Err(response) = tools_authorized(&headers, &s) {
        return response;
    }
    let (Some(name), Some(template)) = (
        body.get("name").and_then(serde_json::Value::as_str),
        body.get("template").and_then(serde_json::Value::as_str),
    ) else {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({"error":"name and template required"})),
        )
            .into_response();
    };
    match crate::tools::api::template_new(name, template) {
        Ok(message) => (StatusCode::OK, Json(json!({"result":message}))).into_response(),
        Err(error) => (
            StatusCode::BAD_REQUEST,
            Json(json!({"error":error.to_string()})),
        )
            .into_response(),
    }
}

async fn tools_code(
    State(s): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<serde_json::Value>,
) -> impl IntoResponse {
    if let Err(response) = tools_authorized(&headers, &s) {
        return response;
    }
    let Some(script) = body.get("script").and_then(serde_json::Value::as_str) else {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({"error":"script required"})),
        )
            .into_response();
    };
    let allow_shell = body
        .get("allow_shell")
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(false)
        && crate::policy::allows("tools:admin");
    let options = crate::tools::codemode::Options {
        root: s.workspace_root.clone(),
        allow_shell,
        allow_write: false,
    };
    match crate::tools::codemode::run_script(script, options) {
        Ok(outcome) => (
            StatusCode::OK,
            Json(json!({
                "output":outcome.output,
                "steps":outcome.steps,
                "tool_calls":outcome.tool_calls,
                "truncated":outcome.truncated
            })),
        )
            .into_response(),
        Err(error) => (
            StatusCode::BAD_REQUEST,
            Json(json!({"error":error.to_string()})),
        )
            .into_response(),
    }
}

/// Streaming real de chat: tokens del proveedor llegan como `data:` SSE.
async fn chat_stream(
    State(s): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<ChatRequest>,
) -> impl IntoResponse {
    if !authorized(&headers, &s.token) {
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({"error":"unauthorized"})),
        )
            .into_response();
    }
    if let Err(r) = scope("chat:run") {
        return r;
    }
    if req.messages.is_empty() || req.messages.len() > 256 {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({"error":"messages must contain 1..=256 entries"})),
        )
            .into_response();
    }
    let permit = match s.chat_slots.clone().try_acquire_owned() {
        Ok(permit) => permit,
        Err(_) => {
            return (
                StatusCode::TOO_MANY_REQUESTS,
                Json(json!({"error":"chat concurrency limit reached; retry later"})),
            )
                .into_response()
        }
    };
    let session = req.session();
    let messages = req.messages.clone();
    if !s.router.has_providers() {
        drop(permit);
        return (
            StatusCode::BAD_GATEWAY,
            Json(json!({"error": "no enabled provider has credentials configured"})),
        )
            .into_response();
    }
    let (provider, model) = s.router.primary_label(&req);
    let (tx, rx) =
        tokio::sync::mpsc::unbounded_channel::<Result<String, crate::error::AflyxError>>();
    let auto = matches!(
        std::env::var("AFLYX_AUTO_APPROVE_TOOLS").as_deref(),
        Ok("1" | "true" | "yes")
    );
    let tools_ctx = crate::agent_tools::ToolContext::new(s.workspace_root.clone())
        .with_skills(crate::agent_tools::discover_skills_for(&s.workspace_root))
        .with_allowed_tools(crate::agent_tools::allowed_tools_for_prompt(
            &req.messages
                .iter()
                .map(|m| m.content.as_str())
                .collect::<Vec<_>>()
                .join("\n"),
            &crate::agent_tools::discover_skills_for(&s.workspace_root),
        ))
        .with_permissions(
            s.cfg.tools.allow_write || auto,
            s.cfg.tools.allow_shell || auto,
        )
        .with_session(session.clone())
        .with_allowed_domains(s.cfg.tools.allowed_domains.clone())
        .with_auto_commit(s.cfg.tools.auto_commit);
    let task_router = s.router.clone();
    let max_steps = s.cfg.tools.max_steps;
    tokio::spawn(async move {
        let sink_tx = tx.clone();
        let sink = move |progress: crate::agent_loop::Progress| {
            let message = match progress {
                crate::agent_loop::Progress::Text(text) => Ok(text),
                crate::agent_loop::Progress::Tool {
                    name,
                    phase,
                    detail,
                } => Ok(format!(
                    "tool:{}",
                    json!({"name": name, "phase": phase, "detail": detail})
                )),
            };
            let _ = sink_tx.send(message);
        };
        if let Err(error) =
            crate::agent_loop::run_with_progress(&task_router, req, &tools_ctx, max_steps, &sink)
                .await
        {
            let _ = tx.send(Err(error));
        }
    });
    let save_store = std::sync::Arc::new(s.store.clone());
    let stream = stream::unfold(
        (
            save_store,
            rx,
            permit,
            session,
            messages,
            provider,
            model,
            String::new(),
        ),
        move |(save_store, mut rx, permit, session, messages, provider, model, mut text)| async move {
            let chunk = rx.recv().await;
            let event = match chunk {
                Some(Ok(delta)) => {
                    if let Some(reasoning) = delta.strip_prefix("thinking:") {
                        Event::default()
                            .event("thinking")
                            .json_data(json!({"text": reasoning}))
                            .unwrap_or_else(|_| Event::default().event("thinking").data("{}"))
                    } else if let Some(tool) = delta.strip_prefix("tool:") {
                        Event::default().event("tool").data(tool)
                    } else {
                        text.push_str(&delta);
                        Event::default()
                            .event("delta")
                            .json_data(json!({"text": delta}))
                            .unwrap_or_else(|_| Event::default().event("delta").data("{}"))
                    }
                }
                Some(Err(error)) => Event::default().event("error").data(error.to_string()),
                None => {
                    if !text.is_empty() {
                        let response = crate::models::ChatResponse {
                            id: format!(
                                "stream-{}",
                                std::time::SystemTime::now()
                                    .duration_since(std::time::UNIX_EPOCH)
                                    .unwrap_or_default()
                                    .as_nanos()
                            ),
                            provider: provider.clone(),
                            model: model.clone(),
                            content: text.clone(),
                            usage: crate::models::Usage {
                                input_tokens: 0,
                                output_tokens: 0,
                                cost_usd: 0.0,
                                cost_is_estimate: true,
                            },
                            fallback_count: 0,
                            tool_calls: Vec::new(),
                        };
                        let store_local = (*save_store).clone();
                        if let Err(error) = store_local.save_chat(&session, &messages, &response) {
                            tracing::error!(error=%error, "stream chat persistence failed");
                        }
                    }
                    Event::default()
                        .event("done")
                        .json_data(json!({"session_id": session.clone()}))
                        .unwrap_or_else(|_| Event::default().event("done").data("{}"))
                }
            };
            Some((
                Ok::<_, std::convert::Infallible>(event),
                (
                    save_store, rx, permit, session, messages, provider, model, text,
                ),
            ))
        },
    );
    Sse::new(stream)
        .keep_alive(KeepAlive::new().interval(Duration::from_secs(15)))
        .into_response()
}

async fn chat(
    State(s): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<ChatRequest>,
) -> impl IntoResponse {
    if !authorized(&headers, &s.token) {
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({"error":"unauthorized"})),
        )
            .into_response();
    }
    if let Err(r) = scope("chat:run") {
        return r;
    }
    if req.messages.is_empty() || req.messages.len() > 256 {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({"error":"messages must contain 1..=256 entries"})),
        )
            .into_response();
    }
    let _permit = match s.chat_slots.clone().try_acquire_owned() {
        Ok(v) => v,
        Err(_) => {
            return (
                StatusCode::TOO_MANY_REQUESTS,
                Json(json!({"error":"chat concurrency limit reached; retry later"})),
            )
                .into_response()
        }
    };
    let session = req.session();
    let auto = matches!(
        std::env::var("AFLYX_AUTO_APPROVE_TOOLS").as_deref(),
        Ok("1" | "true" | "yes")
    );
    let tools_ctx = crate::agent_tools::ToolContext::new(s.workspace_root.clone())
        .with_skills(crate::agent_tools::discover_skills_for(&s.workspace_root))
        .with_allowed_tools(crate::agent_tools::allowed_tools_for_prompt(
            &req.messages
                .iter()
                .map(|m| m.content.as_str())
                .collect::<Vec<_>>()
                .join("\n"),
            &crate::agent_tools::discover_skills_for(&s.workspace_root),
        ))
        .with_permissions(
            s.cfg.tools.allow_write || auto,
            s.cfg.tools.allow_shell || auto,
        )
        .with_session(session.clone())
        .with_allowed_domains(s.cfg.tools.allowed_domains.clone())
        .with_auto_commit(s.cfg.tools.auto_commit);
    match crate::agent_loop::run(&s.router, req.clone(), &tools_ctx, s.cfg.tools.max_steps).await {
        Ok(outcome) => {
            let reply = outcome.response;
            if let Err(e) = s.store.save_chat(&session, &req.messages, &reply) {
                tracing::error!(error=%e,"chat persistence failed");
                return (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(json!({"error":"persistence failed"})),
                )
                    .into_response();
            };
            for message in outcome.messages.iter().skip(req.messages.len()) {
                if matches!(message.role, crate::models::Role::Tool) {
                    let _ = s.store.append_message(
                        &session,
                        "tool",
                        &format!(
                            "{}: {}",
                            message.name.clone().unwrap_or_default(),
                            message.content
                        ),
                    );
                }
            }
            (
                StatusCode::OK,
                Json(json!({"session_id":session,"response":reply,"steps":outcome.steps})),
            )
                .into_response()
        }
        Err(e) => {
            let code = match &e {
                crate::error::AflyxError::BudgetExceeded { .. } => StatusCode::PAYMENT_REQUIRED,
                crate::error::AflyxError::Provider { .. } => StatusCode::BAD_GATEWAY,
                _ => StatusCode::INTERNAL_SERVER_ERROR,
            };
            if code == StatusCode::INTERNAL_SERVER_ERROR {
                internal_error(e)
            } else {
                (code, Json(json!({"error":e.to_string()}))).into_response()
            }
        }
    }
}

#[derive(serde::Deserialize)]
struct ContextPlanRequest {
    messages: Vec<crate::models::Message>,
    #[serde(default)]
    budget: Option<crate::context_engine::ContextBudget>,
}
async fn context_plan(
    State(s): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<ContextPlanRequest>,
) -> impl IntoResponse {
    if !authorized(&headers, &s.token) {
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({"error":"unauthorized"})),
        )
            .into_response();
    }
    if let Err(r) = scope("context:plan") {
        return r;
    }
    if req.messages.len() > 512 {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({"error":"messages exceed 512 entries"})),
        )
            .into_response();
    }
    let plan = crate::context_engine::plan(&req.messages, &req.budget.unwrap_or_default());
    (StatusCode::OK,Json(json!({"plan":plan,"note":"token counts are estimates unless a provider tokenizer is configured; original messages are never modified"}))).into_response()
}
#[derive(serde::Deserialize)]
struct MemorySearchRequest {
    scope: String,
    scope_id: String,
    #[serde(default)]
    query: String,
    #[serde(default = "default_memory_limit")]
    limit: u32,
}
fn default_memory_limit() -> u32 {
    20
}
async fn memory_create(
    State(s): State<AppState>,
    headers: HeaderMap,
    Json(draft): Json<crate::memory::MemoryDraft>,
) -> impl IntoResponse {
    if !authorized(&headers, &s.token) {
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({"error":"unauthorized"})),
        )
            .into_response();
    }
    if let Err(r) = scope("memory:write") {
        return r;
    }
    match s.store.save_memory(&draft) {
        Ok(id) => (
            StatusCode::CREATED,
            Json(json!({"id":id,"stored":true,"consent_required":true})),
        )
            .into_response(),
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(json!({"error":e.to_string()})),
        )
            .into_response(),
    }
}
async fn memory_search(
    State(s): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<MemorySearchRequest>,
) -> impl IntoResponse {
    if !authorized(&headers, &s.token) {
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({"error":"unauthorized"})),
        )
            .into_response();
    }
    if let Err(r) = scope("memory:read") {
        return r;
    }
    if !matches!(req.scope.as_str(), "user" | "project" | "session" | "team")
        || req.scope_id.trim().is_empty()
    {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({"error":"invalid memory scope"})),
        )
            .into_response();
    }
    match s
        .store
        .search_memories(&req.scope, &req.scope_id, &req.query, req.limit)
    {
        Ok(items) => (StatusCode::OK, Json(json!({"memories":items}))).into_response(),
        Err(e) => internal_error(e),
    }
}
async fn memory_forget(
    State(s): State<AppState>,
    headers: HeaderMap,
    axum::extract::Path(id): axum::extract::Path<String>,
) -> impl IntoResponse {
    if !authorized(&headers, &s.token) {
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({"error":"unauthorized"})),
        )
            .into_response();
    }
    if let Err(r) = scope("memory:write") {
        return r;
    }
    match s.store.forget_memory(&id) {
        Ok(true) => (StatusCode::OK, Json(json!({"id":id,"forgotten":true}))).into_response(),
        Ok(false) => (
            StatusCode::NOT_FOUND,
            Json(json!({"error":"memory not found"})),
        )
            .into_response(),
        Err(e) => internal_error(e),
    }
}

async fn local_workflows_list(State(s): State<AppState>, headers: HeaderMap) -> impl IntoResponse {
    if !authorized(&headers, &s.token) {
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({"error":"unauthorized"})),
        )
            .into_response();
    }
    if let Err(r) = scope("workflow:read") {
        return r;
    }
    match s.store.list_local_workflows() {
        Ok(workflows) => (StatusCode::OK, Json(json!({"workflows":workflows}))).into_response(),
        Err(e) => internal_error(e),
    }
}
async fn local_workflow_create(
    State(s): State<AppState>,
    headers: HeaderMap,
    Json(spec): Json<crate::local_automation::WorkflowSpec>,
) -> impl IntoResponse {
    if !authorized(&headers, &s.token) {
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({"error":"unauthorized"})),
        )
            .into_response();
    }
    if let Err(r) = scope("workflow:create") {
        return r;
    }
    let policy = crate::local_automation::RuntimePolicy {
        workspace_root: s.workspace_root.clone(),
        allowed_executables: s.cfg.automation.allowed_executables.clone(),
        allowed_termux_commands: s.cfg.automation.allowed_termux_commands.clone(),
        max_runtime_seconds: s.cfg.automation.max_runtime_seconds,
        max_actions: 32,
    };
    if let Err(e) = spec.validate(&policy) {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({"error":e.to_string()})),
        )
            .into_response();
    }
    match s.store.create_local_workflow(&spec) {
        Ok(id) => (
            StatusCode::CREATED,
            Json(json!({"id":id,"state":"pending_approval","actions":spec.actions.len()})),
        )
            .into_response(),
        Err(e) => internal_error(e),
    }
}
async fn local_workflow_validate(
    State(s): State<AppState>,
    headers: HeaderMap,
    Json(spec): Json<crate::local_automation::WorkflowSpec>,
) -> impl IntoResponse {
    if !authorized(&headers, &s.token) {
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({"error":"unauthorized"})),
        )
            .into_response();
    }
    if let Err(r) = scope("workflow:create") {
        return r;
    }
    let policy = crate::local_automation::RuntimePolicy {
        workspace_root: s.workspace_root.clone(),
        allowed_executables: s.cfg.automation.allowed_executables.clone(),
        allowed_termux_commands: s.cfg.automation.allowed_termux_commands.clone(),
        max_runtime_seconds: s.cfg.automation.max_runtime_seconds,
        max_actions: 32,
    };
    match spec.validate(&policy){
        Ok(())=>(StatusCode::OK,Json(json!({"valid":true,"will_be_created_as":"pending_approval","approval_required":true,"actions":spec.actions.len(),"trigger":spec.trigger}))).into_response(),
        Err(e)=>(StatusCode::BAD_REQUEST,Json(json!({"valid":false,"error":e.to_string()}))).into_response()
    }
}

async fn local_workflow_runs(
    State(s): State<AppState>,
    headers: HeaderMap,
    axum::extract::Path(id): axum::extract::Path<String>,
) -> impl IntoResponse {
    if !authorized(&headers, &s.token) {
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({"error":"unauthorized"})),
        )
            .into_response();
    }
    if let Err(r) = scope("workflow:read") {
        return r;
    }
    match s.store.list_local_workflow_runs(&id, 50) {
        Ok(runs) => (StatusCode::OK, Json(json!({"workflow_id":id,"runs":runs}))).into_response(),
        Err(e) => internal_error(e),
    }
}
async fn local_workflow_approve(
    State(s): State<AppState>,
    headers: HeaderMap,
    axum::extract::Path(id): axum::extract::Path<String>,
) -> impl IntoResponse {
    if !authorized(&headers, &s.token) {
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({"error":"unauthorized"})),
        )
            .into_response();
    }
    if let Err(r) = scope("workflow:approve") {
        return r;
    }
    match s.store.approve_local_workflow(&id) {
        Ok(true) => (
            StatusCode::OK,
            Json(json!({"id":id,"approved":true,"enabled":true})),
        )
            .into_response(),
        Ok(false) => (
            StatusCode::NOT_FOUND,
            Json(json!({"error":"workflow not found"})),
        )
            .into_response(),
        Err(e) => internal_error(e),
    }
}
async fn local_workflow_disable(
    State(s): State<AppState>,
    headers: HeaderMap,
    axum::extract::Path(id): axum::extract::Path<String>,
) -> impl IntoResponse {
    if !authorized(&headers, &s.token) {
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({"error":"unauthorized"})),
        )
            .into_response();
    }
    if let Err(r) = scope("workflow:manage") {
        return r;
    }
    match s.store.disable_local_workflow(&id) {
        Ok(true) => (StatusCode::OK, Json(json!({"id":id,"enabled":false}))).into_response(),
        Ok(false) => (
            StatusCode::NOT_FOUND,
            Json(json!({"error":"workflow not found"})),
        )
            .into_response(),
        Err(e) => internal_error(e),
    }
}
fn rebase_file_trigger(state: &AppState, spec: &crate::local_automation::WorkflowSpec, run: &str) {
    if let crate::local_automation::Trigger::FileChanged { path, poll_seconds } = &spec.trigger {
        match crate::local_automation::file_fingerprint(&state.workspace_root, path) {
            Ok(fingerprint) => {
                let now = chrono::Utc::now().timestamp();
                if let Err(e) = state.store.rebase_file_trigger_after_run(
                    run,
                    &fingerprint,
                    now,
                    now.saturating_add(*poll_seconds as i64),
                ) {
                    tracing::warn!(error=%e,run,"could not rebase file trigger after workflow run");
                }
            }
            Err(e) => {
                let now = chrono::Utc::now().timestamp();
                if let Err(rebase_error) = state.store.rebase_file_trigger_after_run(
                    run,
                    "unavailable",
                    now,
                    now.saturating_add(*poll_seconds as i64),
                ) {
                    tracing::warn!(error=%rebase_error,run,"could not schedule retry for unavailable watched file");
                }
                tracing::warn!(error=%e,run,"could not fingerprint watched file after workflow run; retry scheduled");
            }
        }
    }
}

async fn local_workflow_run(
    State(s): State<AppState>,
    headers: HeaderMap,
    axum::extract::Path(id): axum::extract::Path<String>,
) -> impl IntoResponse {
    if !authorized(&headers, &s.token) {
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({"error":"unauthorized"})),
        )
            .into_response();
    }
    if let Err(r) = scope("workflow:run") {
        return r;
    }
    let spec = match s.store.load_local_workflow(&id) {
        Ok(Some(v)) => v,
        Ok(None) => {
            return (
                StatusCode::NOT_FOUND,
                Json(json!({"error":"workflow missing, disabled or not approved"})),
            )
                .into_response()
        }
        Err(e) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({"error":e.to_string()})),
            )
                .into_response()
        }
    };
    let _permit = match s.workflow_slots.clone().acquire_owned().await {
        Ok(v) => v,
        Err(_) => {
            return (
                StatusCode::SERVICE_UNAVAILABLE,
                Json(json!({"error":"local workflow runtime is shutting down"})),
            )
                .into_response()
        }
    };
    let mut run = match s.store.begin_local_workflow_run(&id) {
        Ok(v) => crate::store::RuntimeLockGuard::new(s.store.clone(), v),
        Err(e) => {
            return (StatusCode::CONFLICT, Json(json!({"error":e.to_string()}))).into_response()
        }
    };
    let run_id = run.run_id().to_owned();
    let policy = crate::local_automation::RuntimePolicy {
        workspace_root: s.workspace_root.clone(),
        allowed_executables: s.cfg.automation.allowed_executables.clone(),
        allowed_termux_commands: s.cfg.automation.allowed_termux_commands.clone(),
        max_runtime_seconds: s.cfg.automation.max_runtime_seconds,
        max_actions: 32,
    };
    match crate::local_automation::execute(&spec, &policy).await {
        Ok(result) => {
            rebase_file_trigger(&s, &spec, &run_id);
            let value = serde_json::to_value(&result).unwrap_or_else(|_| json!({"run_id":run_id}));
            let finished = s
                .store
                .finish_local_workflow_run(&run_id, result.success, &value, "");
            run.completed(finished.is_ok());
            if let Err(e) = finished {
                tracing::error!(run=%run_id,error=%e,"could not finish local workflow run");
            }
            let code = if result.success {
                StatusCode::OK
            } else {
                StatusCode::UNPROCESSABLE_ENTITY
            };
            (code, Json(json!({"run_id":run_id,"result":result}))).into_response()
        }
        Err(e) => {
            rebase_file_trigger(&s, &spec, &run_id);
            let finished =
                s.store
                    .finish_local_workflow_run(&run_id, false, &json!({}), &e.to_string());
            run.completed(finished.is_ok());
            if let Err(finish_error) = finished {
                tracing::error!(run=%run_id,error=%finish_error,"could not finish failed local workflow run");
            }
            tracing::error!(run=%run_id,error=%e,"local workflow execution failed");
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({"run_id":run_id,"error":"workflow execution failed"})),
            )
                .into_response()
        }
    }
}

async fn extensions_skills(State(s): State<AppState>, headers: HeaderMap) -> impl IntoResponse {
    if !authorized(&headers, &s.token) {
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({"error":"unauthorized"})),
        )
            .into_response();
    }
    if let Err(r) = scope("extensions:read") {
        return r;
    }
    let project = s.workspace_root.clone();
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| project.clone());
    let mut roots = vec![
        project.join(".agents/skills"),
        project.join(".aflyx/skills"),
        home.join(".config/aflyx/skills"),
    ];
    if let Ok(dir) = std::env::var("AFLYX_SKILLS_DIR") {
        roots.push(PathBuf::from(dir));
    }
    let skills = crate::extensions::discover_skills(&roots);
    (StatusCode::OK, Json(json!({"skills":skills,"roots":roots}))).into_response()
}
async fn extensions_plugins(State(s): State<AppState>, headers: HeaderMap) -> impl IntoResponse {
    if !authorized(&headers, &s.token) {
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({"error":"unauthorized"})),
        )
            .into_response();
    }
    if let Err(r) = scope("extensions:read") {
        return r;
    }
    let project = s.workspace_root.clone();
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| project.clone());
    let mut roots = vec![
        project.join(".aflyx/plugins"),
        home.join(".config/aflyx/plugins"),
    ];
    if let Ok(dir) = std::env::var("AFLYX_PLUGINS_DIR") {
        roots.push(PathBuf::from(dir));
    }
    let plugins = crate::extensions::discover_plugins(&roots);
    let entries: Vec<_> = plugins
        .into_iter()
        .map(|(root, manifest)| json!({"root":root,"manifest":manifest,"runtime":"not_loaded"}))
        .collect();
    (
        StatusCode::OK,
        Json(json!({"plugins":entries,"roots":roots})),
    )
        .into_response()
}

async fn create_automation(
    State(s): State<AppState>,
    headers: HeaderMap,
    Json(spec): Json<AutomationSpec>,
) -> impl IntoResponse {
    if !authorized(&headers, &s.token) {
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({"error":"unauthorized"})),
        )
            .into_response();
    }
    if let Err(r) = scope("automation:create") {
        return r;
    }
    match s.automation.create(spec){Ok(id)=>(StatusCode::CREATED,Json(json!({"id":id,"status":"pending_approval","message":"Automation is stored but will not run until explicitly approved."}))).into_response(),Err(e)=>(StatusCode::BAD_REQUEST,Json(json!({"error":e.to_string()}))).into_response()}
}
async fn approve_automation(
    State(s): State<AppState>,
    headers: HeaderMap,
    axum::extract::Path(id): axum::extract::Path<String>,
) -> impl IntoResponse {
    if !authorized(&headers, &s.token) {
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({"error":"unauthorized"})),
        )
            .into_response();
    }
    if let Err(r) = scope("automation:approve") {
        return r;
    }
    match s.automation.approve(&id) {
        Ok(true) => (StatusCode::OK, Json(json!({"id":id,"approved":true}))).into_response(),
        Ok(false) => (
            StatusCode::NOT_FOUND,
            Json(json!({"error":"automation not found"})),
        )
            .into_response(),
        Err(e) => internal_error(e),
    }
}

#[derive(serde::Deserialize)]
struct PathRequest {
    path: String,
}
#[derive(serde::Deserialize)]
struct WriteRequest {
    path: String,
    content: String,
    approved: bool,
}
async fn workspace_list(
    State(s): State<AppState>,
    headers: HeaderMap,
    axum::extract::Query(q): axum::extract::Query<std::collections::HashMap<String, String>>,
) -> impl IntoResponse {
    if !authorized(&headers, &s.token) {
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({"error":"unauthorized"})),
        )
            .into_response();
    }
    if let Err(r) = scope("workspace:read") {
        return r;
    }
    let path = q.get("path").map(String::as_str).unwrap_or("");
    match s.workspace.list(path) {
        Ok(files) => (StatusCode::OK, Json(json!({"files":files}))).into_response(),
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(json!({"error":e.to_string()})),
        )
            .into_response(),
    }
}
async fn workspace_read(
    State(s): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<PathRequest>,
) -> impl IntoResponse {
    if !authorized(&headers, &s.token) {
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({"error":"unauthorized"})),
        )
            .into_response();
    }
    if let Err(r) = scope("workspace:read") {
        return r;
    }
    match s.workspace.read(&req.path) {
        Ok(content) => (
            StatusCode::OK,
            Json(json!({"path":req.path,"content":content})),
        )
            .into_response(),
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(json!({"error":e.to_string()})),
        )
            .into_response(),
    }
}
async fn workspace_write(
    State(s): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<WriteRequest>,
) -> impl IntoResponse {
    if !authorized(&headers, &s.token) {
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({"error":"unauthorized"})),
        )
            .into_response();
    }
    if let Err(r) = scope("workspace:write") {
        return r;
    }
    match s.workspace.write(&req.path, &req.content, req.approved) {
        Ok(checkpoint) => (
            StatusCode::OK,
            Json(json!({"written":true,"checkpoint":checkpoint.map(|p|p.display().to_string())})),
        )
            .into_response(),
        Err(e) => (StatusCode::FORBIDDEN, Json(json!({"error":e.to_string()}))).into_response(),
    }
}

#[derive(serde::Deserialize)]
struct ClaimRequest {
    worker_id: String,
}
#[derive(serde::Deserialize)]
struct HeartbeatTaskRequest {
    worker_id: String,
}
#[derive(serde::Deserialize)]
struct CompleteTaskRequest {
    worker_id: String,
    success: bool,
    #[serde(default)]
    output: String,
    #[serde(default)]
    error: String,
}
async fn create_task(
    State(s): State<AppState>,
    headers: HeaderMap,
    Json(spec): Json<TaskSpec>,
) -> impl IntoResponse {
    if !authorized(&headers, &s.token) {
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({"error":"unauthorized"})),
        )
            .into_response();
    }
    if let Err(r) = scope("tasks:write") {
        return r;
    }
    match s.orchestrator.create(spec) {
        Ok(id) => (StatusCode::CREATED, Json(json!({"id":id,"state":"queued"}))).into_response(),
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(json!({"error":e.to_string()})),
        )
            .into_response(),
    }
}
async fn list_tasks(State(s): State<AppState>, headers: HeaderMap) -> impl IntoResponse {
    if !authorized(&headers, &s.token) {
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({"error":"unauthorized"})),
        )
            .into_response();
    }
    if let Err(r) = scope("tasks:read") {
        return r;
    }
    match s.orchestrator.list(200) {
        Ok(tasks) => (StatusCode::OK, Json(json!({"tasks":tasks}))).into_response(),
        Err(e) => internal_error(e),
    }
}
async fn claim_task(
    State(s): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<ClaimRequest>,
) -> impl IntoResponse {
    if !authorized(&headers, &s.token) {
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({"error":"unauthorized"})),
        )
            .into_response();
    }
    if let Err(r) = scope("tasks:claim") {
        return r;
    }
    match s.orchestrator.claim(&req.worker_id) {
        Ok(task) => (StatusCode::OK, Json(json!({"task":task}))).into_response(),
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(json!({"error":e.to_string()})),
        )
            .into_response(),
    }
}
async fn heartbeat_task(
    State(s): State<AppState>,
    headers: HeaderMap,
    axum::extract::Path(id): axum::extract::Path<String>,
    Json(req): Json<HeartbeatTaskRequest>,
) -> impl IntoResponse {
    if !authorized(&headers, &s.token) {
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({"error":"unauthorized"})),
        )
            .into_response();
    }
    if let Err(r) = scope("tasks:worker") {
        return r;
    }
    match s.orchestrator.heartbeat(&id, &req.worker_id) {
        Ok(true) => (StatusCode::OK, Json(json!({"id":id,"lease_extended":true}))).into_response(),
        Ok(false) => (
            StatusCode::CONFLICT,
            Json(json!({"error":"worker does not own active task lease"})),
        )
            .into_response(),
        Err(e) => internal_error(e),
    }
}
async fn complete_task(
    State(s): State<AppState>,
    headers: HeaderMap,
    axum::extract::Path(id): axum::extract::Path<String>,
    Json(req): Json<CompleteTaskRequest>,
) -> impl IntoResponse {
    if !authorized(&headers, &s.token) {
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({"error":"unauthorized"})),
        )
            .into_response();
    }
    if let Err(r) = scope("tasks:worker") {
        return r;
    }
    match s
        .orchestrator
        .finish(&id, &req.worker_id, req.success, &req.output, &req.error)
    {
        Ok(()) => (StatusCode::OK, Json(json!({"id":id,"accepted":true}))).into_response(),
        Err(e) => (StatusCode::CONFLICT, Json(json!({"error":e.to_string()}))).into_response(),
    }
}

async fn run_due_local_workflows(state: AppState) {
    let _permit = match state.workflow_slots.clone().acquire_owned().await {
        Ok(v) => v,
        Err(_) => return,
    };
    let now = chrono::Utc::now().timestamp();
    if let Err(e) = state
        .store
        .poll_file_changed_workflows(&state.workspace_root, now, 32)
    {
        tracing::warn!(error=%e,"file trigger polling failed");
    }
    let due = match state.store.claim_due_local_workflows(now) {
        Ok(v) => v,
        Err(e) => {
            tracing::error!(error=%e,"cannot claim due local workflows");
            return;
        }
    };
    for (id, spec, run) in due {
        let mut run = crate::store::RuntimeLockGuard::new(state.store.clone(), run);
        let run_id = run.run_id().to_owned();
        let policy = crate::local_automation::RuntimePolicy {
            workspace_root: state.workspace_root.clone(),
            allowed_executables: state.cfg.automation.allowed_executables.clone(),
            allowed_termux_commands: state.cfg.automation.allowed_termux_commands.clone(),
            max_runtime_seconds: state.cfg.automation.max_runtime_seconds,
            max_actions: 32,
        };
        match crate::local_automation::execute(&spec, &policy).await {
            Ok(result) => {
                rebase_file_trigger(&state, &spec, &run_id);
                let value =
                    serde_json::to_value(&result).unwrap_or_else(|_| json!({"run_id":run_id}));
                let finished =
                    state
                        .store
                        .finish_local_workflow_run(&run_id, result.success, &value, "");
                run.completed(finished.is_ok());
                if let Err(e) = finished {
                    tracing::error!(workflow=%id,run=%run_id,error=%e,"could not finish scheduled local workflow");
                }
                if !result.success {
                    tracing::warn!(workflow=%id,run=%run_id,"scheduled local workflow failed");
                }
            }
            Err(e) => {
                rebase_file_trigger(&state, &spec, &run_id);
                let finished = state.store.finish_local_workflow_run(
                    &run_id,
                    false,
                    &json!({}),
                    &e.to_string(),
                );
                run.completed(finished.is_ok());
                if let Err(finish_error) = finished {
                    tracing::error!(workflow=%id,run=%run_id,error=%finish_error,"could not finish failed scheduled local workflow");
                }
                tracing::error!(workflow=%id,error=%e,"scheduled local workflow execution failed");
            }
        }
    }
}

async fn mcp_servers(State(s): State<AppState>, headers: HeaderMap) -> impl IntoResponse {
    if !authorized(&headers, &s.token) {
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({"error":"unauthorized"})),
        )
            .into_response();
    }
    if let Err(r) = scope("mcp:read") {
        return r;
    }
    (
        StatusCode::OK,
        Json(json!({"servers":s.mcp.list_servers().await})),
    )
        .into_response()
}
async fn mcp_tools(
    State(s): State<AppState>,
    headers: HeaderMap,
    axum::extract::Path(name): axum::extract::Path<String>,
    axum::extract::Query(q): axum::extract::Query<std::collections::HashMap<String, String>>,
) -> impl IntoResponse {
    if !authorized(&headers, &s.token) {
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({"error":"unauthorized"})),
        )
            .into_response();
    }
    if let Err(r) = scope("mcp:read") {
        return r;
    }
    let _permit = match s.mcp_slots.clone().try_acquire_owned() {
        Ok(v) => v,
        Err(_) => {
            return (
                StatusCode::TOO_MANY_REQUESTS,
                Json(json!({"error":"MCP concurrency limit reached"})),
            )
                .into_response()
        }
    };
    let cursor = q.get("cursor").cloned();
    if cursor
        .as_ref()
        .is_some_and(|c| c.len() > 2048 || c.bytes().any(|b| b.is_ascii_control()))
    {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({"error":"invalid MCP pagination cursor"})),
        )
            .into_response();
    }
    match tokio::time::timeout(Duration::from_secs(25), s.mcp.list_tools(&name, cursor)).await {
        Ok(Ok(v)) => {
            let count = v
                .get("tools")
                .and_then(Value::as_array)
                .map(|a| a.len())
                .unwrap_or(0);
            let _=s.store.event("mcp.tools.discovered",&json!({"server":name,"count":count,"has_more":v.get("has_more").and_then(Value::as_bool).unwrap_or(false)}).to_string());
            (StatusCode::OK, Json(v)).into_response()
        }
        Ok(Err(e)) => (
            StatusCode::BAD_GATEWAY,
            Json(json!({"error":e.to_string()})),
        )
            .into_response(),
        Err(_) => (
            StatusCode::GATEWAY_TIMEOUT,
            Json(json!({"error":"MCP discovery timed out"})),
        )
            .into_response(),
    }
}
#[derive(serde::Deserialize)]
struct McpCallRequest {
    tool: String,
    #[serde(default)]
    arguments: Value,
}
async fn mcp_call(
    State(s): State<AppState>,
    headers: HeaderMap,
    axum::extract::Path(name): axum::extract::Path<String>,
    Json(req): Json<McpCallRequest>,
) -> impl IntoResponse {
    if !authorized(&headers, &s.token) {
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({"error":"unauthorized"})),
        )
            .into_response();
    }
    if let Err(r) = scope("mcp:call") {
        return r;
    }
    let _permit = match s.mcp_slots.clone().try_acquire_owned() {
        Ok(v) => v,
        Err(_) => {
            return (
                StatusCode::TOO_MANY_REQUESTS,
                Json(json!({"error":"MCP concurrency limit reached"})),
            )
                .into_response()
        }
    };
    if req.tool.is_empty()
        || req.tool.len() > 128
        || !req
            .tool
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-' || b == b'.')
    {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({"error":"invalid MCP tool name"})),
        )
            .into_response();
    }
    let audit = json!({"server":name,"tool":req.tool});
    let _ = s.store.event("mcp.tool.call.started", &audit.to_string());
    let started = std::time::Instant::now();
    match s.mcp.call_tool(&name, &req.tool, req.arguments).await {
        Ok(result) => {
            let _ = s.store.event(
                "mcp.tool.call.completed",
                &json!({"server":name,"tool":req.tool,"elapsed_ms":started.elapsed().as_millis()})
                    .to_string(),
            );
            (
                StatusCode::OK,
                Json(json!({"server":name,"tool":req.tool,"result":result})),
            )
                .into_response()
        }
        Err(e) => {
            let message = e.to_string();
            let _=s.store.event("mcp.tool.call.failed",&json!({"server":name,"tool":req.tool,"elapsed_ms":started.elapsed().as_millis(),"class":if message.contains("denied"){"denied"}else if message.contains("timed out"){"timeout"}else{"transport_or_protocol"}}).to_string());
            let status = if message.contains("denied") || message.contains("not configured") {
                StatusCode::FORBIDDEN
            } else if message.contains("timed out") {
                StatusCode::GATEWAY_TIMEOUT
            } else {
                StatusCode::BAD_GATEWAY
            };
            (status, Json(json!({"error":message}))).into_response()
        }
    }
}

pub async fn serve(cfg: Config) -> anyhow::Result<()> {
    let store = Store::open(&cfg.storage.database)?;
    let startup_now = chrono::Utc::now().timestamp();
    let recovered = store.recover_interrupted_local_workflows(
        startup_now,
        cfg.automation.max_runtime_seconds as i64 + 60,
    )?;
    if recovered > 0 {
        tracing::warn!(
            recovered,
            "recovered interrupted local workflow runs after restart"
        );
    }
    let armed = store.arm_startup_local_workflows(startup_now)?;
    if armed > 0 {
        tracing::info!(armed, "armed startup-triggered local workflows");
    }
    let router = ModelRouter::new(&cfg, store.clone())?;
    let workspace_root = std::fs::canonicalize(&cfg.workspace.root)?;
    let automation = AutomationEngine::new(
        store.clone(),
        cfg.automation.clone(),
        workspace_root.clone(),
    );
    let workspace = Workspace::new(workspace_root.clone())?;
    let orchestrator = Orchestrator::new(store.clone());
    let state = AppState {
        token: cfg.api_token(),
        cfg: Arc::new(cfg.clone()),
        store,
        router,
        automation: automation.clone(),
        workspace,
        workspace_root,
        orchestrator,
        workflow_slots: Arc::new(tokio::sync::Semaphore::new(1)),
        chat_slots: Arc::new(tokio::sync::Semaphore::new(2)),
        mcp_slots: Arc::new(tokio::sync::Semaphore::new(4)),
        mcp: std::sync::Arc::new(crate::mcp_client::McpManager::new(Arc::new(cfg.clone()))),
        ptys: crate::pty_pool::PtyPool::default(),
    };
    let ws_port = cfg
        .server
        .bind
        .rsplit(':')
        .next()
        .and_then(|port| port.parse::<u16>().ok())
        .unwrap_or(8787)
        + 1;
    crate::dashboard::spawn(std::sync::Arc::new(state.clone()), ws_port);
    let app = Router::new()
        .route("/", get(crate::dashboard::page))
        .route("/dashboard", get(crate::dashboard::page))
        .route("/health", get(health))
        .route("/v1/capabilities", get(capabilities))
        .route("/v1/mcp/servers", get(mcp_servers))
        .route("/v1/mcp/{name}/tools", get(mcp_tools))
        .route("/v1/mcp/{name}/call", post(mcp_call))
        .route("/v1/security/policy", get(security_policy))
        .route("/v1/events", get(event_feed))
        .route("/v1/events/stream", get(event_stream))
        .route("/v1/event", get(event_stream))
        .route("/v1/status", get(status))
        .route("/v1/chat", post(chat))
        .route("/v1/tools/code", post(tools_code))
        .route("/v1/tools/new", post(tools_new))
        .route("/v1/tools/diff", post(tools_diff))
        .route("/v1/tools/reverse", post(tools_reverse))
        .route("/v1/tools/port", post(tools_port))
        .route("/v1/tools/capabilities", get(tools_capabilities))
        .route("/v1/lsp/query", post(lsp_query))
        .route("/v1/chat/stream", post(chat_stream))
        .route("/v1/context/plan", post(context_plan))
        .route("/v1/memory", post(memory_create))
        .route("/v1/memory/search", post(memory_search))
        .route("/v1/memory/{id}/forget", post(memory_forget))
        .route("/v1/extensions/skills", get(extensions_skills))
        .route("/v1/extensions/plugins", get(extensions_plugins))
        .route(
            "/v1/local/workflows",
            get(local_workflows_list).post(local_workflow_create),
        )
        .route(
            "/v1/local/workflows/validate",
            post(local_workflow_validate),
        )
        .route("/v1/local/workflows/export", get(workflows_export))
        .route("/v1/local/workflows/import", post(workflows_import))
        .route("/v1/local/workflows/{id}/runs", get(local_workflow_runs))
        .route(
            "/v1/local/workflows/{id}/approve",
            post(local_workflow_approve),
        )
        .route(
            "/v1/local/workflows/{id}/disable",
            post(local_workflow_disable),
        )
        .route("/v1/local/workflows/{id}/run", post(local_workflow_run))
        .route("/v1/automations", post(create_automation))
        .route("/v1/automations/{id}/approve", post(approve_automation))
        .route("/v1/workspace/files", get(workspace_list))
        .route("/v1/workspace/read", post(workspace_read))
        .route("/v1/workspace/write", post(workspace_write))
        .route("/v1/tasks", get(list_tasks).post(create_task))
        .route("/v1/tasks/claim", post(claim_task))
        .route("/v1/tasks/{id}/heartbeat", post(heartbeat_task))
        .route("/v1/tasks/{id}/complete", post(complete_task))
        .layer(axum::extract::DefaultBodyLimit::max(2 * 1024 * 1024))
        .with_state(state.clone());
    let app = crate::ext_compat::register(app);
    let app = crate::api_contract::register(app).with_state(state.clone());
    let local_state = state.clone();
    let local_tick = cfg.automation.tick_seconds.max(2);
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(Duration::from_secs(local_tick));
        interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            interval.tick().await;
            run_due_local_workflows(local_state.clone()).await;
        }
    });
    let tick = cfg.automation.tick_seconds;
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(Duration::from_secs(tick));
        interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            interval.tick().await;
            automation.run_due().await;
        }
    });
    let mcp_manager = state.mcp.clone();
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(Duration::from_secs(60));
        interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            interval.tick().await;
            let reaped = mcp_manager.reap_idle().await;
            if reaped > 0 {
                tracing::info!(reaped, "reaped idle MCP connections");
            }
        }
    });
    let addr: SocketAddr = cfg.server.bind.parse()?;
    tracing::info!(%addr,"AflyxCode server listening");
    let listener = tokio::net::TcpListener::bind(addr).await?;
    axum::serve(listener, app).await?;
    Ok(())
}

#[cfg(test)]
mod sse_tests {
    use super::*;
    use axum::http::HeaderValue;

    #[test]
    fn last_event_id_reanuda_desde_cursor() {
        let mut headers = HeaderMap::new();
        assert_eq!(last_event_id(&headers), 0);
        headers.insert("last-event-id", HeaderValue::from_static("42"));
        assert_eq!(last_event_id(&headers), 42);
        headers.insert("last-event-id", HeaderValue::from_static("no-numerico"));
        assert_eq!(last_event_id(&headers), 0);
    }
}
