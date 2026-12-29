//! `aflyx port`: envoltorio de `rust-anything` para planificar ports a Rust.
//!
//! Sólo usa `std`, `serde_json` y `thiserror`, ya presentes en el crate.

use std::{
    ffi::{OsStr, OsString},
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
};

use anyhow::Result;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use thiserror::Error;

const INSTALL_HINT: &str = "cargo install rust-anything && rust-anything setup";

#[derive(Debug, Error)]
pub enum PortError {
    #[error(
        "rust-anything no está en PATH; instálalo con: cargo install rust-anything && rust-anything setup"
    )]
    NotInstalled,
    #[error(
        "la ruta `{0}` no existe o no es un directorio; pasa la raíz del repositorio a portear"
    )]
    MissingPath(PathBuf),
    #[error(
        "`{cmd}` falló (código {code:?}): {detail}. Revisa el mensaje y ejecuta `rust-anything doctor`"
    )]
    Failed {
        cmd: String,
        code: Option<i32>,
        detail: String,
    },
    #[error("`--speed` necesita un workload: aflyx port <ruta> --speed -- <comando> [args...]")]
    MissingWorkload,
    #[error("no se pudo interpretar el informe JSON de rust-anything: {0}")]
    BadReport(String),
    #[error("error de E/S: {0}")]
    Io(String),
}

/// Opciones del comando `port`.
#[derive(Debug, Clone)]
pub struct PortCmd {
    /// Raíz del repositorio a analizar.
    pub path: PathBuf,
    /// Archivo donde `rust-anything analyze` escribe el plan (Markdown o JSON).
    pub output: Option<PathBuf>,
    /// Workload pasado a `rust-anything profile` después de `--`.
    pub workload: Vec<String>,
    /// Ejecuta también el perfilado (`--speed`).
    pub speed: bool,
    /// Imprime un único JSON válido en lugar de texto legible.
    pub json: bool,
}

impl PortCmd {
    pub fn new(
        path: impl Into<PathBuf>,
        output: Option<PathBuf>,
        workload: Vec<String>,
        speed: bool,
        json: bool,
    ) -> Self {
        Self {
            path: path.into(),
            output,
            workload,
            speed,
            json,
        }
    }

    /// Ejecuta el análisis y muestra el resultado por stdout.
    pub fn run(&self) -> Result<()> {
        let lookup = std::env::var_os("PATH").unwrap_or_default();
        println!("{}", self.render(&lookup)?);
        Ok(())
    }

    /// Variante interna con `PATH` inyectable; devuelve el texto ya formateado.
    pub fn render(&self, lookup: &OsStr) -> Result<String> {
        let binary = find_in_path("rust-anything", lookup).ok_or(PortError::NotInstalled)?;
        if !self.path.is_dir() {
            return Err(PortError::MissingPath(self.path.clone()).into());
        }

        let plan = self.write_plan(&binary)?;
        let report = self.analyze_json(&binary)?;
        let profile = self.profile_info(&binary)?;

        if self.json {
            Self::to_json(&report, profile.as_ref(), plan.as_deref(), &self.path)
                .map_err(Into::into)
        } else {
            Ok(Self::to_human(
                &report,
                profile.as_ref(),
                plan.as_deref(),
                &self.path,
            ))
        }
    }

    /// Escribe el plan legible con `rust-anything analyze <ruta> -o <salida>`.
    fn write_plan(&self, binary: &Path) -> Result<Option<PathBuf>, PortError> {
        let Some(output) = self.output.as_ref() else {
            return Ok(None);
        };
        if let Some(parent) = output.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent)
                    .map_err(|error| PortError::Io(format!("{}: {error}", parent.display())))?;
            }
        }
        let args = vec![
            OsString::from("analyze"),
            self.path.clone().into_os_string(),
            OsString::from("-o"),
            output.clone().into_os_string(),
        ];
        let result = run_command(binary, &args, "analyze")?;
        ensure_success("analyze", &result)?;
        if !output.is_file() {
            return Err(PortError::Failed {
                cmd: "analyze -o".to_string(),
                code: None,
                detail: format!("rust-anything no escribió el plan en {}", output.display()),
            });
        }
        Ok(Some(output.clone()))
    }

    /// Pide siempre `--json` para poder extraer `start_here`, `keep` y `blocked`.
    fn analyze_json(&self, binary: &Path) -> Result<AnalyzeReport, PortError> {
        let mut args = vec![
            OsString::from("analyze"),
            self.path.clone().into_os_string(),
            OsString::from("--json"),
        ];
        if self.json {
            if let Some(output) = self.output.as_ref() {
                args.push(OsString::from("-o"));
                args.push(output.clone().into_os_string());
            }
        }
        let result = run_command(binary, &args, "analyze")?;
        ensure_success("analyze", &result)?;
        let raw = match (self.json, self.output.as_ref()) {
            (true, Some(output)) => fs::read_to_string(output)
                .map_err(|error| PortError::Io(format!("{}: {error}", output.display())))?,
            _ => stdout_text(&result),
        };
        parse_report(&raw)
    }

    fn profile_info(&self, binary: &Path) -> Result<Option<ProfileInfo>, PortError> {
        if !self.speed {
            return Ok(None);
        }
        if self.workload.is_empty() {
            return Err(PortError::MissingWorkload);
        }
        let mut args = vec![
            OsString::from("profile"),
            self.path.clone().into_os_string(),
        ];
        if self.json {
            args.push(OsString::from("--json"));
        }
        args.push(OsString::from("--"));
        args.extend(self.workload.iter().map(OsString::from));
        let result = run_command(binary, &args, "profile")?;
        ensure_success("profile", &result)?;
        let text = stdout_text(&result);
        if self.json {
            let value: Value = serde_json::from_str(&text)
                .map_err(|error| PortError::BadReport(format!("profile: {error}")))?;
            Ok(Some(ProfileInfo {
                value: Some(value),
                text: String::new(),
            }))
        } else {
            Ok(Some(ProfileInfo {
                value: None,
                text: clip(&text, 1600),
            }))
        }
    }

    fn to_json(
        report: &AnalyzeReport,
        profile: Option<&ProfileInfo>,
        plan: Option<&Path>,
        path: &Path,
    ) -> Result<String, PortError> {
        let payload = json!({
            "tool": "rust-anything",
            "path": path.to_string_lossy(),
            "plan": plan.map(|plan| plan.to_string_lossy().to_string()),
            "language": report.language,
            "summary": report.summary,
            "start_here": report.start_here,
            "keep": status_units(report, "keep"),
            "blocked": status_units(report, "blocked"),
            "warnings": report.warnings,
            "profile": profile.map(|profile| {
                profile.value.clone().unwrap_or_else(|| json!({ "text": profile.text }))
            }),
        });
        serde_json::to_string_pretty(&payload)
            .map_err(|error| PortError::BadReport(error.to_string()))
    }

    fn to_human(
        report: &AnalyzeReport,
        profile: Option<&ProfileInfo>,
        plan: Option<&Path>,
        path: &Path,
    ) -> String {
        let mut out = String::new();
        out.push_str(&format!("Plan de portabilidad: {}\n", path.display()));
        out.push_str(&format!(
            "Idioma: {} | unidades: {} (ready {}, caution {}, blocked {}, keep {})\n",
            report.language,
            report.summary.units,
            report.summary.ready,
            report.summary.caution,
            report.summary.blocked,
            report.summary.keep
        ));
        out.push_str("Start here: ");
        if report.start_here.is_empty() {
            out.push_str("(sin candidatos)\n");
        } else {
            out.push_str(&report.start_here.join(", "));
            out.push('\n');
        }
        for (label, status) in [("keep", "keep"), ("blocked", "blocked")] {
            out.push_str(&format!("{label}:\n"));
            let units = units_with_status(report, status);
            if units.is_empty() {
                out.push_str("  (ninguno)\n");
            } else {
                for unit in units {
                    let reason = clip(&unit.notes.join(" "), 220);
                    let reason = if reason.is_empty() {
                        "sin detalle"
                    } else {
                        &reason
                    };
                    out.push_str(&format!(
                        "  - {} (ola {}, prioridad {}) — {reason}\n",
                        unit.id, unit.wave, unit.priority
                    ));
                }
            }
        }
        if let Some(plan) = plan {
            out.push_str(&format!("Plan escrito en: {}\n", plan.display()));
        }
        for warning in &report.warnings {
            out.push_str(&format!("Aviso: {warning}\n"));
        }
        if let Some(profile) = profile {
            out.push_str("Perfil de velocidad:\n");
            if profile.text.is_empty() {
                out.push_str(
                    &serde_json::to_string_pretty(profile.value.as_ref().unwrap_or(&Value::Null))
                        .unwrap_or_else(|_| "(sin datos)".to_string()),
                );
                out.push('\n');
            } else {
                out.push_str(&profile.text);
                if !profile.text.ends_with('\n') {
                    out.push('\n');
                }
            }
        }
        out
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct AnalyzeReport {
    #[serde(default)]
    schema: String,
    #[serde(default)]
    language: String,
    #[serde(default)]
    summary: AnalyzeSummary,
    #[serde(default)]
    units: Vec<AnalyzeUnit>,
    #[serde(default)]
    start_here: Vec<String>,
    #[serde(default)]
    warnings: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct AnalyzeSummary {
    #[serde(default)]
    units: usize,
    #[serde(default)]
    ready: usize,
    #[serde(default)]
    caution: usize,
    #[serde(default)]
    blocked: usize,
    #[serde(default)]
    keep: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct AnalyzeUnit {
    #[serde(default)]
    id: String,
    #[serde(default)]
    status: String,
    #[serde(default)]
    notes: Vec<String>,
    #[serde(default)]
    wave: usize,
    #[serde(default)]
    priority: u32,
}

#[derive(Debug, Clone)]
struct ProfileInfo {
    value: Option<Value>,
    text: String,
}

fn units_with_status<'a>(report: &'a AnalyzeReport, status: &str) -> Vec<&'a AnalyzeUnit> {
    report
        .units
        .iter()
        .filter(|unit| unit.status == status)
        .collect()
}

fn status_units(report: &AnalyzeReport, status: &str) -> Vec<Value> {
    units_with_status(report, status)
        .into_iter()
        .map(|unit| {
            json!({
                "id": unit.id,
                "wave": unit.wave,
                "priority": unit.priority,
                "reason": clip(&unit.notes.join(" "), 300),
            })
        })
        .collect()
}

fn parse_report(raw: &str) -> Result<AnalyzeReport, PortError> {
    serde_json::from_str(raw).map_err(|error| {
        PortError::BadReport(format!(
            "{error}; inicio del informe: {}",
            clip(raw.trim(), 240)
        ))
    })
}

fn run_command(binary: &Path, args: &[OsString], label: &str) -> Result<Output, PortError> {
    Command::new(binary)
        .args(args)
        .output()
        .map_err(|error| PortError::Failed {
            cmd: format!("{label} ({})", binary.display()),
            code: None,
            detail: format!("no se pudo ejecutar: {error}. Instálalo con: {INSTALL_HINT}"),
        })
}

fn ensure_success(label: &str, output: &Output) -> Result<(), PortError> {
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
    Err(PortError::Failed {
        cmd: label.to_string(),
        code: output.status.code(),
        detail: clip(detail, 1200),
    })
}

fn stdout_text(output: &Output) -> String {
    clip(String::from_utf8_lossy(&output.stdout).trim(), 4000)
}

fn clip(text: &str, max_chars: usize) -> String {
    text.chars().take(max_chars).collect()
}

fn find_in_path(program: &str, lookup: &OsStr) -> Option<PathBuf> {
    std::env::split_paths(lookup)
        .map(|dir| dir.join(program))
        .find(|path| is_executable(path))
}

#[cfg(unix)]
fn is_executable(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    match fs::metadata(path) {
        Ok(metadata) => metadata.is_file() && metadata.permissions().mode() & 0o111 != 0,
        Err(_) => false,
    }
}

#[cfg(not(unix))]
fn is_executable(path: &Path) -> bool {
    path.is_file()
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIXTURE: &str = r#"{
      "schema": "rust-anything/analyze@1",
      "language": "python",
      "summary": {"units": 3, "ready": 1, "caution": 0, "blocked": 1, "keep": 1},
      "units": [
        {"id": "app.py", "status": "ready", "notes": ["Sin bloqueos"], "wave": 0, "priority": 90},
        {"id": "ui.py", "status": "keep", "notes": ["UI can be kept in Python"], "wave": 1, "priority": 40},
        {"id": "native.py", "status": "blocked", "notes": ["Needs a system API"], "wave": 2, "priority": 10}
      ],
      "start_here": ["app.py"],
      "warnings": []
    }"#;

    fn tmp() -> tempfile::TempDir {
        match tempfile::tempdir() {
            Ok(dir) => dir,
            Err(error) => panic!("tempdir: {error}"),
        }
    }

    #[test]
    fn parses_and_renders_report() {
        let report = parse_report(FIXTURE).unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(report.start_here, vec!["app.py"]);
        assert_eq!(report.summary.blocked, 1);
        let json = PortCmd::to_json(&report, None, None, Path::new("/repo"))
            .unwrap_or_else(|error| panic!("{error}"));
        let value: Value = serde_json::from_str(&json).unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(value["start_here"][0], "app.py");
        assert_eq!(value["keep"][0]["id"], "ui.py");
        assert_eq!(value["blocked"][0]["id"], "native.py");
        let human = PortCmd::to_human(&report, None, None, Path::new("/repo"));
        assert!(human.contains("Start here: app.py"));
        assert!(human.contains("- ui.py"));
        assert!(human.contains("- native.py"));
    }

    #[test]
    fn missing_binary_has_actionable_install_hint() {
        let dir = tmp();
        let cmd = PortCmd::new(dir.path(), None, Vec::new(), false, false);
        let error = cmd
            .render(OsStr::new(""))
            .expect_err("sin rust-anything debe fallar");
        assert!(error.to_string().contains(INSTALL_HINT));
    }

    #[test]
    fn missing_workload_is_reported() {
        let dir = tmp();
        let cmd = PortCmd::new(dir.path(), None, Vec::new(), true, false);
        let error = cmd
            .profile_info(Path::new("/bin/true"))
            .expect_err("--speed sin workload debe fallar");
        assert!(matches!(error, PortError::MissingWorkload));
    }

    #[cfg(unix)]
    #[test]
    fn stubbed_rust_anything_end_to_end() {
        use std::os::unix::fs::PermissionsExt;

        let dir = tmp();
        let shell = [
            "/bin/sh".to_string(),
            format!("{}/bin/sh", std::env::var("PREFIX").unwrap_or_default()),
            "/usr/bin/sh".to_string(),
        ]
        .into_iter()
        .find(|candidate| std::path::Path::new(candidate).exists())
        .unwrap_or_else(|| "/bin/sh".to_string());
        let stub = dir.path().join("rust-anything");
        let script = format!(
            "#!{shell}\n\
             if [ \"$1\" = \"analyze\" ]; then\n\
             \tif [ \"$3\" = \"--json\" ]; then\n\
             \t\tif [ \"$4\" = \"-o\" ]; then printf '%s' '{FIXTURE}' > \"$5\"; fi\n\
             \t\tprintf '%s' '{FIXTURE}'; exit 0\n\
             \tfi\n\
             \tif [ \"$3\" = \"-o\" ]; then printf '# plan\\n' > \"$4\"; exit 0; fi\n\
             \texit 0\n\
             fi\n\
             if [ \"$1\" = \"profile\" ]; then printf '%s' '{{\"schema\":\"rust-anything/profile@1\",\"total_ms\":12.5,\"hot\":[{{\"function\":\"add\",\"ms\":10,\"share\":80}}]}}'; exit 0; fi\n\
             exit 2\n"
        );
        if let Err(error) = fs::write(&stub, script) {
            panic!("escribir stub: {error}");
        }
        if let Err(error) = fs::set_permissions(&stub, fs::Permissions::from_mode(0o755)) {
            panic!("permisos del stub: {error}");
        }
        let repo = dir.path().join("repo");
        if let Err(error) = fs::create_dir(&repo) {
            panic!("crear repo: {error}");
        }
        let plan = dir.path().join("plan.md");

        let json_cmd = PortCmd::new(
            &repo,
            Some(plan.clone()),
            vec!["python3 app.py".to_string()],
            true,
            true,
        );
        let rendered = json_cmd
            .render(dir.path().as_os_str())
            .unwrap_or_else(|error| panic!("stub json: {error}"));
        let value: Value = serde_json::from_str(&rendered)
            .unwrap_or_else(|error| panic!("JSON inválido: {error}; {rendered}"));
        assert_eq!(value["start_here"][0], "app.py");
        assert_eq!(value["keep"][0]["id"], "ui.py");
        assert_eq!(value["profile"]["total_ms"], 12.5);
        assert!(plan.is_file(), "el stub debió escribir el plan");

        let human_cmd = PortCmd::new(&repo, None, Vec::new(), false, false);
        let human = human_cmd
            .render(dir.path().as_os_str())
            .unwrap_or_else(|error| panic!("stub humano: {error}"));
        assert!(human.contains("Start here: app.py"));
    }
}
