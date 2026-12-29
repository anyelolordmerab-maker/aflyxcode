//! Licencias firmadas, facturación y marketplace con comisión.
//! Sin secretos embebidos: las claves vienen de variables de entorno.

//! Licencias firmadas con Ed25519 (64 bytes, como `SIGNATURE_BYTES` del rival),
//! facturación y marketplace con comisión. Sin secretos embebidos: la clave
//! pública se configura en `AFLYX_LICENSE_PUBLIC_KEY` y la privada solo se usa
//! para emitir licencias desde `AFLYX_LICENSE_KEY`.

use ed25519_dalek::{SIGNATURE_LENGTH, Signature, Signer, SigningKey, Verifier, VerifyingKey};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct License {
    pub holder: String,
    pub tier: String,
    pub expires_at: i64,
    pub features: Vec<String>,
    /// Firma Ed25519 en hexadecimal (128 caracteres = 64 bytes).
    #[serde(default)]
    pub signature: String,
}

fn parse_hex(hex: &str, bytes: usize, label: &str) -> anyhow::Result<Vec<u8>> {
    let value =
        hex::decode(hex).map_err(|error| anyhow::anyhow!("{label} no es hexadecimal: {error}"))?;
    if value.len() != bytes {
        anyhow::bail!("{label} debe tener {bytes} bytes, tiene {}", value.len());
    }
    Ok(value)
}

impl License {
    fn payload(&self) -> anyhow::Result<Vec<u8>> {
        let mut clone = self.clone();
        clone.signature.clear();
        Ok(serde_json::to_vec(&clone)?)
    }

    pub fn sign(mut self, seed: &[u8]) -> anyhow::Result<Self> {
        let key = SigningKey::from_bytes(
            seed.try_into()
                .map_err(|_| anyhow::anyhow!("semilla Ed25519 debe tener 32 bytes"))?,
        );
        self.signature = hex::encode(key.sign(&self.payload()?).to_bytes());
        Ok(self)
    }

    pub fn verify(&self, public: &VerifyingKey) -> anyhow::Result<bool> {
        let raw = parse_hex(&self.signature, SIGNATURE_LENGTH, "firma")?;
        let signature = Signature::from_bytes(&raw.try_into().unwrap());
        Ok(public.verify(&self.payload()?, &signature).is_ok())
    }

    pub fn is_valid(&self, public: &VerifyingKey, now: i64) -> anyhow::Result<bool> {
        Ok(self.verify(public)? && self.expires_at > now && !self.holder.is_empty())
    }
}

pub fn license_seed() -> anyhow::Result<Vec<u8>> {
    let value = std::env::var("AFLYX_LICENSE_KEY")
        .map_err(|_| anyhow::anyhow!("AFLYX_LICENSE_KEY no configurada"))?;
    parse_hex(&value, 32, "AFLYX_LICENSE_KEY")
}

pub fn license_public() -> anyhow::Result<VerifyingKey> {
    let value = std::env::var("AFLYX_LICENSE_PUBLIC_KEY")
        .map_err(|_| anyhow::anyhow!("AFLYX_LICENSE_PUBLIC_KEY no configurada"))?;
    let bytes = parse_hex(&value, 32, "AFLYX_LICENSE_PUBLIC_KEY")?;
    VerifyingKey::from_bytes(&bytes.try_into().unwrap())
        .map_err(|error| anyhow::anyhow!("clave pública Ed25519 inválida: {error}"))
}

/// QvaPay: crea una factura de pago (POST /v2/create_invoice, x-www-form-urlencoded).
/// Devuelve la URL pública donde el usuario paga y el id de la factura.
pub async fn create_invoice(
    base: &str,
    app_id: &str,
    app_secret: &str,
    amount: f64,
    description: &str,
    callback_url: &str,
    remote_id: &str,
) -> anyhow::Result<Value> {
    if amount <= 0.0 {
        anyhow::bail!("amount debe ser mayor que cero");
    }
    if !callback_url.starts_with("https://") {
        anyhow::bail!("QvaPay exige callback_url HTTPS");
    }
    let form = [
        ("app-id", app_id),
        ("app-secret", app_secret),
        ("amount", &amount.to_string()),
        ("description", description),
        ("callback_url", callback_url),
        ("remote_id", remote_id),
    ];
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(20))
        .build()?;
    let response = client
        .post(format!("{}/v2/create_invoice", base.trim_end_matches('/')))
        .form(&form)
        .send()
        .await?;
    let status = response.status();
    let text = response.text().await?;
    if !status.is_success() {
        anyhow::bail!(
            "QvaPay create_invoice devolvió {status}: {}",
            &text[..text.len().min(200)]
        );
    }
    let value: Value = serde_json::from_str(&text)?;
    let url = value
        .get("url")
        .and_then(Value::as_str)
        .filter(|url| !url.is_empty())
        .ok_or_else(|| anyhow::anyhow!("QvaPay no devolvió URL de pago"))?;
    Ok(json!({
        "id": value.get("id").and_then(Value::as_str).unwrap_or(""),
        "url": url,
        "status": value.get("status").and_then(Value::as_str).unwrap_or("pending"),
        "raw": value
    }))
}

/// QvaPay: cobro directo (POST /v2/charge) con `auth_secret` del usuario,
/// `remote_id`, `order_id`, `idempotency_key` y callback HTTPS.
#[allow(clippy::too_many_arguments)]
pub async fn qvapay_charge(
    base: &str,
    app_id: &str,
    app_secret: &str,
    auth_secret: &str,
    amount: f64,
    currency: &str,
    remote_id: &str,
    order_id: &str,
    description: &str,
    callback_url: &str,
    idempotency_key: &str,
) -> anyhow::Result<Value> {
    if amount <= 0.0 {
        anyhow::bail!("amount debe ser mayor que cero");
    }
    if auth_secret.is_empty() {
        anyhow::bail!("QvaPay exige auth_secret del usuario autorizado");
    }
    if !callback_url.starts_with("https://") {
        anyhow::bail!("QvaPay exige callback_url HTTPS");
    }
    let amount_s = amount.to_string();
    let form = [
        ("app-id", app_id),
        ("app-secret", app_secret),
        ("auth_secret", auth_secret),
        ("amount", amount_s.as_str()),
        ("currency", currency),
        ("remote_id", remote_id),
        ("order_id", order_id),
        ("description", description),
        ("callback_url", callback_url),
    ];
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(20))
        .build()?;
    let response = client
        .post(format!("{}/v2/charge", base.trim_end_matches('/')))
        .header("Idempotency-Key", idempotency_key)
        .form(&form)
        .send()
        .await?;
    let status = response.status();
    let text = response.text().await?;
    if !status.is_success() {
        anyhow::bail!(
            "QvaPay charge devolvió {status}: {}",
            &text[..text.len().min(200)]
        );
    }
    serde_json::from_str(&text).map_err(|error| anyhow::anyhow!("respuesta no JSON: {error}"))
}

/// QvaPay: saldo disponible del merchant (POST /v2/balance).
pub async fn balance(base: &str, app_id: &str, app_secret: &str) -> anyhow::Result<Value> {
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(20))
        .build()?;
    let response = client
        .post(format!("{}/v2/balance", base.trim_end_matches('/')))
        .form(&[("app-id", app_id), ("app-secret", app_secret)])
        .send()
        .await?;
    let status = response.status();
    let text = response.text().await?;
    if !status.is_success() {
        anyhow::bail!("QvaPay balance devolvió {status}");
    }
    serde_json::from_str(&text).map_err(|error| anyhow::anyhow!("respuesta no JSON: {error}"))
}

/// Webhook de QvaPay: `data` en base64 y `token` = HMAC-SHA256 en hexadecimal.
pub fn verify_callback(data_b64: &str, token: &str, secret: &str) -> anyhow::Result<Value> {
    use base64::Engine;
    use hmac::{Hmac, Mac};
    use sha2::Sha256;
    let raw = base64::engine::general_purpose::STANDARD
        .decode(data_b64)
        .map_err(|error| anyhow::anyhow!("data no base64: {error}"))?;
    let mut mac = <Hmac<Sha256> as hmac::digest::KeyInit>::new_from_slice(secret.as_bytes())
        .map_err(|_| anyhow::anyhow!("secreto de webhook inválido"))?;
    mac.update(&raw);
    let expected = hex::encode(mac.finalize().into_bytes());
    if !crate::ext_compat::constant_eq(token, &expected) {
        anyhow::bail!("token de webhook QvaPay inválido");
    }
    serde_json::from_slice(&raw).map_err(|error| anyhow::anyhow!("data no JSON: {error}"))
}

pub async fn create_charge(base: &str, amount_cents: u64, currency: &str) -> anyhow::Result<Value> {
    if amount_cents == 0 {
        anyhow::bail!("importe debe ser mayor que cero");
    }
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(15))
        .build()?;
    let response = client
        .post(format!("{}/charges", base.trim_end_matches('/')))
        .json(&json!({"amount": amount_cents, "currency": currency}))
        .send()
        .await?;
    let status = response.status();
    let text = response.text().await?;
    if !status.is_success() {
        anyhow::bail!(
            "facturación devolvió {status}: {}",
            &text[..text.len().min(200)]
        );
    }
    serde_json::from_str(&text).map_err(|error| anyhow::anyhow!("respuesta no JSON: {error}"))
}

pub async fn charge_status(base: &str, id: &str) -> anyhow::Result<Value> {
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(15))
        .build()?;
    let response = client
        .get(format!("{}/charges/{id}", base.trim_end_matches('/')))
        .send()
        .await?;
    let status = response.status();
    let text = response.text().await?;
    if !status.is_success() {
        anyhow::bail!("consulta de cargo devolvió {status}");
    }
    serde_json::from_str(&text).map_err(|error| anyhow::anyhow!("respuesta no JSON: {error}"))
}

pub fn commission(gross_cents: u64, rate_bps: u16) -> anyhow::Result<Value> {
    if rate_bps > 10_000 {
        anyhow::bail!("comisión inválida");
    }
    let commission = (gross_cents as u128 * rate_bps as u128 / 10_000) as u64;
    Ok(json!({
        "gross_cents": gross_cents,
        "rate_bps": rate_bps,
        "commission_cents": commission,
        "seller_cents": gross_cents - commission
    }))
}

pub fn trust_tier(downloads: u64, signed: bool) -> &'static str {
    if signed && downloads >= 1000 {
        "verified"
    } else if signed {
        "signed"
    } else if downloads >= 100 {
        "community"
    } else {
        "new"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn licencia_ed25519_se_firma_verifica_y_rechaza_manipulacion() {
        use ed25519_dalek::SigningKey;
        let mut rng = rand::rngs::OsRng;
        let signing = SigningKey::generate(&mut rng);
        let seed = signing.to_bytes();
        let public = signing.verifying_key();
        let license = License {
            holder: "demo".into(),
            tier: "pro".into(),
            expires_at: 9_999_999_999,
            features: vec!["skills".into()],
            signature: String::new(),
        };
        let signed = license.clone().sign(&seed).unwrap();
        assert_eq!(signed.signature.len(), 128, "firma Ed25519 de 64 bytes");
        assert!(signed.verify(&public).unwrap());
        assert!(signed.is_valid(&public, 1_000_000).unwrap());
        let other = SigningKey::generate(&mut rng).verifying_key();
        assert!(!signed.verify(&other).unwrap());
        let mut changed = signed.clone();
        changed.tier = "enterprise".into();
        assert!(!changed.verify(&public).unwrap());
        let mut expired = signed.clone();
        expired.expires_at = 1;
        assert!(!expired.is_valid(&public, 1_000_000).unwrap());
    }

    #[tokio::test]
    async fn qvapay_exacto_create_invoice_charge_balance_y_callback() {
        use axum::{Json, extract::Form, routing::post};
        use base64::Engine;
        use hmac::{Hmac, Mac};
        use sha2::Sha256;
        use std::collections::HashMap;
        async fn invoice_handler(Form(params): Form<HashMap<String, String>>) -> Json<Value> {
            assert_eq!(params.get("app-id").map(String::as_str), Some("app-1"));
            assert_eq!(params.get("amount").map(String::as_str), Some("12.5"));
            Json(json!({"id":"inv-1","url":"https://pagar.test/inv-1","status":"pending"}))
        }
        async fn charge_handler(
            headers: axum::http::HeaderMap,
            Form(params): Form<HashMap<String, String>>,
        ) -> Json<Value> {
            assert_eq!(headers.get("Idempotency-Key").unwrap(), "idem-1");
            assert_eq!(
                params.get("auth_secret").map(String::as_str),
                Some("auth-1")
            );
            assert_eq!(params.get("currency").map(String::as_str), Some("usd"));
            Json(json!({"id":"ch-1","status":"paid"}))
        }
        async fn balance_handler(Form(params): Form<HashMap<String, String>>) -> Json<Value> {
            assert_eq!(params.get("app-secret").map(String::as_str), Some("sec-1"));
            Json(json!({"available": 100.0, "currency": "usd"}))
        }
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let app = axum::Router::new()
            .route("/v2/create_invoice", post(invoice_handler))
            .route("/v2/charge", post(charge_handler))
            .route("/v2/balance", post(balance_handler));
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        let base = format!("http://{addr}");
        let inv = create_invoice(
            &base,
            "app-1",
            "sec-1",
            12.5,
            "plan pro",
            "https://callback.test/hook",
            "user-1",
        )
        .await
        .unwrap();
        assert_eq!(inv["id"], "inv-1");
        assert_eq!(inv["url"], "https://pagar.test/inv-1");
        assert!(
            create_invoice(&base, "a", "b", 0.0, "x", "https://x.test", "r")
                .await
                .is_err()
        );
        assert!(
            create_invoice(&base, "a", "b", 1.0, "x", "http://inseguro.test", "r")
                .await
                .is_err()
        );
        let paid = qvapay_charge(
            &base,
            "app-1",
            "sec-1",
            "auth-1",
            12.5,
            "usd",
            "user-1",
            "order-1",
            "plan",
            "https://callback.test/hook",
            "idem-1",
        )
        .await
        .unwrap();
        assert_eq!(paid["status"], "paid");
        assert!(
            qvapay_charge(
                &base,
                "a",
                "b",
                "",
                1.0,
                "usd",
                "r",
                "o",
                "d",
                "https://x.test",
                "i"
            )
            .await
            .is_err()
        );
        let bal = balance(&base, "app-1", "sec-1").await.unwrap();
        assert_eq!(bal["available"], 100.0);

        let raw = br#"{"id":"tx-1","status":"paid"}"#;
        let mut mac =
            <Hmac<Sha256> as hmac::digest::KeyInit>::new_from_slice(b"webhook-secret").unwrap();
        mac.update(raw);
        let token = hex::encode(mac.finalize().into_bytes());
        let data = base64::engine::general_purpose::STANDARD.encode(raw);
        let verified = verify_callback(&data, &token, "webhook-secret").unwrap();
        assert_eq!(verified["status"], "paid");
        assert!(verify_callback(&data, "token-malvado", "webhook-secret").is_err());
    }

    #[tokio::test]
    async fn facturacion_y_comision_con_servidor_real() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let app = axum::Router::new()
            .route(
                "/charges",
                axum::routing::post(|| async {
                    axum::Json(json!({"id":"ch-1","status":"pending"}))
                }),
            )
            .route(
                "/charges/{id}",
                axum::routing::get(|| async { axum::Json(json!({"id":"ch-1","status":"paid"})) }),
            );
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        let base = format!("http://{addr}");
        let charge = create_charge(&base, 500, "usd").await.unwrap();
        assert_eq!(charge["id"], "ch-1");
        assert_eq!(
            charge_status(&base, "ch-1").await.unwrap()["status"],
            "paid"
        );
        assert!(create_charge(&base, 0, "usd").await.is_err());
        let fee = commission(1000, 1500).unwrap();
        assert_eq!(fee["commission_cents"], 150);
        assert_eq!(fee["seller_cents"], 850);
        assert!(commission(1000, 10_001).is_err());
        assert_eq!(trust_tier(1200, true), "verified");
        assert_eq!(trust_tier(5, false), "new");
    }
}
