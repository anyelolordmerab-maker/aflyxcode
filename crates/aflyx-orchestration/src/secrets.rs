//! Secretos por referencia para workflows: nunca se guardan en la spec ni en la base.
//!
//! Cada referencia declara un nombre lógico y una fuente (`env` o `file` relativo al
//! workspace). La resolución es explícita en tiempo de ejecución y el resultado se
//! inyecta en `$secrets.<nombre>`; los valores se redactan de errores y salidas.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SecretRef {
    pub name: String,
    /// `env` o `file`.
    pub source: String,
    pub key: String,
}

fn valid_name(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 64
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

impl SecretRef {
    pub fn validate(&self) -> Result<(), String> {
        if !valid_name(&self.name) {
            return Err("secret name must be 1..=64 alphanumeric/_/- chars".into());
        }
        match self.source.as_str() {
            "env" => {
                if self.key.is_empty()
                    || self.key.len() > 128
                    || !self
                        .key
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b == b'_')
                {
                    return Err(format!("secret {:?} has an invalid env key", self.name));
                }
            }
            "file" => {
                let path = std::path::Path::new(&self.key);
                let raw = self.key.as_str();
                if raw.is_empty()
                    || raw.len() > 512
                    || raw.contains('\0')
                    || path.is_absolute()
                    || raw.split('/').any(|part| part == ".." || part.is_empty())
                {
                    return Err(format!(
                        "secret {:?} file key must be a relative workspace path",
                        self.name
                    ));
                }
            }
            other => {
                return Err(format!(
                    "secret {:?} has unsupported source {other:?} (use env or file)",
                    self.name
                ));
            }
        }
        Ok(())
    }
}

/// Resuelve las referencias declaradas en el workspace. Falla si falta alguna fuente;
/// un secreto ausente nunca se sustituye por cadena vacía silenciosa.
pub fn resolve_secrets(
    refs: &[SecretRef],
    workspace: &std::path::Path,
) -> Result<BTreeMap<String, Value>, String> {
    if refs.len() > 32 {
        return Err("too many secret references".into());
    }
    let mut out = BTreeMap::new();
    let canonical = if refs.iter().any(|r| r.source == "file") {
        Some(
            aflyx_sandbox::confinement::canonical_workspace(workspace)
                .map_err(|e| format!("workspace for secrets: {e}"))?,
        )
    } else {
        None
    };
    for reference in refs {
        reference.validate()?;
        if out.contains_key(&reference.name) {
            return Err(format!("duplicate secret {:?}", reference.name));
        }
        let value = match reference.source.as_str() {
            "env" => std::env::var(&reference.key)
                .map_err(|_| format!("secret {:?} env source is not set", reference.name))?,
            "file" => {
                let root = canonical
                    .as_ref()
                    .ok_or_else(|| "workspace roots not prepared".to_string())?;
                let path = aflyx_sandbox::confinement::resolve_from_canonical(
                    root,
                    std::path::Path::new(&reference.key),
                )
                .map_err(|e| format!("secret {:?} file: {e}", reference.name))?;
                let metadata = std::fs::metadata(&path)
                    .map_err(|e| format!("secret {:?} file: {e}", reference.name))?;
                if !metadata.is_file() || metadata.len() > 64 * 1024 {
                    return Err(format!(
                        "secret {:?} file must be a regular file <= 64 KiB",
                        reference.name
                    ));
                }
                let content = std::fs::read_to_string(&path)
                    .map_err(|e| format!("secret {:?} file: {e}", reference.name))?;
                content.trim_end_matches(['\r', '\n']).to_string()
            }
            _ => unreachable!(),
        };
        if value.is_empty() || value.len() > 64 * 1024 || value.contains('\0') {
            return Err(format!(
                "secret {:?} is empty, too large or contains NUL",
                reference.name
            ));
        }
        out.insert(reference.name.clone(), Value::String(value));
    }
    Ok(out)
}

/// Reemplaza en `text` cualquier valor secreto conocido (longitud >= 4) por `[REDACTED]`.
pub fn redact_secrets(text: &str, resolved: &BTreeMap<String, Value>) -> String {
    let mut values: Vec<&str> = resolved
        .values()
        .filter_map(Value::as_str)
        .filter(|value| value.len() >= 4)
        .collect();
    values.sort_by_key(|value| std::cmp::Reverse(value.len()));
    let mut out = text.to_string();
    for value in values {
        out = out.replace(value, "[REDACTED]");
    }
    out
}

/// Redacta además patrones habituales de credenciales en texto libre.
pub fn redact_patterns(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for token in text.split_inclusive(char::is_whitespace) {
        let content = token.trim_end_matches(char::is_whitespace);
        let suffix = &token[content.len()..];
        let lower = content.to_ascii_lowercase();
        let sensitive = content.starts_with("sk-")
            || content.starts_with("ghp_")
            || content.starts_with("github_pat_")
            || content.starts_with("xoxb-")
            || content.starts_with("AKIA")
            || lower.contains("authorization:")
            || lower.starts_with("bearer")
            || lower.starts_with("password=")
            || lower.starts_with("token=")
            || lower.starts_with("secret=");
        if sensitive {
            out.push_str("[REDACTED]");
        } else {
            out.push_str(content);
        }
        out.push_str(suffix);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn validates_references_and_confines_file_sources() {
        let ok = SecretRef {
            name: "API".into(),
            source: "env".into(),
            key: "AFLYX_TEST_KEY".into(),
        };
        ok.validate().unwrap();
        let bad = SecretRef {
            name: "API".into(),
            source: "file".into(),
            key: "../../etc/passwd".into(),
        };
        assert!(bad.validate().is_err());
        let traversal = SecretRef {
            name: "API".into(),
            source: "file".into(),
            key: "../secret".into(),
        };
        assert!(traversal.validate().is_err());
        let bad_source = SecretRef {
            name: "API".into(),
            source: "command".into(),
            key: "echo x".into(),
        };
        assert!(bad_source.validate().is_err());
    }

    #[test]
    fn resolves_env_and_file_and_missing_fails_closed() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("token.txt"), "file-secret-123\n").unwrap();
        let refs = vec![
            SecretRef {
                name: "FILE_TOKEN".into(),
                source: "file".into(),
                key: "token.txt".into(),
            },
            SecretRef {
                name: "ENV_TOKEN".into(),
                source: "env".into(),
                key: "PATH".into(),
            },
        ];
        let resolved = resolve_secrets(&refs, dir.path()).unwrap();
        assert_eq!(resolved.get("FILE_TOKEN"), Some(&json!("file-secret-123")));
        assert!(resolved.contains_key("ENV_TOKEN"));
        assert_eq!(
            resolve_secrets(
                &[SecretRef {
                    name: "MISSING".into(),
                    source: "env".into(),
                    key: "AFLYX_DEFINITELY_MISSING_SECRET_XYZ".into(),
                }],
                dir.path()
            )
            .unwrap_err(),
            "secret \"MISSING\" env source is not set"
        );
        let mut redact = BTreeMap::new();
        redact.insert("TOKEN".to_string(), json!("file-secret-123"));
        let text = "fallo con file-secret-123 y token ghp_abcdef123456\nsigue";
        assert_eq!(
            redact_secrets(&redact_patterns(text), &redact),
            "fallo con [REDACTED] y token [REDACTED]\nsigue"
        );
    }
}
