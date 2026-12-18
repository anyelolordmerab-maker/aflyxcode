//! Cliente de embeddings compatible OpenAI (`POST {url}/embeddings`) con
//! configuración por entorno y fallback determinista explícito en el llamador.
//!
//! Variables: `AFLYX_EMBEDDING_URL` (base, p. ej. `http://127.0.0.1:8080/v1`),
//! `AFLYX_EMBEDDING_MODEL` (por defecto `text-embedding-3-small`) y opcional
//! `AFLYX_EMBEDDING_API_KEY` (nunca se registra).

use std::time::Duration;

use serde_json::{Value, json};

pub const ENV_URL: &str = "AFLYX_EMBEDDING_URL";
pub const ENV_MODEL: &str = "AFLYX_EMBEDDING_MODEL";
pub const ENV_KEY: &str = "AFLYX_EMBEDDING_API_KEY";
pub const DEFAULT_MODEL: &str = "text-embedding-3-small";

/// Configuración efectiva del proveedor; `None` significa usar solo el fallback local.
pub fn provider_config() -> Option<(String, String, Option<String>)> {
    let base = std::env::var(ENV_URL).ok()?;
    let base = base.trim().trim_end_matches('/').to_string();
    if base.is_empty()
        || base.len() > 2048
        || !(base.starts_with("http://") || base.starts_with("https://"))
        || base.chars().any(|c| c.is_control() || c.is_whitespace())
    {
        return None;
    }
    let model = std::env::var(ENV_MODEL)
        .ok()
        .map(|m| m.trim().to_string())
        .filter(|m| {
            !m.is_empty()
                && m.len() <= 128
                && m.bytes().all(|b| {
                    b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-' | b':' | b'/')
                })
        })
        .unwrap_or_else(|| DEFAULT_MODEL.to_string());
    let key = std::env::var(ENV_KEY)
        .ok()
        .filter(|k| !k.is_empty() && k.len() <= 4096 && !k.contains('\0'));
    Some((base, model, key))
}

/// Solicita un embedding al proveedor configurado. Devuelve `Ok(None)` si no hay
/// configuración; cualquier error del proveedor es explícito para que el llamador
/// decida el fallback determinista (nunca se usa el vector vacío como resultado).
pub async fn embed(text: &str) -> Result<Option<(String, Vec<f32>)>, String> {
    let Some((base, model, key)) = provider_config() else {
        return Ok(None);
    };
    if text.trim().is_empty() || text.len() > 64 * 1024 {
        return Err("embedding input must be 1..=65536 bytes".into());
    }
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(15))
        .build()
        .map_err(|e| format!("embedding client: {e}"))?;
    let mut request = client
        .post(format!("{base}/embeddings"))
        .json(&json!({ "model": model, "input": text }));
    if let Some(key) = key {
        request = request.bearer_auth(key);
    }
    let response = request
        .send()
        .await
        .map_err(|e| format!("embedding request failed: {}", e.without_url()))?;
    let status = response.status();
    if !status.is_success() {
        return Err(format!(
            "embedding provider returned HTTP {}",
            status.as_u16()
        ));
    }
    let body: Value = response
        .json()
        .await
        .map_err(|_| "embedding provider returned invalid JSON".to_string())?;
    let values = body
        .get("data")
        .and_then(Value::as_array)
        .and_then(|items| items.first())
        .and_then(|item| item.get("embedding"))
        .and_then(Value::as_array)
        .ok_or_else(|| "embedding provider response has no data[0].embedding".to_string())?;
    if values.is_empty() || values.len() > 4096 {
        return Err("embedding dimension is outside 1..=4096".into());
    }
    let mut vector = Vec::with_capacity(values.len());
    for value in values {
        let number = value
            .as_f64()
            .filter(|n| n.is_finite())
            .ok_or_else(|| "embedding contains non-finite values".to_string())?;
        vector.push(number as f32);
    }
    aflyx_orchestration::vector::validate_vector(&vector).map_err(|e| format!("embedding: {e}"))?;
    Ok(Some((model, vector)))
}
