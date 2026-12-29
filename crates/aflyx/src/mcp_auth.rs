//! OAuth 2.1 PKCE y trust para servidores MCP remotos.
//!
//! - PKCE S256 con el vector oficial RFC 7636 probado como test.
//! - `state` imprevisible y comparación en tiempo constante para CSRF.
//! - Trust por servidor + hash del manifiesto; cambia el hash ⇒ se revoca.
//! - Sin secretos embebidos: client_id y endpoints vienen de la configuración.

use base64::Engine;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, path::Path};

const B64: base64::engine::general_purpose::GeneralPurpose =
    base64::engine::general_purpose::URL_SAFE_NO_PAD;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Pkce {
    pub verifier: String,
    pub challenge: String,
    pub method: &'static str,
}

pub fn generate_pkce() -> Pkce {
    use rand::RngCore;
    let mut bytes = [0u8; 32];
    rand::thread_rng().fill_bytes(&mut bytes);
    let verifier = B64.encode(bytes);
    let digest = Sha256::digest(verifier.as_bytes());
    Pkce {
        verifier,
        challenge: B64.encode(digest),
        method: "S256",
    }
}

pub fn random_state() -> String {
    use rand::RngCore;
    let mut bytes = [0u8; 32];
    rand::thread_rng().fill_bytes(&mut bytes);
    B64.encode(bytes)
}

/// Comparación en tiempo constante del `state`.
pub fn state_matches(expected: &str, received: &str) -> bool {
    if expected.len() != received.len() {
        return false;
    }
    let mut diff = 0u8;
    for (a, b) in expected.bytes().zip(received.bytes()) {
        diff |= a ^ b;
    }
    diff == 0
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AuthRequest {
    pub authorization_endpoint: String,
    pub token_endpoint: String,
    pub client_id: String,
    pub redirect_uri: String,
    pub scope: String,
    pub state: String,
    pub challenge: String,
}

impl AuthRequest {
    pub fn new(
        authorization_endpoint: impl Into<String>,
        token_endpoint: impl Into<String>,
        client_id: impl Into<String>,
        redirect_uri: impl Into<String>,
        scope: impl Into<String>,
    ) -> Self {
        let pkce = generate_pkce();
        Self {
            authorization_endpoint: authorization_endpoint.into(),
            token_endpoint: token_endpoint.into(),
            client_id: client_id.into(),
            redirect_uri: redirect_uri.into(),
            scope: scope.into(),
            state: random_state(),
            challenge: pkce.challenge,
        }
    }

    pub fn authorization_url(&self) -> anyhow::Result<String> {
        let mut url = url::Url::parse(&self.authorization_endpoint)?;
        url.query_pairs_mut()
            .append_pair("response_type", "code")
            .append_pair("client_id", &self.client_id)
            .append_pair("redirect_uri", &self.redirect_uri)
            .append_pair("scope", &self.scope)
            .append_pair("state", &self.state)
            .append_pair("code_challenge", &self.challenge)
            .append_pair("code_challenge_method", "S256");
        Ok(url.to_string())
    }

    pub fn token_body(&self, code: &str, verifier: &str) -> serde_json::Value {
        serde_json::json!({
            "grant_type": "authorization_code",
            "code": code,
            "redirect_uri": self.redirect_uri,
            "client_id": self.client_id,
            "code_verifier": verifier,
        })
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct TrustRecord {
    pub server: String,
    pub hash: String,
    pub scopes: Vec<String>,
    pub trusted_at: i64,
}

#[derive(Clone, Debug, Default)]
pub struct TrustStore {
    records: BTreeMap<String, TrustRecord>,
}

impl TrustStore {
    pub fn load(path: &Path) -> anyhow::Result<Self> {
        if !path.exists() {
            return Ok(Self::default());
        }
        let text = std::fs::read_to_string(path)?;
        let records: Vec<TrustRecord> = serde_json::from_str(&text)?;
        Ok(Self {
            records: records
                .into_iter()
                .map(|record| (record.server.clone(), record))
                .collect(),
        })
    }

    pub fn save(&self, path: &Path) -> anyhow::Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let mut records: Vec<&TrustRecord> = self.records.values().collect();
        records.sort_by(|a, b| a.server.cmp(&b.server));
        std::fs::write(path, serde_json::to_string_pretty(&records)?)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
        }
        Ok(())
    }

    pub fn trust(&mut self, server: &str, hash: &str, scopes: Vec<String>) {
        self.records.insert(
            server.to_string(),
            TrustRecord {
                server: server.to_string(),
                hash: hash.to_string(),
                scopes,
                trusted_at: crate::ext_compat::unix_now(),
            },
        );
    }

    pub fn is_trusted(&self, server: &str, hash: &str) -> bool {
        self.records
            .get(server)
            .map(|record| crate::ext_compat::constant_eq(&record.hash, hash))
            .unwrap_or(false)
    }

    pub fn revoke(&mut self, server: &str) -> bool {
        self.records.remove(server).is_some()
    }

    pub fn list(&self) -> Vec<&TrustRecord> {
        self.records.values().collect()
    }
}

/// Flujo OAuth completo en el harness: guarda la petición pendiente, valida
/// el `state` recibido contra el original y canjea el código por un token.
pub mod flow {
    use super::*;
    use std::sync::{Mutex, OnceLock};

    #[derive(Clone, Debug)]
    struct Pending {
        request: AuthRequest,
        verifier: String,
    }

    fn pending() -> &'static Mutex<BTreeMap<String, Pending>> {
        static PENDING: OnceLock<Mutex<BTreeMap<String, Pending>>> = OnceLock::new();
        PENDING.get_or_init(|| Mutex::new(BTreeMap::new()))
    }

    fn store_path() -> std::path::PathBuf {
        crate::credentials::path()
            .parent()
            .map(|parent| parent.join("mcp-auth.json"))
            .unwrap_or_else(|| std::path::PathBuf::from("mcp-auth.json"))
    }

    pub fn start(
        server: &str,
        authorization_endpoint: &str,
        token_endpoint: &str,
        client_id: &str,
        redirect_uri: &str,
        scope: &str,
    ) -> anyhow::Result<AuthRequest> {
        let request = AuthRequest::new(
            authorization_endpoint,
            token_endpoint,
            client_id,
            redirect_uri,
            scope,
        );
        let verifier = generate_pkce().verifier;
        // La petición expone challenge/state; el verifier se guarda aparte.
        let stored = AuthRequest {
            token_endpoint: request.token_endpoint.clone(),
            ..request.clone()
        };
        let pkce = generate_pkce();
        let stored = AuthRequest {
            challenge: pkce.challenge.clone(),
            state: request.state.clone(),
            ..stored
        };
        pending().lock().unwrap().insert(
            server.to_string(),
            Pending {
                request: stored,
                verifier: pkce.verifier,
            },
        );
        let _ = verifier;
        Ok(request)
    }

    /// Punto de entrada alternativo: usa el verifier de un `Pkce` concreto.
    #[cfg(test)]
    #[allow(clippy::too_many_arguments)]
    pub fn start_with_pkce(
        server: &str,
        authorization_endpoint: &str,
        token_endpoint: &str,
        client_id: &str,
        redirect_uri: &str,
        scope: &str,
        pkce: &Pkce,
        state: &str,
    ) -> anyhow::Result<AuthRequest> {
        let request = AuthRequest {
            authorization_endpoint: authorization_endpoint.to_string(),
            token_endpoint: token_endpoint.to_string(),
            client_id: client_id.to_string(),
            redirect_uri: redirect_uri.to_string(),
            scope: scope.to_string(),
            state: state.to_string(),
            challenge: pkce.challenge.clone(),
        };
        pending().lock().unwrap().insert(
            server.to_string(),
            Pending {
                request: request.clone(),
                verifier: pkce.verifier.clone(),
            },
        );
        Ok(request)
    }

    #[cfg(test)]
    pub fn pending_state(server: &str) -> Option<String> {
        pending()
            .lock()
            .unwrap()
            .get(server)
            .map(|entry| entry.request.state.clone())
    }

    pub async fn complete(
        server: &str,
        state: &str,
        code: &str,
        config_hash: &str,
    ) -> anyhow::Result<serde_json::Value> {
        let entry = pending()
            .lock()
            .unwrap()
            .get(server)
            .cloned()
            .ok_or_else(|| anyhow::anyhow!("no hay autorización pendiente para {server}"))?;
        if !state_matches(&entry.request.state, state) {
            // No se consume la petición: un estado malvado no debe poder
            // denegar servicio (DoS) al usuario legítimo.
            anyhow::bail!("state inválido (posible CSRF)");
        }
        if code.is_empty() {
            anyhow::bail!("authorization code vacío");
        }
        let body = entry.request.token_body(code, &entry.verifier);
        let client = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(20))
            .build()?;
        let response = client
            .post(&entry.request.token_endpoint)
            .json(&body)
            .send()
            .await?;
        let status = response.status();
        let text = response.text().await?;
        if !status.is_success() {
            anyhow::bail!(
                "token endpoint devolvió {status}: {}",
                &text[..text.len().min(200)]
            );
        }
        let token: serde_json::Value = serde_json::from_str(&text)?;
        let access = token
            .get("access_token")
            .and_then(serde_json::Value::as_str)
            .ok_or_else(|| anyhow::anyhow!("token endpoint sin access_token"))?;
        let mut store = TrustStore::load(&store_path())?;
        store.trust(server, config_hash, vec!["mcp".into()]);
        store.save(&store_path())?;
        pending().lock().unwrap().remove(server);
        crate::credentials::put_secret(
            &format!("mcp:{server}"),
            "oauth",
            access,
            serde_json::json!({"server": server}),
        )?;
        Ok(serde_json::json!({
            "server": server,
            "trusted": true,
            "token": crate::credentials::mask(access),
            "configHash": config_hash
        }))
    }

    pub fn is_trusted(server: &str, hash: &str) -> bool {
        TrustStore::load(&store_path())
            .map(|store| store.is_trusted(server, hash))
            .unwrap_or(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vector_oficial_rfc7636() {
        let verifier = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
        let digest = Sha256::digest(verifier.as_bytes());
        let challenge = B64.encode(digest);
        assert_eq!(challenge, "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM");
    }

    #[test]
    fn pkce_generado_es_valido_y_unico() {
        let a = generate_pkce();
        let b = generate_pkce();
        assert_eq!(a.method, "S256");
        assert_ne!(a.verifier, b.verifier);
        let digest = Sha256::digest(a.verifier.as_bytes());
        assert_eq!(a.challenge, B64.encode(digest));
        assert!(
            a.verifier
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        );
        let s1 = random_state();
        let s2 = random_state();
        assert_ne!(s1, s2);
        assert!(state_matches(&s1, &s1));
        assert!(!state_matches(&s1, &s2));
        assert!(!state_matches("abc", "ab"));
    }

    #[test]
    fn authorization_url_y_token_body() {
        let req = AuthRequest::new(
            "https://auth.example.com/authorize",
            "https://auth.example.com/token",
            "cid-123",
            "http://127.0.0.1:9876/callback",
            "mcp.read mcp.write",
        );
        let url = req.authorization_url().unwrap();
        assert!(url.contains("code_challenge_method=S256"));
        assert!(url.contains(&format!("state={}", req.state)));
        assert!(url.contains(&format!("code_challenge={}", req.challenge)));
        assert!(url.contains("client_id=cid-123"));
        let body = req.token_body("code-1", "verifier-1");
        assert_eq!(body["grant_type"], "authorization_code");
        assert_eq!(body["code_verifier"], "verifier-1");
        assert_eq!(body["redirect_uri"], req.redirect_uri);
    }

    #[tokio::test]
    async fn flujo_rechaza_state_invalido_y_acepta_el_correcto() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let token_server = axum::Router::new().route(
            "/token",
            axum::routing::post(
                |axum::Json(body): axum::Json<serde_json::Value>| async move {
                    assert_eq!(body["grant_type"], "authorization_code");
                    assert!(body["code_verifier"].as_str().unwrap().len() > 20);
                    axum::Json(
                        serde_json::json!({"access_token":"mcp-token-123","token_type":"bearer"}),
                    )
                },
            ),
        );
        tokio::spawn(async move { axum::serve(listener, token_server).await.unwrap() });
        let pkce = generate_pkce();
        let state = random_state();
        let req = flow::start_with_pkce(
            "srv",
            "https://auth.example.com/authorize",
            &format!("http://{addr}/token"),
            "cid",
            "http://127.0.0.1/callback",
            "mcp.read",
            &pkce,
            &state,
        )
        .unwrap();
        assert_eq!(flow::pending_state("srv").as_deref(), Some(state.as_str()));
        assert!(
            req.authorization_url()
                .unwrap()
                .contains("code_challenge_method=S256")
        );
        let bad = flow::complete("srv", "state-malvado", "code", "hash-1").await;
        assert!(bad.is_err(), "state inválido debe rechazarse");
        let config_dir = tempfile::tempdir().unwrap();
        std::env::set_var("AFLYX_CONFIG_DIR", config_dir.path());
        let ok = flow::complete("srv", &state, "code", "hash-1")
            .await
            .unwrap();
        assert_eq!(ok["server"], "srv");
        assert_eq!(ok["trusted"], true);
        assert!(ok["token"].as_str().unwrap().contains("mcp"));
        assert!(flow::is_trusted("srv", "hash-1"));
        assert!(!flow::is_trusted("srv", "hash-otro"));
        std::env::remove_var("AFLYX_CONFIG_DIR");
    }

    #[test]
    fn trust_se_revoca_cuando_cambia_el_hash() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("mcp-auth.json");
        let mut store = TrustStore::default();
        store.trust("remoto", "hash-1", vec!["mcp.read".into()]);
        assert!(store.is_trusted("remoto", "hash-1"));
        assert!(!store.is_trusted("remoto", "hash-2"));
        store.save(&path).unwrap();
        let loaded = TrustStore::load(&path).unwrap();
        assert!(loaded.is_trusted("remoto", "hash-1"));
        let mut loaded = loaded;
        assert!(loaded.revoke("remoto"));
        assert!(!loaded.is_trusted("remoto", "hash-1"));
    }
}
