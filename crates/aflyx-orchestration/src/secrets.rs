//! Secretos por referencia para workflows: nunca se guardan en la spec ni en la base.
//!
//! Cada referencia declara un nombre lógico y una fuente (`env`, `file` relativo al
//! workspace o un gestor externo allowlisted). La resolución es explícita en tiempo de
//! ejecución y el resultado se inyecta en `$secrets.<nombre>`; los valores se redactan.

use std::collections::BTreeMap;
use std::io::Read;
use std::process::{Command, Stdio};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SecretRef {
    pub name: String,
    /// `env`, `file`, `bitwarden`, `onepassword` o `secret-tool`.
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
            "bitwarden" => validate_external_key("bitwarden", &self.key)?,
            "onepassword" => validate_external_key("onepassword", &self.key)?,
            "secret-tool" => validate_external_key("secret-tool", &self.key)?,
            other => {
                return Err(format!(
                    "secret {:?} has unsupported source {other:?}",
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
            "bitwarden" | "onepassword" | "secret-tool" => {
                external_secret(&reference.source, &reference.key)
                    .map_err(|error| format!("secret {:?}: {error}", reference.name))?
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

const EXTERNAL_SECRET_TTL: Duration = Duration::from_secs(30);
const EXTERNAL_SECRET_TIMEOUT: Duration = Duration::from_secs(10);
const EXTERNAL_SECRET_MAX_OUTPUT: usize = 64 * 1024;
static EXTERNAL_SECRET_CACHE: LazyLock<Mutex<BTreeMap<String, (String, Instant)>>> =
    LazyLock::new(|| Mutex::new(BTreeMap::new()));

fn validate_external_key(provider: &str, key: &str) -> Result<(), String> {
    if key.is_empty() || key.len() > 512 || key.contains('\0') || key.chars().any(char::is_control)
    {
        return Err(format!("invalid {provider} secret reference"));
    }
    let valid = match provider {
        "bitwarden" => {
            key.as_bytes()[0].is_ascii_alphanumeric()
                && key
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'))
        }
        "onepassword" => {
            key.starts_with("op://")
                && key[5..].split('/').count() >= 3
                && key[5..]
                    .split('/')
                    .all(|part| !part.is_empty() && part != "." && part != "..")
                && key.bytes().all(|byte| {
                    byte.is_ascii_alphanumeric() || matches!(byte, b':' | b'/' | b'-' | b'_' | b'.')
                })
        }
        "secret-tool" => key.split_once('=').is_some_and(|(attribute, value)| {
            !attribute.is_empty()
                && !value.is_empty()
                && attribute.len() <= 64
                && value.len() <= 256
                && attribute
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_')
        }),
        _ => false,
    };
    if valid {
        Ok(())
    } else {
        Err(format!("invalid {provider} secret reference"))
    }
}

fn provider_command(provider: &str, key: &str) -> Result<(&'static str, Vec<String>), String> {
    match provider {
        "bitwarden" => Ok(("bw", vec!["get".into(), "password".into(), key.into()])),
        "onepassword" => Ok(("op", vec!["read".into(), key.into()])),
        "secret-tool" => {
            let (attribute, value) = key
                .split_once('=')
                .ok_or_else(|| "secret-tool reference must be attribute=value".to_string())?;
            Ok((
                "secret-tool",
                vec!["lookup".into(), attribute.into(), value.into()],
            ))
        }
        _ => Err("external secret provider is not allowlisted".into()),
    }
}

fn read_capped(mut stream: impl Read, limit: usize) -> std::io::Result<(Vec<u8>, bool)> {
    let mut output = Vec::new();
    let mut buffer = [0u8; 4096];
    let mut truncated = false;
    loop {
        let count = stream.read(&mut buffer)?;
        if count == 0 {
            break;
        }
        let remaining = limit.saturating_sub(output.len());
        let keep = count.min(remaining);
        output.extend_from_slice(&buffer[..keep]);
        truncated |= keep < count;
    }
    Ok((output, truncated))
}

/// Executes a fixed, provider-specific argv. No user-controlled shell or executable is accepted.
fn external_secret(provider: &str, key: &str) -> Result<String, String> {
    validate_external_key(provider, key)?;
    let cache_key = format!("{provider}:{key}");
    if let Some((value, _)) = EXTERNAL_SECRET_CACHE
        .lock()
        .map_err(|_| "secret cache is unavailable".to_string())?
        .get(&cache_key)
        .filter(|(_, at)| at.elapsed() < EXTERNAL_SECRET_TTL)
    {
        return Ok(value.clone());
    }

    let (binary, args) = provider_command(provider, key)?;
    let mut command = Command::new(binary);
    command
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .env_clear();
    for name in [
        "PATH",
        "HOME",
        "TMPDIR",
        "XDG_CONFIG_HOME",
        "DBUS_SESSION_BUS_ADDRESS",
        "BW_SESSION",
        "OP_SERVICE_ACCOUNT_TOKEN",
        "OP_CONNECT_HOST",
        "OP_CONNECT_TOKEN",
    ] {
        if let Some(value) = std::env::var_os(name) {
            command.env(name, value);
        }
    }
    let mut child = command
        .spawn()
        .map_err(|_| format!("{provider} CLI is unavailable or could not start"))?;
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| "secret provider stdout unavailable".to_string())?;
    let stderr = child
        .stderr
        .take()
        .ok_or_else(|| "secret provider stderr unavailable".to_string())?;
    let stdout_reader = std::thread::spawn(move || read_capped(stdout, EXTERNAL_SECRET_MAX_OUTPUT));
    let stderr_reader = std::thread::spawn(move || read_capped(stderr, 8 * 1024));
    let started = Instant::now();
    let status = loop {
        match child
            .try_wait()
            .map_err(|_| "secret provider status unavailable".to_string())?
        {
            Some(status) => break status,
            None if started.elapsed() >= EXTERNAL_SECRET_TIMEOUT => {
                let _ = child.kill();
                let _ = child.wait();
                let _ = stdout_reader.join();
                let _ = stderr_reader.join();
                return Err(format!("{provider} CLI timed out"));
            }
            None => std::thread::sleep(Duration::from_millis(10)),
        }
    };
    let (output, truncated) = stdout_reader
        .join()
        .map_err(|_| "secret provider output reader failed".to_string())?
        .map_err(|_| "secret provider output could not be read".to_string())?;
    let _ = stderr_reader
        .join()
        .map_err(|_| "secret provider error reader failed".to_string())?
        .map_err(|_| "secret provider error output could not be read".to_string())?;
    if !status.success() {
        return Err(format!(
            "{provider} CLI failed with status {:?}",
            status.code()
        ));
    }
    if truncated {
        return Err("secret provider output exceeded 64 KiB".into());
    }
    let value = String::from_utf8(output)
        .map_err(|_| "secret provider returned non-UTF-8 data".to_string())?
        .trim_end_matches(['\r', '\n'])
        .to_string();
    if value.is_empty() || value.contains('\0') {
        return Err("secret provider returned an empty or invalid secret".into());
    }
    let mut cache = EXTERNAL_SECRET_CACHE
        .lock()
        .map_err(|_| "secret cache is unavailable".to_string())?;
    cache.retain(|_, (_, inserted)| inserted.elapsed() < EXTERNAL_SECRET_TTL);
    if cache.len() >= 256
        && let Some(oldest_key) = cache.keys().next().cloned()
    {
        cache.remove(&oldest_key);
    }
    cache.insert(cache_key, (value.clone(), Instant::now()));
    Ok(value)
}

/// Clears only the in-memory external-provider cache; no secret is written to disk.
pub fn clear_external_secret_cache() {
    if let Ok(mut cache) = EXTERNAL_SECRET_CACHE.lock() {
        cache.clear();
    }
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
    fn external_vault_sources_use_fixed_provider_commands_and_strict_references() {
        let bitwarden = SecretRef {
            name: "API".into(),
            source: "bitwarden".into(),
            key: "9f1e2d3c".into(),
        };
        let onepassword = SecretRef {
            name: "API".into(),
            source: "onepassword".into(),
            key: "op://Engineering/Aflyx/API-Token".into(),
        };
        let secret_tool = SecretRef {
            name: "API".into(),
            source: "secret-tool".into(),
            key: "service=aflyx".into(),
        };
        bitwarden.validate().unwrap();
        onepassword.validate().unwrap();
        secret_tool.validate().unwrap();
        assert!(
            SecretRef {
                name: "API".into(),
                source: "bitwarden".into(),
                key: "../../etc/passwd".into(),
            }
            .validate()
            .is_err()
        );
        assert!(
            SecretRef {
                name: "API".into(),
                source: "bitwarden".into(),
                key: "--help".into(),
            }
            .validate()
            .is_err()
        );
        assert!(
            SecretRef {
                name: "API".into(),
                source: "onepassword".into(),
                key: "op://vault/../password".into(),
            }
            .validate()
            .is_err()
        );
        assert_eq!(
            provider_command("bitwarden", "item-123").unwrap(),
            (
                "bw",
                vec!["get".into(), "password".into(), "item-123".into()]
            )
        );
        assert_eq!(
            provider_command("onepassword", "op://vault/item/field").unwrap(),
            ("op", vec!["read".into(), "op://vault/item/field".into()])
        );
        assert_eq!(
            provider_command("secret-tool", "service=aflyx").unwrap(),
            (
                "secret-tool",
                vec!["lookup".into(), "service".into(), "aflyx".into()]
            )
        );
        assert!(provider_command("sh", "-c").is_err());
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
