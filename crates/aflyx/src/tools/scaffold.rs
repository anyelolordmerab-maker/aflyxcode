//! Creador y listado de plugins/skills locales (Creator mode, en Rust puro).
//!
//! Los plugins son datos: `plugin.toml` + entrypoint relativo. Nunca se hace
//! `dlopen` de código nativo; el entrypoint se ejecuta como servidor MCP stdio.

use anyhow::{bail, Context, Result};
use std::{fs, path::PathBuf};

const MANIFEST: &str = "plugin.toml";

fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 64
        && name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        && !name.starts_with('-')
        && !name.ends_with('-')
        && !name.contains("--")
}

fn plugins_root(project: bool) -> Result<PathBuf> {
    if project {
        return Ok(PathBuf::from(".aflyx/plugins"));
    }
    if let Ok(dir) = std::env::var("AFLYX_PLUGINS_DIR") {
        return Ok(PathBuf::from(dir));
    }
    Ok(crate::settings::config_dir()?.join("plugins"))
}

fn skills_root(project: bool) -> Result<PathBuf> {
    if project {
        return Ok(PathBuf::from(".aflyx/skills"));
    }
    if let Ok(dir) = std::env::var("AFLYX_SKILLS_DIR") {
        return Ok(PathBuf::from(dir));
    }
    Ok(crate::settings::config_dir()?.join("skills"))
}

pub struct PluginsCmd;

impl PluginsCmd {
    pub fn list() -> Result<()> {
        for root in [plugins_root(true)?, plugins_root(false)?] {
            if !root.exists() {
                continue;
            }
            println!("{}", root.display());
            for entry in fs::read_dir(&root)?.flatten() {
                let manifest = entry.path().join(MANIFEST);
                if manifest.is_file() {
                    let text = fs::read_to_string(&manifest)?;
                    let value: toml::Value = toml::from_str(&text)
                        .with_context(|| format!("TOML inválido en {}", manifest.display()))?;
                    println!(
                        "  {} v{} [{}] {}",
                        value.get("id").and_then(|v| v.as_str()).unwrap_or("?"),
                        value.get("version").and_then(|v| v.as_str()).unwrap_or("?"),
                        value
                            .get("transport")
                            .and_then(|v| v.as_str())
                            .unwrap_or("mcp_stdio"),
                        value
                            .get("description")
                            .and_then(|v| v.as_str())
                            .unwrap_or("")
                    );
                }
            }
        }
        Ok(())
    }

    pub fn create(name: &str, transport: &str, project: bool) -> Result<PathBuf> {
        if !valid_name(name) {
            bail!("nombre inválido: usa minúsculas, dígitos y guiones (p. ej. mi-plugin)");
        }
        if !matches!(transport, "mcp_stdio" | "http_loopback") {
            bail!("transport debe ser mcp_stdio o http_loopback");
        }
        Self::new_in(&plugins_root(project)?, name, transport)
    }

    pub fn new_in(root: &std::path::Path, name: &str, transport: &str) -> Result<PathBuf> {
        if !valid_name(name) {
            bail!("nombre inválido: usa minúsculas, dígitos y guiones (p. ej. mi-plugin)");
        }
        if !matches!(transport, "mcp_stdio" | "http_loopback") {
            bail!("transport debe ser mcp_stdio o http_loopback");
        }
        let dir = root.join(name);
        if dir.exists() {
            bail!("{} ya existe", dir.display());
        }
        fs::create_dir_all(&dir)?;
        let manifest = format!(
            "id = \"{name}\"\nversion = \"0.1.0\"\ndescription = \"Plugin {name} de AflyxCode\"\nentrypoint = \"plugin.sh\"\ntransport = \"{transport}\"\ncapabilities = []\npermissions = []\n"
        );
        fs::write(dir.join(MANIFEST), manifest)?;
        let entrypoint = dir.join("plugin.sh");
        fs::write(
            &entrypoint,
            "#!/usr/bin/env sh\n# Servidor MCP de ejemplo sobre stdio (JSON-RPC).\n# Sustituye este stub por tu implementación (Rust, shell, Python...).\nwhile IFS= read -r line; do\n  case \"$line\" in\n    *'\"method\":\"initialize\"'*) echo '{\"jsonrpc\":\"2.0\",\"id\":1,\"result\":{\"protocolVersion\":\"2025-06-18\",\"capabilities\":{},\"serverInfo\":{\"name\":\"PLUGIN\",\"version\":\"0.1.0\"}}}' ;;\n    *) echo '{\"jsonrpc\":\"2.0\",\"id\":null,\"error\":{\"code\":-32601,\"message\":\"not implemented\"}}' ;;\n  esac\ndone\n",
        )?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mut permissions = fs::metadata(&entrypoint)?.permissions();
            permissions.set_mode(0o755);
            fs::set_permissions(&entrypoint, permissions)?;
        }
        fs::write(
            dir.join("README.md"),
            format!(
                "# {name}\n\nPlugin local de AflyxCode.\n\n- `plugin.toml`: manifiesto validado (id, versión, entrypoint relativo, transporte, capacidades y permisos).\n- `plugin.sh`: servidor MCP stdio de ejemplo; cámbialo por tu implementación.\n\nListado: `aflyx plugins list`.\n"
            ),
        )?;
        Ok(dir)
    }
}

pub struct SkillsCmd;

impl SkillsCmd {
    pub fn list() -> Result<()> {
        for root in [skills_root(true)?, skills_root(false)?] {
            if !root.exists() {
                continue;
            }
            println!("{}", root.display());
            for entry in fs::read_dir(&root)?.flatten() {
                if entry.path().join("SKILL.md").is_file() {
                    println!("  {}", entry.file_name().to_string_lossy());
                }
            }
        }
        Ok(())
    }

    pub fn create(name: &str, project: bool) -> Result<PathBuf> {
        if !valid_name(name) {
            bail!("nombre inválido: minúsculas, dígitos y guiones (reglas de Agent Skills)");
        }
        let dir = skills_root(project)?.join(name);
        if dir.exists() {
            bail!("{} ya existe", dir.display());
        }
        fs::create_dir_all(dir.join("references"))?;
        fs::write(
            dir.join("SKILL.md"),
            format!(
                "---\nname: {name}\ndescription: Describe qué hace esta skill y cuándo usarla.\n---\n\n# {name}\n\n## Cuándo usarla\n\n- Cuando la tarea pida ...\n\n## Cómo\n\n1. Lee `references/notas.md` si necesitas detalles.\n2. Haz el trabajo y verifica el resultado.\n"
            ),
        )?;
        fs::write(
            dir.join("references").join("notas.md"),
            "# Notas\n\nDetalles de apoyo de la skill (se leen bajo demanda).\n",
        )?;
        Ok(dir)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rechaza_nombres_invalidos() {
        assert!(!valid_name("Con Mayúsculas"));
        assert!(!valid_name("-inicio"));
        assert!(!valid_name("a--b"));
        assert!(valid_name("mi-plugin-2"));
    }

    #[test]
    fn crea_plugin_valido_en_directorio_temporal() -> Result<()> {
        use std::path::{Component, Path};
        let root = std::env::temp_dir().join(format!("aflyx-plugin-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let dir = PluginsCmd::new_in(&root, "demo-plugin", "mcp_stdio")?;
        let manifest = fs::read_to_string(dir.join(MANIFEST))?;
        let value: toml::Value = toml::from_str(&manifest)?;
        assert_eq!(
            value.get("id").and_then(|v| v.as_str()),
            Some("demo-plugin")
        );
        let entrypoint = value
            .get("entrypoint")
            .and_then(|v| v.as_str())
            .expect("entrypoint");
        let path = Path::new(entrypoint);
        assert!(path.components().all(|c| matches!(c, Component::Normal(_))));
        assert!(dir.join(entrypoint).is_file());
        let _ = fs::remove_dir_all(&root);
        Ok(())
    }
}
