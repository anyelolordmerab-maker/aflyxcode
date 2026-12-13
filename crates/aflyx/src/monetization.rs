//! Licencias firmadas, facturación y marketplace con comisión.
//! Sin secretos embebidos: las claves vienen de variables de entorno.

use hmac::{Hmac, Mac};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::Sha256;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct License {
    pub holder: String,
    pub tier: String,
    pub expires_at: i64,
    pub features: Vec<String>,
    #[serde(default)]
    pub signature: String,
}

fn mac(key: &[u8], payload: &[u8]) -> anyhow::Result<String> {
    let mut signer = <Hmac<Sha256> as hmac::digest::KeyInit>::new_from_slice(key)
        .map_err(|_| anyhow::anyhow!("clave de firma inválida"))?;
    signer.update(payload);
    Ok(hex::encode(signer.finalize().into_bytes()))
}

impl License {
    pub fn sign(mut self, key: &[u8]) -> anyhow::Result<Self> {
        self.signature.clear();
        let payload = serde_json::to_vec(&self)?;
        self.signature = mac(key, &payload)?;
        Ok(self)
    }

    pub fn verify(&self, key: &[u8]) -> anyhow::Result<bool> {
        let mut clone = self.clone();
        clone.signature.clear();
        let payload = serde_json::to_vec(&clone)?;
        let expected = mac(key, &payload)?;
        Ok(crate::ext_compat::constant_eq(&self.signature, &expected))
    }

    pub fn is_valid(&self, key: &[u8], now: i64) -> anyhow::Result<bool> {
        Ok(self.verify(key)? && self.expires_at > now && !self.holder.is_empty())
    }
}

pub fn license_key() -> anyhow::Result<Vec<u8>> {
    let value = std::env::var("AFLYX_LICENSE_KEY")
        .map_err(|_| anyhow::anyhow!("AFLYX_LICENSE_KEY no configurada"))?;
    if value.len() < 16 {
        anyhow::bail!("AFLYX_LICENSE_KEY demasiado corta");
    }
    Ok(value.into_bytes())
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
    fn licencia_se_firma_verifica_y_rechaza_manipulacion() {
        let key = b"clave-de-prueba-larga-123456";
        let license = License {
            holder: "demo".into(),
            tier: "pro".into(),
            expires_at: 9_999_999_999,
            features: vec!["skills".into()],
            signature: String::new(),
        };
        let signed = license.clone().sign(key).unwrap();
        assert!(signed.verify(key).unwrap());
        assert!(signed.is_valid(key, 1_000_000).unwrap());
        assert!(!signed.verify(b"otra-clave-larga-123456789").unwrap());
        let mut changed = signed.clone();
        changed.tier = "enterprise".into();
        assert!(!changed.verify(key).unwrap());
        let mut expired = signed.clone();
        expired.expires_at = 1;
        assert!(!expired.is_valid(key, 1_000_000).unwrap());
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
