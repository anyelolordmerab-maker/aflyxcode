//! Especificación, validación y planificación de workflows propios.
//!
//! Las acciones describen herramientas reales del registro del vendor (shell, write,
//! read, etc.) o las acciones históricas mapeadas a esas herramientas. La validación
//! es estática y sin efectos secundarios; la contención de rutas dentro del workspace
//! se verifica otra vez en tiempo de ejecución sobre el sistema de archivos real.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Component, Path, PathBuf};

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::cron::CronTrigger;
use crate::graph::WorkflowGraph;
use crate::secrets::SecretRef;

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
    /// Cambios en un repositorio Git (post-commit y merges que mueven HEAD/branch).
    Git {
        #[serde(default)]
        branch: Option<String>,
        #[serde(default)]
        paths: Vec<PathBuf>,
        #[serde(default = "default_poll_seconds")]
        poll_seconds: u64,
    },
    /// Carpeta de entrada: detecta ficheros nuevos/modificados dentro del workspace.
    DropFolder {
        path: PathBuf,
        #[serde(default = "default_poll_seconds")]
        poll_seconds: u64,
    },
    /// Webhook HTTP local autenticado por token (se guarda solo su SHA-256).
    Webhook {
        #[serde(default = "default_webhook_path")]
        path: String,
    },
    /// Evento interno del bus (notificación del servidor o de otro workflow).
    Event {
        topic: String,
    },
}

fn default_poll_seconds() -> u64 {
    60
}

fn default_webhook_path() -> String {
    "default".to_string()
}

/// Operaciones Git acotadas que se ejecutan sin shell (argumentos separados).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum GitOperation {
    Status,
    Diff {
        #[serde(default)]
        path: Option<PathBuf>,
        #[serde(default)]
        staged: bool,
    },
    Commit {
        message: String,
        #[serde(default)]
        add_paths: Vec<PathBuf>,
        #[serde(default)]
        allow_empty: bool,
    },
    Branch {
        name: String,
    },
    Checkout {
        branch: String,
        #[serde(default)]
        create: bool,
    },
    Log {
        #[serde(default = "default_git_log_limit")]
        limit: u32,
    },
}

fn default_git_log_limit() -> u32 {
    20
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
    MoveFile {
        from: PathBuf,
        to: PathBuf,
        #[serde(default)]
        overwrite: bool,
    },
    DeleteFile {
        path: PathBuf,
        #[serde(default)]
        recursive: bool,
    },
    Glob {
        pattern: String,
        #[serde(default)]
        limit: Option<u32>,
    },
    /// Escribe una plantilla renderizada con `{{ expresión }}` en un fichero del workspace.
    Template {
        path: PathBuf,
        content: String,
    },
    Git {
        operation: GitOperation,
    },
    HttpRequest {
        #[serde(default = "default_http_method")]
        method: String,
        url: String,
        #[serde(default)]
        headers: BTreeMap<String, String>,
        #[serde(default)]
        body: Option<Value>,
        #[serde(default)]
        credential: Option<String>,
        #[serde(default)]
        timeout_seconds: Option<u64>,
    },
    AgentPrompt {
        prompt: String,
        #[serde(default)]
        session_id: Option<String>,
        #[serde(default = "default_prompt_mode")]
        mode: String,
    },
    Lsp {
        input: Value,
    },
    MemoryRemember {
        content: String,
        #[serde(default = "default_memory_kind")]
        memory_kind: String,
        #[serde(default)]
        scope: Option<String>,
        #[serde(default)]
        scope_id: Option<String>,
        #[serde(default)]
        tags: Vec<String>,
    },
    MemorySearch {
        query: String,
        #[serde(default)]
        limit: Option<u32>,
        #[serde(default)]
        scope: Option<String>,
        #[serde(default)]
        scope_id: Option<String>,
    },
    TaskCreate {
        title: String,
        #[serde(default)]
        description: String,
        #[serde(default)]
        priority: i64,
        #[serde(default = "default_task_attempts")]
        max_attempts: i64,
    },
    TaskComplete {
        id: String,
        #[serde(default)]
        output: Option<String>,
    },
    /// Transforma datos: `template` ({{ expr }}), `json` (expresión de ruta) o `text`.
    Transform {
        #[serde(default = "default_transform_mode")]
        mode: String,
        #[serde(default)]
        template: Option<String>,
        #[serde(default)]
        path: Option<String>,
        #[serde(default)]
        value: Value,
    },
    Notify {
        message: String,
        #[serde(default = "default_notify_level")]
        level: String,
    },
    SubWorkflow {
        workflow_id: String,
        #[serde(default)]
        input: Value,
    },
    /// Ejecuta un programa Code Mode real del Engine (herramienta `execute`).
    Codemode {
        code: String,
    },
}

fn default_http_method() -> String {
    "GET".to_string()
}

fn default_prompt_mode() -> String {
    "queue".to_string()
}

fn default_memory_kind() -> String {
    "note".to_string()
}

fn default_task_attempts() -> i64 {
    1
}

fn default_transform_mode() -> String {
    "template".to_string()
}

fn default_notify_level() -> String {
    "info".to_string()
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
    /// Grafo DAG 2.0 opcional. Si está presente, `actions` puede quedar vacío.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub graph: Option<WorkflowGraph>,
    /// Variables inmutables de la ejecución (`$vars.nombre`).
    #[serde(default)]
    pub vars: BTreeMap<String, Value>,
    /// Referencias a secretos; nunca se persiste el valor, solo el nombre y la fuente.
    #[serde(default)]
    pub secrets: Vec<SecretRef>,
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
        let has_graph = self.graph.is_some();
        if (!has_graph && self.actions.is_empty()) || self.actions.len() > MAX_ACTIONS {
            return Err(format!(
                "workflow action count must be 1..={MAX_ACTIONS} (or provide a graph)"
            ));
        }
        if let Some(graph) = &self.graph {
            graph
                .validate()
                .map_err(|error| format!("workflow graph: {error}"))?;
        }
        let mut var_keys = BTreeSet::new();
        for (key, value) in &self.vars {
            if key.is_empty()
                || key.len() > 64
                || !key.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
                || !var_keys.insert(key.as_str())
            {
                return Err(format!("invalid workflow variable name {key:?}"));
            }
            if value.is_null() {
                return Err(format!("workflow variable {key:?} cannot be null"));
            }
        }
        let vars_bytes = serde_json::to_vec(&self.vars)
            .map_err(|e| format!("invalid workflow vars: {e}"))?
            .len();
        if vars_bytes > 64 * 1024 {
            return Err("workflow vars exceed 64 KiB".into());
        }
        let mut secret_names = BTreeSet::new();
        if self.secrets.len() > 32 {
            return Err("workflow declares more than 32 secrets".into());
        }
        for secret in &self.secrets {
            secret.validate()?;
            if !secret_names.insert(secret.name.as_str()) {
                return Err(format!("duplicate secret reference {:?}", secret.name));
            }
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
            Trigger::Git {
                branch,
                paths,
                poll_seconds,
            } => {
                if !(10..=3600).contains(poll_seconds) {
                    return Err("git poll_seconds must be between 10 and 3600".into());
                }
                if let Some(branch) = branch {
                    validate_git_branch(branch, "git trigger branch")?;
                }
                if paths.len() > 64 {
                    return Err("git trigger allows at most 64 paths".into());
                }
                for path in paths {
                    validate_relative_path(path, "git trigger path")?;
                }
            }
            Trigger::DropFolder { path, poll_seconds } => {
                if !(10..=3600).contains(poll_seconds) {
                    return Err("drop_folder poll_seconds must be between 10 and 3600".into());
                }
                validate_relative_file(path, "drop_folder path")
                    .or_else(|_| validate_relative_dir(path, "drop_folder path"))?;
            }
            Trigger::Webhook { path } => {
                if path.is_empty()
                    || path.len() > 64
                    || !path
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
                    || path.starts_with('.')
                {
                    return Err("webhook path must be a safe slug (1..=64 chars)".into());
                }
            }
            Trigger::Event { topic } => {
                if topic.is_empty()
                    || topic.len() > 128
                    || !topic.bytes().all(|b| {
                        b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-' | b':')
                    })
                {
                    return Err("event trigger topic is invalid".into());
                }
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
            Trigger::FileChanged { poll_seconds, .. }
            | Trigger::Git { poll_seconds, .. }
            | Trigger::DropFolder { poll_seconds, .. } => {
                let millis = i64::try_from(*poll_seconds)
                    .ok()
                    .and_then(|s| s.checked_mul(1000))
                    .ok_or_else(|| "poll interval overflows".to_string())?;
                Ok(Some(now_ms.saturating_add(millis)))
            }
            Trigger::Manual | Trigger::Webhook { .. } | Trigger::Event { .. } => Ok(None),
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
            Action::MoveFile { .. } => "move_file",
            Action::DeleteFile { .. } => "delete_file",
            Action::Glob { .. } => "glob",
            Action::Template { .. } => "template",
            Action::Git { .. } => "git",
            Action::HttpRequest { .. } => "http_request",
            Action::AgentPrompt { .. } => "agent_prompt",
            Action::Lsp { .. } => "lsp",
            Action::MemoryRemember { .. } => "memory_remember",
            Action::MemorySearch { .. } => "memory_search",
            Action::TaskCreate { .. } => "task_create",
            Action::TaskComplete { .. } => "task_complete",
            Action::Transform { .. } => "transform",
            Action::Notify { .. } => "notify",
            Action::SubWorkflow { .. } => "sub_workflow",
            Action::Codemode { .. } => "codemode",
        }
    }

    pub(crate) fn validate(&self, max_runtime_seconds: u64) -> Result<(), String> {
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
                validate_tool_name(tool)?;
                if !(input.is_object() || input.is_null()) {
                    return Err("tool action input must be an object".into());
                }
            }
            Action::MoveFile { from, to, .. } => {
                validate_relative_file(from, "move_file from")?;
                validate_relative_file(to, "move_file to")?;
            }
            Action::DeleteFile { path, recursive } => {
                if *recursive {
                    validate_relative_path(path, "delete_file path")?;
                } else {
                    validate_relative_file(path, "delete_file path")?;
                }
            }
            Action::Glob { pattern, limit } => {
                if pattern.is_empty() || pattern.len() > 512 || pattern.contains('\0') {
                    return Err("glob pattern length is invalid".into());
                }
                validate_relative_pattern(pattern, "glob pattern")?;
                if let Some(limit) = limit {
                    if *limit == 0 || *limit > 1_000 {
                        return Err("glob limit must be between 1 and 1000".into());
                    }
                }
            }
            Action::Template { path, content } => {
                validate_relative_file(path, "template path")?;
                if content.len() > MAX_WRITE_BYTES || content.contains('\0') {
                    return Err(format!(
                        "template content exceeds {MAX_WRITE_BYTES} bytes or contains NUL"
                    ));
                }
                crate::expr::validate_template_syntax(content)?;
            }
            Action::Git { operation } => validate_git_operation(operation)?,
            Action::HttpRequest {
                method,
                url,
                headers,
                body,
                credential,
                timeout_seconds,
            } => {
                validate_http_request(
                    method,
                    url,
                    headers,
                    body,
                    credential.as_deref(),
                    *timeout_seconds,
                    max_runtime_seconds,
                )?;
            }
            Action::AgentPrompt {
                prompt,
                session_id,
                mode,
            } => {
                if prompt.trim().is_empty()
                    || prompt.len() > 32 * 1024
                    || prompt.contains('\0')
                    || prompt
                        .chars()
                        .any(|c| c.is_control() && !matches!(c, '\n' | '\r' | '\t'))
                {
                    return Err("agent_prompt must be 1..=32768 printable bytes".into());
                }
                if let Some(id) = session_id {
                    if id.is_empty()
                        || id.len() > 200
                        || !id
                            .bytes()
                            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
                    {
                        return Err("agent_prompt session_id is invalid".into());
                    }
                }
                if !matches!(mode.as_str(), "queue" | "steer") {
                    return Err("agent_prompt mode must be queue or steer".into());
                }
            }
            Action::Lsp { input } => {
                if !input.is_object() {
                    return Err("lsp action input must be an object".into());
                }
                let bytes = serde_json::to_vec(input).map_err(|e| e.to_string())?.len();
                if bytes > 64 * 1024 {
                    return Err("lsp action input exceeds 64 KiB".into());
                }
            }
            Action::MemoryRemember {
                content,
                memory_kind,
                scope,
                scope_id,
                tags,
            } => {
                if content.trim().is_empty() || content.len() > 100_000 || content.contains('\0') {
                    return Err("memory_remember content must be 1..=100000 bytes".into());
                }
                validate_slug(memory_kind, "memory kind", 64)?;
                if let Some(scope) = scope {
                    validate_slug(scope, "memory scope", 64)?;
                }
                if let Some(scope_id) = scope_id {
                    validate_text_label(scope_id, "memory scope_id", 200)?;
                }
                if tags.len() > 32
                    || tags.iter().any(|tag| {
                        tag.is_empty() || tag.len() > 64 || tag.chars().any(char::is_control)
                    })
                {
                    return Err("memory tags are invalid or exceed 32".into());
                }
            }
            Action::MemorySearch {
                query,
                limit,
                scope,
                scope_id,
            } => {
                if query.trim().is_empty() || query.len() > 2048 || query.contains('\0') {
                    return Err("memory_search query must be 1..=2048 bytes".into());
                }
                if let Some(limit) = limit {
                    if *limit == 0 || *limit > 100 {
                        return Err("memory_search limit must be between 1 and 100".into());
                    }
                }
                if let Some(scope) = scope {
                    validate_slug(scope, "memory scope", 64)?;
                }
                if let Some(scope_id) = scope_id {
                    validate_text_label(scope_id, "memory scope_id", 200)?;
                }
            }
            Action::TaskCreate {
                title,
                description,
                max_attempts,
                ..
            } => {
                validate_text_label(title, "task title", 200)?;
                if description.len() > 20_000 || description.contains('\0') {
                    return Err("task description exceeds 20000 bytes".into());
                }
                if !(1..=100).contains(max_attempts) {
                    return Err("task max_attempts must be between 1 and 100".into());
                }
            }
            Action::TaskComplete { id, output } => {
                validate_text_label(id, "task id", 200)?;
                if output
                    .as_ref()
                    .is_some_and(|o| o.len() > 1024 * 1024 || o.contains('\0'))
                {
                    return Err("task output is too large or contains NUL".into());
                }
            }
            Action::Transform {
                mode,
                template,
                path,
                value,
            } => {
                if !matches!(mode.as_str(), "template" | "json" | "text") {
                    return Err("transform mode must be template, json or text".into());
                }
                if mode == "template" {
                    let template = template
                        .as_deref()
                        .ok_or_else(|| "transform template mode requires template".to_string())?;
                    if template.len() > 256 * 1024 {
                        return Err("transform template exceeds 256 KiB".into());
                    }
                    crate::expr::validate_template_syntax(template)?;
                }
                if mode == "json" {
                    let path = path
                        .as_deref()
                        .ok_or_else(|| "transform json mode requires path".to_string())?;
                    crate::expr::validate(path)?;
                }
                let size = serde_json::to_vec(value).map_err(|e| e.to_string())?.len();
                if size > 1024 * 1024 {
                    return Err("transform value exceeds 1 MiB".into());
                }
            }
            Action::Notify { message, level } => {
                if message.trim().is_empty()
                    || message.len() > 2000
                    || message.contains('\0')
                    || message.chars().any(char::is_control)
                {
                    return Err("notify message must be 1..=2000 printable bytes".into());
                }
                if !matches!(level.as_str(), "info" | "success" | "warning" | "error") {
                    return Err("notify level must be info, success, warning or error".into());
                }
            }
            Action::SubWorkflow { workflow_id, input } => {
                validate_text_label(workflow_id, "sub_workflow workflow_id", 200)?;
                if !input.is_object() && !input.is_null() {
                    return Err("sub_workflow input must be an object".into());
                }
            }
            Action::Codemode { code } => {
                if code.is_empty() || code.len() > 64 * 1024 || code.contains('\0') {
                    return Err("codemode code must be 1..=65536 bytes".into());
                }
            }
        }
        Ok(())
    }
}

fn validate_tool_name(tool: &str) -> Result<(), String> {
    if tool.is_empty()
        || tool.len() > 128
        || !tool
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.' | b':'))
    {
        return Err("tool action has an invalid tool name".into());
    }
    Ok(())
}

fn validate_slug(value: &str, label: &str, max: usize) -> Result<(), String> {
    if value.is_empty()
        || value.len() > max
        || !value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
    {
        return Err(format!("{label} is invalid"));
    }
    Ok(())
}

fn validate_text_label(value: &str, label: &str, max: usize) -> Result<(), String> {
    if value.trim().is_empty() || value.len() > max || value.chars().any(char::is_control) {
        return Err(format!("{label} must contain 1..={max} printable bytes"));
    }
    Ok(())
}

fn validate_relative_path(path: &Path, label: &str) -> Result<(), String> {
    validate_relative_components(path, label).map(|_| ())
}

fn validate_relative_pattern(pattern: &str, label: &str) -> Result<(), String> {
    if pattern.starts_with('/')
        || pattern.contains('\\')
        || pattern.split('/').any(|part| part == "..")
    {
        return Err(format!("{label} must be a relative workspace glob"));
    }
    for part in pattern.split('/') {
        if part.len() > 255 || part.contains('\0') {
            return Err(format!("{label} has an invalid segment"));
        }
    }
    Ok(())
}

fn validate_git_branch(branch: &str, label: &str) -> Result<(), String> {
    if branch.is_empty() || branch.len() > 128 {
        return Err(format!("{label} length is invalid"));
    }
    if branch.starts_with('-')
        || branch.starts_with('.')
        || branch.ends_with('.')
        || branch.ends_with('/')
        || branch.ends_with(".lock")
        || branch.contains("..")
        || branch.contains("@{")
        || branch.contains("//")
        || branch.chars().any(|c| {
            c.is_control()
                || c.is_whitespace()
                || matches!(c, '~' | '^' | ':' | '?' | '*' | '[' | '\\')
        })
    {
        return Err(format!("{label} is not a safe git branch name"));
    }
    Ok(())
}

fn validate_git_operation(operation: &GitOperation) -> Result<(), String> {
    match operation {
        GitOperation::Status | GitOperation::Branch { .. } => {
            if let GitOperation::Branch { name } = operation {
                validate_git_branch(name, "git branch name")?;
            }
        }
        GitOperation::Diff { path, .. } => {
            if let Some(path) = path {
                validate_relative_file(path, "git diff path")?;
            }
        }
        GitOperation::Commit {
            message, add_paths, ..
        } => {
            if message.trim().is_empty()
                || message.len() > 2000
                || message.contains('\0')
                || message.chars().any(|c| c.is_control() && c != '\n')
            {
                return Err("git commit message must be 1..=2000 printable bytes".into());
            }
            if add_paths.len() > 128 {
                return Err("git commit add_paths exceeds 128 entries".into());
            }
            for path in add_paths {
                validate_relative_path(path, "git commit add_paths entry")?;
            }
        }
        GitOperation::Checkout { branch, .. } => {
            validate_git_branch(branch, "git checkout branch")?;
        }
        GitOperation::Log { limit } => {
            if *limit == 0 || *limit > 200 {
                return Err("git log limit must be between 1 and 200".into());
            }
        }
    }
    Ok(())
}

fn validate_http_request(
    method: &str,
    url: &str,
    headers: &BTreeMap<String, String>,
    body: &Option<Value>,
    credential: Option<&str>,
    timeout_seconds: Option<u64>,
    max_runtime_seconds: u64,
) -> Result<(), String> {
    let method = method.to_ascii_uppercase();
    if !matches!(
        method.as_str(),
        "GET" | "POST" | "PUT" | "PATCH" | "DELETE" | "HEAD"
    ) {
        return Err("http_request method is not allowed".into());
    }
    if url.len() > 2048 || url.chars().any(char::is_control) || url.contains(char::is_whitespace) {
        return Err("http_request url is invalid".into());
    }
    let rest = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))
        .ok_or_else(|| "http_request url must use http:// or https://".to_string())?;
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    if authority.is_empty() || authority.contains('@') {
        return Err("http_request url must have a host and no embedded credentials".into());
    }
    if headers.len() > 32 {
        return Err("http_request allows at most 32 headers".into());
    }
    for (name, value) in headers {
        if name.is_empty()
            || name.len() > 128
            || !name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
        {
            return Err(format!("http_request header name {name:?} is invalid"));
        }
        if value.len() > 4096 || value.contains(['\r', '\n', '\0']) {
            return Err(format!("http_request header {name:?} has an invalid value"));
        }
    }
    if let Some(credential) = credential {
        if credential.is_empty()
            || credential.len() > 64
            || !credential
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
        {
            return Err("http_request credential reference is invalid".into());
        }
    }
    if let Some(body) = body {
        let size = serde_json::to_vec(body).map_err(|e| e.to_string())?.len();
        if size > 1024 * 1024 {
            return Err("http_request body exceeds 1 MiB".into());
        }
    }
    if let Some(timeout) = timeout_seconds {
        if timeout == 0 || timeout > max_runtime_seconds || timeout > 300 {
            return Err("http_request timeout exceeds the workflow deadline".into());
        }
    }
    Ok(())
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
