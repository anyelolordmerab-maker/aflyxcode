//! Workspace command-hook compatibility adapter.
//!
//! Hooks are loaded as data and executed by the canonical Runner lifecycle. Commands
//! are argv-only (never shell-parsed), inherit only an explicit environment allowlist,
//! have bounded output and a hard timeout. A pre-tool hook can deny a tool by printing
//! exactly "deny" to stdout.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::api::ApiError;

/// Legacy-compatible lifecycle phase.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HookPhase {
    SessionStart,
    PreToolUse,
    PostToolUse,
    Stop,
}

/// One command hook from workspace hooks.json.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CommandHook {
    pub phase: HookPhase,
    pub command: String,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default = "default_timeout")]
    pub timeout_ms: u64,
}

/// Non-secret context exposed to a command hook.
#[derive(Debug, Clone, Default)]
pub struct HookContext {
    pub workspace: PathBuf,
    pub session_id: String,
    pub tool: String,
    pub agent: String,
}

/// One hook's bounded result.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HookResult {
    pub phase: HookPhase,
    pub command: String,
    pub allowed: bool,
    pub stdout: String,
    pub stderr: String,
    pub exit_code: i32,
}

/// Result of running all hooks for a phase.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct HookPhaseResult {
    pub allowed: bool,
    pub results: Vec<HookResult>,
}

const MAX_CONFIG_BYTES: u64 = 64 * 1024;
const MAX_HOOKS: usize = 64;
const MAX_ARGS: usize = 64;
const MAX_ARG_BYTES: usize = 4096;
const MAX_OUTPUT_BYTES: usize = 16 * 1024;
const MAX_TIMEOUT_MS: u64 = 30_000;

fn default_timeout() -> u64 {
    5_000
}

impl CommandHook {
    /// Validates the executable, argv and timeout without executing the hook.
    pub fn validate(&self) -> Result<(), ApiError> {
        if self.command.trim().is_empty()
            || self.command.len() > 128
            || self.command.contains('/')
            || self.command.contains('\\')
            || self.command.chars().any(char::is_control)
        {
            return Err(ApiError::new(
                "hook command must be a bare executable name from PATH",
            ));
        }
        if self.args.len() > MAX_ARGS
            || self
                .args
                .iter()
                .any(|arg| arg.len() > MAX_ARG_BYTES || arg.contains('\0'))
        {
            return Err(ApiError::new("hook arguments exceed limits or contain NUL"));
        }
        if self.timeout_ms == 0 || self.timeout_ms > MAX_TIMEOUT_MS {
            return Err(ApiError::new("hook timeout must be between 1 and 30000 ms"));
        }
        Ok(())
    }
}

/// Loads and validates workspace hooks. Missing hooks.json means no command hooks.
pub fn load(root: &Path) -> Result<Vec<CommandHook>, ApiError> {
    let path = root.join("hooks.json");
    if !path.exists() {
        return Ok(Vec::new());
    }
    let metadata = std::fs::metadata(&path)
        .map_err(|error| ApiError::new(format!("cannot inspect hooks.json: {error}")))?;
    if !metadata.is_file() || metadata.len() > MAX_CONFIG_BYTES {
        return Err(ApiError::new("hooks.json must be a regular file no larger than 64 KiB"));
    }
    let text = std::fs::read_to_string(&path)
        .map_err(|error| ApiError::new(format!("cannot read hooks.json: {error}")))?;
    let hooks: Vec<CommandHook> = serde_json::from_str(&text)
        .map_err(|error| ApiError::new(format!("invalid hooks.json: {error}")))?;
    if hooks.len() > MAX_HOOKS {
        return Err(ApiError::new("hooks.json contains too many hooks"));
    }
    for hook in &hooks {
        hook.validate()?;
    }
    Ok(hooks)
}

fn read_capped(mut reader: impl Read, limit: usize) -> std::io::Result<(Vec<u8>, bool)> {
    let mut output = Vec::new();
    let mut buffer = [0u8; 4096];
    let mut truncated = false;
    loop {
        let count = reader.read(&mut buffer)?;
        if count == 0 {
            break;
        }
        let remaining = limit.saturating_sub(output.len());
        let keep = count.min(remaining);
        output.extend_from_slice(&buffer[..keep]);
        truncated |= keep < count;
    }
    Ok((output, truncated))
}

fn run_one(hook: &CommandHook, context: &HookContext) -> Result<HookResult, ApiError> {
    hook.validate()?;
    let mut command = Command::new(&hook.command);
    command
        .args(&hook.args)
        .current_dir(&context.workspace)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .env_clear();
    for name in ["PATH", "HOME", "TMPDIR", "PREFIX", "TERM", "LANG", "LC_ALL"] {
        if let Some(value) = std::env::var_os(name) {
            command.env(name, value);
        }
    }
    command
        .env("AFLYX_WORKSPACE", &context.workspace)
        .env("AFLYX_SESSION_ID", &context.session_id)
        .env("AFLYX_TOOL", &context.tool)
        .env("AFLYX_AGENT", &context.agent);
    let mut child = command
        .spawn()
        .map_err(|_| ApiError::new(format!("could not start hook executable {}", hook.command)))?;
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| ApiError::new("hook stdout pipe unavailable"))?;
    let stderr = child
        .stderr
        .take()
        .ok_or_else(|| ApiError::new("hook stderr pipe unavailable"))?;
    let stdout_reader = std::thread::spawn(move || read_capped(stdout, MAX_OUTPUT_BYTES));
    let stderr_reader = std::thread::spawn(move || read_capped(stderr, MAX_OUTPUT_BYTES));
    let started = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if started.elapsed() < Duration::from_millis(hook.timeout_ms) => {
                std::thread::sleep(Duration::from_millis(10));
            }
            Ok(None) => {
                let _ = child.kill();
                let _ = child.wait();
                let _ = stdout_reader.join();
                let _ = stderr_reader.join();
                return Err(ApiError::new(format!(
                    "hook {} exceeded its {} ms timeout",
                    hook.command, hook.timeout_ms
                )));
            }
            Err(_) => {
                let _ = child.kill();
                let _ = child.wait();
                let _ = stdout_reader.join();
                let _ = stderr_reader.join();
                return Err(ApiError::new("hook process status could not be read"));
            }
        }
    };
    let (stdout, stdout_truncated) = stdout_reader
        .join()
        .map_err(|_| ApiError::new("hook stdout reader failed"))?
        .map_err(|_| ApiError::new("hook stdout could not be read"))?;
    let (stderr, stderr_truncated) = stderr_reader
        .join()
        .map_err(|_| ApiError::new("hook stderr reader failed"))?
        .map_err(|_| ApiError::new("hook stderr could not be read"))?;
    if stdout_truncated || stderr_truncated {
        return Err(ApiError::new("hook output exceeded the 16 KiB limit"));
    }
    let stdout = String::from_utf8_lossy(&stdout).trim().to_string();
    let stderr = String::from_utf8_lossy(&stderr).trim().to_string();
    let allowed = !(hook.phase == HookPhase::PreToolUse && stdout == "deny");
    Ok(HookResult {
        phase: hook.phase,
        command: hook.command.clone(),
        allowed,
        stdout,
        stderr,
        exit_code: status.code().unwrap_or(-1),
    })
}

/// Runs a phase in order and stops at the first pre-tool denial.
pub fn run_phase(
    root: &Path,
    phase: HookPhase,
    context: &HookContext,
) -> Result<HookPhaseResult, ApiError> {
    let hooks = load(root)?;
    let mut result = HookPhaseResult {
        allowed: true,
        results: Vec::new(),
    };
    for hook in hooks.iter().filter(|hook| hook.phase == phase) {
        let current = run_one(hook, context)?;
        result.allowed = current.allowed;
        result.results.push(current);
        if !result.allowed {
            break;
        }
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_argv_only_hook_configuration() {
        let valid = CommandHook {
            phase: HookPhase::PreToolUse,
            command: "policy-check".into(),
            args: vec!["--tool".into(), "write".into()],
            timeout_ms: 5000,
        };
        valid.validate().unwrap();
        let invalid = CommandHook {
            command: "/bin/sh".into(),
            ..valid.clone()
        };
        assert!(invalid.validate().is_err());
        let invalid = CommandHook {
            args: vec!["bad\0arg".into()],
            ..valid.clone()
        };
        assert!(invalid.validate().is_err());
        let invalid = CommandHook {
            timeout_ms: MAX_TIMEOUT_MS + 1,
            ..valid
        };
        assert!(invalid.validate().is_err());
    }

    #[test]
    fn parses_legacy_phase_names() {
        let hooks: Vec<CommandHook> = serde_json::from_str(
            r#"[{"phase":"pre_tool_use","command":"policy-check"}]"#,
        )
        .unwrap();
        assert_eq!(hooks[0].phase, HookPhase::PreToolUse);
        assert_eq!(hooks[0].timeout_ms, 5000);
    }
}
