//! Bucle real de agente con tool calls nativos: pide al modelo, ejecuta las
//! herramientas pedidas, devuelve los resultados y repite hasta la respuesta
//! final o el límite de pasos.

use crate::{
    agent_tools::{self, ToolContext},
    error::AflyxError,
    models::{ChatRequest, ChatResponse, Message, Role, Usage},
    router::ModelRouter,
};
use serde_json::{json, Value};

pub struct LoopResult {
    pub response: ChatResponse,
    pub messages: Vec<Message>,
    pub steps: usize,
}

pub async fn run(
    router: &ModelRouter,
    mut req: ChatRequest,
    ctx: &ToolContext,
    max_steps: usize,
) -> Result<LoopResult, AflyxError> {
    if req.tools.is_empty() {
        req.tools = crate::tool_registry::ToolRegistry::with_builtins(
            crate::tool_registry::DEFAULT_MAX_SCHEMA_BYTES,
        )
        .model_specs();
    }
    let mut input_tokens = 0u64;
    let mut output_tokens = 0u64;
    let mut cost = 0.0f64;
    for steps in 1..=max_steps {
        let response = router.complete(req.clone()).await?;
        input_tokens += response.usage.input_tokens;
        output_tokens += response.usage.output_tokens;
        cost += response.usage.cost_usd;
        if response.tool_calls.is_empty() {
            let response = ChatResponse {
                usage: Usage {
                    input_tokens,
                    output_tokens,
                    cost_usd: cost,
                    cost_is_estimate: true,
                },
                ..response
            };
            return Ok(LoopResult {
                response,
                messages: req.messages,
                steps,
            });
        }
        req.messages.push(Message {
            role: Role::Assistant,
            content: response.content.clone(),
            tool_calls: response.tool_calls.clone(),
            ..Message::default()
        });
        for call in &response.tool_calls {
            let args: Value = match serde_json::from_str(&call.arguments) {
                Ok(value) => value,
                Err(error) => {
                    json!({"_argument_error": format!("argumentos JSON inválidos: {error}")})
                }
            };
            let result = agent_tools::execute(ctx, &call.name, &args).await;
            let content = match result {
                Ok(value) => value.to_string(),
                Err(error) => json!({"error": error.to_string()}).to_string(),
            };
            req.messages.push(Message {
                role: Role::Tool,
                content,
                tool_call_id: Some(call.id.clone()),
                name: Some(call.name.clone()),
                ..Message::default()
            });
        }
    }
    Err(AflyxError::Provider {
        provider: "agent".into(),
        message: format!("límite de {max_steps} pasos alcanzado sin respuesta final"),
        retryable: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use axum::{extract::State, routing::post, Json, Router};
    use serde_json::Value;
    use std::{
        path::Path,
        sync::{
            atomic::{AtomicUsize, Ordering},
            Arc, Mutex,
        },
    };

    #[derive(Clone)]
    struct MockState {
        calls: Arc<Mutex<Vec<Value>>>,
        count: Arc<AtomicUsize>,
    }

    async fn mock_chat(State(state): State<MockState>, Json(body): Json<Value>) -> Json<Value> {
        state.calls.lock().unwrap().push(body);
        let n = state.count.fetch_add(1, Ordering::SeqCst);
        if n == 0 {
            Json(json!({
                "choices": [{
                    "message": {
                        "role": "assistant",
                        "content": "",
                        "tool_calls": [{
                            "id": "call1",
                            "type": "function",
                            "function": {
                                "name": "write",
                                "arguments": "{\"path\":\"out.txt\",\"content\":\"hola\"}"
                            }
                        }]
                    }
                }],
                "usage": {"prompt_tokens": 3, "completion_tokens": 2}
            }))
        } else {
            Json(json!({
                "choices": [{"message": {"role": "assistant", "content": "listo"}}],
                "usage": {"prompt_tokens": 4, "completion_tokens": 1}
            }))
        }
    }

    #[tokio::test]
    async fn bucle_ejecuta_tool_y_devuelve_el_resultado_al_modelo() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("listener");
        let addr = listener.local_addr().unwrap();
        let state = MockState {
            calls: Arc::new(Mutex::new(Vec::new())),
            count: Arc::new(AtomicUsize::new(0)),
        };
        let calls = state.calls.clone();
        let app = Router::new()
            .route("/v1/chat/completions", post(mock_chat))
            .with_state(state);
        tokio::spawn(async move {
            axum::serve(listener, app).await.unwrap();
        });

        let dir = tempfile::tempdir().unwrap();
        let key_env = format!("AFLYX_TEST_KEY_{}", std::process::id());
        std::env::set_var(&key_env, "test-key");
        let config_path = dir.path().join("aflyx.toml");
        std::fs::write(
            &config_path,
            format!(
                r#"
[server]
bind = "127.0.0.1:0"
[storage]
database = "test.db"
[automation]
[budgets]
daily_usd = 100.0
[[providers]]
name = "mock"
kind = "openai_compatible"
base_url = "http://{addr}/v1"
api_key_env = "{key_env}"
model = "mock"
enabled = true
"#
            ),
        )
        .unwrap();
        let cfg = Config::load(&config_path).unwrap();
        let store = crate::store::Store::open(Path::new(&dir.path().join("test.db"))).unwrap();
        let router = ModelRouter::new(&cfg, store).unwrap();
        let tools = ToolContext::new(dir.path().to_path_buf()).with_permissions(true, false);
        let request = ChatRequest {
            session_id: Some("s1".into()),
            messages: vec![Message::text(Role::User, "escribe hola")],
            max_output_tokens: Some(64),
            temperature: None,
            max_cost_usd: None,
            tools: Vec::new(),
        };
        let result = run(&router, request, &tools, 4).await.unwrap();
        std::env::remove_var(&key_env);

        assert_eq!(result.response.content, "listo");
        assert_eq!(result.steps, 2);
        assert_eq!(
            std::fs::read_to_string(dir.path().join("out.txt")).unwrap(),
            "hola"
        );
        let calls = calls.lock().unwrap();
        assert_eq!(calls.len(), 2);
        assert!(calls[0]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .any(|tool| tool["function"]["name"] == "write"));
        let tool_result = calls[1]["messages"]
            .as_array()
            .unwrap()
            .iter()
            .find(|message| message["role"] == "tool")
            .expect("mensaje tool");
        assert_eq!(tool_result["tool_call_id"], "call1");
        assert!(tool_result["content"]
            .as_str()
            .unwrap()
            .contains("\"bytes\":4"));
    }
}
