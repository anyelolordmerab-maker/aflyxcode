use crate::{
    config::ProviderConfig,
    error::AflyxError,
    models::{Message, ProviderReply, Role},
};
use futures::StreamExt;
use reqwest::{header, Client};
use serde_json::{json, Value};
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
    pub async fn complete(
        &self,
        messages: &[Message],
        max_output: u32,
        temperature: Option<f32>,
    ) -> Result<ProviderReply, AflyxError> {
        match self.cfg.kind.as_str() {
            "openai_compatible" => {
                self.openai_compatible(messages, max_output, temperature)
                    .await
            }
            "anthropic" => self.anthropic(messages, max_output, temperature).await,
            "gemini" => self.gemini(messages, max_output, temperature).await,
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
                    "role": match m.role { Role::System => "system", Role::User => "user", Role::Assistant => "assistant" },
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
            let provider = Self::parse_sse_delta;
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

    async fn openai_compatible(
        &self,
        messages: &[Message],
        max: u32,
        temperature: Option<f32>,
    ) -> Result<ProviderReply, AflyxError> {
        let msgs: Vec<Value> = messages.iter().map(|m| json!({"role": match m.role { Role::System => "system", Role::User => "user", Role::Assistant => "assistant" }, "content": m.content})).collect();
        let mut body = json!({"model": self.cfg.model, "messages": msgs, "max_tokens": max});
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
        Ok(ProviderReply {
            content,
            input_tokens: usage["prompt_tokens"].as_u64().unwrap_or(0),
            output_tokens: usage["completion_tokens"].as_u64().unwrap_or(0),
        })
    }
    async fn anthropic(
        &self,
        messages: &[Message],
        max: u32,
        temperature: Option<f32>,
    ) -> Result<ProviderReply, AflyxError> {
        let system = messages
            .iter()
            .filter(|m| matches!(m.role, Role::System))
            .map(|m| m.content.as_str())
            .collect::<Vec<_>>()
            .join("\n\n");
        let msgs: Vec<Value> = messages.iter().filter(|m| !matches!(m.role, Role::System)).map(|m| json!({"role": if matches!(m.role, Role::Assistant) {"assistant"} else {"user"}, "content": m.content})).collect();
        let mut body = json!({"model": self.cfg.model, "max_tokens": max, "messages": msgs});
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
        })
    }
    async fn gemini(
        &self,
        messages: &[Message],
        max: u32,
        temperature: Option<f32>,
    ) -> Result<ProviderReply, AflyxError> {
        let system = messages
            .iter()
            .filter(|m| matches!(m.role, Role::System))
            .map(|m| m.content.as_str())
            .collect::<Vec<_>>()
            .join("\n\n");
        let contents: Vec<Value> = messages.iter().filter(|m| !matches!(m.role, Role::System)).map(|m| json!({"role": if matches!(m.role, Role::Assistant) {"model"} else {"user"}, "parts": [{"text": m.content}]})).collect();
        let mut body = json!({"contents": contents, "generationConfig": {"maxOutputTokens": max}});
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
