//! `aflyx new`: crea proyectos pequeños a partir de plantillas embebidas.
//!
//! Las plantillas viven en `assets/templates/` y se incluyen en el binario con
//! `include_str!`, de modo que el comando funciona sin red.

use std::{
    fs::{self, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
    process::Command,
};

use anyhow::Result;
use thiserror::Error;

/// Plantillas disponibles, en el orden en que se muestran al usuario.
#[allow(dead_code)] // Expuesto como catálogo público para la CLI y documentación de plantillas.
pub const TEMPLATE_NAMES: [&str; 5] = ["cli", "api", "daemon", "mcp", "tui"];

const CLI_CARGO: &str = include_str!("../../assets/templates/cli/Cargo.toml");
const CLI_MAIN: &str = include_str!("../../assets/templates/cli/src/main.rs");
const CLI_GITIGNORE: &str = include_str!("../../assets/templates/cli/.gitignore");
const CLI_README: &str = include_str!("../../assets/templates/cli/README.md");
const CLI_SMOKE: &str = include_str!("../../assets/templates/cli/tests/smoke.rs");

const API_CARGO: &str = include_str!("../../assets/templates/api/Cargo.toml");
const API_MAIN: &str = include_str!("../../assets/templates/api/src/main.rs");
const API_GITIGNORE: &str = include_str!("../../assets/templates/api/.gitignore");
const API_README: &str = include_str!("../../assets/templates/api/README.md");
const API_SMOKE: &str = include_str!("../../assets/templates/api/tests/smoke.rs");

const DAEMON_CARGO: &str = include_str!("../../assets/templates/daemon/Cargo.toml");
const DAEMON_MAIN: &str = include_str!("../../assets/templates/daemon/src/main.rs");
const DAEMON_GITIGNORE: &str = include_str!("../../assets/templates/daemon/.gitignore");
const DAEMON_README: &str = include_str!("../../assets/templates/daemon/README.md");
const DAEMON_SMOKE: &str = include_str!("../../assets/templates/daemon/tests/smoke.rs");

const MCP_CARGO: &str = include_str!("../../assets/templates/mcp/Cargo.toml");
const MCP_MAIN: &str = include_str!("../../assets/templates/mcp/src/main.rs");
const MCP_GITIGNORE: &str = include_str!("../../assets/templates/mcp/.gitignore");
const MCP_README: &str = include_str!("../../assets/templates/mcp/README.md");
const MCP_SMOKE: &str = include_str!("../../assets/templates/mcp/tests/smoke.rs");

const TUI_CARGO: &str = include_str!("../../assets/templates/tui/Cargo.toml");
const TUI_MAIN: &str = include_str!("../../assets/templates/tui/src/main.rs");
const TUI_GITIGNORE: &str = include_str!("../../assets/templates/tui/.gitignore");
const TUI_README: &str = include_str!("../../assets/templates/tui/README.md");
const TUI_SMOKE: &str = include_str!("../../assets/templates/tui/tests/smoke.rs");

#[derive(Debug, Error)]
pub enum TemplateError {
    #[error("plantilla desconocida `{0}`; usa una de: cli, api, daemon, mcp, tui")]
    UnknownTemplate(String),
    #[error(
        "nombre de proyecto inválido `{0}`: usa letras, dígitos, `-` o `_`, y empieza por letra o `_`"
    )]
    InvalidName(String),
    #[error(
        "ya existe `{0}`; elige otro nombre o elimina ese directorio (no se sobrescribe nada)"
    )]
    AlreadyExists(PathBuf),
    #[error("el archivo `{0}` ya existe; no se sobrescriben proyectos existentes")]
    FileExists(PathBuf),
    #[error("la ruta `{0}` no es un directorio utilizable como base")]
    BadBaseDir(PathBuf),
    #[error("error de E/S en `{path}`: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("el test de humo falló en `{0}`: {1}")]
    SmokeFailed(PathBuf, String),
}

/// Comando `new`. `run` mantiene la firma pública usada por el CLI y delega la
/// creación (que devuelve la ruta) en [`NewCmd::create`].
#[derive(Debug, Clone, Copy)]
pub struct NewCmd;

impl NewCmd {
    /// Crea el proyecto en el directorio de trabajo y ejecuta su test de humo.
    pub fn run(name: &str, template: &str) -> Result<()> {
        let base = std::env::current_dir().map_err(|source| TemplateError::Io {
            path: PathBuf::from("."),
            source,
        })?;
        let created = Self::create(name, template, &base)?;
        println!("Proyecto `{name}` creado en {}", created.display());
        Ok(())
    }

    /// Crea el proyecto, ejecuta el test de humo sin red y devuelve la ruta creada.
    pub fn create(name: &str, template: &str, base: &Path) -> Result<PathBuf> {
        Self::create_inner(name, template, base, true)
    }

    fn create_inner(name: &str, template: &str, base: &Path, smoke: bool) -> Result<PathBuf> {
        validate_name(name)?;
        let files = files_for(template)?;
        if !base.is_dir() {
            return Err(TemplateError::BadBaseDir(base.to_path_buf()).into());
        }

        let dir = base.join(name);
        if dir.exists() {
            let entries = fs::read_dir(&dir).map_err(|source| TemplateError::Io {
                path: dir.clone(),
                source,
            })?;
            if !dir.is_dir() || entries.count() > 0 {
                return Err(TemplateError::AlreadyExists(dir).into());
            }
        }
        fs::create_dir_all(&dir).map_err(|source| TemplateError::Io {
            path: dir.clone(),
            source,
        })?;

        let mut written: Vec<PathBuf> = Vec::new();
        for (relative, source) in files {
            let destination = dir.join(relative);
            if let Some(parent) = destination.parent() {
                fs::create_dir_all(parent).map_err(|source| TemplateError::Io {
                    path: parent.to_path_buf(),
                    source,
                })?;
            }
            let mut file = match OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&destination)
            {
                Ok(file) => file,
                Err(source) if source.kind() == std::io::ErrorKind::AlreadyExists => {
                    cleanup(&written, &dir);
                    return Err(TemplateError::FileExists(destination).into());
                }
                Err(source) => {
                    cleanup(&written, &dir);
                    return Err(TemplateError::Io {
                        path: destination,
                        source,
                    }
                    .into());
                }
            };
            if let Err(source) = file.write_all(render(source, name).as_bytes()) {
                cleanup(&written, &dir);
                return Err(TemplateError::Io {
                    path: destination,
                    source,
                }
                .into());
            }
            written.push(destination);
        }

        if smoke {
            if let Err(error) = smoke_test(&dir) {
                cleanup(&written, &dir);
                return Err(error.into());
            }
        }
        Ok(dir)
    }
}

/// Sustituye todas las apariciones de `{{name}}` por el nombre del proyecto.
pub fn render(source: &str, name: &str) -> String {
    source.replace("{{name}}", name)
}

fn validate_name(name: &str) -> Result<(), TemplateError> {
    let first = name.chars().next();
    let valid = name.len() <= 64
        && first.is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    if valid {
        Ok(())
    } else {
        Err(TemplateError::InvalidName(name.to_string()))
    }
}

fn files_for(template: &str) -> Result<[(&'static str, &'static str); 5], TemplateError> {
    let files = match template {
        "cli" => [
            ("Cargo.toml", CLI_CARGO),
            ("src/main.rs", CLI_MAIN),
            (".gitignore", CLI_GITIGNORE),
            ("README.md", CLI_README),
            ("tests/smoke.rs", CLI_SMOKE),
        ],
        "api" => [
            ("Cargo.toml", API_CARGO),
            ("src/main.rs", API_MAIN),
            (".gitignore", API_GITIGNORE),
            ("README.md", API_README),
            ("tests/smoke.rs", API_SMOKE),
        ],
        "daemon" => [
            ("Cargo.toml", DAEMON_CARGO),
            ("src/main.rs", DAEMON_MAIN),
            (".gitignore", DAEMON_GITIGNORE),
            ("README.md", DAEMON_README),
            ("tests/smoke.rs", DAEMON_SMOKE),
        ],
        "mcp" => [
            ("Cargo.toml", MCP_CARGO),
            ("src/main.rs", MCP_MAIN),
            (".gitignore", MCP_GITIGNORE),
            ("README.md", MCP_README),
            ("tests/smoke.rs", MCP_SMOKE),
        ],
        "tui" => [
            ("Cargo.toml", TUI_CARGO),
            ("src/main.rs", TUI_MAIN),
            (".gitignore", TUI_GITIGNORE),
            ("README.md", TUI_README),
            ("tests/smoke.rs", TUI_SMOKE),
        ],
        other => return Err(TemplateError::UnknownTemplate(other.to_string())),
    };
    Ok(files)
}

fn cleanup(written: &[PathBuf], dir: &Path) {
    for path in written.iter().rev() {
        let _ = fs::remove_file(path);
    }
    let _ = fs::remove_dir_all(dir);
}

fn smoke_test(dir: &Path) -> Result<(), TemplateError> {
    let manifest = dir.join("Cargo.toml");
    let output = Command::new("cargo")
        .args(["test", "--offline", "--quiet", "--manifest-path"])
        .arg(&manifest)
        .env("CARGO_NET_OFFLINE", "true")
        .output()
        .map_err(|source| TemplateError::Io {
            path: PathBuf::from("cargo"),
            source,
        })?;
    if output.status.success() {
        return Ok(());
    }
    let stderr = String::from_utf8_lossy(&output.stderr);
    let stdout = String::from_utf8_lossy(&output.stdout);
    let detail = if stderr.trim().is_empty() {
        stdout.trim()
    } else {
        stderr.trim()
    };
    Err(TemplateError::SmokeFailed(
        dir.to_path_buf(),
        clip(detail, 1200),
    ))
}

fn clip(text: &str, max_chars: usize) -> String {
    text.chars().take(max_chars).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp() -> tempfile::TempDir {
        match tempfile::tempdir() {
            Ok(dir) => dir,
            Err(error) => panic!("no se pudo crear directorio temporal: {error}"),
        }
    }

    #[test]
    fn render_substitutes_every_placeholder() {
        let rendered = render("name = \"{{name}}\"\n// {{name}}!", "demo-app");
        assert_eq!(rendered, "name = \"demo-app\"\n// demo-app!");
        assert!(!rendered.contains("{{name}}"));
    }

    #[test]
    fn every_template_renders_without_placeholders() {
        let base = tmp();
        for template in TEMPLATE_NAMES {
            let name = format!("demo-{template}");
            let dir = NewCmd::create_inner(&name, template, base.path(), false)
                .unwrap_or_else(|error| panic!("plantilla {template}: {error}"));
            for relative in [
                "Cargo.toml",
                "src/main.rs",
                ".gitignore",
                "README.md",
                "tests/smoke.rs",
            ] {
                let content = match fs::read_to_string(dir.join(relative)) {
                    Ok(content) => content,
                    Err(error) => panic!("{template}/{relative}: {error}"),
                };
                assert!(!content.contains("{{name}}"), "{template}/{relative}");
                if relative != ".gitignore" {
                    assert!(content.contains("demo"), "{template}/{relative}");
                }
            }
        }
    }

    #[test]
    fn rejects_unknown_template_and_invalid_names() {
        let base = tmp();
        let error = NewCmd::create_inner("demo", "nope", base.path(), false)
            .expect_err("la plantilla inexistente debe fallar");
        assert!(error.to_string().contains("plantilla desconocida"));
        for name in ["", "../escape", "1demo", "demo app"] {
            let error = NewCmd::create_inner(name, "cli", base.path(), false)
                .expect_err("el nombre inválido debe fallar");
            assert!(error.to_string().contains("nombre de proyecto inválido"));
        }
    }

    #[test]
    fn refuses_to_overwrite_an_existing_project() {
        let base = tmp();
        let first = NewCmd::create_inner("demo", "cli", base.path(), false)
            .unwrap_or_else(|error| panic!("primera creación: {error}"));
        assert!(first.is_dir());
        let error = NewCmd::create_inner("demo", "cli", base.path(), false)
            .expect_err("no debe sobrescribir un directorio existente");
        assert!(error.to_string().contains("ya existe"));
        assert!(first.join("Cargo.toml").is_file());
    }

    #[test]
    fn refuses_to_overwrite_an_existing_file_and_cleans_up() {
        let base = tmp();
        let partial = base.path().join("demo");
        if let Err(error) = fs::create_dir_all(partial.join("src")) {
            panic!("preparar directorio: {error}");
        }
        if let Err(error) = fs::write(partial.join("Cargo.toml"), "original") {
            panic!("preparar archivo: {error}");
        }
        let error = NewCmd::create_inner("demo", "cli", base.path(), false)
            .expect_err("no debe sobrescribir Cargo.toml");
        assert!(error.to_string().contains("ya existe"));
        assert!(
            !partial.join("src/main.rs").exists(),
            "debe limpiar lo escrito"
        );
    }
}
