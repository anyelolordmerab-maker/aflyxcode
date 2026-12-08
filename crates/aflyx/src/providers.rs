use crate::{
    config::ProviderConfig,
    error::AflyxError,
    models::{Message, ProviderReply, Role},
};
use reqwest::{header, Client};
use serde_json::{json, Value};
use std::time::Duration;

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
            .user_agent("AflyxCode/0.4")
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
        let body: Value = response.json().await.map_err(|e| AflyxError::Provider {
            provider: self.cfg.name.clone(),
            message: format!("invalid JSON response: {e}"),
            retryable: status.is_server_error(),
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
