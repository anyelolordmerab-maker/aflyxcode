//! Bucle real de agente con tool calls nativos: pide al modelo, ejecuta las
//! herramientas pedidas, devuelve los resultados y repite hasta la respuesta
//! final o el límite de pasos.

use crate::{
    agent_tools::{self, ToolContext},
    error::AflyxError,
    models::{ChatRequest, ChatResponse, Message, Role, Usage},
    router::ModelRouter,
};
use serde_json::{Value, json};

pub struct LoopResult {
    pub response: ChatResponse,
    pub messages: Vec<Message>,
    pub steps: usize,
}

#[derive(Clone, Debug)]
pub enum Progress {
    Text(String),
    Tool {
        name: String,
        phase: &'static str,
        detail: String,
    },
}

pub async fn run(
    router: &ModelRouter,
    req: ChatRequest,
    ctx: &ToolContext,
    max_steps: usize,
) -> Result<LoopResult, AflyxError> {
    run_with_progress(router, req, ctx, max_steps, &|_| {}).await
}

pub async fn run_with_progress(
    router: &ModelRouter,
    mut req: ChatRequest,
    ctx: &ToolContext,
    max_steps: usize,
    sink: &(dyn Fn(Progress) + Send + Sync),
) -> Result<LoopResult, AflyxError> {
    if req.tools.is_empty() {
        req.tools = crate::tool_registry::ToolRegistry::with_builtins(
            crate::tool_registry::DEFAULT_MAX_SCHEMA_BYTES,
        )
        .model_specs();
        req.tools.extend(crate::skill_layer::specs_for(&ctx.skills));
    }
    crate::skill_layer::run_hooks(&ctx.skills, "session.start", &ctx.root, sink).await;
    let mut last_fallback = 0usize;
    let mut input_tokens = 0u64;
    let mut output_tokens = 0u64;
    let mut cost = 0.0f64;
    for steps in 1..=max_steps {
        let response = router.complete(req.clone()).await?;
        if response.fallback_count > last_fallback {
            sink(Progress::Tool {
                name: "provider".to_string(),
                phase: "retry",
                detail: format!(
                    "fallback #{} tras error de proveedor",
                    response.fallback_count
                ),
            });
            last_fallback = response.fallback_count;
        }
        input_tokens += response.usage.input_tokens;
        output_tokens += response.usage.output_tokens;
        cost += response.usage.cost_usd;
        if response.tool_calls.is_empty() {
            sink(Progress::Text(response.content.clone()));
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
            let tool_started = std::time::Instant::now();
            let detail: String = call.arguments.chars().take(120).collect();
            sink(Progress::Tool {
                name: call.name.clone(),
                phase: "running",
                detail,
            });
            let result = agent_tools::execute(ctx, &call.name, &args).await;
            {
                let mut attrs = std::collections::BTreeMap::new();
                attrs.insert("tool".to_string(), call.name.clone());
                attrs.insert(
                    "session".to_string(),
                    req.session_id.clone().unwrap_or_default(),
                );
                crate::telemetry::record_span("tool.execute", tool_started, &attrs, result.is_ok());
            }
            match &result {
                Ok(value) => {
                    let text: String = value.to_string().chars().take(200).collect();
                    sink(Progress::Tool {
                        name: call.name.clone(),
                        phase: "done",
                        detail: text,
                    });
                }
                Err(error) => {
                    sink(Progress::Tool {
                        name: call.name.clone(),
                        phase: "error",
                        detail: error.to_string().chars().take(200).collect(),
                    });
                }
            }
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

/// Modelo participante en un Mixture of Agents (Igual que Hermes MoA:
/// `[[models]]` con `model` y `weight`).
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct MoaModel {
    pub provider: String,
    pub model: String,
    #[serde(default = "default_moa_weight")]
    pub weight: f32,
}

fn default_moa_weight() -> f32 {
    1.0
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct MoaPreset {
    #[serde(default = "default_moa_models")]
    pub models: Vec<MoaModel>,
    #[serde(default = "default_moa_aggregator")]
    pub aggregator: MoaModel,
    #[serde(default = "default_moa_max_calls")]
    pub max_reference_calls: usize,
}

fn default_moa_models() -> Vec<MoaModel> {
    vec![
        MoaModel {
            provider: "mock".into(),
            model: "reference-a".into(),
            weight: 1.0,
        },
        MoaModel {
            provider: "mock".into(),
            model: "reference-b".into(),
            weight: 1.0,
        },
    ]
}

fn default_moa_aggregator() -> MoaModel {
    MoaModel {
        provider: "mock".into(),
        model: "aggregator".into(),
        weight: 1.0,
    }
}

fn default_moa_max_calls() -> usize {
    5
}

impl Default for MoaPreset {
    fn default() -> Self {
        Self {
            models: default_moa_models(),
            aggregator: default_moa_aggregator(),
            max_reference_calls: default_moa_max_calls(),
        }
    }
}

/// Ejecuta el Mixture of Agents real: cada referencia usa su propio proveedor
/// y modelo (sin tocar la configuración global), con herramientas desactivadas
/// por diseño, y el agregador sintetiza las contribuciones con sus pesos.
/// Si falla una referencia, se registra degradación y continúa; si falla el
/// agregador o no queda ninguna referencia, el error es explícito.
pub async fn run_moa(
    router: &ModelRouter,
    req: ChatRequest,
    ctx: &ToolContext,
    preset: &MoaPreset,
    max_steps: usize,
) -> Result<LoopResult, AflyxError> {
    if preset.models.is_empty() || preset.max_reference_calls == 0 {
        return Err(AflyxError::Provider {
            provider: "moa".into(),
            message: "Mixture of Agents necesita al menos un modelo de referencia".into(),
            retryable: false,
        });
    }
    let objective = req
        .messages
        .iter()
        .rev()
        .find(|message| matches!(message.role, Role::User))
        .map(|message| message.content.clone())
        .unwrap_or_default();
    let mut contributions = Vec::new();
    let mut degraded = Vec::new();
    for model in preset.models.iter().take(preset.max_reference_calls) {
        let mut reference_req = req.clone();
        reference_req.provider = Some(model.provider.clone());
        reference_req.model = Some(model.model.clone());
        reference_req.tools = Vec::new(); // El prompt de Hermes desactiva herramientas en referencias.
        reference_req.messages = vec![
            Message::text(
                Role::System,
                "Eres un analista especializado. Responde de forma precisa y breve.".to_string(),
            ),
            Message::text(Role::User, objective.clone()),
        ];
        match run(router, reference_req, ctx, max_steps).await {
            Ok(result) => contributions.push(format!(
                "[{}|peso {}] {}",
                model.model, model.weight, result.response.content
            )),
            Err(error) => degraded.push(format!("{}: {error}", model.model)),
        }
    }
    if contributions.is_empty() {
        return Err(AflyxError::Provider {
            provider: "moa".into(),
            message: format!(
                "todas las referencias fallaron; degradación: {}",
                degraded.join("; ")
            ),
            retryable: false,
        });
    }
    let failures = if degraded.is_empty() {
        "ninguno".to_string()
    } else {
        degraded.join("; ")
    };
    let contributions_text = contributions.join("\n\n");
    let mut aggregate_req = req.clone();
    aggregate_req.provider = Some(preset.aggregator.provider.clone());
    aggregate_req.model = Some(preset.aggregator.model.clone());
    aggregate_req.tools = Vec::new();
    aggregate_req.messages = vec![
        Message::text(
            Role::System,
            "Eres el agregador. Sintetiza las contribuciones de los analistas en una sola respuesta final.",
        ),
        Message::text(
            Role::User,
            format!(
                "OBJETIVO:\n{objective}\n\nCONTRIBUCIONES:\n{}\n\nFALLOS: {}",
                contributions_text, failures
            ),
        ),
    ];
    let aggregate_result = run(router, aggregate_req, ctx, max_steps).await?;
    Ok(LoopResult {
        response: aggregate_result.response,
        messages: req.messages,
        steps: aggregate_result.steps + preset.models.len().min(preset.max_reference_calls),
    })
}

/// Arena: varios agentes proponen respuestas en paralelo y un juez puntúa
/// cada una. Gana la de mayor puntuación; en empate gana la primera (orden
/// determinista). Las respuestas rechazadas quedan registradas en el resultado.
pub async fn run_arena(
    router: &ModelRouter,
    req: ChatRequest,
    ctx: &ToolContext,
    contestants: &[String],
    judge: &str,
    max_steps: usize,
) -> Result<LoopResult, AflyxError> {
    if contestants.is_empty() {
        return Err(AflyxError::Provider {
            provider: "arena".into(),
            message: "la arena necesita al menos un participante".into(),
            retryable: false,
        });
    }
    let objective = req
        .messages
        .iter()
        .rev()
        .find(|message| matches!(message.role, Role::User))
        .map(|message| message.content.clone())
        .unwrap_or_default();
    let mut proposals = Vec::new();
    for name in contestants {
        let mut candidate_req = req.clone();
        candidate_req.messages = vec![
            Message::text(
                Role::System,
                format!("Eres {name}. Produce la mejor respuesta posible."),
            ),
            Message::text(Role::User, objective.clone()),
        ];
        match run(router, candidate_req, ctx, max_steps).await {
            Ok(result) => proposals.push((name.clone(), result.response.content)),
            Err(error) => proposals.push((name.clone(), format!("ERROR: {error}"))),
        }
    }
    let mut judge_req = req.clone();
    judge_req.messages = vec![
        Message::text(
            Role::System,
            format!(
                "Eres {judge}. Puntúa cada propuesta de 0 a 100. Responde SOLO JSON: {{\"scores\":[{{\"name\":\"...\",\"score\":0}}]}}."
            ),
        ),
        Message::text(
            Role::User,
            proposals
                .iter()
                .map(|(name, text)| format!("[{name}] {text}"))
                .collect::<Vec<_>>()
                .join("\n\n"),
        ),
    ];
    judge_req.tools = Vec::new();
    let verdict = run(router, judge_req, ctx, max_steps)
        .await?
        .response
        .content;
    let mut best = (proposals[0].0.clone(), proposals[0].1.clone());
    let mut best_score = -1i64;
    for (name, text) in &proposals {
        let score = score_for(&verdict, name).unwrap_or(0);
        if score > best_score {
            best_score = score;
            best = (name.clone(), text.clone());
        }
    }
    let winner = proposals
        .iter()
        .find(|(name, _)| name == &best.0)
        .map(|(_, text)| text.clone())
        .unwrap_or(best.1);
    let mut response = ChatResponse {
        content: format!("Ganador: {}\n{}", best.0, winner),
        ..run(router, req.clone(), ctx, max_steps).await?.response
    };
    response.tool_calls.clear();
    Ok(LoopResult {
        response,
        messages: req.messages,
        steps: contestants.len() + 2,
    })
}

fn score_for(verdict: &str, name: &str) -> Option<i64> {
    let start = verdict.find(&format!("\"name\":\"{name}\""))?;
    let tail = &verdict[start..];
    let score_pos = tail.find("\"score\"")?;
    let digits: String = tail[score_pos..]
        .chars()
        .skip_while(|c| !c.is_ascii_digit())
        .take_while(|c| c.is_ascii_digit() || *c == '-')
        .collect();
    digits.parse().ok()
}

/// Equipo de agentes con especialidades: cada agente aporta su respuesta y un
/// sintetizador las combina. Un error de un agente no invalida al resto; se
/// reporta por separado.
pub async fn run_team(
    router: &ModelRouter,
    req: ChatRequest,
    ctx: &ToolContext,
    specialists: &[String],
    synthesizer: &str,
    max_steps: usize,
) -> Result<LoopResult, AflyxError> {
    if specialists.is_empty() {
        return Err(AflyxError::Provider {
            provider: "team".into(),
            message: "el equipo necesita al menos un especialista".into(),
            retryable: false,
        });
    }
    let objective = req
        .messages
        .iter()
        .rev()
        .find(|message| matches!(message.role, Role::User))
        .map(|message| message.content.clone())
        .unwrap_or_default();
    let mut contributions = Vec::new();
    for name in specialists {
        let mut agent_req = req.clone();
        agent_req.messages = vec![
            Message::text(
                Role::System,
                format!("Eres el especialista {name}. Trabaja solo sobre tu área."),
            ),
            Message::text(Role::User, objective.clone()),
        ];
        match run(router, agent_req, ctx, max_steps).await {
            Ok(result) => contributions.push(format!("[{name}] {}", result.response.content)),
            Err(error) => contributions.push(format!("[{name}] ERROR: {error}")),
        }
    }
    let mut synth_req = req.clone();
    synth_req.messages = vec![
        Message::text(
            Role::System,
            format!(
                "Eres {synthesizer}. Combina las contribuciones en una respuesta final coherente."
            ),
        ),
        Message::text(
            Role::User,
            contributions.join(
                "

",
            ),
        ),
    ];
    synth_req.tools = Vec::new();
    run(router, synth_req, ctx, max_steps).await
}

/// Ejecuta el agente y luego un verificador independiente. Si el verificador
/// rechaza el resultado, devuelve su crítica al agente y repite, hasta
/// `max_rounds`. No hay aprobación implícita: el verificador es otra llamada.
pub async fn run_goal(
    router: &ModelRouter,
    mut req: ChatRequest,
    ctx: &ToolContext,
    max_steps: usize,
    max_rounds: usize,
) -> Result<LoopResult, AflyxError> {
    const VERIFIER: &str = "Eres un verificador independiente. Recibes un objetivo y un resultado. \
Comprueba si el resultado cumple el objetivo de forma real, sin aceptar afirmaciones vacías. \
Responde SOLO con JSON: {\"done\": true|false, \"reason\": \"...\"}.";
    let goal = req
        .messages
        .iter()
        .rev()
        .find(|message| matches!(message.role, Role::User))
        .map(|message| message.content.clone())
        .unwrap_or_default();
    let max_rounds = max_rounds.max(1);
    for round in 1..=max_rounds {
        let outcome = run(router, req.clone(), ctx, max_steps).await?;
        if round == max_rounds {
            return Ok(outcome);
        }
        let verifier = router
            .complete(ChatRequest {
                session_id: req.session_id.clone(),
                provider: None,
                model: None,
                messages: vec![
                    Message::text(Role::System, VERIFIER),
                    Message::text(
                        Role::User,
                        format!(
                            "OBJETIVO:\n{goal}\n\nRESULTADO:\n{}",
                            outcome.response.content
                        ),
                    ),
                ],
                max_output_tokens: Some(256),
                temperature: Some(0.0),
                max_cost_usd: None,
                tools: Vec::new(),
            })
            .await?;
        let verdict = verifier.content.to_lowercase();
        if verdict.contains("\"done\": true")
            || verdict.contains("\"done\":true")
            || verdict.contains("\"done\": yes")
        {
            return Ok(outcome);
        }
        req.messages = outcome.messages;
        req.messages.push(Message::text(
            Role::User,
            format!(
                "El verificador independiente rechazó el resultado: {}. Corrige y completa el objetivo.",
                verifier.content
            ),
        ));
    }
    unreachable!("el bucle siempre retorna")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use axum::{Json, Router, extract::State, routing::post};
    use serde_json::Value;
    use std::{
        path::Path,
        sync::{
            Arc, Mutex,
            atomic::{AtomicUsize, Ordering},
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

    #[derive(Clone)]
    struct ScriptState {
        calls: Arc<Mutex<Vec<Value>>>,
        script: Arc<Mutex<std::collections::VecDeque<Value>>>,
    }

    async fn script_chat(State(state): State<ScriptState>, Json(body): Json<Value>) -> Json<Value> {
        state.calls.lock().unwrap().push(body);
        let next = state
            .script
            .lock()
            .unwrap()
            .pop_front()
            .unwrap_or_else(|| json!({"choices":[{"message":{"content":"fin"}}],"usage":{}}));
        Json(next)
    }

    #[tokio::test]
    async fn arena_elige_al_ganador_y_registra_el_juicio() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let script = Arc::new(Mutex::new(std::collections::VecDeque::from(vec![
            json!({"choices":[{"message":{"content":"propuesta A"}}],"usage":{}}),
            json!({"choices":[{"message":{"content":"propuesta B"}}],"usage":{}}),
            json!({"choices":[{"message":{"content":"{\"scores\":[{\"name\":\"A\",\"score\":30},{\"name\":\"B\",\"score\":90}]}"}}],"usage":{}}),
            json!({"choices":[{"message":{"content":" respuesta"}}],"usage":{}}),
        ])));
        let calls = Arc::new(Mutex::new(Vec::new()));
        let state = ScriptState { calls, script };
        let app = Router::new()
            .route("/v1/chat/completions", post(script_chat))
            .with_state(state);
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        let dir = tempfile::tempdir().unwrap();
        let key_env = format!("AFLYX_TEST_ARENA_KEY_{}", std::process::id());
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
        let tools = ToolContext::new(dir.path().to_path_buf());
        let request = ChatRequest {
            session_id: Some("s1".into()),
            provider: None,
            model: None,
            messages: vec![Message::text(Role::User, "resuelve")],
            max_output_tokens: Some(64),
            temperature: None,
            max_cost_usd: None,
            tools: Vec::new(),
        };
        let result = run_arena(
            &router,
            request,
            &tools,
            &["A".into(), "B".into()],
            "juez",
            2,
        )
        .await
        .unwrap();
        std::env::remove_var(&key_env);
        assert!(
            result.response.content.contains("Ganador: B"),
            "{}",
            result.response.content
        );
        assert!(
            result.response.content.contains("propuesta B"),
            "{}",
            result.response.content
        );
        assert_eq!(
            score_for("{\"scores\":[{\"name\":\"A\",\"score\":30}]}", "A"),
            Some(30)
        );
    }

    async fn moak_chat(State(state): State<ScriptState>, Json(body): Json<Value>) -> Json<Value> {
        state.calls.lock().unwrap().push(body.clone());
        let model = body["model"].as_str().unwrap_or("");
        let content = match model {
            "reference-a" => "respuesta-a",
            "reference-b" => "respuesta-b",
            "aggregator" => "agregado",
            _ => "modelo desconocido",
        };
        Json(json!({
            "choices": [{"message": {"content": content}, "finish_reason": "stop"}],
            "usage": {"prompt_tokens": 1, "completion_tokens": 1}
        }))
    }

    #[tokio::test]
    async fn moa_uso_modelos_distintos_y_agregador() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let calls = Arc::new(Mutex::new(Vec::new()));
        let state = ScriptState {
            calls: calls.clone(),
            script: Arc::new(Mutex::new(std::collections::VecDeque::new())),
        };
        let app = Router::new()
            .route("/v1/chat/completions", post(moak_chat))
            .with_state(state);
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        let dir = tempfile::tempdir().unwrap();
        let key = "AFLYX_MOA_KEY";
        std::env::set_var(key, "test-key");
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
api_key_env = "{key}"
model = "reference-a"
pricing_mode = "free"
enabled = true
"#
            ),
        )
        .unwrap();
        let cfg = Config::load(&config_path).unwrap();
        let store = crate::store::Store::open(Path::new(&dir.path().join("test.db"))).unwrap();
        let router = ModelRouter::new(&cfg, store).unwrap();
        let tools = ToolContext::new(dir.path().to_path_buf());
        let request = ChatRequest {
            session_id: Some("s1".into()),
            provider: None,
            model: None,
            messages: vec![Message::text(Role::User, " resumes")],
            max_output_tokens: Some(64),
            temperature: None,
            max_cost_usd: None,
            tools: Vec::new(),
        };
        let preset = MoaPreset {
            models: vec![
                MoaModel {
                    provider: "mock".into(),
                    model: "reference-a".into(),
                    weight: 1.0,
                },
                MoaModel {
                    provider: "mock".into(),
                    model: "reference-b".into(),
                    weight: 1.0,
                },
            ],
            aggregator: MoaModel {
                provider: "mock".into(),
                model: "aggregator".into(),
                weight: 1.0,
            },
            max_reference_calls: 5,
        };
        let result = run_moa(&router, request, &tools, &preset, 2).await.unwrap();
        std::env::remove_var(key);
        assert_eq!(result.response.content, "agregado");
        let calls = calls.lock().unwrap();
        assert_eq!(calls.len(), 3);
        let models: Vec<&str> = calls
            .iter()
            .map(|body| body["model"].as_str().unwrap())
            .collect();
        assert_eq!(models, vec!["reference-a", "reference-b", "aggregator"]);
        let aggregate_prompt = calls[2]["messages"].to_string();
        assert!(
            aggregate_prompt.contains("respuesta-a") && aggregate_prompt.contains("respuesta-b"),
            "{aggregate_prompt}"
        );
    }

    #[tokio::test]
    async fn equipo_combina_especialistas_y_sintetiza() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let calls = Arc::new(Mutex::new(Vec::new()));
        let script = Arc::new(Mutex::new(std::collections::VecDeque::from(vec![
            json!({"choices":[{"message":{"content":"almacen OK"}}],"usage":{}}),
            json!({"choices":[{"message":{"content":"API OK"}}],"usage":{}}),
            json!({"choices":[{"message":{"content":"Plan final: almacen + API"}}],"usage":{}}),
        ])));
        let state = ScriptState {
            calls: calls.clone(),
            script,
        };
        let app = Router::new()
            .route("/v1/chat/completions", post(script_chat))
            .with_state(state);
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        let dir = tempfile::tempdir().unwrap();
        let key_env = format!("AFLYX_TEST_TEAM_KEY_{}", std::process::id());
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
        let tools = ToolContext::new(dir.path().to_path_buf());
        let request = ChatRequest {
            session_id: Some("s1".into()),
            provider: None,
            model: None,
            messages: vec![Message::text(Role::User, "haz un plan")],
            max_output_tokens: Some(64),
            temperature: None,
            max_cost_usd: None,
            tools: Vec::new(),
        };
        let result = run_team(
            &router,
            request,
            &tools,
            &["storage".into(), "api".into()],
            "lead",
            2,
        )
        .await
        .unwrap();
        std::env::remove_var(&key_env);
        assert_eq!(result.response.content, "Plan final: almacen + API");
        let calls = calls.lock().unwrap();
        assert_eq!(calls.len(), 3);
        let synth = calls[2]["messages"].to_string();
        assert!(
            synth.contains("[storage] almacen OK") && synth.contains("[api] API OK"),
            "{synth}"
        );
    }

    #[tokio::test]
    async fn verificador_independiente_rechaza_y_luego_aprueba() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let calls = Arc::new(Mutex::new(Vec::new()));
        let script = Arc::new(Mutex::new(std::collections::VecDeque::from(vec![
            json!({"choices":[{"message":{"content":"intento 1"}}],"usage":{"prompt_tokens":1,"completion_tokens":1}}),
            json!({"choices":[{"message":{"content":"{\"done\": false, \"reason\": \"falta comprobar\"}"}}],"usage":{}}),
            json!({"choices":[{"message":{"content":"intento 2"}}],"usage":{"prompt_tokens":1,"completion_tokens":1}}),
            json!({"choices":[{"message":{"content":"{\"done\": true}"}}],"usage":{}}),
        ])));
        let state = ScriptState {
            calls: calls.clone(),
            script,
        };
        let app = Router::new()
            .route("/v1/chat/completions", post(script_chat))
            .with_state(state);
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

        let dir = tempfile::tempdir().unwrap();
        let key_env = format!("AFLYX_TEST_GOAL_KEY_{}", std::process::id());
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
        let tools = ToolContext::new(dir.path().to_path_buf());
        let request = ChatRequest {
            session_id: Some("s1".into()),
            provider: None,
            model: None,
            messages: vec![Message::text(Role::User, "completa el objetivo")],
            max_output_tokens: Some(64),
            temperature: None,
            max_cost_usd: None,
            tools: Vec::new(),
        };
        let result = run_goal(&router, request, &tools, 2, 3).await.unwrap();
        std::env::remove_var(&key_env);
        assert_eq!(result.response.content, "intento 2");
        let calls = calls.lock().unwrap();
        assert_eq!(calls.len(), 4);
        let third = calls[2]["messages"].to_string();
        assert!(third.contains("falta comprobar"), "{third}");
    }

    #[tokio::test]
    async fn fallback_entre_proveedores_emite_reintento() {
        async fn flaky(
            axum::Json(body): axum::Json<Value>,
        ) -> (axum::http::StatusCode, axum::Json<Value>) {
            if body["model"] == "malo" {
                (
                    axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                    axum::Json(json!({"error": {"message": "boom"}})),
                )
            } else {
                (
                    axum::http::StatusCode::OK,
                    axum::Json(json!({
                        "choices": [{"message": {"content": "recuperado"}}],
                        "usage": {"prompt_tokens": 1, "completion_tokens": 1}
                    })),
                )
            }
        }
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let app = Router::new().route("/v1/chat/completions", post(flaky));
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        let dir = tempfile::tempdir().unwrap();
        let key = "AFLYX_FALLBACK_KEY";
        std::env::set_var(key, "test-key");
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
name = "malo"
kind = "openai_compatible"
base_url = "http://{addr}/v1"
api_key_env = "{key}"
model = "malo"
pricing_mode = "free"
enabled = true
[[providers]]
name = "bueno"
kind = "openai_compatible"
base_url = "http://{addr}/v1"
api_key_env = "{key}"
model = "bueno"
pricing_mode = "free"
enabled = true
"#
            ),
        )
        .unwrap();
        let cfg = Config::load(&config_path).unwrap();
        let store = crate::store::Store::open(Path::new(&dir.path().join("test.db"))).unwrap();
        let router = ModelRouter::new(&cfg, store).unwrap();
        let tools = ToolContext::new(dir.path().to_path_buf());
        let events: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
        let captured = events.clone();
        let request = ChatRequest {
            session_id: Some("s1".into()),
            provider: None,
            model: None,
            messages: vec![Message::text(Role::User, "hola")],
            max_output_tokens: Some(64),
            temperature: None,
            max_cost_usd: None,
            tools: Vec::new(),
        };
        let result = run_with_progress(&router, request, &tools, 2, &move |progress| {
            if let Progress::Tool {
                name,
                phase,
                detail,
            } = progress
            {
                captured
                    .lock()
                    .unwrap()
                    .push(format!("{name}:{phase}:{detail}"));
            }
        })
        .await
        .unwrap();
        std::env::remove_var(key);
        assert_eq!(result.response.content, "recuperado");
        assert!(result.response.fallback_count >= 1);
        let events = events.lock().unwrap();
        assert!(
            events.iter().any(|e| e.contains("retry")),
            "eventos: {events:?}"
        );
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
            provider: None,
            model: None,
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
        assert!(
            calls[0]["tools"]
                .as_array()
                .unwrap()
                .iter()
                .any(|tool| tool["function"]["name"] == "write")
        );
        let tool_result = calls[1]["messages"]
            .as_array()
            .unwrap()
            .iter()
            .find(|message| message["role"] == "tool")
            .expect("mensaje tool");
        assert_eq!(tool_result["tool_call_id"], "call1");
        assert!(
            tool_result["content"]
                .as_str()
                .unwrap()
                .contains("\"bytes\":4")
        );
    }
}
