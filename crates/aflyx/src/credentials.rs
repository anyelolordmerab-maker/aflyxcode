//! Almacén de credenciales local por perfil:
//!
//! - Un fichero por perfil (`AFLYX_CONFIG_DIR/auth.json`), permisos 0600.
//! - Nunca se incrustan secretos en el binario ni se comparten entre perfiles.
//! - Prioridad: valor explícito de la petición > variable de entorno > fichero.
//! - La API devuelve solo máscaras; el secreto completo nunca sale por HTTP.
//!
//! Para un servidor multiusuario cada tenant debe arrancar con su propio
//! `AFLYX_CONFIG_DIR`; no existe un almacén global compartido.

use serde_json::{json, Value};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    sync::{Mutex, OnceLock},
};

fn write_lock() -> &'static Mutex<()> {
    static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    LOCK.get_or_init(|| Mutex::new(()))
}

fn config_dir() -> PathBuf {
    std::env::var("AFLYX_CONFIG_DIR")
        .map(PathBuf::from)
        .or_else(|_| std::env::var("XDG_CONFIG_HOME").map(|v| PathBuf::from(v).join("aflyx")))
        .unwrap_or_else(|_| home_dir().join(".config/aflyx"))
}

fn home_dir() -> PathBuf {
    std::env::var("HOME")
        .or_else(|_| std::env::var("USERPROFILE"))
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("."))
}

pub fn path() -> PathBuf {
    config_dir().join("auth.json")
}

fn read_store() -> Value {
    let path = path();
    if let Ok(meta) = fs::symlink_metadata(&path) {
        if meta.file_type().is_symlink() {
            return json!({"version": 1, "records": {}});
        }
    }
    let Ok(bytes) = fs::read(&path) else {
        return json!({"version": 1, "records": {}});
    };
    let mut value: Value = serde_json::from_slice(&bytes).unwrap_or_else(|_| json!({}));
    if !value.is_object() {
        value = json!({});
    }
    if value.get("version").is_none() {
        value["version"] = json!(1);
    }
    if !value.get("records").map(Value::is_object).unwrap_or(false) {
        value["records"] = json!({});
    }
    value
}

fn write_store(value: &Value) -> anyhow::Result<()> {
    let _guard = write_lock()
        .lock()
        .map_err(|_| anyhow::anyhow!("credential lock poisoned"))?;
    let path = path();
    let parent = path
        .parent()
        .ok_or_else(|| anyhow::anyhow!("invalid credential path"))?;
    fs::create_dir_all(parent)?;
    tighten(parent, 0o700)?;
    if let Ok(meta) = fs::symlink_metadata(&path) {
        if meta.file_type().is_symlink() {
            anyhow::bail!("refusing to write credentials through a symlink");
        }
    }
    let tmp = parent.join(format!(".auth-{}.tmp", std::process::id()));
    let _ = fs::remove_file(&tmp);
    let bytes = serde_json::to_vec_pretty(value)?;
    {
        let mut options = fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut file = options.open(&tmp)?;
        file.write_all(&bytes)?;
        file.sync_all()?;
    }
    fs::rename(&tmp, &path)?;
    tighten(&path, 0o600)?;
    Ok(())
}

#[cfg(unix)]
fn tighten(path: &Path, mode: u32) -> anyhow::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let meta = fs::symlink_metadata(path)?;
    if meta.file_type().is_symlink() {
        anyhow::bail!("refusing to chmod symlink");
    }
    fs::set_permissions(path, fs::Permissions::from_mode(mode))?;
    Ok(())
}

#[cfg(not(unix))]
fn tighten(_path: &Path, _mode: u32) -> anyhow::Result<()> {
    Ok(())
}

/// Clave interna: `provider:github`, `connector:linear`, `im:telegram`.
#[allow(dead_code)] // usada por el daemon; el binario CLI no expone secretos.
pub fn get_record(key: &str) -> Option<Value> {
    read_store()
        .get("records")
        .and_then(|records| records.get(key))
        .cloned()
}

#[allow(dead_code)] // usada por el daemon; el binario CLI no expone secretos.
pub fn secret(key: &str) -> Option<String> {
    let record = get_record(key)?;
    if record.get("revoked").and_then(Value::as_bool) == Some(true) {
        return None;
    }
    record
        .get("secret")
        .and_then(Value::as_str)
        .filter(|secret| !secret.is_empty())
        .map(ToString::to_string)
}

/// Resuelve un secreto con la prioridad de la competencia:
/// variable de entorno > fichero local. El llamador puede anteponer un valor
/// explícito de la petición si lo desea.
#[allow(dead_code)] // usada por el daemon; el binario CLI no expone secretos.
pub fn resolve(key: &str, env_names: &[&str]) -> Option<String> {
    for name in env_names {
        if let Ok(value) = std::env::var(name) {
            if !value.is_empty() {
                return Some(value);
            }
        }
    }
    secret(key)
}

pub fn put_secret(key: &str, kind: &str, secret: &str, meta: Value) -> anyhow::Result<()> {
    if secret.is_empty() {
        anyhow::bail!("secret cannot be empty");
    }
    let mut store = read_store();
    let records = store["records"]
        .as_object_mut()
        .ok_or_else(|| anyhow::anyhow!("credential store corrupted"))?;
    records.insert(
        key.to_string(),
        json!({
            "kind": kind,
            "secret": secret,
            "meta": meta,
            "hint": mask(secret),
            "createdAt": unix_now(),
            "updatedAt": unix_now(),
        }),
    );
    write_store(&store)
}

pub fn remove(key: &str) -> anyhow::Result<bool> {
    let mut store = read_store();
    let removed = store["records"]
        .as_object_mut()
        .map(|records| records.remove(key).is_some())
        .unwrap_or(false);
    if removed {
        write_store(&store)?;
    }
    Ok(removed)
}

/// Perfil/proveedor activo: el guardado por `auth switch`, o el primero
/// con credenciales configuradas.
#[allow(dead_code)]
pub fn active_profile() -> Option<String> {
    let credentials_path = path();
    let base = credentials_path.parent()?;
    let profile = base.join("profile");
    if let Ok(text) = std::fs::read_to_string(&profile) {
        let value = text.trim();
        if !value.is_empty() {
            return Some(value.to_string());
        }
    }
    let store = read_store();
    store
        .get("records")
        .and_then(Value::as_object)
        .and_then(|records| records.keys().next().cloned())
}

pub fn list_masked() -> Value {
    let store = read_store();
    let mut items = Vec::new();
    if let Some(records) = store.get("records").and_then(Value::as_object) {
        for (key, record) in records {
            items.push(json!({
                "key": key,
                "kind": record.get("kind").cloned().unwrap_or(json!("unknown")),
                "hint": record.get("hint").cloned().unwrap_or(json!("****")),
                "meta": record.get("meta").cloned().unwrap_or(json!({})),
                "revoked": record.get("revoked").cloned().unwrap_or(json!(false)),
                "updatedAt": record.get("updatedAt").cloned().unwrap_or(json!(0)),
            }));
        }
    }
    items.sort_by(|a, b| a["key"].as_str().cmp(&b["key"].as_str()));
    json!({"path": path().display().to_string(), "records": items})
}

pub fn set_api_key(provider: &str, key: &str) -> anyhow::Result<Value> {
    if provider.is_empty()
        || !provider
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
    {
        anyhow::bail!("invalid provider name");
    }
    let key_name = format!("provider:{provider}");
    put_secret(
        &key_name,
        "api",
        key,
        json!({"provider": provider, "env": format!("{}_API_KEY", provider.to_uppercase().replace('-', "_"))}),
    )?;
    Ok(json!({"provider": provider, "updated": true, "hint": mask(key)}))
}

pub fn clear_provider(provider: &str) -> anyhow::Result<bool> {
    remove(&format!("provider:{provider}"))
}

/// Importa credenciales desde un manifiesto explícito. Cada fuente declara
/// `path` y `format`; no se escanea el HOME ni se asume ninguna herramienta.
/// Formatos: `provider-map` (JSON provider→{type,key}), `credential-map`
/// (JSON con `OPENAI_API_KEY` o `tokens.access_token`) y `records-yaml`
/// (YAML con `records.*.payload.{access_token,api_key,token,key}`).
#[allow(dead_code)] // usada por el daemon; el binario CLI no expone secretos.
pub fn import_sources(sources: &Value) -> Value {
    let mut imported = Vec::new();
    let mut skipped = Vec::new();
    let Some(list) = sources.as_array() else {
        return json!({"imported": imported, "skipped": skipped, "error": "sources[] required"});
    };
    for source in list {
        let path = source.get("path").and_then(Value::as_str).unwrap_or("");
        let format = source.get("format").and_then(Value::as_str).unwrap_or("");
        let label = source
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or("source");
        if path.is_empty() || format.is_empty() {
            skipped.push(json!({"source": label, "reason": "path and format required"}));
            continue;
        }
        let Ok(bytes) = fs::read(path) else {
            skipped.push(json!({"source": label, "reason": "unreadable"}));
            continue;
        };
        match format {
            "provider-map" => {
                let Ok(value) = serde_json::from_slice::<Value>(&bytes) else {
                    skipped.push(json!({"source": label, "reason": "invalid json"}));
                    continue;
                };
                let Some(providers) = value.as_object() else {
                    skipped.push(json!({"source": label, "reason": "not an object"}));
                    continue;
                };
                for (provider, record) in providers {
                    let key_name = format!("provider:{provider}");
                    if get_record(&key_name).is_some() {
                        skipped.push(
                            json!({"source": label, "provider": provider, "reason": "exists"}),
                        );
                        continue;
                    }
                    if let Some(secret) = record.get("key").and_then(Value::as_str) {
                        if put_secret(
                            &key_name,
                            record.get("type").and_then(Value::as_str).unwrap_or("api"),
                            secret,
                            json!({"provider": provider, "source": label}),
                        )
                        .is_ok()
                        {
                            imported.push(json!({"source": label, "provider": provider}));
                        }
                    }
                }
            }
            "credential-map" => {
                let Ok(value) = serde_json::from_slice::<Value>(&bytes) else {
                    skipped.push(json!({"source": label, "reason": "invalid json"}));
                    continue;
                };
                let key_name = "provider:openai";
                if get_record(key_name).is_some() {
                    skipped
                        .push(json!({"source": label, "provider": "openai", "reason": "exists"}));
                    continue;
                }
                let secret = value
                    .get("OPENAI_API_KEY")
                    .and_then(Value::as_str)
                    .or_else(|| {
                        value
                            .get("tokens")
                            .and_then(|tokens| tokens.get("access_token"))
                            .and_then(Value::as_str)
                    });
                if let Some(secret) = secret {
                    let account = value
                        .get("tokens")
                        .and_then(|t| t.get("account_id"))
                        .cloned();
                    if put_secret(
                        key_name,
                        "api",
                        secret,
                        json!({"provider": "openai", "source": label, "account": account}),
                    )
                    .is_ok()
                    {
                        imported.push(json!({"source": label, "provider": "openai"}));
                    }
                }
            }
            "records-yaml" => {
                let Ok(text) = String::from_utf8(bytes) else {
                    skipped.push(json!({"source": label, "reason": "invalid utf8"}));
                    continue;
                };
                let Ok(value) = serde_yaml::from_str::<Value>(&text) else {
                    skipped.push(json!({"source": label, "reason": "invalid yaml"}));
                    continue;
                };
                let Some(records) = value.get("records").and_then(Value::as_object) else {
                    skipped.push(json!({"source": label, "reason": "records missing"}));
                    continue;
                };
                for (name, record) in records {
                    let key_name = format!("provider:{}-{}", label, sanitize(name));
                    if get_record(&key_name).is_some() {
                        skipped
                            .push(json!({"source": label, "provider": name, "reason": "exists"}));
                        continue;
                    }
                    let payload = record.get("payload").cloned().unwrap_or(json!({}));
                    let secret = [
                        "access_token",
                        "accessToken",
                        "api_key",
                        "apiKey",
                        "token",
                        "key",
                    ]
                    .iter()
                    .find_map(|field| payload.get(*field).and_then(Value::as_str))
                    .map(ToString::to_string);
                    if let Some(secret) = secret {
                        if put_secret(
                            &key_name,
                            record
                                .get("kind")
                                .and_then(Value::as_str)
                                .unwrap_or("oauth"),
                            &secret,
                            json!({"source": label, "name": name, "payload": payload}),
                        )
                        .is_ok()
                        {
                            imported.push(json!({"source": label, "provider": name}));
                        }
                    }
                }
            }
            _ => skipped.push(json!({"source": label, "reason": "unsupported format"})),
        }
    }
    json!({"imported": imported, "skipped": skipped, "target": path().display().to_string()})
}

pub fn mask(value: &str) -> String {
    if value.len() <= 8 {
        "****".into()
    } else {
        format!("{}…{}", &value[..4], &value[value.len() - 4..])
    }
}

fn unix_now() -> i64 {
    chrono::Utc::now().timestamp()
}

#[allow(dead_code)] // usada por el daemon; el binario CLI no expone secretos.
fn sanitize(value: &str) -> String {
    value
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '-' | '_') {
                c
            } else {
                '-'
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mascara_no_revela() {
        assert_eq!(mask("1234567890"), "1234…7890");
        assert_eq!(mask("short"), "****");
    }
}
