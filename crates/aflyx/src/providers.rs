use crate::{
    config::ProviderConfig,
    error::AflyxError,
    models::{Message, ProviderReply, Role, ToolCall, ToolSpec},
};
use futures::StreamExt;
use reqwest::{Client, header};
use serde_json::{Value, json};
use std::time::Duration;
use tokio::sync::mpsc;

#[derive(Clone)]
pub struct ProviderClient {
    cfg: ProviderConfig,
    client: Client,
    api_key: String,
}
impl ProviderClient {
    pub fn new(cfg: ProviderConfig, api_key: String) -> anyhow::Result<Self> {
        let client = Client::builder()
            .connect_timeout(Duration::from_secs(10))
            .timeout(Duration::from_secs(120))
            .redirect(reqwest::redirect::Policy::none())
            .user_agent(concat!("AflyxCode/", env!("CARGO_PKG_VERSION")))
            .build()?;
        Ok(Self {
            cfg,
            client,
            api_key,
        })
    }
    pub fn name(&self) -> &str {
        &self.cfg.name
    }
    pub fn priority(&self) -> i32 {
        self.cfg.priority
    }
    pub fn model(&self) -> &str {
        &self.cfg.model
    }
    pub fn is_free(&self) -> bool {
        self.cfg.pricing_mode == "free"
    }
    pub fn estimate_cost(&self, input: u64, output: u64) -> f64 {
        (input as f64 * self.cfg.input_usd_per_million
            + output as f64 * self.cfg.output_usd_per_million)
            / 1_000_000.0
    }
    #[allow(dead_code)] // fachada sin herramientas, usada por tests y consumidores externos.
    pub async fn complete(
        &self,
        messages: &[Message],
        max_output: u32,
        temperature: Option<f32>,
    ) -> Result<ProviderReply, AflyxError> {
        self.complete_with_tools(messages, max_output, temperature, &[])
            .await
    }

    pub async fn complete_with_tools(
        &self,
        messages: &[Message],
        max_output: u32,
        temperature: Option<f32>,
        tools: &[ToolSpec],
    ) -> Result<ProviderReply, AflyxError> {
        match self.cfg.kind.as_str() {
            "openai_compatible" => {
                self.openai_compatible(messages, max_output, temperature, tools)
                    .await
            }
            "anthropic" => {
                self.anthropic(messages, max_output, temperature, tools)
                    .await
            }
            "gemini" => self.gemini(messages, max_output, temperature, tools).await,
            other => Err(AflyxError::Provider {
                provider: self.cfg.name.clone(),
                message: format!("unsupported provider kind {other}"),
                retryable: false,
            }),
        }
    }
    async fn send(&self, req: reqwest::RequestBuilder) -> Result<Value, AflyxError> {
        let response = req.send().await.map_err(|e| AflyxError::Provider {
            provider: self.cfg.name.clone(),
            message: e.to_string(),
            retryable: true,
        })?;
        let status = response.status();
        // 429 stays retryable even when the body is not JSON (proxy/HTML error pages).
        let retryable = status.as_u16() == 429 || status.is_server_error();
        let body = read_body_capped(response)
            .await
            .map_err(|message| AflyxError::Provider {
                provider: self.cfg.name.clone(),
                message: format!("HTTP {status}: {message}"),
                retryable,
            })?;
        let body: Value = serde_json::from_slice(&body).map_err(|e| AflyxError::Provider {
            provider: self.cfg.name.clone(),
            message: format!("HTTP {status}: invalid JSON response: {e}"),
            retryable,
        })?;
        if !status.is_success() {
            let msg = body
                .get("error")
                .and_then(|x| x.get("message"))
                .and_then(Value::as_str)
                .or_else(|| body.get("message").and_then(Value::as_str))
                .unwrap_or("upstream request failed");
            return Err(AflyxError::Provider {
                provider: self.cfg.name.clone(),
                message: format!("HTTP {status}: {msg}"),
                retryable: status.as_u16() == 429 || status.is_server_error(),
            });
        }
        Ok(body)
    }

    /// Extrae un fragmento de texto de una línea SSE (`data: {...}`).
    /// Clasifica un fragmento SSE como texto, razonamiento o fin de flujo.
    pub fn parse_sse_event(line: &str) -> Option<(&'static str, String)> {
        let payload = line.strip_prefix("data:")?.trim();
        if payload == "[DONE]" {
            return None;
        }
        let value: Value = serde_json::from_str(payload).ok()?;
        if let Some(text) = value
            .pointer("/choices/0/delta/reasoning_content")
            .or_else(|| value.pointer("/choices/0/delta/reasoning"))
            .or_else(|| value.pointer("/delta/thinking"))
            .and_then(Value::as_str)
        {
            return Some(("thinking", text.to_string()));
        }
        Self::parse_sse_delta(line).map(|text| ("delta", text))
    }

    pub fn parse_sse_delta(line: &str) -> Option<String> {
        let payload = line.strip_prefix("data:")?.trim();
        if payload == "[DONE]" {
            return None;
        }
        let value: Value = serde_json::from_str(payload).ok()?;
        value
            .pointer("/choices/0/delta/content")
            .or_else(|| value.pointer("/choices/0/delta/text"))
            .or_else(|| value.pointer("/delta/text"))
            .and_then(Value::as_str)
            .map(str::to_string)
    }

    /// Streaming real: devuelve fragmentos de texto tal como llegan del proveedor.
    #[allow(dead_code)] // conservado: el chat usa agent_loop con progreso
    pub async fn stream(
        &self,
        messages: &[Message],
        max_output: u32,
        temperature: Option<f32>,
    ) -> Result<mpsc::UnboundedReceiver<Result<String, AflyxError>>, AflyxError> {
        if self.cfg.kind != "openai_compatible" {
            return Err(AflyxError::Provider {
                provider: self.cfg.name.clone(),
                message: "streaming disponible para proveedores openai_compatible".into(),
                retryable: false,
            });
        }
        let msgs: Vec<Value> = messages
            .iter()
            .map(|m| {
                json!({
                    "role": match m.role { Role::System => "system", Role::User => "user", Role::Assistant => "assistant", Role::Tool => "tool" },
                    "content": m.content
                })
            })
            .collect();
        let mut body = json!({
            "model": self.cfg.model,
            "messages": msgs,
            "max_tokens": max_output,
            "stream": true
        });
        if let Some(temp) = temperature {
            body["temperature"] = json!(temp);
        }
        let url = format!(
            "{}/chat/completions",
            self.cfg.base_url.trim_end_matches('/')
        );
        let response = self
            .client
            .post(url)
            .bearer_auth(&self.api_key)
            .json(&body)
            .send()
            .await
            .map_err(|error| AflyxError::Provider {
                provider: self.cfg.name.clone(),
                message: error.to_string(),
                retryable: true,
            })?;
        let status = response.status();
        if !status.is_success() {
            let body = read_body_capped(response)
                .await
                .unwrap_or_else(|message| format!("HTTP {status}: {message}").into_bytes());
            return Err(AflyxError::Provider {
                provider: self.cfg.name.clone(),
                message: format!("HTTP {status}: {}", String::from_utf8_lossy(&body)),
                retryable: status.as_u16() == 429 || status.is_server_error(),
            });
        }
        let (tx, rx) = mpsc::unbounded_channel();
        tokio::spawn(async move {
            let mut stream = response.bytes_stream();
            let mut buffer = String::new();
            let mut total = 0usize;
            while let Some(chunk) = stream.next().await {
                let chunk = match chunk {
                    Ok(chunk) => chunk,
                    Err(error) => {
                        let _ = tx.send(Err(AflyxError::Provider {
                            provider: "stream".into(),
                            message: error.to_string(),
                            retryable: true,
                        }));
                        return;
                    }
                };
                total += chunk.len();
                if total > 4_000_000 {
                    let _ = tx.send(Err(AflyxError::Provider {
                        provider: "stream".into(),
                        message: "respuesta de streaming demasiado grande".into(),
                        retryable: false,
                    }));
                    return;
                }
                buffer.push_str(&String::from_utf8_lossy(&chunk));
                while let Some(position) = buffer.find('\n') {
                    let line: String = buffer.drain(..=position).collect();
                    if let Some((kind, delta)) = Self::parse_sse_event(line.trim()) {
                        let prefix = if kind == "thinking" { "thinking:" } else { "" };
                        if tx.send(Ok(format!("{prefix}{delta}"))).is_err() {
                            return;
                        }
                    }
                }
            }
        });
        Ok(rx)
    }

    pub fn with_model(&self, model: &str) -> Self {
        let mut cfg = self.cfg.clone();
        cfg.model = model.to_string();
        Self {
            cfg,
            api_key: self.api_key.clone(),
            client: self.client.clone(),
        }
    }

    async fn openai_compatible(
        &self,
        messages: &[Message],
        max: u32,
        temperature: Option<f32>,
        tools: &[ToolSpec],
    ) -> Result<ProviderReply, AflyxError> {
        let msgs: Vec<Value> = messages
            .iter()
            .map(|m| {
                let role = match m.role {
                    Role::System => "system",
                    Role::User => "user",
                    Role::Assistant => "assistant",
                    Role::Tool => "tool",
                };
                let mut msg = json!({"role": role, "content": m.content});
                if !m.tool_calls.is_empty() {
                    msg["tool_calls"] = json!(
                        m.tool_calls
                            .iter()
                            .map(|c| json!({
                                "id": c.id,
                                "type": "function",
                                "function": {"name": c.name, "arguments": c.arguments}
                            }))
                            .collect::<Vec<_>>()
                    );
                }
                if let Some(id) = &m.tool_call_id {
                    msg["tool_call_id"] = json!(id);
                }
                if let Some(name) = &m.name {
                    msg["name"] = json!(name);
                }
                msg
            })
            .collect();
        let mut body = json!({"model": self.cfg.model, "messages": msgs, "max_tokens": max});
        if !tools.is_empty() {
            body["tools"] = json!(
                tools
                    .iter()
                    .map(|t| json!({
                        "type": "function",
                        "function": {
                            "name": t.name,
                            "description": t.description,
                            "parameters": t.parameters
                        }
                    }))
                    .collect::<Vec<_>>()
            );
        }
        if let Some(t) = temperature {
            body["temperature"] = json!(t);
        }
        let url = format!(
            "{}/chat/completions",
            self.cfg.base_url.trim_end_matches('/')
        );
        let v = self
            .send(self.client.post(url).bearer_auth(&self.api_key).json(&body))
            .await?;
        let content = v
            .pointer("/choices/0/message/content")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned();
        let usage = &v["usage"];
        let tool_calls = v
            .pointer("/choices/0/message/tool_calls")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .map(|c| ToolCall {
                id: c["id"].as_str().unwrap_or_default().to_owned(),
                name: c
                    .pointer("/function/name")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_owned(),
                arguments: c
                    .pointer("/function/arguments")
                    .and_then(Value::as_str)
                    .unwrap_or("{}")
                    .to_owned(),
            })
            .collect();
        Ok(ProviderReply {
            content,
            input_tokens: usage["prompt_tokens"].as_u64().unwrap_or(0),
            output_tokens: usage["completion_tokens"].as_u64().unwrap_or(0),
            tool_calls,
        })
    }

    async fn anthropic(
        &self,
        messages: &[Message],
        max: u32,
        temperature: Option<f32>,
        tools: &[ToolSpec],
    ) -> Result<ProviderReply, AflyxError> {
        let system = messages
            .iter()
            .filter(|m| matches!(m.role, Role::System))
            .map(|m| m.content.as_str())
            .collect::<Vec<_>>()
            .join("\n\n");
        let mut msgs: Vec<Value> = Vec::new();
        for m in messages.iter().filter(|m| !matches!(m.role, Role::System)) {
            match m.role {
                Role::Tool => {
                    let block = json!({
                        "type": "tool_result",
                        "tool_use_id": m.tool_call_id.clone().unwrap_or_default(),
                        "content": m.content
                    });
                    let merge = msgs.last_mut().is_some_and(|last| {
                        last["role"] == "user"
                            && last["content"].is_array()
                            && last["content"][0]["type"] == "tool_result"
                    });
                    if merge {
                        msgs.last_mut().unwrap()["content"]
                            .as_array_mut()
                            .unwrap()
                            .push(block);
                    } else {
                        msgs.push(json!({"role": "user", "content": [block]}));
                    }
                }
                Role::Assistant => {
                    let mut blocks = Vec::new();
                    if !m.content.is_empty() {
                        blocks.push(json!({"type": "text", "text": m.content}));
                    }
                    for c in &m.tool_calls {
                        let input: Value =
                            serde_json::from_str(&c.arguments).unwrap_or_else(|_| json!({}));
                        blocks.push(json!({
                            "type": "tool_use",
                            "id": c.id,
                            "name": c.name,
                            "input": input
                        }));
                    }
                    msgs.push(json!({"role": "assistant", "content": blocks}));
                }
                _ => msgs.push(json!({
                    "role": "user",
                    "content": [{"type": "text", "text": m.content}]
                })),
            }
        }
        let mut body = json!({"model": self.cfg.model, "max_tokens": max, "messages": msgs});
        if !tools.is_empty() {
            body["tools"] = json!(
                tools
                    .iter()
                    .map(|t| json!({
                        "name": t.name,
                        "description": t.description,
                        "input_schema": t.parameters
                    }))
                    .collect::<Vec<_>>()
            );
        }
        if !system.is_empty() {
            body["system"] = json!(system);
        }
        if let Some(t) = temperature {
            body["temperature"] = json!(t);
        }
        let url = format!("{}/messages", self.cfg.base_url.trim_end_matches('/'));
        let req = self
            .client
            .post(url)
            .header("x-api-key", &self.api_key)
            .header("anthropic-version", "2023-06-01")
            .header(header::CONTENT_TYPE, "application/json")
            .json(&body);
        let v = self.send(req).await?;
        let content = v["content"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|x| x["text"].as_str())
            .collect::<Vec<_>>()
            .join("");
        let tool_calls = v["content"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|b| b["type"] == "tool_use")
            .map(|b| ToolCall {
                id: b["id"].as_str().unwrap_or_default().to_owned(),
                name: b["name"].as_str().unwrap_or_default().to_owned(),
                arguments: b["input"].to_string(),
            })
            .collect();
        Ok(ProviderReply {
            content,
            input_tokens: v
                .pointer("/usage/input_tokens")
                .and_then(Value::as_u64)
                .unwrap_or(0),
            output_tokens: v
                .pointer("/usage/output_tokens")
                .and_then(Value::as_u64)
                .unwrap_or(0),
            tool_calls,
        })
    }

    async fn gemini(
        &self,
        messages: &[Message],
        max: u32,
        temperature: Option<f32>,
        tools: &[ToolSpec],
    ) -> Result<ProviderReply, AflyxError> {
        let system = messages
            .iter()
            .filter(|m| matches!(m.role, Role::System))
            .map(|m| m.content.as_str())
            .collect::<Vec<_>>()
            .join("\n\n");
        let contents: Vec<Value> = messages
            .iter()
            .filter(|m| !matches!(m.role, Role::System))
            .map(|m| match m.role {
                Role::Assistant => {
                    let mut parts = Vec::new();
                    if !m.content.is_empty() {
                        parts.push(json!({"text": m.content}));
                    }
                    for c in &m.tool_calls {
                        let args: Value =
                            serde_json::from_str(&c.arguments).unwrap_or_else(|_| json!({}));
                        parts.push(json!({"functionCall": {"name": c.name, "args": args}}));
                    }
                    json!({"role": "model", "parts": parts})
                }
                Role::Tool => json!({
                    "role": "user",
                    "parts": [{"functionResponse": {
                        "name": m.name.clone().unwrap_or_else(|| "tool".into()),
                        "response": {"result": m.content}
                    }}]
                }),
                _ => json!({"role": "user", "parts": [{"text": m.content}]}),
            })
            .collect();
        let mut body = json!({"contents": contents, "generationConfig": {"maxOutputTokens": max}});
        if !tools.is_empty() {
            body["tools"] = json!([{
                "functionDeclarations": tools
                    .iter()
                    .map(|t| json!({
                        "name": t.name,
                        "description": t.description,
                        "parameters": t.parameters
                    }))
                    .collect::<Vec<_>>()
            }]);
        }
        if !system.is_empty() {
            body["systemInstruction"] = json!({"parts": [{"text": system}]});
        }
        if let Some(t) = temperature {
            body["generationConfig"]["temperature"] = json!(t);
        }
        let url = format!(
            "{}/models/{}:generateContent",
            self.cfg.base_url.trim_end_matches('/'),
            self.cfg.model
        );
        let v = self
            .send(
                self.client
                    .post(url)
                    .header("x-goog-api-key", &self.api_key)
                    .json(&body),
            )
            .await?;
        let content = v
            .pointer("/candidates/0/content/parts")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|x| x["text"].as_str())
            .collect::<Vec<_>>()
            .join("");
        let tool_calls = v
            .pointer("/candidates/0/content/parts")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|part| part.get("functionCall"))
            .enumerate()
            .map(|(index, call)| ToolCall {
                id: format!("gemini-call-{index}"),
                name: call["name"].as_str().unwrap_or_default().to_owned(),
                arguments: call["args"].to_string(),
            })
            .collect();
        Ok(ProviderReply {
            content,
            input_tokens: v
                .pointer("/usageMetadata/promptTokenCount")
                .and_then(Value::as_u64)
                .unwrap_or(0),
            output_tokens: v
                .pointer("/usageMetadata/candidatesTokenCount")
                .and_then(Value::as_u64)
                .unwrap_or(0),
            tool_calls,
        })
    }
}

/// Maximum size accepted for a provider response body (2 MiB).
const MAX_RESPONSE_BYTES: usize = 2 * 1024 * 1024;

/// Streams the body, failing as soon as it exceeds [`MAX_RESPONSE_BYTES`].
async fn read_body_capped(mut response: reqwest::Response) -> Result<Vec<u8>, String> {
    if response
        .content_length()
        .is_some_and(|len| len > MAX_RESPONSE_BYTES as u64)
    {
        return Err(format!("response exceeds {MAX_RESPONSE_BYTES} bytes"));
    }
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|e| e.to_string())? {
        if body.len() + chunk.len() > MAX_RESPONSE_BYTES {
            return Err(format!("response exceeds {MAX_RESPONSE_BYTES} bytes"));
        }
        body.extend_from_slice(&chunk);
    }
    Ok(body)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    fn provider(base_url: &str) -> ProviderConfig {
        ProviderConfig {
            name: "mock".into(),
            kind: "openai_compatible".into(),
            base_url: base_url.into(),
            api_key_env: "MOCK_KEY".into(),
            model: "mock-model".into(),
            pricing_mode: "free".into(),
            pricing_source: String::new(),
            priority: 0,
            enabled: true,
            input_usd_per_million: 0.0,
            output_usd_per_million: 0.0,
        }
    }

    /// Serves exactly one raw HTTP response and returns the base URL.
    async fn serve_once(response: Vec<u8>) -> String {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut buf = [0u8; 8192];
            let _ = socket.read(&mut buf).await;
            socket.write_all(&response).await.unwrap();
            let _ = socket.shutdown().await;
        });
        format!("http://{addr}")
    }

    async fn complete(base: &str) -> AflyxError {
        let client = ProviderClient::new(provider(base), "test-key".into()).unwrap();
        client.complete(&[], 16, None).await.unwrap_err()
    }

    #[tokio::test]
    async fn non_json_429_is_retryable() {
        let base = serve_once(
            b"HTTP/1.1 429 Too Many Requests\r\ncontent-type: text/html\r\ncontent-length: 4\r\nconnection: close\r\n\r\nbusy"
                .to_vec(),
        )
        .await;
        let err = complete(&base).await;
        assert!(
            matches!(
                err,
                AflyxError::Provider {
                    retryable: true,
                    ..
                }
            ),
            "{err}"
        );
    }

    #[tokio::test]
    async fn oversized_response_is_rejected_with_real_status() {
        let head = format!(
            "HTTP/1.1 200 OK\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
            MAX_RESPONSE_BYTES + 1
        );
        let base = serve_once(head.into_bytes()).await;
        let err = complete(&base).await;
        let text = err.to_string();
        assert!(text.contains("HTTP 200"), "{text}");
        assert!(text.contains("exceeds"), "{text}");
    }

    #[tokio::test]
    async fn redirects_are_not_followed() {
        let base = serve_once(
            b"HTTP/1.1 302 Found\r\nlocation: http://127.0.0.1:1/steal\r\ncontent-length: 0\r\nconnection: close\r\n\r\n"
                .to_vec(),
        )
        .await;
        let err = complete(&base).await;
        assert!(err.to_string().contains("HTTP 302"), "{err}");
    }

    #[test]
    fn clasifica_thinking_y_delta() {
        let thinking = r#"data: {"choices":[{"delta":{"reasoning_content":"pienso"}}]}"#;
        assert_eq!(
            ProviderClient::parse_sse_event(thinking),
            Some(("thinking", "pienso".into()))
        );
        let delta = r#"data: {"choices":[{"delta":{"content":"hola"}}]}"#;
        assert_eq!(
            ProviderClient::parse_sse_event(delta),
            Some(("delta", "hola".into()))
        );
    }

    #[test]
    fn parsea_fragmentos_sse_reales() {
        let delta = r#"data: {"choices":[{"delta":{"content":"hola"}}]}"#;
        assert_eq!(
            ProviderClient::parse_sse_delta(delta).as_deref(),
            Some("hola")
        );
        let done = r#"data: [DONE]"#;
        assert_eq!(ProviderClient::parse_sse_delta(done), None);
        let anthropic = r#"data: {"type":"content_block_delta","delta":{"text":"mundo"}}"#;
        assert_eq!(
            ProviderClient::parse_sse_delta(anthropic).as_deref(),
            Some("mundo")
        );
    }
}
