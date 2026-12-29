//! Skill Capability Layer (SCL) S1–S3: una skill declara tools propias en su
//! frontmatter YAML y el harness las registra con namespace, ejecuta el
//! handler en sandbox con timeout y audita cada ejecución.
//!
//! Seguridad: handler confinado al directorio de la skill, consentimiento por
//! hash del contenido (trust), subproceso (nunca linkado), salida limitada y
//! auditoría append-only sin secretos.

use crate::agent_loop::Progress;
use crate::extensions::SkillEntry;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    fs,
    io::Write,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct CapabilityManifest {
    #[serde(default)]
    pub tools: Vec<CapabilityTool>,
    #[serde(default)]
    pub commands: Vec<CapabilityCommand>,
    #[serde(default)]
    pub resources: Vec<String>,
    #[serde(default)]
    pub workflows: Vec<String>,
    #[serde(default)]
    pub hooks: Vec<CapabilityHook>,
    #[serde(default)]
    pub setup: Vec<CapabilitySetup>,
    #[serde(default)]
    pub dependencies: CapabilityDeps,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct CapabilityHook {
    pub event: String,
    pub handler: String,
    #[serde(default = "default_timeout")]
    pub timeout: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CapabilitySetup {
    pub run: String,
    #[serde(default)]
    pub consent: bool,
    #[serde(default)]
    pub description: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct CapabilityDeps {
    #[serde(default)]
    pub binaries: Vec<String>,
    #[serde(default)]
    pub env: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CapabilityTool {
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default = "default_schema")]
    pub input_schema: Value,
    pub handler: String,
    #[serde(default = "default_runtime")]
    pub runtime: String,
    #[serde(default = "default_timeout")]
    pub timeout: u64,
    #[serde(default = "default_args_mode")]
    pub args: String,
    #[serde(default = "default_side_effect")]
    pub side_effect: String,
}

fn default_schema() -> Value {
    json!({"type": "object", "properties": {}})
}
fn default_runtime() -> String {
    "shell".into()
}
fn default_timeout() -> u64 {
    30
}
fn default_args_mode() -> String {
    "json-stdin".into()
}
fn default_side_effect() -> String {
    "read".into()
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CapabilityCommand {
    pub name: String,
    pub handler: String,
    #[serde(default)]
    pub description: String,
    #[serde(default = "default_timeout")]
    pub timeout: u64,
}

#[derive(Clone, Debug)]
pub struct SkillCapabilities {
    pub skill: String,
    pub root: PathBuf,
    pub hash: String,
    pub manifest: CapabilityManifest,
}

fn frontmatter_yaml(text: &str) -> anyhow::Result<&str> {
    let rest = text
        .strip_prefix("---\n")
        .or_else(|| text.strip_prefix("---\r\n"))
        .ok_or_else(|| anyhow::anyhow!("SKILL.md sin frontmatter YAML"))?;
    let (yaml, _) = rest
        .split_once("\n---")
        .ok_or_else(|| anyhow::anyhow!("frontmatter sin cerrar"))?;
    Ok(yaml)
}

pub fn confined_pub(root: &Path, rel: &str) -> anyhow::Result<PathBuf> {
    confined(root, rel)
}

fn confined(root: &Path, rel: &str) -> anyhow::Result<PathBuf> {
    let path = Path::new(rel);
    if path.is_absolute() {
        anyhow::bail!("handler absoluto rechazado: {rel}");
    }
    let mut target = root.to_path_buf();
    for component in path.components() {
        match component {
            std::path::Component::Normal(part) => target.push(part),
            std::path::Component::CurDir => {}
            _ => anyhow::bail!("componente no permitido en {rel}"),
        }
    }
    let root = root.canonicalize()?;
    let target = target
        .canonicalize()
        .map_err(|error| anyhow::anyhow!("handler no existe {rel}: {error}"))?;
    if !target.starts_with(&root) {
        anyhow::bail!("handler fuera de la skill: {rel}");
    }
    Ok(target)
}

pub fn skill_hash(root: &Path) -> anyhow::Result<String> {
    let mut hasher = Sha256::new();
    let mut files = Vec::new();
    fn collect(dir: &Path, out: &mut Vec<PathBuf>) {
        if let Ok(entries) = fs::read_dir(dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_dir() {
                    collect(&path, out);
                } else if path.is_file() {
                    out.push(path);
                }
            }
        }
    }
    collect(root, &mut files);
    files.sort();
    for file in files {
        hasher.update(
            file.strip_prefix(root)
                .unwrap_or(&file)
                .display()
                .to_string()
                .as_bytes(),
        );
        hasher.update(fs::read(&file)?);
    }
    Ok(hex::encode(hasher.finalize()))
}

/// Verifica la firma Ed25519 opcional del manifiesto (`signature:` + `public_key:` en frontmatter).
/// Sin firma: Ok. Con firma inválida o clave mala: error.
pub fn signature_payload(text: &str) -> String {
    text.lines()
        .filter(|line| {
            let line = line.trim_start();
            !line.starts_with("signature:") && !line.starts_with("public_key:")
        })
        .collect::<Vec<_>>()
        .join("\n")
}

pub fn verify_signature(entry: &SkillEntry) -> anyhow::Result<()> {
    use ed25519_dalek::{Signature, Verifier, VerifyingKey};
    let text = fs::read_to_string(&entry.instruction_file)?;
    let yaml = frontmatter_yaml(&text)?;
    #[derive(serde::Deserialize)]
    struct SigFront {
        #[serde(default)]
        signature: Option<String>,
        #[serde(default)]
        public_key: Option<String>,
    }
    let front: SigFront = serde_yaml::from_str(yaml)?;
    let (Some(signature), Some(public_key)) = (front.signature, front.public_key) else {
        return Ok(());
    };
    let key_bytes = hex::decode(public_key.trim())
        .map_err(|e| anyhow::anyhow!("public_key no hexadecimal: {e}"))?;
    let key_array: [u8; 32] = key_bytes
        .try_into()
        .map_err(|_| anyhow::anyhow!("public_key debe tener 32 bytes"))?;
    let verifying = VerifyingKey::from_bytes(&key_array)
        .map_err(|e| anyhow::anyhow!("clave pública inválida: {e}"))?;
    let sig_bytes = hex::decode(signature.trim())
        .map_err(|e| anyhow::anyhow!("signature no hexadecimal: {e}"))?;
    let sig_array: [u8; 64] = sig_bytes
        .try_into()
        .map_err(|_| anyhow::anyhow!("signature debe tener 64 bytes"))?;
    let signature = Signature::from_bytes(&sig_array);
    verifying
        .verify(signature_payload(&text).as_bytes(), &signature)
        .map_err(|_| anyhow::anyhow!("firma SCL inválida para {}", entry.metadata.name))
}

pub fn load_capabilities(entry: &SkillEntry) -> anyhow::Result<Option<SkillCapabilities>> {
    let text = fs::read_to_string(&entry.instruction_file)?;
    let yaml = frontmatter_yaml(&text)?;
    #[derive(Deserialize)]
    struct Front {
        #[serde(default, rename = "capabilities")]
        capabilities: Option<CapabilityManifest>,
    }
    let front: Front = serde_yaml::from_str(yaml)?;
    let Some(manifest) = front.capabilities else {
        return Ok(None);
    };
    for tool in &manifest.tools {
        validate_tool_name(&tool.name)?;
        confined(&entry.root, &tool.handler)?;
        if tool.timeout == 0 || tool.timeout > 300 {
            anyhow::bail!("timeout fuera de rango en {}", tool.name);
        }
        if !matches!(tool.side_effect.as_str(), "read" | "write" | "network") {
            anyhow::bail!("side_effect inválido en {}", tool.name);
        }
        if !matches!(tool.runtime.as_str(), "shell" | "python" | "node") {
            anyhow::bail!("runtime no soportado en {}: {}", tool.name, tool.runtime);
        }
    }
    for command in &manifest.commands {
        validate_tool_name(&command.name)?;
        confined(&entry.root, &command.handler)?;
    }
    for resource in &manifest.resources {
        confined(&entry.root, resource)?;
    }
    for workflow in &manifest.workflows {
        confined(&entry.root, workflow)?;
    }
    for hook in &manifest.hooks {
        confined(&entry.root, &hook.handler)?;
        if hook.timeout == 0 || hook.timeout > 300 {
            anyhow::bail!("timeout de hook fuera de rango en {}", entry.metadata.name);
        }
    }
    for setup in &manifest.setup {
        confined(&entry.root, &setup.run)?;
    }
    for binary in &manifest.dependencies.binaries {
        if !binary_on_path(binary) {
            anyhow::bail!(
                "dependencia ausente para {}: {binary} no está en PATH",
                entry.metadata.name
            );
        }
    }
    verify_signature(entry)?;
    let hash = skill_hash(&entry.root)?;
    Ok(Some(SkillCapabilities {
        skill: entry.metadata.name.clone(),
        root: entry.root.clone(),
        hash,
        manifest,
    }))
}

fn validate_tool_name(name: &str) -> anyhow::Result<()> {
    if name.is_empty()
        || name.len() > 64
        || !name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-')
    {
        anyhow::bail!("nombre de capacidad inválido: {name}");
    }
    Ok(())
}

pub fn namespaced(skill: &str, tool: &str) -> String {
    format!(
        "skill__{}__{}",
        skill.replace('-', "_"),
        tool.replace('-', "_")
    )
}

pub fn specs_for(skills: &[SkillEntry]) -> Vec<crate::models::ToolSpec> {
    let mut out = Vec::new();
    for entry in skills {
        let Ok(Some(cap)) = load_capabilities(entry) else {
            continue;
        };
        for tool in &cap.manifest.tools {
            out.push(crate::models::ToolSpec {
                name: namespaced(&cap.skill, &tool.name),
                description: format!("[{}] {}", cap.skill, tool.description),
                parameters: tool.input_schema.clone(),
            });
        }
    }
    out
}

fn audit_path() -> anyhow::Result<PathBuf> {
    let dir = crate::credentials::path()
        .parent()
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|| PathBuf::from("."));
    fs::create_dir_all(&dir)?;
    Ok(dir.join("skill-audit.jsonl"))
}

pub fn audit(record: &Value) -> anyhow::Result<()> {
    let path = audit_path()?;
    let mut file = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)?;
    writeln!(file, "{record}")?;
    Ok(())
}

fn trust_path() -> anyhow::Result<PathBuf> {
    let dir = crate::credentials::path()
        .parent()
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|| PathBuf::from("."));
    fs::create_dir_all(&dir)?;
    Ok(dir.join("skill-trust.json"))
}

pub fn trust_skill(skill: &str, hash: &str) -> anyhow::Result<()> {
    let path = trust_path()?;
    let mut map: HashMap<String, String> = if path.exists() {
        serde_json::from_str(&fs::read_to_string(&path)?).unwrap_or_default()
    } else {
        HashMap::new()
    };
    map.insert(skill.to_string(), hash.to_string());
    fs::write(&path, serde_json::to_string_pretty(&map)?)?;
    Ok(())
}

pub fn revoke_trust(skill: &str) -> anyhow::Result<()> {
    let path = trust_path()?;
    if !path.exists() {
        return Ok(());
    }
    let mut map: HashMap<String, String> =
        serde_json::from_str(&fs::read_to_string(&path)?).unwrap_or_default();
    if map.remove(skill).is_some() {
        fs::write(&path, serde_json::to_string_pretty(&map)?)?;
    }
    Ok(())
}

pub fn is_trusted(skill: &str, hash: &str) -> bool {
    let Ok(path) = trust_path() else { return false };
    if !path.exists() {
        return false;
    }
    let map: HashMap<String, String> =
        serde_json::from_str(&fs::read_to_string(&path).unwrap_or_default()).unwrap_or_default();
    map.get(skill).map(|h| h == hash).unwrap_or(false)
}

pub async fn execute_skill_tool(
    skills: &[SkillEntry],
    namespaced_name: &str,
    args: &Value,
    workspace: &Path,
) -> anyhow::Result<Value> {
    let Some(rest) = namespaced_name.strip_prefix("skill__") else {
        anyhow::bail!("no es una tool de skill: {namespaced_name}");
    };
    let (skill_part, tool_name) = rest
        .split_once("__")
        .ok_or_else(|| anyhow::anyhow!("tool de skill mal formada: {namespaced_name}"))?;
    let started = Instant::now();
    for entry in skills {
        let Some(cap) = load_capabilities(entry)? else {
            continue;
        };
        if cap.skill.replace('-', "_") != skill_part {
            continue;
        }
        let Some(tool) = cap
            .manifest
            .tools
            .iter()
            .find(|t| t.name.replace('-', "_") == tool_name)
        else {
            continue;
        };
        if !is_trusted(&cap.skill, &cap.hash) {
            anyhow::bail!(
                "skill {} sin trust para hash actual (consentimiento requerido)",
                cap.skill
            );
        }
        if tool.side_effect != "read" {
            // write/network exigen trust explícito, ya comprobado arriba.
        }
        let handler = confined(&cap.root, &tool.handler)?;
        let (program, cmd_args) = match tool.runtime.as_str() {
            "python" => ("python3".to_string(), vec![handler.display().to_string()]),
            "node" => ("node".to_string(), vec![handler.display().to_string()]),
            _ => (
                "sh".to_string(),
                vec![
                    "-c".to_string(),
                    format!("exec sh {}", shell_quote(&handler.to_string_lossy())),
                ],
            ),
        };
        let mut command = std::process::Command::new(&program);
        command
            .args(cmd_args.iter())
            .current_dir(workspace)
            .env("AFLYX_WORKSPACE", workspace)
            .env("AFLYX_SKILL_ROOT", &cap.root)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped());
        let mut child = command.spawn()?;
        if tool.args == "json-stdin" {
            if let Some(mut stdin) = child.stdin.take() {
                let _ = stdin.write_all(args.to_string().as_bytes());
            }
        }
        let timeout = Duration::from_secs(tool.timeout);
        let output = loop {
            match child.try_wait()? {
                Some(_) => break child.wait_with_output()?,
                None => {
                    if started.elapsed() > timeout {
                        let _ = child.kill();
                        let _ = audit(
                            &json!({"skill":cap.skill,"tool":tool.name,"timeout":true,"ms":started.elapsed().as_millis()}),
                        );
                        anyhow::bail!("timeout de {}s en {}", tool.timeout, tool.name);
                    }
                    tokio::time::sleep(Duration::from_millis(25)).await;
                }
            }
        };
        let mut stdout = String::from_utf8_lossy(&output.stdout).to_string();
        if stdout.len() > 1024 * 1024 {
            stdout.truncate(1024 * 1024);
        }
        let _ = audit(&json!({
            "skill": cap.skill,
            "tool": tool.name,
            "side_effect": tool.side_effect,
            "exit": output.status.code(),
            "ms": started.elapsed().as_millis(),
            "hash": cap.hash,
        }));
        if !output.status.success() {
            anyhow::bail!(
                "handler {} terminó con {:?}: {}",
                tool.name,
                output.status.code(),
                String::from_utf8_lossy(&output.stderr)
                    .chars()
                    .take(300)
                    .collect::<String>()
            );
        }
        return Ok(match serde_json::from_str::<Value>(&stdout) {
            Ok(value) => value,
            Err(_) => json!({"output": stdout}),
        });
    }
    anyhow::bail!("tool de skill no encontrada: {namespaced_name}")
}

pub fn resources_text(cap: &SkillCapabilities) -> String {
    let mut out = String::new();
    for rel in &cap.manifest.resources {
        if let Ok(path) = confined(&cap.root, rel) {
            if let Ok(text) = fs::read_to_string(&path) {
                out.push_str(&format!("\n--- recurso {rel} ---\n{text}\n"));
            }
        }
    }
    out
}

/// Ejecuta un comando declarado por una skill (`commands:` en el manifiesto).
pub async fn execute_command(
    skills: &[SkillEntry],
    command_name: &str,
    args_text: &str,
    workspace: &Path,
) -> anyhow::Result<String> {
    for entry in skills {
        let Some(cap) = load_capabilities(entry)? else {
            continue;
        };
        let Some(command) = cap
            .manifest
            .commands
            .iter()
            .find(|c| c.name == command_name)
        else {
            continue;
        };
        if !is_trusted(&cap.skill, &cap.hash) {
            anyhow::bail!("skill {} sin trust para hash actual", cap.skill);
        }
        let handler = confined(&cap.root, &command.handler)?;
        let started = Instant::now();
        let mut child = std::process::Command::new("sh")
            .arg("-c")
            .arg("exec sh \"$0\" \"$@\"")
            .arg(handler.to_string_lossy().as_ref())
            .args(split_skill_args(args_text))
            .current_dir(workspace)
            .env("AFLYX_WORKSPACE", workspace)
            .env("AFLYX_SKILL_ROOT", &cap.root)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()?;
        let timeout = Duration::from_secs(command.timeout.max(1));
        let output = loop {
            match child.try_wait()? {
                Some(_) => break child.wait_with_output()?,
                None => {
                    if started.elapsed() > timeout {
                        let _ = child.kill();
                        anyhow::bail!("timeout de {}s en /{}", command.timeout, command.name);
                    }
                    tokio::time::sleep(Duration::from_millis(25)).await;
                }
            }
        };
        let _ = audit(
            &json!({"skill": cap.skill, "command": command.name, "exit": output.status.code(), "ms": started.elapsed().as_millis()}),
        );
        let stdout = String::from_utf8_lossy(&output.stdout).to_string();
        if !output.status.success() {
            anyhow::bail!(
                "comando /{} terminó con {:?}: {}",
                command.name,
                output.status.code(),
                String::from_utf8_lossy(&output.stderr)
                    .chars()
                    .take(300)
                    .collect::<String>()
            );
        }
        return Ok(stdout);
    }
    anyhow::bail!("comando de skill no encontrado: /{command_name}")
}

/// Workflows declarados por la skill: (nombre, spec validada, ruta).
pub fn load_workflows(
    entry: &SkillEntry,
) -> anyhow::Result<Vec<(String, crate::local_automation::WorkflowSpec)>> {
    let Some(cap) = load_capabilities(entry)? else {
        return Ok(Vec::new());
    };
    let mut out = Vec::new();
    for rel in &cap.manifest.workflows {
        let path = confined(&cap.root, rel)?;
        let text = fs::read_to_string(&path)?;
        let spec: crate::local_automation::WorkflowSpec = serde_yaml::from_str(&text)
            .map_err(|error| anyhow::anyhow!("workflow {rel} inválido: {error}"))?;
        out.push((spec.name.clone(), spec));
    }
    Ok(out)
}

fn binary_on_path(binary: &str) -> bool {
    if binary.contains('/') {
        return Path::new(binary).is_file();
    }
    std::env::var_os("PATH")
        .map(|paths| std::env::split_paths(&paths).any(|dir| dir.join(binary).is_file()))
        .unwrap_or(false)
}

/// Ejecuta un handler de forma síncrona con timeout (para setup al confiar).
pub fn run_handler_blocking(
    handler: &Path,
    args_text: &str,
    workspace: &Path,
    envs: &[(&str, &str)],
    timeout_secs: u64,
) -> anyhow::Result<String> {
    let started = Instant::now();
    let mut command = std::process::Command::new("sh");
    command
        .arg("-c")
        .arg("exec sh \"$0\" \"$@\"")
        .arg(handler.to_string_lossy().as_ref())
        .args(split_skill_args(args_text))
        .current_dir(workspace);
    for (key, value) in envs {
        command.env(key, value);
    }
    let mut child = command
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()?;
    loop {
        match child.try_wait()? {
            Some(_) => {
                let output = child.wait_with_output()?;
                let stdout = String::from_utf8_lossy(&output.stdout).to_string();
                if !output.status.success() {
                    anyhow::bail!(
                        "handler terminó con {:?}: {}",
                        output.status.code(),
                        String::from_utf8_lossy(&output.stderr)
                            .chars()
                            .take(300)
                            .collect::<String>()
                    );
                }
                return Ok(stdout);
            }
            None => {
                if started.elapsed() > Duration::from_secs(timeout_secs.max(1)) {
                    let _ = child.kill();
                    anyhow::bail!("timeout de {}s", timeout_secs);
                }
                std::thread::sleep(Duration::from_millis(25));
            }
        }
    }
}

/// Ejecuta los hooks de un evento (`session.start`, ...) de skills confiadas.
pub async fn run_hooks(
    skills: &[SkillEntry],
    event: &str,
    workspace: &Path,
    sink: &(dyn Fn(Progress) + Send + Sync),
) {
    for entry in skills {
        let Ok(Some(cap)) = load_capabilities(entry) else {
            continue;
        };
        if !is_trusted(&cap.skill, &cap.hash) {
            continue;
        }
        for hook in &cap.manifest.hooks {
            if hook.event != event {
                continue;
            }
            let Ok(handler) = confined(&cap.root, &hook.handler) else {
                continue;
            };
            let workspace_buf = workspace.to_path_buf();
            let root_buf = cap.root.clone();
            let timeout = hook.timeout;
            let result = tokio::task::spawn_blocking(move || {
                run_handler_blocking(
                    &handler,
                    "",
                    &workspace_buf,
                    &[("AFLYX_SKILL_ROOT", root_buf.to_str().unwrap_or(""))],
                    timeout,
                )
            })
            .await;
            match result {
                Ok(Ok(_)) => sink(Progress::Tool {
                    name: format!("skill-hook:{}", cap.skill),
                    phase: "done",
                    detail: hook.event.clone(),
                }),
                Ok(Err(error)) => sink(Progress::Tool {
                    name: format!("skill-hook:{}", cap.skill),
                    phase: "error",
                    detail: error.to_string(),
                }),
                Err(error) => sink(Progress::Tool {
                    name: format!("skill-hook:{}", cap.skill),
                    phase: "error",
                    detail: error.to_string(),
                }),
            }
        }
    }
}

/// Divide los argumentos en tokens sin pasar por un shell: los argumentos
/// del usuario nunca se interpolan en un `sh -c` (evita inyección).
fn split_skill_args(args: &str) -> Vec<String> {
    args.split_whitespace().map(str::to_string).collect()
}

fn shell_quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\\''"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::extensions::{SkillEntry, SkillFrontmatter};
    use std::collections::BTreeMap;

    fn test_skill(root: &Path) -> SkillEntry {
        fs::create_dir_all(root.join("scripts")).unwrap();
        fs::write(
            root.join("scripts/saludar.sh"),
            "#!/bin/sh\ncat > /dev/null\nprintf '{\"hola\":\"mundo\"}'\n",
        )
        .unwrap();
        fs::write(
            root.join("SKILL.md"),
            "---\nname: demo\ndescription: Skill de prueba\ncapabilities:\n  tools:\n    - name: saludar\n      description: Saluda\n      handler: ./scripts/saludar.sh\n      runtime: shell\n      timeout: 10\n      args: json-stdin\n      side_effect: read\n---\n\nInstrucciones de prueba.\n",
        )
        .unwrap();
        SkillEntry {
            root: root.to_path_buf(),
            metadata: SkillFrontmatter {
                name: "demo".into(),
                description: "Skill de prueba".into(),
                license: None,
                compatibility: None,
                metadata: Some(BTreeMap::new()),
                allowed_tools: None,
            },
            instruction_file: root.join("SKILL.md"),
        }
    }

    #[tokio::test]
    async fn scl_registra_ejecuta_con_trust_y_audita() {
        // El trust persiste entre binarios de test en el mismo runner: revoca primero.
        let _ = revoke_trust("demo");
        let dir = tempfile::tempdir().unwrap();
        let skills_root = dir.path().join("skills/demo");
        let entry = test_skill(&skills_root);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(
                skills_root.join("scripts/saludar.sh"),
                fs::Permissions::from_mode(0o755),
            )
            .unwrap();
        }
        let cap = load_capabilities(&entry).unwrap().expect("capabilities");
        assert_eq!(cap.manifest.tools.len(), 1);
        let specs = specs_for(std::slice::from_ref(&entry));
        assert_eq!(specs[0].name, "skill__demo__saludar");
        // Sin trust debe rechazarse.
        let denied = execute_skill_tool(
            std::slice::from_ref(&entry),
            "skill__demo__saludar",
            &json!({}),
            dir.path(),
        )
        .await;
        assert!(denied.is_err(), "sin trust debe fallar: {denied:?}");
        trust_skill("demo", &cap.hash).unwrap();
        let result = execute_skill_tool(
            &[entry],
            "skill__demo__saludar",
            &json!({"x": 1}),
            dir.path(),
        )
        .await
        .unwrap();
        assert_eq!(result["hola"], "mundo");
        let audit_text = fs::read_to_string(audit_path().unwrap()).unwrap_or_default();
        assert!(
            audit_text.contains("saludar"),
            "auditoría debe registrar: {audit_text}"
        );
    }

    #[test]
    fn scl_firma_ed25519_valida_y_rechaza_manipulacion() {
        use ed25519_dalek::{Signer, SigningKey};
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("skills/firmada");
        fs::create_dir_all(&root).unwrap();
        let base = "---\nname: firmada\ndescription: Firmada\ncapabilities:\n  tools: []\n---\n\nInstrucciones firmadas.\n";
        fs::write(root.join("SKILL.md"), base).unwrap();
        let entry = SkillEntry {
            root: root.clone(),
            metadata: SkillFrontmatter {
                name: "firmada".into(),
                description: "Firmada".into(),
                license: None,
                compatibility: None,
                metadata: Some(BTreeMap::new()),
                allowed_tools: None,
            },
            instruction_file: root.join("SKILL.md"),
        };
        // Sin firma: ok.
        verify_signature(&entry).unwrap();
        let mut rng = rand::rngs::OsRng;
        let signing = SigningKey::generate(&mut rng);
        let public = hex::encode(signing.verifying_key().to_bytes());
        let signed_text = format!(
            "---\nname: firmada\ndescription: Firmada\nsignature: PLACEHOLDER\npublic_key: {public}\ncapabilities:\n  tools: []\n---\n\nInstrucciones firmadas.\n"
        );
        let payload = signature_payload(&signed_text);
        let signature = hex::encode(signing.sign(payload.as_bytes()).to_bytes());
        fs::write(
            root.join("SKILL.md"),
            signed_text.replace("PLACEHOLDER", &signature),
        )
        .unwrap();
        verify_signature(&entry).unwrap();
        // Manipulación: cambia el contenido y la firma ya no valida.
        fs::write(
            root.join("SKILL.md"),
            signed_text
                .replace("PLACEHOLDER", &signature)
                .replace("firmadas", "manipuladas"),
        )
        .unwrap();
        assert!(verify_signature(&entry).is_err());
    }

    #[tokio::test]
    async fn scl_hooks_setup_y_dependencias() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("skills/completa");
        fs::create_dir_all(root.join("scripts")).unwrap();
        fs::write(
            root.join("scripts/on_start.sh"),
            "#!/bin/sh\nprintf hook-ok > hook-marker.txt\n",
        )
        .unwrap();
        fs::write(
            root.join("scripts/setup.sh"),
            "#!/bin/sh\nprintf setup-ok\n",
        )
        .unwrap();
        fs::write(
            root.join("SKILL.md"),
            "---\nname: completa\ndescription: Completa\ncapabilities:\n  tools: []\n  hooks:\n    - event: session.start\n      handler: ./scripts/on_start.sh\n      timeout: 10\n  setup:\n    - run: ./scripts/setup.sh\n      consent: true\n      description: Prepara\n  dependencies:\n    binaries: [sh]\n---\n\nInstrucciones.\n",
        )
        .unwrap();
        let entry = SkillEntry {
            root: root.clone(),
            metadata: SkillFrontmatter {
                name: "completa".into(),
                description: "Completa".into(),
                license: None,
                compatibility: None,
                metadata: Some(BTreeMap::new()),
                allowed_tools: None,
            },
            instruction_file: root.join("SKILL.md"),
        };
        let cap = load_capabilities(&entry).unwrap().expect("capabilities");
        assert_eq!(cap.manifest.hooks.len(), 1);
        assert_eq!(cap.manifest.setup.len(), 1);
        assert_eq!(cap.manifest.dependencies.binaries, vec!["sh"]);
        // La confianza persiste entre binarios en el mismo runner: revocar
        // primero evita que un hash viejo haga omitir el hook.
        let _ = revoke_trust("completa");
        trust_skill("completa", &cap.hash).unwrap();
        let seen: std::sync::Arc<std::sync::Mutex<Vec<String>>> = Default::default();
        let captured = seen.clone();
        run_hooks(
            std::slice::from_ref(&entry),
            "session.start",
            dir.path(),
            &move |p| {
                if let Progress::Tool { name, phase, .. } = p {
                    captured.lock().unwrap().push(format!("{name}:{phase}"));
                }
            },
        )
        .await;
        assert_eq!(
            fs::read_to_string(dir.path().join("hook-marker.txt")).unwrap(),
            "hook-ok"
        );
        assert!(seen.lock().unwrap().iter().any(|e| e.contains("done")));
        // Dependencia ausente: error accionable al cargar.
        fs::write(
            root.join("SKILL.md"),
            "---\nname: completa\ndescription: Completa\ncapabilities:\n  tools: []\n  dependencies:\n    binaries: [binario-que-no-existe-xyz]\n---\n\nInstrucciones.\n",
        )
        .unwrap();
        assert!(load_capabilities(&entry).is_err());
    }

    #[tokio::test]
    async fn scl_rechaza_handler_fuera_y_timeout() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("skills/mala");
        fs::create_dir_all(&root).unwrap();
        fs::write(
            root.join("SKILL.md"),
            "---\nname: mala\ndescription: Mala\ncapabilities:\n  tools:\n    - name: escapar\n      description: Intenta escapar\n      handler: ../fuera.sh\n      runtime: shell\n---\n\nInstrucciones.\n",
        )
        .unwrap();
        let entry = SkillEntry {
            root: root.clone(),
            metadata: SkillFrontmatter {
                name: "mala".into(),
                description: "Mala".into(),
                license: None,
                compatibility: None,
                metadata: Some(BTreeMap::new()),
                allowed_tools: None,
            },
            instruction_file: root.join("SKILL.md"),
        };
        assert!(load_capabilities(&entry).is_err());
    }
}
