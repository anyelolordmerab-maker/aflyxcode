//! Rootless sandbox process helpers: capabilities, scratch directories, minimal env and
//! command wrapping for workflows, automations and CLI execution.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::confinement::{canonical_workspace, resolve_from_canonical};
use crate::error::SandboxError;
use crate::landlock;
use crate::policy::{SandboxConfig, SandboxProfile};

static SCRATCH_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Runtime isolation capabilities detected on this device.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Capabilities {
    pub platform: String,
    pub arch: String,
    pub bwrap_path: Option<String>,
    pub proot_path: Option<String>,
    pub unshare_path: Option<String>,
    pub landlock_abi: Option<u32>,
    pub seccomp: bool,
    pub effective: String,
    pub degraded: bool,
    pub notes: Vec<String>,
}

fn find_in_path(program: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path) {
        let candidate = dir.join(program);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

fn seccomp_available() -> bool {
    #[cfg(unix)]
    {
        // SAFETY: PR_GET_SECCOMP is a read-only query with no pointer arguments.
        unsafe { libc::prctl(libc::PR_GET_SECCOMP, 0, 0, 0, 0) >= 0 }
    }
    #[cfg(not(unix))]
    {
        false
    }
}

/// Detect available isolation backends without requiring root.
pub fn detect_capabilities() -> Capabilities {
    let bwrap = find_in_path("bwrap");
    let proot = find_in_path("proot");
    let unshare = find_in_path("unshare");
    let landlock_abi = landlock::abi();
    let seccomp = seccomp_available();
    let mut notes = Vec::new();
    let effective = if bwrap.is_some() {
        "bwrap".to_string()
    } else if landlock_abi.is_some() {
        "landlock".to_string()
    } else {
        "workspace-confined".to_string()
    };
    if effective == "workspace-confined" {
        notes.push(
            "kernel namespace/LSM isolation unavailable; using fail-closed workspace confinement"
                .to_string(),
        );
    }
    if proot.is_some() {
        notes.push(
            "proot detected (user-space ptrace compatibility, not kernel isolation)".to_string(),
        );
    }
    if !seccomp {
        notes.push("seccomp query unavailable on this platform".to_string());
    }
    Capabilities {
        platform: std::env::consts::OS.to_string(),
        arch: std::env::consts::ARCH.to_string(),
        bwrap_path: bwrap.map(|p| p.to_string_lossy().into_owned()),
        proot_path: proot.map(|p| p.to_string_lossy().into_owned()),
        unshare_path: unshare.map(|p| p.to_string_lossy().into_owned()),
        landlock_abi,
        seccomp,
        degraded: effective == "workspace-confined",
        effective,
        notes,
    }
}

/// Quote a value for POSIX shells.
pub fn shell_quote(value: &str) -> String {
    if !value.is_empty()
        && value.bytes().all(|b| {
            b.is_ascii_alphanumeric()
                || matches!(
                    b,
                    b'_' | b'-' | b'.' | b'/' | b':' | b'@' | b'%' | b'+' | b'=' | b','
                )
        })
    {
        return value.to_string();
    }
    format!("'{}'", value.replace('\'', "'\\''"))
}

/// Per-run scratch directory with mode 0700 that is removed on drop.
#[derive(Debug)]
pub struct ScratchDir {
    path: PathBuf,
}

impl ScratchDir {
    pub fn create(root: &Path, config: &SandboxConfig) -> Result<Self, SandboxError> {
        let base = match &config.scratch_root {
            Some(raw) => resolve_from_canonical(root, Path::new(raw))?,
            None => std::env::temp_dir().join("aflyx-sandbox"),
        };
        std::fs::create_dir_all(&base)?;
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let unique = format!(
            "run-{}-{}-{}",
            std::process::id(),
            nanos,
            SCRATCH_COUNTER.fetch_add(1, Ordering::Relaxed)
        );
        let path = base.join(unique);
        let mut builder = std::fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        builder.create(&path)?;
        Ok(Self { path })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for ScratchDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

/// A command wrapped for the active sandbox profile.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WrappedShell {
    pub command: String,
    pub isolation: String,
    pub degraded: bool,
    pub notes: Vec<String>,
}

/// Active sandbox bound to one canonical workspace and one scratch directory.
#[derive(Debug)]
pub struct Sandbox {
    root: PathBuf,
    config: SandboxConfig,
    policy_path: Option<PathBuf>,
    scratch: ScratchDir,
    caps: Capabilities,
}

impl Sandbox {
    /// Build a sandbox for a workspace, loading `.aflyx/policy.json` fail-closed.
    pub fn for_workspace(workspace: &Path) -> Result<Self, SandboxError> {
        let root = canonical_workspace(workspace)?;
        let (config, policy_path) = SandboxConfig::load(&root)?;
        let scratch = ScratchDir::create(&root, &config)?;
        let caps = detect_capabilities();
        Ok(Self {
            root,
            config,
            policy_path,
            scratch,
            caps,
        })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn config(&self) -> &SandboxConfig {
        &self.config
    }

    pub fn capabilities(&self) -> &Capabilities {
        &self.caps
    }

    pub fn scratch(&self) -> &Path {
        self.scratch.path()
    }

    pub fn policy_path(&self) -> Option<&Path> {
        self.policy_path.as_deref()
    }

    /// Resolve a relative path inside the workspace.
    pub fn resolve(&self, relative: &Path) -> Result<PathBuf, SandboxError> {
        resolve_from_canonical(&self.root, relative)
    }

    /// Resolve a path that is going to be written, enforcing protected policy files.
    pub fn resolve_write(&self, relative: &Path) -> Result<PathBuf, SandboxError> {
        if self.config.protect_policy_files
            && crate::confinement::is_protected_policy_path(relative)
        {
            return Err(SandboxError::ProtectedPath(relative.to_path_buf()));
        }
        self.resolve(relative)
    }

    fn env_pairs(&self, isolation: &str) -> BTreeMap<String, String> {
        let mut pairs = BTreeMap::new();
        let path = std::env::var("PATH").unwrap_or_else(|_| "/usr/bin:/bin".to_string());
        pairs.insert("PATH".to_string(), path);
        pairs.insert("HOME".to_string(), self.root.to_string_lossy().into_owned());
        let scratch = self.scratch.path().to_string_lossy().into_owned();
        pairs.insert("TMPDIR".to_string(), scratch.clone());
        pairs.insert("TMP".to_string(), scratch.clone());
        pairs.insert("TEMP".to_string(), scratch);
        pairs.insert(
            "USER".to_string(),
            std::env::var("USER").unwrap_or_else(|_| "aflyx".to_string()),
        );
        pairs.insert("LANG".to_string(), "C.UTF-8".to_string());
        pairs.insert(
            "AFLYX_SANDBOX".to_string(),
            if isolation == "bwrap" && self.config.allow_network {
                "bwrap-network".to_string()
            } else {
                isolation.to_string()
            },
        );
        pairs.insert(
            "AFLYX_WORKSPACE".to_string(),
            self.root.to_string_lossy().into_owned(),
        );
        pairs.insert(
            "AFLYX_SCRATCH".to_string(),
            self.scratch.path().to_string_lossy().into_owned(),
        );
        for name in &self.config.env_allowlist {
            if let Ok(value) = std::env::var(name) {
                pairs.insert(name.clone(), value);
            }
        }
        pairs
    }

    /// Wrap a shell command with the strongest available isolation and fail closed when
    /// the policy is `strict` and no kernel isolation backend can be applied.
    pub fn wrap_shell(&self, command: &str) -> Result<WrappedShell, SandboxError> {
        if self.config.profile == SandboxProfile::Strict && !self.config.allows_shell() {
            return Err(SandboxError::CommandDenied(
                "shell execution is not permitted by allowCommands in strict profile".to_string(),
            ));
        }

        let root = shell_quote(&self.root.to_string_lossy());
        let scratch_path = shell_quote(&self.scratch.path().to_string_lossy());
        let pairs = self.env_pairs("bwrap");

        // 1. bubblewrap: real mount/pid/net namespace isolation when installed.
        if let Some(bwrap) = &self.caps.bwrap_path {
            let mut parts: Vec<String> = vec![
                shell_quote(bwrap),
                "--die-with-parent".to_string(),
                "--ro-bind".to_string(),
                "/".to_string(),
                "/".to_string(),
                "--dev".to_string(),
                "/dev".to_string(),
                "--proc".to_string(),
                "/proc".to_string(),
                "--bind".to_string(),
                root.clone(),
                root.clone(),
                "--bind".to_string(),
                scratch_path.clone(),
                scratch_path.clone(),
                "--chdir".to_string(),
                root.clone(),
            ];
            if !self.config.allow_network {
                parts.push("--unshare-net".to_string());
            }
            if self.config.minimal_environment {
                parts.push("--clearenv".to_string());
            }
            for (key, value) in &pairs {
                parts.push("--setenv".to_string());
                parts.push(shell_quote(key));
                parts.push(shell_quote(value));
            }
            parts.push("--".to_string());
            parts.push("/bin/sh".to_string());
            parts.push("-c".to_string());
            parts.push(shell_quote(command));
            return Ok(WrappedShell {
                command: format!("exec {}", parts.join(" ")),
                isolation: "bwrap".to_string(),
                degraded: false,
                notes: Vec::new(),
            });
        }

        // 2. Landlock through our own CLI helper when the kernel exposes the LSM.
        if self.caps.landlock_abi.is_some() {
            if let Some(helper) = find_exec_helper() {
                let mut parts: Vec<String> = vec![
                    shell_quote(&helper.to_string_lossy()),
                    "sandbox".to_string(),
                    "exec".to_string(),
                    "--workspace".to_string(),
                    root.clone(),
                    "--scratch".to_string(),
                    scratch_path.clone(),
                ];
                if self.config.profile == SandboxProfile::Strict {
                    parts.push("--require-isolation".to_string());
                }
                parts.push("--".to_string());
                parts.push("/bin/sh".to_string());
                parts.push("-c".to_string());
                parts.push(shell_quote(command));
                return Ok(WrappedShell {
                    command: format!("exec {}", parts.join(" ")),
                    isolation: "landlock".to_string(),
                    degraded: false,
                    notes: Vec::new(),
                });
            }
        }

        if self.config.profile == SandboxProfile::Strict {
            return Err(SandboxError::IsolationUnavailable(
                "strict profile requires bwrap or landlock helper; none is available".to_string(),
            ));
        }

        // 3. Explicit degraded fallback: workspace confinement + scratch + minimal env.
        let mut env_parts = if self.config.minimal_environment {
            vec!["env".to_string(), "-i".to_string()]
        } else {
            vec!["env".to_string()]
        };
        for (key, value) in &pairs {
            env_parts.push(format!("{}={}", key, shell_quote(value)));
        }
        env_parts.push("/bin/sh".to_string());
        env_parts.push("-c".to_string());
        env_parts.push(shell_quote(command));
        let wrapped = format!("cd {} && {}", root, env_parts.join(" "));
        let mut notes = self.caps.notes.clone();
        notes.push("no kernel isolation backend available; running workspace-confined".to_string());
        Ok(WrappedShell {
            command: wrapped,
            isolation: "workspace-confined".to_string(),
            degraded: true,
            notes,
        })
    }

    /// Environment pairs exposed to child processes.
    pub fn environment(&self, isolation: &str) -> BTreeMap<String, String> {
        self.env_pairs(isolation)
    }
}

fn find_exec_helper() -> Option<PathBuf> {
    if let Some(explicit) = std::env::var_os("AFLYX_SANDBOX_BIN") {
        let path = PathBuf::from(explicit);
        if path.is_file() {
            return Some(path);
        }
    }
    let exe = std::env::current_exe().ok()?;
    let name = exe.file_name()?.to_string_lossy();
    if name == "aflyx" || name == "aflyx.exe" || name == "aflyx_cli" || name == "aflyx_cli.exe" {
        return Some(exe);
    }
    None
}

/// Request for the `aflyx sandbox exec` helper.
#[derive(Debug, Clone)]
pub struct ExecRequest {
    pub workspace: PathBuf,
    pub scratch: PathBuf,
    pub require_isolation: bool,
    pub program: String,
    pub args: Vec<String>,
}

/// Execute a child with Landlock when available, minimal environment, workspace cwd,
/// process isolation and runtime limit. Returns the child exit code.
pub fn run_confined(request: &ExecRequest) -> Result<i32, SandboxError> {
    let root = canonical_workspace(&request.workspace)?;
    let (config, _) = SandboxConfig::load(&root)?;
    if !config.allows_program(&request.program) {
        return Err(SandboxError::CommandDenied(request.program.clone()));
    }
    let scratch = std::fs::canonicalize(&request.scratch).map_err(|e| {
        SandboxError::Workspace(format!(
            "cannot access scratch directory {}: {e}",
            request.scratch.display()
        ))
    })?;
    if !scratch.is_dir() {
        return Err(SandboxError::Workspace(
            "scratch path is not a directory".to_string(),
        ));
    }

    let mut notes = Vec::new();
    let applied = if landlock::abi().is_some() {
        match landlock::apply(&[PathBuf::from("/")], &[root.clone(), scratch.clone()]) {
            Ok(()) => Some("landlock"),
            Err(error) if request.require_isolation => return Err(error),
            Err(error) => {
                notes.push(format!("landlock unavailable: {error}"));
                None
            }
        }
    } else {
        if request.require_isolation {
            return Err(SandboxError::IsolationUnavailable(
                "Landlock is not supported by this kernel".to_string(),
            ));
        }
        notes.push("Landlock is not supported by this kernel".to_string());
        None
    };
    let isolation = applied.unwrap_or("workspace-confined");

    let mut command = Command::new(&request.program);
    command.args(&request.args);
    command.current_dir(&root);
    if config.minimal_environment {
        command.env_clear();
    }
    command.env(
        "PATH",
        std::env::var("PATH").unwrap_or_else(|_| "/usr/bin:/bin".to_string()),
    );
    command.env("HOME", &root);
    command.env("TMPDIR", &scratch);
    command.env("TMP", &scratch);
    command.env("TEMP", &scratch);
    command.env(
        "USER",
        std::env::var("USER").unwrap_or_else(|_| "aflyx".to_string()),
    );
    command.env("LANG", "C.UTF-8");
    command.env("AFLYX_SANDBOX", isolation);
    command.env("AFLYX_WORKSPACE", &root);
    command.env("AFLYX_SCRATCH", &scratch);
    for name in &config.env_allowlist {
        if let Ok(value) = std::env::var(name) {
            command.env(name, value);
        }
    }
    for note in &notes {
        eprintln!("aflyx sandbox: {note}");
    }

    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    let mut child = command.spawn()?;
    let deadline = Instant::now() + Duration::from_secs(config.max_runtime_seconds);
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break status;
        }
        if Instant::now() >= deadline {
            #[cfg(unix)]
            {
                // SAFETY: negative pid targets the process group created above.
                unsafe {
                    libc::kill(-(child.id() as i32), libc::SIGKILL);
                }
                let _ = child.wait();
            }
            #[cfg(not(unix))]
            {
                let _ = child.kill();
            }
            return Err(SandboxError::InvalidPolicy(format!(
                "command exceeded maxRuntimeSeconds={}",
                config.max_runtime_seconds
            )));
        }
        std::thread::sleep(Duration::from_millis(25));
    };
    Ok(status.code().unwrap_or(128))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shell_quote_neutralizes_metacharacters() {
        assert_eq!(shell_quote("git"), "git");
        assert_eq!(shell_quote("a b"), "'a b'");
        assert_eq!(shell_quote("x';rm -rf /"), "'x'\\'';rm -rf /'");
    }

    #[test]
    fn sandbox_creates_and_removes_scratch() {
        let dir = tempfile::tempdir().unwrap();
        let root = canonical_workspace(dir.path()).unwrap();
        let scratch_path;
        {
            let sandbox = Sandbox::for_workspace(&root).unwrap();
            scratch_path = sandbox.scratch().to_path_buf();
            assert!(scratch_path.is_dir());
            assert!(std::fs::metadata(&scratch_path).unwrap().is_dir());
            assert!(
                sandbox
                    .resolve_write(Path::new(".aflyx/policy.json"))
                    .is_err()
            );
        }
        assert!(!scratch_path.exists());
    }

    #[test]
    fn wrap_shell_always_confines_shell() {
        let dir = tempfile::tempdir().unwrap();
        let root = canonical_workspace(dir.path()).unwrap();
        let sandbox = Sandbox::for_workspace(&root).unwrap();
        let wrapped = sandbox.wrap_shell("echo hello").unwrap();
        assert!(wrapped.command.contains("/bin/sh"));
        assert!(wrapped.command.contains("echo hello"));
        assert!(!wrapped.isolation.is_empty());
    }
}
