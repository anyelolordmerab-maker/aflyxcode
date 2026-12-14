#![allow(dead_code)] // Módulo usado por el bin CLI; el daemon solo lo enlaza.
//! Configuración de usuario por capas para la CLI `aflyx`.
//!
//! Precedencia: bundled < global < proyecto < entorno. Sin secretos en este archivo.

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    env, fs,
    io::Write,
    path::{Path, PathBuf},
};

pub const VERSION: u32 = 1;
pub const BUNDLED_THEMES: [&str; 63] = [
    "aura-dark",
    "aura-light",
    "ayu-dark",
    "ayu-light",
    "carbonfox-dark",
    "carbonfox-light",
    "catppuccin-dark",
    "catppuccin-light",
    "catppuccin-frappe-dark",
    "catppuccin-frappe-light",
    "catppuccin-macchiato-dark",
    "catppuccin-macchiato-light",
    "cobalt2-dark",
    "cobalt2-light",
    "cursor-dark",
    "cursor-light",
    "dracula-dark",
    "dracula-light",
    "everforest-dark",
    "everforest-light",
    "flexoki-dark",
    "flexoki-light",
    "github-dark",
    "github-light",
    "gruvbox-dark",
    "gruvbox-light",
    "kanagawa-dark",
    "kanagawa-light",
    "lucent-orng-dark",
    "lucent-orng-light",
    "material-dark",
    "material-light",
    "matrix-dark",
    "matrix-light",
    "mercury-dark",
    "mercury-light",
    "monokai-dark",
    "monokai-light",
    "nightowl-dark",
    "nightowl-light",
    "nord-dark",
    "nord-light",
    "one-dark-dark",
    "one-dark-light",
    "opencode-dark",
    "opencode-light",
    "orng-dark",
    "orng-light",
    "osaka-jade-dark",
    "osaka-jade-light",
    "palenight-dark",
    "palenight-light",
    "rosepine-dark",
    "rosepine-light",
    "solarized-dark",
    "solarized-light",
    "synthwave84-dark",
    "synthwave84-light",
    "tokyonight-dark",
    "tokyonight-light",
    "vercel-dark",
    "vercel-light",
    "vesper-dark",
];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Settings {
    #[serde(default = "default_version")]
    pub version: u32,
    #[serde(default)]
    pub ui: UiSettings,
    #[serde(default)]
    pub output: OutputSettings,
    #[serde(default)]
    pub keybinds: BTreeMap<String, String>,
    /// Valores genéricos de ajustes (claves con punto); retrocompatible.
    #[serde(default)]
    pub values: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct UiSettings {
    #[serde(default = "default_theme")]
    pub theme: String,
    #[serde(default = "default_true")]
    pub color: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct OutputSettings {
    #[serde(default = "default_format")]
    pub format: String,
}

fn default_version() -> u32 {
    VERSION
}
fn default_theme() -> String {
    "aflyx-dark".to_string()
}
fn default_true() -> bool {
    true
}
fn default_format() -> String {
    "text".to_string()
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            version: VERSION,
            ui: UiSettings {
                theme: default_theme(),
                color: true,
            },
            output: OutputSettings {
                format: default_format(),
            },
            keybinds: BTreeMap::new(),
            values: BTreeMap::new(),
        }
    }
}

/// Directorio de configuración: `AFLYX_CONFIG_DIR` > `XDG_CONFIG_HOME/aflyx` > `~/.config/aflyx`.
pub fn config_dir() -> Result<PathBuf> {
    if let Ok(dir) = env::var("AFLYX_CONFIG_DIR") {
        return Ok(PathBuf::from(dir));
    }
    if let Ok(xdg) = env::var("XDG_CONFIG_HOME") {
        return Ok(PathBuf::from(xdg).join("aflyx"));
    }
    let home = env::var("HOME")
        .or_else(|_| env::var("USERPROFILE"))
        .context("HOME/USERPROFILE no está definido; usa AFLYX_CONFIG_DIR")?;
    Ok(PathBuf::from(home).join(".config").join("aflyx"))
}

pub fn path() -> Result<PathBuf> {
    Ok(config_dir()?.join("settings.toml"))
}

pub fn project_path() -> PathBuf {
    PathBuf::from(".aflyx").join("settings.toml")
}

fn read_toml(path: &Path) -> Result<Option<toml::Value>> {
    if !path.exists() {
        return Ok(None);
    }
    let text = fs::read_to_string(path).with_context(|| format!("leyendo {}", path.display()))?;
    if text.trim().is_empty() {
        return Ok(None);
    }
    let value: toml::Value =
        toml::from_str(&text).with_context(|| format!("TOML inválido en {}", path.display()))?;
    Ok(Some(value))
}

/// Aplica un TOML a los ajustes y registra la fuente de cada clave.
pub fn apply_toml(
    settings: &mut Settings,
    value: &toml::Value,
    source: &str,
    sources: &mut BTreeMap<String, String>,
) -> Result<()> {
    if let Some(table) = value.as_table() {
        if let Some(ui) = table.get("ui").and_then(|v| v.as_table()) {
            if let Some(theme) = ui.get("theme").and_then(|v| v.as_str()) {
                settings.ui.theme = theme.to_string();
                sources.insert("ui.theme".into(), source.into());
            }
            if let Some(color) = ui.get("color").and_then(|v| v.as_bool()) {
                settings.ui.color = color;
                sources.insert("ui.color".into(), source.into());
            }
        }
        if let Some(output) = table.get("output").and_then(|v| v.as_table()) {
            if let Some(format) = output.get("format").and_then(|v| v.as_str()) {
                settings.output.format = format.to_string();
                sources.insert("output.format".into(), source.into());
            }
        }
        if let Some(binds) = table.get("keybinds").and_then(|v| v.as_table()) {
            let mut flat = BTreeMap::new();
            collect_strings(binds, "", &mut flat);
            for (key, val) in flat {
                settings.keybinds.insert(key.clone(), val.clone());
                sources.insert(format!("keybinds.{key}"), source.to_string());
            }
        }
    }
    Ok(())
}

/// Aplana claves TOML con puntos (`keybinds.app.exit` -> `app.exit`).
fn collect_strings(table: &toml::value::Table, prefix: &str, out: &mut BTreeMap<String, String>) {
    for (key, value) in table {
        let full = if prefix.is_empty() {
            key.clone()
        } else {
            format!("{prefix}.{key}")
        };
        match value {
            toml::Value::String(s) => {
                out.insert(full, s.clone());
            }
            toml::Value::Table(nested) => collect_strings(nested, &full, out),
            _ => {}
        }
    }
}

/// Carga los ajustes efectivos y la fuente de cada valor.
pub fn load() -> Result<(Settings, BTreeMap<String, String>)> {
    let mut settings = Settings::default();
    let mut sources = BTreeMap::new();
    sources.insert("ui.theme".into(), "bundled".into());
    sources.insert("ui.color".into(), "bundled".into());
    sources.insert("output.format".into(), "bundled".into());

    let global = path()?;
    if let Some(value) = read_toml(&global)? {
        apply_toml(
            &mut settings,
            &value,
            &format!("global:{}", global.display()),
            &mut sources,
        )?;
    }
    let project = project_path();
    if let Some(value) = read_toml(&project)? {
        apply_toml(
            &mut settings,
            &value,
            &format!("project:{}", project.display()),
            &mut sources,
        )?;
    }
    if let Ok(theme) = env::var("AFLYX_THEME") {
        settings.ui.theme = theme;
        sources.insert("ui.theme".into(), "env:AFLYX_THEME".into());
    }
    if let Ok(format) = env::var("AFLYX_FORMAT") {
        settings.output.format = format;
        sources.insert("output.format".into(), "env:AFLYX_FORMAT".into());
    }
    validate(&settings)?;
    Ok((settings, sources))
}

pub fn validate(settings: &Settings) -> Result<()> {
    if settings.ui.theme.trim().is_empty() {
        bail!("ui.theme no puede estar vacío");
    }
    if !matches!(settings.output.format.as_str(), "text" | "json") {
        bail!("output.format debe ser 'text' o 'json'");
    }
    for (action, key) in &settings.keybinds {
        if action.trim().is_empty() || key.trim().is_empty() {
            bail!("keybinds: acción y tecla no pueden estar vacías");
        }
        if key.chars().any(|c| c.is_control()) {
            bail!("keybinds[{action}]: la tecla no puede contener caracteres de control");
        }
    }
    Ok(())
}

/// Directorios donde se buscan temas JSON (global y de proyecto).
pub fn theme_dirs() -> Result<Vec<PathBuf>> {
    Ok(vec![
        config_dir()?.join("themes"),
        PathBuf::from(".aflyx/themes"),
    ])
}

pub fn theme_exists(name: &str) -> Result<bool> {
    if BUNDLED_THEMES.contains(&name) {
        return Ok(true);
    }
    for dir in theme_dirs()? {
        let file = dir.join(format!("{name}.json"));
        if file.exists() {
            let text = fs::read_to_string(&file)
                .with_context(|| format!("leyendo tema {}", file.display()))?;
            let value: serde_json::Value = serde_json::from_str(&text)
                .with_context(|| format!("JSON inválido en {}", file.display()))?;
            if !value.is_object() {
                bail!("el tema {} debe ser un objeto JSON", file.display());
            }
            return Ok(true);
        }
    }
    Ok(false)
}

pub fn list_themes() -> Result<Vec<String>> {
    let mut themes: Vec<String> = BUNDLED_THEMES.iter().map(|s| s.to_string()).collect();
    for dir in theme_dirs()? {
        if let Ok(entries) = fs::read_dir(dir) {
            for entry in entries.flatten() {
                let p = entry.path();
                if p.extension().and_then(|e| e.to_str()) == Some("json") {
                    if let Some(stem) = p.file_stem().and_then(|s| s.to_str()) {
                        themes.push(stem.to_string());
                    }
                }
            }
        }
    }
    themes.sort();
    themes.dedup();
    Ok(themes)
}

/// Escritura atómica y con permisos 0600 en Unix.
pub fn save(settings: &Settings) -> Result<PathBuf> {
    validate(settings)?;
    let target = path()?;
    let dir = target
        .parent()
        .context("la ruta de configuración no tiene directorio padre")?;
    fs::create_dir_all(dir).with_context(|| format!("creando {}", dir.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(dir, fs::Permissions::from_mode(0o700))?;
    }
    let text = toml::to_string_pretty(settings).context("serializando settings")?;
    let tmp = target.with_extension("toml.tmp");
    {
        let mut options = fs::OpenOptions::new();
        options.create(true).truncate(true).write(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut file = options
            .open(&tmp)
            .with_context(|| format!("creando {}", tmp.display()))?;
        file.write_all(text.as_bytes())?;
        file.flush()?;
    }
    fs::rename(&tmp, &target)
        .with_context(|| format!("moviendo {} a {}", tmp.display(), target.display()))?;
    Ok(target)
}

/// Asigna una clave y devuelve la ruta escrita.
pub fn set(key: &str, value: &str) -> Result<PathBuf> {
    let (mut settings, _) = load()?;
    match key {
        "ui.theme" => {
            if !theme_exists(value)? {
                let available = list_themes()?.join(", ");
                bail!("tema '{value}' no encontrado. Disponibles: {available}");
            }
            settings.ui.theme = value.to_string();
        }
        "ui.color" => {
            settings.ui.color = match value {
                "true" | "1" | "yes" => true,
                "false" | "0" | "no" => false,
                _ => bail!("ui.color debe ser true/false"),
            };
        }
        "output.format" => {
            if !matches!(value, "text" | "json") {
                bail!("output.format debe ser 'text' o 'json'");
            }
            settings.output.format = value.to_string();
        }
        _ if key.starts_with("keybinds.") => {
            let action = key.trim_start_matches("keybinds.").to_string();
            if action.is_empty() {
                bail!("keybinds requiere una acción, p. ej. keybinds.app.exit");
            }
            settings.keybinds.insert(action, value.to_string());
        }
        _ if key.contains('.')
            && key
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "._-".contains(c)) =>
        {
            settings.values.insert(key.to_string(), value.to_string());
        }
        _ => bail!(
            "clave desconocida: {key} (usa ui.theme, ui.color, output.format o keybinds.<acción>)"
        ),
    }
    save(&settings)
}

/// Cambia el tema activo.
pub fn set_theme(name: &str) -> Result<PathBuf> {
    set("ui.theme", name)
}

pub fn show(with_sources: bool, json: bool) -> Result<()> {
    let (settings, sources) = load()?;
    if json {
        let mut value = serde_json::to_value(&settings)?;
        if with_sources {
            value["sources"] = serde_json::to_value(&sources)?;
        }
        println!("{}", serde_json::to_string_pretty(&value)?);
        return Ok(());
    }
    println!("settings: {}", path()?.display());
    for (key, source) in &sources {
        if with_sources {
            println!("{key:<28} {source}");
        }
    }
    println!("ui.theme = {}", settings.ui.theme);
    println!("ui.color = {}", settings.ui.color);
    println!("output.format = {}", settings.output.format);
    for (action, key) in &settings.keybinds {
        println!("keybinds.{action} = {key}");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_valid() {
        let settings = Settings::default();
        validate(&settings).expect("los defaults son válidos");
        assert_eq!(settings.ui.theme, "aflyx-dark");
    }

    #[test]
    fn apply_toml_registers_source() {
        let value: toml::Value = toml::from_str(
            "[ui]\ntheme = 'nord'\n\n[output]\nformat = 'json'\n\n[keybinds]\napp.exit = 'ctrl+q'\n",
        )
        .expect("TOML válido");
        let mut settings = Settings::default();
        let mut sources = BTreeMap::new();
        apply_toml(&mut settings, &value, "test", &mut sources).expect("aplicar");
        assert_eq!(settings.ui.theme, "nord");
        assert_eq!(settings.output.format, "json");
        assert_eq!(
            settings.keybinds.get("app.exit").map(String::as_str),
            Some("ctrl+q")
        );
        assert_eq!(sources.get("ui.theme").map(String::as_str), Some("test"));
    }

    #[test]
    fn project_overrides_global() {
        let mut settings = Settings::default();
        let mut sources = BTreeMap::new();
        let global: toml::Value = toml::from_str("[ui]\ntheme = 'solarized'").expect("TOML");
        let project: toml::Value = toml::from_str("[ui]\ntheme = 'nord'").expect("TOML");
        apply_toml(&mut settings, &global, "global", &mut sources).expect("global");
        apply_toml(&mut settings, &project, "project", &mut sources).expect("project");
        assert_eq!(settings.ui.theme, "nord");
        assert_eq!(sources.get("ui.theme").map(String::as_str), Some("project"));
    }

    #[test]
    fn invalid_format_rejected() {
        let mut settings = Settings::default();
        settings.output.format = "yaml".into();
        assert!(validate(&settings).is_err());
    }
}
