//! API interna de herramientas para TUI y servidor.
//!
//! Todas las funciones devuelven texto o JSON; nunca escriben en stdout, para
//! que la TUI y el daemon puedan integrar traductor, reverse, plantillas y diff.

use anyhow::{bail, Context, Result};
use serde_json::{json, Value};
use std::path::PathBuf;

use super::{diffview, port, reverse, scaffold, templates};

pub fn port_plan(path: &str, json_output: bool) -> Result<String> {
    let command = port::PortCmd::new(PathBuf::from(path), None, Vec::new(), false, json_output);
    let lookup = std::env::var_os("PATH").unwrap_or_default();
    command.render(&lookup)
}

pub fn reverse_file(path: &str) -> Result<Value> {
    let command = reverse::ReverseCmd::new(PathBuf::from(path), true);
    let analysis = command.analyze()?;
    serde_json::to_value(analysis).context("serializando análisis")
}

pub fn diff(commit: Option<&str>, hunk: Option<usize>, side_by_side: bool) -> Result<String> {
    let args = if let Some(commit) = commit {
        vec![
            "show".to_string(),
            "--format=fuller".to_string(),
            "--no-color".to_string(),
            commit.to_string(),
        ]
    } else {
        vec![
            "diff".to_string(),
            "--no-color".to_string(),
            "HEAD".to_string(),
        ]
    };
    let output = std::process::Command::new("git")
        .args(&args)
        .output()
        .context("ejecutando git")?;
    if !output.status.success() {
        bail!("git falló: {}", String::from_utf8_lossy(&output.stderr));
    }
    let parsed = diffview::parse_diff(&String::from_utf8_lossy(&output.stdout));
    let mut buffer = Vec::new();
    if side_by_side {
        diffview::render_side_by_side(&mut buffer, &parsed, hunk, 100)?;
    } else {
        diffview::render_unified_sized(&mut buffer, &parsed, hunk, 100)?;
    }
    Ok(String::from_utf8_lossy(&buffer).to_string())
}

pub fn template_new(name: &str, template: &str) -> Result<String> {
    templates::NewCmd::run(name, template)?;
    Ok(format!("plantilla '{template}' creada como '{name}'"))
}

pub fn plugin_new(name: &str, transport: &str) -> Result<String> {
    let dir = scaffold::PluginsCmd::create(name, transport, false)?;
    Ok(dir.display().to_string())
}

pub fn skill_new(name: &str) -> Result<String> {
    let dir = scaffold::SkillsCmd::create(name, false)?;
    Ok(dir.display().to_string())
}

pub fn capabilities() -> Value {
    json!({
        "port": true,
        "reverse": true,
        "diff": true,
        "templates": ["cli","api","daemon","mcp","tui"],
        "code_mode": true,
        "runtime": "rust"
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::OsStr;

    #[test]
    fn capabilities_son_reales() {
        let value = capabilities();
        assert_eq!(value["runtime"], "rust");
        assert_eq!(value["templates"].as_array().map(Vec::len), Some(5));
    }

    #[test]
    fn reverse_devuelve_json_valido_para_binario() {
        let path = std::env::current_exe().expect("exe");
        let value = reverse_file(path.to_string_lossy().as_ref()).expect("analizar");
        assert!(value.get("kind").is_some());
        assert!(value.get("size_bytes").is_some());
    }

    #[test]
    fn port_sin_herramienta_da_error_accionable() {
        let lookup: &OsStr = OsStr::new("");
        let command = port::PortCmd::new(PathBuf::from("."), None, Vec::new(), false, false);
        assert!(command.render(lookup).is_err());
    }
}
