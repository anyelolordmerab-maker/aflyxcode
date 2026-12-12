//! Trajectory view real sobre `/v1/events` (patrón DSH/OpenCode).

use anyhow::{bail, Context, Result};
use serde_json::Value;

#[derive(Debug, Clone)]
pub struct TrajectoryEvent {
    pub cursor: i64,
    pub timestamp: i64,
    pub kind: String,
    pub payload: String,
}

/// Parsea la respuesta real del endpoint, sin inventar eventos.
pub fn parse_events(value: &Value) -> Result<Vec<TrajectoryEvent>> {
    let Some(items) = value.get("events").and_then(Value::as_array) else {
        bail!("respuesta sin events");
    };
    let mut out = Vec::new();
    for item in items {
        let cursor = item
            .get("cursor")
            .or_else(|| item.get("id"))
            .and_then(Value::as_i64)
            .unwrap_or(0);
        let timestamp = item.get("ts").and_then(Value::as_i64).unwrap_or(0);
        let kind = item
            .get("kind")
            .and_then(Value::as_str)
            .unwrap_or("unknown")
            .to_string();
        let payload = item
            .get("payload")
            .map(|value| value.to_string())
            .unwrap_or_else(|| "{}".to_string());
        out.push(TrajectoryEvent {
            cursor,
            timestamp,
            kind,
            payload,
        });
    }
    Ok(out)
}

/// Consulta el journal real del daemon.
pub fn fetch(after: i64, limit: u32) -> Result<(Vec<TrajectoryEvent>, i64)> {
    let token = std::env::var("AFLYX_API_TOKEN").map_err(|_| {
        anyhow::anyhow!("AFLYX_API_TOKEN no definido; inicia aflyxd y exporta el token")
    })?;
    let server =
        std::env::var("AFLYX_SERVER").unwrap_or_else(|_| "http://127.0.0.1:8787".to_string());
    let client = reqwest::blocking::Client::builder()
        .connect_timeout(std::time::Duration::from_secs(3))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .context("cliente HTTP")?;
    let response = client
        .get(format!(
            "{}/v1/events?after={}&limit={}",
            server.trim_end_matches('/'),
            after,
            limit
        ))
        .bearer_auth(token)
        .send()
        .context("conectando con aflyxd")?;
    let status = response.status();
    let value: Value = response.json().context("JSON de eventos inválido")?;
    if !status.is_success() {
        bail!("aflyxd devolvió HTTP {status}: {value}");
    }
    let next = value
        .get("next_cursor")
        .and_then(Value::as_i64)
        .unwrap_or(after);
    Ok((parse_events(&value)?, next))
}

/// Formato estable para el panel de trayectoria.
pub fn render(events: &[TrajectoryEvent]) -> Vec<String> {
    events
        .iter()
        .map(|event| {
            format!(
                "#{} · {} · {} · {}",
                event.cursor, event.timestamp, event.kind, event.payload
            )
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parsea_eventos_reales() {
        let value = json!({
            "events": [
                {"cursor":1,"ts":1700000000,"kind":"session.updated","payload":{"id":"s1"}},
                {"cursor":2,"ts":1700000001,"kind":"message.updated","payload":"ok"}
            ],
            "next_cursor":2
        });
        let events = parse_events(&value).expect("parse");
        assert_eq!(events.len(), 2);
        assert_eq!(events[0].kind, "session.updated");
        let lines = render(&events);
        assert!(lines[0].contains("#1"));
        assert!(lines[1].contains("message.updated"));
    }

    #[test]
    fn sin_respuesta_valida_falla() {
        assert!(parse_events(&json!({"error":"unauthorized"})).is_err());
    }

    #[test]
    fn sin_token_falla_con_mensaje_accionable() {
        std::env::remove_var("AFLYX_API_TOKEN");
        let error = fetch(0, 10).expect_err("debe fallar");
        assert!(error.to_string().contains("AFLYX_API_TOKEN"));
    }
}
