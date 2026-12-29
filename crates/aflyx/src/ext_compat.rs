//! Extensiones de producto 1.0 sobre el contrato base.
//!
//! El contrato base no cubre un conjunto de capacidades de producto: estado agregado de
//! sesión, no leídos, conversaciones laterales, reanudación, timeline,
//! conectores MCP/CLI con cuentas, marketplace Git, emparejamiento remoto,
//! voz (ASR/TTS), bots IM, búsqueda difusa y worktrees con staging.
//!
//! Este módulo las expone como `/api/ext/*` con efectos reales. Las llamadas
//! que dependen de un servicio externo se hacen de verdad (HTTP o git) y
//! nunca se simula éxito: si falta configuración se devuelve un error 400
//! accionable, no un 200 falso.

use axum::{
    Json, Router,
    body::to_bytes,
    extract::{Request, State},
    http::{Method, StatusCode},
    response::{IntoResponse, Response},
    routing::any,
};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, Instant},
};

use crate::server::AppState;

const GLOBAL: &str = "__ext__";
const MAX_BODY: usize = 16 * 1024 * 1024;

/// Registra las rutas de extensiones. Se llama antes de `with_state`.
pub(crate) fn register(router: Router<AppState>) -> Router<AppState> {
    router
        .route("/api/ext", any(dispatch))
        .route("/api/ext/{*tail}", any(dispatch))
        .route("/v1/chat/completions", any(dispatch))
        .route("/dashboard", axum::routing::get(crate::dashboard::page))
        .route(
            "/dashboard/ws",
            axum::routing::get(crate::dashboard::ws_info),
        )
}

async fn dispatch(State(state): State<AppState>, request: Request) -> Response {
    if !crate::server::authorized(request.headers(), &state.token) {
        return error(StatusCode::UNAUTHORIZED, "missing or invalid bearer token");
    }
    let method = request.method().clone();
    let path = request.uri().path().to_string();
    let query = request.uri().query().unwrap_or("").to_string();
    let signature_header = request
        .headers()
        .get("x-hub-signature-256")
        .and_then(|value| value.to_str().ok())
        .unwrap_or("")
        .to_string();
    let body = if matches!(
        method,
        Method::POST | Method::PUT | Method::PATCH | Method::DELETE
    ) {
        match to_bytes(request.into_body(), MAX_BODY).await {
            Ok(bytes) => bytes,
            Err(_) => return error(StatusCode::PAYLOAD_TOO_LARGE, "body too large"),
        }
    } else {
        axum::body::Bytes::new()
    };
    let payload: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
    let trimmed = path.trim_start_matches("/api/ext").trim_start_matches('/');
    let parts: Vec<&str> = trimmed.split('/').filter(|p| !p.is_empty()).collect();
    let pct = |value: &str| pct_decode(value);

    match (method, parts.as_slice()) {
        // ---------- sesiones ----------
        (Method::GET, ["sessions", id, "status"]) => {
            let id = pct(id);
            let meta = state.store.session_metadata(&id).unwrap_or(json!({}));
            let sessions = state.store.list_sessions(500).unwrap_or_default();
            let subagents: Vec<_> = sessions
                .iter()
                .filter(|s| {
                    s.get("metadata")
                        .and_then(|m| m.get("parentId"))
                        .and_then(Value::as_str)
                        == Some(id.as_str())
                })
                .cloned()
                .collect();
            let sides = global_prefix(&state, &format!("ext:side:{id}:"));
            let events = state.store.list_events_since(0, 1000).unwrap_or_default();
            let jobs: Vec<_> = events
                .iter()
                .filter(|e| e.get("session").and_then(Value::as_str) == Some(id.as_str()))
                .cloned()
                .collect();
            data(json!({
                "session": id,
                "environment": meta.get("environment").cloned().unwrap_or(json!({"workspace": state.workspace_root.display().to_string()})),
                "changeRequests": meta.get("changeRequests").cloned().unwrap_or(json!([])),
                "subagents": subagents,
                "sideConversations": sides,
                "backgroundJobs": jobs,
                "unread": meta.get("unread").cloned().unwrap_or(json!(false)),
                "archived": meta.get("archived").cloned().unwrap_or(json!(false)),
                "updatedAt": meta.get("updatedAt").cloned().unwrap_or(json!(unix_now())),
            }))
        }
        (Method::POST, ["sessions", id, "read"]) => {
            let id = pct(id);
            let _ = state
                .store
                .update_session(&id, &json!({"unread": false, "readAt": unix_now()}));
            data(json!({"session": id, "unread": false, "readAt": unix_now()}))
        }
        (Method::POST, ["sessions", id, "unread"]) => {
            let id = pct(id);
            let _ = state
                .store
                .update_session(&id, &json!({"unread": true, "unreadAt": unix_now()}));
            data(json!({"session": id, "unread": true}))
        }
        (Method::POST, ["sessions", "archive-all"]) => {
            let sessions = state.store.list_sessions(1000).unwrap_or_default();
            let mut archived = 0usize;
            for session in sessions {
                if let Some(id) = session.get("id").and_then(Value::as_str) {
                    if state
                        .store
                        .update_session(id, &json!({"archived": true, "archivedAt": unix_now()}))
                        .is_ok()
                    {
                        archived += 1;
                    }
                }
            }
            data(json!({"archived": archived}))
        }
        (Method::POST, ["sessions", id, "side"]) => {
            let id = pct(id);
            let title = payload
                .get("title")
                .and_then(Value::as_str)
                .unwrap_or("Conversación lateral")
                .to_string();
            let side_id = format!("side-{id}-{}", unix_now());
            if let Err(why) = state.store.create_session(&side_id) {
                return error(StatusCode::BAD_REQUEST, &why.to_string());
            }
            let copied = state.store.fork_session(&id, &side_id).unwrap_or(0);
            let _ = state.store.update_session(
                &side_id,
                &json!({
                    "title": title,
                    "sideOf": id,
                    "parentSource": id,
                    "createdAt": unix_now(),
                }),
            );
            let _ = global_set(
                &state,
                &format!("ext:side:{id}:{side_id}"),
                &json!({"id": side_id, "title": title, "createdAt": unix_now()}),
            );
            data(json!({"id": side_id, "parent": id, "copiedMessages": copied}))
        }
        (Method::GET, ["sessions", id, "sides"]) => {
            let id = pct(id);
            data(Value::Array(global_prefix(
                &state,
                &format!("ext:side:{id}:"),
            )))
        }
        (Method::POST, ["sessions", id, "resume"]) => {
            let id = pct(id);
            let meta = state.store.session_metadata(&id).unwrap_or(json!({}));
            let count = meta.get("resumeCount").and_then(Value::as_u64).unwrap_or(0) + 1;
            let _ = state.store.update_session(
                &id,
                &json!({"resumedAt": unix_now(), "resumeCount": count, "pending": false}),
            );
            data(json!({"id": id, "resumed": true, "resumeCount": count, "resumedAt": unix_now()}))
        }
        (Method::GET, ["sessions", id, "timeline"]) => {
            let id = pct(id);
            let events = state.store.list_events_since(0, 2000).unwrap_or_default();
            let mut nodes = Vec::new();
            let mut blockers = Vec::new();
            let mut completed = 0usize;
            for event in &events {
                if event.get("session").and_then(Value::as_str) != Some(id.as_str()) {
                    continue;
                }
                let status = event
                    .get("status")
                    .and_then(Value::as_str)
                    .unwrap_or("info");
                if status == "failed" || status == "blocked" {
                    blockers.push(event.clone());
                }
                if status == "completed" || status == "done" {
                    completed += 1;
                }
                nodes.push(json!({
                    "id": event.get("id").cloned().unwrap_or(Value::Null),
                    "kind": event.get("kind").cloned().unwrap_or(json!("event")),
                    "status": status,
                    "summary": event.get("message").cloned().unwrap_or(json!("")),
                    "at": event.get("createdAt").cloned().unwrap_or(json!(0)),
                }));
            }
            let total = nodes.len().max(1);
            data(json!({
                "session": id,
                "nodes": nodes,
                "blockers": blockers,
                "progress": {"completed": completed, "total": total, "ratio": completed as f64 / total as f64},
                "generatedAt": unix_now(),
            }))
        }
        (Method::GET, ["sessions", id, "reminders"]) => {
            let id = pct(id);
            let meta = state.store.session_metadata(&id).unwrap_or(json!({}));
            data(meta.get("reminder").cloned().unwrap_or(json!({
                "enabled": false, "afterMessages": 0, "cooldownSeconds": 300
            })))
        }
        (Method::PUT, ["sessions", id, "reminders"]) => {
            let id = pct(id);
            let reminder = json!({
                "enabled": payload.get("enabled").and_then(Value::as_bool).unwrap_or(true),
                "afterMessages": payload.get("afterMessages").and_then(Value::as_u64).unwrap_or(10),
                "cooldownSeconds": payload.get("cooldownSeconds").and_then(Value::as_u64).unwrap_or(300),
                "updatedAt": unix_now(),
            });
            if let Err(why) = state
                .store
                .update_session(&id, &json!({"reminder": reminder}))
            {
                return error(StatusCode::BAD_REQUEST, &why.to_string());
            }
            data(reminder)
        }
        (Method::GET, ["sessions", id, "compaction"]) => {
            let id = pct(id);
            let meta = state.store.session_metadata(&id).unwrap_or(json!({}));
            data(meta.get("compaction").cloned().unwrap_or(Value::Null))
        }
        (Method::POST, ["sessions", id, "compaction", "preview"]) => {
            let id = pct(id);
            let messages = payload
                .get("messages")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            if messages.is_empty() {
                return error(StatusCode::BAD_REQUEST, "messages[] required");
            }
            let keep = payload
                .get("keepRecent")
                .and_then(Value::as_u64)
                .unwrap_or(4) as usize;
            let chars: usize = messages
                .iter()
                .map(|m| {
                    m.as_str()
                        .map(str::len)
                        .or_else(|| m.get("content").and_then(Value::as_str).map(str::len))
                        .unwrap_or(0)
                })
                .sum();
            let text: Vec<String> = messages
                .iter()
                .map(|m| {
                    m.as_str()
                        .map(ToString::to_string)
                        .or_else(|| {
                            m.get("content")
                                .and_then(Value::as_str)
                                .map(ToString::to_string)
                        })
                        .unwrap_or_default()
                })
                .collect();
            let head: Vec<_> = text
                .iter()
                .take(text.len().saturating_sub(keep))
                .cloned()
                .collect();
            let tail: Vec<_> = text
                .iter()
                .skip(text.len().saturating_sub(keep))
                .cloned()
                .collect();
            let summary = json!({
                "messages": messages.len(),
                "keptRecent": keep,
                "olderSummarized": head.len(),
                "summary": format!("{} mensajes anteriores; {} caracteres; foco: {}", head.len(), chars, head.last().cloned().unwrap_or_default().chars().take(240).collect::<String>()),
                "recent": tail,
                "estimatedTokens": chars / 4,
                "preview": true,
            });
            if payload
                .get("apply")
                .and_then(Value::as_bool)
                .unwrap_or(false)
            {
                let _ = state
                    .store
                    .update_session(&id, &json!({"compaction": summary}));
            }
            data(summary)
        }
        (Method::GET, ["sessions", id, "references"]) => {
            let id = pct(id);
            let meta = state.store.session_metadata(&id).unwrap_or(json!({}));
            data(meta.get("references").cloned().unwrap_or(json!([])))
        }
        (Method::POST, ["sessions", id, "references"]) => {
            let id = pct(id);
            let mut refs = state
                .store
                .session_metadata(&id)
                .ok()
                .and_then(|m| m.get("references").cloned())
                .and_then(|v| v.as_array().cloned())
                .unwrap_or_default();
            let mut added = 0usize;
            if let Some(session) = payload.get("sessionID").and_then(Value::as_str) {
                refs.push(json!({"kind":"session","id":session}));
                added += 1;
            }
            if let Some(path) = payload.get("path").and_then(Value::as_str) {
                let resolved = safe_join(&state.workspace_root, path);
                match resolved {
                    Ok(path) => {
                        refs.push(json!({"kind":"file","path":path.display().to_string()}));
                        added += 1;
                    }
                    Err(why) => return error(StatusCode::BAD_REQUEST, &why.to_string()),
                }
            }
            if added == 0 {
                return error(StatusCode::BAD_REQUEST, "sessionID or path required");
            }
            let _ = state
                .store
                .update_session(&id, &json!({"references": refs}));
            data(json!({"added": added, "references": refs}))
        }
        (Method::POST, ["sessions", "import"]) => {
            let source = payload
                .get("source")
                .and_then(Value::as_str)
                .unwrap_or("deepseek");
            let conversations = payload
                .get("conversations")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            if conversations.is_empty() {
                return error(StatusCode::BAD_REQUEST, "conversations[] required");
            }
            let mut imported = 0usize;
            for conv in conversations {
                let title = conv
                    .get("title")
                    .and_then(Value::as_str)
                    .unwrap_or("Importada");
                let id = format!("import-{}-{}", source, short_hash(title.as_bytes()));
                let _ = state.store.create_session(&id);
                let _ = state.store.update_session(
                    &id,
                    &json!({
                        "title": title,
                        "importedFrom": source,
                        "importedAt": unix_now(),
                    }),
                );
                if let Some(messages) = conv.get("messages").and_then(Value::as_array) {
                    for message in messages {
                        let role = message
                            .get("role")
                            .and_then(Value::as_str)
                            .unwrap_or("user");
                        let content = message.get("content").and_then(Value::as_str).unwrap_or("");
                        let _ = state.store.append_message(&id, role, content);
                    }
                }
                imported += 1;
            }
            data(json!({"imported": imported, "source": source}))
        }
        (Method::GET, ["sessions", id, "instructions"]) => {
            let id = pct(id);
            let mut sources = Vec::new();
            for (name, path) in [
                ("agents", state.workspace_root.join("AGENTS.md")),
                ("legacy", state.workspace_root.join("INSTRUCTIONS.md")),
                (
                    "project",
                    state.workspace_root.join(".aflyx/instructions.md"),
                ),
            ] {
                if let Ok(text) = std::fs::read_to_string(&path) {
                    sources.push(json!({
                        "source": name,
                        "path": path.display().to_string(),
                        "sha256": short_hash(text.as_bytes()),
                        "bytes": text.len(),
                    }));
                }
            }
            let meta = state.store.session_metadata(&id).unwrap_or(json!({}));
            data(json!({
                "session": id,
                "sources": sources,
                "overrides": meta.get("instructionOverrides").cloned().unwrap_or(json!([])),
            }))
        }

        // ---------- conectores MCP / CLI ----------
        (Method::GET, ["connectors"]) => {
            data(Value::Array(global_prefix(&state, "ext:connector:")))
        }
        (Method::POST, ["connectors"]) => {
            let name = match payload.get("name").and_then(Value::as_str) {
                Some(name) if !name.is_empty() => name.to_string(),
                _ => return error(StatusCode::BAD_REQUEST, "name required"),
            };
            let kind = payload.get("kind").and_then(Value::as_str).unwrap_or("mcp");
            if !matches!(kind, "mcp" | "cli" | "http") {
                return error(StatusCode::BAD_REQUEST, "kind must be mcp, cli or http");
            }
            let mut record = json!({
                "name": name,
                "kind": kind,
                "command": payload.get("command").cloned().unwrap_or(Value::Null),
                "url": payload.get("url").cloned().unwrap_or(Value::Null),
                "headers": payload.get("headers").cloned().unwrap_or(json!({})),
                "enabled": payload.get("enabled").and_then(Value::as_bool).unwrap_or(true),
                "onDemand": payload.get("onDemand").and_then(Value::as_bool).unwrap_or(true),
                "accounts": [],
                "updatedAt": unix_now(),
            });
            if let Some(existing) = global_get(&state, &format!("ext:connector:{name}")) {
                if let Some(accounts) = existing.get("accounts") {
                    record["accounts"] = accounts.clone();
                }
            }
            if let Some(url) = payload.get("url").and_then(Value::as_str) {
                if payload
                    .get("probe")
                    .and_then(Value::as_bool)
                    .unwrap_or(false)
                {
                    let probe_url = url.to_string();
                    let result = tokio::task::spawn_blocking(move || {
                        blocking_http("GET", &probe_url, &[], None, None, 5)
                    })
                    .await;
                    match result {
                        Ok(Ok((status, _))) if status < 500 => {}
                        Ok(Ok((status, _))) => {
                            return error(
                                StatusCode::BAD_GATEWAY,
                                &format!("connector probe returned {status}"),
                            );
                        }
                        Ok(Err(why)) => {
                            return error(
                                StatusCode::BAD_GATEWAY,
                                &format!("connector probe failed: {why}"),
                            );
                        }
                        Err(why) => {
                            return error(StatusCode::INTERNAL_SERVER_ERROR, &why.to_string());
                        }
                    }
                }
            }
            if let Err(why) = global_set(&state, &format!("ext:connector:{name}"), &record) {
                return error(StatusCode::BAD_REQUEST, &why.to_string());
            }
            data(record)
        }
        (Method::DELETE, ["connectors", name]) => {
            let name = pct(name);
            global_delete(&state, &format!("ext:connector:{name}"));
            data(json!({"removed": name}))
        }
        (Method::GET, ["connectors", name, "accounts"]) => {
            let name = pct(name);
            let record = global_get(&state, &format!("ext:connector:{name}")).unwrap_or(json!({}));
            data(record.get("accounts").cloned().unwrap_or(json!([])))
        }
        (Method::POST, ["connectors", name, "auth"]) => {
            connector_auth(&state, &pct(name), &payload).await
        }
        (Method::POST, ["oauth", attempt, "complete"]) => {
            oauth_complete(&state, &pct(attempt), &payload).await
        }
        (Method::DELETE, ["oauth", attempt]) => {
            global_delete(&state, &format!("ext:oauth:{}", pct(attempt)));
            data(json!({"cancelled": pct(attempt)}))
        }
        (Method::POST, ["connectors", "import"]) => {
            let sources = payload.get("sources").cloned().unwrap_or(json!([]));
            let Some(list) = sources.as_array() else {
                return error(StatusCode::BAD_REQUEST, "sources[] required");
            };
            if list.is_empty() {
                return error(StatusCode::BAD_REQUEST, "sources[] required");
            }
            let mut imported = Vec::new();
            let mut skipped = Vec::new();
            for source in list {
                let path = source.get("path").and_then(Value::as_str).unwrap_or("");
                let format = source.get("format").and_then(Value::as_str).unwrap_or("");
                let label = source
                    .get("name")
                    .and_then(Value::as_str)
                    .unwrap_or("source");
                if path.is_empty() || format.is_empty() {
                    skipped.push(json!({"source": label, "reason": "path and format required"}));
                    continue;
                }
                match format {
                    "toml-servers" => {
                        let Ok(text) = std::fs::read_to_string(path) else {
                            skipped.push(json!({"source": label, "reason": "unreadable"}));
                            continue;
                        };
                        let Ok(value) = text.parse::<toml::Value>() else {
                            skipped.push(json!({"source": label, "reason": "invalid toml"}));
                            continue;
                        };
                        let Some(servers) = value.get("mcp_servers").and_then(|v| v.as_table())
                        else {
                            skipped.push(json!({"source": label, "reason": "mcp_servers missing"}));
                            continue;
                        };
                        for (name, spec) in servers {
                            let command =
                                spec.get("command").and_then(|v| v.as_str()).unwrap_or("");
                            let args: Vec<String> = spec
                                .get("args")
                                .and_then(|v| v.as_array())
                                .map(|a| {
                                    a.iter()
                                        .filter_map(|v| v.as_str().map(ToString::to_string))
                                        .collect()
                                })
                                .unwrap_or_default();
                            let record = json!({
                                "name": name, "kind": "mcp", "command": command,
                                "args": args, "importedFrom": label,
                                "enabled": true, "onDemand": true, "accounts": [],
                                "updatedAt": unix_now(),
                            });
                            let _ = global_set(&state, &format!("ext:connector:{name}"), &record);
                            imported.push(name.clone());
                        }
                    }
                    "json-servers" => {
                        let Ok(text) = std::fs::read_to_string(path) else {
                            skipped.push(json!({"source": label, "reason": "unreadable"}));
                            continue;
                        };
                        let Ok(value) = serde_json::from_str::<Value>(&text) else {
                            skipped.push(json!({"source": label, "reason": "invalid json"}));
                            continue;
                        };
                        let Some(servers) = value.get("mcpServers").and_then(Value::as_object)
                        else {
                            skipped.push(json!({"source": label, "reason": "mcpServers missing"}));
                            continue;
                        };
                        for (name, spec) in servers {
                            let record = json!({
                                "name": name, "kind": "mcp",
                                "command": spec.get("command").cloned().unwrap_or(Value::Null),
                                "args": spec.get("args").cloned().unwrap_or(json!([])),
                                "env": spec.get("env").cloned().unwrap_or(json!({})),
                                "importedFrom": label, "enabled": true, "onDemand": true,
                                "accounts": [], "updatedAt": unix_now(),
                            });
                            let _ = global_set(&state, &format!("ext:connector:{name}"), &record);
                            imported.push(name.clone());
                        }
                    }
                    _ => skipped.push(json!({"source": label, "reason": "unsupported format"})),
                }
            }
            data(json!({"imported": imported, "skipped": skipped}))
        }
        (Method::GET, ["connectors", name, "tools"]) => {
            let name = pct(name);
            match state.mcp.list_tools(&name, None).await {
                Ok(value) => data(value),
                Err(why) => error(StatusCode::BAD_REQUEST, &why.to_string()),
            }
        }

        // ---------- marketplace Git ----------
        (Method::GET, ["marketplace", "plugins"]) => {
            let roots = plugin_roots(&state);
            let list: Vec<_> = crate::extensions::discover_plugins(&roots)
                .into_iter()
                .map(|(path, manifest)| {
                    json!({
                        "path": path.display().to_string(),
                        "name": manifest.id,
                        "version": manifest.version,
                        "description": manifest.description,
                    })
                })
                .collect();
            data(Value::Array(list))
        }
        (Method::GET, ["marketplace", "sources"]) => {
            data(Value::Array(global_prefix(&state, "ext:market:source:")))
        }
        (Method::POST, ["marketplace", "sources"]) => {
            let name = payload
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or("source")
                .to_string();
            let url = match payload.get("url").and_then(Value::as_str) {
                Some(url) if !url.is_empty() => url.to_string(),
                _ => return error(StatusCode::BAD_REQUEST, "url required"),
            };
            let mut probe_url = url.clone();
            if let Some(token_env) = payload.get("tokenEnv").and_then(Value::as_str) {
                if let Ok(token) = std::env::var(token_env) {
                    probe_url = inject_token(&url, &token);
                }
            }
            match git(
                &["ls-remote", "--heads", &probe_url],
                &state.workspace_root,
                8,
            ) {
                Ok((true, _)) => {}
                Ok((false, stderr)) => return error(StatusCode::BAD_REQUEST, &stderr),
                Err(why) => return error(StatusCode::BAD_GATEWAY, &why.to_string()),
            }
            let record = json!({
                "name": name, "url": url,
                "tokenEnv": payload.get("tokenEnv").cloned().unwrap_or(Value::Null),
                "private": payload.get("private").and_then(Value::as_bool).unwrap_or(false),
                "updatedAt": unix_now(),
            });
            if let Err(why) = global_set(&state, &format!("ext:market:source:{name}"), &record) {
                return error(StatusCode::BAD_REQUEST, &why.to_string());
            }
            data(record)
        }
        (Method::POST, ["marketplace", "install"]) => {
            let source = payload.get("source").and_then(Value::as_str).unwrap_or("");
            let plugin = payload.get("plugin").and_then(Value::as_str).unwrap_or("");
            if source.is_empty() || plugin.is_empty() {
                return error(StatusCode::BAD_REQUEST, "source and plugin required");
            }
            if !safe_name(plugin) {
                return error(StatusCode::BAD_REQUEST, "invalid plugin name");
            }
            let record = match global_get(&state, &format!("ext:market:source:{source}")) {
                Some(value) => value,
                None => return error(StatusCode::NOT_FOUND, "marketplace source not found"),
            };
            let mut url = record
                .get("url")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            if let Some(token_env) = record.get("tokenEnv").and_then(Value::as_str) {
                if let Ok(token) = std::env::var(token_env) {
                    url = inject_token(&url, &token);
                }
            }
            let target_root = plugin_roots(&state)
                .first()
                .cloned()
                .unwrap_or_else(|| state.workspace_root.join(".aflyx/plugins"));
            let target = target_root.join(plugin);
            if target.exists() {
                let _ = git(
                    &["-C", target.to_string_lossy().as_ref(), "pull", "--ff-only"],
                    &state.workspace_root,
                    20,
                );
            } else {
                if let Err(why) = std::fs::create_dir_all(&target_root) {
                    return error(StatusCode::BAD_REQUEST, &why.to_string());
                }
                match git(
                    &[
                        "clone",
                        "--depth",
                        "1",
                        &url,
                        target.to_string_lossy().as_ref(),
                    ],
                    &state.workspace_root,
                    60,
                ) {
                    Ok((true, _)) => {}
                    Ok((false, stderr)) => return error(StatusCode::BAD_GATEWAY, &stderr),
                    Err(why) => return error(StatusCode::BAD_GATEWAY, &why.to_string()),
                }
            }
            let manifest =
                target.join("plugin.toml").exists() || target.join("package.json").exists();
            if !manifest {
                return error(
                    StatusCode::UNPROCESSABLE_ENTITY,
                    "plugin manifest not found",
                );
            }
            let commit = git(
                &["-C", target.to_string_lossy().as_ref(), "rev-parse", "HEAD"],
                &state.workspace_root,
                5,
            )
            .ok()
            .map(|(_, out)| out.trim().to_string())
            .unwrap_or_default();
            data(json!({"name": plugin, "path": target.display().to_string(), "commit": commit}))
        }
        (Method::DELETE, ["marketplace", "plugins", name]) => {
            let name = pct(name);
            if !safe_name(&name) {
                return error(StatusCode::BAD_REQUEST, "invalid plugin name");
            }
            let mut removed = false;
            for root in plugin_roots(&state) {
                let target = root.join(&name);
                if target.exists()
                    && safe_join(&state.workspace_root, target.to_string_lossy().as_ref()).is_ok()
                {
                    removed |= std::fs::remove_dir_all(&target).is_ok();
                }
            }
            data(json!({"name": name, "removed": removed}))
        }

        // ---------- acceso remoto ----------
        (Method::POST, ["mcp", "oauth", "start"]) => {
            let server = payload.get("server").and_then(Value::as_str).unwrap_or("");
            let authorization = payload
                .get("authorizationEndpoint")
                .and_then(Value::as_str)
                .unwrap_or("");
            let token_endpoint = payload
                .get("tokenEndpoint")
                .and_then(Value::as_str)
                .unwrap_or("");
            let client_id = payload
                .get("clientId")
                .and_then(Value::as_str)
                .unwrap_or("");
            let redirect = payload
                .get("redirectUri")
                .and_then(Value::as_str)
                .unwrap_or("");
            let scope = payload
                .get("scope")
                .and_then(Value::as_str)
                .unwrap_or("mcp.read");
            if server.is_empty()
                || authorization.is_empty()
                || token_endpoint.is_empty()
                || client_id.is_empty()
                || redirect.is_empty()
            {
                return error(
                    StatusCode::BAD_REQUEST,
                    "server, authorizationEndpoint, tokenEndpoint, clientId y redirectUri son obligatorios",
                );
            }
            match crate::mcp_auth::flow::start(
                server,
                authorization,
                token_endpoint,
                client_id,
                redirect,
                scope,
            ) {
                Ok(request) => match request.authorization_url() {
                    Ok(url) => data(json!({
                        "authorizationUrl": url,
                        "state": request.state,
                        "codeChallenge": request.challenge,
                        "codeChallengeMethod": "S256"
                    })),
                    Err(why) => error(StatusCode::BAD_REQUEST, &why.to_string()),
                },
                Err(why) => error(StatusCode::BAD_REQUEST, &why.to_string()),
            }
        }
        (Method::POST, ["mcp", "oauth", "complete"]) => {
            let server = payload.get("server").and_then(Value::as_str).unwrap_or("");
            let state_value = payload.get("state").and_then(Value::as_str).unwrap_or("");
            let code = payload.get("code").and_then(Value::as_str).unwrap_or("");
            let hash = payload
                .get("configHash")
                .and_then(Value::as_str)
                .unwrap_or("default");
            if server.is_empty() || state_value.is_empty() || code.is_empty() {
                return error(
                    StatusCode::BAD_REQUEST,
                    "server, state y code son obligatorios",
                );
            }
            match crate::mcp_auth::flow::complete(server, state_value, code, hash).await {
                Ok(value) => data(value),
                Err(why) => error(StatusCode::BAD_REQUEST, &why.to_string()),
            }
        }
        (Method::POST, ["webhooks", name]) => {
            let source = pct(name);
            let secret = std::env::var("AFLYX_WEBHOOK_SECRET")
                .unwrap_or_else(|_| state.token.clone().unwrap_or_default());
            let signature = if signature_header.is_empty() {
                query_param(&query, "signature").unwrap_or_default()
            } else {
                signature_header.clone()
            };
            let body = serde_json::to_vec(&payload).unwrap_or_default();
            match crate::platform::verify_webhook(&secret, &body, &signature) {
                Ok(()) => {
                    let event =
                        json!({"source":source,"event":"webhook.received","payload":payload});
                    match state.store.event("webhook.received", &event.to_string()) {
                        Ok(()) => data(json!({"accepted":true,"source":source})),
                        Err(why) => error(StatusCode::BAD_REQUEST, &why.to_string()),
                    }
                }
                Err(why) => error(StatusCode::UNAUTHORIZED, &why.to_string()),
            }
        }
        (Method::POST, ["channels", name, "send"]) => {
            let channel = pct(name);
            let text = payload.get("text").and_then(Value::as_str).unwrap_or("");
            let base =
                std::env::var("AFLYX_CHANNEL_BASE").unwrap_or_else(|_| "http://127.0.0.1:0".into());
            let token = payload
                .get("token")
                .and_then(Value::as_str)
                .map(str::to_owned)
                .unwrap_or_else(|| state.token.clone().unwrap_or_default());
            match crate::platform::send_channel(&base, &channel, text, &token).await {
                Ok(value) => data(value),
                Err(why) => error(StatusCode::BAD_REQUEST, &why.to_string()),
            }
        }
        (Method::GET, ["backends", name]) => {
            let name = pct(name);
            let command = query_param(&query, "command").unwrap_or_else(|| "true".into());
            match crate::platform::backend(
                &name,
                &state.workspace_root.display().to_string(),
                &command,
            ) {
                Ok(plan) => data(json!({"kind":name,"program":plan.program,"args":plan.args})),
                Err(why) => error(StatusCode::BAD_REQUEST, &why.to_string()),
            }
        }
        (Method::GET, ["updater", "check"]) => {
            let base = query_param(&query, "base").unwrap_or_default();
            let channel = query_param(&query, "channel").unwrap_or_else(|| "stable".into());
            if base.is_empty() {
                return error(StatusCode::BAD_REQUEST, "base requerida");
            }
            match crate::platform::check_update(&base, &channel, "0.11.0").await {
                Ok(value) => data(value),
                Err(why) => error(StatusCode::BAD_REQUEST, &why.to_string()),
            }
        }
        (Method::POST, ["licenses", "sign"]) => {
            let seed = match crate::monetization::license_seed() {
                Ok(seed) => seed,
                Err(why) => return error(StatusCode::BAD_REQUEST, &why.to_string()),
            };
            let license: crate::monetization::License =
                match serde_json::from_value(payload.clone()) {
                    Ok(license) => license,
                    Err(why) => return error(StatusCode::BAD_REQUEST, &why.to_string()),
                };
            match license.sign(&seed) {
                Ok(signed) => data(serde_json::to_value(signed).unwrap_or_default()),
                Err(why) => error(StatusCode::BAD_REQUEST, &why.to_string()),
            }
        }
        (Method::POST, ["licenses", "verify"]) => {
            let public = match crate::monetization::license_public() {
                Ok(public) => public,
                Err(why) => return error(StatusCode::BAD_REQUEST, &why.to_string()),
            };
            let license: crate::monetization::License =
                match serde_json::from_value(payload.clone()) {
                    Ok(license) => license,
                    Err(why) => return error(StatusCode::BAD_REQUEST, &why.to_string()),
                };
            match license.is_valid(&public, crate::ext_compat::unix_now()) {
                Ok(valid) => data(json!({
                    "valid": valid,
                    "tier": license.tier,
                    "holder": license.holder,
                    "features": license.features
                })),
                Err(why) => error(StatusCode::BAD_REQUEST, &why.to_string()),
            }
        }
        (Method::POST, ["billing", "invoice"]) => {
            let base = match std::env::var("AFLYX_QVAPAY_BASE") {
                Ok(base) => base,
                Err(_) => {
                    return error(StatusCode::BAD_REQUEST, "AFLYX_QVAPAY_BASE no configurada");
                }
            };
            let app = std::env::var("AFLYX_QVAPAY_APP_ID").unwrap_or_default();
            let secret = std::env::var("AFLYX_QVAPAY_APP_SECRET").unwrap_or_default();
            let amount = payload.get("amount").and_then(Value::as_f64).unwrap_or(0.0);
            let callback = payload
                .get("callbackUrl")
                .and_then(Value::as_str)
                .unwrap_or("https://localhost/callback");
            let remote = payload
                .get("remoteId")
                .and_then(Value::as_str)
                .unwrap_or("");
            match crate::monetization::create_invoice(
                &base,
                &app,
                &secret,
                amount,
                payload
                    .get("description")
                    .and_then(Value::as_str)
                    .unwrap_or("AflyxCode"),
                callback,
                remote,
            )
            .await
            {
                Ok(value) => data(value),
                Err(why) => error(StatusCode::BAD_REQUEST, &why.to_string()),
            }
        }
        (Method::POST, ["billing", "qvapay", "charge"]) => {
            let base = match std::env::var("AFLYX_QVAPAY_BASE") {
                Ok(base) => base,
                Err(_) => {
                    return error(StatusCode::BAD_REQUEST, "AFLYX_QVAPAY_BASE no configurada");
                }
            };
            let app = std::env::var("AFLYX_QVAPAY_APP_ID").unwrap_or_default();
            let secret = std::env::var("AFLYX_QVAPAY_APP_SECRET").unwrap_or_default();
            let str_field = |key: &str| {
                payload
                    .get(key)
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string()
            };
            match crate::monetization::qvapay_charge(
                &base,
                &app,
                &secret,
                &str_field("authSecret"),
                payload.get("amount").and_then(Value::as_f64).unwrap_or(0.0),
                &str_field("currency"),
                &str_field("remoteId"),
                &str_field("orderId"),
                &str_field("description"),
                &str_field("callbackUrl"),
                &str_field("idempotencyKey"),
            )
            .await
            {
                Ok(value) => data(value),
                Err(why) => error(StatusCode::BAD_REQUEST, &why.to_string()),
            }
        }
        (Method::GET, ["billing", "balance"]) => {
            let base = match std::env::var("AFLYX_QVAPAY_BASE") {
                Ok(base) => base,
                Err(_) => {
                    return error(StatusCode::BAD_REQUEST, "AFLYX_QVAPAY_BASE no configurada");
                }
            };
            let app = std::env::var("AFLYX_QVAPAY_APP_ID").unwrap_or_default();
            let secret = std::env::var("AFLYX_QVAPAY_APP_SECRET").unwrap_or_default();
            match crate::monetization::balance(&base, &app, &secret).await {
                Ok(value) => data(value),
                Err(why) => error(StatusCode::BAD_REQUEST, &why.to_string()),
            }
        }
        (Method::POST, ["billing", "callback"]) => {
            let secret = std::env::var("AFLYX_QVAPAY_WEBHOOK_SECRET").unwrap_or_default();
            let data_b64 = payload.get("data").and_then(Value::as_str).unwrap_or("");
            let token = payload.get("token").and_then(Value::as_str).unwrap_or("");
            match crate::monetization::verify_callback(data_b64, token, &secret) {
                Ok(value) => data(json!({"verified":true,"data":value})),
                Err(why) => error(StatusCode::BAD_REQUEST, &why.to_string()),
            }
        }
        (Method::POST, ["billing", "charge"]) => {
            let base = std::env::var("AFLYX_BILLING_BASE")
                .map_err(|_| ())
                .unwrap_or_default();
            if base.is_empty() {
                return error(StatusCode::BAD_REQUEST, "AFLYX_BILLING_BASE no configurada");
            }
            let amount = payload
                .get("amountCents")
                .and_then(Value::as_u64)
                .unwrap_or(0);
            let currency = payload
                .get("currency")
                .and_then(Value::as_str)
                .unwrap_or("usd");
            match crate::monetization::create_charge(&base, amount, currency).await {
                Ok(value) => data(value),
                Err(why) => error(StatusCode::BAD_REQUEST, &why.to_string()),
            }
        }
        (Method::GET, ["billing", "charge", id]) => {
            let base = std::env::var("AFLYX_BILLING_BASE")
                .map_err(|_| ())
                .unwrap_or_default();
            if base.is_empty() {
                return error(StatusCode::BAD_REQUEST, "AFLYX_BILLING_BASE no configurada");
            }
            match crate::monetization::charge_status(&base, &pct(id)).await {
                Ok(value) => data(value),
                Err(why) => error(StatusCode::BAD_REQUEST, &why.to_string()),
            }
        }
        (Method::POST, ["marketplace", "commission"]) => {
            let gross = payload
                .get("grossCents")
                .and_then(Value::as_u64)
                .unwrap_or(0);
            let rate = payload
                .get("rateBps")
                .and_then(Value::as_u64)
                .unwrap_or(1500) as u16;
            match crate::monetization::commission(gross, rate) {
                Ok(value) => data(value),
                Err(why) => error(StatusCode::BAD_REQUEST, &why.to_string()),
            }
        }
        (Method::GET, ["marketplace", "trust"]) => {
            let downloads = query_param(&query, "downloads")
                .and_then(|value| value.parse::<u64>().ok())
                .unwrap_or(0);
            let signed = matches!(query_param(&query, "signed").as_deref(), Some("1" | "true"));
            data(json!({"tier": crate::monetization::trust_tier(downloads, signed)}))
        }
        (Method::POST, ["secrets", "fetch"]) => {
            let provider = payload
                .get("provider")
                .and_then(Value::as_str)
                .unwrap_or("");
            let name = payload.get("name").and_then(Value::as_str).unwrap_or("");
            let args: Vec<String> = payload
                .get("args")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect();
            let ttl = payload
                .get("ttlSeconds")
                .and_then(Value::as_u64)
                .unwrap_or(60);
            match crate::secrets::fetch(provider, name, &args, std::time::Duration::from_secs(ttl))
            {
                Ok(value) => data(json!({
                    "provider": provider,
                    "name": name,
                    "value": value,
                    "masked": crate::credentials::mask(&value)
                })),
                Err(why) => error(StatusCode::BAD_REQUEST, &why.to_string()),
            }
        }
        (Method::POST, ["telemetry", "flush"]) => {
            match std::env::var("OTEL_EXPORTER_OTLP_ENDPOINT") {
                Ok(endpoint) if !endpoint.is_empty() => {
                    match crate::telemetry::flush_to_otlp(&endpoint).await {
                        Ok(count) => data(json!({"flushed": count})),
                        Err(why) => error(StatusCode::BAD_REQUEST, &why.to_string()),
                    }
                }
                _ => error(
                    StatusCode::BAD_REQUEST,
                    "OTEL_EXPORTER_OTLP_ENDPOINT no configurada",
                ),
            }
        }
        (Method::GET, ["memory", "profile"]) => {
            let scope = query_param(&query, "scope").unwrap_or_else(|| "global".into());
            let scope_id = query_param(&query, "scopeId").unwrap_or_else(|| "*".into());
            match state.store.search_memories(&scope, &scope_id, "", 100) {
                Ok(records) => data(crate::memory::profile(&records)),
                Err(why) => error(StatusCode::BAD_REQUEST, &why.to_string()),
            }
        }
        (Method::GET, ["context", "files"]) => {
            let budget = query_param(&query, "budget")
                .and_then(|value| value.parse::<usize>().ok())
                .unwrap_or(4000);
            data(crate::context_engine::load_context_files(
                &state.workspace_root,
                budget,
            ))
        }
        (Method::GET, ["metrics", "insights"]) => match state.store.metrics_snapshot() {
            Ok(value) => data(value),
            Err(why) => error(StatusCode::BAD_REQUEST, &why.to_string()),
        },
        (Method::GET, ["mcp", "trust", "check"]) => {
            let server = query_param(&query, "server").unwrap_or_default();
            let hash = query_param(&query, "hash").unwrap_or_default();
            if server.is_empty() || hash.is_empty() {
                return error(StatusCode::BAD_REQUEST, "server y hash son obligatorios");
            }
            data(json!({
                "server": server,
                "hash": hash,
                "trusted": crate::mcp_auth::flow::is_trusted(&server, &hash)
            }))
        }
        (Method::DELETE, ["mcp", "trust", name]) => {
            let name = pct(name);
            let path = crate::credentials::path()
                .parent()
                .map(|parent| parent.join("mcp-auth.json"))
                .unwrap_or_else(|| PathBuf::from("mcp-auth.json"));
            match crate::mcp_auth::TrustStore::load(&path) {
                Ok(mut store) => {
                    let revoked = store.revoke(&name);
                    if revoked {
                        let _ = store.save(&path);
                    }
                    data(json!({"server": name, "revoked": revoked}))
                }
                Err(why) => error(StatusCode::BAD_REQUEST, &why.to_string()),
            }
        }
        (Method::GET, ["mcp", "trust"]) => {
            let dir = crate::credentials::path()
                .parent()
                .map(|parent| parent.join("mcp-auth.json"))
                .unwrap_or_else(|| PathBuf::from("mcp-auth.json"));
            match crate::mcp_auth::TrustStore::load(&dir) {
                Ok(store) => data(json!({ "trusted": store.list() })),
                Err(why) => error(StatusCode::BAD_REQUEST, &why.to_string()),
            }
        }
        (Method::GET, ["remote"]) => {
            let devices: Vec<_> = global_prefix(&state, "ext:remote:device:");
            data(json!({
                "enabled": true,
                "loginUrl": format!("{}/ext/pair", public_base(&state)),
                "devices": devices,
            }))
        }
        (Method::POST, ["remote", "pair"]) => {
            let id = format!(
                "dev-{}",
                short_hash(format!("{}:{}", unix_now(), uuid::Uuid::new_v4()).as_bytes())
            );
            let token = format!(
                "{}{}",
                uuid::Uuid::new_v4().simple(),
                uuid::Uuid::new_v4().simple()
            );
            let ttl = payload
                .get("ttlSeconds")
                .and_then(Value::as_u64)
                .unwrap_or(300);
            let url = format!("{}/ext/pair?token={}", public_base(&state), token);
            let record = json!({
                "id": id,
                "name": payload.get("name").and_then(Value::as_str).unwrap_or("Dispositivo"),
                "createdAt": unix_now(),
                "expiresAt": unix_now() + ttl as i64,
                "tokenHint": &token[..8],
            });
            if let Err(why) = global_set(&state, &format!("ext:remote:device:{id}"), &record) {
                return error(StatusCode::BAD_REQUEST, &why.to_string());
            }
            data(json!({"device": record, "loginUrl": url, "qrPayload": url, "token": token}))
        }
        (Method::DELETE, ["remote", "devices", id]) => {
            let id = pct(id);
            global_delete(&state, &format!("ext:remote:device:{id}"));
            data(json!({"revoked": id}))
        }
        (Method::GET, ["remote", "auth"]) => data(json!({
            "version": "ext-1.0",
            "api": "/api/ext",
            "auth": "bearer",
            "capabilities": ["sessions","connectors","marketplace","voice","im","search","worktrees"],
        })),

        // ---------- voz ----------
        (Method::POST, ["voice", "transcribe"]) => voice_transcribe(&state, &payload).await,
        (Method::POST, ["voice", "speech"]) => voice_speech(&state, &payload).await,

        // ---------- IM ----------
        (Method::GET, ["im", "bots"]) => data(Value::Array(global_prefix(&state, "ext:im:"))),
        (Method::POST, ["im", "bots"]) => {
            let name = payload
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or("bot")
                .to_string();
            let platform = payload
                .get("platform")
                .and_then(Value::as_str)
                .unwrap_or("telegram");
            let token = payload.get("token").and_then(Value::as_str).unwrap_or("");
            let webhook = payload.get("webhook").and_then(Value::as_str).unwrap_or("");
            if token.is_empty() && webhook.is_empty() {
                return error(StatusCode::BAD_REQUEST, "token or webhook required");
            }
            if platform == "telegram" {
                let url = if let Some(base) = payload.get("baseUrl").and_then(Value::as_str) {
                    format!("{base}/bot{token}/getMe")
                } else {
                    format!("https://api.telegram.org/bot{token}/getMe")
                };
                let result = tokio::task::spawn_blocking(move || {
                    blocking_http("GET", &url, &[], None, None, 10)
                })
                .await;
                match result {
                    Ok(Ok((status, body))) if (200..300).contains(&status) => {
                        let value: Value = serde_json::from_slice(&body).unwrap_or(json!({}));
                        if value.get("ok").and_then(Value::as_bool) == Some(false) {
                            return error(StatusCode::BAD_REQUEST, "telegram rejected token");
                        }
                    }
                    Ok(Ok((status, body))) => {
                        return error(
                            StatusCode::BAD_REQUEST,
                            &format!(
                                "telegram getMe {status}: {}",
                                String::from_utf8_lossy(&body)
                            ),
                        );
                    }
                    Ok(Err(why)) => return error(StatusCode::BAD_GATEWAY, &why.to_string()),
                    Err(why) => return error(StatusCode::INTERNAL_SERVER_ERROR, &why.to_string()),
                }
            }
            if !token.is_empty() {
                if let Err(why) = crate::credentials::put_secret(
                    &format!("im:{name}"),
                    "im",
                    token,
                    json!({"platform": platform}),
                ) {
                    return error(StatusCode::INTERNAL_SERVER_ERROR, &why.to_string());
                }
            }
            let record = json!({
                "name": name, "platform": platform,
                "token": if token.is_empty() { Value::Null } else { json!(mask(token)) },
                "webhook": if webhook.is_empty() { Value::Null } else { json!(webhook) },
                "baseUrl": payload.get("baseUrl").cloned().unwrap_or(Value::Null),
                "createdAt": unix_now(),
            });
            if let Err(why) = global_set(&state, &format!("ext:im:{name}"), &record) {
                return error(StatusCode::BAD_REQUEST, &why.to_string());
            }
            // El token completo se guarda en memoria del proceso; el registro
            // persistido solo conserva una máscara.
            data(record)
        }
        (Method::POST, ["im", "send"]) => im_send(&state, &payload).await,

        // ---------- búsqueda / revisión ----------
        (Method::GET, ["search"]) => {
            let query = query_param(&query, "q").unwrap_or_default();
            let limit = query_param(&query, "limit")
                .and_then(|v| v.parse().ok())
                .unwrap_or(50);
            if query.trim().is_empty() {
                return error(StatusCode::BAD_REQUEST, "q required");
            }
            data(search(&state, &query, limit))
        }
        (Method::GET, ["code-review", "prs"]) => code_review_list(&state, &query).await,
        (Method::POST, ["code-review", "prs", number, "comments"]) => {
            let number = pct(number);
            code_review_comment(&state, &number, &payload).await
        }

        // ---------- worktrees / cambios ----------
        (Method::GET, ["worktrees"]) => match list_worktrees(&state) {
            Ok(value) => data(value),
            Err(why) => error(StatusCode::BAD_REQUEST, &why.to_string()),
        },
        (Method::POST, ["worktrees"]) => create_worktree(&state, &payload),
        (Method::DELETE, ["worktrees", name]) => remove_worktree(&state, &pct(name)),
        (Method::POST, ["worktrees", name, action]) => {
            worktree_action(&state, &pct(name), &pct(action), &payload)
        }
        (Method::GET, ["changes"]) => match changes(&state) {
            Ok(value) => data(value),
            Err(why) => error(StatusCode::BAD_REQUEST, &why.to_string()),
        },

        // ---------- agentes / mensajes cruzados ----------
        (Method::GET, ["agents"]) => {
            let agents: Vec<_> = state
                .cfg
                .providers
                .iter()
                .map(|provider| {
                    json!({
                        "name": provider.name,
                        "model": provider.model,
                        "concurrency": 1,
                        "limit": 1,
                        "usage": 0,
                        "members": 1,
                        "selectable": true,
                    })
                })
                .collect();
            data(
                json!({"agents": agents, "note": "concurrencia por proveedor; ampliable en config"}),
            )
        }
        (Method::POST, ["v1", "chat", "completions"]) => {
            let model = payload
                .get("model")
                .and_then(Value::as_str)
                .unwrap_or("default")
                .to_string();
            let messages = payload
                .get("messages")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            let mut parsed = Vec::new();
            for item in &messages {
                let role = match item.get("role").and_then(Value::as_str).unwrap_or("user") {
                    "system" => crate::models::Role::System,
                    "assistant" => crate::models::Role::Assistant,
                    "tool" => crate::models::Role::Tool,
                    _ => crate::models::Role::User,
                };
                let content = match item.get("content") {
                    Some(Value::String(text)) => text.clone(),
                    Some(Value::Array(parts)) => parts
                        .iter()
                        .filter_map(|part| part.get("text").and_then(Value::as_str))
                        .collect::<Vec<_>>()
                        .join(""),
                    _ => String::new(),
                };
                let mut message = crate::models::Message::text(role, content);
                message.tool_call_id = item
                    .get("tool_call_id")
                    .and_then(Value::as_str)
                    .map(str::to_owned);
                message.name = item.get("name").and_then(Value::as_str).map(str::to_owned);
                message.tool_calls = item
                    .get("tool_calls")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                    .filter_map(|call| {
                        Some(crate::models::ToolCall {
                            id: call.get("id")?.as_str()?.to_string(),
                            name: call.get("function")?.get("name")?.as_str()?.to_string(),
                            arguments: call
                                .get("function")
                                .and_then(|f| f.get("arguments"))
                                .and_then(Value::as_str)
                                .unwrap_or("{}")
                                .to_string(),
                        })
                    })
                    .collect();
                parsed.push(message);
            }
            let tools = payload
                .get("tools")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(|tool| {
                    let function = tool.get("function")?;
                    Some(crate::models::ToolSpec {
                        name: function.get("name")?.as_str()?.to_string(),
                        description: function
                            .get("description")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_string(),
                        parameters: function.get("parameters").cloned().unwrap_or(json!({})),
                    })
                })
                .collect();
            let request = crate::models::ChatRequest {
                session_id: Some(format!("openai-{}", unix_now())),
                provider: None,
                model: None,
                messages: parsed,
                max_output_tokens: payload
                    .get("max_tokens")
                    .and_then(Value::as_u64)
                    .map(|value| value as u32),
                temperature: payload
                    .get("temperature")
                    .and_then(Value::as_f64)
                    .map(|value| value as f32),
                max_cost_usd: None,
                tools,
            };
            let tools_ctx = crate::agent_tools::ToolContext::new(state.workspace_root.clone());
            match crate::agent_loop::run(
                &state.router,
                request,
                &tools_ctx,
                state.cfg.tools.max_steps,
            )
            .await
            {
                Ok(outcome) => {
                    let reply = outcome.response;
                    raw_json(
                        StatusCode::OK,
                        json!({
                            "id": format!("chatcmpl-{}", unix_now()),
                            "object": "chat.completion",
                            "created": unix_now(),
                            "model": model,
                            "choices": [{
                                "index": 0,
                                "message": {
                                    "role": "assistant",
                                    "content": reply.content,
                                    "tool_calls": reply.tool_calls.iter().map(|call| json!({
                                        "id": call.id,
                                        "type": "function",
                                        "function": {"name": call.name, "arguments": call.arguments}
                                    })).collect::<Vec<_>>()
                                },
                                "finish_reason": if reply.tool_calls.is_empty() { "stop" } else { "tool_calls" }
                            }],
                            "usage": {
                                "prompt_tokens": reply.usage.input_tokens,
                                "completion_tokens": reply.usage.output_tokens,
                                "total_tokens": reply.usage.input_tokens + reply.usage.output_tokens
                            }
                        }),
                    )
                }
                Err(why) => error(StatusCode::BAD_REQUEST, &why.to_string()),
            }
        }
        (Method::POST, ["agents", "moa"]) => {
            let text = payload.get("text").and_then(Value::as_str).unwrap_or("");
            if text.is_empty() {
                return error(StatusCode::BAD_REQUEST, "text required");
            }
            let preset: crate::agent_loop::MoaPreset = match serde_json::from_value(payload.clone())
            {
                Ok(preset) => preset,
                Err(why) => return error(StatusCode::BAD_REQUEST, &why.to_string()),
            };
            if preset.models.is_empty() || preset.max_reference_calls == 0 {
                return error(
                    StatusCode::BAD_REQUEST,
                    "models y maxReferenceCalls > 0 son obligatorios",
                );
            }
            let tools_ctx = crate::agent_tools::ToolContext::new(state.workspace_root.clone());
            let request = crate::models::ChatRequest {
                session_id: Some("moa".into()),
                provider: None,
                model: None,
                messages: vec![crate::models::Message::text(
                    crate::models::Role::User,
                    text,
                )],
                max_output_tokens: None,
                temperature: None,
                max_cost_usd: None,
                tools: Vec::new(),
            };
            match crate::agent_loop::run_moa(
                &state.router,
                request,
                &tools_ctx,
                &preset,
                state.cfg.tools.max_steps,
            )
            .await
            {
                Ok(result) => data(json!({
                    "content": result.response.content,
                    "steps": result.steps,
                    "models": preset.models.iter().map(|m| json!({"provider":m.provider,"model":m.model,"weight":m.weight})).collect::<Vec<_>>(),
                    "aggregator": preset.aggregator.model
                })),
                Err(why) => error(StatusCode::BAD_REQUEST, &why.to_string()),
            }
        }
        (Method::POST, ["agents", "team"]) => {
            let text = payload.get("text").and_then(Value::as_str).unwrap_or("");
            let specialists: Vec<String> = payload
                .get("specialists")
                .and_then(Value::as_array)
                .map(|values| {
                    values
                        .iter()
                        .filter_map(Value::as_str)
                        .map(str::to_owned)
                        .collect()
                })
                .unwrap_or_default();
            let synthesizer = payload
                .get("synthesizer")
                .and_then(Value::as_str)
                .unwrap_or("lead");
            if text.is_empty() || specialists.is_empty() {
                return error(StatusCode::BAD_REQUEST, "text and specialists required");
            }
            let tools_ctx = crate::agent_tools::ToolContext::new(state.workspace_root.clone())
                .with_permissions(state.cfg.tools.allow_write, state.cfg.tools.allow_shell)
                .with_allowed_domains(state.cfg.tools.allowed_domains.clone());
            let request = crate::models::ChatRequest {
                session_id: Some("team".into()),
                provider: None,
                model: None,
                messages: vec![crate::models::Message::text(
                    crate::models::Role::User,
                    text,
                )],
                max_output_tokens: None,
                temperature: None,
                max_cost_usd: None,
                tools: Vec::new(),
            };
            match crate::agent_loop::run_team(
                &state.router,
                request,
                &tools_ctx,
                &specialists,
                synthesizer,
                state.cfg.tools.max_steps,
            )
            .await
            {
                Ok(result) => data(json!({
                    "content": result.response.content,
                    "steps": result.steps,
                    "specialists": specialists
                })),
                Err(why) => error(StatusCode::BAD_REQUEST, &why.to_string()),
            }
        }
        (Method::POST, ["agents", "arena"]) => {
            let text = payload.get("text").and_then(Value::as_str).unwrap_or("");
            let contestants: Vec<String> = payload
                .get("contestants")
                .and_then(Value::as_array)
                .map(|values| {
                    values
                        .iter()
                        .filter_map(Value::as_str)
                        .map(str::to_owned)
                        .collect()
                })
                .unwrap_or_default();
            let judge = payload
                .get("judge")
                .and_then(Value::as_str)
                .unwrap_or("judge");
            if text.is_empty() || contestants.is_empty() {
                return error(StatusCode::BAD_REQUEST, "text and contestants required");
            }
            let tools_ctx = crate::agent_tools::ToolContext::new(state.workspace_root.clone());
            let request = crate::models::ChatRequest {
                session_id: Some("arena".into()),
                provider: None,
                model: None,
                messages: vec![crate::models::Message::text(
                    crate::models::Role::User,
                    text,
                )],
                max_output_tokens: None,
                temperature: None,
                max_cost_usd: None,
                tools: Vec::new(),
            };
            match crate::agent_loop::run_arena(
                &state.router,
                request,
                &tools_ctx,
                &contestants,
                judge,
                state.cfg.tools.max_steps,
            )
            .await
            {
                Ok(result) => data(json!({
                    "content": result.response.content,
                    "steps": result.steps,
                    "contestants": contestants
                })),
                Err(why) => error(StatusCode::BAD_REQUEST, &why.to_string()),
            }
        }
        (Method::POST, ["goals"]) => {
            let text = payload.get("text").and_then(Value::as_str).unwrap_or("");
            let rounds = payload
                .get("maxRounds")
                .and_then(Value::as_u64)
                .unwrap_or(3) as usize;
            if text.is_empty() {
                return error(StatusCode::BAD_REQUEST, "text required");
            }
            let tools_ctx = crate::agent_tools::ToolContext::new(state.workspace_root.clone())
                .with_permissions(state.cfg.tools.allow_write, state.cfg.tools.allow_shell);
            let request = crate::models::ChatRequest {
                session_id: Some("goal".into()),
                provider: None,
                model: None,
                messages: vec![crate::models::Message::text(
                    crate::models::Role::User,
                    text,
                )],
                max_output_tokens: None,
                temperature: None,
                max_cost_usd: None,
                tools: Vec::new(),
            };
            match crate::agent_loop::run_goal(
                &state.router,
                request,
                &tools_ctx,
                state.cfg.tools.max_steps,
                rounds,
            )
            .await
            {
                Ok(result) => data(json!({
                    "content": result.response.content,
                    "steps": result.steps,
                    "rounds": rounds
                })),
                Err(why) => error(StatusCode::BAD_REQUEST, &why.to_string()),
            }
        }
        (Method::POST, ["workflows", "author"]) => {
            let text = payload.get("text").and_then(Value::as_str).unwrap_or("");
            let policy = crate::local_automation::RuntimePolicy {
                workspace_root: state.workspace_root.clone(),
                allowed_executables: vec!["echo".into()],
                allowed_termux_commands: Vec::new(),
                max_runtime_seconds: 120,
                max_actions: 4,
            };
            match crate::workflow_authoring::author(text, &policy) {
                Ok(spec) => {
                    let created = state.store.create_local_workflow(&spec);
                    match created {
                        Ok(id) => data(json!({"id": id, "name": spec.name})),
                        Err(why) => error(StatusCode::BAD_REQUEST, &why.to_string()),
                    }
                }
                Err(why) => error(StatusCode::BAD_REQUEST, &why.to_string()),
            }
        }
        (Method::POST, ["agents", name, "message"]) => {
            let name = pct(name);
            let target = payload
                .get("sessionID")
                .and_then(Value::as_str)
                .unwrap_or("");
            let text = payload.get("text").and_then(Value::as_str).unwrap_or("");
            if target.is_empty() || text.is_empty() {
                return error(StatusCode::BAD_REQUEST, "sessionID and text required");
            }
            if !state.store.session_exists(target) {
                return error(StatusCode::NOT_FOUND, "target session not found");
            }
            if let Err(why) = state.store.append_message(target, "user", text) {
                return error(StatusCode::BAD_REQUEST, &why.to_string());
            }
            data(json!({"from": name, "to": target, "delivered": true}))
        }

        // ---------- fs / tools ----------
        (Method::POST, ["fs", "write-bytes"]) => {
            let rel = payload.get("path").and_then(Value::as_str).unwrap_or("");
            let encoded = payload.get("base64").and_then(Value::as_str).unwrap_or("");
            let path = match safe_join(&state.workspace_root, rel) {
                Ok(path) => path,
                Err(why) => return error(StatusCode::BAD_REQUEST, &why.to_string()),
            };
            let bytes = match b64_decode(encoded) {
                Ok(bytes) => bytes,
                Err(why) => return error(StatusCode::BAD_REQUEST, &why.to_string()),
            };
            if let Some(parent) = path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            match std::fs::write(&path, &bytes) {
                Ok(()) => data(json!({"path": path.display().to_string(), "bytes": bytes.len()})),
                Err(why) => error(StatusCode::BAD_REQUEST, &why.to_string()),
            }
        }
        (Method::POST, ["tools", "apply-patch"]) => apply_patch(&state, &payload),
        (Method::GET, ["fs", "glob"]) | (Method::POST, ["fs", "glob"]) => {
            let pattern = payload
                .get("pattern")
                .and_then(Value::as_str)
                .map(ToString::to_string)
                .or_else(|| query_param(&query, "pattern"))
                .unwrap_or_else(|| "*".to_string());
            glob_partial(&state, &pattern)
        }
        (Method::GET, ["fs", "grep"]) | (Method::POST, ["fs", "grep"]) => {
            let pattern = payload
                .get("pattern")
                .and_then(Value::as_str)
                .map(ToString::to_string)
                .or_else(|| query_param(&query, "pattern"))
                .unwrap_or_default();
            grep_partial(&state, &pattern)
        }

        // ---------- automatización / ajustes ----------
        (Method::POST, ["automations", id, "observations"]) => {
            let id = pct(id);
            let mut list = global_get(&state, &format!("ext:obs:{id}"))
                .and_then(|v| v.as_array().cloned())
                .unwrap_or_default();
            list.push(json!({
                "text": payload.get("text").cloned().unwrap_or(Value::Null),
                "at": unix_now(),
            }));
            let _ = global_set(
                &state,
                &format!("ext:obs:{id}"),
                &Value::Array(list.clone()),
            );
            data(json!({"automation": id, "observations": list}))
        }
        (Method::GET, ["automations", id, "observations"]) => {
            let id = pct(id);
            data(global_get(&state, &format!("ext:obs:{id}")).unwrap_or(json!([])))
        }
        (Method::GET, ["automations", "recommendations"]) => data(recommendations(&state)),
        (Method::GET, ["settings", "models"]) => {
            let order = global_get(&state, "ext:model-order").unwrap_or(json!([]));
            data(
                json!({"providers": state.cfg.providers.iter().map(|p| json!({"name":p.name,"model":p.model})).collect::<Vec<_>>(), "order": order}),
            )
        }
        (Method::PUT, ["settings", "models"]) => {
            let order = payload.get("order").cloned().unwrap_or(json!([]));
            if !order.is_array() {
                return error(StatusCode::BAD_REQUEST, "order[] required");
            }
            if let Err(why) = global_set(&state, "ext:model-order", &order) {
                return error(StatusCode::BAD_REQUEST, &why.to_string());
            }
            data(json!({"order": order}))
        }
        (Method::POST, ["settings", "api-keys"]) => set_api_key(&state, &payload),
        (Method::GET, ["credentials"]) => data(crate::credentials::list_masked()),
        (Method::POST, ["credentials"]) => set_api_key(&state, &payload),
        (Method::POST, ["credentials", "import"]) => {
            let sources = payload.get("sources").cloned().unwrap_or(json!([]));
            if sources.as_array().map(|v| v.is_empty()).unwrap_or(true) {
                return error(StatusCode::BAD_REQUEST, "sources[] required");
            }
            data(crate::credentials::import_sources(&sources))
        }
        (Method::DELETE, ["credentials", provider]) => {
            let provider = pct(provider);
            match crate::credentials::clear_provider(&provider) {
                Ok(cleared) => data(json!({"provider": provider, "cleared": cleared})),
                Err(why) => error(StatusCode::BAD_REQUEST, &why.to_string()),
            }
        }

        (Method::GET, ["skills", "curator"]) => data(curate_roots(&skill_roots(&state), false)),
        (Method::POST, ["skills", "curator"]) => {
            let apply = payload
                .get("apply")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            data(curate_roots(&skill_roots(&state), apply))
        }
        (Method::POST, ["skills", "learn"]) => {
            let session = payload
                .get("sessionID")
                .and_then(Value::as_str)
                .unwrap_or("");
            if session.is_empty() {
                return error(StatusCode::BAD_REQUEST, "sessionID required");
            }
            let confirm = payload
                .get("confirm")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            match learn_skill(&state, session, confirm) {
                Ok(value) => data(value),
                Err(why) => error(StatusCode::BAD_REQUEST, &why.to_string()),
            }
        }
        _ => error(StatusCode::NOT_FOUND, "unknown extension operation"),
    }
}

// ---------------------------------------------------------------------------
// Puente con operaciones del contrato base que requieren servicios externos
// ---------------------------------------------------------------------------

/// Atiende las operaciones del contrato base que necesitan OAuth real o un
/// servicio cloud configurado. Devuelve `None` si la ruta no es suya.
pub(crate) async fn contract_extra(
    method: &Method,
    path: &str,
    payload: &Value,
    state: &AppState,
) -> Option<Response> {
    if path.contains("/integration/") {
        let name = path
            .trim_start_matches("/api/integration/")
            .trim_start_matches("/api/experimental/integration/")
            .split('/')
            .next()
            .unwrap_or("integration")
            .to_string();
        if path.contains("wellknown") {
            let url = payload.get("url").and_then(Value::as_str).unwrap_or("");
            if url.is_empty() {
                return Some(error(StatusCode::BAD_REQUEST, "url required"));
            }
            return Some(wellknown(url, &name, state).await);
        }
        if let Some(marker) = path.find("/connect/oauth/") {
            let rest = &path[marker + "/connect/oauth/".len()..];
            let attempt = rest.split('/').next().unwrap_or("");
            if path.ends_with("/complete") {
                return Some(oauth_complete(state, attempt, payload).await);
            }
            if method == Method::DELETE {
                global_delete(state, &format!("ext:oauth:{attempt}"));
                return Some(data(json!({"cancelled": attempt})));
            }
            return Some(
                (
                    StatusCode::OK,
                    Json(json!({"data": {"attemptID": attempt, "status": "pending"}})),
                )
                    .into_response(),
            );
        }
        if path.contains("/connect/oauth") {
            let mut body = payload.clone();
            if body.get("method").is_none() {
                body["method"] = json!("device");
            }
            return Some(connector_auth(state, &name, &body).await);
        }
        if path.contains("/connect/") {
            let mut body = payload.clone();
            body["method"] = json!("token");
            return Some(connector_auth(state, &name, &body).await);
        }
        return None;
    }
    if path.starts_with("/api/experimental/push")
        || path.starts_with("/api/experimental/space")
        || path.starts_with("/api/experimental/machine")
        || path.starts_with("/api/experimental/browser")
    {
        return Some(cloud_proxy(method, path, payload).await);
    }
    None
}

async fn wellknown(url: &str, name: &str, state: &AppState) -> Response {
    let candidates = if url.ends_with(".json") {
        vec![url.to_string()]
    } else {
        vec![
            format!(
                "{}/.well-known/oauth-protected-resource",
                url.trim_end_matches('/')
            ),
            format!(
                "{}/.well-known/openid-configuration",
                url.trim_end_matches('/')
            ),
            url.to_string(),
        ]
    };
    let mut last = String::new();
    for candidate in candidates {
        let candidate_for_request = candidate.clone();
        let result = tokio::task::spawn_blocking(move || {
            blocking_http(
                "GET",
                &candidate_for_request,
                &[("Accept".into(), "application/json".into())],
                None,
                None,
                10,
            )
        })
        .await;
        match result {
            Ok(Ok((status, body))) if (200..300).contains(&status) => {
                let value: Value = match serde_json::from_slice(&body) {
                    Ok(value) => value,
                    Err(why) => {
                        last = why.to_string();
                        continue;
                    }
                };
                let _ = global_set(state, &format!("ext:wellknown:{name}"), &value);
                return data(json!({"name": name, "url": candidate, "metadata": value}));
            }
            Ok(Ok((status, body))) => {
                last = format!("{status}: {}", String::from_utf8_lossy(&body));
            }
            Ok(Err(why)) => last = why.to_string(),
            Err(why) => last = why.to_string(),
        }
    }
    error(
        StatusCode::BAD_GATEWAY,
        &format!("well-known metadata not reachable: {last}"),
    )
}

async fn cloud_proxy(method: &Method, path: &str, payload: &Value) -> Response {
    let base = std::env::var("AFLYX_CLOUD_BASE").unwrap_or_default();
    let token = std::env::var("AFLYX_CLOUD_TOKEN").unwrap_or_default();
    if base.is_empty() {
        return error(
            StatusCode::BAD_REQUEST,
            "cloud operation requires AFLYX_CLOUD_BASE and AFLYX_CLOUD_TOKEN",
        );
    }
    let url = format!("{}{}", base.trim_end_matches('/'), path);
    let method = method.clone();
    let body = if method == Method::GET || method == Method::HEAD {
        None
    } else {
        Some(payload.to_string().into_bytes())
    };
    let result = tokio::task::spawn_blocking(move || {
        let mut headers = Vec::new();
        if !token.is_empty() {
            headers.push(("Authorization".to_string(), format!("Bearer {token}")));
        }
        blocking_http(
            method.as_str(),
            &url,
            &headers,
            body,
            Some("application/json"),
            30,
        )
    })
    .await;
    match result {
        Ok(Ok((status, body))) => {
            let code = StatusCode::from_u16(status).unwrap_or(StatusCode::BAD_GATEWAY);
            (
                code,
                [(axum::http::header::CONTENT_TYPE, "application/json")],
                body,
            )
                .into_response()
        }
        Ok(Err(why)) => error(StatusCode::BAD_GATEWAY, &why.to_string()),
        Err(why) => error(StatusCode::INTERNAL_SERVER_ERROR, &why.to_string()),
    }
}

// ---------------------------------------------------------------------------
// Sesión / conectores externos
// ---------------------------------------------------------------------------

async fn connector_auth(state: &AppState, name: &str, payload: &Value) -> Response {
    let method = payload
        .get("method")
        .and_then(Value::as_str)
        .unwrap_or("token");
    if method == "device" {
        let provider = payload
            .get("provider")
            .and_then(Value::as_str)
            .unwrap_or(name);
        let (device_url, token_url, client_id, scope) = if provider == "github" {
            (
                std::env::var("AFLYX_GITHUB_DEVICE_URL")
                    .unwrap_or_else(|_| "https://github.com/login/device/code".into()),
                std::env::var("AFLYX_GITHUB_TOKEN_URL")
                    .unwrap_or_else(|_| "https://github.com/login/oauth/access_token".into()),
                payload
                    .get("clientId")
                    .and_then(Value::as_str)
                    .map(ToString::to_string)
                    .or_else(|| std::env::var("GITHUB_CLIENT_ID").ok())
                    .unwrap_or_default(),
                payload
                    .get("scopes")
                    .and_then(Value::as_str)
                    .unwrap_or("repo read:user")
                    .to_string(),
            )
        } else {
            (
                payload
                    .get("deviceAuthorizationUrl")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
                payload
                    .get("tokenUrl")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
                payload
                    .get("clientId")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
                payload
                    .get("scopes")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
            )
        };
        if client_id.is_empty() || device_url.is_empty() || token_url.is_empty() {
            return error(
                StatusCode::BAD_REQUEST,
                "clientId, deviceAuthorizationUrl and tokenUrl required",
            );
        }
        let form = format!(
            "client_id={}&scope={}",
            url_encode(&client_id),
            url_encode(&scope)
        );
        let device_url_for_request = device_url.clone();
        let form_for_request = form.clone();
        let result = tokio::task::spawn_blocking(move || {
            blocking_http(
                "POST",
                &device_url_for_request,
                &[("Accept".into(), "application/json".into())],
                Some(form_for_request.into_bytes()),
                Some("application/x-www-form-urlencoded"),
                15,
            )
        })
        .await;
        let (status, body) = match result {
            Ok(Ok(value)) => value,
            Ok(Err(why)) => {
                return error(
                    StatusCode::BAD_GATEWAY,
                    &format!("device authorization failed: {why}"),
                );
            }
            Err(why) => return error(StatusCode::INTERNAL_SERVER_ERROR, &why.to_string()),
        };
        if !(200..300).contains(&status) {
            return error(
                StatusCode::BAD_GATEWAY,
                &format!(
                    "device endpoint returned {status}: {}",
                    String::from_utf8_lossy(&body)
                ),
            );
        }
        let value: Value = serde_json::from_slice(&body).unwrap_or(json!({}));
        let attempt = format!(
            "oauth-{}",
            short_hash(format!("{}:{}", name, unix_now()).as_bytes())
        );
        let record = json!({
            "attempt": attempt, "provider": provider, "name": name,
            "deviceCode": value.get("device_code").cloned().unwrap_or(Value::Null),
            "clientId": client_id, "tokenUrl": token_url,
            "interval": value.get("interval").and_then(Value::as_u64).unwrap_or(5),
            "createdAt": unix_now(),
        });
        let _ = global_set(state, &format!("ext:oauth:{attempt}"), &record);
        return data(json!({
            "attemptID": attempt,
            "verificationUri": value.get("verification_uri").cloned().unwrap_or_else(|| value.get("verification_url").cloned().unwrap_or(Value::Null)),
            "userCode": value.get("user_code").cloned().unwrap_or(Value::Null),
            "expiresIn": value.get("expires_in").cloned().unwrap_or(Value::Null),
            "interval": value.get("interval").cloned().unwrap_or(json!(5)),
        }));
    }

    // Token, basic o autorización por código ya obtenido.
    let token = payload
        .get("token")
        .and_then(Value::as_str)
        .or_else(|| payload.get("accessToken").and_then(Value::as_str))
        .unwrap_or("")
        .to_string();
    if token.is_empty() {
        return error(StatusCode::BAD_REQUEST, "token required");
    }
    let user_info_url = payload
        .get("userInfoUrl")
        .and_then(Value::as_str)
        .map(ToString::to_string)
        .or_else(|| {
            if name == "github" || payload.get("provider").and_then(Value::as_str) == Some("github")
            {
                Some(
                    std::env::var("AFLYX_GITHUB_USER_URL")
                        .unwrap_or_else(|_| "https://api.github.com/user".into()),
                )
            } else {
                payload
                    .get("baseUrl")
                    .and_then(Value::as_str)
                    .map(|base| format!("{}/userinfo", base.trim_end_matches('/')))
            }
        });
    let mut account = json!({"status":"stored","tokenHint":mask(&token),"updatedAt":unix_now()});
    if let Some(url) = user_info_url {
        let auth_header = format!("Bearer {token}");
        let result = tokio::task::spawn_blocking(move || {
            blocking_http(
                "GET",
                &url,
                &[
                    ("Authorization".into(), auth_header),
                    ("Accept".into(), "application/json".into()),
                ],
                None,
                None,
                15,
            )
        })
        .await;
        match result {
            Ok(Ok((status, body))) if (200..300).contains(&status) => {
                let value: Value = serde_json::from_slice(&body).unwrap_or(json!({}));
                account["status"] = json!("active");
                account["user"] = value;
            }
            Ok(Ok((status, body))) => {
                return error(
                    StatusCode::BAD_REQUEST,
                    &format!(
                        "provider rejected token ({status}): {}",
                        String::from_utf8_lossy(&body)
                    ),
                );
            }
            Ok(Err(why)) => return error(StatusCode::BAD_GATEWAY, &why.to_string()),
            Err(why) => return error(StatusCode::INTERNAL_SERVER_ERROR, &why.to_string()),
        }
    }
    if let Err(why) = crate::credentials::put_secret(
        &format!("connector:{name}"),
        "oauth",
        &token,
        json!({"provider": name}),
    ) {
        return error(StatusCode::INTERNAL_SERVER_ERROR, &why.to_string());
    }
    let mut record = global_get(state, &format!("ext:connector:{name}"))
        .unwrap_or(json!({"name":name,"kind":"cli","accounts":[]}));
    let mut accounts = record
        .get("accounts")
        .cloned()
        .and_then(|v| v.as_array().cloned())
        .unwrap_or_default();
    accounts.retain(|a| a.get("tokenHint") != account.get("tokenHint"));
    accounts.push(account.clone());
    record["accounts"] = Value::Array(accounts);
    record["updatedAt"] = json!(unix_now());
    if let Err(why) = global_set(state, &format!("ext:connector:{name}"), &record) {
        return error(StatusCode::BAD_REQUEST, &why.to_string());
    }
    data(json!({"connector": name, "account": account}))
}

async fn oauth_complete(state: &AppState, attempt: &str, _payload: &Value) -> Response {
    let record = match global_get(state, &format!("ext:oauth:{attempt}")) {
        Some(value) => value,
        None => return error(StatusCode::NOT_FOUND, "oauth attempt not found or expired"),
    };
    if record.get("status").and_then(Value::as_str) == Some("complete") {
        return data(json!({"attemptID": attempt, "status": "complete"}));
    }
    let device_code = record
        .get("deviceCode")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let client_id = record
        .get("clientId")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let token_url = record
        .get("tokenUrl")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let name = record
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    if device_code.is_empty() || client_id.is_empty() || token_url.is_empty() {
        return error(StatusCode::BAD_REQUEST, "incomplete oauth attempt");
    }
    let form = format!(
        "client_id={}&device_code={}&grant_type=urn%3Aietf%3Aparams%3Aoauth%3Agrant-type%3Adevice_code",
        url_encode(&client_id),
        url_encode(&device_code)
    );
    let result = tokio::task::spawn_blocking(move || {
        blocking_http(
            "POST",
            &token_url,
            &[("Accept".into(), "application/json".into())],
            Some(form.into_bytes()),
            Some("application/x-www-form-urlencoded"),
            20,
        )
    })
    .await;
    let (status, body) = match result {
        Ok(Ok(value)) => value,
        Ok(Err(why)) => {
            return error(
                StatusCode::BAD_GATEWAY,
                &format!("oauth token exchange failed: {why}"),
            );
        }
        Err(why) => return error(StatusCode::INTERNAL_SERVER_ERROR, &why.to_string()),
    };
    let value: Value = serde_json::from_slice(&body).unwrap_or(json!({}));
    if !(200..300).contains(&status) || value.get("access_token").and_then(Value::as_str).is_none()
    {
        let detail = value
            .get("error_description")
            .or_else(|| value.get("error"))
            .and_then(Value::as_str)
            .unwrap_or("authorization pending or denied");
        return error(
            StatusCode::BAD_REQUEST,
            &format!("oauth not complete ({status}): {detail}"),
        );
    }
    let token = value
        .get("access_token")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    if let Err(why) = crate::credentials::put_secret(
        &format!("connector:{name}"),
        "oauth",
        &token,
        json!({"provider": name, "source": "oauth"}),
    ) {
        return error(StatusCode::INTERNAL_SERVER_ERROR, &why.to_string());
    }
    let mut connector = global_get(state, &format!("ext:connector:{name}"))
        .unwrap_or(json!({"name":name,"kind":"cli","accounts":[]}));
    let mut accounts = connector
        .get("accounts")
        .cloned()
        .and_then(|v| v.as_array().cloned())
        .unwrap_or_default();
    accounts.push(json!({
        "status":"active","tokenHint":mask(&token),"scope":value.get("scope").cloned().unwrap_or(Value::Null),
        "obtainedAt":unix_now(),
    }));
    connector["accounts"] = Value::Array(accounts);
    let _ = global_set(state, &format!("ext:connector:{name}"), &connector);
    global_delete(state, &format!("ext:oauth:{attempt}"));
    data(json!({
        "attemptID": attempt,
        "status": "complete",
        "connector": name,
        "tokenHint": mask(&token),
    }))
}

async fn voice_transcribe(_state: &AppState, payload: &Value) -> Response {
    let Some(key) = crate::credentials::resolve("provider:deepseek", &["DEEPSEEK_API_KEY"]) else {
        return error(
            StatusCode::BAD_REQUEST,
            "voice requires a DeepSeek credential (aflyx auth set deepseek) or DEEPSEEK_API_KEY",
        );
    };
    let base = std::env::var("AFLYX_ASR_URL")
        .unwrap_or_else(|_| format!("{}/audio/transcriptions", deepseek_base()));
    let audio = payload
        .get("audio_base64")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let audio_url = payload
        .get("audio_url")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    if audio.is_empty() && audio_url.is_empty() {
        return error(
            StatusCode::BAD_REQUEST,
            "audio_base64 or audio_url required",
        );
    }
    let mime = payload
        .get("mime")
        .and_then(Value::as_str)
        .unwrap_or("audio/wav")
        .to_string();
    let language = payload
        .get("language")
        .and_then(Value::as_str)
        .unwrap_or("es")
        .to_string();
    let result = tokio::task::spawn_blocking(move || {
        if !audio_url.is_empty() {
            let body = json!({"url": audio_url, "language": language});
            return blocking_http(
                "POST",
                &base,
                &[("Authorization".into(), format!("Bearer {key}")), ("Accept".into(), "application/json".into())],
                Some(body.to_string().into_bytes()),
                Some("application/json"),
                60,
            );
        }
        let bytes = b64_decode(&audio)?;
        let boundary = format!("----aflyx{}", unix_now());
        let mut body = Vec::new();
        body.extend_from_slice(format!("--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"audio.{}\"\r\nContent-Type: {mime}\r\n\r\n", if mime.contains("mp3") { "mp3" } else { "wav" }).as_bytes());
        body.extend_from_slice(&bytes);
        body.extend_from_slice(format!("\r\n--{boundary}\r\nContent-Disposition: form-data; name=\"language\"\r\n\r\n{language}\r\n--{boundary}--\r\n").as_bytes());
        blocking_http(
            "POST",
            &base,
            &[("Authorization".into(), format!("Bearer {key}"))],
            Some(body),
            Some(&format!("multipart/form-data; boundary={boundary}")),
            60,
        )
    })
    .await;
    match result {
        Ok(Ok((status, body))) if (200..300).contains(&status) => {
            let value: Value = serde_json::from_slice(&body)
                .unwrap_or(json!({"text": String::from_utf8_lossy(&body)}));
            data(
                json!({"text": value.get("text").cloned().unwrap_or(value), "provider":"deepseek"}),
            )
        }
        Ok(Ok((status, body))) => error(
            StatusCode::BAD_GATEWAY,
            &format!("ASR returned {status}: {}", String::from_utf8_lossy(&body)),
        ),
        Ok(Err(why)) => error(StatusCode::BAD_GATEWAY, &why.to_string()),
        Err(why) => error(StatusCode::INTERNAL_SERVER_ERROR, &why.to_string()),
    }
}

async fn voice_speech(state: &AppState, payload: &Value) -> Response {
    let _ = state;
    let Some(key) = crate::credentials::resolve("provider:deepseek", &["DEEPSEEK_API_KEY"]) else {
        return error(
            StatusCode::BAD_REQUEST,
            "speech requires a DeepSeek credential (aflyx auth set deepseek) or DEEPSEEK_API_KEY",
        );
    };
    let text = payload.get("text").and_then(Value::as_str).unwrap_or("");
    if text.is_empty() {
        return error(StatusCode::BAD_REQUEST, "text required");
    }
    let url = std::env::var("AFLYX_TTS_URL")
        .unwrap_or_else(|_| format!("{}/audio/speech", deepseek_base()));
    let voice = payload
        .get("voice")
        .and_then(Value::as_str)
        .unwrap_or("alloy")
        .to_string();
    let model = payload
        .get("model")
        .and_then(Value::as_str)
        .unwrap_or("tts-1")
        .to_string();
    let body = json!({"model": model, "input": text, "voice": voice});
    let result = tokio::task::spawn_blocking(move || {
        blocking_http(
            "POST",
            &url,
            &[
                ("Authorization".into(), format!("Bearer {key}")),
                ("Accept".into(), "audio/*".into()),
            ],
            Some(body.to_string().into_bytes()),
            Some("application/json"),
            60,
        )
    })
    .await;
    match result {
        Ok(Ok((status, body))) if (200..300).contains(&status) => data(json!({
            "audio_base64": b64_encode(&body),
            "content_type": "audio/mpeg",
            "bytes": body.len(),
        })),
        Ok(Ok((status, body))) => error(
            StatusCode::BAD_GATEWAY,
            &format!("TTS returned {status}: {}", String::from_utf8_lossy(&body)),
        ),
        Ok(Err(why)) => error(StatusCode::BAD_GATEWAY, &why.to_string()),
        Err(why) => error(StatusCode::INTERNAL_SERVER_ERROR, &why.to_string()),
    }
}

async fn im_send(state: &AppState, payload: &Value) -> Response {
    let name = payload.get("bot").and_then(Value::as_str).unwrap_or("");
    let bot = match global_get(state, &format!("ext:im:{name}")) {
        Some(value) => value,
        None => return error(StatusCode::NOT_FOUND, "bot not found"),
    };
    let platform = bot
        .get("platform")
        .and_then(Value::as_str)
        .unwrap_or("telegram");
    let text = payload.get("text").and_then(Value::as_str).unwrap_or("");
    if text.is_empty() {
        return error(StatusCode::BAD_REQUEST, "text required");
    }
    let token = std::env::var(format!(
        "AFLYX_IM_TOKEN_{}",
        name.to_uppercase().replace('-', "_")
    ))
    .unwrap_or_default();
    let full_token = if token.is_empty() {
        payload
            .get("token")
            .and_then(Value::as_str)
            .map(ToString::to_string)
            .or_else(|| crate::credentials::secret(&format!("im:{name}")))
            .unwrap_or_default()
    } else {
        token
    };
    let base = bot
        .get("baseUrl")
        .and_then(Value::as_str)
        .map(ToString::to_string);
    let chat_id = payload.get("chatId").and_then(Value::as_str).unwrap_or("");
    let (url, body) = match platform {
        "telegram" => {
            if full_token.is_empty() {
                return error(
                    StatusCode::BAD_REQUEST,
                    "telegram token missing (set AFLYX_IM_TOKEN_<BOT>)",
                );
            }
            let base = base.unwrap_or_else(|| "https://api.telegram.org".into());
            (
                format!("{base}/bot{full_token}/sendMessage"),
                json!({"chat_id": chat_id, "text": text}),
            )
        }
        "feishu" | "lark" | "qq" | "webhook" => {
            let url = bot
                .get("webhook")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            if url.is_empty() {
                return error(StatusCode::BAD_REQUEST, "webhook missing");
            }
            (url, json!({"msg_type":"text","content":{"text":text}}))
        }
        _ => return error(StatusCode::BAD_REQUEST, "unsupported platform"),
    };
    let result = tokio::task::spawn_blocking(move || {
        blocking_http(
            "POST",
            &url,
            &[("Content-Type".into(), "application/json".into())],
            Some(body.to_string().into_bytes()),
            Some("application/json"),
            30,
        )
    })
    .await;
    match result {
        Ok(Ok((status, body))) if (200..300).contains(&status) => data(
            json!({"delivered": true, "platform": platform, "response": serde_json::from_slice::<Value>(&body).unwrap_or(json!({}))}),
        ),
        Ok(Ok((status, body))) => error(
            StatusCode::BAD_GATEWAY,
            &format!(
                "IM provider returned {status}: {}",
                String::from_utf8_lossy(&body)
            ),
        ),
        Ok(Err(why)) => error(StatusCode::BAD_GATEWAY, &why.to_string()),
        Err(why) => error(StatusCode::INTERNAL_SERVER_ERROR, &why.to_string()),
    }
}

// ---------------------------------------------------------------------------
// GitHub / búsqueda / worktrees
// ---------------------------------------------------------------------------

async fn code_review_list(state: &AppState, query: &str) -> Response {
    let repo = match git_remote_repo(&state.workspace_root) {
        Some(repo) => repo,
        None => return error(StatusCode::BAD_REQUEST, "workspace has no GitHub origin"),
    };
    let token = github_token(state);
    let state_filter = query_param(query, "state").unwrap_or("open".into());
    let api = std::env::var("AFLYX_GITHUB_API").unwrap_or_else(|_| "https://api.github.com".into());
    let url = format!(
        "{}/repos/{repo}/pulls?state={state_filter}&per_page=30",
        api.trim_end_matches('/')
    );
    let result = tokio::task::spawn_blocking(move || {
        let mut headers = vec![("Accept".into(), "application/vnd.github+json".into())];
        if let Some(token) = token {
            headers.push(("Authorization".into(), format!("Bearer {token}")));
            headers.push(("X-GitHub-Api-Version".into(), "2022-11-28".into()));
        }
        blocking_http("GET", &url, &headers, None, None, 20)
    })
    .await;
    match result {
        Ok(Ok((status, body))) if (200..300).contains(&status) => {
            data(serde_json::from_slice::<Value>(&body).unwrap_or(json!([])))
        }
        Ok(Ok((status, body))) => error(
            StatusCode::BAD_GATEWAY,
            &format!(
                "GitHub returned {status}: {}",
                String::from_utf8_lossy(&body)
            ),
        ),
        Ok(Err(why)) => error(StatusCode::BAD_GATEWAY, &why.to_string()),
        Err(why) => error(StatusCode::INTERNAL_SERVER_ERROR, &why.to_string()),
    }
}

async fn code_review_comment(state: &AppState, number: &str, payload: &Value) -> Response {
    let repo = match git_remote_repo(&state.workspace_root) {
        Some(repo) => repo,
        None => return error(StatusCode::BAD_REQUEST, "workspace has no GitHub origin"),
    };
    let Some(token) = github_token(state) else {
        return error(
            StatusCode::BAD_REQUEST,
            "GITHUB_TOKEN required to publish reviews",
        );
    };
    let body = payload.get("body").and_then(Value::as_str).unwrap_or("");
    if body.is_empty() {
        return error(StatusCode::BAD_REQUEST, "body required");
    }
    let api = std::env::var("AFLYX_GITHUB_API").unwrap_or_else(|_| "https://api.github.com".into());
    let url = format!(
        "{}/repos/{repo}/pulls/{number}/comments",
        api.trim_end_matches('/')
    );
    let body = json!({"body": body});
    let result = tokio::task::spawn_blocking(move || {
        blocking_http(
            "POST",
            &url,
            &[
                ("Authorization".into(), format!("Bearer {token}")),
                ("Accept".into(), "application/vnd.github+json".into()),
                ("X-GitHub-Api-Version".into(), "2022-11-28".into()),
            ],
            Some(body.to_string().into_bytes()),
            Some("application/json"),
            20,
        )
    })
    .await;
    match result {
        Ok(Ok((status, body))) if (200..300).contains(&status) => {
            data(serde_json::from_slice::<Value>(&body).unwrap_or(json!({})))
        }
        Ok(Ok((status, body))) => error(
            StatusCode::BAD_GATEWAY,
            &format!(
                "GitHub returned {status}: {}",
                String::from_utf8_lossy(&body)
            ),
        ),
        Ok(Err(why)) => error(StatusCode::BAD_GATEWAY, &why.to_string()),
        Err(why) => error(StatusCode::INTERNAL_SERVER_ERROR, &why.to_string()),
    }
}

fn search(state: &AppState, query: &str, limit: usize) -> Value {
    let terms: Vec<String> = query
        .split_whitespace()
        .map(normalize)
        .filter(|t| !t.is_empty())
        .collect();
    let aliases = expand_aliases(&terms);
    let mut results = Vec::new();
    let mut incomplete = false;
    walk_files(&state.workspace_root, &mut |path| {
        if results.len() >= limit {
            incomplete = true;
            return false;
        }
        let rel = path
            .strip_prefix(&state.workspace_root)
            .unwrap_or(path)
            .to_string_lossy()
            .to_string();
        let mut score = 0i64;
        let rel_norm = normalize(&rel);
        for term in terms.iter().chain(aliases.iter()) {
            score = score.max(fuzzy_score(term, &rel_norm) * 2);
        }
        if score == 0 {
            if let Ok(text) = std::fs::read_to_string(path) {
                let head: String = text.chars().take(32_000).collect();
                let norm = normalize(&head);
                for term in terms.iter().chain(aliases.iter()) {
                    if norm.contains(term) {
                        score = score.max(fuzzy_score(term, &norm));
                        if score == 0 {
                            score = 10;
                        }
                    }
                }
            }
        }
        if score > 0 {
            results.push(json!({"kind":"file","path":rel,"score":score}));
        }
        true
    });
    // Sesiones y plugins también entran en la búsqueda global.
    if let Ok(sessions) = state.store.list_sessions(300) {
        for session in sessions {
            let id = session.get("id").and_then(Value::as_str).unwrap_or("");
            let title = session
                .get("metadata")
                .and_then(|m| m.get("title"))
                .and_then(Value::as_str)
                .unwrap_or(id);
            let score = terms
                .iter()
                .map(|t| fuzzy_score(t, &normalize(title)))
                .max()
                .unwrap_or(0);
            if score > 0 {
                results.push(json!({"kind":"session","id":id,"title":title,"score":score}));
            }
        }
    }
    results.sort_by_key(|v| -v.get("score").and_then(Value::as_i64).unwrap_or(0));
    results.truncate(limit);
    json!({"query": query, "results": results, "incomplete": incomplete})
}

fn glob_partial(state: &AppState, pattern: &str) -> Response {
    let mut files = Vec::new();
    let mut incomplete = false;
    walk_files(&state.workspace_root, &mut |path| {
        if files.len() >= 500 {
            incomplete = true;
            return false;
        }
        let rel = path
            .strip_prefix(&state.workspace_root)
            .unwrap_or(path)
            .to_string_lossy()
            .to_string();
        if wildcard_match(pattern, &rel)
            || wildcard_match(
                pattern,
                path.file_name().and_then(|v| v.to_str()).unwrap_or(""),
            )
        {
            files.push(rel);
        }
        true
    });
    data(json!({"files": files, "incomplete": incomplete, "truncated": incomplete}))
}

fn grep_partial(state: &AppState, pattern: &str) -> Response {
    if pattern.is_empty() {
        return error(StatusCode::BAD_REQUEST, "pattern required");
    }
    let needle = normalize(pattern);
    let mut matches = Vec::new();
    let mut incomplete = false;
    walk_files(&state.workspace_root, &mut |path| {
        if matches.len() >= 500 {
            incomplete = true;
            return false;
        }
        let Ok(text) = std::fs::read_to_string(path) else {
            return true;
        };
        for (index, line) in text.lines().enumerate() {
            if normalize(line).contains(&needle) {
                matches.push(json!({
                    "path": path.strip_prefix(&state.workspace_root).unwrap_or(path).display().to_string(),
                    "line": index + 1,
                    "text": line.chars().take(300).collect::<String>(),
                }));
                if matches.len() >= 500 {
                    incomplete = true;
                    return false;
                }
            }
        }
        true
    });
    data(json!({"matches": matches, "incomplete": incomplete, "truncated": incomplete}))
}

fn list_worktrees(state: &AppState) -> anyhow::Result<Value> {
    let (ok, output) = git(
        &["worktree", "list", "--porcelain"],
        &state.workspace_root,
        3,
    )?;
    if !ok {
        anyhow::bail!(output);
    }
    let mut items = Vec::new();
    let mut current = serde_json::Map::new();
    for line in output.lines() {
        if line.is_empty() {
            if !current.is_empty() {
                items.push(Value::Object(std::mem::take(&mut current)));
            }
            continue;
        }
        let (key, value) = line.split_once(' ').unwrap_or((line, ""));
        current.insert(key.to_string(), json!(value));
    }
    if !current.is_empty() {
        items.push(Value::Object(current));
    }
    Ok(json!(items))
}

fn create_worktree(state: &AppState, payload: &Value) -> Response {
    let name = payload
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or("worktree");
    if !safe_name(name) {
        return error(StatusCode::BAD_REQUEST, "invalid worktree name");
    }
    let branch = payload
        .get("branch")
        .and_then(Value::as_str)
        .unwrap_or(name);
    if !safe_name(branch) {
        return error(StatusCode::BAD_REQUEST, "invalid branch name");
    }
    let base = payload
        .get("base")
        .and_then(Value::as_str)
        .unwrap_or("HEAD");
    let remote = payload
        .get("remote")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let path = state
        .workspace_root
        .parent()
        .unwrap_or(&state.workspace_root)
        .join(".aflyx-worktrees")
        .join(name);
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let path_string = path.to_string_lossy().to_string();
    let branch_exists = git(&["rev-parse", "--verify", branch], &state.workspace_root, 3)
        .map(|(ok, _)| ok)
        .unwrap_or(false);
    let mut args: Vec<String> = vec!["worktree".into(), "add".into()];
    if branch_exists {
        args.push(path_string.clone());
        args.push(branch.to_string());
    } else if remote {
        let remote_branch = format!("origin/{base}");
        args.extend([
            "-b".into(),
            branch.to_string(),
            path_string.clone(),
            remote_branch,
        ]);
    } else {
        args.extend([
            "-b".into(),
            branch.to_string(),
            path_string.clone(),
            base.to_string(),
        ]);
    }
    let args_ref: Vec<&str> = args.iter().map(String::as_str).collect();
    match git(&args_ref, &state.workspace_root, 10) {
        Ok((true, output)) => {
            data(json!({"name": name, "branch": branch, "path": path_string, "output": output}))
        }
        Ok((false, stderr)) => error(StatusCode::BAD_REQUEST, &stderr),
        Err(why) => error(StatusCode::BAD_GATEWAY, &why.to_string()),
    }
}

fn remove_worktree(state: &AppState, name: &str) -> Response {
    if !safe_name(name) {
        return error(StatusCode::BAD_REQUEST, "invalid worktree name");
    }
    let path = state
        .workspace_root
        .parent()
        .unwrap_or(&state.workspace_root)
        .join(".aflyx-worktrees")
        .join(name);
    match git(
        &["worktree", "remove", path.to_string_lossy().as_ref()],
        &state.workspace_root,
        5,
    ) {
        Ok((true, output)) => data(json!({"removed": name, "output": output})),
        Ok((false, stderr)) => error(StatusCode::BAD_REQUEST, &stderr),
        Err(why) => error(StatusCode::BAD_GATEWAY, &why.to_string()),
    }
}

fn worktree_action(state: &AppState, name: &str, action: &str, payload: &Value) -> Response {
    if !safe_name(name) {
        return error(StatusCode::BAD_REQUEST, "invalid worktree name");
    }
    let path = state
        .workspace_root
        .parent()
        .unwrap_or(&state.workspace_root)
        .join(".aflyx-worktrees")
        .join(name);
    if !path.exists() {
        return error(StatusCode::NOT_FOUND, "worktree not found");
    }
    let path_arg = path.to_string_lossy().to_string();
    let result = match action {
        "stage" => git(&["-C", &path_arg, "add", "-A"], &state.workspace_root, 3),
        "commit" => {
            let message = payload
                .get("message")
                .and_then(Value::as_str)
                .unwrap_or("aflyx worktree commit");
            git(
                &["-C", &path_arg, "commit", "-m", message],
                &state.workspace_root,
                3,
            )
        }
        "restore" => {
            if payload.get("confirm").and_then(Value::as_bool) != Some(true) {
                return error(StatusCode::BAD_REQUEST, "restore requires confirm=true");
            }
            let _ = git(
                &["-C", &path_arg, "restore", "--staged", "."],
                &state.workspace_root,
                3,
            );
            git(&["-C", &path_arg, "restore", "."], &state.workspace_root, 3)
        }
        _ => {
            return error(
                StatusCode::BAD_REQUEST,
                "action must be stage, commit or restore",
            );
        }
    };
    match result {
        Ok((true, output)) => data(json!({"worktree": name, "action": action, "output": output})),
        Ok((false, stderr)) => error(StatusCode::BAD_REQUEST, &stderr),
        Err(why) => error(StatusCode::BAD_GATEWAY, &why.to_string()),
    }
}

fn changes(state: &AppState) -> anyhow::Result<Value> {
    let (ok, status) = git(&["status", "--porcelain"], &state.workspace_root, 3)?;
    if !ok {
        anyhow::bail!(status);
    }
    let (_, diff) = git(&["diff", "--stat"], &state.workspace_root, 3)?;
    let (_, branches) = git(
        &["branch", "-a", "--format=%(refname:short)"],
        &state.workspace_root,
        3,
    )?;
    let worktrees = list_worktrees(state).unwrap_or(json!([]));
    Ok(json!({
        "status": status.lines().map(ToString::to_string).collect::<Vec<_>>(),
        "diffStat": diff,
        "branches": branches.lines().filter(|l| !l.is_empty()).map(ToString::to_string).collect::<Vec<_>>(),
        "worktrees": worktrees,
    }))
}

// ---------------------------------------------------------------------------
// FS / patch / automatización
// ---------------------------------------------------------------------------

fn apply_patch(state: &AppState, payload: &Value) -> Response {
    let patch = payload.get("patch").and_then(Value::as_str).unwrap_or("");
    if patch.is_empty() {
        return error(StatusCode::BAD_REQUEST, "patch required");
    }
    let temp_dir = state.workspace_root.join(".aflyx/tmp");
    let _ = std::fs::create_dir_all(&temp_dir);
    let file = temp_dir.join(format!("patch-{}.diff", unix_now()));
    if let Err(why) = std::fs::write(&file, patch) {
        return error(StatusCode::BAD_REQUEST, &why.to_string());
    }
    let before = git(&["diff", "--name-only"], &state.workspace_root, 3)
        .map(|(_, out)| out)
        .unwrap_or_default();
    let (applied, output) = match git(
        &[
            "apply",
            "--whitespace=nowarn",
            file.to_string_lossy().as_ref(),
        ],
        &state.workspace_root,
        10,
    ) {
        Ok(value) => value,
        Err(why) => return error(StatusCode::BAD_GATEWAY, &why.to_string()),
    };
    let _ = std::fs::remove_file(&file);
    if !applied {
        return error(StatusCode::BAD_REQUEST, &output);
    }
    let after = git(&["diff", "--name-only"], &state.workspace_root, 3)
        .map(|(_, out)| out)
        .unwrap_or_default();
    let files: Vec<_> = after
        .lines()
        .filter(|line| !before.lines().any(|b| b == *line))
        .collect();
    data(json!({"applied": true, "files": files, "output": output}))
}

fn recommendations(state: &AppState) -> Value {
    let mut items = Vec::new();
    if let Ok((true, log)) = git(&["log", "-1", "--format=%ct"], &state.workspace_root, 3) {
        if let Ok(timestamp) = log.trim().parse::<i64>() {
            if unix_now() - timestamp >= 7 * 24 * 3600 {
                items.push(json!({
                    "kind": "weekly-review",
                    "title": "Revisión semanal de cambios",
                    "reason": "el último commit tiene más de 7 días",
                }));
            }
        }
    }
    let pending = state.store.list_local_workflows().unwrap_or_default().len();
    if pending > 0 {
        items.push(json!({
            "kind": "automation",
            "title": format!("{pending} automatizaciones locales activas"),
            "reason": "revisa observaciones antes de la siguiente ejecución",
        }));
    }
    json!({"items": items, "generatedAt": unix_now()})
}

fn set_api_key(_state: &AppState, payload: &Value) -> Response {
    let provider = payload
        .get("provider")
        .and_then(Value::as_str)
        .unwrap_or("");
    if provider.is_empty() {
        return error(StatusCode::BAD_REQUEST, "provider required");
    }
    if payload
        .get("clear")
        .and_then(Value::as_bool)
        .unwrap_or(false)
    {
        return match crate::credentials::clear_provider(provider) {
            Ok(cleared) => data(json!({"provider": provider, "cleared": cleared})),
            Err(why) => error(StatusCode::BAD_REQUEST, &why.to_string()),
        };
    }
    let key = payload.get("key").and_then(Value::as_str).unwrap_or("");
    if key.is_empty() {
        return error(StatusCode::BAD_REQUEST, "key required (or clear=true)");
    }
    match crate::credentials::set_api_key(provider, key) {
        Ok(value) => data(value),
        Err(why) => error(StatusCode::BAD_REQUEST, &why.to_string()),
    }
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

fn raw_json(status: StatusCode, value: Value) -> Response {
    (status, Json(value)).into_response()
}

fn data(value: Value) -> Response {
    (StatusCode::OK, Json(json!({"data": value}))).into_response()
}

fn error(status: StatusCode, message: &str) -> Response {
    (status, Json(json!({"error": message}))).into_response()
}

pub(crate) fn unix_now() -> i64 {
    chrono::Utc::now().timestamp()
}

fn deepseek_base() -> String {
    std::env::var("AFLYX_DEEPSEEK_BASE").unwrap_or_else(|_| "https://api.deepseek.com".into())
}

fn home_dir() -> PathBuf {
    std::env::var("HOME")
        .or_else(|_| std::env::var("USERPROFILE"))
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("."))
}

fn public_base(state: &AppState) -> String {
    let bind = &state.cfg.server.bind;
    if bind.starts_with("0.0.0.0:") {
        format!("http://127.0.0.1:{}", bind.trim_start_matches("0.0.0.0:"))
    } else if bind.starts_with(':') {
        format!("http://127.0.0.1{bind}")
    } else {
        format!("http://{bind}")
    }
}

fn global_get(state: &AppState, key: &str) -> Option<Value> {
    state
        .store
        .session_metadata(GLOBAL)
        .ok()
        .and_then(|meta| meta.get(key).cloned())
}

fn global_set(state: &AppState, key: &str, value: &Value) -> anyhow::Result<()> {
    let mut patch = serde_json::Map::new();
    patch.insert(key.to_string(), value.clone());
    state
        .store
        .update_session(GLOBAL, &Value::Object(patch))
        .map(|_| ())
}

fn global_delete(state: &AppState, key: &str) {
    let mut patch = serde_json::Map::new();
    patch.insert(key.to_string(), Value::Null);
    let _ = state.store.update_session(GLOBAL, &Value::Object(patch));
}

fn global_prefix(state: &AppState, prefix: &str) -> Vec<Value> {
    let Ok(meta) = state.store.session_metadata(GLOBAL) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    if let Some(map) = meta.as_object() {
        for (key, value) in map {
            if key.starts_with(prefix) && !value.is_null() {
                out.push(value.clone());
            }
        }
    }
    out
}

fn plugin_roots(state: &AppState) -> Vec<PathBuf> {
    vec![
        state.workspace_root.join(".aflyx/plugins"),
        state.workspace_root.join(".aflyx/plugins"),
        home_dir().join(".config/aflyx/plugins"),
    ]
}

fn safe_join(root: &Path, rel: &str) -> Result<PathBuf, String> {
    if rel.is_empty() || rel.contains('\0') {
        return Err("invalid path".into());
    }
    let candidate = Path::new(rel);
    let full = if candidate.is_absolute() {
        candidate.to_path_buf()
    } else {
        root.join(candidate)
    };
    let normalized = lexical_normalize(&full);
    if !normalized.starts_with(root) {
        return Err(format!("path escapes workspace: {rel}"));
    }
    Ok(normalized)
}

fn lexical_normalize(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            std::path::Component::ParentDir => {
                out.pop();
            }
            std::path::Component::CurDir => {}
            other => out.push(other.as_os_str()),
        }
    }
    out
}

fn safe_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 128
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
        && name != "."
        && name != ".."
}

fn walk_files(root: &Path, visit: &mut dyn FnMut(&Path) -> bool) {
    fn inner(dir: &Path, depth: usize, visit: &mut dyn FnMut(&Path) -> bool) -> bool {
        if depth > 12 {
            return true;
        }
        let Ok(entries) = std::fs::read_dir(dir) else {
            return true;
        };
        for entry in entries.flatten() {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if matches!(
                name.as_ref(),
                ".git" | "target" | "node_modules" | ".venv" | "dist"
            ) {
                continue;
            }
            let path = entry.path();
            if path.is_dir() {
                if !inner(&path, depth + 1, visit) {
                    return false;
                }
            } else if path.is_file() && !visit(&path) {
                return false;
            }
        }
        true
    }
    inner(root, 0, visit);
}

fn normalize(value: &str) -> String {
    value
        .to_lowercase()
        .chars()
        .filter(|c| c.is_alphanumeric() || c.is_whitespace())
        .collect()
}

fn fuzzy_score(needle: &str, haystack: &str) -> i64 {
    if needle.is_empty() {
        return 0;
    }
    if let Some(pos) = haystack.find(needle) {
        return 1000 - pos as i64 - needle.len() as i64;
    }
    let mut chars = needle.chars().peekable();
    let mut score = 0i64;
    let mut gap = 0i64;
    for c in haystack.chars() {
        match chars.peek() {
            Some(next) if *next == c => {
                score += 10 - gap.min(9);
                gap = 0;
                chars.next();
            }
            _ => gap += 1,
        }
    }
    if chars.peek().is_none() {
        score.max(1)
    } else {
        0
    }
}

fn expand_aliases(terms: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    for term in terms {
        let alias = match term.as_str() {
            "cpt" | "compact" | "compaction" => {
                vec!["compact", "compaction", "resumen", "contexto"]
            }
            "side" | "lateral" => vec!["side", "lateral", "conversacion"],
            "status" | "estado" => vec!["status", "estado", "panel"],
            "connector" | "conector" => vec!["connector", "conector", "mcp", "cli"],
            "voice" | "voz" => vec!["voice", "voz", "audio", "asr", "tts"],
            "remote" | "remoto" => vec!["remote", "remoto", "pair", "emparejar"],
            "review" | "revision" => vec!["review", "revision", "revisar", "pr"],
            "resume" | "reanudar" => vec!["resume", "reanudar", "continuar"],
            "search" | "buscar" => vec!["search", "buscar", "busqueda"],
            "worktree" => vec!["worktree", "arbol", "rama"],
            _ => Vec::new(),
        };
        for value in alias {
            if !out.iter().any(|v| v == value) {
                out.push(value.to_string());
            }
        }
    }
    out
}

fn wildcard_match(pattern: &str, value: &str) -> bool {
    fn inner(p: &[char], v: &[char]) -> bool {
        match (p.first(), v.first()) {
            (None, None) => true,
            (None, Some(_)) => false,
            (Some('*'), _) => inner(&p[1..], v) || (!v.is_empty() && inner(p, &v[1..])),
            (Some('?'), Some(_)) => inner(&p[1..], &v[1..]),
            (Some(c), Some(d)) if c == d => inner(&p[1..], &v[1..]),
            _ => false,
        }
    }
    inner(
        &pattern.chars().collect::<Vec<_>>(),
        &value.chars().collect::<Vec<_>>(),
    )
}

fn skill_roots(state: &AppState) -> Vec<PathBuf> {
    crate::api_contract::config_roots(&state.workspace_root)
        .into_iter()
        .map(|root| root.join("skills"))
        .filter(|root| root.is_dir())
        .collect()
}

fn dir_fingerprint(dir: &Path) -> anyhow::Result<(String, u64)> {
    let mut hasher = Sha256::new();
    let mut modified = 0u64;
    for file in crate::tools::codemode::glob_files(dir, "*")? {
        let path = dir.join(&file);
        hasher.update(file.as_bytes());
        hasher.update(std::fs::read(&path)?);
        if let Ok(meta) = std::fs::metadata(&path) {
            if let Ok(mtime) = meta.modified() {
                let secs = mtime
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_secs())
                    .unwrap_or(0);
                modified = modified.max(secs);
            }
        }
    }
    Ok((hex::encode(hasher.finalize()), modified))
}

fn scan_skill_dirs(roots: &[PathBuf]) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for root in roots {
        let Ok(entries) = std::fs::read_dir(root) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() && path.join("SKILL.md").is_file() {
                out.push(path);
            }
        }
    }
    out.sort();
    out.dedup();
    out
}

fn curate_roots(roots: &[PathBuf], apply: bool) -> Value {
    let skills = scan_skill_dirs(roots);
    let now = unix_now() as u64;
    let mut entries = Vec::new();
    let mut by_hash: std::collections::BTreeMap<String, Vec<String>> = Default::default();
    let mut by_name: std::collections::BTreeMap<String, Vec<String>> = Default::default();
    for skill in &skills {
        let name = skill
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("skill")
            .to_string();
        let root = skill.display().to_string();
        let (hash, modified) = dir_fingerprint(skill).unwrap_or_default();
        by_hash.entry(hash.clone()).or_default().push(root.clone());
        by_name.entry(name.clone()).or_default().push(root.clone());
        entries.push(json!({
            "name": name,
            "root": root,
            "hash": hash,
            "modified": modified,
            "stale": modified > 0 && now.saturating_sub(modified) > 90 * 24 * 3600
        }));
    }
    let duplicates: Vec<_> = by_hash.values().filter(|v| v.len() > 1).cloned().collect();
    let duplicate_names: Vec<_> = by_name.values().filter(|v| v.len() > 1).cloned().collect();
    let stale: Vec<_> = entries
        .iter()
        .filter(|e| e["stale"] == true)
        .map(|e| e["root"].clone())
        .collect();
    let mut archived = Vec::new();
    if apply {
        let stamp = now;
        for root in duplicates.iter().flatten() {
            // conserva el primero de cada grupo
            if duplicates.iter().any(|group| group.first() == Some(root)) {
                continue;
            }
            archived.push(archive_skill(Path::new(root), stamp));
        }
        for root in &stale {
            if let Some(root) = root.as_str() {
                archived.push(archive_skill(Path::new(root), stamp));
            }
        }
        archived.retain(|v| !v.is_null());
    }
    json!({
        "total": entries.len(),
        "skills": entries,
        "duplicates": duplicates,
        "duplicateNames": duplicate_names,
        "stale": stale,
        "archived": archived,
        "applied": apply
    })
}

fn archive_skill(root: &Path, stamp: u64) -> Value {
    let Some(name) = root.file_name().and_then(|n| n.to_str()) else {
        return Value::Null;
    };
    let base = root.parent().unwrap_or_else(|| Path::new("."));
    let target = base.join(".archive").join(stamp.to_string()).join(name);
    if let Some(parent) = target.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    match std::fs::rename(root, &target) {
        Ok(()) => json!({"from": root.display().to_string(), "to": target.display().to_string()}),
        Err(_) => Value::Null,
    }
}

fn learn_skill(state: &AppState, session: &str, confirm: bool) -> anyhow::Result<Value> {
    let messages = state.store.list_messages(session, 200)?;
    let mut text = String::new();
    for message in &messages {
        if let Some(content) = message.get("content").and_then(Value::as_str) {
            text.push_str(content);
            text.push('\n');
        }
    }
    let mut proposal = proposal_from_text(session, &text);
    if confirm {
        let file = PathBuf::from(proposal["path"].as_str().unwrap_or_default());
        if let Some(dir) = file.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(&file, proposal["instructions"].as_str().unwrap_or_default())?;
        proposal["written"] = json!(true);
    }
    Ok(proposal)
}

fn proposal_from_text(session: &str, text: &str) -> Value {
    let known = [
        "read", "write", "edit", "shell", "glob", "grep", "patch", "webfetch", "repo_map", "todo",
    ];
    let mut tools: Vec<(String, usize)> = known
        .iter()
        .map(|tool| (tool.to_string(), text.matches(&format!("{tool}:")).count()))
        .filter(|(_, count)| *count > 0)
        .collect();
    tools.sort_by_key(|a| std::cmp::Reverse(a.1));
    let safe: String = session
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let name = format!("learned-{safe}");
    let tool_list = tools
        .iter()
        .map(|(tool, count)| format!("- `{tool}` ({count} usos)"))
        .collect::<Vec<_>>()
        .join("\n");
    let instructions = format!(
        "# {name}\n\n## Cuándo usar\nPatrón aprendido de la sesión `{session}`.\n\n## Herramientas observadas\n{tool_list}\n\n## Pasos\n1. Leer el contexto relevante antes de actuar.\n2. Ejecutar la herramienta adecuada y verificar el resultado.\n3. Cerrar con una comprobación real.\n"
    );
    let dir = crate::credentials::path()
        .parent()
        .map(|parent| parent.join("skills").join(&name))
        .unwrap_or_else(|| PathBuf::from(".aflyx-skills").join(&name));
    json!({
        "name": name,
        "description": format!("Patrón aprendido de {session}"),
        "tools": tools,
        "instructions": instructions,
        "path": dir.join("SKILL.md").display().to_string(),
        "written": false
    })
}

pub(crate) fn constant_eq(a: &str, b: &str) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.bytes().zip(b.bytes()) {
        diff |= x ^ y;
    }
    diff == 0
}

fn pct_decode(value: &str) -> String {
    let mut out = Vec::with_capacity(value.len());
    let mut iter = value.bytes().peekable();
    while let Some(byte) = iter.next() {
        if byte == b'%' {
            let high = iter.next().and_then(hex);
            let low = iter.next().and_then(hex);
            if let (Some(high), Some(low)) = (high, low) {
                out.push(high * 16 + low);
                continue;
            }
        }
        out.push(byte);
    }
    String::from_utf8_lossy(&out).to_string()
}

fn hex(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

fn query_param(query: &str, key: &str) -> Option<String> {
    for pair in query.split('&') {
        let (name, value) = pair.split_once('=').unwrap_or((pair, ""));
        if name == key {
            return Some(pct_decode(value));
        }
    }
    None
}

fn url_encode(value: &str) -> String {
    let mut out = String::new();
    for byte in value.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

fn short_hash(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    digest[..8].iter().map(|b| format!("{b:02x}")).collect()
}

fn mask(token: &str) -> String {
    if token.len() <= 8 {
        "****".into()
    } else {
        format!("{}…{}", &token[..4], &token[token.len() - 4..])
    }
}

fn inject_token(url: &str, token: &str) -> String {
    if let Some(rest) = url.strip_prefix("https://") {
        format!("https://x-access-token:{token}@{rest}")
    } else if let Some(rest) = url.strip_prefix("http://") {
        format!("http://x-access-token:{token}@{rest}")
    } else {
        url.to_string()
    }
}

fn github_token(_state: &AppState) -> Option<String> {
    crate::credentials::resolve("provider:github", &["GITHUB_TOKEN"])
}

fn git_remote_repo(cwd: &Path) -> Option<String> {
    let (ok, url) = git(&["remote", "get-url", "origin"], cwd, 3).ok()?;
    if !ok {
        return None;
    }
    let url = url.trim();
    let path = url
        .strip_prefix("git@github.com:")
        .or_else(|| url.strip_prefix("https://github.com/"))?;
    Some(path.trim_end_matches(".git").to_string())
}

fn git(args: &[&str], cwd: &Path, timeout_secs: u64) -> anyhow::Result<(bool, String)> {
    let mut child = Command::new("git")
        .args(args)
        .current_dir(cwd)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let started = Instant::now();
    loop {
        if let Some(status) = child.try_wait()? {
            let output = child.wait_with_output()?;
            let stdout = String::from_utf8_lossy(&output.stdout).to_string();
            let stderr = String::from_utf8_lossy(&output.stderr).to_string();
            let text = if status.success() {
                stdout
            } else {
                format!("{stderr}{stdout}")
            };
            return Ok((status.success(), text));
        }
        if started.elapsed() > Duration::from_secs(timeout_secs) {
            let _ = child.kill();
            let _ = child.wait();
            anyhow::bail!("git timed out after {timeout_secs}s");
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn blocking_http(
    method: &str,
    url: &str,
    headers: &[(String, String)],
    body: Option<Vec<u8>>,
    content_type: Option<&str>,
    timeout_secs: u64,
) -> anyhow::Result<(u16, Vec<u8>)> {
    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(timeout_secs))
        .redirect(reqwest::redirect::Policy::limited(5))
        .build()?;
    let method = reqwest::Method::from_bytes(method.as_bytes())?;
    let mut request = client.request(method, url);
    for (name, value) in headers {
        request = request.header(name, value);
    }
    if let Some(content_type) = content_type {
        request = request.header("Content-Type", content_type);
    }
    if let Some(body) = body {
        request = request.body(body);
    }
    let response = request.send()?;
    let status = response.status().as_u16();
    let bytes = response.bytes()?.to_vec();
    Ok((status, bytes))
}

fn b64_encode(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let b = [
            chunk[0],
            *chunk.get(1).unwrap_or(&0),
            *chunk.get(2).unwrap_or(&0),
        ];
        out.push(TABLE[(b[0] >> 2) as usize] as char);
        out.push(TABLE[(((b[0] & 0b11) << 4) | (b[1] >> 4)) as usize] as char);
        out.push(if chunk.len() > 1 {
            TABLE[(((b[1] & 0b1111) << 2) | (b[2] >> 6)) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[(b[2] & 0b111111) as usize] as char
        } else {
            '='
        });
    }
    out
}

fn b64_decode(value: &str) -> anyhow::Result<Vec<u8>> {
    let mut out = Vec::new();
    let mut buffer = 0u32;
    let mut bits = 0u8;
    for byte in value.bytes() {
        if byte == b'=' || byte.is_ascii_whitespace() {
            continue;
        }
        let digit = match byte {
            b'A'..=b'Z' => byte - b'A',
            b'a'..=b'z' => byte - b'a' + 26,
            b'0'..=b'9' => byte - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => anyhow::bail!("invalid base64 character"),
        } as u32;
        buffer = (buffer << 6) | digit;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((buffer >> bits) as u8);
            buffer &= (1 << bits) - 1;
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_ida_y_vuelta() {
        let raw = b"hola mundo \x00\xff";
        assert_eq!(b64_decode(&b64_encode(raw)).unwrap(), raw);
    }

    #[test]
    fn fuzzy_encuentra_abreviaturas() {
        assert!(fuzzy_score("cpt", "compactar contexto") > 0);
        assert_eq!(fuzzy_score("zzz", "compactar"), 0);
    }

    #[test]
    fn wildcard_basico() {
        assert!(wildcard_match("*.rs", "main.rs"));
        assert!(!wildcard_match("*.rs", "main.ts"));
        assert!(wildcard_match("src/*/mod.rs", "src/api/mod.rs"));
    }

    #[test]
    fn curador_detecta_duplicados_y_archiva_con_consentimiento() {
        let base = std::env::temp_dir().join(format!("aflyx-curator-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let mut roots = Vec::new();
        for name in ["uno", "dos"] {
            let root = base.join(name);
            let dir = root.join("demo");
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(
                dir.join("SKILL.md"),
                "---\nname: demo\ndescription: x\n---\n\nHaz algo.\n",
            )
            .unwrap();
            roots.push(root);
        }
        let report = curate_roots(&roots, false);
        assert_eq!(report["duplicates"].as_array().unwrap().len(), 1);
        assert_eq!(report["archived"].as_array().unwrap().len(), 0);
        let applied = curate_roots(&roots, true);
        assert_eq!(applied["archived"].as_array().unwrap().len(), 1);
        assert_eq!(crate::extensions::discover_skills(&roots).len(), 1);
    }

    #[test]
    fn propuesta_de_skill_extrae_herramientas_sin_escribir() {
        let proposal = proposal_from_text("s-1", "shell: ls\nread: a\nshell: pwd\n");
        assert_eq!(proposal["name"], "learned-s-1");
        assert_eq!(proposal["tools"][0][0], "shell");
        assert_eq!(proposal["tools"][0][1], 2);
        assert_eq!(proposal["written"], false);
        assert!(proposal["instructions"].as_str().unwrap().contains("shell"));
    }

    #[test]
    fn safe_join_bloquea_escape() {
        let root = Path::new("/tmp/ws");
        assert!(safe_join(root, "../etc/passwd").is_err());
        assert!(safe_join(root, "a/b.txt").is_ok());
    }
}
