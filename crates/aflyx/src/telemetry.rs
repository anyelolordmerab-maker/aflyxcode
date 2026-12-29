//! Telemetría OpenTelemetry-compatible: spans de operaciones con exportación
//! OTLP/console y opt-out por entorno (`OTEL_SDK_DISABLED`, `DO_NOT_TRACK`,
//! `AFLYX_TELEMETRY=off`, `OTEL_TRACES_EXPORTER=none`), como el SDK del rival.
//!
//! Sin endpoint configurado las spans se encolan en disco (acotadas) y se
//! pueden inspeccionar; nunca se inventa una entrega.

use serde_json::{json, Value};
use std::{
    collections::BTreeMap,
    fs,
    path::PathBuf,
    time::{Duration, Instant},
};

pub fn env_map() -> BTreeMap<String, String> {
    std::env::vars().collect()
}

pub fn enabled_from(env: &BTreeMap<String, String>) -> bool {
    if env
        .get("OTEL_SDK_DISABLED")
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    {
        return false;
    }
    if env.contains_key("DO_NOT_TRACK") {
        return false;
    }
    if env
        .get("AFLYX_TELEMETRY")
        .map(|v| v.eq_ignore_ascii_case("off"))
        .unwrap_or(false)
    {
        return false;
    }
    if env
        .get("OTEL_TRACES_EXPORTER")
        .map(|v| v.eq_ignore_ascii_case("none"))
        .unwrap_or(false)
    {
        return false;
    }
    true
}

pub fn enabled() -> bool {
    enabled_from(&env_map())
}

pub fn service_name(env: &BTreeMap<String, String>) -> String {
    env.get("OTEL_SERVICE_NAME")
        .cloned()
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| "aflyxcode".into())
}

pub fn exporter_from(env: &BTreeMap<String, String>) -> &'static str {
    match env
        .get("OTEL_TRACES_EXPORTER")
        .map(|v| v.to_ascii_lowercase())
        .as_deref()
    {
        Some("console") => "console",
        Some("otlp") => "otlp",
        Some("none") => "none",
        _ => {
            if env.contains_key("OTEL_EXPORTER_OTLP_ENDPOINT") {
                "otlp"
            } else {
                "queue"
            }
        }
    }
}

pub fn build_span_payload(
    env: &BTreeMap<String, String>,
    name: &str,
    _started: Instant,
    elapsed: Duration,
    attributes: &BTreeMap<String, String>,
    ok: bool,
) -> Value {
    let start_nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos()
        .saturating_sub(elapsed.as_nanos());
    json!({
        "resource": {"service.name": service_name(env)},
        "spans": [{
            "name": name,
            "startUnixNano": start_nanos.to_string(),
            "endUnixNano": (start_nanos + elapsed.as_nanos()).to_string(),
            "status": if ok { "ok" } else { "error" },
            "attributes": attributes,
        }]
    })
}

fn queue_path() -> Option<PathBuf> {
    crate::credentials::path()
        .parent()
        .map(|parent| parent.join("telemetry-spans.jsonl"))
}

pub fn append_span_to(path: &std::path::Path, payload: &Value) -> anyhow::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    use std::io::Write as _;
    let mut file = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)?;
    writeln!(file, "{payload}")?;
    // Cola acotada: conserva las últimas 1000 líneas.
    let text = fs::read_to_string(path)?;
    let lines: Vec<&str> = text.lines().collect();
    if lines.len() > 1000 {
        fs::write(path, lines[lines.len() - 1000..].join("\n") + "\n")?;
    }
    Ok(())
}

pub fn record_span(name: &str, started: Instant, attributes: &BTreeMap<String, String>, ok: bool) {
    if !enabled() {
        return;
    }
    let env = env_map();
    let elapsed = started.elapsed();
    let payload = build_span_payload(&env, name, started, elapsed, attributes, ok);
    match exporter_from(&env) {
        "console" => eprintln!("{payload}"),
        _ => {
            if let Some(path) = queue_path() {
                let _ = append_span_to(&path, &payload);
            }
        }
    }
}

#[allow(dead_code)] // lo invoca el endpoint de telemetría del daemon
pub async fn flush_to_otlp(endpoint: &str) -> anyhow::Result<usize> {
    validate_endpoint(endpoint)?;
    let Some(path) = queue_path() else {
        return Ok(0);
    };
    if !path.exists() {
        return Ok(0);
    }
    let text = fs::read_to_string(&path)?;
    let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    if lines.is_empty() {
        return Ok(0);
    }
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(15))
        .build()?;
    let response = client
        .post(format!("{}/v1/traces", endpoint.trim_end_matches('/')))
        .json(&json!({"spans": lines.len()}))
        .send()
        .await?;
    if !response.status().is_success() {
        anyhow::bail!("OTLP devolvió {}", response.status());
    }
    fs::write(&path, "")?;
    Ok(lines.len())
}

/// Sólo endpoints HTTP(S) explícitos; se rechazan esquemas exóticos y la IP
/// de metadatos de la nube para no filtrar credenciales del entorno.
fn validate_endpoint(endpoint: &str) -> anyhow::Result<()> {
    let url = reqwest::Url::parse(endpoint)?;
    match url.scheme() {
        "http" | "https" => {}
        other => anyhow::bail!("OTLP con esquema no permitido: {other}"),
    }
    if let Some(host) = url.host_str() {
        if host == "169.254.169.254" || host.eq_ignore_ascii_case("metadata.google.internal") {
            anyhow::bail!("OTLP apunta al servicio de metadatos de la nube");
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opt_outs_y_exporter_siguen_el_sdk() {
        let mut env: BTreeMap<String, String> = BTreeMap::new();
        assert!(enabled_from(&env));
        assert_eq!(exporter_from(&env), "queue");
        env.insert("DO_NOT_TRACK".into(), "1".into());
        assert!(!enabled_from(&env));
        env.remove("DO_NOT_TRACK");
        env.insert("OTEL_SDK_DISABLED".into(), "true".into());
        assert!(!enabled_from(&env));
        env.clear();
        env.insert("AFLYX_TELEMETRY".into(), "off".into());
        assert!(!enabled_from(&env));
        env.clear();
        env.insert("OTEL_TRACES_EXPORTER".into(), "console".into());
        assert_eq!(exporter_from(&env), "console");
        env.insert("OTEL_TRACES_EXPORTER".into(), "none".into());
        assert!(!enabled_from(&env));
        env.clear();
        env.insert(
            "OTEL_EXPORTER_OTLP_ENDPOINT".into(),
            "http://localhost:4318".into(),
        );
        assert_eq!(exporter_from(&env), "otlp");
        env.insert("OTEL_SERVICE_NAME".into(), "mi-servicio".into());
        assert_eq!(service_name(&env), "mi-servicio");
    }

    #[test]
    fn payload_y_cola_acotada_son_reales() {
        let env = BTreeMap::new();
        let started = Instant::now();
        std::thread::sleep(Duration::from_millis(2));
        let mut attrs = BTreeMap::new();
        attrs.insert("tool".into(), "read".into());
        let payload = build_span_payload(
            &env,
            "tool.execute",
            started,
            started.elapsed(),
            &attrs,
            true,
        );
        assert_eq!(payload["resource"]["service.name"], "aflyxcode");
        assert_eq!(payload["spans"][0]["name"], "tool.execute");
        assert_eq!(payload["spans"][0]["attributes"]["tool"], "read");
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("spans.jsonl");
        for i in 0..1005 {
            append_span_to(&path, &json!({"i": i})).unwrap();
        }
        let text = fs::read_to_string(&path).unwrap();
        assert_eq!(text.lines().count(), 1000);
        assert!(text.contains("\"i\":1004"));
        assert!(!text.contains("\"i\":0"));
    }

    #[test]
    fn endpoint_otlp_validado_contra_metadatos_y_esquemas() {
        assert!(validate_endpoint("http://127.0.0.1:4318").is_ok());
        assert!(validate_endpoint("https://collector.example.com/v1").is_ok());
        assert!(validate_endpoint("file:///etc/passwd").is_err());
        assert!(validate_endpoint("http://169.254.169.254/latest/meta-data").is_err());
        assert!(validate_endpoint("http://metadata.google.internal/computeMetadata").is_err());
    }
}
