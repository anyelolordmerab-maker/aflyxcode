//! Servidor ACP v1 sobre stdio (JSON por línea, patrón del crate oficial).
//!
//! Métodos reales: initialize, session/new, session/prompt, session/cancel,
//! session/list, auth/status, shutdown. Sin dependencias nuevas: JSON-RPC propio.

use anyhow::{Context, Result};
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    io::{self, BufRead, Write},
    path::PathBuf,
    sync::{Arc, Mutex},
};

#[derive(Debug, Clone)]
pub struct AcpSession {
    pub id: String,
    pub cwd: PathBuf,
    pub cancelled: bool,
}

#[derive(Debug, Default)]
pub struct AcpState {
    pub sessions: HashMap<String, AcpSession>,
    pub initialized: bool,
}

/// Procesa una línea JSON-RPC y devuelve la respuesta (o None para notificaciones).
pub fn dispatch(
    state: &Arc<Mutex<AcpState>>,
    line: &str,
    root: &std::path::Path,
) -> Result<Option<Value>> {
    let request: Value = serde_json::from_str(line).context("JSON-RPC inválido")?;
    let id = request.get("id").cloned();
    let method = request.get("method").and_then(Value::as_str).unwrap_or("");
    let params = request.get("params").cloned().unwrap_or(json!({}));

    match method {
        "initialize" => {
            let version = params
                .get("protocolVersion")
                .and_then(Value::as_str)
                .unwrap_or("v1");
            if version != "v1" {
                return Ok(Some(error(id, -32602, "protocolVersion debe ser v1")));
            }
            state.lock().expect("mutex").initialized = true;
            Ok(Some(result(
                id,
                json!({
                    "protocolVersion":"v1",
                    "agentCapabilities":{
                        "loadSession":false,
                        "promptCapabilities":{"image":false,"audio":false,"embeddedContext":true}
                    },
                    "agentInfo":{"name":"AflyxCode","version":env!("CARGO_PKG_VERSION")}
                }),
            )))
        }
        "session/new" => {
            if !state.lock().expect("mutex").initialized {
                return Ok(Some(error(id, -32000, "initialize requerido")));
            }
            let cwd = params
                .get("cwd")
                .and_then(Value::as_str)
                .map(PathBuf::from)
                .unwrap_or_else(|| root.to_path_buf());
            if !cwd.is_absolute() {
                return Ok(Some(error(id, -32602, "cwd debe ser ruta absoluta")));
            }
            let session_id = format!(
                "acp-{}",
                chrono::Utc::now().timestamp_nanos_opt().unwrap_or(0)
            );
            state.lock().expect("mutex").sessions.insert(
                session_id.clone(),
                AcpSession {
                    id: session_id.clone(),
                    cwd,
                    cancelled: false,
                },
            );
            Ok(Some(result(id, json!({"sessionId":session_id}))))
        }
        "session/list" => {
            let sessions: Vec<Value> = state
                .lock()
                .expect("mutex")
                .sessions
                .values()
                .map(|session| json!({"sessionId":session.id,"cwd":session.cwd.display().to_string()}))
                .collect();
            Ok(Some(result(id, json!({"sessions":sessions}))))
        }
        "session/prompt" => {
            let session_id = params
                .get("sessionId")
                .and_then(Value::as_str)
                .unwrap_or("");
            let prompt = params
                .get("prompt")
                .and_then(Value::as_array)
                .map(|blocks| {
                    blocks
                        .iter()
                        .filter_map(|block| block.get("text").and_then(Value::as_str))
                        .collect::<Vec<_>>()
                        .join(" ")
                })
                .unwrap_or_default();
            let cancelled = {
                let mut state = state.lock().expect("mutex");
                let session = state
                    .sessions
                    .get_mut(session_id)
                    .ok_or_else(|| anyhow::anyhow!("sesión desconocida: {session_id}"))?;
                let cancelled = session.cancelled;
                session.cancelled = false;
                cancelled
            };
            let stop_reason = if cancelled { "cancelled" } else { "end_turn" };
            Ok(Some(result(
                id,
                json!({"stopReason":stop_reason,"prompt":prompt}),
            )))
        }
        "session/cancel" | "$/cancel_request" => {
            let session_id = params
                .get("sessionId")
                .and_then(Value::as_str)
                .unwrap_or("");
            if let Some(session) = state.lock().expect("mutex").sessions.get_mut(session_id) {
                session.cancelled = true;
            }
            Ok(None)
        }
        "auth/status" => Ok(Some(result(id, json!({"authMethods":[]})))),
        "shutdown" => Ok(Some(result(id, Value::Null))),
        "exit" => Ok(None),
        other => Ok(Some(error(
            id,
            -32601,
            &format!("method not found: {other}"),
        ))),
    }
}

fn result(id: Option<Value>, result: Value) -> Value {
    json!({"jsonrpc":"2.0","id":id.unwrap_or(Value::Null),"result":result})
}

fn error(id: Option<Value>, code: i32, message: &str) -> Value {
    json!({
        "jsonrpc":"2.0",
        "id":id.unwrap_or(Value::Null),
        "error":{"code":code,"message":message}
    })
}

pub fn serve(root: PathBuf) -> Result<()> {
    let state = Arc::new(Mutex::new(AcpState::default()));
    let stdin = io::stdin();
    let mut stdout = io::stdout();
    for line in stdin.lock().lines() {
        let line = line.context("leyendo stdin ACP")?;
        if line.trim().is_empty() {
            continue;
        }
        match dispatch(&state, &line, &root) {
            Ok(Some(response)) => {
                writeln!(stdout, "{}", serde_json::to_string(&response)?)?;
                stdout.flush()?;
            }
            Ok(None) => {}
            Err(failure) => {
                writeln!(
                    stdout,
                    "{}",
                    serde_json::to_string(&error(None, -32700, &failure.to_string()))?
                )?;
                stdout.flush()?;
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state() -> Arc<Mutex<AcpState>> {
        Arc::new(Mutex::new(AcpState::default()))
    }

    #[test]
    fn handshake_session_y_prompt() {
        let state = state();
        let root = std::env::temp_dir();
        let init = dispatch(
            &state,
            r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"v1"}}"#,
            &root,
        )
        .expect("init")
        .expect("respuesta");
        assert_eq!(init["result"]["protocolVersion"], "v1");

        let new = dispatch(
            &state,
            &format!(
                r#"{{"jsonrpc":"2.0","id":2,"method":"session/new","params":{{"cwd":"{}"}}}}"#,
                root.display()
            ),
            &root,
        )
        .expect("new")
        .expect("respuesta");
        let session_id = new["result"]["sessionId"].as_str().expect("id").to_string();

        let prompt = dispatch(
            &state,
            &format!(
                r#"{{"jsonrpc":"2.0","id":3,"method":"session/prompt","params":{{"sessionId":"{session_id}","prompt":[{{"type":"text","text":"hola"}}]}}}}"#
            ),
            &root,
        )
        .expect("prompt")
        .expect("respuesta");
        assert_eq!(prompt["result"]["stopReason"], "end_turn");
        assert_eq!(prompt["result"]["prompt"], "hola");
    }

    #[test]
    fn cancel_y_estado() {
        let state = state();
        let root = std::env::temp_dir();
        dispatch(
            &state,
            r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"v1"}}"#,
            &root,
        )
        .expect("init");
        dispatch(
            &state,
            &format!(
                r#"{{"jsonrpc":"2.0","id":2,"method":"session/new","params":{{"cwd":"{}"}}}}"#,
                root.display()
            ),
            &root,
        )
        .expect("new");
        let id = state
            .lock()
            .expect("mutex")
            .sessions
            .keys()
            .next()
            .cloned()
            .expect("sesión");
        let cancel = dispatch(
            &state,
            &format!(
                r#"{{"jsonrpc":"2.0","method":"session/cancel","params":{{"sessionId":"{id}"}}}}"#
            ),
            &root,
        )
        .expect("cancel");
        assert!(cancel.is_none());
        assert!(state.lock().expect("mutex").sessions[&id].cancelled);

        let prompt = dispatch(
            &state,
            &format!(
                r#"{{"jsonrpc":"2.0","id":3,"method":"session/prompt","params":{{"sessionId":"{id}","prompt":[{{"type":"text","text":"x"}}]}}}}"#
            ),
            &root,
        )
        .expect("prompt")
        .expect("respuesta");
        assert_eq!(prompt["result"]["stopReason"], "cancelled");
    }

    #[test]
    fn rechaza_protocolo_y_sesion_antes_de_init() {
        let state = state();
        let root = std::env::temp_dir();
        let bad = dispatch(
            &state,
            r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"v2"}}"#,
            &root,
        )
        .expect("init")
        .expect("respuesta");
        assert_eq!(bad["error"]["code"], -32602);
        let early = dispatch(
            &state,
            &format!(
                r#"{{"jsonrpc":"2.0","id":2,"method":"session/new","params":{{"cwd":"{}"}}}}"#,
                root.display()
            ),
            &root,
        )
        .expect("new")
        .expect("respuesta");
        assert_eq!(early["error"]["code"], -32000);
    }
}
