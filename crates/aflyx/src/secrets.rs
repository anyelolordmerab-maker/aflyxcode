//! Secretos en almacén externo (Bitwarden/1Password/secret-tool) con caché
//! efímera. El binario está permitido por allowlist; nunca se interpreta una
//! cadena de shell del usuario y el secreto jamás se registra en logs.

#[allow(unused_imports)]
use serde_json::json;
use std::{collections::HashMap, sync::Mutex, time::Duration};

static CACHE: Mutex<Option<HashMap<String, (String, std::time::Instant)>>> = Mutex::new(None);

pub fn allowed_binary(provider: &str) -> anyhow::Result<&'static str> {
    match provider {
        "bitwarden" => Ok("bw"),
        "onepassword" => Ok("op"),
        "secret-tool" => Ok("secret-tool"),
        other => anyhow::bail!("proveedor de secretos no permitido: {other}"),
    }
}

fn key(name: &str) -> anyhow::Result<&str> {
    if name.is_empty()
        || name.len() > 128
        || !name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
    {
        anyhow::bail!("nombre de secreto inválido");
    }
    Ok(name)
}

pub fn fetch(provider: &str, name: &str, args: &[String], ttl: Duration) -> anyhow::Result<String> {
    let binary = allowed_binary(provider)?;
    let name = key(name)?;
    let cache_key = format!("{provider}:{name}");
    if let Some(cache) = CACHE.lock().unwrap().as_ref() {
        if let Some((value, at)) = cache.get(&cache_key) {
            if at.elapsed() < ttl {
                return Ok(value.clone());
            }
        }
    }
    let output = std::process::Command::new(binary)
        .args(args)
        .stdin(std::process::Stdio::null())
        .output()
        .map_err(|error| anyhow::anyhow!("no se pudo ejecutar {binary}: {error}"))?;
    if !output.status.success() {
        anyhow::bail!("{binary} falló con estado {:?}", output.status.code());
    }
    let value = String::from_utf8(output.stdout)?.trim().to_string();
    if value.is_empty() {
        anyhow::bail!("{binary} devolvió un secreto vacío");
    }
    let mut guard = CACHE.lock().unwrap();
    let cache = guard.get_or_insert_with(HashMap::new);
    cache.insert(cache_key, (value.clone(), std::time::Instant::now()));
    Ok(value)
}

#[cfg(test)]
pub fn clear_cache() {
    *CACHE.lock().unwrap() = None;
}

#[cfg(test)]
pub fn masked(provider: &str, name: &str) -> anyhow::Result<serde_json::Value> {
    let name = key(name)?;
    Ok(json!({"provider": provider, "name": name, "secret": "***"}))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn allowlist_y_nombres() {
        assert_eq!(allowed_binary("bitwarden").unwrap(), "bw");
        assert_eq!(allowed_binary("onepassword").unwrap(), "op");
        assert!(allowed_binary("bash").is_err());
        assert!(key("api-key_1").is_ok());
        assert!(key("../secreto").is_err());
        assert!(key("").is_err());
        assert_eq!(masked("bitwarden", "api-key").unwrap()["secret"], "***");
    }

    #[test]
    fn consulta_almacen_externo_y_cachea() {
        let shell = [
            "/bin/sh".to_string(),
            format!("{}/bin/sh", std::env::var("PREFIX").unwrap_or_default()),
            "/usr/bin/sh".to_string(),
        ]
        .into_iter()
        .find(|candidate| std::path::Path::new(candidate).exists())
        .unwrap_or_else(|| "/bin/sh".to_string());
        let dir = tempfile::tempdir().unwrap();
        let script = dir.path().join("bw");
        std::fs::write(&script, format!("#!{shell}\nprintf 'secreto-real'\n")).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        let old_path = std::env::var_os("PATH");
        let mut paths = vec![dir.path().to_path_buf()];
        if let Some(path) = old_path.clone() {
            paths.extend(std::env::split_paths(&path));
        }
        std::env::set_var("PATH", std::env::join_paths(paths).unwrap());
        clear_cache();
        let args = vec![
            "get".to_string(),
            "password".to_string(),
            "demo".to_string(),
        ];
        let value = fetch("bitwarden", "demo", &args, Duration::from_secs(30)).unwrap();
        assert_eq!(value, "secreto-real");
        std::fs::write(&script, format!("#!{shell}\nprintf 'otro'\n")).unwrap();
        assert_eq!(
            fetch("bitwarden", "demo", &args, Duration::from_secs(30)).unwrap(),
            "secreto-real",
            "la caché debe evitar una segunda consulta"
        );
        clear_cache();
        assert_eq!(
            fetch("bitwarden", "demo", &args, Duration::from_secs(30)).unwrap(),
            "otro"
        );
        if let Some(path) = old_path {
            std::env::set_var("PATH", path);
        }
        clear_cache();
    }
}
