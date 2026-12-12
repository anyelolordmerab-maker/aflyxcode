//! Central API capability policy. One bearer token is a local single-user boundary;
//! scopes are a coarse server-side safety gate, not multi-user RBAC.
use axum::{
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use serde_json::json;
use std::{collections::BTreeSet, env};

const DEFAULT_SCOPES: &[&str] = &[
    "status:read",
    "context:plan",
    "memory:read",
    "extensions:read",
    "workspace:read",
    "tasks:read",
    "workflow:read",
    "automation:read",
    "events:read",
    "mcp:read",
    "tools:run",
];

pub fn configured_scopes() -> BTreeSet<String> {
    match env::var("AFLYX_API_SCOPES") {
        Ok(raw) => raw
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .collect(),
        Err(_) => DEFAULT_SCOPES.iter().map(|s| (*s).to_owned()).collect(),
    }
}

/// Scopes efectivos: si se configuró `*`, expansiona los scopes conocidos.
pub fn effective_scopes() -> BTreeSet<String> {
    let configured = configured_scopes();
    if configured.contains("*") {
        let mut scopes: BTreeSet<String> = DEFAULT_SCOPES
            .iter()
            .map(|scope| scope.to_string())
            .collect();
        scopes.insert("*".to_string());
        scopes
    } else {
        configured
    }
}

pub fn allows(scope: &str) -> bool {
    let scopes = configured_scopes();
    scopes.contains("*") || scopes.contains(scope)
}

pub fn require(scope: &str) -> Result<(), Response> {
    if allows(scope) {
        Ok(())
    } else {
        Err((StatusCode::FORBIDDEN, Json(json!({
            "error": "capability_denied", "required_scope": scope,
            "message": "This API token is not granted the required capability. Configure AFLYX_API_SCOPES and restart aflyxd."
        }))).into_response())
    }
}

/// Constant-time equality for equal-length bearer tokens.
pub fn token_matches(headers: &HeaderMap, expected: &str) -> bool {
    let Some(value) = headers.get("authorization").and_then(|v| v.to_str().ok()) else {
        return false;
    };
    let Some(candidate) = value.strip_prefix("Bearer ") else {
        return false;
    };
    let a = candidate.as_bytes();
    let b = expected.as_bytes();
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn token_comparison_rejects_wrong_scheme_and_value() {
        let mut h = HeaderMap::new();
        h.insert("authorization", "Bearer abcdef0123456789".parse().unwrap());
        assert!(token_matches(&h, "abcdef0123456789"));
        assert!(!token_matches(&h, "abcdef0123456780"));
        h.insert("authorization", "Basic abcdef0123456789".parse().unwrap());
        assert!(!token_matches(&h, "abcdef0123456789"));
    }
}
