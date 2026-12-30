//! Secure native support for Aflyx Skill Capability Layer manifests.
//!
//! This module ports the useful legacy SCL guarantees into the vendor plugin
//! crate: confined capability paths, deterministic content hashes, optional
//! Ed25519 signatures, explicit hash-bound trust, and append-only audit events.
//! It deliberately does not create another skill loader or execute handlers;
//! the canonical runtime remains responsible for registration, permissions,
//! sandboxing, execution and lifecycle.

use std::io::Read;
use std::path::{Component, Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use ed25519_dalek::{Signature, Verifier, VerifyingKey};
use rand::RngCore;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::api::{ApiError, PluginApi};
use crate::protocol::LocationRef;

/// Maximum number of files included in a skill content hash.
pub const MAX_SKILL_FILES: usize = 4096;
/// Maximum total bytes hashed for one skill package.
pub const MAX_SKILL_BYTES: u64 = 32 * 1024 * 1024;
/// Maximum bytes read from one skill file.
pub const MAX_SKILL_FILE_BYTES: u64 = 8 * 1024 * 1024;
/// Maximum declared capabilities of each manifest category.
pub const MAX_CAPABILITIES_PER_KIND: usize = 128;

/// A skill's optional executable capability declaration.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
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
    pub dependencies: CapabilityDependencies,
}

/// A tool declared by a skill.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CapabilityTool {
    pub name: String,
    #[serde(default)]
    pub description: String,
    pub handler: String,
    #[serde(default = "default_schema")]
    pub input_schema: Value,
    #[serde(default = "default_timeout")]
    pub timeout: u64,
    #[serde(default = "default_args_mode")]
    pub args: String,
    #[serde(default = "default_side_effect")]
    pub side_effect: String,
    #[serde(default = "default_runtime")]
    pub runtime: String,
}

/// A command declared by a skill.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CapabilityCommand {
    pub name: String,
    pub handler: String,
    #[serde(default)]
    pub description: String,
    #[serde(default = "default_timeout")]
    pub timeout: u64,
}

/// A lifecycle hook declared by a skill.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CapabilityHook {
    pub event: String,
    pub handler: String,
    #[serde(default = "default_timeout")]
    pub timeout: u64,
}

/// An explicit setup action; consent is data and must be enforced by the caller.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CapabilitySetup {
    pub run: String,
    #[serde(default)]
    pub consent: bool,
    #[serde(default)]
    pub description: String,
}

/// External prerequisites declared by a skill.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct CapabilityDependencies {
    #[serde(default)]
    pub binaries: Vec<String>,
    #[serde(default)]
    pub env: Vec<String>,
}

/// A validated skill capability package, bound to its content hash.
#[derive(Clone, Debug, PartialEq)]
pub struct SkillCapabilities {
    pub skill_id: String,
    pub root: PathBuf,
    pub content_hash: String,
    pub manifest: CapabilityManifest,
}

impl SkillCapabilities {
    /// Revalidates the complete package immediately before a capability is registered or executed.
    /// A successful load is not a permanent authorization to run mutable files from disk.
    pub fn verify_current(&self) -> Result<(), ApiError> {
        let current = content_hash(&self.root)?;
        if constant_time_eq(current.as_bytes(), self.content_hash.as_bytes()) {
            Ok(())
        } else {
            Err(ApiError::new(
                "skill package changed after capability validation",
            ))
        }
    }
}

#[derive(Deserialize)]
struct SkillFrontmatter {
    #[serde(default)]
    capabilities: Option<CapabilityManifest>,
    #[serde(default)]
    signature: Option<String>,
    #[serde(default)]
    public_key: Option<String>,
}

fn default_schema() -> Value {
    json!({"type":"object","properties":{}})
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
fn default_runtime() -> String {
    "shell".into()
}

/// Extracts YAML frontmatter from a Markdown skill document.
pub fn frontmatter(text: &str) -> Result<&str, ApiError> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let text = text
        .strip_prefix("---\r\n")
        .or_else(|| text.strip_prefix("---\n"))
        .ok_or_else(|| {
            ApiError::new("skill document must begin with a YAML frontmatter delimiter")
        })?;
    let end = text
        .split_inclusive('\n')
        .scan(0usize, |offset, line| {
            let start = *offset;
            *offset += line.len();
            Some((start, line))
        })
        .find_map(|(start, line)| {
            let trimmed = line.trim();
            (trimmed == "---" || trimmed == "...").then_some(start)
        })
        .ok_or_else(|| ApiError::new("skill YAML frontmatter has no closing delimiter"))?;
    Ok(&text[..end])
}

/// Returns the signed content, excluding only top-level signature metadata in YAML frontmatter.
/// Body text with the same labels remains signed; a document cannot hide arbitrary instructions
/// from its signature by placing metadata-looking lines after the closing delimiter.
pub fn signature_payload(text: &str) -> String {
    let document = text.strip_prefix('\u{feff}').unwrap_or(text);
    let opening = if document.starts_with("---\r\n") {
        "---\r\n"
    } else if document.starts_with("---\n") {
        "---\n"
    } else {
        return text.to_string();
    };
    let Ok(yaml) = frontmatter(document) else {
        return text.to_string();
    };
    let signed_yaml = yaml
        .lines()
        .filter(|line| !line.starts_with("signature:") && !line.starts_with("public_key:"))
        .collect::<Vec<_>>()
        .join("\n");
    let body_offset = opening.len() + yaml.len();
    format!("{opening}{signed_yaml}\n{}", &document[body_offset..])
}

/// Verifies optional Ed25519 frontmatter metadata. A partial signature pair is invalid.
pub fn verify_signature(text: &str) -> Result<(), ApiError> {
    let yaml = frontmatter(text)?;
    let metadata: SkillFrontmatter = serde_yaml::from_str(yaml)
        .map_err(|error| ApiError::new(format!("invalid skill frontmatter: {error}")))?;
    match (metadata.signature, metadata.public_key) {
        (None, None) => Ok(()),
        (Some(signature), Some(public_key)) => {
            let key_bytes = hex::decode(public_key.trim())
                .map_err(|_| ApiError::new("skill public_key must be hexadecimal"))?;
            let key_bytes: [u8; 32] = key_bytes
                .try_into()
                .map_err(|_| ApiError::new("skill public_key must contain 32 bytes"))?;
            let key = VerifyingKey::from_bytes(&key_bytes)
                .map_err(|_| ApiError::new("skill public key is invalid"))?;
            let signature_bytes = hex::decode(signature.trim())
                .map_err(|_| ApiError::new("skill signature must be hexadecimal"))?;
            let signature_bytes: [u8; 64] = signature_bytes
                .try_into()
                .map_err(|_| ApiError::new("skill signature must contain 64 bytes"))?;
            key.verify(
                signature_payload(text).as_bytes(),
                &Signature::from_bytes(&signature_bytes),
            )
            .map_err(|_| ApiError::new("skill Ed25519 signature verification failed"))
        }
        _ => Err(ApiError::new(
            "skill signature and public_key must be provided together",
        )),
    }
}

fn validate_name(name: &str) -> Result<(), ApiError> {
    if name.is_empty()
        || name.len() > 64
        || !name.bytes().all(|byte| {
            byte.is_ascii_lowercase() || byte.is_ascii_digit() || matches!(byte, b'_' | b'-')
        })
    {
        return Err(ApiError::new(format!(
            "invalid skill capability name: {name}"
        )));
    }
    Ok(())
}

/// Resolves a relative path inside a skill directory, rejecting traversal and symlink escapes.
pub fn confined_path(root: &Path, relative: &str) -> Result<PathBuf, ApiError> {
    let relative_path = Path::new(relative);
    if relative.is_empty()
        || relative.len() > 1024
        || relative.contains('\0')
        || relative_path.is_absolute()
    {
        return Err(ApiError::new(
            "skill capability path must be a non-empty relative path",
        ));
    }
    if relative_path
        .components()
        .any(|component| !matches!(component, Component::Normal(_) | Component::CurDir))
    {
        return Err(ApiError::new(
            "skill capability path contains a forbidden component",
        ));
    }
    let canonical_root = root
        .canonicalize()
        .map_err(|error| ApiError::new(format!("cannot resolve skill root: {error}")))?;
    let candidate = canonical_root.join(relative_path);
    let canonical = candidate
        .canonicalize()
        .map_err(|error| ApiError::new(format!("skill capability file does not exist: {error}")))?;
    if !canonical.starts_with(&canonical_root) {
        return Err(ApiError::new(
            "skill capability path escapes its skill directory",
        ));
    }
    if !canonical.is_file() {
        return Err(ApiError::new(
            "skill capability path must reference a regular file",
        ));
    }
    Ok(canonical)
}

/// Reads one package file through a stable handle. The path is checked before and after open;
/// the bytes are read from the opened handle, never by reopening the pathname after validation.
fn read_skill_file_stable(root: &Path, path: &Path) -> Result<Vec<u8>, ApiError> {
    let invalid = || ApiError::new("skill package changed while its content was being verified");
    let before = std::fs::symlink_metadata(path).map_err(|_| invalid())?;
    if before.file_type().is_symlink() || !before.is_file() || before.len() > MAX_SKILL_FILE_BYTES {
        return Err(invalid());
    }
    let file = std::fs::File::open(path).map_err(|_| invalid())?;
    let opened = file.metadata().map_err(|_| invalid())?;
    let after = std::fs::symlink_metadata(path).map_err(|_| invalid())?;
    let canonical = path.canonicalize().map_err(|_| invalid())?;
    let canonical_metadata = std::fs::metadata(&canonical).map_err(|_| invalid())?;
    if after.file_type().is_symlink()
        || !after.is_file()
        || !canonical.starts_with(root)
        || !same_file_identity(&before, &opened)
        || !same_file_identity(&opened, &after)
        || !same_file_identity(&opened, &canonical_metadata)
    {
        return Err(invalid());
    }
    let initial_len = opened.len();
    let initial_modified = opened.modified().ok();
    let mut bytes = Vec::new();
    file.take(MAX_SKILL_FILE_BYTES.saturating_add(1))
        .read_to_end(&mut bytes)
        .map_err(|_| invalid())?;
    let final_handle = std::fs::File::open(path).map_err(|_| invalid())?;
    let final_metadata = final_handle.metadata().map_err(|_| invalid())?;
    let final_path = std::fs::symlink_metadata(path).map_err(|_| invalid())?;
    if bytes.len() as u64 > MAX_SKILL_FILE_BYTES
        || final_path.file_type().is_symlink()
        || !same_file_identity(&opened, &final_metadata)
        || !same_file_identity(&opened, &final_path)
        || final_metadata.len() != initial_len
        || final_metadata.modified().ok() != initial_modified
    {
        return Err(invalid());
    }
    Ok(bytes)
}

#[cfg(unix)]
fn same_file_identity(left: &std::fs::Metadata, right: &std::fs::Metadata) -> bool {
    use std::os::unix::fs::MetadataExt;
    left.dev() == right.dev() && left.ino() == right.ino()
}

#[cfg(windows)]
fn same_file_identity(left: &std::fs::Metadata, right: &std::fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    matches!(
        (left.volume_serial_number(), left.file_index(), right.volume_serial_number(), right.file_index()),
        (Some(lv), Some(li), Some(rv), Some(ri)) if lv == rv && li == ri
    )
}

#[cfg(not(any(unix, windows)))]
fn same_file_identity(_left: &std::fs::Metadata, _right: &std::fs::Metadata) -> bool {
    false
}

/// Hashes a skill tree deterministically. Symlinks are rejected rather than followed.
/// When loading a manifest, its bytes must still match the stable read used for parsing.
fn content_hash_checked(
    root: &Path,
    expected_manifest: Option<(&Path, &[u8])>,
) -> Result<String, ApiError> {
    let root = root
        .canonicalize()
        .map_err(|error| ApiError::new(format!("cannot resolve skill root: {error}")))?;
    let mut files = Vec::new();
    let mut pending = vec![root.clone()];
    while let Some(directory) = pending.pop() {
        let entries = std::fs::read_dir(&directory)
            .map_err(|error| ApiError::new(format!("cannot read skill directory: {error}")))?;
        for entry in entries {
            let entry = entry
                .map_err(|error| ApiError::new(format!("cannot read skill entry: {error}")))?;
            let path = entry.path();
            let metadata = std::fs::symlink_metadata(&path)
                .map_err(|error| ApiError::new(format!("cannot inspect skill entry: {error}")))?;
            if metadata.file_type().is_symlink() {
                return Err(ApiError::new(
                    "skill packages containing symlinks are not supported",
                ));
            }
            if metadata.is_dir() {
                pending.push(path);
            } else if metadata.is_file() {
                if metadata.len() > MAX_SKILL_FILE_BYTES {
                    return Err(ApiError::new("skill file exceeds the per-file hash limit"));
                }
                files.push(path);
                if files.len() > MAX_SKILL_FILES {
                    return Err(ApiError::new("skill package contains too many files"));
                }
            }
        }
    }
    files.sort();
    let mut total = 0u64;
    let mut hasher = Sha256::new();
    let mut expected_manifest_seen = false;
    for file in files {
        let relative = file
            .strip_prefix(&root)
            .map_err(|_| ApiError::new("skill file escaped canonical root"))?
            .to_string_lossy()
            .replace('\\', "/");
        let bytes = read_skill_file_stable(&root, &file)?;
        if let Some((expected_path, expected_bytes)) = expected_manifest {
            if file.as_path() == expected_path {
                expected_manifest_seen = true;
                if bytes.as_slice() != expected_bytes {
                    return Err(ApiError::new(
                        "skill manifest changed between parsing and package hashing",
                    ));
                }
            }
        }
        total = total.saturating_add(bytes.len() as u64);
        if total > MAX_SKILL_BYTES {
            return Err(ApiError::new("skill package exceeds the total hash limit"));
        }
        hasher.update((relative.len() as u64).to_be_bytes());
        hasher.update(relative.as_bytes());
        hasher.update((bytes.len() as u64).to_be_bytes());
        hasher.update(bytes);
    }
    if expected_manifest.is_some() && !expected_manifest_seen {
        return Err(ApiError::new(
            "skill manifest is not part of the hashed package",
        ));
    }
    Ok(hex::encode(hasher.finalize()))
}

/// Hashes a skill tree without a separately parsed manifest.
pub fn content_hash(root: &Path) -> Result<String, ApiError> {
    content_hash_checked(root, None)
}

/// Tool metadata that a vendor Registry adapter can register after trust/policy checks.
#[derive(Clone, Debug, PartialEq)]
pub struct ToolRegistration {
    pub name: String,
    pub tool_name: String,
    pub description: String,
    pub parameters: Value,
    pub handler: String,
    pub runtime: String,
    pub timeout: u64,
    pub args: String,
    pub side_effect: String,
    pub content_hash: String,
}

/// Produces namespaced tool definitions from a validated package. This does not grant trust or
/// execute anything; the caller must check the package hash/scope and use the canonical Runner.
pub fn tool_registrations(
    capabilities: &SkillCapabilities,
) -> Result<Vec<ToolRegistration>, ApiError> {
    capabilities
        .manifest
        .tools
        .iter()
        .map(|tool| {
            Ok(ToolRegistration {
                name: namespaced(&capabilities.skill_id, &tool.name)?,
                tool_name: tool.name.clone(),
                description: format!("[{}] {}", capabilities.skill_id, tool.description),
                parameters: tool.input_schema.clone(),
                handler: tool.handler.clone(),
                runtime: tool.runtime.clone(),
                timeout: tool.timeout,
                args: tool.args.clone(),
                side_effect: tool.side_effect.clone(),
                content_hash: capabilities.content_hash.clone(),
            })
        })
        .collect()
}

/// A trust scope for one declared tool and its declared side-effect class.
pub fn tool_scope(skill_id: &str, tool_name: &str, side_effect: &str) -> Result<String, ApiError> {
    validate_name(skill_id)?;
    validate_name(tool_name)?;
    if !matches!(side_effect, "read" | "write" | "network") {
        return Err(ApiError::new("invalid skill tool side-effect scope"));
    }
    Ok(format!("skill:{skill_id}:tool:{tool_name}:{side_effect}"))
}

/// Returns the canonical namespaced tool identifier used for skill-provided tools.
pub fn namespaced(skill: &str, tool: &str) -> Result<String, ApiError> {
    validate_name(skill)?;
    validate_name(tool)?;
    Ok(format!(
        "skill__{}__{}",
        skill.replace('-', "_"),
        tool.replace('-', "_")
    ))
}

fn binary_on_path(binary: &str) -> bool {
    if binary.is_empty() || binary.contains('/') || binary.contains('\\') || binary.contains('\0') {
        return false;
    }
    let path = std::env::var_os("PATH").unwrap_or_default();
    std::env::split_paths(&path).any(|directory| {
        let candidate = directory.join(binary);
        let Ok(metadata) = std::fs::metadata(candidate) else {
            return false;
        };
        if !metadata.is_file() {
            return false;
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            metadata.permissions().mode() & 0o111 != 0
        }
        #[cfg(not(unix))]
        {
            true
        }
    })
}

/// Loads and validates the capability manifest for a discovered skill directory.
pub fn load(
    root: &Path,
    instruction_file: &Path,
    skill_id: &str,
) -> Result<Option<SkillCapabilities>, ApiError> {
    validate_name(skill_id)?;
    let relative_instruction = instruction_file
        .strip_prefix(root)
        .map_err(|_| ApiError::new("skill instruction file is outside its root"))?
        .to_str()
        .ok_or_else(|| ApiError::new("skill instruction path is not UTF-8"))?
        .to_string();
    let canonical_root = root
        .canonicalize()
        .map_err(|error| ApiError::new(format!("cannot resolve skill root: {error}")))?;
    let instruction_file = confined_path(&canonical_root, &relative_instruction)?;
    // Read the manifest from the same verified-handle path used by package hashing. A pathname
    // reopen after confined_path could allow the parsed capabilities to differ from the hashed
    // package if the manifest were replaced between those operations.
    let manifest_bytes = read_skill_file_stable(&canonical_root, &instruction_file)?;
    let text = String::from_utf8(manifest_bytes.clone())
        .map_err(|error| ApiError::new(format!("skill instructions are not UTF-8: {error}")))?;
    let yaml = frontmatter(&text)?;
    let metadata: SkillFrontmatter = serde_yaml::from_str(yaml)
        .map_err(|error| ApiError::new(format!("invalid skill frontmatter: {error}")))?;
    let Some(manifest) = metadata.capabilities else {
        return Ok(None);
    };
    for count in [
        manifest.tools.len(),
        manifest.commands.len(),
        manifest.resources.len(),
        manifest.workflows.len(),
        manifest.hooks.len(),
        manifest.setup.len(),
        manifest.dependencies.binaries.len(),
        manifest.dependencies.env.len(),
    ] {
        if count > MAX_CAPABILITIES_PER_KIND {
            return Err(ApiError::new(
                "skill capability manifest exceeds item limits",
            ));
        }
    }
    for tool in &manifest.tools {
        validate_name(&tool.name)?;
        confined_path(root, &tool.handler)?;
        if tool.timeout == 0 || tool.timeout > 300 {
            return Err(ApiError::new(format!(
                "skill tool timeout out of range: {}",
                tool.name
            )));
        }
        if !matches!(tool.side_effect.as_str(), "read" | "write" | "network") {
            return Err(ApiError::new(format!(
                "invalid side_effect for skill tool {}",
                tool.name
            )));
        }
        if !matches!(tool.runtime.as_str(), "shell" | "python" | "node") {
            return Err(ApiError::new(format!(
                "unsupported runtime for skill tool {}",
                tool.name
            )));
        }
        let runtime_binary = match tool.runtime.as_str() {
            "shell" => "sh",
            "python" => "python3",
            "node" => "node",
            _ => unreachable!("runtime was validated above"),
        };
        if !binary_on_path(runtime_binary) {
            return Err(ApiError::new(format!(
                "skill runtime is missing from PATH: {runtime_binary}"
            )));
        }
        if tool.args != "json-stdin" {
            return Err(ApiError::new(format!(
                "unsupported args mode for skill tool {}",
                tool.name
            )));
        }
        if !tool.input_schema.is_object() {
            return Err(ApiError::new(format!(
                "input_schema for {} must be an object",
                tool.name
            )));
        }
    }
    for command in &manifest.commands {
        validate_name(&command.name)?;
        confined_path(root, &command.handler)?;
        if command.timeout == 0 || command.timeout > 300 {
            return Err(ApiError::new(format!(
                "skill command timeout out of range: {}",
                command.name
            )));
        }
    }
    for resource in &manifest.resources {
        confined_path(root, resource)?;
    }
    for workflow in &manifest.workflows {
        confined_path(root, workflow)?;
    }
    for hook in &manifest.hooks {
        if hook.event.trim().is_empty() || hook.event.len() > 128 {
            return Err(ApiError::new("skill hook event is invalid"));
        }
        if hook.timeout == 0 || hook.timeout > 300 {
            return Err(ApiError::new("skill hook timeout is out of range"));
        }
        confined_path(root, &hook.handler)?;
    }
    for setup in &manifest.setup {
        confined_path(root, &setup.run)?;
    }
    for binary in &manifest.dependencies.binaries {
        if binary.is_empty()
            || binary.len() > 128
            || !binary
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b'.'))
        {
            return Err(ApiError::new("skill dependency binary name is invalid"));
        }
    }
    for binary in &manifest.dependencies.binaries {
        if !binary_on_path(binary) {
            return Err(ApiError::new(format!(
                "required skill dependency is missing from PATH: {binary}"
            )));
        }
    }
    for variable in &manifest.dependencies.env {
        if variable.is_empty()
            || variable.len() > 128
            || !variable
                .bytes()
                .all(|byte| byte.is_ascii_uppercase() || byte.is_ascii_digit() || byte == b'_')
        {
            return Err(ApiError::new(
                "skill dependency environment name is invalid",
            ));
        }
    }
    verify_signature(&text)?;
    let hash = content_hash_checked(&canonical_root, Some((&instruction_file, &manifest_bytes)))?;
    Ok(Some(SkillCapabilities {
        skill_id: skill_id.to_string(),
        root: canonical_root,
        content_hash: hash,
        manifest,
    }))
}

fn storage_prefix(location: &LocationRef) -> String {
    let location_hash = hex::encode(Sha256::digest(location.key().as_bytes()));
    format!(
        "{}skill-capabilities/{location_hash}/",
        crate::storage::namespace("aflyx.skill-capabilities")
    )
}

fn valid_scope(scope: &str) -> bool {
    !scope.is_empty()
        && scope.len() <= 128
        // Trust is intentionally exact-scope only. Wildcards let one approval silently
        // authorize future tools or side effects that did not exist when the user approved it.
        && !scope.contains('*')
        && scope
            .bytes()
            .all(|byte| {
                byte.is_ascii_alphanumeric() || matches!(byte, b':' | b'.' | b'_' | b'-')
            })
}

/// Stores explicit trust for one exact skill hash and capability scope set in vendor plugin KV.
pub async fn trust(
    api: &dyn PluginApi,
    location: &LocationRef,
    skill_id: &str,
    hash: &str,
    scopes: Vec<String>,
) -> Result<(), ApiError> {
    validate_name(skill_id)?;
    if hash.len() != 64 || !hash.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err(ApiError::new("skill trust requires a SHA-256 content hash"));
    }
    if scopes.is_empty()
        || scopes.len() > MAX_CAPABILITIES_PER_KIND
        || scopes.iter().any(|scope| !valid_scope(scope))
    {
        return Err(ApiError::new(
            "skill trust requires a bounded, valid capability scope set",
        ));
    }
    let key = format!("{}trust/{skill_id}", storage_prefix(location));
    api.storage_set(
        &key,
        json!({"hash":hash.to_ascii_lowercase(),"scopes":scopes,"trusted_at_ms":now_ms()}),
    )
    .await
}

/// Adds one exact scope without replacing other scopes already trusted for the same content hash.
pub async fn grant_scope(
    api: &dyn PluginApi,
    location: &LocationRef,
    skill_id: &str,
    hash: &str,
    scope: &str,
) -> Result<(), ApiError> {
    validate_name(skill_id)?;
    if hash.len() != 64 || !hash.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err(ApiError::new("skill trust requires a SHA-256 content hash"));
    }
    if !valid_scope(scope) {
        return Err(ApiError::new("invalid requested skill capability scope"));
    }
    let key = format!("{}trust/{skill_id}", storage_prefix(location));
    let normalized_hash = hash.to_ascii_lowercase();
    let mut scopes = match api.storage_get(&key).await? {
        Some(record)
            if record.get("hash").and_then(Value::as_str) == Some(normalized_hash.as_str()) =>
        {
            record
                .get("scopes")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .filter(|value| valid_scope(value))
                .map(str::to_string)
                .collect::<Vec<_>>()
        }
        _ => Vec::new(),
    };
    if !scopes.iter().any(|existing| existing == scope) {
        scopes.push(scope.to_string());
    }
    trust(api, location, skill_id, hash, scopes).await
}

/// Returns true only when the stored trust is bound to the exact current content hash.
pub async fn is_trusted(
    api: &dyn PluginApi,
    location: &LocationRef,
    skill_id: &str,
    hash: &str,
    required_scope: &str,
) -> Result<bool, ApiError> {
    validate_name(skill_id)?;
    if !valid_scope(required_scope) {
        return Err(ApiError::new("invalid requested skill capability scope"));
    }
    let key = format!("{}trust/{skill_id}", storage_prefix(location));
    let Some(record) = api.storage_get(&key).await? else {
        return Ok(false);
    };
    let trusted_hash = record
        .get("hash")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let scopes = record.get("scopes").and_then(Value::as_array);
    let hash_matches = constant_time_eq(
        trusted_hash.as_bytes(),
        hash.to_ascii_lowercase().as_bytes(),
    );
    let scope_matches = scopes.is_some_and(|values| {
        values
            .iter()
            .any(|value| value.as_str().is_some_and(|scope| scope == required_scope))
    });
    Ok(hash_matches && scope_matches)
}

/// Revokes all trust previously granted to one skill in one location.
pub async fn revoke(
    api: &dyn PluginApi,
    location: &LocationRef,
    skill_id: &str,
) -> Result<bool, ApiError> {
    validate_name(skill_id)?;
    let key = format!("{}trust/{skill_id}", storage_prefix(location));
    let existed = api.storage_get(&key).await?.is_some();
    api.storage_remove(&key).await?;
    Ok(existed)
}

/// Appends a redacted audit event to the vendor plugin KV namespace.
pub async fn audit(
    api: &dyn PluginApi,
    location: &LocationRef,
    skill_id: &str,
    hash: &str,
    operation: &str,
    outcome: &str,
) -> Result<(), ApiError> {
    validate_name(skill_id)?;
    if operation.is_empty() || operation.len() > 128 || outcome.is_empty() || outcome.len() > 128 {
        return Err(ApiError::new("invalid skill audit event"));
    }
    let mut nonce = [0u8; 8];
    rand::rng().fill_bytes(&mut nonce);
    let key = format!(
        "{}audit/{:020}-{}",
        storage_prefix(location),
        now_ms(),
        hex::encode(nonce)
    );
    api.storage_set(
        &key,
        json!({
            "skill_id": skill_id,
            "content_hash": hash,
            "operation": operation,
            "outcome": outcome,
            "at_ms": now_ms(),
            "runtime_version": env!("CARGO_PKG_VERSION"),
        }),
    )
    .await
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
        .min(u64::MAX as u128) as u64
}

fn constant_time_eq(left: &[u8], right: &[u8]) -> bool {
    if left.len() != right.len() {
        return false;
    }
    left.iter()
        .zip(right)
        .fold(0u8, |difference, (a, b)| difference | (a ^ b))
        == 0
}

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};

    #[test]
    fn skill_manifest_is_validated_and_hash_changes_with_content() {
        let directory = tempfile::tempdir().unwrap();
        let root = directory.path();
        std::fs::create_dir(root.join("handlers")).unwrap();
        std::fs::write(root.join("handlers/read.sh"), "printf safe").unwrap();
        let document = concat!(
            "---\nname: demo\ncapabilities:\n  tools:\n    - name: read_file\n",
            "      handler: handlers/read.sh\n      side_effect: read\n",
            "      runtime: shell\n---\n# Demo\n"
        );
        let instruction = root.join("SKILL.md");
        std::fs::write(&instruction, document).unwrap();
        let first = load(root, &instruction, "demo").unwrap().unwrap();
        assert_eq!(first.manifest.tools.len(), 1);
        assert_eq!(first.manifest.tools[0].args, "json-stdin");
        std::fs::write(root.join("handlers/read.sh"), "printf changed").unwrap();
        assert!(first.verify_current().is_err());
        let second = load(root, &instruction, "demo").unwrap().unwrap();
        assert_ne!(first.content_hash, second.content_hash);
        assert!(second.verify_current().is_ok());
    }

    #[test]
    fn capability_namespaces_are_stable_and_validated() {
        assert_eq!(
            namespaced("demo-skill", "read-file").unwrap(),
            "skill__demo_skill__read_file"
        );
        assert!(namespaced("Unsafe Skill", "read-file").is_err());
    }

    #[test]
    fn tool_registration_carries_hash_and_side_effect_scope() {
        let registration = SkillCapabilities {
            skill_id: "demo".into(),
            root: PathBuf::from("/tmp/demo"),
            content_hash: "a".repeat(64),
            manifest: CapabilityManifest {
                tools: vec![CapabilityTool {
                    name: "read_file".into(),
                    description: "Read a file".into(),
                    handler: "read.sh".into(),
                    input_schema: json!({"type":"object"}),
                    timeout: 15,
                    args: "json-stdin".into(),
                    side_effect: "read".into(),
                    runtime: "shell".into(),
                }],
                ..CapabilityManifest::default()
            },
        };
        let tools = tool_registrations(&registration).unwrap();
        assert_eq!(tools[0].name, "skill__demo__read_file");
        assert_eq!(tools[0].content_hash, "a".repeat(64));
        assert_eq!(
            tool_scope("demo", "read_file", "read").unwrap(),
            "skill:demo:tool:read_file:read"
        );
    }

    #[test]
    fn stable_skill_file_reader_uses_verified_regular_file_handles() {
        let directory = tempfile::tempdir().unwrap();
        let root = directory.path();
        let file = root.join("safe.txt");
        std::fs::write(&file, "verified bytes").unwrap();
        assert_eq!(
            read_skill_file_stable(root, &file).unwrap(),
            b"verified bytes"
        );
        #[cfg(unix)]
        {
            let outside = tempfile::tempdir().unwrap();
            let secret = outside.path().join("secret.txt");
            std::fs::write(&secret, "outside").unwrap();
            let link = root.join("link.txt");
            std::os::unix::fs::symlink(&secret, &link).unwrap();
            assert!(read_skill_file_stable(root, &link).is_err());
        }
    }

    #[test]
    fn rejects_traversal_and_symlinks() {
        let directory = tempfile::tempdir().unwrap();
        let root = directory.path().join("skill");
        std::fs::create_dir(&root).unwrap();
        std::fs::write(directory.path().join("outside"), "no").unwrap();
        assert!(confined_path(&root, "../outside").is_err());
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(directory.path().join("outside"), root.join("link"))
                .unwrap();
            assert!(content_hash(&root).is_err());
        }
    }

    #[test]
    fn verifies_ed25519_signature_and_rejects_partial_pair() {
        let signing = SigningKey::from_bytes(&[7u8; 32]);
        let payload = "---\nname: demo\ncapabilities: {}\n---\n# Demo";
        let signature = signing.sign(payload.as_bytes());
        let signed = format!(
            "---\nname: demo\ncapabilities: {{}}\npublic_key: {}\nsignature: {}\n---\n# Demo",
            hex::encode(signing.verifying_key().to_bytes()),
            hex::encode(signature.to_bytes())
        );
        assert_eq!(signature_payload(&signed), payload);
        assert!(verify_signature(&signed).is_ok());
        assert!(verify_signature("---\nname: demo\nsignature: deadbeef\n---\n").is_err());
    }

    #[test]
    fn manifest_bytes_must_match_the_package_hash_input() {
        let directory = tempfile::tempdir().unwrap();
        let root = directory.path();
        let manifest = root.join("SKILL.md");
        std::fs::write(&manifest, "---\nname: demo\n---\n").unwrap();
        let parsed_bytes = std::fs::read(&manifest).unwrap();
        std::fs::write(&manifest, "---\nname: replaced\n---\n").unwrap();
        assert!(content_hash_checked(root, Some((&manifest, &parsed_bytes))).is_err());
    }

    #[test]
    fn skill_trust_scopes_reject_wildcards() {
        assert!(valid_scope("skill:demo:tool:read_file:read"));
        assert!(!valid_scope("*"));
        assert!(!valid_scope("skill:demo:*"));
        assert!(!valid_scope("skill:demo:tool:*"));
    }

    #[test]
    fn signature_payload_only_excludes_frontmatter_metadata() {
        let document = concat!(
            "---\nname: demo\nsignature: deadbeef\npublic_key: cafebabe\n",
            "---\n# Body\nsignature: this is content\npublic_key: also content\n"
        );
        let payload = signature_payload(document);
        assert!(!payload.contains("signature: deadbeef"));
        assert!(!payload.contains("public_key: cafebabe"));
        assert!(payload.contains("signature: this is content"));
        assert!(payload.contains("public_key: also content"));
        assert!(payload.contains("---\n# Body"));
    }
}
