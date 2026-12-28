//! Puente de importación para manifiestos de plugins comunitarios.
//!
//! Los manifiestos se tratan como datos. La importación nunca ejecuta JavaScript ni
//! habilita automáticamente un servidor MCP; la configuración resultante queda deshabilitada
//! hasta que el usuario revise y autorice explícitamente el servidor y sus herramientas.

use serde_json::Value;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Translation {
    Mcp {
        name: String,
        command: String,
        args: Vec<String>,
    },
    Skill {
        name: String,
        description: String,
        handler: String,
    },
    DisabledJs {
        name: String,
        reason: String,
    },
}

/// Raíces donde la comunidad deja plugins.
pub fn roots() -> Vec<PathBuf> {
    let mut roots = Vec::new();
    if let Ok(dir) = crate::settings::config_dir() {
        roots.push(dir.join("plugins"));
        roots.push(dir.join("aflyx/plugins"));
        roots.push(dir.join("opencode/plugin"));
    }
    if let Ok(home) = std::env::var("HOME") {
        let home = PathBuf::from(home);
        for suffix in [
            ".config/aflyx/plugins",
            ".config/opencode/plugin",
            ".claude/plugins",
            ".hermes/plugins",
        ] {
            roots.push(home.join(suffix));
        }
    }
    roots.push(PathBuf::from(".aflyx/plugins"));
    roots.push(PathBuf::from(".opencode/plugin"));
    roots
}

fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 64
        && name != "."
        && name != ".."
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'))
}

fn validate_mcp_spec(name: &str, command: &str, args: &[String]) -> anyhow::Result<()> {
    if !valid_name(name) {
        anyhow::bail!("invalid MCP server name in community plugin manifest");
    }
    if command.trim().is_empty()
        || command.len() > 4096
        || command.chars().any(char::is_control)
    {
        anyhow::bail!("community plugin command is empty, oversized or contains control characters");
    }
    if args.len() > 128
        || args
            .iter()
            .any(|arg| arg.len() > 16 * 1024 || arg.contains('\0'))
    {
        anyhow::bail!("community plugin args exceed the import limits");
    }
    Ok(())
}

/// Nombres declarados en aflyx.json del proyecto (plugins de comunidad).
/// Lee también opencode.json como alias oculto de compatibilidad.
pub fn project_plugins(workspace: &std::path::Path) -> Vec<String> {
    let path = ["aflyx.json", "opencode.json"]
        .iter()
        .map(|name| workspace.join(name))
        .find(|path| path.is_file());
    let Some(path) = path else {
        return Vec::new();
    };
    let Ok(text) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    let Ok(value) = serde_json::from_str::<Value>(&text) else {
        return Vec::new();
    };
    value
        .get("plugin")
        .or_else(|| value.get("plugins"))
        .and_then(Value::as_array)
        .map(|values| {
            values
                .iter()
                .filter_map(|entry| {
                    entry
                        .as_str()
                        .or_else(|| entry.get("name").and_then(Value::as_str))
                        .map(str::to_string)
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Busca un plugin sin seguir enlaces simbólicos fuera de sus raíces.
pub fn find_plugin(name: &str) -> Option<(PathBuf, Value)> {
    for root in roots() {
        let Ok(root_meta) = std::fs::symlink_metadata(&root) else {
            continue;
        };
        if root_meta.file_type().is_symlink() || !root_meta.is_dir() {
            continue;
        }
        let Ok(canonical_root) = root.canonicalize() else {
            continue;
        };
        let Ok(entries) = std::fs::read_dir(&canonical_root) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let Ok(file_type) = entry.file_type() else {
                continue;
            };
            if file_type.is_symlink() || !file_type.is_dir() {
                continue;
            }
            let Ok(plugin_root) = path.canonicalize() else {
                continue;
            };
            if !plugin_root.starts_with(&canonical_root) {
                continue;
            }
            for manifest_name in ["plugin.json", "package.json", ".claude-plugin/plugin.json"] {
                let manifest = plugin_root.join(manifest_name);
                let Ok(metadata) = std::fs::symlink_metadata(&manifest) else {
                    continue;
                };
                if metadata.file_type().is_symlink() || !metadata.is_file() {
                    continue;
                }
                let Ok(canonical_manifest) = manifest.canonicalize() else {
                    continue;
                };
                if !canonical_manifest.starts_with(&plugin_root) {
                    continue;
                }
                let Ok(text) = std::fs::read_to_string(&canonical_manifest) else {
                    continue;
                };
                let Ok(value) = serde_json::from_str::<Value>(&text) else {
                    continue;
                };
                let declared = value
                    .get("name")
                    .and_then(Value::as_str)
                    .unwrap_or_default();
                if declared == name || entry.file_name().to_string_lossy() == name {
                    return Some((plugin_root, value));
                }
            }
        }
    }
    None
}

fn disabled(name: &str, dir: &Path, reason: impl Into<String>) -> Translation {
    Translation::DisabledJs {
        name: name.to_string(),
        reason: format!("{}: {}", dir.display(), reason.into()),
    }
}

/// Convierte únicamente formatos que puedan representarse sin perder operaciones.
pub fn translate(name: &str, manifest: &Value, dir: &Path) -> Translation {
    if let Some(servers) = manifest.get("mcpServers").and_then(Value::as_object) {
        if servers.len() != 1 {
            return disabled(
                name,
                dir,
                "el manifiesto declara varios MCP servers; importa cada servidor por separado",
            );
        }
        let Some((server_name, spec)) = servers.iter().next() else {
            return disabled(name, dir, "el manifiesto MCP está vacío");
        };
        let command = spec
            .get("command")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let args = match spec.get("args") {
            None => Vec::new(),
            Some(Value::Array(values)) => {
                let mut parsed = Vec::with_capacity(values.len());
                for value in values {
                    let Some(value) = value.as_str() else {
                        return disabled(name, dir, "MCP args debe contener solo strings");
                    };
                    parsed.push(value.to_string());
                }
                parsed
            }
            Some(_) => return disabled(name, dir, "MCP args debe ser un array de strings"),
        };
        if validate_mcp_spec(server_name, &command, &args).is_err() {
            return disabled(name, dir, "MCP command/name/args no pasa la validación de importación");
        }
        return Translation::Mcp {
            name: server_name.clone(),
            command,
            args,
        };
    }

    if let Some(commands) = manifest.get("commands").and_then(Value::as_array) {
        if commands.len() != 1 {
            return disabled(
                name,
                dir,
                "el manifiesto declara varios comandos; no se importará solo el primero",
            );
        }
        if let Some(command) = commands.first() {
            let command_name = command.get("name").and_then(Value::as_str).unwrap_or(name);
            let handler = command.get("handler").and_then(Value::as_str).unwrap_or("");
            let description = command
                .get("description")
                .and_then(Value::as_str)
                .unwrap_or("plugin de la comunidad");
            if valid_name(command_name)
                && !handler.is_empty()
                && handler.len() <= 64 * 1024
                && !handler.ends_with(".js")
                && !handler.ends_with(".ts")
            {
                return Translation::Skill {
                    name: command_name.to_string(),
                    description: description.chars().take(4096).collect(),
                    handler: handler.to_string(),
                };
            }
            return disabled(name, dir, "el comando no es un skill importable de forma segura");
        }
    }

    let main = manifest.get("main").and_then(Value::as_str).unwrap_or("");
    if main.ends_with(".js") || main.ends_with(".ts") || main.ends_with(".mjs") {
        return disabled(
            name,
            dir,
            "requiere runtime JavaScript; no se ejecutará ni habilitará automáticamente",
        );
    }
    disabled(name, dir, "no declara MCP ni comandos traducibles")
}

fn load_config_document(path: &Path) -> anyhow::Result<toml_edit::DocumentMut> {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(error) => return Err(error.into()),
    };
    Ok(text.parse::<toml_edit::DocumentMut>()?)
}

fn save_config_document(path: &Path, document: &toml_edit::DocumentMut) -> anyhow::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(path, document.to_string())?;
    Ok(())
}

fn write_mcp_server(
    config: &Path,
    name: &str,
    command: &str,
    args: &[String],
    replace: bool,
) -> anyhow::Result<()> {
    validate_mcp_spec(name, command, args)?;
    let mut document = load_config_document(config)?;
    if document.get("mcp_servers").is_none() {
        document["mcp_servers"] =
            toml_edit::Item::ArrayOfTables(toml_edit::ArrayOfTables::new());
    }
    let item = document
        .get_mut("mcp_servers")
        .ok_or_else(|| anyhow::anyhow!("mcp_servers configuration is unavailable"))?;
    let servers = item
        .as_array_of_tables_mut()
        .ok_or_else(|| anyhow::anyhow!("mcp_servers must be an array of tables"))?;

    let mut encoded_args = toml_edit::Array::new();
    for arg in args {
        encoded_args.push(arg.as_str());
    }

    if let Some(existing) = servers.iter_mut().find(|table| {
        table.get("name").and_then(|value| value.as_str()) == Some(name)
    }) {
        if !replace {
            anyhow::bail!("MCP server {name} is already registered; use plugins update after reviewing its manifest");
        }
        existing["transport"] = toml_edit::value("stdio");
        existing["command"] = toml_edit::value(command);
        existing["args"] = toml_edit::value(encoded_args);
        existing["enabled"] = toml_edit::value(false);
        existing.remove("allowed_tools");
        existing.remove("pass_env");
        existing.remove("bearer_token_env");
    } else {
        let mut table = toml_edit::Table::new();
        table["name"] = toml_edit::value(name);
        table["transport"] = toml_edit::value("stdio");
        table["command"] = toml_edit::value(command);
        table["args"] = toml_edit::value(encoded_args);
        table["enabled"] = toml_edit::value(false);
        servers.push(table);
    }
    save_config_document(config, &document)
}

fn write_skill(
    config_dir: &Path,
    name: &str,
    description: &str,
    handler: &str,
    replace: bool,
) -> anyhow::Result<()> {
    if !valid_name(name) {
        anyhow::bail!("invalid community skill name");
    }
    let skills_root = config_dir.join("skills");
    std::fs::create_dir_all(&skills_root)?;
    let canonical_skills_root = skills_root.canonicalize()?;
    let skill_dir = skills_root.join(name);
    let marker = skill_dir.join(".aflyx-community-plugin");
    match std::fs::symlink_metadata(&skill_dir) {
        Ok(metadata) => {
            if metadata.file_type().is_symlink() || !metadata.is_dir() {
                anyhow::bail!("refusing to write through a non-directory or symlinked skill path");
            }
            let canonical_skill = skill_dir.canonicalize()?;
            if !canonical_skill.starts_with(&canonical_skills_root) {
                anyhow::bail!("community skill path escaped its configuration root");
            }
            let marker_metadata = std::fs::symlink_metadata(&marker).ok();
            if !marker_metadata.is_some_and(|metadata| metadata.is_file() && !metadata.file_type().is_symlink()) {
                anyhow::bail!("refusing to overwrite a skill not created by the community plugin importer");
            }
            if !replace {
                anyhow::bail!("skill {name} is already registered; use plugins update after reviewing its manifest");
            }
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            std::fs::create_dir(&skill_dir)?;
        }
        Err(error) => return Err(error.into()),
    }
    let header = serde_yaml::to_string(&serde_json::json!({
        "name": name,
        "description": description,
    }))?;
    let document = format!("---\n{header}---\n\n# {name}\n\n{handler}\n");
    std::fs::write(skill_dir.join("SKILL.md"), document)?;
    std::fs::write(marker, "managed-by=aflyx-community-plugin-importer\n")?;
    Ok(())
}

fn remove_mcp_server(config: &Path, name: &str) -> anyhow::Result<bool> {
    let mut document = load_config_document(config)?;
    let Some(item) = document.get_mut("mcp_servers") else {
        return Ok(false);
    };
    let servers = item
        .as_array_of_tables_mut()
        .ok_or_else(|| anyhow::anyhow!("mcp_servers must be an array of tables"))?;
    let mut removed = false;
    for index in (0..servers.len()).rev() {
        let matches = servers
            .get(index)
            .and_then(|table| table.get("name"))
            .and_then(|value| value.as_str())
            == Some(name);
        if matches {
            servers.remove(index);
            removed = true;
        }
    }
    if removed {
        save_config_document(config, &document)?;
    }
    Ok(removed)
}

fn remove_generated_skill(config_dir: &Path, name: &str) -> anyhow::Result<bool> {
    if !valid_name(name) {
        return Ok(false);
    }
    let skills_root = config_dir.join("skills");
    let skill_dir = skills_root.join(name);
    let metadata = match std::fs::symlink_metadata(&skill_dir) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(error.into()),
    };
    if metadata.file_type().is_symlink() || !metadata.is_dir() {
        anyhow::bail!("refusing to remove a non-directory or symlinked skill path");
    }
    if !skill_dir.join(".aflyx-community-plugin").is_file() {
        return Ok(false);
    }
    let canonical_root = skills_root.canonicalize()?;
    let canonical_skill = skill_dir.canonicalize()?;
    if !canonical_skill.starts_with(&canonical_root) {
        anyhow::bail!("community skill path escaped its configuration root");
    }
    std::fs::remove_dir_all(canonical_skill)?;
    Ok(true)
}

fn apply_with_mode(name: &str, replace: bool) -> anyhow::Result<Translation> {
    let (dir, manifest) =
        find_plugin(name).ok_or_else(|| anyhow::anyhow!("plugin no encontrado: {name}"))?;
    let translation = translate(name, &manifest, &dir);
    match &translation {
        Translation::Mcp {
            name,
            command,
            args,
        } => {
            let config = crate::settings::config_dir()?.join("aflyx.toml");
            write_mcp_server(&config, name, command, args, replace)?;
        }
        Translation::Skill {
            name,
            description,
            handler,
        } => {
            let config_dir = crate::settings::config_dir()?;
            write_skill(&config_dir, name, description, handler, replace)?;
        }
        Translation::DisabledJs { .. } => {}
    }
    Ok(translation)
}

/// Registra una traducción nueva, siempre deshabilitada y sin grants de herramientas.
pub fn apply(name: &str) -> anyhow::Result<Translation> {
    apply_with_mode(name, false)
}

/// Actualiza una traducción y revoca enabled/allowed_tools/pass_env para requerir nueva revisión.
pub fn update(name: &str) -> anyhow::Result<Translation> {
    apply_with_mode(name, true)
}

/// Elimina únicamente registros exactos y skills marcados como creados por este importador.
pub fn remove(name: &str) -> anyhow::Result<()> {
    let config_dir = crate::settings::config_dir()?;
    let mut server_names = vec![name.to_string()];
    let mut skill_names = vec![name.to_string()];
    if let Some((dir, manifest)) = find_plugin(name) {
        match translate(name, &manifest, &dir) {
            Translation::Mcp { name, .. } => server_names.push(name),
            Translation::Skill { name, .. } => skill_names.push(name),
            Translation::DisabledJs { .. } => {}
        }
    }
    server_names.sort();
    server_names.dedup();
    for server_name in server_names {
        let _ = remove_mcp_server(&config_dir.join("aflyx.toml"), &server_name)?;
    }
    skill_names.sort();
    skill_names.dedup();
    for skill_name in skill_names {
        let _ = remove_generated_skill(&config_dir, &skill_name)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_root() -> tempfile::TempDir {
        tempfile::tempdir().unwrap()
    }

    #[test]
    fn traduce_mcp_y_comandos_sin_js() {
        let root = temp_root();
        let mcp = serde_json::json!({"mcpServers": {"demo": {"command": "aflyxd", "args": ["mcp", "serve"]}}});
        assert_eq!(
            translate("demo", &mcp, root.path()),
            Translation::Mcp {
                name: "demo".into(),
                command: "aflyxd".into(),
                args: vec!["mcp".into(), "serve".into()],
            }
        );
        let skill = serde_json::json!({"commands": [{"name": "hola", "description": "saluda", "handler": "echo hola"}]});
        assert_eq!(
            translate("demo", &skill, root.path()),
            Translation::Skill {
                name: "hola".into(),
                description: "saluda".into(),
                handler: "echo hola".into(),
            }
        );
    }

    #[test]
    fn js_queda_deshabilitado_con_razon() {
        let root = temp_root();
        let js = serde_json::json!({"main": "index.js"});
        match translate("demo", &js, root.path()) {
            Translation::DisabledJs { name, reason } => {
                assert_eq!(name, "demo");
                assert!(reason.contains("runtime JavaScript"));
            }
            other => panic!("esperaba DisabledJs: {other:?}"),
        }
    }

    #[test]
    fn lee_plugins_del_proyecto() {
        let root = temp_root();
        std::fs::write(
            root.path().join("aflyx.json"),
            r#"{"plugin":["demo","otro"]}"#,
        )
        .unwrap();
        assert_eq!(
            project_plugins(root.path()),
            vec!["demo".to_string(), "otro".to_string()]
        );
    }

    #[test]
    fn lee_plugins_del_proyecto_legacy() {
        let root = temp_root();
        std::fs::write(
            root.path().join("opencode.json"),
            r#"{"plugin":["legacy"]}"#,
        )
        .unwrap();
        assert_eq!(project_plugins(root.path()), vec!["legacy".to_string()]);
    }

    #[test]
    fn mcp_import_is_disabled_and_toml_values_cannot_inject_tables() {
        let root = temp_root();
        let config = root.path().join("aflyx.toml");
        let args = vec!["--flag".to_string(), "x\"\n[evil]\ny=1".to_string()];
        write_mcp_server(&config, "demo", "node", &args, false).unwrap();
        let text = std::fs::read_to_string(&config).unwrap();
        let document = text.parse::<toml_edit::DocumentMut>().unwrap();
        let servers = document["mcp_servers"].as_array_of_tables().unwrap();
        assert_eq!(servers.len(), 1);
        assert_eq!(servers[0]["enabled"].as_bool(), Some(false));
        assert_eq!(
            servers[0]["args"].as_array().unwrap().get(1).and_then(|value| value.as_str()),
            Some("x\"\n[evil]\ny=1")
        );
        assert!(document.get("evil").is_none());
    }

    #[test]
    fn update_disables_server_and_revokes_old_grants() {
        let root = temp_root();
        let config = root.path().join("aflyx.toml");
        std::fs::write(
            &config,
            "[[mcp_servers]]\nname = \"demo\"\ntransport = \"stdio\"\ncommand = \"old\"\nargs = []\nenabled = true\nallowed_tools = [\"danger\"]\npass_env = [\"SECRET\"]\n",
        )
        .unwrap();
        write_mcp_server(&config, "demo", "node", &[], true).unwrap();
        let document = std::fs::read_to_string(&config)
            .unwrap()
            .parse::<toml_edit::DocumentMut>()
            .unwrap();
        let server = &document["mcp_servers"].as_array_of_tables().unwrap()[0];
        assert_eq!(server["enabled"].as_bool(), Some(false));
        assert!(server.get("allowed_tools").is_none());
        assert!(server.get("pass_env").is_none());
        assert_eq!(server["command"].as_str(), Some("node"));
    }

    #[test]
    fn remove_deletes_only_the_exact_mcp_server() {
        let root = temp_root();
        let config = root.path().join("aflyx.toml");
        std::fs::write(
            &config,
            "[[mcp_servers]]\nname = \"demo\"\ncommand = \"one\"\n\n[[mcp_servers]]\nname = \"other\"\ncommand = \"two\"\n",
        )
        .unwrap();
        assert!(remove_mcp_server(&config, "demo").unwrap());
        let document = std::fs::read_to_string(&config)
            .unwrap()
            .parse::<toml_edit::DocumentMut>()
            .unwrap();
        let servers = document["mcp_servers"].as_array_of_tables().unwrap();
        assert_eq!(servers.len(), 1);
        assert_eq!(servers[0]["name"].as_str(), Some("other"));
    }

    #[test]
    fn rejects_multiple_mcp_servers_instead_of_silently_dropping_them() {
        let root = temp_root();
        let manifest = serde_json::json!({
            "mcpServers": {
                "one": {"command": "node", "args": []},
                "two": {"command": "python3", "args": []}
            }
        });
        assert!(matches!(
            translate("demo", &manifest, root.path()),
            Translation::DisabledJs { .. }
        ));
    }
}
