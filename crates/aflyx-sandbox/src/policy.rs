//! Sandbox policy stored in `.aflyx/policy.json`.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::confinement::resolve_from_canonical;
use crate::error::SandboxError;

/// Isolation profile. `workspace` always confines paths and environment and uses kernel
/// isolation when available; `strict` fails closed for commands when no strong isolation
/// backend can be applied.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum SandboxProfile {
    #[default]
    Workspace,
    Strict,
}

/// User-configurable sandbox policy.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct SandboxConfig {
    pub version: u32,
    pub profile: SandboxProfile,
    pub max_runtime_seconds: u64,
    pub max_output_bytes: usize,
    pub minimal_environment: bool,
    pub allow_network: bool,
    /// Programs allowed for structured execution. An empty list denies all programs and shell execution; `"*"` is explicit unrestricted access.
    pub allow_commands: Vec<String>,
    /// Termux:API commands require a separate exact allowlist; an empty list disables them.
    pub allowed_termux_commands: Vec<String>,
    /// Additional environment variables forwarded when `minimal_environment` is enabled.
    pub env_allowlist: Vec<String>,
    /// Optional directory used as the parent for per-run scratch directories.
    pub scratch_root: Option<String>,
    /// Prevent workflows from modifying `.aflyx/policy.json`.
    pub protect_policy_files: bool,
    /// OS resource limits applied to sandboxed child processes.
    pub limits: ResourceLimits,
    /// SHA-256 of the canonical policy without this field. Empty means unsigned
    /// (legacy/manual policy); strict execution rejects unsigned policies.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub integrity_sha256: String,
}

/// Per-process resource limits. `None` leaves that limit untouched.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ResourceLimits {
    /// CPU seconds; when unset the sandbox uses `maxRuntimeSeconds + 30`.
    pub cpu_seconds: Option<u64>,
    /// Virtual memory ceiling (`RLIMIT_AS`).
    pub address_space_bytes: Option<u64>,
    /// Maximum processes/threads for the user (`RLIMIT_NPROC`).
    pub max_processes: Option<u64>,
    /// Maximum open file descriptors (`RLIMIT_NOFILE`).
    pub max_open_files: Option<u64>,
    /// Maximum size of a single written file (`RLIMIT_FSIZE`).
    pub max_file_size_bytes: Option<u64>,
    /// Allow the child to dump core (disabled by default).
    pub allow_core_dumps: bool,
}

impl Default for ResourceLimits {
    fn default() -> Self {
        Self {
            cpu_seconds: None,
            address_space_bytes: Some(8 << 30),
            max_processes: Some(4096),
            max_open_files: Some(4096),
            max_file_size_bytes: Some(4 << 30),
            allow_core_dumps: false,
        }
    }
}

impl Default for SandboxConfig {
    fn default() -> Self {
        Self {
            version: 1,
            profile: SandboxProfile::Workspace,
            max_runtime_seconds: 300,
            max_output_bytes: 1_048_576,
            minimal_environment: true,
            allow_network: false,
            allow_commands: Vec::new(),
            allowed_termux_commands: Vec::new(),
            env_allowlist: Vec::new(),
            scratch_root: None,
            protect_policy_files: true,
            limits: ResourceLimits::default(),
            integrity_sha256: String::new(),
        }
    }
}

impl SandboxConfig {
    /// Path of the policy file inside a workspace.
    pub fn relative_path() -> &'static Path {
        Path::new(".aflyx/policy.json")
    }

    /// Validate invariants. Invalid policy is an error, never silently ignored.
    pub fn validate(&self) -> Result<(), SandboxError> {
        if self.version != 1 {
            return Err(SandboxError::InvalidPolicy(format!(
                "unsupported policy version {} (expected 1)",
                self.version
            )));
        }
        if self.max_runtime_seconds == 0 || self.max_runtime_seconds > 86_400 {
            return Err(SandboxError::InvalidPolicy(
                "maxRuntimeSeconds must be between 1 and 86400".to_string(),
            ));
        }
        if self.max_output_bytes == 0 || self.max_output_bytes > 64 * 1024 * 1024 {
            return Err(SandboxError::InvalidPolicy(
                "maxOutputBytes must be between 1 and 67108864".to_string(),
            ));
        }
        for command in &self.allow_commands {
            if command.is_empty() || command.contains('\0') {
                return Err(SandboxError::InvalidPolicy(
                    "allowCommands entries must be non-empty strings without NUL bytes".to_string(),
                ));
            }
        }
        for command in &self.allowed_termux_commands {
            if command.len() > 64
                || !command.starts_with("termux-")
                || !command
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_')
            {
                return Err(SandboxError::InvalidPolicy(format!(
                    "allowedTermuxCommands entry {command:?} is not a valid Termux:API command"
                )));
            }
        }
        for name in &self.env_allowlist {
            if !valid_env_name(name) {
                return Err(SandboxError::InvalidPolicy(format!(
                    "envAllowlist entry {name:?} is not a valid environment variable name"
                )));
            }
        }
        if let Some(scratch_root) = &self.scratch_root {
            if scratch_root.is_empty() || scratch_root.contains('\0') {
                return Err(SandboxError::InvalidPolicy(
                    "scratchRoot must be a non-empty relative path".to_string(),
                ));
            }
        }
        if !self.integrity_sha256.is_empty()
            && (self.integrity_sha256.len() != 64
                || !self.integrity_sha256.chars().all(|c| c.is_ascii_hexdigit()))
        {
            return Err(SandboxError::InvalidPolicy(
                "integritySha256 must be empty or a 64-char hex SHA-256".to_string(),
            ));
        }
        Ok(())
    }

    /// Canonical JSON used for the integrity hash (the hash field itself excluded).
    pub fn canonical_value(&self) -> serde_json::Value {
        let mut value = serde_json::to_value(self).unwrap_or(serde_json::Value::Null);
        if let Some(object) = value.as_object_mut() {
            object.remove("integritySha256");
        }
        value
    }

    /// SHA-256 over the canonical policy encoding.
    pub fn compute_integrity(&self) -> String {
        let encoded =
            serde_json::to_string(&self.canonical_value()).unwrap_or_else(|_| "null".to_string());
        let mut hasher = Sha256::new();
        hasher.update(encoded.as_bytes());
        format!("{:x}", hasher.finalize())
    }

    /// Return a copy signed with the current integrity hash.
    pub fn signed(mut self) -> Self {
        self.integrity_sha256 = self.compute_integrity();
        self
    }

    /// Verify the stored hash when present. Unsigned policies verify here and are
    /// rejected later only by strict execution.
    pub fn verify_integrity(&self) -> Result<(), SandboxError> {
        if self.integrity_sha256.is_empty() {
            return Ok(());
        }
        let expected = self.compute_integrity();
        if !expected.eq_ignore_ascii_case(&self.integrity_sha256) {
            return Err(SandboxError::PolicyIntegrity(
                "policy.json does not match integritySha256; refusing to use a tampered policy"
                    .to_string(),
            ));
        }
        Ok(())
    }

    /// Load the policy from `.aflyx/policy.json`, if present.
    pub fn load(root: &Path) -> Result<(Self, Option<PathBuf>), SandboxError> {
        let root = crate::confinement::canonical_workspace(root)?;
        let policy_path = resolve_from_canonical(&root, Self::relative_path())?;
        let expected = root.join(Self::relative_path());
        if policy_path != expected {
            return Err(SandboxError::InvalidPolicy(
                "policy path must be the real workspace/.aflyx/policy.json file (symlinks and redirected parents are rejected)"
                    .to_string(),
            ));
        }
        match std::fs::metadata(&policy_path) {
            Ok(metadata) if metadata.is_file() => {
                let raw = std::fs::read(&policy_path)?;
                if raw.len() > 256 * 1024 {
                    return Err(SandboxError::InvalidPolicy(
                        "policy file exceeds 256 KiB".to_string(),
                    ));
                }
                let config: SandboxConfig = serde_json::from_slice(&raw).map_err(|e| {
                    SandboxError::InvalidPolicy(format!("cannot parse policy: {e}"))
                })?;
                config.validate()?;
                config.verify_integrity()?;
                Ok((config, Some(policy_path)))
            }
            Ok(_) => Err(SandboxError::InvalidPolicy(
                "policy path is not a regular file".to_string(),
            )),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                let config = SandboxConfig::default();
                config.validate()?;
                Ok((config, None))
            }
            Err(error) => Err(SandboxError::Io(error)),
        }
    }

    /// Sign and atomically write `.aflyx/policy.json` under `root`.
    /// Returns the written path and the signed configuration actually stored.
    pub fn save_to(
        root: &Path,
        config: &SandboxConfig,
    ) -> Result<(PathBuf, SandboxConfig), SandboxError> {
        config.validate()?;
        let signed = config.clone().signed();
        let workspace = crate::confinement::canonical_workspace(root)?;
        let aflyx_dir = workspace.join(".aflyx");
        if let Ok(meta) = std::fs::symlink_metadata(&aflyx_dir) {
            if meta.file_type().is_symlink() || !meta.is_dir() {
                return Err(SandboxError::InvalidPolicy(
                    ".aflyx must be a real directory inside the workspace".to_string(),
                ));
            }
        } else {
            std::fs::create_dir(&aflyx_dir)?;
        }
        let policy_path = aflyx_dir.join("policy.json");
        if let Ok(meta) = std::fs::symlink_metadata(&policy_path) {
            if meta.file_type().is_symlink() || !meta.is_file() {
                return Err(SandboxError::InvalidPolicy(
                    "policy.json must be a regular file (symlinks are rejected)".to_string(),
                ));
            }
        }
        let raw = serde_json::to_vec_pretty(&signed)
            .map_err(|e| SandboxError::InvalidPolicy(format!("cannot serialize policy: {e}")))?;
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or_default();
        let temp_path = aflyx_dir.join(format!(".policy.json.tmp-{}-{nanos}", std::process::id()));
        let write_result = (|| -> Result<(), SandboxError> {
            let mut options = std::fs::OpenOptions::new();
            options.write(true).create_new(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::OpenOptionsExt;
                options.mode(0o600);
            }
            let mut file = options.open(&temp_path)?;
            use std::io::Write;
            file.write_all(&raw)?;
            file.sync_all()?;
            drop(file);
            std::fs::rename(&temp_path, &policy_path)?;
            Ok(())
        })();
        if write_result.is_err() {
            let _ = std::fs::remove_file(&temp_path);
        }
        write_result?;
        Ok((policy_path, signed))
    }

    /// Whether a program is allowed to execute under this policy. A bare name (no `/`)
    /// matches an identical bare entry; an absolute/relative path must be listed
    /// explicitly or resolve to the same canonical executable found on PATH for a bare
    /// entry. Basename-only matching is deliberately avoided so a workspace file named
    /// `git` cannot impersonate an allowlisted `git`.
    pub fn allows_program(&self, program: &str) -> bool {
        if program.is_empty() || program.contains('\0') {
            return false;
        }
        if self.allow_commands.iter().any(|entry| entry == "*") {
            return true;
        }
        let prog_path = Path::new(program);
        let prog_has_sep = program.contains('/');
        let prog_canonical = if prog_has_sep {
            std::fs::canonicalize(prog_path).ok()
        } else {
            None
        };
        for entry in &self.allow_commands {
            if entry.is_empty() || entry.contains('\0') {
                continue;
            }
            if entry == program {
                return true;
            }
            let entry_has_sep = entry.contains('/');
            if entry_has_sep && prog_has_sep {
                if let (Some(prog_canonical), Ok(entry_canonical)) =
                    (&prog_canonical, std::fs::canonicalize(entry))
                {
                    if &entry_canonical == prog_canonical {
                        return true;
                    }
                }
            } else if !entry_has_sep && prog_has_sep {
                // An absolute program matches a bare allowlist entry only when it is the
                // same canonical executable that PATH resolves for that bare name.
                let Some(name) = prog_path.file_name().and_then(|name| name.to_str()) else {
                    continue;
                };
                if name != entry {
                    continue;
                }
                let Some(prog_canonical) = &prog_canonical else {
                    continue;
                };
                for dir in std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()) {
                    let candidate = dir.join(entry);
                    if candidate.is_file()
                        && std::fs::canonicalize(&candidate)
                            .map(|canonical| &canonical == prog_canonical)
                            .unwrap_or(false)
                    {
                        return true;
                    }
                }
            }
        }
        false
    }

    /// Whether a Termux:API command was explicitly enabled for this workspace.
    pub fn allows_termux_command(&self, command: &str) -> bool {
        self.allowed_termux_commands
            .iter()
            .any(|allowed| allowed == command)
    }

    /// Whether arbitrary shell execution is allowed by `allowCommands`.
    pub fn allows_shell(&self) -> bool {
        self.allow_commands.iter().any(|entry| {
            entry == "*"
                || matches!(entry.as_str(), "sh" | "bash")
                || (entry.contains('/')
                    && matches!(
                        Path::new(entry).file_name().and_then(|name| name.to_str()),
                        Some("sh" | "bash")
                    ))
        })
    }
}

pub(crate) fn valid_env_name(name: &str) -> bool {
    let mut bytes = name.bytes();
    match bytes.next() {
        Some(b) if b.is_ascii_alphabetic() || b == b'_' => {}
        _ => return false,
    }
    bytes.all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_policy_denies_programs_and_shells_until_explicitly_allowlisted() {
        let config = SandboxConfig::default();
        config.validate().unwrap();
        assert!(config.allow_commands.is_empty());
        assert!(!config.allows_shell());
        assert!(!config.allows_program("sh"));
        assert!(!config.allows_program("git"));
    }

    #[test]
    fn termux_api_commands_are_disabled_until_exactly_allowlisted() {
        let mut config = SandboxConfig::default();
        assert!(!config.allows_termux_command("termux-toast"));
        config
            .allowed_termux_commands
            .push("termux-toast".to_string());
        assert!(config.allows_termux_command("termux-toast"));
        assert!(!config.allows_termux_command("termux-sms-list"));
        assert!(config.validate().is_ok());

        config
            .allowed_termux_commands
            .push("../termux-sms-list".to_string());
        assert!(config.validate().is_err());
    }

    #[test]
    fn defaults_are_valid_and_deny_execution() {
        let config = SandboxConfig::default();
        config.validate().unwrap();
        assert!(!config.allows_program("git"));
        assert!(!config.allows_shell());
        assert!(!config.allow_network);
    }

    #[test]
    fn malformed_policy_fails_closed() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join(".aflyx")).unwrap();
        std::fs::write(dir.path().join(".aflyx/policy.json"), b"{not json").unwrap();
        assert!(matches!(
            SandboxConfig::load(dir.path()),
            Err(SandboxError::InvalidPolicy(_))
        ));
    }

    #[test]
    fn loads_custom_policy() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join(".aflyx")).unwrap();
        std::fs::write(
            dir.path().join(".aflyx/policy.json"),
            br#"{"profile":"strict","maxRuntimeSeconds":12,"allowCommands":["git"]}"#,
        )
        .unwrap();
        let (config, path) = SandboxConfig::load(dir.path()).unwrap();
        assert_eq!(config.profile, SandboxProfile::Strict);
        assert_eq!(config.max_runtime_seconds, 12);
        assert!(path.is_some());
        assert!(!config.allows_shell());
    }

    #[test]
    fn allowlist_does_not_match_by_basename_only() {
        let mut config = SandboxConfig::default();
        config.allow_commands = vec!["sh".to_string()];
        assert!(config.allows_program("sh"));
        let path = std::env::var_os("PATH").unwrap_or_default();
        let probe = std::env::split_paths(&path)
            .map(|dir| dir.join("sh"))
            .find(|candidate| candidate.is_file());
        if let Some(probe) = probe {
            assert!(
                config.allows_program(&probe.to_string_lossy()),
                "{}",
                probe.display()
            );
        }
        assert!(!config.allows_program("/tmp/definitely-not-sh"));
        assert!(!config.allows_program("./sh"));
        assert!(!config.allows_program("git"));
        assert!(config.allows_shell());

        config.allow_commands = vec!["git".to_string()];
        assert!(config.allows_program("git"));
        assert!(!config.allows_program("/tmp/git"));
        assert!(!config.allows_program("./git"));
        assert!(!config.allows_shell());

        config.allow_commands = vec!["/usr/bin/bash".to_string()];
        assert!(config.allows_shell());
        assert_eq!(config.allows_program("bash"), false);
    }

    #[test]
    fn invalid_policy_values_are_rejected() {
        let mut config = SandboxConfig::default();
        config.allow_commands = vec!["git".to_string(), "bad\0arg".to_string()];
        assert!(matches!(
            config.validate(),
            Err(SandboxError::InvalidPolicy(_))
        ));
        let mut config = SandboxConfig::default();
        config.env_allowlist = vec!["BAD-NAME".to_string()];
        assert!(matches!(
            config.validate(),
            Err(SandboxError::InvalidPolicy(_))
        ));
        let mut config = SandboxConfig::default();
        config.max_runtime_seconds = 0;
        assert!(matches!(
            config.validate(),
            Err(SandboxError::InvalidPolicy(_))
        ));
        let mut config = SandboxConfig::default();
        config.max_output_bytes = 0;
        assert!(matches!(
            config.validate(),
            Err(SandboxError::InvalidPolicy(_))
        ));
        let mut config = SandboxConfig::default();
        config.version = 2;
        assert!(matches!(
            config.validate(),
            Err(SandboxError::InvalidPolicy(_))
        ));
    }

    #[test]
    #[cfg(unix)]
    fn symlinked_policy_is_rejected() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".aflyx")).unwrap();
        std::fs::write(dir.path().join("elsewhere.json"), b"{}").unwrap();
        std::os::unix::fs::symlink(
            dir.path().join("elsewhere.json"),
            dir.path().join(".aflyx/policy.json"),
        )
        .unwrap();
        assert!(matches!(
            SandboxConfig::load(dir.path()),
            Err(SandboxError::InvalidPolicy(_))
        ));
    }
}

#[cfg(test)]
mod integrity_tests {
    use super::*;

    #[test]
    fn rejects_a_tampered_signed_policy() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        std::fs::create_dir_all(root.join(".aflyx")).unwrap();
        let mut policy = SandboxConfig::default();
        policy.profile = SandboxProfile::Strict;
        policy.max_runtime_seconds = 10;
        policy.allow_commands = vec!["git".to_string()];
        SandboxConfig::save_to(&root, &policy).unwrap();
        let path = root.join(".aflyx/policy.json");
        let mut value: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        value["maxRuntimeSeconds"] = serde_json::json!(999);
        std::fs::write(&path, value.to_string()).unwrap();
        let error = SandboxConfig::load(&root).unwrap_err();
        assert!(matches!(error, SandboxError::PolicyIntegrity(_)), "{error}");
    }

    #[test]
    fn signed_policy_roundtrips_and_verifies() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        std::fs::create_dir_all(root.join(".aflyx")).unwrap();
        let policy = SandboxConfig::default();
        let (_, signed) = SandboxConfig::save_to(&root, &policy).unwrap();
        assert!(!signed.integrity_sha256.is_empty());
        let (loaded, _) = SandboxConfig::load(&root).unwrap();
        assert_eq!(loaded.canonical_value(), signed.canonical_value());
        loaded.verify_integrity().unwrap();
    }
}
