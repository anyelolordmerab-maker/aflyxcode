//! Rootless sandbox process helpers: capabilities, scratch directories, minimal env and
//! command wrapping for workflows, automations and CLI execution.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::confinement::{canonical_workspace, is_protected_policy_path, resolve_from_canonical};
use crate::error::SandboxError;
use crate::landlock;
use crate::policy::{ResourceLimits, SandboxConfig, SandboxProfile, valid_env_name};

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

fn default_scratch_base() -> PathBuf {
    #[cfg(unix)]
    {
        // SAFETY: geteuid is always successful and has no side effects.
        let uid = unsafe { libc::geteuid() };
        std::env::temp_dir().join(format!("aflyx-sandbox-{uid}"))
    }
    #[cfg(not(unix))]
    {
        std::env::temp_dir().join("aflyx-sandbox")
    }
}

/// Probe that bubblewrap can really create a rootless user/mount/PID/network namespace.
/// Merely having the binary installed is not enough (userns may be disabled, e.g. some
/// Android/Termux kernels or locked-down CI containers), so we never report it as usable
/// unless a trivial command succeeds inside the namespace.
fn bwrap_works(bwrap: &Path) -> bool {
    let shell = ["/bin/sh", "/system/bin/sh"]
        .into_iter()
        .map(PathBuf::from)
        .find(|candidate| candidate.is_file())
        .or_else(|| find_in_path("sh"))
        .or_else(|| find_in_path("bash"));
    let Some(shell) = shell else {
        return false;
    };
    let mut command = Command::new(bwrap);
    command.args([
        "--die-with-parent",
        "--unshare-user",
        "--unshare-pid",
        "--unshare-ipc",
        "--unshare-uts",
        "--ro-bind",
        "/",
        "/",
        "--dev",
        "/dev",
        "--proc",
        "/proc",
        "--unshare-net",
        "--",
    ]);
    command.arg(&shell).args(["-c", "true"]);
    command
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    let Ok(mut child) = command.spawn() else {
        return false;
    };
    let deadline = Instant::now() + Duration::from_millis(1500);
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return status.success(),
            Ok(None) => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    return false;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            Err(_) => {
                let _ = child.kill();
                let _ = child.wait();
                return false;
            }
        }
    }
}

/// Detect available isolation backends without requiring root.
pub fn detect_capabilities() -> Capabilities {
    let bwrap_found = find_in_path("bwrap");
    let proot = find_in_path("proot");
    let unshare = find_in_path("unshare");
    let landlock_abi = landlock::abi();
    let seccomp = seccomp_available();
    let helper = find_exec_helper();
    let mut notes = Vec::new();

    let bwrap_usable = bwrap_found.clone().filter(|path| bwrap_works(path));
    if let Some(found) = &bwrap_found {
        if bwrap_usable.is_none() {
            notes.push(format!(
                "bubblewrap found at {} but it cannot create a rootless namespace on this device; ignoring it",
                found.display()
            ));
        }
    }
    let landlock_usable = landlock_abi.is_some() && helper.is_some();
    if landlock_abi.is_some() && helper.is_none() {
        notes.push(
            "Landlock is supported by the kernel but no sandbox helper binary is reachable from this process; using fail-closed workspace confinement"
                .to_string(),
        );
    }
    if let Some(abi) = landlock_abi {
        if abi < 4 {
            notes.push(format!(
                "Landlock ABI {abi} can restrict filesystem writes but not TCP network; TCP network is only blocked with bwrap or ABI >= 4"
            ));
        }
    }

    let effective = if bwrap_usable.is_some() {
        "bwrap"
    } else if landlock_usable {
        "landlock"
    } else {
        "workspace-confined"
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
        bwrap_path: bwrap_usable.map(|p| p.to_string_lossy().into_owned()),
        proot_path: proot.map(|p| p.to_string_lossy().into_owned()),
        unshare_path: unshare.map(|p| p.to_string_lossy().into_owned()),
        landlock_abi,
        seccomp,
        degraded: effective == "workspace-confined",
        effective: effective.to_string(),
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
        let root = canonical_workspace(root)?;
        let explicit = config.scratch_root.is_some();
        let base = match &config.scratch_root {
            Some(raw) => {
                let resolved = resolve_from_canonical(&root, Path::new(raw))?;
                std::fs::create_dir_all(&resolved)?;
                resolved
            }
            None => default_scratch_base(),
        };
        if !explicit {
            std::fs::create_dir_all(&base)?;
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::{MetadataExt, PermissionsExt};
            let metadata = std::fs::symlink_metadata(&base)?;
            if metadata.file_type().is_symlink() || !metadata.is_dir() {
                return Err(SandboxError::Workspace(format!(
                    "scratch base {} must be a real directory",
                    base.display()
                )));
            }
            if !explicit {
                // SAFETY: geteuid is always successful and has no side effects.
                let uid = unsafe { libc::geteuid() };
                if metadata.uid() != uid {
                    return Err(SandboxError::Workspace(format!(
                        "scratch base {} is not owned by the current user",
                        base.display()
                    )));
                }
                if metadata.permissions().mode() & 0o077 != 0 {
                    std::fs::set_permissions(&base, std::fs::Permissions::from_mode(0o700))?;
                }
            }
        }
        let canonical_base = std::fs::canonicalize(&base)?;
        if explicit && !canonical_base.starts_with(&root) {
            return Err(SandboxError::PathEscape(base.display().to_string()));
        }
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
        let path = canonical_base.join(unique);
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
        if policy_path.is_some()
            && config.profile == SandboxProfile::Strict
            && config.integrity_sha256.is_empty()
        {
            return Err(SandboxError::PolicyIntegrity(
                "strict policy requires integritySha256; sign it with the policy editor or API"
                    .to_string(),
            ));
        }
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

    /// Resolve a path that is going to be written, enforcing protected policy files
    /// both lexically and after canonical resolution (symlink-safe).
    pub fn resolve_write(&self, relative: &Path) -> Result<PathBuf, SandboxError> {
        let resolved = self.resolve(relative)?;
        if self.config.protect_policy_files {
            let resolved_relative = resolved.strip_prefix(&self.root).unwrap_or(&resolved);
            if is_protected_policy_path(relative) || is_protected_policy_path(resolved_relative) {
                return Err(SandboxError::ProtectedPath(relative.to_path_buf()));
            }
        }
        Ok(resolved)
    }

    fn env_pairs(&self, isolation: &str, extra: &[(String, String)]) -> BTreeMap<String, String> {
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
            "TERM".to_string(),
            std::env::var("TERM").unwrap_or_else(|_| "xterm-256color".to_string()),
        );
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
        for (key, value) in filter_extra_env(extra) {
            pairs.insert(key, value);
        }
        pairs
    }

    /// Wrap an arbitrary shell command with the strongest available isolation and fail
    /// closed when the policy does not allow shell execution or strict isolation is
    /// required but unavailable.
    pub fn wrap_shell(&self, command: &str) -> Result<WrappedShell, SandboxError> {
        if !self.config.allows_shell() {
            return Err(SandboxError::CommandDenied(
                "shell execution is not permitted by allowCommands".to_string(),
            ));
        }
        let helper = find_exec_helper();
        self.wrap_shell_at_with_env(command, &self.root, helper, &[])
    }

    /// Wrap a shell command running in `cwd` (absolute inside the workspace or relative to
    /// its root), preserving selected safe environment variables in the sandboxed process.
    pub fn wrap_shell_at(&self, command: &str, cwd: &Path) -> Result<WrappedShell, SandboxError> {
        self.wrap_shell_at_with_env(command, cwd, find_exec_helper(), &[])
    }

    /// Like [`Sandbox::wrap_shell_at`] while preserving selected safe environment variables.
    pub fn wrap_shell_at_env(
        &self,
        command: &str,
        cwd: &Path,
        extra_env: &[(String, String)],
    ) -> Result<WrappedShell, SandboxError> {
        self.wrap_shell_at_with_env(command, cwd, find_exec_helper(), extra_env)
    }

    pub fn wrap_shell_at_with_env(
        &self,
        command: &str,
        cwd: &Path,
        helper: Option<PathBuf>,
        extra_env: &[(String, String)],
    ) -> Result<WrappedShell, SandboxError> {
        if !self.config.allows_shell() {
            return Err(SandboxError::CommandDenied(
                "shell execution is not permitted by allowCommands".to_string(),
            ));
        }
        let chdir = if cwd.is_absolute() {
            std::fs::canonicalize(cwd).map_err(|error| {
                SandboxError::Workspace(format!(
                    "working directory does not exist inside the workspace: {}: {error}",
                    cwd.display()
                ))
            })?
        } else {
            resolve_from_canonical(&self.root, cwd)?
        };
        if !chdir.starts_with(&self.root) {
            return Err(SandboxError::PathEscape(cwd.display().to_string()));
        }
        if !chdir.is_dir() {
            return Err(SandboxError::Workspace(format!(
                "working directory does not exist inside the workspace: {}",
                cwd.display()
            )));
        }
        let relative = chdir
            .strip_prefix(&self.root)
            .unwrap_or(Path::new(""))
            .to_path_buf();
        let relative = if relative.as_os_str().is_empty() {
            PathBuf::from(".")
        } else {
            relative
        };
        let argv = vec!["/bin/sh".to_string(), "-c".to_string(), command.to_string()];
        self.wrap_argv(&argv, &chdir, &relative, helper, extra_env)
    }

    /// Wrap a structured program invocation (validated against `allowCommands`) without
    /// going through an extra shell. `cwd` must be relative to the workspace.
    pub fn wrap_program(
        &self,
        program: &str,
        args: &[String],
        cwd: &Path,
    ) -> Result<WrappedShell, SandboxError> {
        self.wrap_program_env(program, args, cwd, &[])
    }

    /// Like [`Sandbox::wrap_program`] while preserving selected safe environment variables.
    pub fn wrap_program_env(
        &self,
        program: &str,
        args: &[String],
        cwd: &Path,
        extra_env: &[(String, String)],
    ) -> Result<WrappedShell, SandboxError> {
        if program.is_empty() || program.contains('\0') {
            return Err(SandboxError::CommandDenied(program.to_string()));
        }
        let allowed = self.config.allows_program(program)
            || (is_shell_name(program) && self.config.allows_shell());
        if !allowed {
            return Err(SandboxError::CommandDenied(program.to_string()));
        }
        let chdir = resolve_from_canonical(&self.root, cwd)?;
        if !chdir.is_dir() {
            return Err(SandboxError::Workspace(format!(
                "working directory does not exist inside the workspace: {}",
                cwd.display()
            )));
        }
        let relative = chdir
            .strip_prefix(&self.root)
            .unwrap_or(Path::new(""))
            .to_path_buf();
        let relative = if relative.as_os_str().is_empty() {
            PathBuf::from(".")
        } else {
            relative
        };
        let mut argv = Vec::with_capacity(args.len() + 1);
        argv.push(program.to_string());
        argv.extend(args.iter().cloned());
        let helper = find_exec_helper();
        self.wrap_argv(&argv, &chdir, &relative, helper, extra_env)
    }

    fn wrap_argv(
        &self,
        argv: &[String],
        chdir_abs: &Path,
        chdir_rel: &Path,
        helper: Option<PathBuf>,
        extra_env: &[(String, String)],
    ) -> Result<WrappedShell, SandboxError> {
        let root = shell_quote(&self.root.to_string_lossy());
        let scratch = shell_quote(&self.scratch.path().to_string_lossy());

        // 1. bubblewrap: real user/mount/pid/ipc/uts/net namespace isolation when usable.
        if let Some(bwrap) = &self.caps.bwrap_path {
            let chdir = shell_quote(&chdir_abs.to_string_lossy());
            let pairs = self.env_pairs("bwrap", extra_env);
            let mut parts: Vec<String> = vec![
                shell_quote(bwrap),
                "--die-with-parent".to_string(),
                "--unshare-user".to_string(),
                "--unshare-pid".to_string(),
                "--unshare-ipc".to_string(),
                "--unshare-uts".to_string(),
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
                scratch.clone(),
                scratch.clone(),
                "--chdir".to_string(),
                chdir,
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
            for arg in argv {
                parts.push(shell_quote(arg));
            }
            return Ok(WrappedShell {
                // The scratch directory is recreated 0700 for the command lifetime and
                // removed afterwards, so wrapper commands stay valid even after the
                // constructing Sandbox handle is dropped (async shell/PTY execution).
                command: format!(
                    "#aflyx-sandbox-v1\nmkdir -p -m 700 {scratch} 2>/dev/null || true; ( exec {} ); status=$?; rm -rf {scratch}; exit $status",
                    parts.join(" ")
                ),
                isolation: "bwrap".to_string(),
                degraded: false,
                notes: Vec::new(),
            });
        }

        // 2. Landlock through our own CLI helper when the kernel exposes the LSM.
        if self.caps.landlock_abi.is_some() {
            if let Some(helper) = helper {
                let mut parts: Vec<String> = vec![
                    shell_quote(&helper.to_string_lossy()),
                    "sandbox".to_string(),
                    "exec".to_string(),
                    "--workspace".to_string(),
                    root.clone(),
                    "--scratch".to_string(),
                    scratch.clone(),
                    "--cwd".to_string(),
                    shell_quote(&chdir_rel.to_string_lossy()),
                ];
                if self.config.profile == SandboxProfile::Strict {
                    parts.push("--require-isolation".to_string());
                }
                for (key, value) in filter_extra_env(extra_env) {
                    parts.push("--env".to_string());
                    parts.push(shell_quote(&format!("{key}={value}")));
                }
                parts.push("--".to_string());
                for arg in argv {
                    parts.push(shell_quote(arg));
                }
                let mut notes = Vec::new();
                if !self.config.allow_network && self.caps.landlock_abi.unwrap_or(0) < 4 {
                    notes.push(
                        "Landlock ABI < 4 cannot restrict TCP network; network is not blocked"
                            .to_string(),
                    );
                }
                return Ok(WrappedShell {
                    command: format!(
                        "#aflyx-sandbox-v1\nmkdir -p -m 700 {scratch} 2>/dev/null || true; ( exec {} ); status=$?; rm -rf {scratch}; exit $status",
                        parts.join(" ")
                    ),
                    isolation: "landlock".to_string(),
                    degraded: false,
                    notes,
                });
            }
        }

        if self.config.profile == SandboxProfile::Strict {
            return Err(SandboxError::IsolationUnavailable(
                "strict profile requires bwrap or the Landlock helper; none is available"
                    .to_string(),
            ));
        }

        // 3. Explicit degraded fallback: workspace confinement + scratch + minimal env.
        let pairs = self.env_pairs("workspace-confined", extra_env);
        let mut env_parts = if self.config.minimal_environment {
            vec!["env".to_string(), "-i".to_string()]
        } else {
            vec!["env".to_string()]
        };
        for (key, value) in &pairs {
            env_parts.push(shell_quote(&format!("{key}={value}")));
        }
        for arg in argv {
            env_parts.push(shell_quote(arg));
        }
        let wrapped = format!(
            "#aflyx-sandbox-v1\nmkdir -p -m 700 {scratch} 2>/dev/null || true; ( cd {} && exec {} ); status=$?; rm -rf {scratch}; exit $status",
            shell_quote(&chdir_abs.to_string_lossy()),
            env_parts.join(" ")
        );
        let mut notes = self.caps.notes.clone();
        notes.push(
            "no kernel isolation backend can be applied; running workspace-confined".to_string(),
        );
        if !self.config.allow_network {
            notes.push("network blocking unavailable in workspace-confined fallback".to_string());
        }
        Ok(WrappedShell {
            command: wrapped,
            isolation: "workspace-confined".to_string(),
            degraded: true,
            notes,
        })
    }

    /// Environment pairs exposed to child processes.
    pub fn environment(&self, isolation: &str) -> BTreeMap<String, String> {
        self.env_pairs(isolation, &[])
    }
}

/// Environment names owned by the sandbox that callers must not override.
pub fn reserved_env_name(name: &str) -> bool {
    matches!(
        name,
        "PATH"
            | "HOME"
            | "TMPDIR"
            | "TMP"
            | "TEMP"
            | "USER"
            | "LANG"
            | "AFLYX_SANDBOX"
            | "AFLYX_WORKSPACE"
            | "AFLYX_SCRATCH"
    )
}

fn filter_extra_env(extra: &[(String, String)]) -> Vec<(String, String)> {
    extra
        .iter()
        .filter(|(key, value)| {
            valid_env_name(key)
                && !reserved_env_name(key)
                && !value.contains('\0')
                && value.len() <= 4096
        })
        .cloned()
        .collect()
}

fn is_shell_name(program: &str) -> bool {
    matches!(
        Path::new(program)
            .file_name()
            .and_then(|name| name.to_str()),
        Some("sh" | "bash")
    )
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
    pub cwd: Option<PathBuf>,
    pub require_isolation: bool,
    pub program: String,
    pub args: Vec<String>,
    /// Extra environment variables validated against reserved names and NUL bytes.
    pub env: Vec<(String, String)>,
}

fn validate_scratch(
    root: &Path,
    config: &SandboxConfig,
    scratch: &Path,
) -> Result<PathBuf, SandboxError> {
    let base = match &config.scratch_root {
        Some(raw) => {
            let resolved = resolve_from_canonical(root, Path::new(raw))?;
            std::fs::canonicalize(&resolved).map_err(|error| {
                SandboxError::Workspace(format!(
                    "cannot access scratch base {}: {error}",
                    resolved.display()
                ))
            })?
        }
        None => {
            let base = default_scratch_base();
            std::fs::canonicalize(&base).map_err(|error| {
                SandboxError::Workspace(format!(
                    "cannot access scratch base {}: {error} (create it first or omit --scratch)",
                    base.display()
                ))
            })?
        }
    };
    let canonical = std::fs::canonicalize(scratch).map_err(|error| {
        SandboxError::Workspace(format!(
            "cannot access scratch directory {}: {error}",
            scratch.display()
        ))
    })?;
    if canonical == base || !canonical.starts_with(&base) {
        return Err(SandboxError::Workspace(format!(
            "scratch directory {} must be a per-run directory inside {}",
            scratch.display(),
            base.display()
        )));
    }
    let metadata = std::fs::metadata(&canonical)?;
    if !metadata.is_dir() {
        return Err(SandboxError::Workspace(
            "scratch path is not a directory".to_string(),
        ));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if metadata.permissions().mode() & 0o077 != 0 {
            return Err(SandboxError::Workspace(format!(
                "scratch directory {} must have 0700 permissions",
                canonical.display()
            )));
        }
    }
    Ok(canonical)
}

/// Execute a child with Landlock (including TCP network denial on ABI >= 4 when the
/// policy disallows network), minimal environment, workspace-confined cwd, process
/// group isolation and runtime limit. Returns the child exit code.
pub fn run_confined(request: &ExecRequest) -> Result<i32, SandboxError> {
    let root = canonical_workspace(&request.workspace)?;
    let (config, policy_path) = SandboxConfig::load(&root)?;
    if policy_path.is_some()
        && config.profile == SandboxProfile::Strict
        && config.integrity_sha256.is_empty()
    {
        return Err(SandboxError::PolicyIntegrity(
            "strict policy requires integritySha256; sign it with the policy editor or API"
                .to_string(),
        ));
    }
    if request.program.is_empty() || request.program.contains('\0') {
        return Err(SandboxError::CommandDenied(request.program.clone()));
    }
    let program_allowed = config.allows_program(&request.program)
        || (is_shell_name(&request.program) && config.allows_shell());
    if !program_allowed {
        return Err(SandboxError::CommandDenied(request.program.clone()));
    }
    let scratch = validate_scratch(&root, &config, &request.scratch)?;
    let workdir = match &request.cwd {
        Some(raw) => resolve_from_canonical(&root, raw)?,
        None => root.clone(),
    };
    if !workdir.is_dir() {
        return Err(SandboxError::Workspace(format!(
            "working directory does not exist inside the workspace: {}",
            workdir.display()
        )));
    }

    let mut notes = Vec::new();
    let landlock_abi = landlock::abi();
    let applied = if landlock_abi.is_some() {
        match landlock::apply(
            &[PathBuf::from("/")],
            &[root.clone(), scratch.clone()],
            config.allow_network,
        ) {
            Ok(()) => Some("landlock"),
            Err(error) => {
                notes.push(format!("landlock unavailable: {error}"));
                None
            }
        }
    } else {
        notes.push("Landlock is not supported by this kernel".to_string());
        None
    };
    let bwrap = if applied.is_none() {
        match find_in_path("bwrap") {
            Some(path) if bwrap_works(&path) => Some(path),
            _ => None,
        }
    } else {
        None
    };
    if applied.is_none() && bwrap.is_none() {
        if request.require_isolation {
            return Err(SandboxError::IsolationUnavailable(
                "no usable isolation backend (Landlock or bubblewrap) is available on this device"
                    .to_string(),
            ));
        }
        notes.push("no kernel isolation backend usable; running workspace-confined".to_string());
    }
    let isolation = if applied.is_some() {
        "landlock"
    } else if bwrap.is_some() {
        if config.allow_network {
            "bwrap-network"
        } else {
            "bwrap"
        }
    } else {
        "workspace-confined"
    };
    if applied.is_some() && !config.allow_network && landlock_abi.unwrap_or(0) < 4 {
        notes.push(
            "Landlock ABI < 4 cannot restrict TCP network; network is not blocked".to_string(),
        );
    }
    if bwrap.is_some() && !config.allow_network {
        notes.push("network blocked by bubblewrap network namespace".to_string());
    }

    let path_env = std::env::var("PATH").unwrap_or_else(|_| "/usr/bin:/bin".to_string());
    let user_env = std::env::var("USER").unwrap_or_else(|_| "aflyx".to_string());
    let mut pairs: Vec<(String, String)> = vec![
        ("PATH".to_string(), path_env),
        ("HOME".to_string(), root.to_string_lossy().into_owned()),
        ("TMPDIR".to_string(), scratch.to_string_lossy().into_owned()),
        ("TMP".to_string(), scratch.to_string_lossy().into_owned()),
        ("TEMP".to_string(), scratch.to_string_lossy().into_owned()),
        ("USER".to_string(), user_env),
        ("LANG".to_string(), "C.UTF-8".to_string()),
        ("AFLYX_SANDBOX".to_string(), isolation.to_string()),
        (
            "AFLYX_WORKSPACE".to_string(),
            root.to_string_lossy().into_owned(),
        ),
        (
            "AFLYX_SCRATCH".to_string(),
            scratch.to_string_lossy().into_owned(),
        ),
    ];
    for name in &config.env_allowlist {
        if let Ok(value) = std::env::var(name) {
            pairs.push((name.clone(), value));
        }
    }
    for (key, value) in &request.env {
        if !valid_env_name(key)
            || reserved_env_name(key)
            || value.contains('\0')
            || value.len() > 4096
        {
            return Err(SandboxError::InvalidPolicy(format!(
                "invalid sandbox environment variable: {key:?}"
            )));
        }
    }
    for note in &notes {
        eprintln!("aflyx sandbox: {note}");
    }

    let mut command = if let Some(bwrap) = &bwrap {
        let mut command = Command::new(bwrap);
        command.args([
            "--die-with-parent",
            "--unshare-user",
            "--unshare-pid",
            "--unshare-ipc",
            "--unshare-uts",
            "--ro-bind",
            "/",
            "/",
            "--dev",
            "/dev",
            "--proc",
            "/proc",
        ]);
        command
            .arg("--bind")
            .arg(&root)
            .arg(&root)
            .arg("--bind")
            .arg(&scratch)
            .arg(&scratch)
            .arg("--chdir")
            .arg(&workdir);
        if !config.allow_network {
            command.arg("--unshare-net");
        }
        if config.minimal_environment {
            command.arg("--clearenv");
        }
        for (key, value) in &pairs {
            command.arg("--setenv").arg(key).arg(value);
        }
        for (key, value) in &request.env {
            command.arg("--setenv").arg(key).arg(value);
        }
        command.arg("--").arg(&request.program).args(&request.args);
        command
    } else {
        let mut command = Command::new(&request.program);
        command.args(&request.args);
        command.current_dir(&workdir);
        if config.minimal_environment {
            command.env_clear();
        }
        for (key, value) in &pairs {
            command.env(key, value);
        }
        for (key, value) in &request.env {
            command.env(key, value);
        }
        command
    };

    let own_group = bwrap.is_none();
    #[cfg(unix)]
    if own_group {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }

    // Resource limits are inherited by every descendant of the sandboxed command.
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        let limits = config.limits.clone();
        let cpu = limits
            .cpu_seconds
            .unwrap_or_else(|| config.max_runtime_seconds.saturating_add(30));
        // SAFETY: the closure only calls setrlimit (async-signal-safe) and allocates nothing.
        unsafe {
            command.pre_exec(move || {
                apply_resource_limits(&limits, cpu);
                Ok(())
            });
        }
    }

    let mut child = command.spawn()?;
    let deadline = Instant::now() + Duration::from_secs(config.max_runtime_seconds);
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break status;
        }
        if Instant::now() >= deadline {
            #[cfg(unix)]
            if own_group {
                // SAFETY: negative pid targets the process group created above.
                unsafe {
                    libc::kill(-(child.id() as i32), libc::SIGKILL);
                }
                let _ = child.wait();
            } else {
                let _ = child.kill();
                let _ = child.wait();
            }
            #[cfg(not(unix))]
            {
                let _ = child.kill();
                let _ = child.wait();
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

#[cfg(unix)]
fn apply_resource_limits(limits: &ResourceLimits, cpu_seconds: u64) {
    let set = |resource, soft: u64, hard: u64| {
        let limit = libc::rlimit {
            rlim_cur: soft as libc::rlim_t,
            rlim_max: hard as libc::rlim_t,
        };
        // Best effort: a kernel may not support a limit (common on Android). Spawning must
        // still work; the limits that are supported are inherited by the whole process tree.
        unsafe {
            libc::setrlimit(resource as _, &limit);
        }
    };
    set(libc::RLIMIT_CPU, cpu_seconds, cpu_seconds.saturating_add(1));
    if !limits.allow_core_dumps {
        set(libc::RLIMIT_CORE, 0, 0);
    }
    if let Some(value) = limits.max_open_files {
        set(libc::RLIMIT_NOFILE, value, value);
    }
    if let Some(value) = limits.max_file_size_bytes {
        set(libc::RLIMIT_FSIZE, value, value);
    }
    if let Some(value) = limits.address_space_bytes {
        set(libc::RLIMIT_AS, value, value);
    }
    if let Some(value) = limits.max_processes {
        set(libc::RLIMIT_NPROC, value, value);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sandbox_with_caps(root: &Path, config: SandboxConfig, caps: Capabilities) -> Sandbox {
        let root = canonical_workspace(root).unwrap();
        let scratch = ScratchDir::create(&root, &config).unwrap();
        Sandbox {
            root,
            config,
            policy_path: None,
            scratch,
            caps,
        }
    }

    fn no_caps() -> Capabilities {
        Capabilities {
            platform: std::env::consts::OS.to_string(),
            arch: std::env::consts::ARCH.to_string(),
            bwrap_path: None,
            proot_path: None,
            unshare_path: None,
            landlock_abi: None,
            seccomp: false,
            effective: "workspace-confined".to_string(),
            degraded: true,
            notes: Vec::new(),
        }
    }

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
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                assert_eq!(
                    std::fs::metadata(&scratch_path)
                        .unwrap()
                        .permissions()
                        .mode()
                        & 0o777,
                    0o700
                );
            }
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
        std::fs::create_dir_all(root.join(".aflyx")).unwrap();
        std::fs::write(
            root.join(".aflyx/policy.json"),
            br#"{"allowCommands":["sh"]}"#,
        )
        .unwrap();
        let sandbox = Sandbox::for_workspace(&root).unwrap();
        let wrapped = sandbox.wrap_shell("echo hello").unwrap();
        assert!(wrapped.command.contains("/bin/sh"), "{}", wrapped.command);
        assert!(
            wrapped.command.contains("echo hello"),
            "{}",
            wrapped.command
        );
        assert!(!wrapped.isolation.is_empty());
    }

    #[test]
    fn scratch_root_must_stay_inside_workspace() {
        let dir = tempfile::tempdir().unwrap();
        let root = canonical_workspace(dir.path()).unwrap();
        let mut config = SandboxConfig::default();
        config.scratch_root = Some("../outside-scratch".to_string());
        assert!(matches!(
            ScratchDir::create(&root, &config),
            Err(SandboxError::PathEscape(_))
        ));
        config.scratch_root = Some(".scratch".to_string());
        let scratch = ScratchDir::create(&root, &config).unwrap();
        assert!(scratch.path().starts_with(root.join(".scratch")));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                std::fs::metadata(scratch.path())
                    .unwrap()
                    .permissions()
                    .mode()
                    & 0o777,
                0o700
            );
        }
    }

    #[test]
    #[cfg(unix)]
    fn resolve_write_is_symlink_safe_for_policy() {
        let dir = tempfile::tempdir().unwrap();
        let root = canonical_workspace(dir.path()).unwrap();
        std::fs::create_dir_all(root.join(".aflyx")).unwrap();
        std::fs::write(root.join(".aflyx/policy.json"), b"{}").unwrap();
        std::fs::write(root.join("real.json"), b"{}").unwrap();
        let sandbox = Sandbox::for_workspace(&root).unwrap();
        // Symlink pointing TO the policy file cannot be used to modify it.
        std::os::unix::fs::symlink(root.join(".aflyx/policy.json"), root.join("alias.json"))
            .unwrap();
        assert!(matches!(
            sandbox.resolve_write(Path::new("alias.json")),
            Err(SandboxError::ProtectedPath(_))
        ));
        // A symlink inside root pointing elsewhere must not let writes bypass protection
        // when the resolved target itself is a protected policy path.
        std::os::unix::fs::symlink(root.join("real.json"), root.join(".aflyx/policy.jsonc"))
            .unwrap();
        assert!(matches!(
            sandbox.resolve_write(Path::new(".aflyx/policy.jsonc")),
            Err(SandboxError::ProtectedPath(_))
        ));
        // Writing unrelated files still works.
        assert_eq!(
            sandbox.resolve_write(Path::new("ok.txt")).unwrap(),
            root.join("ok.txt")
        );
    }

    #[test]
    fn fallback_is_honest_about_isolation_and_environment() {
        let dir = tempfile::tempdir().unwrap();
        let mut config = SandboxConfig::default();
        config.allow_commands = vec!["*".to_string()];
        let sandbox = sandbox_with_caps(dir.path(), config, no_caps());
        let wrapped = sandbox.wrap_shell("printf ok").unwrap();
        assert_eq!(wrapped.isolation, "workspace-confined");
        assert!(wrapped.degraded);
        assert!(
            wrapped.command.contains("mkdir -p -m 700"),
            "{}",
            wrapped.command
        );
        assert!(wrapped.command.contains("cd "), "{}", wrapped.command);
        assert!(
            wrapped.command.contains("exec env -i"),
            "{}",
            wrapped.command
        );
        assert!(
            wrapped.command.contains("AFLYX_SANDBOX=workspace-confined"),
            "{}",
            wrapped.command
        );
        assert!(!wrapped.command.contains("AFLYX_SANDBOX=bwrap"));
        assert!(
            wrapped
                .notes
                .iter()
                .any(|note| note.contains("network blocking")),
            "{:?}",
            wrapped.notes
        );
    }

    #[test]
    fn bwrap_wrapping_enforces_namespaces_env_and_network_policy() {
        let dir = tempfile::tempdir().unwrap();
        let mut config = SandboxConfig::default();
        config.allow_commands = vec!["*".to_string()];
        let mut caps = no_caps();
        caps.bwrap_path = Some("/usr/bin/bwrap".to_string());
        caps.effective = "bwrap".to_string();
        caps.degraded = false;
        let sandbox = sandbox_with_caps(dir.path(), config, caps);
        let wrapped = sandbox.wrap_shell("echo hi").unwrap();
        assert_eq!(wrapped.isolation, "bwrap");
        assert!(!wrapped.degraded);
        assert!(
            wrapped.command.contains("--unshare-user"),
            "{}",
            wrapped.command
        );
        assert!(
            wrapped.command.contains("--unshare-pid"),
            "{}",
            wrapped.command
        );
        assert!(
            wrapped.command.contains("--unshare-net"),
            "{}",
            wrapped.command
        );
        assert!(
            wrapped.command.contains("--clearenv"),
            "{}",
            wrapped.command
        );
        assert!(
            wrapped.command.contains("AFLYX_SANDBOX bwrap"),
            "{}",
            wrapped.command
        );
        assert!(
            wrapped.command.contains("/bin/sh -c 'echo hi'"),
            "{}",
            wrapped.command
        );

        let mut permissive = SandboxConfig::default();
        permissive.allow_commands = vec!["*".to_string()];
        permissive.allow_network = true;
        let sandbox = sandbox_with_caps(dir.path(), permissive, sandbox.caps.clone());
        let wrapped = sandbox.wrap_shell("echo hi").unwrap();
        assert!(
            !wrapped.command.contains("--unshare-net"),
            "{}",
            wrapped.command
        );
        assert!(
            wrapped.command.contains("AFLYX_SANDBOX bwrap-network"),
            "{}",
            wrapped.command
        );
    }

    #[test]
    fn landlock_wrapping_uses_helper_and_strict_fails_closed() {
        let dir = tempfile::tempdir().unwrap();
        let mut config = SandboxConfig::default();
        config.profile = SandboxProfile::Strict;
        let mut caps = no_caps();
        caps.landlock_abi = Some(4);
        caps.effective = "landlock".to_string();
        caps.degraded = false;
        let sandbox = sandbox_with_caps(dir.path(), config, caps.clone());
        let helper = Some(PathBuf::from("/usr/bin/aflyx"));
        let wrapped = sandbox
            .wrap_argv(
                &["echo".to_string(), "hi".to_string()],
                &sandbox.root,
                Path::new("."),
                helper.clone(),
                &[],
            )
            .unwrap();
        assert_eq!(wrapped.isolation, "landlock");
        assert!(
            wrapped.command.contains("sandbox exec"),
            "{}",
            wrapped.command
        );
        assert!(
            wrapped.command.contains("--require-isolation"),
            "{}",
            wrapped.command
        );
        assert!(wrapped.command.contains("--cwd ."), "{}", wrapped.command);
        assert!(
            wrapped.command.contains("-- echo hi"),
            "{}",
            wrapped.command
        );

        // Strict profile without any backend fails closed instead of degrading silently.
        let mut degraded_caps = no_caps();
        degraded_caps.landlock_abi = Some(4);
        let strict = sandbox_with_caps(
            dir.path(),
            SandboxConfig {
                profile: SandboxProfile::Strict,
                ..SandboxConfig::default()
            },
            degraded_caps,
        );
        assert!(matches!(
            strict.wrap_argv(
                &["sh".to_string(), "-c".to_string(), "true".to_string()],
                &strict.root,
                Path::new("."),
                None,
                &[],
            ),
            Err(SandboxError::IsolationUnavailable(_))
        ));
    }

    #[test]
    fn allowlist_applies_to_shells_and_structured_programs() {
        let dir = tempfile::tempdir().unwrap();
        let mut config = SandboxConfig::default();
        config.allow_commands = vec!["git".to_string()];
        let sandbox = sandbox_with_caps(dir.path(), config, no_caps());

        assert!(matches!(
            sandbox.wrap_shell("echo hi"),
            Err(SandboxError::CommandDenied(_))
        ));
        assert!(matches!(
            sandbox.wrap_program(
                "sh",
                &["-c".to_string(), "true".to_string()],
                Path::new(".")
            ),
            Err(SandboxError::CommandDenied(_))
        ));
        assert!(matches!(
            sandbox.wrap_program("/tmp/git", &[], Path::new(".")),
            Err(SandboxError::CommandDenied(_))
        ));
        assert!(matches!(
            sandbox.wrap_program("git", &[], Path::new("..")),
            Err(SandboxError::PathEscape(_))
        ));
        let wrapped = sandbox
            .wrap_program("git", &["status".to_string()], Path::new("."))
            .unwrap();
        assert_eq!(wrapped.isolation, "workspace-confined");
        assert!(wrapped.command.contains("AFLYX_SANDBOX=workspace-confined"));
        assert!(
            wrapped.command.contains(" git status "),
            "{}",
            wrapped.command
        );
    }

    #[test]
    fn wrap_shell_at_env_confines_cwd_and_filters_environment() {
        let dir = tempfile::tempdir().unwrap();
        let root = canonical_workspace(dir.path()).unwrap();
        std::fs::create_dir(root.join("sub")).unwrap();
        let mut config = SandboxConfig::default();
        config.allow_commands = vec!["sh".to_string()];
        let sandbox = sandbox_with_caps(dir.path(), config, no_caps());
        let sub = root.join("sub");
        let wrapped = sandbox
            .wrap_shell_at_env(
                "echo hi",
                &sub,
                &[
                    ("AFLYX_SESSION_ID".to_string(), "ses_1".to_string()),
                    ("HOME".to_string(), "/evil".to_string()),
                    ("BAD-NAME".to_string(), "x".to_string()),
                    ("SECRET".to_string(), "leak".to_string()),
                ],
            )
            .unwrap();
        assert!(
            wrapped.command.contains(&sub.display().to_string()),
            "{}",
            wrapped.command
        );
        assert!(
            wrapped.command.contains("AFLYX_SESSION_ID=ses_1"),
            "{}",
            wrapped.command
        );
        assert!(
            wrapped.command.contains("SECRET=leak"),
            "{}",
            wrapped.command
        );
        assert!(
            !wrapped.command.contains("HOME=/evil"),
            "reserved HOME must not be overridden: {}",
            wrapped.command
        );
        assert!(
            !wrapped.command.contains("BAD-NAME"),
            "invalid env names must be dropped: {}",
            wrapped.command
        );

        // cwd outside the workspace fails closed.
        let outside = tempfile::tempdir().unwrap();
        assert!(matches!(
            sandbox.wrap_shell_at("true", outside.path()),
            Err(SandboxError::PathEscape(_))
        ));
        assert!(matches!(
            sandbox.wrap_shell_at("true", &root.join("missing")),
            Err(SandboxError::Workspace(_))
        ));
        let mut restricted = SandboxConfig::default();
        restricted.allow_commands = vec!["cat".to_string()];
        let strict = sandbox_with_caps(dir.path(), restricted, no_caps());
        assert!(matches!(
            strict.wrap_shell_at("echo hi", &root),
            Err(SandboxError::CommandDenied(_))
        ));
    }

    #[test]
    fn wrap_program_env_preserves_terminal_markers() {
        let dir = tempfile::tempdir().unwrap();
        let root = canonical_workspace(dir.path()).unwrap();
        let mut config = SandboxConfig::default();
        config.allow_commands = vec!["sh".to_string()];
        let sandbox = sandbox_with_caps(dir.path(), config, no_caps());
        let wrapped = sandbox
            .wrap_program_env(
                "sh",
                &["-c".to_string(), "true".to_string()],
                Path::new("."),
                &[
                    ("TERM".to_string(), "xterm-256color".to_string()),
                    ("AFLYX_TERMINAL".to_string(), "1".to_string()),
                    ("TMPDIR".to_string(), "/evil".to_string()),
                ],
            )
            .unwrap();
        assert!(
            wrapped.command.contains("AFLYX_TERMINAL=1"),
            "{}",
            wrapped.command
        );
        assert!(
            wrapped.command.contains("TERM=xterm-256color"),
            "{}",
            wrapped.command
        );
        assert!(
            !wrapped.command.contains("TMPDIR=/evil"),
            "{}",
            wrapped.command
        );
        assert!(root.is_dir());
    }

    #[test]
    fn run_confined_rejects_bad_scratch_before_isolating() {
        let dir = tempfile::tempdir().unwrap();
        let root = canonical_workspace(dir.path()).unwrap();
        let scratch = root.join("not-in-scratch-base");
        std::fs::create_dir(&scratch).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&scratch, std::fs::Permissions::from_mode(0o700)).unwrap();
        }
        std::fs::create_dir_all(root.join(".aflyx")).unwrap();
        let mut policy = serde_json::to_value(SandboxConfig::default()).unwrap();
        policy["allowCommands"] = serde_json::json!(["sh"]);
        std::fs::write(
            root.join(".aflyx/policy.json"),
            serde_json::to_vec(&policy).unwrap(),
        )
        .unwrap();
        let request = ExecRequest {
            workspace: root.clone(),
            scratch,
            cwd: None,
            require_isolation: false,
            program: "sh".to_string(),
            args: vec!["-c".to_string(), "true".to_string()],
            env: Vec::new(),
        };
        assert!(matches!(
            run_confined(&request),
            Err(SandboxError::Workspace(_))
        ));
    }

    #[cfg(unix)]
    #[test]
    fn confines_children_with_resource_limits() {
        let dir = tempfile::tempdir().unwrap();
        let root = canonical_workspace(dir.path()).unwrap();
        std::fs::create_dir_all(root.join(".aflyx")).unwrap();
        let mut policy = serde_json::to_value(SandboxConfig::default()).unwrap();
        policy["limits"]["maxOpenFiles"] = serde_json::json!(64);
        policy["allowCommands"] = serde_json::json!(["sh"]);
        std::fs::write(
            root.join(".aflyx/policy.json"),
            serde_json::to_vec(&policy).unwrap(),
        )
        .unwrap();
        let scratch = ScratchDir::create(&root, &SandboxConfig::default()).unwrap();
        let request = ExecRequest {
            workspace: root.clone(),
            scratch: scratch.path().to_path_buf(),
            cwd: None,
            require_isolation: false,
            program: "sh".into(),
            args: vec!["-c".into(), "ulimit -n > limits.txt".into()],
            env: Vec::new(),
        };
        assert_eq!(run_confined(&request).unwrap(), 0);
        let value: u64 = std::fs::read_to_string(root.join("limits.txt"))
            .unwrap()
            .trim()
            .parse()
            .unwrap();
        assert_eq!(value, 64);
    }
}
