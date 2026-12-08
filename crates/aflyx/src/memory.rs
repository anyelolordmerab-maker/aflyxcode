//! Explicitly governed durable memory. Never store secrets or sensitive personal data.
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MemoryKind {
    Preference,
    ProjectFact,
    Decision,
    Procedure,
    Lesson,
    NegativeConstraint,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MemoryDraft {
    pub scope: String,
    pub scope_id: String,
    pub kind: MemoryKind,
    pub content: String,
    pub source: String,
    pub confidence: f32,
    pub user_consented: bool,
    #[serde(default)]
    pub expires_at: Option<i64>,
}
#[derive(Clone, Debug, Serialize)]
pub struct MemoryRecord {
    pub id: String,
    pub scope: String,
    pub scope_id: String,
    pub kind: String,
    pub content: String,
    pub source: String,
    pub confidence: f32,
    pub created_at: i64,
    pub expires_at: Option<i64>,
}

pub fn validate(d: &MemoryDraft) -> anyhow::Result<()> {
    if !d.user_consented {
        anyhow::bail!("memory write requires explicit user consent")
    }
    if d.content.trim().is_empty() || d.content.len() > 8_000 {
        anyhow::bail!("memory content must contain 1..=8000 bytes")
    }
    if d.scope_id.trim().is_empty() || d.scope_id.len() > 512 {
        anyhow::bail!("scope_id must contain 1..=512 bytes")
    }
    if !matches!(d.scope.as_str(), "user" | "project" | "session" | "team") {
        anyhow::bail!("unsupported memory scope")
    }
    if !(0.0..=1.0).contains(&d.confidence) {
        anyhow::bail!("confidence must be between 0 and 1")
    }
    if looks_like_secret(&d.content) {
        anyhow::bail!(
            "content appears to contain a credential or private key; memory write refused"
        )
    }
    Ok(())
}
fn looks_like_secret(s: &str) -> bool {
    let lower = s.to_ascii_lowercase();
    [
        "-----begin private key-----",
        "ghp_",
        "github_pat_",
        "sk-ant-",
        "AIza",
        "xoxb-",
        "password=",
        "password:",
        "api_key=",
        "api_key:",
        "secret_key=",
        "secret_key:",
        "authorization: bearer ",
    ]
    .iter()
    .any(|p| lower.contains(&p.to_ascii_lowercase()))
}
pub fn new_id() -> String {
    Uuid::new_v4().to_string()
}
pub fn kind_name(k: &MemoryKind) -> &'static str {
    match k {
        MemoryKind::Preference => "preference",
        MemoryKind::ProjectFact => "project_fact",
        MemoryKind::Decision => "decision",
        MemoryKind::Procedure => "procedure",
        MemoryKind::Lesson => "lesson",
        MemoryKind::NegativeConstraint => "negative_constraint",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn draft(content: &str) -> MemoryDraft {
        MemoryDraft {
            scope: "project".into(),
            scope_id: "repo-1".into(),
            kind: MemoryKind::Decision,
            content: content.into(),
            source: "user_explicit".into(),
            confidence: 1.0,
            user_consented: true,
            expires_at: None,
        }
    }
    #[test]
    fn consent_required() {
        let mut d = draft("Use SQLite");
        d.user_consented = false;
        assert!(validate(&d).is_err());
    }
    #[test]
    fn secret_rejected() {
        assert!(validate(&draft("api_key=sk-ant-123456")).is_err());
    }
    #[test]
    fn ordinary_project_decision_allowed() {
        assert!(validate(&draft("Keep server as source of truth")).is_ok());
    }
}
