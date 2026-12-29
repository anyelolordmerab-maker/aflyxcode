//! Puente de importación para manifiestos de plugins comunitarios.
//!
//! Los manifiestos se tratan como datos. La importación nunca ejecuta JavaScript ni
//! habilita automáticamente un servidor MCP; la configuración resultante queda deshabilitada
//! hasta que el usuario revise y autorice explícitamente el servidor y sus herramientas.

use aflyx_config::jsonc_edit::{self, ModifyOptions, ParseOptions, Segment};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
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

fn validate_mcp_spec(
    plugin_name: &str,
    server_name: &str,
    command: &str,
    args: &[String],
) -> anyhow::Result<()> {
    if plugin_name.is_empty()
        || plugin_name.len() > 128
        || plugin_name.chars().any(char::is_control)
    {
        anyhow::bail!("invalid community plugin name");
    }
    if !valid_name(server_name) {
        anyhow::bail!("invalid MCP server name in community plugin manifest");
    }
    if command.trim().is_empty()
        || command.len() > 4096
        || command.chars().any(char::is_control)
    {
        anyhow::bail!(
            "community plugin command is empty, oversized or contains control characters"
        );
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

fn config_root_for_plugin(plugin_dir: &Path) -> anyhow::Result<PathBuf> {
    let cwd = std::env::current_dir()?.canonicalize()?;
    for relative in [".aflyx/plugins", ".opencode/plugin"] {
        let root = cwd.join(relative);
        if let Ok(root) = root.canonicalize() {
            if plugin_dir.starts_with(&root) {
                return Ok(cwd);
            }
        }
    }
    crate::settings::config_dir()
}

fn skill_config_root(config_root: &Path, plugin_dir: Option<&Path>) -> anyhow::Result<PathBuf> {
    let cwd = std::env::current_dir()?.canonicalize()?;
    if let Some(plugin_dir) = plugin_dir {
        for relative in [".aflyx/plugins", ".opencode/plugin"] {
            let root = cwd.join(relative);
            if let Ok(root) = root.canonicalize() {
                if plugin_dir.starts_with(&root) {
                    return Ok(cwd.join(".aflyx"));
                }
            }
        }
        return Ok(config_root.to_path_buf());
    }
    if config_root.canonicalize().ok().as_deref() == Some(cwd.as_path()) {
        Ok(cwd.join(".aflyx"))
    } else {
        Ok(config_root.to_path_buf())
    }
}

fn resolve_config_path(dir: &Path) -> PathBuf {
    let candidates = [
        dir.join("aflyx.json"),
        dir.join("aflyx.jsonc"),
        dir.join(".aflyx").join("aflyx.json"),
        dir.join(".aflyx").join("aflyx.jsonc"),
    ];
    candidates
        .iter()
        .find(|candidate| candidate.is_file())
        .cloned()
        .unwrap_or_else(|| candidates[0].clone())
}

fn read_config_text(path: &Path) -> anyhow::Result<String> {
    match std::fs::read_to_string(path) {
        Ok(text) => Ok(text),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok("{}".to_string()),
        Err(error) => Err(error.into()),
    }
}

fn parse_config_value(text: &str) -> anyhow::Result<Value> {
    let (value, errors) = jsonc_edit::parse(
        text,
        ParseOptions {
            allow_trailing_comma: true,
            ..Default::default()
        },
    );
    if !errors.is_empty() {
        anyhow::bail!("invalid Aflyx JSONC configuration: {errors:?}");
    }
    value.ok_or_else(|| anyhow::anyhow!("Aflyx configuration has no JSON value"))
}

fn mcp_manifest_fingerprint(
    plugin_name: &str,
    manifest: &Value,
    server_name: &str,
    command: &str,
    args: &[String],
) -> String {
    let version = manifest
        .get("version")
        .and_then(Value::as_str)
        .filter(|version| version.len() <= 128);
    let identity = json!({
        "plugin": plugin_name,
        "version": version,
        "server": server_name,
        "command": command,
        "args": args,
    });
    let bytes = serde_json::to_vec(&identity).unwrap_or_default();
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<Vec<_>>()
        .join("")
}

fn mcp_server_value(
    plugin_name: &str,
    manifest_hash: &str,
    command: &str,
    args: &[String],
) -> Value {
    let mut argv = Vec::with_capacity(args.len() + 1);
    argv.push(command.to_string());
    argv.extend(args.iter().cloned());
    json!({
        "type": "local",
        "command": argv,
        "disabled": true,
        "aflyxCommunityPlugin": plugin_name,
        "aflyxCommunityPluginManifestHash": manifest_hash
    })
}

fn write_mcp_server(
    config: &Path,
    plugin_name: &str,
    manifest_hash: &str,
    server_name: &str,
    command: &str,
    args: &[String],
    replace: bool,
) -> anyhow::Result<()> {
    validate_mcp_spec(plugin_name, server_name, command, args)?;
    if manifest_hash.len() != 64 || !manifest_hash.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        anyhow::bail!("community plugin manifest hash must be a SHA-256 hex digest");
    }
    let text = read_config_text(config)?;
    let current = parse_config_value(&text)?;
    let existing = current
        .get("mcp")
        .and_then(|value| value.get("servers"))
        .and_then(|value| value.get(server_name));
    match existing {
        Some(_) if !replace => {
            anyhow::bail!("MCP server {server_name} is already configured");
        }
        Some(existing)
            if existing
                .get("aflyxCommunityPlugin")
                .and_then(Value::as_str)
                != Some(plugin_name) =>
        {
            anyhow::bail!(
                "refusing to overwrite MCP server {server_name}: it is not owned by this community plugin"
            );
        }
        None if replace => {
            anyhow::bail!("MCP server {server_name} is not registered by this community plugin");
        }
        _ => {}
    }
    let entry = mcp_server_value(plugin_name, manifest_hash, command, args);
    let segments = [
        Segment::Key("mcp".into()),
        Segment::Key("servers".into()),
        Segment::Key(server_name.to_string()),
    ];
    let updated = jsonc_edit::apply_modify(
        &text,
        &segments,
        Some(&entry),
        &ModifyOptions::formatted(),
    )
    .map_err(anyhow::Error::msg)?;
    if let Some(parent) = config.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(config, updated)?;
    Ok(())
}

fn remove_mcp_server(config: &Path, plugin_name: &str, server_name: &str) -> anyhow::Result<bool> {
    let text = read_config_text(config)?;
    let current = parse_config_value(&text)?;
    let existing = current
        .get("mcp")
        .and_then(|value| value.get("servers"))
        .and_then(|value| value.get(server_name));
    let Some(existing) = existing else {
        return Ok(false);
    };
    if existing
        .get("aflyxCommunityPlugin")
        .and_then(Value::as_str)
        != Some(plugin_name)
    {
        return Ok(false);
    }
    let segments = [
        Segment::Key("mcp".into()),
        Segment::Key("servers".into()),
        Segment::Key(server_name.to_string()),
    ];
    let updated = jsonc_edit::apply_modify(
        &text,
        &segments,
        None,
        &ModifyOptions::formatted(),
    )
    .map_err(anyhow::Error::msg)?;
    std::fs::write(config, updated)?;
    Ok(true)
}

/// Nombres declarados en aflyx.json del proyecto (plugins de comunidad).
/// Lee también opencode.json como alias oculto de compatibilidad.
pub fn project_plugins(workspace: &std::path::Path) -> Vec<String> {
    let path = ["aflyx.json", "aflyx.jsonc", "opencode.json", "opencode.jsonc"]
        .iter()
        .map(|name| workspace.join(name))
        .find(|path| path.is_file());
    let Some(path) = path else {
        return Vec::new();
    };
    let Ok(text) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    let (Some(value), errors) = jsonc_edit::parse(
        &text,
        ParseOptions {
            allow_trailing_comma: true,
            ..Default::default()
        },
    ) else {
        return Vec::new();
    };
    if !errors.is_empty() {
        return Vec::new();
    }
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
        if let Some(fields) = spec.as_object() {
            if fields
                .keys()
                .any(|key| !matches!(key.as_str(), "command" | "args"))
            {
                return disabled(
                    name,
                    dir,
                    "el MCP declara opciones adicionales (por ejemplo env/cwd) que requieren revisión manual",
                );
            }
        }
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
        if validate_mcp_spec(name, server_name, &command, &args).is_err() {
            return disabled(
                name,
                dir,
                "MCP command/name/args no pasa la validación de importación",
            );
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
                && !handler.ends_with(".mjs")
                && !handler.ends_with(".cjs")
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

fn write_skill(
    config_root: &Path,
    plugin_name: &str,
    name: &str,
    description: &str,
    handler: &str,
    replace: bool,
) -> anyhow::Result<()> {
    if !valid_name(name)
        || plugin_name.is_empty()
        || plugin_name.len() > 128
        || plugin_name.chars().any(char::is_control)
    {
        anyhow::bail!("invalid community skill or plugin name");
    }
    let skills_root = config_root.join("skills");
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
            if canonical_skill != canonical_skills_root.join(name) {
                anyhow::bail!("community skill path escaped its configuration root");
            }
            let marker_metadata = std::fs::symlink_metadata(&marker).ok();
            if !marker_metadata
                .is_some_and(|metadata| metadata.is_file() && !metadata.file_type().is_symlink())
            {
                anyhow::bail!(
                    "refusing to overwrite a skill not created by the community plugin importer"
                );
            }
            let marker_value = std::fs::read_to_string(&marker)?;
            if marker_value != format!("plugin={plugin_name}\n") {
                anyhow::bail!("refusing to overwrite a skill owned by another community plugin");
            }
            if !replace {
                anyhow::bail!(
                    "skill {name} is already registered; use plugins update after reviewing its manifest"
                );
            }
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            std::fs::create_dir(&skill_dir)?;
        }
        Err(error) => return Err(error.into()),
    }
    let header = serde_yaml::to_string(&json!({
        "name": name,
        "description": description,
    }))?;
    let document = format!("---\n{header}---\n\n# {name}\n\n{handler}\n");
    std::fs::write(skill_dir.join("SKILL.md"), document)?;
    std::fs::write(marker, format!("plugin={plugin_name}\n"))?;
    Ok(())
}

fn remove_generated_skill(
    config_root: &Path,
    plugin_name: &str,
    name: &str,
) -> anyhow::Result<bool> {
    if !valid_name(name) {
        return Ok(false);
    }
    let skills_root = config_root.join("skills");
    let skill_dir = skills_root.join(name);
    let metadata = match std::fs::symlink_metadata(&skill_dir) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(error.into()),
    };
    if metadata.file_type().is_symlink() || !metadata.is_dir() {
        anyhow::bail!("refusing to remove a non-directory or symlinked skill path");
    }
    let marker = skill_dir.join(".aflyx-community-plugin");
    let marker_metadata = std::fs::symlink_metadata(&marker).ok();
    if !marker_metadata
        .is_some_and(|metadata| metadata.is_file() && !metadata.file_type().is_symlink())
    {
        return Ok(false);
    }
    if std::fs::read_to_string(&marker)? != format!("plugin={plugin_name}\n") {
        return Ok(false);
    }
    let canonical_root = skills_root.canonicalize()?;
    let canonical_skill = skill_dir.canonicalize()?;
    if canonical_skill != canonical_root.join(name) {
        anyhow::bail!("community skill path escaped its configuration root");
    }
    std::fs::remove_dir_all(canonical_skill)?;
    Ok(true)
}

fn remove_generated_skills_for_plugin(
    config_root: &Path,
    plugin_name: &str,
) -> anyhow::Result<()> {
    let skills_root = config_root.join("skills");
    let metadata = match std::fs::symlink_metadata(&skills_root) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error.into()),
    };
    if metadata.file_type().is_symlink() || !metadata.is_dir() {
        anyhow::bail!("refusing to scan a non-directory or symlinked skills root");
    }
    for entry in std::fs::read_dir(&skills_root)?.flatten() {
        let file_type = entry.file_type()?;
        if file_type.is_symlink() || !file_type.is_dir() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().to_string();
        let _ = remove_generated_skill(config_root, plugin_name, &name)?;
    }
    Ok(())
}

fn apply_with_mode(name: &str, replace: bool) -> anyhow::Result<Translation> {
    let (dir, manifest) =
        find_plugin(name).ok_or_else(|| anyhow::anyhow!("plugin no encontrado: {name}"))?;
    let config_root = config_root_for_plugin(&dir)?;
    let config = resolve_config_path(&config_root);
    let translation = translate(name, &manifest, &dir);
    match &translation {
        Translation::Mcp {
            name: server_name,
            command,
            args,
        } => {
            let manifest_hash =
                mcp_manifest_fingerprint(name, &manifest, server_name, command, args);
            write_mcp_server(
                &config,
                name,
                &manifest_hash,
                server_name,
                command,
                args,
                replace,
            )?;
        }
        Translation::Skill {
            name: skill_name,
            description,
            handler,
        } => {
            write_skill(
                &skill_config_root(&config_root, Some(&dir))?,
                name,
                skill_name,
                description,
                handler,
                replace,
            )?;
        }
        Translation::DisabledJs { .. } => {}
    }
    Ok(translation)
}

/// Registra una traducción nueva, siempre deshabilitada y sin grants de herramientas.
pub fn apply(name: &str) -> anyhow::Result<Translation> {
    apply_with_mode(name, false)
}

/// Actualiza una traducción y mantiene el servidor deshabilitado hasta una nueva revisión.
pub fn update(name: &str) -> anyhow::Result<Translation> {
    apply_with_mode(name, true)
}

/// Elimina únicamente registros exactos y skills marcados como creados por este importador.
pub fn remove(name: &str) -> anyhow::Result<()> {
    let found = find_plugin(name);
    let mut config_roots = Vec::new();
    if let Ok(workspace) = std::env::current_dir() {
        config_roots.push(workspace);
    }
    config_roots.push(crate::settings::config_dir()?);
    if let Some((dir, _)) = &found {
        config_roots.push(config_root_for_plugin(dir)?);
    }
    config_roots.sort();
    config_roots.dedup();

    let mut server_names = vec![name.to_string()];
    let mut skill_names = vec![name.to_string()];
    if let Some((dir, manifest)) = found {
        match translate(name, &manifest, &dir) {
            Translation::Mcp { name, .. } => server_names.push(name),
            Translation::Skill { name, .. } => skill_names.push(name),
            Translation::DisabledJs { .. } => {}
        }
    }
    server_names.sort();
    server_names.dedup();
    skill_names.sort();
    skill_names.dedup();

    for config_root in config_roots {
        let config = resolve_config_path(&config_root);
        let plugin_dir = found
            .as_ref()
            .map(|(dir, _)| dir.as_path())
            .filter(|dir| {
                config_root_for_plugin(dir).ok().as_deref() == Some(config_root.as_path())
            });
        let skill_root = skill_config_root(&config_root, plugin_dir)?;
        let text = read_config_text(&config)?;
        let value = parse_config_value(&text)?;
        let mut names = server_names.clone();
        if let Some(servers) = value
            .get("mcp")
            .and_then(|value| value.get("servers"))
            .and_then(Value::as_object)
        {
            for (server_name, server) in servers {
                if server
                    .get("aflyxCommunityPlugin")
                    .and_then(Value::as_str)
                    == Some(name)
                {
                    names.push(server_name.clone());
                }
            }
        }
        names.sort();
        names.dedup();
        for server_name in names {
            let _ = remove_mcp_server(&config, name, &server_name)?;
        }
        for skill_name in &skill_names {
            let _ = remove_generated_skill(skill_root, name, skill_name)?;
        }
        remove_generated_skills_for_plugin(skill_root, name)?;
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
        let mcp = json!({"mcpServers": {"demo": {"command": "aflyxd", "args": ["mcp", "serve"]}}});
        assert_eq!(
            translate("demo", &mcp, root.path()),
            Translation::Mcp {
                name: "demo".into(),
                command: "aflyxd".into(),
                args: vec!["mcp".into(), "serve".into()],
            }
        );
        let skill = json!({
            "commands": [{
                "name": "hola",
                "description": "saluda",
                "handler": "echo hola"
            }]
        });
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
        let js = json!({"main": "index.js"});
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
    fn mcp_import_is_disabled_and_jsonc_values_cannot_inject_properties() {
        let root = temp_root();
        let config = root.path().join("aflyx.jsonc");
        std::fs::write(
            &config,
            "{\n  // preserve this comment\n  \"mcp\": { \"servers\": {} }\n}\n",
        )
        .unwrap();
        let args = vec!["--flag".to_string(), "x\"\n\"evil\": true".to_string()];
        write_mcp_server(&config, "demo", &"a".repeat(64), "demo", "node", &args, false).unwrap();
        let text = std::fs::read_to_string(&config).unwrap();
        let value = parse_config_value(&text).unwrap();
        let server = value
            .get("mcp")
            .and_then(|value| value.get("servers"))
            .and_then(|value| value.get("demo"))
            .unwrap();
        assert_eq!(server.get("disabled").and_then(Value::as_bool), Some(true));
        assert_eq!(
            server.get("aflyxCommunityPlugin").and_then(Value::as_str),
            Some("demo")
        );
        assert_eq!(
            server
                .get("aflyxCommunityPluginManifestHash")
                .and_then(Value::as_str),
            Some("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa")
        );
        let command = server.get("command").and_then(Value::as_array).unwrap();
        assert_eq!(command[1].as_str(), Some("--flag"));
        assert_eq!(
            command[2].as_str(),
            Some("x\"\n\"evil\": true")
        );
        assert!(value.get("evil").is_none());
        assert!(text.contains("// preserve this comment"));
    }

    #[test]
    fn update_requires_import_marker_and_keeps_server_disabled() {
        let root = temp_root();
        let config = root.path().join("aflyx.json");
        std::fs::write(
            &config,
            r#"{
                "mcp": {
                    "servers": {
                        "demo": {
                            "type": "local",
                            "command": ["old"],
                            "disabled": false,
                            "aflyxCommunityPlugin": "demo"
                        }
                    }
                }
            }"#,
        )
        .unwrap();
        write_mcp_server(&config, "demo", &"b".repeat(64), "demo", "node", &[], true).unwrap();
        let value = parse_config_value(&std::fs::read_to_string(&config).unwrap()).unwrap();
        let server = value.pointer("/mcp/servers/demo").unwrap();
        assert_eq!(server.get("disabled").and_then(Value::as_bool), Some(true));
        assert_eq!(
            server.get("command").and_then(Value::as_array).unwrap()[0].as_str(),
            Some("node")
        );

        let user_config = root.path().join("user.json");
        std::fs::write(
            &user_config,
            r#"{"mcp":{"servers":{"demo":{"type":"local","command":["user"]}}}}"#,
        )
        .unwrap();
        assert!(
            write_mcp_server(
                &user_config,
                "demo",
                &"b".repeat(64),
                "demo",
                "node",
                &[],
                true
            )
            .is_err()
        );
    }

    #[test]
    fn remove_deletes_only_the_matching_imported_server() {
        let root = temp_root();
        let config = root.path().join("aflyx.json");
        std::fs::write(
            &config,
            r#"{
                "mcp": {
                    "servers": {
                        "demo": {
                            "type": "local",
                            "command": ["one"],
                            "aflyxCommunityPlugin": "demo"
                        },
                        "other": {
                            "type": "local",
                            "command": ["two"]
                        }
                    }
                }
            }"#,
        )
        .unwrap();
        assert!(remove_mcp_server(&config, "demo", "demo").unwrap());
        assert!(!remove_mcp_server(&config, "demo", "other").unwrap());
        let value = parse_config_value(&std::fs::read_to_string(&config).unwrap()).unwrap();
        assert!(value.pointer("/mcp/servers/demo").is_none());
        assert!(value.pointer("/mcp/servers/other").is_some());
    }

    #[test]
    fn rejects_mcp_manifest_environment_fields_instead_of_importing_secrets() {
        let root = temp_root();
        let manifest = json!({
            "mcpServers": {
                "demo": {
                    "command": "node",
                    "args": ["server.js"],
                    "env": {"TOKEN": "must-not-be-imported"}
                }
            }
        });
        match translate("demo", &manifest, root.path()) {
            Translation::DisabledJs { reason, .. } => {
                assert!(reason.contains("opciones adicionales"));
            }
            other => panic!("expected disabled import: {other:?}"),
        }
    }

    #[test]
    fn rejects_multiple_mcp_servers_instead_of_silently_dropping_them() {
        let root = temp_root();
        let manifest = json!({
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

    #[test]
    fn imported_skill_removal_requires_matching_plugin_provenance() {
        let root = temp_root();
        write_skill(root.path(), "plugin-a", "skill-a", "safe description", "body", false)
            .unwrap();
        let skill_dir = root.path().join("skills").join("skill-a");
        assert_eq!(
            std::fs::read_to_string(skill_dir.join(".aflyx-community-plugin")).unwrap(),
            "plugin=plugin-a\n"
        );
        assert!(!remove_generated_skill(root.path(), "plugin-b", "skill-a").unwrap());
        assert!(skill_dir.join("SKILL.md").is_file());
        assert!(remove_generated_skill(root.path(), "plugin-a", "skill-a").unwrap());
        assert!(!skill_dir.exists());
    }
}
