//! Puente Rust para plugins de la comunidad (manifiestos JSON; incluye formatos legados compatibles).
//!
//! Los plugins se leen como datos (manifiestos JSON) y se convierten en
//! configuración nativa: servidores MCP o skills SCL ejecutadas por `sh`.
//! Nunca se ejecuta código JavaScript en el producto; si un plugin lo exige,
//! se devuelve un error accionable y se registra deshabilitado.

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
        roots.push(dir.join("opencode/plugin")); // alias oculto de lectura
    }
    if let Ok(home) = std::env::var("HOME") {
        let home = PathBuf::from(home);
        for suffix in [
            ".config/aflyx/plugins",
            ".config/opencode/plugin", // alias oculto de lectura
            ".claude/plugins",
            ".hermes/plugins",
        ] {
            roots.push(home.join(suffix));
        }
    }
    roots.push(PathBuf::from(".aflyx/plugins"));
    roots.push(PathBuf::from(".opencode/plugin")); // alias oculto de lectura
    roots
}

/// Nombres declarados en `aflyx.json` del proyecto (plugins de comunidad).
/// Lee también `opencode.json` como alias oculto de compatibilidad.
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

/// Busca el directorio y el manifiesto de un plugin por nombre.
pub fn find_plugin(name: &str) -> Option<(PathBuf, Value)> {
    for root in roots() {
        let Ok(entries) = std::fs::read_dir(&root) else {
            continue;
        };
        for entry in entries.flatten() {
            if !entry.path().is_dir() {
                continue;
            }
            for manifest_name in ["plugin.json", "package.json", ".claude-plugin/plugin.json"] {
                let manifest = entry.path().join(manifest_name);
                let Ok(text) = std::fs::read_to_string(&manifest) else {
                    continue;
                };
                let Ok(value) = serde_json::from_str::<Value>(&text) else {
                    continue;
                };
                let declared = value
                    .get("name")
                    .and_then(Value::as_str)
                    .unwrap_or_default();
                if declared == name || entry.file_name() == name {
                    return Some((entry.path(), value));
                }
            }
        }
    }
    None
}

/// Convierte un manifiesto en configuración nativa Rust.
pub fn translate(name: &str, manifest: &Value, dir: &Path) -> Translation {
    if let Some(servers) = manifest.get("mcpServers").and_then(Value::as_object) {
        if let Some((server_name, spec)) = servers.iter().next() {
            let command = spec
                .get("command")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let args = spec
                .get("args")
                .and_then(Value::as_array)
                .map(|values| {
                    values
                        .iter()
                        .filter_map(Value::as_str)
                        .map(str::to_string)
                        .collect()
                })
                .unwrap_or_default();
            if !command.is_empty() {
                return Translation::Mcp {
                    name: server_name.clone(),
                    command,
                    args,
                };
            }
        }
    }
    if let Some(commands) = manifest.get("commands").and_then(Value::as_array) {
        if let Some(command) = commands.first() {
            let command_name = command.get("name").and_then(Value::as_str).unwrap_or(name);
            let handler = command.get("handler").and_then(Value::as_str).unwrap_or("");
            let description = command
                .get("description")
                .and_then(Value::as_str)
                .unwrap_or("plugin de la comunidad");
            if !handler.is_empty() && !handler.ends_with(".js") && !handler.ends_with(".ts") {
                return Translation::Skill {
                    name: command_name.to_string(),
                    description: description.to_string(),
                    handler: handler.to_string(),
                };
            }
        }
    }
    let main = manifest.get("main").and_then(Value::as_str).unwrap_or("");
    if main.ends_with(".js") || main.ends_with(".ts") || main.ends_with(".mjs") {
        return Translation::DisabledJs {
            name: name.to_string(),
            reason: format!(
                "{} necesita runtime JS; en Termux se registra deshabilitado. Instala Bun o usa un skill SCL equivalente.",
                dir.display()
            ),
        };
    }
    Translation::DisabledJs {
        name: name.to_string(),
        reason: format!("{} no declara MCP ni comandos traducibles", dir.display()),
    }
}

/// Escribe la traducción en la configuración nativa (`aflyx.toml` / SCL).
pub fn apply(name: &str) -> anyhow::Result<Translation> {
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
            let mut text = std::fs::read_to_string(&config).unwrap_or_default();
            if !text.contains(&format!("name = \"{name}\"")) {
                text.push_str(&format!(
                    "\n[[mcp_servers]]\nname = \"{name}\"\ntransport = \"stdio\"\ncommand = \"{}\"\nargs = [{}]\nenabled = true\n",
                    command,
                    args.iter()
                        .map(|arg| format!("\"{}\"", arg.replace('"', "\\\"")))
                        .collect::<Vec<_>>()
                        .join(", ")
                ));
                std::fs::write(&config, text)?;
            }
        }
        Translation::Skill {
            name,
            description,
            handler,
        } => {
            let dir = crate::settings::config_dir()?.join("skills").join(name);
            std::fs::create_dir_all(&dir)?;
            std::fs::write(
                dir.join("SKILL.md"),
                format!(
                    "---\nname: {name}\ndescription: {description}\n---\n\n# {name}\n\n{handler}\n"
                ),
            )?;
        }
        Translation::DisabledJs { .. } => {}
    }
    Ok(translation)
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
                assert!(reason.contains("runtime JS"));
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
}
