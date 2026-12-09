//! Small, safe HTTP client shared by the Aflyx CLI and terminal console.
use anyhow::{bail, Context};
use reqwest::{Client, Method, Url};
use serde_json::Value;
use std::{env, time::Duration};

#[derive(Clone)]
pub struct ApiClient {
    base: Url,
    token: String,
    http: Client,
}

impl ApiClient {
    pub fn from_env(server: Option<&str>) -> anyhow::Result<Self> {
        let raw = server
            .map(str::to_owned)
            .or_else(|| env::var("AFLYX_SERVER").ok())
            .unwrap_or_else(|| "http://127.0.0.1:8787".to_owned());
        let base = parse_server_url(&raw)?;
        let token_env = env::var("AFLYX_TOKEN_ENV").unwrap_or_else(|_| "AFLYX_API_TOKEN".into());
        let token =
            env::var(&token_env).with_context(|| format!("missing bearer token in {token_env}"))?;
        if token.len() < 32 || token.bytes().any(|b| b.is_ascii_control()) {
            bail!("bearer token must contain at least 32 characters and no control characters");
        }
        let http = Client::builder()
            .connect_timeout(Duration::from_secs(5))
            .timeout(Duration::from_secs(75))
            .redirect(reqwest::redirect::Policy::none())
            .user_agent(concat!("aflyx/", env!("CARGO_PKG_VERSION")))
            .build()?;
        Ok(Self { base, token, http })
    }

    pub async fn request(
        &self,
        method: Method,
        path: &str,
        body: Option<Value>,
    ) -> anyhow::Result<Value> {
        let mut url = self.base.clone();
        let prefix = url.path().trim_end_matches('/').to_owned();
        let (route, query) = path
            .split_once('?')
            .map_or((path, None), |(p, q)| (p, Some(q)));
        let suffix = if route.starts_with('/') { route } else { "/" };
        url.set_path(&format!("{prefix}{suffix}"));
        url.set_query(query);
        let mut req = self.http.request(method, url).bearer_auth(&self.token);
        if let Some(value) = body {
            req = req.json(&value);
        }
        let response = req.send().await.context("connecting to aflyxd")?;
        let status = response.status();
        let bytes = response.bytes().await.context("reading server response")?;
        let value: Value = if bytes.is_empty() {
            Value::Null
        } else {
            serde_json::from_slice(&bytes).unwrap_or_else(|_| {
                Value::String(String::from_utf8_lossy(&bytes).chars().take(4096).collect())
            })
        };
        if !status.is_success() {
            let body_text = String::from_utf8_lossy(&bytes);
            let detail = value
                .get("message")
                .or_else(|| value.get("error"))
                .unwrap_or(&value);
            if let Some(limit) = crate::settings_catalog::plan_limit(status.as_u16(), &body_text) {
                bail!(
                    "HTTP {status}: {detail}. Plan '{}' agotado: contrata {} en {} (lo gestiona el proveedor).",
                    limit.provider,
                    limit.plan,
                    limit.upgrade_url
                );
            }
            bail!("server returned HTTP {status}: {detail}");
        }
        Ok(value)
    }

    pub async fn get(&self, path: &str) -> anyhow::Result<Value> {
        self.request(Method::GET, path, None).await
    }
    pub async fn post(&self, path: &str, body: Option<Value>) -> anyhow::Result<Value> {
        self.request(Method::POST, path, body).await
    }
}

fn parse_server_url(raw: &str) -> anyhow::Result<Url> {
    let base = Url::parse(raw).context("AFLYX_SERVER must be an absolute URL")?;
    let host = base.host_str().unwrap_or_default();
    let loopback = host.eq_ignore_ascii_case("localhost")
        || host == "127.0.0.1"
        || host == "[::1]"
        || host == "::1";
    if base.scheme() != "https" && !(base.scheme() == "http" && loopback) {
        bail!("refusing cleartext HTTP to a non-loopback server; configure HTTPS");
    }
    if base.query().is_some()
        || base.fragment().is_some()
        || !base.username().is_empty()
        || base.password().is_some()
    {
        bail!("server URL cannot contain query, fragment, or embedded credentials");
    }
    Ok(base)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cleartext_is_loopback_only() {
        assert!(parse_server_url("http://127.0.0.1:8787").is_ok());
        assert!(parse_server_url("http://localhost:8787").is_ok());
        assert!(parse_server_url("http://example.com").is_err());
        assert!(parse_server_url("https://example.com").is_ok());
    }
    #[test]
    fn rejects_query_and_fragment_in_base_url() {
        assert!(parse_server_url("http://127.0.0.1:8787/?token=x").is_err());
        assert!(parse_server_url("http://127.0.0.1:8787/#x").is_err());
        assert!(parse_server_url("http://user:pass@127.0.0.1:8787").is_err());
    }
}
