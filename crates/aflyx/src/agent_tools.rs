//! Herramientas reales del agente, con el mismo contrato de entrada que los
//! competidores: `read`, `write`, `edit`, `shell`, `glob`, `grep`, `todo`,
//! `webfetch`, `patch` y `skill`.
//!
//! Cada herramienta opera sobre el workspace con rutas confinadas, devuelve
//! JSON estructurado y falla con un error accionable. No hay respuestas falsas:
//! si una capacidad no está disponible (por ejemplo `question` sin UI), se
//! devuelve un error explícito.

use crate::models::ToolSpec;
use serde_json::{Value, json};
use std::{
    fs,
    io::Write,
    path::{Component, Path, PathBuf},
    sync::{Arc, Mutex},
    time::Duration,
};

/// Límite de salida por herramienta (1 MiB).
const MAX_OUTPUT: usize = 1024 * 1024;

#[derive(Clone)]
pub struct ToolContext {
    pub root: PathBuf,
    pub allow_write: bool,
    pub allow_shell: bool,
    pub session_id: Option<String>,
    pub skills: Vec<crate::extensions::SkillEntry>,
    pub todos: Arc<Mutex<Vec<Value>>>,
    pub auto_commit: bool,
    pub last_commit: Arc<Mutex<Option<String>>>,
    pub allowed_domains: Vec<String>,
    /// `allowed-tools` de las skills activas en este turno (None = sin restricción).
    pub allowed_tools: Option<Vec<String>>,
}

impl ToolContext {
    pub fn new(root: PathBuf) -> Self {
        Self {
            root,
            allow_write: false,
            allow_shell: false,
            session_id: None,
            skills: Vec::new(),
            todos: Arc::new(Mutex::new(Vec::new())),
            auto_commit: false,
            last_commit: Arc::new(Mutex::new(None)),
            allowed_domains: Vec::new(),
            allowed_tools: None,
        }
    }

    pub fn with_permissions(mut self, write: bool, shell: bool) -> Self {
        self.allow_write = write;
        self.allow_shell = shell;
        self
    }

    pub fn with_session(mut self, session: impl Into<String>) -> Self {
        self.session_id = Some(session.into());
        self
    }

    pub fn with_auto_commit(mut self, enabled: bool) -> Self {
        self.auto_commit = enabled;
        self
    }

    pub fn with_skills(mut self, skills: Vec<crate::extensions::SkillEntry>) -> Self {
        self.skills = skills;
        self
    }

    pub fn with_allowed_tools(mut self, tools: Option<Vec<String>>) -> Self {
        self.allowed_tools = tools;
        self
    }

    pub fn with_allowed_domains(mut self, domains: Vec<String>) -> Self {
        self.allowed_domains = domains;
        self
    }
}

/// Extrae las skills activadas con `@skill` en el prompt expandido y une sus
/// `allowed-tools`. Devuelve None si no hay ninguna skill activada.
pub fn allowed_tools_for_prompt(
    text: &str,
    skills: &[crate::extensions::SkillEntry],
) -> Option<Vec<String>> {
    let mut out: Vec<String> = Vec::new();
    let mut found = false;
    for skill in skills {
        let marker = format!("--- skill @{} ---", skill.metadata.name);
        if text.contains(&marker) {
            found = true;
            if let Some(allowed) = &skill.metadata.allowed_tools {
                for tool in allowed.split_whitespace() {
                    let tool = tool.trim_matches(',');
                    if !tool.is_empty() && !out.iter().any(|t| t == tool) {
                        out.push(tool.to_string());
                    }
                }
            }
        }
    }
    found.then_some(out)
}

pub fn discover_skills_for(root: &Path) -> Vec<crate::extensions::SkillEntry> {
    let mut roots = Vec::new();
    if let Ok(dir) = crate::settings::config_dir() {
        roots.push(dir.join("skills"));
    }
    roots.push(root.join(".aflyx/skills"));
    crate::extensions::discover_skills(&roots)
}

pub fn specs() -> Vec<ToolSpec> {
    vec![
        spec(
            "read",
            "Lee un archivo de texto del workspace con líneas numeradas.",
            json!({
                "type": "object",
                "properties": {
                    "path": {"type": "string", "description": "Ruta relativa al workspace"},
                    "offset": {"type": "integer", "minimum": 1, "description": "Primera línea (1-based)"},
                    "limit": {"type": "integer", "minimum": 1, "maximum": 5000, "description": "Máximo de líneas"}
                },
                "required": ["path"]
            }),
        ),
        spec(
            "write",
            "Escribe un archivo completo (crea directorios y es atómico).",
            json!({
                "type": "object",
                "properties": {
                    "path": {"type": "string"},
                    "content": {"type": "string"}
                },
                "required": ["path", "content"]
            }),
        ),
        spec(
            "edit",
            "Reemplaza texto exacto en un archivo preservando CRLF.",
            json!({
                "type": "object",
                "properties": {
                    "path": {"type": "string"},
                    "oldString": {"type": "string"},
                    "newString": {"type": "string"},
                    "replaceAll": {"type": "boolean", "default": false}
                },
                "required": ["path", "oldString", "newString"]
            }),
        ),
        spec(
            "shell",
            "Ejecuta un comando en el workspace (foreground o background).",
            json!({
                "type": "object",
                "properties": {
                    "command": {"type": "string"},
                    "timeout": {"type": "integer", "minimum": 1, "description": "Milisegundos"},
                    "description": {"type": "string"},
                    "background": {"type": "boolean", "default": false}
                },
                "required": ["command"]
            }),
        ),
        spec(
            "glob",
            "Lista archivos que coinciden con un patrón simple.",
            json!({
                "type": "object",
                "properties": {
                    "pattern": {"type": "string"},
                    "path": {"type": "string"},
                    "limit": {"type": "integer", "minimum": 1}
                },
                "required": ["pattern"]
            }),
        ),
        spec(
            "grep",
            "Busca texto o regex simple en archivos del workspace.",
            json!({
                "type": "object",
                "properties": {
                    "pattern": {"type": "string"},
                    "path": {"type": "string"},
                    "include": {"type": "string"},
                    "literal": {"type": "boolean", "default": true},
                    "caseSensitive": {"type": "boolean", "default": true},
                    "limit": {"type": "integer", "minimum": 1}
                },
                "required": ["pattern"]
            }),
        ),
        spec(
            "todo",
            "Reemplaza la lista de tareas de la sesión y la devuelve.",
            json!({
                "type": "object",
                "properties": {
                    "todos": {"type": "array", "items": {"type": "object"}}
                },
                "required": ["todos"]
            }),
        ),
        spec(
            "webfetch",
            "Descarga una URL (texto, markdown o HTML).",
            json!({
                "type": "object",
                "properties": {
                    "url": {"type": "string"},
                    "format": {"type": "string", "enum": ["text", "markdown", "html"], "default": "markdown"},
                    "timeout": {"type": "integer", "minimum": 1, "maximum": 120}
                },
                "required": ["url"]
            }),
        ),
        spec(
            "patch",
            "Aplica un diff unificado al workspace.",
            json!({
                "type": "object",
                "properties": {
                    "patchText": {"type": "string"}
                },
                "required": ["patchText"]
            }),
        ),
        spec(
            "skill",
            "Carga las instrucciones de una skill instalada.",
            json!({
                "type": "object",
                "properties": {
                    "name": {"type": "string"}
                },
                "required": ["name"]
            }),
        ),
    ]
}

fn spec(name: &str, description: &str, parameters: Value) -> ToolSpec {
    ToolSpec {
        name: name.into(),
        description: description.into(),
        parameters,
    }
}

pub async fn execute(ctx: &ToolContext, name: &str, args: &Value) -> anyhow::Result<Value> {
    if name.starts_with("skill__") {
        return crate::skill_layer::execute_skill_tool(&ctx.skills, name, args, &ctx.root).await;
    }
    match name {
        "read" => read(ctx, args),
        "write" => commit_after(ctx, "write", write(ctx, args)?),
        "edit" => commit_after(ctx, "edit", edit(ctx, args)?),
        "shell" => shell(ctx, args),
        "glob" => glob(ctx, args),
        "grep" => grep(ctx, args),
        "todo" => todo(ctx, args),
        "webfetch" => webfetch(ctx, args).await,
        "patch" => commit_after(ctx, "patch", patch(ctx, args)?),
        "repo_map" => repo_map(ctx, args),
        "undo" => undo(ctx),
        "skill" => skill(ctx, args),
        other => anyhow::bail!("herramienta desconocida: {other}"),
    }
}

fn git(ctx: &ToolContext, args: &[&str]) -> anyhow::Result<std::process::Output> {
    let output = std::process::Command::new("git")
        .args(args)
        .current_dir(&ctx.root)
        .output()?;
    if !output.status.success() {
        anyhow::bail!(
            "git {} falló: {}",
            args.join(" "),
            String::from_utf8_lossy(&output.stderr).trim()
        );
    }
    Ok(output)
}

fn commit_after(ctx: &ToolContext, tool: &str, value: Value) -> anyhow::Result<Value> {
    if !ctx.auto_commit {
        return Ok(value);
    }
    git(ctx, &["add", "-A"])?;
    let status = std::process::Command::new("git")
        .args(["diff", "--cached", "--quiet"])
        .current_dir(&ctx.root)
        .status()?;
    if status.success() {
        return Ok(value);
    }
    let path = value
        .get("path")
        .and_then(Value::as_str)
        .unwrap_or("workspace");
    git(
        ctx,
        &["commit", "-q", "-m", &format!("aflyx: {tool} {path}")],
    )?;
    let head = git(ctx, &["rev-parse", "HEAD"])?;
    let hash = String::from_utf8_lossy(&head.stdout).trim().to_string();
    *ctx.last_commit.lock().unwrap() = Some(hash.clone());
    Ok(json!({"result": value, "commit": hash}))
}

fn repo_map(ctx: &ToolContext, args: &Value) -> anyhow::Result<Value> {
    let query = args.get("query").and_then(Value::as_str);
    let budget = args.get("budget").and_then(Value::as_u64).unwrap_or(4000) as usize;
    Ok(serde_json::to_value(crate::repo_map::build(
        &ctx.root, query, budget,
    ))?)
}

fn undo(ctx: &ToolContext) -> anyhow::Result<Value> {
    if !ctx.allow_write {
        anyhow::bail!("undo no permitido (requiere aprobación)");
    }
    let hash = ctx
        .last_commit
        .lock()
        .unwrap()
        .clone()
        .ok_or_else(|| anyhow::anyhow!("no hay cambio auto-commiteado que revertir"))?;
    git(ctx, &["revert", "--no-edit", &hash])?;
    *ctx.last_commit.lock().unwrap() = None;
    Ok(json!({"reverted": hash}))
}

fn string(args: &Value, key: &str) -> anyhow::Result<String> {
    args.get(key)
        .and_then(Value::as_str)
        .map(str::to_owned)
        .ok_or_else(|| anyhow::anyhow!("falta el campo {key}"))
}

fn resolve(ctx: &ToolContext, raw: &str, must_exist: bool) -> anyhow::Result<PathBuf> {
    let path = Path::new(raw);
    if path.is_absolute() {
        anyhow::bail!("ruta absoluta rechazada: {raw}");
    }
    let mut resolved = ctx.root.clone();
    for component in path.components() {
        match component {
            Component::Normal(part) => resolved.push(part),
            Component::CurDir => {}
            _ => anyhow::bail!("componente no permitido en {raw}"),
        }
    }
    let root = ctx.root.canonicalize().unwrap_or_else(|_| ctx.root.clone());
    let target = if must_exist {
        resolved
            .canonicalize()
            .map_err(|error| anyhow::anyhow!("no existe {raw}: {error}"))?
    } else {
        let parent = resolved.parent().unwrap_or(&ctx.root);
        fs::create_dir_all(parent)?;
        parent
            .canonicalize()
            .map_err(|error| anyhow::anyhow!("padre inválido de {raw}: {error}"))?
            .join(resolved.file_name().unwrap_or_default())
    };
    if !target.starts_with(&root) {
        anyhow::bail!("ruta fuera del workspace: {raw}");
    }
    Ok(target)
}

fn read(ctx: &ToolContext, args: &Value) -> anyhow::Result<Value> {
    let path = resolve(ctx, &string(args, "path")?, true)?;
    let bytes = fs::read(&path)?;
    if bytes.contains(&0) {
        anyhow::bail!("archivo binario: {}", path.display());
    }
    let content = String::from_utf8_lossy(&bytes);
    let offset = args
        .get("offset")
        .and_then(Value::as_u64)
        .unwrap_or(1)
        .max(1) as usize;
    let limit = args
        .get("limit")
        .and_then(Value::as_u64)
        .unwrap_or(2000)
        .clamp(1, 5000) as usize;
    let lines: Vec<&str> = content.lines().collect();
    let total = lines.len();
    let start = (offset - 1).min(total);
    let end = (start + limit).min(total);
    let mut rendered = String::new();
    for (index, line) in lines[start..end].iter().enumerate() {
        rendered.push_str(&format!("{:05}| {line}\n", start + index + 1));
    }
    if end < total {
        rendered.push_str(&format!(
            "\n(truncado: líneas {}-{} de {total}; usa offset={})",
            start + 1,
            end,
            end + 1
        ));
    }
    Ok(
        json!({"path": path.strip_prefix(&ctx.root).unwrap_or(&path), "content": rendered, "lines": total, "shown": end - start}),
    )
}

fn write(ctx: &ToolContext, args: &Value) -> anyhow::Result<Value> {
    if !ctx.allow_write {
        anyhow::bail!("escritura no permitida (requiere aprobación)");
    }
    let path = resolve(ctx, &string(args, "path")?, false)?;
    let content = string(args, "content")?;
    let parent = path.parent().unwrap_or(&ctx.root);
    fs::create_dir_all(parent)?;
    let tmp = parent.join(format!(
        ".aflyx-tmp-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or_default()
    ));
    fs::write(&tmp, content.as_bytes())?;
    fs::rename(&tmp, &path)?;
    Ok(json!({"path": path.strip_prefix(&ctx.root).unwrap_or(&path), "bytes": content.len()}))
}

fn edit(ctx: &ToolContext, args: &Value) -> anyhow::Result<Value> {
    if !ctx.allow_write {
        anyhow::bail!("edición no permitida (requiere aprobación)");
    }
    let path = resolve(ctx, &string(args, "path")?, true)?;
    let old = string(args, "oldString")?;
    let new = string(args, "newString")?;
    if old == new {
        anyhow::bail!("oldString y newString son iguales");
    }
    let raw = fs::read_to_string(&path)?;
    let crlf = raw.contains("\r\n");
    let normalized = raw.replace("\r\n", "\n");
    let old_norm = old.replace("\r\n", "\n");
    let new_norm = new.replace("\r\n", "\n");
    let count = normalized.matches(&old_norm).count();
    if count == 0 {
        anyhow::bail!("oldString no encontrado en {}", path.display());
    }
    let replace_all = args
        .get("replaceAll")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    if count > 1 && !replace_all {
        anyhow::bail!("oldString aparece {count} veces; usa replaceAll=true o más contexto");
    }
    let updated = if replace_all {
        normalized.replace(&old_norm, &new_norm)
    } else {
        normalized.replacen(&old_norm, &new_norm, 1)
    };
    let updated = if crlf {
        updated.replace('\n', "\r\n")
    } else {
        updated
    };
    fs::write(&path, updated)?;
    Ok(
        json!({"path": path.strip_prefix(&ctx.root).unwrap_or(&path), "replacements": if replace_all { count } else { 1 }}),
    )
}

fn shell(ctx: &ToolContext, args: &Value) -> anyhow::Result<Value> {
    if !ctx.allow_shell {
        anyhow::bail!("shell no permitido (requiere aprobación)");
    }
    let command = string(args, "command")?;
    let background = args
        .get("background")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let deny_network = !ctx.allowed_domains.is_empty();
    let plan = crate::sandbox::shell_plan(&ctx.root, &command, deny_network);
    let mut cmd = std::process::Command::new(&plan.program);
    cmd.args(&plan.args)
        .current_dir(&ctx.root)
        .env("AFLYX_SANDBOX", plan.backend)
        .stdin(std::process::Stdio::null());
    if background {
        let log_dir = shell_dir()?;
        fs::create_dir_all(&log_dir)?;
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or_default();
        let log = log_dir.join(format!("shell-{stamp}.log"));
        let out = fs::File::create(&log)?;
        let err = out.try_clone()?;
        let child = cmd.stdout(out).stderr(err).spawn()?;
        return Ok(json!({"pid": child.id(), "log": log, "background": true}));
    }
    let output = cmd.output()?;
    let mut text = String::from_utf8_lossy(&output.stdout).into_owned();
    text.push_str(&String::from_utf8_lossy(&output.stderr));
    if text.len() > MAX_OUTPUT {
        text.truncate(MAX_OUTPUT);
        text.push_str("\n(salida truncada)");
    }
    Ok(json!({"exit": output.status.code(), "output": text}))
}

fn shell_dir() -> anyhow::Result<PathBuf> {
    let config = crate::credentials::path();
    Ok(config
        .parent()
        .map(|parent| parent.join("shell"))
        .unwrap_or_else(|| PathBuf::from(".aflyx-shell")))
}

fn glob(ctx: &ToolContext, args: &Value) -> anyhow::Result<Value> {
    let pattern = string(args, "pattern")?;
    let base = match args.get("path").and_then(Value::as_str) {
        Some(path) => resolve(ctx, path, true)?,
        None => ctx.root.clone(),
    };
    let limit = args
        .get("limit")
        .and_then(Value::as_u64)
        .unwrap_or(500)
        .clamp(1, 5000) as usize;
    let mut matches = crate::tools::codemode::glob_files(&base, &pattern)?;
    let truncated = matches.len() > limit;
    matches.truncate(limit);
    Ok(json!({"matches": matches, "truncated": truncated}))
}

fn grep(ctx: &ToolContext, args: &Value) -> anyhow::Result<Value> {
    let pattern = string(args, "pattern")?;
    let base = match args.get("path").and_then(Value::as_str) {
        Some(path) => resolve(ctx, path, true)?,
        None => ctx.root.clone(),
    };
    let include = args.get("include").and_then(Value::as_str);
    let literal = args.get("literal").and_then(Value::as_bool).unwrap_or(true);
    let case_sensitive = args
        .get("caseSensitive")
        .and_then(Value::as_bool)
        .unwrap_or(true);
    let limit = args
        .get("limit")
        .and_then(Value::as_u64)
        .unwrap_or(200)
        .clamp(1, 5000) as usize;
    let needle = if case_sensitive {
        pattern.clone()
    } else {
        pattern.to_lowercase()
    };
    let files = crate::tools::codemode::glob_files(&base, "*")?;
    let mut matches = Vec::new();
    let mut truncated = false;
    for file in files {
        if let Some(include) = include {
            if !file.ends_with(include.trim_start_matches('*')) {
                continue;
            }
        }
        let path = base.join(&file);
        let Ok(content) = fs::read_to_string(&path) else {
            continue;
        };
        for (index, line) in content.lines().enumerate() {
            let haystack = if case_sensitive {
                line.to_string()
            } else {
                line.to_lowercase()
            };
            let hit = if literal {
                haystack.contains(&needle)
            } else {
                simple_regex(&haystack, &needle)
            };
            if hit {
                if matches.len() >= limit {
                    truncated = true;
                    break;
                }
                matches.push(json!({"path": file, "line": index + 1, "text": line}));
            }
        }
        if truncated {
            break;
        }
    }
    Ok(json!({"matches": matches, "truncated": truncated}))
}

/// Regex mínima: `.`, `*`, `+`, `?` y anclas. Sin backtracking catastrófico.
fn simple_regex(text: &str, pattern: &str) -> bool {
    let anchored_start = pattern.starts_with('^');
    let anchored_end = pattern.ends_with('$') && !pattern.ends_with("\\$");
    let p = pattern
        .trim_start_matches('^')
        .trim_end_matches('$')
        .chars()
        .peekable();
    let t: Vec<char> = text.chars().collect();
    let mut i = 0;
    while i <= t.len() {
        let mut ti = i;
        let mut matched = true;
        let mut probe = p.clone();
        while let Some(pc) = probe.next() {
            let quant = match probe.peek() {
                Some('*') => {
                    probe.next();
                    Some('*')
                }
                Some('+') => {
                    probe.next();
                    Some('+')
                }
                Some('?') => {
                    probe.next();
                    Some('?')
                }
                _ => None,
            };
            match quant {
                Some('*') | Some('?') => {
                    if ti < t.len() && (pc == '.' || t[ti] == pc) {
                        ti += 1;
                    }
                    if quant == Some('+') && (ti == 0 || !(pc == '.' || t.get(ti - 1) == Some(&pc)))
                    {
                        matched = false;
                        break;
                    }
                }
                Some('+') => {
                    if ti < t.len() && (pc == '.' || t[ti] == pc) {
                        ti += 1;
                        while ti < t.len() && (pc == '.' || t[ti] == pc) {
                            ti += 1;
                        }
                    } else {
                        matched = false;
                        break;
                    }
                }
                _ => {
                    if ti < t.len() && (pc == '.' || t[ti] == pc) {
                        ti += 1;
                    } else {
                        matched = false;
                        break;
                    }
                }
            }
        }
        if matched && (!anchored_end || ti == t.len()) {
            return true;
        }
        if anchored_start {
            break;
        }
        i += 1;
    }
    false
}

fn todo(ctx: &ToolContext, args: &Value) -> anyhow::Result<Value> {
    let items = args
        .get("todos")
        .and_then(Value::as_array)
        .ok_or_else(|| anyhow::anyhow!("todos debe ser una lista"))?;
    *ctx.todos.lock().unwrap() = items.clone();
    if let Some(session) = &ctx.session_id {
        let dir = crate::credentials::path()
            .parent()
            .map(|parent| parent.join("todos"))
            .unwrap_or_else(|| PathBuf::from(".aflyx-todos"));
        fs::create_dir_all(&dir)?;
        let safe: String = session
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        let file = dir.join(format!("{safe}.json"));
        let mut handle = fs::File::create(file)?;
        handle.write_all(serde_json::to_string_pretty(items)?.as_bytes())?;
    }
    Ok(json!({"todos": items}))
}

async fn webfetch(ctx: &ToolContext, args: &Value) -> anyhow::Result<Value> {
    let url = string(args, "url")?;
    if !(url.starts_with("http://") || url.starts_with("https://")) {
        anyhow::bail!("solo se admiten URLs http(s): {url}");
    }
    if let Some(host) = crate::sandbox::host_of(&url) {
        if !crate::sandbox::host_allowed(&host, &ctx.allowed_domains) {
            anyhow::bail!("dominio no permitido: {host}");
        }
    }
    let timeout = args
        .get("timeout")
        .and_then(Value::as_u64)
        .unwrap_or(30)
        .clamp(1, 120);
    let format = args
        .get("format")
        .and_then(Value::as_str)
        .unwrap_or("markdown");
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(timeout))
        .build()?;
    let response = client.get(&url).send().await?;
    let status = response.status().as_u16();
    let content_type = response
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .unwrap_or("")
        .to_string();
    let body = response.text().await?;
    let body = match format {
        "html" => body,
        "text" => strip_html(&body),
        _ => body,
    };
    let mut body = body;
    if body.len() > MAX_OUTPUT {
        body.truncate(MAX_OUTPUT);
        body.push_str("\n(contenido truncado)");
    }
    Ok(json!({"url": url, "status": status, "contentType": content_type, "content": body}))
}

fn strip_html(input: &str) -> String {
    let mut out = String::new();
    let mut in_tag = false;
    for ch in input.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn patch(ctx: &ToolContext, args: &Value) -> anyhow::Result<Value> {
    if !ctx.allow_write {
        anyhow::bail!("patch no permitido (requiere aprobación)");
    }
    let text = string(args, "patchText")?;
    let mut applied = Vec::new();
    let mut current: Option<(PathBuf, Vec<String>)> = None;
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("+++ ") {
            if let Some((path, _)) = current.take() {
                applied.push(path);
            }
            let raw = rest.split('\t').next().unwrap_or(rest).trim();
            let raw = raw.strip_prefix("b/").unwrap_or(raw);
            let path = resolve(ctx, raw, false)?;
            current = Some((path, Vec::new()));
        } else if let Some((_, buffer)) = current.as_mut() {
            if line.starts_with("@@") || line.starts_with("---") {
                continue;
            }
            if let Some(rest) = line.strip_prefix('+') {
                buffer.push(rest.to_string());
            } else if let Some(rest) = line.strip_prefix(' ') {
                buffer.push(rest.to_string());
            } else if line.starts_with('-') {
                // línea eliminada: no se añade al resultado
            }
        }
    }
    if let Some((path, buffer)) = current.take() {
        let content = buffer.join("\n") + "\n";
        fs::write(&path, content)?;
        applied.push(path);
    }
    if applied.is_empty() {
        anyhow::bail!("patch sin archivos aplicables");
    }
    Ok(
        json!({"applied": applied.iter().map(|p| p.strip_prefix(&ctx.root).unwrap_or(p).display().to_string()).collect::<Vec<_>>()}),
    )
}

fn skill(ctx: &ToolContext, args: &Value) -> anyhow::Result<Value> {
    let name = string(args, "name")?;
    let skill = ctx
        .skills
        .iter()
        .find(|skill| skill.metadata.name == name)
        .ok_or_else(|| anyhow::anyhow!("skill no encontrada: {name}"))?;
    let instructions = fs::read_to_string(&skill.instruction_file)?;
    Ok(json!({
        "name": skill.metadata.name,
        "description": skill.metadata.description,
        "root": skill.root,
        "instructions": instructions
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctx(tag: &str) -> ToolContext {
        let root = std::env::temp_dir().join(format!("aflyx-tools-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        ToolContext::new(root)
    }

    #[tokio::test]
    async fn read_write_edit_y_limites() {
        let ctx = ctx("rw").with_permissions(true, false);
        execute(
            &ctx,
            "write",
            &json!({"path":"a.txt","content":"uno\ndos\ntres\n"}),
        )
        .await
        .unwrap();
        let read = execute(&ctx, "read", &json!({"path":"a.txt","offset":2,"limit":1}))
            .await
            .unwrap();
        assert!(read["content"].as_str().unwrap().contains("00002| dos"));
        assert_eq!(read["lines"], 3);
        execute(
            &ctx,
            "edit",
            &json!({"path":"a.txt","oldString":"dos","newString":"DOS"}),
        )
        .await
        .unwrap();
        assert_eq!(
            fs::read_to_string(ctx.root.join("a.txt")).unwrap(),
            "uno\nDOS\ntres\n"
        );
        let err = execute(
            &ctx,
            "edit",
            &json!({"path":"a.txt","oldString":"nope","newString":"x"}),
        )
        .await
        .unwrap_err();
        assert!(err.to_string().contains("no encontrado"));
    }

    #[tokio::test]
    async fn rutas_fuera_del_workspace_se_rechazan() {
        let ctx = ctx("path").with_permissions(true, false);
        let err = execute(&ctx, "write", &json!({"path":"../fuera.txt","content":"x"}))
            .await
            .unwrap_err();
        assert!(err.to_string().contains("no permitido") || err.to_string().contains("fuera"));
    }

    #[tokio::test]
    async fn grep_glob_patch_y_shell_reales() {
        let ctx = ctx("misc").with_permissions(true, true);
        fs::write(ctx.root.join("a.rs"), "fn main() {}\n// TODO real\n").unwrap();
        fs::write(ctx.root.join("b.txt"), "hola\n").unwrap();
        let glob = execute(&ctx, "glob", &json!({"pattern":"*.rs"}))
            .await
            .unwrap();
        assert_eq!(glob["matches"][0], "a.rs");
        let grep = execute(&ctx, "grep", &json!({"pattern":"TODO"}))
            .await
            .unwrap();
        assert_eq!(grep["matches"][0]["path"], "a.rs");
        execute(&ctx, "patch", &json!({"patchText":"--- a/a.rs\n+++ b/a.rs\n@@ -1,2 +1,2 @@\n fn main() {}\n-// TODO real\n+// HECHO real\n"})).await.unwrap();
        assert!(
            fs::read_to_string(ctx.root.join("a.rs"))
                .unwrap()
                .contains("HECHO")
        );
        let shell = execute(&ctx, "shell", &json!({"command":"printf hola"}))
            .await
            .unwrap();
        assert_eq!(shell["output"], "hola");
        let denied = ToolContext::new(ctx.root.clone());
        let err = execute(&denied, "shell", &json!({"command":"printf x"}))
            .await
            .unwrap_err();
        assert!(err.to_string().contains("no permitido"));
    }

    #[tokio::test]
    async fn auto_commit_y_undo_semantico() {
        let ctx = ctx("commit")
            .with_permissions(true, false)
            .with_auto_commit(true);
        let git = |args: &[&str]| {
            let out = std::process::Command::new("git")
                .args(args)
                .current_dir(&ctx.root)
                .output()
                .unwrap();
            assert!(
                out.status.success(),
                "{}",
                String::from_utf8_lossy(&out.stderr)
            );
        };
        git(&["init", "-q"]);
        git(&["config", "user.email", "test@example.com"]);
        git(&["config", "user.name", "Test"]);
        fs::write(ctx.root.join("base.txt"), "base\n").unwrap();
        git(&["add", "-A"]);
        git(&["commit", "-q", "-m", "inicial"]);

        let result = execute(
            &ctx,
            "write",
            &json!({"path":"nuevo.txt","content":"hola\n"}),
        )
        .await
        .unwrap();
        assert!(result["commit"].as_str().unwrap().len() >= 7);
        assert_eq!(
            fs::read_to_string(ctx.root.join("nuevo.txt")).unwrap(),
            "hola\n"
        );

        let undone = execute(&ctx, "undo", &json!({})).await.unwrap();
        assert_eq!(undone["reverted"], result["commit"]);
        assert!(
            !ctx.root.join("nuevo.txt").exists(),
            "undo debe revertir el archivo"
        );
    }

    #[tokio::test]
    async fn todo_persiste_por_sesion() {
        let ctx = ctx("todo").with_session("s1");
        let value = execute(
            &ctx,
            "todo",
            &json!({"todos":[{"content":"hacer","status":"pending"}]}),
        )
        .await
        .unwrap();
        assert_eq!(value["todos"][0]["content"], "hacer");
        let file = crate::credentials::path()
            .parent()
            .unwrap()
            .join("todos/s1.json");
        assert!(file.exists());
        let _ = fs::remove_file(file);
    }
}
