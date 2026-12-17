//! Sandbox policy stored in `.aflyx/policy.json`.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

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
    /// Programs allowed for structured execution. `"*"` allows any program.
    pub allow_commands: Vec<String>,
    /// Additional environment variables forwarded when `minimal_environment` is enabled.
    pub env_allowlist: Vec<String>,
    /// Optional directory used as the parent for per-run scratch directories.
    pub scratch_root: Option<String>,
    /// Prevent workflows from modifying `.aflyx/policy.json`.
    pub protect_policy_files: bool,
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
            allow_commands: vec!["*".to_string()],
            env_allowlist: Vec::new(),
            scratch_root: None,
            protect_policy_files: true,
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
        if self.allow_commands.is_empty() {
            return Err(SandboxError::InvalidPolicy(
                "allowCommands must contain at least one program or \"*\"".to_string(),
            ));
        }
        Ok(())
    }

    /// Load the policy from `.aflyx/policy.json`, if present.
    pub fn load(root: &Path) -> Result<(Self, Option<PathBuf>), SandboxError> {
        let root = crate::confinement::canonical_workspace(root)?;
        let policy_path = resolve_from_canonical(&root, Self::relative_path())?;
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

    /// Whether a program is allowed to execute under this policy.
    pub fn allows_program(&self, program: &str) -> bool {
        self.allow_commands.iter().any(|entry| {
            entry == "*"
                || entry == program
                || Path::new(entry).file_name() == Path::new(program).file_name()
        })
    }

    /// Whether shell execution is allowed for strict profiles.
    pub fn allows_shell(&self) -> bool {
        self.allow_commands.iter().any(|entry| {
            matches!(
                entry.as_str(),
                "*" | "sh" | "bash" | "/bin/sh" | "/bin/bash"
            )
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_valid_and_scoped() {
        let config = SandboxConfig::default();
        config.validate().unwrap();
        assert!(config.allows_program("git"));
        assert!(config.allows_shell());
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
}
