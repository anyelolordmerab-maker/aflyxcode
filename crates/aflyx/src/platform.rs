//! Servicios de plataforma: canales, webhooks, backends y updater.
//! Todo con error explícito: nunca se finge entrega ni actualización.

use hmac::{Hmac, Mac};
use serde_json::{json, Value};
use sha2::Sha256;

pub fn verify_webhook(secret: &str, body: &[u8], signature: &str) -> anyhow::Result<()> {
    if signature.is_empty() {
        anyhow::bail!("falta la firma del webhook");
    }
    let stripped = signature
        .strip_prefix("sha256=")
        .or_else(|| signature.strip_prefix("v1="))
        .unwrap_or(signature);
    let bytes = hex::decode(stripped).map_err(|_| anyhow::anyhow!("firma no hexadecimal"))?;
    let mut mac = Hmac::<Sha256>::new_from_slice(secret.as_bytes())
        .map_err(|_| anyhow::anyhow!("secreto inválido"))?;
    mac.update(body);
    mac.verify_slice(&bytes)
        .map_err(|_| anyhow::anyhow!("firma de webhook inválida"))
}

pub async fn send_channel(
    base: &str,
    channel: &str,
    text: &str,
    token: &str,
) -> anyhow::Result<Value> {
    if text.trim().is_empty() {
        anyhow::bail!("mensaje vacío");
    }
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(15))
        .build()?;
    let (url, body) = match channel {
        "telegram" => (
            format!("{}/bot{token}/sendMessage", base.trim_end_matches('/')),
            json!({"chat_id":"@aflyx","text":text}),
        ),
        "slack" => (
            format!("{}/chat.postMessage", base.trim_end_matches('/')),
            json!({"channel":"#aflyx","text":text}),
        ),
        "discord" => (
            format!("{}/webhook/{token}", base.trim_end_matches('/')),
            json!({"content":text}),
        ),
        "github" => (
            format!("{}/repos/aflyx/code/issues", base.trim_end_matches('/')),
            json!({"title":"AflyxCode","body":text}),
        ),
        other => anyhow::bail!("canal desconocido: {other}"),
    };
    let response = client
        .post(url)
        .bearer_auth(token)
        .json(&body)
        .send()
        .await?;
    let status = response.status();
    let text = response.text().await?;
    if !status.is_success() {
        anyhow::bail!("canal devolvió {status}: {}", &text[..text.len().min(200)]);
    }
    serde_json::from_str(&text).map_err(|error| anyhow::anyhow!("respuesta no JSON: {error}"))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BackendCommand {
    pub program: &'static str,
    pub args: Vec<String>,
}

pub fn backend(kind: &str, workspace: &str, command: &str) -> anyhow::Result<BackendCommand> {
    match kind {
        "local" => Ok(BackendCommand {
            program: "sh",
            args: vec!["-c".into(), command.into()],
        }),
        "ssh" => {
            let host = std::env::var("AFLYX_SSH_HOST")
                .map_err(|_| anyhow::anyhow!("AFLYX_SSH_HOST no configurado"))?;
            Ok(BackendCommand {
                program: "ssh",
                args: vec![host, format!("cd {workspace} && {command}")],
            })
        }
        "docker" => Ok(BackendCommand {
            program: "docker",
            args: vec![
                "run".into(),
                "--rm".into(),
                "-v".into(),
                format!("{workspace}:/workspace"),
                "-w".into(),
                "/workspace".into(),
                "sh".into(),
                "-c".into(),
                command.into(),
            ],
        }),
        "remote" => Err(anyhow::anyhow!(
            "backend remote requiereURL HTTP configurada (AFLYX_REMOTE_URL)"
        )),
        other => anyhow::bail!("backend desconocido: {other}"),
    }
}

pub fn update_url(base: &str, channel: &str) -> anyhow::Result<String> {
    if !["stable", "nightly"].contains(&channel) {
        anyhow::bail!("canal desconocido: {channel}");
    }
    if !(base.starts_with("http://") || base.starts_with("https://")) {
        anyhow::bail!("base de actualización debe ser http(s)");
    }
    Ok(format!(
        "{}/releases/latest?channel={channel}",
        base.trim_end_matches('/')
    ))
}

pub async fn check_update(base: &str, channel: &str, current: &str) -> anyhow::Result<Value> {
    let url = update_url(base, channel)?;
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(15))
        .build()?;
    let response = client.get(url).send().await?;
    let status = response.status();
    let text = response.text().await?;
    if !status.is_success() {
        anyhow::bail!("servidor de actualizaciones devolvió {status}");
    }
    let value: Value = serde_json::from_str(&text)?;
    let version = value
        .get("tag_name")
        .and_then(Value::as_str)
        .unwrap_or("desconocida")
        .to_string();
    Ok(json!({
        "current": current,
        "latest": version,
        "updateAvailable": version != current,
        "channel": channel
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hmac_se_verifica_y_rechaza_firmas_erroneas() {
        let body = br#"{"event":"test"}"#;
        let mut mac = Hmac::<Sha256>::new_from_slice(b"secret").unwrap();
        mac.update(body);
        let sig = format!("sha256={}", hex::encode(mac.finalize().into_bytes()));
        assert!(verify_webhook("secret", body, &sig).is_ok());
        assert!(verify_webhook("otro", body, &sig).is_err());
        assert!(verify_webhook("secret", b"otro", &sig).is_err());
        assert!(verify_webhook("secret", body, "").is_err());
        assert!(verify_webhook("secret", body, "xyz").is_err());
    }

    #[tokio::test]
    async fn canales_y_updater_con_servidor_real() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let app = axum::Router::new()
            .route(
                "/bot{token}/sendMessage",
                axum::routing::post(|| async { axum::Json(json!({"ok":true})) }),
            )
            .route(
                "/releases/latest",
                axum::routing::get(|| async { axum::Json(json!({"tag_name":"v9.9.9"})) }),
            );
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        let base = format!("http://{addr}");
        let sent = send_channel(&base, "telegram", "hola", "tok")
            .await
            .unwrap();
        assert_eq!(sent["ok"], true);
        assert!(send_channel(&base, "telegram", "", "tok").await.is_err());
        let update = check_update(&base, "stable", "v1.0.0").await.unwrap();
        assert_eq!(update["latest"], "v9.9.9");
        assert_eq!(update["updateAvailable"], true);
        assert!(update_url(&base, "beta").is_err());
    }

    #[test]
    fn backends_son_comandos_reales_y_fail_closed() {
        let local = backend("local", ".", "echo hola").unwrap();
        assert_eq!(local.program, "sh");
        let docker = backend("docker", "/tmp", "echo hola").unwrap();
        assert_eq!(docker.program, "docker");
        assert!(docker.args.contains(&"-v".to_string()));
        assert!(backend("remote", ".", "x").is_err());
        assert!(backend("otro", ".", "x").is_err());
    }
}
