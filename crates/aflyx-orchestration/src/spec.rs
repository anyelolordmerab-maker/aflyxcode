//! Especificación, validación y planificación de workflows propios.
//!
//! Las acciones describen herramientas reales del registro del vendor (shell, write,
//! read, etc.) o las acciones históricas mapeadas a esas herramientas. La validación
//! es estática y sin efectos secundarios; la contención de rutas dentro del workspace
//! se verifica otra vez en tiempo de ejecución sobre el sistema de archivos real.

use std::path::{Component, Path, PathBuf};

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::cron::CronTrigger;

pub const MAX_SPEC_BYTES: usize = 4 * 1024 * 1024;
pub const MAX_ACTIONS: usize = 32;
pub const MAX_RUNTIME_SECONDS: u64 = 300;
pub const MAX_WRITE_BYTES: usize = 2 * 1024 * 1024;
pub const MAX_DELAY_MS: u64 = 30_000;

fn default_timezone() -> String {
    "UTC".to_string()
}

fn default_timeout() -> u64 {
    MAX_RUNTIME_SECONDS
}

fn default_cwd() -> PathBuf {
    PathBuf::from(".")
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Trigger {
    Manual,
    Startup,
    Interval {
        every_seconds: u64,
    },
    FileChanged {
        path: PathBuf,
        poll_seconds: u64,
    },
    Cron {
        expression: String,
        #[serde(default = "default_timezone")]
        timezone: String,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Action {
    Process {
        program: String,
        #[serde(default)]
        args: Vec<String>,
        #[serde(default = "default_cwd")]
        cwd: PathBuf,
        #[serde(default)]
        timeout_seconds: Option<u64>,
    },
    WriteFile {
        path: PathBuf,
        content: String,
        #[serde(default)]
        create_parents: bool,
    },
    CopyFile {
        from: PathBuf,
        to: PathBuf,
    },
    TermuxApi {
        command: String,
        #[serde(default)]
        args: Vec<String>,
    },
    Delay {
        milliseconds: u64,
    },
    /// Invocación directa de una herramienta del registro del vendor.
    Tool {
        tool: String,
        #[serde(default)]
        input: Value,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WorkflowSpec {
    pub name: String,
    pub trigger: Trigger,
    pub actions: Vec<Action>,
    #[serde(default = "default_timeout")]
    pub max_runtime_seconds: u64,
    /// Campo histórico de la especificación; el estado efectivo vive en la tabla.
    #[serde(default)]
    pub enabled: bool,
}

impl WorkflowSpec {
    pub fn parse(source: &str) -> Result<Self, String> {
        if source.len() > MAX_SPEC_BYTES {
            return Err(format!("workflow spec exceeds {MAX_SPEC_BYTES} bytes"));
        }
        if source.contains('\0') {
            return Err("workflow spec cannot contain NUL bytes".into());
        }
        let spec: WorkflowSpec =
            serde_yaml::from_str(source).map_err(|e| format!("invalid workflow spec: {e}"))?;
        spec.validate()?;
        Ok(spec)
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.name.trim().is_empty()
            || self.name.len() > 120
            || self.name.chars().any(char::is_control)
        {
            return Err("workflow name must contain 1..=120 printable bytes".into());
        }
        if self.actions.is_empty() || self.actions.len() > MAX_ACTIONS {
            return Err(format!("workflow action count must be 1..={MAX_ACTIONS}"));
        }
        if self.max_runtime_seconds == 0 || self.max_runtime_seconds > MAX_RUNTIME_SECONDS {
            return Err(format!(
                "workflow max_runtime_seconds must be 1..={MAX_RUNTIME_SECONDS}"
            ));
        }
        match &self.trigger {
            Trigger::Interval { every_seconds } if !(5..=31_536_000).contains(every_seconds) => {
                return Err("interval trigger must be between 5 seconds and one year".into());
            }
            Trigger::Cron {
                expression,
                timezone,
            } => {
                if expression.len() > 256 || timezone.is_empty() || timezone.len() > 64 {
                    return Err("cron expression or timezone is too long".into());
                }
                CronTrigger::parse(expression, timezone)
                    .map_err(|error| format!("invalid cron trigger: {error}"))?;
            }
            Trigger::FileChanged { path, poll_seconds } => {
                if !(10..=3600).contains(poll_seconds) {
                    return Err("file_changed poll_seconds must be between 10 and 3600".into());
                }
                validate_relative_file(path, "file_changed path")?;
            }
            Trigger::Manual | Trigger::Startup => {}
            Trigger::Interval { .. } => {}
        }
        for (index, action) in self.actions.iter().enumerate() {
            action
                .validate(self.max_runtime_seconds)
                .map_err(|error| format!("actions[{index}]: {error}"))?;
        }
        Ok(())
    }

    /// Próxima ejecución en milisegundos Unix, o `None` si el trigger no es programable.
    pub fn next_run_at(&self, now_ms: i64) -> Result<Option<i64>, String> {
        match &self.trigger {
            Trigger::Interval { every_seconds } => {
                let millis = i64::try_from(*every_seconds)
                    .ok()
                    .and_then(|s| s.checked_mul(1000))
                    .ok_or_else(|| "interval trigger overflows".to_string())?;
                Ok(Some(now_ms.saturating_add(millis)))
            }
            Trigger::Cron {
                expression,
                timezone,
            } => {
                let cron = CronTrigger::parse(expression, timezone)
                    .map_err(|error| format!("invalid cron trigger: {error}"))?;
                let now = DateTime::<Utc>::from_timestamp_millis(now_ms)
                    .ok_or_else(|| "now is outside the supported range".to_string())?;
                Ok(Some(cron.next_timestamp_ms(now).map_err(|error| {
                    format!("invalid cron trigger: {error}")
                })?))
            }
            Trigger::Startup => Ok(Some(now_ms)),
            Trigger::FileChanged { poll_seconds, .. } => {
                let millis = i64::try_from(*poll_seconds)
                    .ok()
                    .and_then(|s| s.checked_mul(1000))
                    .ok_or_else(|| "file_changed poll interval overflows".to_string())?;
                Ok(Some(now_ms.saturating_add(millis)))
            }
            Trigger::Manual => Ok(None),
        }
    }
}

impl Action {
    pub fn kind(&self) -> &'static str {
        match self {
            Action::Process { .. } => "process",
            Action::WriteFile { .. } => "write_file",
            Action::CopyFile { .. } => "copy_file",
            Action::TermuxApi { .. } => "termux_api",
            Action::Delay { .. } => "delay",
            Action::Tool { .. } => "tool",
        }
    }

    fn validate(&self, max_runtime_seconds: u64) -> Result<(), String> {
        match self {
            Action::Process {
                program,
                args,
                cwd,
                timeout_seconds,
            } => {
                let bare = Path::new(program);
                let mut components = bare.components();
                let single_normal = matches!(components.next(), Some(Component::Normal(_)))
                    && components.next().is_none();
                if program.is_empty()
                    || program.len() > 256
                    || program.chars().any(char::is_control)
                    || !single_normal
                    || is_shell_interpreter(program)
                {
                    return Err(format!(
                        "process program must be a safe bare executable name: {program:?}"
                    ));
                }
                if args.len() > 128 || args.iter().any(|a| a.len() > 16 * 1024 || a.contains('\0'))
                {
                    return Err("process arguments exceed policy limits".into());
                }
                validate_relative_dir(cwd, "process cwd")?;
                if let Some(timeout) = timeout_seconds {
                    if *timeout == 0 || *timeout > max_runtime_seconds {
                        return Err("process timeout exceeds workflow deadline".into());
                    }
                }
            }
            Action::WriteFile { path, content, .. } => {
                validate_relative_file(path, "write_file path")?;
                if content.len() > MAX_WRITE_BYTES {
                    return Err(format!("write payload exceeds {MAX_WRITE_BYTES} bytes"));
                }
            }
            Action::CopyFile { from, to } => {
                validate_relative_file(from, "copy_file source")?;
                validate_relative_file(to, "copy_file destination")?;
            }
            Action::TermuxApi { command, args } => {
                if args.len() > 64 || args.iter().any(|a| a.len() > 8 * 1024 || a.contains('\0')) {
                    return Err("Termux API arguments exceed policy limits".into());
                }
                if !command.starts_with("termux-")
                    || command.len() > 64
                    || !command
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
                {
                    return Err(format!("invalid Termux API command: {command:?}"));
                }
            }
            Action::Delay { milliseconds } => {
                if *milliseconds > MAX_DELAY_MS {
                    return Err(format!("single delay cannot exceed {MAX_DELAY_MS} ms"));
                }
            }
            Action::Tool { tool, input } => {
                if tool.is_empty()
                    || tool.len() > 128
                    || !tool.bytes().all(|b| {
                        b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.' | b':')
                    })
                {
                    return Err("tool action has an invalid tool name".into());
                }
                if !(input.is_object() || input.is_null()) {
                    return Err("tool action input must be an object".into());
                }
            }
        }
        Ok(())
    }
}

fn is_shell_interpreter(program: &str) -> bool {
    matches!(
        program,
        "sh" | "bash" | "zsh" | "dash" | "ksh" | "fish" | "cmd" | "cmd.exe" | "powershell" | "pwsh"
    )
}

fn validate_relative_file(path: &Path, label: &str) -> Result<(), String> {
    let has_normal = validate_relative_components(path, label)?;
    if !has_normal {
        return Err(format!("{label} must name a file"));
    }
    Ok(())
}

fn validate_relative_dir(path: &Path, label: &str) -> Result<(), String> {
    validate_relative_components(path, label).map(|_| ())
}

fn validate_relative_components(path: &Path, label: &str) -> Result<bool, String> {
    let raw = path
        .to_str()
        .ok_or_else(|| format!("{label} must be valid UTF-8"))?;
    if raw.is_empty() || raw.len() > 1024 || raw.contains('\0') {
        return Err(format!("{label} has an invalid length or characters"));
    }
    if path.is_absolute() {
        return Err(format!("{label} must be relative to the workspace"));
    }
    let mut has_normal = false;
    for component in path.components() {
        match component {
            Component::Normal(part) => {
                if part.to_string_lossy().len() > 255 {
                    return Err(format!("{label} component is too long"));
                }
                has_normal = true;
            }
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(format!("{label} escapes the workspace"));
            }
        }
    }
    Ok(has_normal)
}

/// Resultado serializable de una acción ejecutada por el Engine del vendor.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ActionResult {
    pub index: usize,
    pub kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool: Option<String>,
    pub success: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub exit_code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub output: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    pub elapsed_ms: u64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WorkflowResult {
    pub run_id: String,
    pub success: bool,
    pub actions: Vec<ActionResult>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub session_id: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn process_spec() -> &'static str {
        r#"
name: demo
trigger:
  type: manual
actions:
  - kind: write_file
    path: out.txt
    content: hola
"#
    }

    #[test]
    fn parses_and_validates_legacy_and_tool_actions() {
        let spec = WorkflowSpec::parse(process_spec()).unwrap();
        assert_eq!(spec.actions.len(), 1);
        assert_eq!(spec.max_runtime_seconds, 300);
        let tool = r#"
name: tools
trigger: { type: manual }
actions:
  - kind: tool
    tool: read
    input: { path: out.txt }
"#;
        let spec = WorkflowSpec::parse(tool).unwrap();
        assert_eq!(spec.actions[0].kind(), "tool");
    }

    #[test]
    fn rejects_traversal_shell_and_invalid_limits() {
        let cases = [
            "name: x\ntrigger: {type: manual}\nactions:\n  - kind: write_file\n    path: ../escape\n    content: x\n",
            "name: x\ntrigger: {type: manual}\nactions:\n  - kind: write_file\n    path: /etc/passwd\n    content: x\n",
            "name: x\ntrigger: {type: manual}\nactions:\n  - kind: process\n    program: bash\n    cwd: .\n",
            "name: x\ntrigger: {type: manual}\nactions: []\n",
            "name: x\ntrigger: {type: interval, every_seconds: 1}\nactions:\n  - kind: delay\n    milliseconds: 1\n",
            "name: x\ntrigger: {type: cron, expression: '* * * *', timezone: UTC}\nactions:\n  - kind: delay\n    milliseconds: 1\n",
            "name: x\ntrigger: {type: cron, expression: '* * * * *', timezone: Mars/Olympus}\nactions:\n  - kind: delay\n    milliseconds: 1\n",
            "name: x\ntrigger: {type: manual}\nactions:\n  - kind: delay\n    milliseconds: 60000\n",
            "name: x\ntrigger: {type: manual}\nactions:\n  - kind: tool\n    tool: 'read; rm'\n",
            "name: x\ntrigger: {type: manual}\nactions:\n  - kind: tool\n    tool: read\n    input: []\n",
        ];
        for source in cases {
            assert!(WorkflowSpec::parse(source).is_err(), "accepted: {source}");
        }
    }

    #[test]
    fn computes_interval_and_cron_next_run_strictly_future() {
        let source = r#"
name: scheduled
trigger: { type: interval, every_seconds: 60 }
actions:
  - kind: delay
    milliseconds: 1
"#;
        let spec = WorkflowSpec::parse(source).unwrap();
        assert_eq!(spec.next_run_at(1_000).unwrap(), Some(61_000));

        let cron_spec = r#"
name: cron
trigger: { type: cron, expression: "* * * * *", timezone: UTC }
actions:
  - kind: delay
    milliseconds: 1
"#;
        let spec = WorkflowSpec::parse(cron_spec).unwrap();
        let now = 1_700_000_000_000i64;
        let next = spec.next_run_at(now).unwrap().unwrap();
        assert!(next > now);
        assert_eq!(next / 1000 % 60, 0);
        assert_eq!(spec.next_run_at(next).unwrap().unwrap(), next + 60_000);
    }

    #[test]
    fn schedules_startup_and_file_changed_and_rejects_unsafe_paths() {
        let startup = WorkflowSpec::parse(
            "name: s\ntrigger: {type: startup}\nactions:\n  - kind: delay\n    milliseconds: 1\n",
        )
        .unwrap();
        assert_eq!(startup.next_run_at(5_000).unwrap(), Some(5_000));
        let manual = WorkflowSpec::parse(
            "name: m\ntrigger: {type: manual}\nactions:\n  - kind: delay\n    milliseconds: 1\n",
        )
        .unwrap();
        assert_eq!(manual.next_run_at(5_000).unwrap(), None);
        let file = WorkflowSpec::parse(
            "name: f\ntrigger: {type: file_changed, path: src/lib.rs, poll_seconds: 30}\nactions:\n  - kind: delay\n    milliseconds: 1\n",
        )
        .unwrap();
        assert_eq!(file.next_run_at(5_000).unwrap(), Some(35_000));
        for bad in [
            "name: f\ntrigger: {type: file_changed, path: ../escape, poll_seconds: 30}\nactions:\n  - kind: delay\n    milliseconds: 1\n",
            "name: f\ntrigger: {type: file_changed, path: /etc/passwd, poll_seconds: 30}\nactions:\n  - kind: delay\n    milliseconds: 1\n",
            "name: f\ntrigger: {type: file_changed, path: a.txt, poll_seconds: 0}\nactions:\n  - kind: delay\n    milliseconds: 1\n",
            "name: f\ntrigger: {type: file_changed, path: a.txt, poll_seconds: 999999}\nactions:\n  - kind: delay\n    milliseconds: 1\n",
        ] {
            assert!(WorkflowSpec::parse(bad).is_err(), "accepted: {bad}");
        }
    }
}
