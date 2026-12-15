//! Local-first workflow execution. Commands are argv-only; no shell expansion.
use serde::{Deserialize, Serialize};
use std::{
    path::{Path, PathBuf},
    process::Stdio,
    time::Duration,
};
use tokio::{io::AsyncRead, process::Command, time::timeout};
use uuid::Uuid;

#[derive(Clone, Debug, Serialize, Deserialize)]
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

fn default_timezone() -> String {
    "UTC".to_string()
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Action {
    Process {
        program: String,
        #[serde(default)]
        args: Vec<String>,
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
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct WorkflowSpec {
    pub name: String,
    pub trigger: Trigger,
    pub actions: Vec<Action>,
    #[serde(default = "default_timeout")]
    pub max_runtime_seconds: u64,
    #[serde(default)]
    pub enabled: bool,
}
fn default_timeout() -> u64 {
    300
}

#[derive(Clone, Debug)]
pub struct RuntimePolicy {
    pub workspace_root: PathBuf,
    pub allowed_executables: Vec<String>,
    pub allowed_termux_commands: Vec<String>,
    pub max_runtime_seconds: u64,
    pub max_actions: usize,
}

#[derive(Clone, Debug, Serialize)]
pub struct ActionResult {
    pub index: usize,
    pub kind: String,
    pub success: bool,
    pub exit_code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
    pub elapsed_ms: u128,
}

#[derive(Clone, Debug, Serialize)]
pub struct WorkflowResult {
    pub run_id: String,
    pub success: bool,
    pub actions: Vec<ActionResult>,
}

impl WorkflowSpec {
    /// Próxima ejecución UTC para el trigger (si aplica).
    pub fn next_run(&self, now: chrono::DateTime<chrono::Utc>) -> anyhow::Result<Option<i64>> {
        match &self.trigger {
            Trigger::Interval { every_seconds } => {
                Ok(Some(now.timestamp() + *every_seconds as i64))
            }
            Trigger::Cron {
                expression,
                timezone,
            } => {
                let cron = crate::cron::CronTrigger::parse(expression.as_str(), timezone.as_str())?;
                Ok(Some(cron.next_timestamp(now)?))
            }
            _ => Ok(None),
        }
    }

    pub fn validate(&self, policy: &RuntimePolicy) -> anyhow::Result<()> {
        if self.name.trim().is_empty() || self.name.len() > 120 {
            anyhow::bail!("workflow name must contain 1..=120 bytes");
        }
        if self.actions.is_empty() || self.actions.len() > policy.max_actions {
            anyhow::bail!("workflow action count is outside policy limits");
        }
        if self.max_runtime_seconds == 0 || self.max_runtime_seconds > policy.max_runtime_seconds {
            anyhow::bail!("workflow runtime exceeds policy");
        }
        match &self.trigger {
            Trigger::Interval { every_seconds }
                if *every_seconds < 5 || *every_seconds > 31_536_000 =>
            {
                anyhow::bail!("interval trigger must be between 5 seconds and one year")
            }
            Trigger::Cron {
                expression,
                timezone,
            } => {
                crate::cron::CronTrigger::parse(expression, timezone)
                    .map_err(|error| anyhow::anyhow!("cron inválido: {error}"))?;
            }
            Trigger::FileChanged { path, poll_seconds } => {
                if *poll_seconds < 10 || *poll_seconds > 3600 {
                    anyhow::bail!("file_changed poll_seconds must be between 10 and 3600");
                }
                file_fingerprint(&policy.workspace_root, path)?;
            }
            _ => {}
        }
        for action in &self.actions {
            match action {
                Action::Process {
                    program,
                    args,
                    cwd,
                    timeout_seconds,
                } => {
                    if args.len() > 128 || args.iter().any(|a| a.len() > 16 * 1024) {
                        anyhow::bail!("process arguments exceed policy limits");
                    }
                    if program.is_empty()
                        || Path::new(program).components().count() != 1
                        || is_shell_interpreter(program)
                        || !policy.allowed_executables.iter().any(|x| x == program)
                    {
                        anyhow::bail!(
                            "process executable is not allowlisted as a safe bare name: {program}"
                        );
                    }
                    ensure_existing_inside(&policy.workspace_root, cwd)?;
                    if timeout_seconds.unwrap_or(self.max_runtime_seconds)
                        > self.max_runtime_seconds
                    {
                        anyhow::bail!("action timeout exceeds workflow timeout");
                    }
                }
                Action::WriteFile {
                    path,
                    content,
                    create_parents,
                } => {
                    if content.len() > 2 * 1024 * 1024 {
                        anyhow::bail!("write payload exceeds 2 MiB");
                    }
                    if *create_parents {
                        ensure_future_parent_inside(&policy.workspace_root, path)?;
                    } else {
                        ensure_parent_inside(&policy.workspace_root, path)?;
                    }
                }
                Action::CopyFile { from, to } => {
                    ensure_existing_inside(&policy.workspace_root, from)?;
                    let target = ensure_parent_inside(&policy.workspace_root, to)?;
                    if let Ok(meta) = std::fs::symlink_metadata(&target) {
                        if meta.file_type().is_symlink() {
                            anyhow::bail!("copy target cannot be a symbolic link");
                        }
                    }
                }
                Action::TermuxApi { command, args } => {
                    if args.len() > 64 || args.iter().any(|a| a.len() > 8 * 1024) {
                        anyhow::bail!("Termux API arguments exceed policy limits");
                    }
                    if !command.starts_with("termux-")
                        || !policy.allowed_termux_commands.iter().any(|x| x == command)
                    {
                        anyhow::bail!("Termux API command is not explicitly enabled: {command}");
                    }
                }
                Action::Delay { milliseconds } if *milliseconds > 30_000 => {
                    anyhow::bail!("single delay cannot exceed 30 seconds")
                }
                _ => {}
            }
        }
        Ok(())
    }
}

fn canonical_root(root: &Path) -> anyhow::Result<PathBuf> {
    Ok(std::fs::canonicalize(root)?)
}
fn ensure_existing_inside(root: &Path, path: &Path) -> anyhow::Result<PathBuf> {
    let root = canonical_root(root)?;
    let candidate = if path.is_absolute() {
        path.to_path_buf()
    } else {
        root.join(path)
    };
    let canonical = std::fs::canonicalize(candidate)?;
    if !canonical.starts_with(&root) {
        anyhow::bail!("path escapes workflow workspace");
    }
    Ok(canonical)
}
fn ensure_future_parent_inside(root: &Path, path: &Path) -> anyhow::Result<PathBuf> {
    let root = canonical_root(root)?;
    let candidate = if path.is_absolute() {
        path.to_path_buf()
    } else {
        root.join(path)
    };
    let mut ancestor = candidate
        .parent()
        .ok_or_else(|| anyhow::anyhow!("target has no parent"))?
        .to_path_buf();
    while !ancestor.exists() {
        if !ancestor.pop() {
            anyhow::bail!("no existing parent for target");
        }
    }
    let canonical = std::fs::canonicalize(ancestor)?;
    if !canonical.starts_with(&root) {
        anyhow::bail!("target parent escapes workflow workspace");
    }
    Ok(candidate)
}
fn ensure_parent_inside(root: &Path, path: &Path) -> anyhow::Result<PathBuf> {
    let root = canonical_root(root)?;
    let candidate = if path.is_absolute() {
        path.to_path_buf()
    } else {
        root.join(path)
    };
    let parent = candidate
        .parent()
        .ok_or_else(|| anyhow::anyhow!("target has no parent"))?;
    let canonical_parent = std::fs::canonicalize(parent)?;
    if !canonical_parent.starts_with(&root) {
        anyhow::bail!("target parent escapes workflow workspace");
    }
    let name = candidate
        .file_name()
        .ok_or_else(|| anyhow::anyhow!("target has no file name"))?;
    Ok(canonical_parent.join(name))
}

pub async fn execute(
    spec: &WorkflowSpec,
    policy: &RuntimePolicy,
) -> anyhow::Result<WorkflowResult> {
    spec.validate(policy)?;
    timeout(
        Duration::from_secs(spec.max_runtime_seconds),
        execute_inner(spec, policy),
    )
    .await
    .map_err(|_| anyhow::anyhow!("workflow total runtime exceeded its deadline"))?
}

async fn execute_inner(
    spec: &WorkflowSpec,
    policy: &RuntimePolicy,
) -> anyhow::Result<WorkflowResult> {
    let started = tokio::time::Instant::now();
    let run_id = Uuid::new_v4().to_string();
    let mut results = Vec::with_capacity(spec.actions.len());
    for (index, action) in spec.actions.iter().enumerate() {
        if started.elapsed() > Duration::from_secs(spec.max_runtime_seconds) {
            anyhow::bail!("workflow deadline exceeded");
        }
        let step_start = tokio::time::Instant::now();
        let (kind, exit_code, stdout, stderr, success) = match action {
            Action::Process {
                program,
                args,
                cwd,
                timeout_seconds,
            } => {
                let mut cmd = Command::new(program);
                cmd.args(args)
                    .current_dir(ensure_existing_inside(&policy.workspace_root, cwd)?)
                    .env_clear()
                    .env("CI", "1")
                    .kill_on_drop(true)
                    .stdout(Stdio::piped())
                    .stderr(Stdio::piped());
                // Give each action its own process group. On Unix, timeout/cancellation
                // can then terminate descendants instead of orphaning grandchildren.
                #[cfg(unix)]
                {
                    use std::os::unix::process::CommandExt;
                    cmd.as_std_mut().process_group(0);
                }
                for key in [
                    "PATH",
                    "HOME",
                    "TMPDIR",
                    "PREFIX",
                    "TERM",
                    "LANG",
                    "LC_ALL",
                    "ANDROID_ROOT",
                    "ANDROID_DATA",
                ] {
                    if let Ok(value) = std::env::var(key) {
                        cmd.env(key, value);
                    }
                }
                let limit = timeout_seconds
                    .unwrap_or(spec.max_runtime_seconds)
                    .min(spec.max_runtime_seconds);
                match cmd.spawn() {
                    Ok(mut child) => {
                        let out = child
                            .stdout
                            .take()
                            .ok_or_else(|| anyhow::anyhow!("stdout pipe unavailable"))?;
                        let err = child
                            .stderr
                            .take()
                            .ok_or_else(|| anyhow::anyhow!("stderr pipe unavailable"))?;
                        let out_task = tokio::spawn(drain_capped(out, 64_000));
                        let err_task = tokio::spawn(drain_capped(err, 64_000));
                        let status = match timeout(Duration::from_secs(limit), child.wait()).await {
                            Ok(Ok(status)) => Some(status),
                            Ok(Err(e)) => {
                                let _ = out_task.await;
                                let _ = err_task.await;
                                return Err(e.into());
                            }
                            Err(_) => {
                                terminate_process_tree(&mut child).await;
                                None
                            }
                        };
                        let stdout = out_task.await??;
                        let stderr = err_task.await??;
                        match status {
                            Some(st) => ("process", st.code(), stdout, stderr, st.success()),
                            None => (
                                "process",
                                None,
                                stdout,
                                "process timed out and was killed".into(),
                                false,
                            ),
                        }
                    }
                    Err(e) => ("process", None, String::new(), e.to_string(), false),
                }
            }
            Action::WriteFile {
                path,
                content,
                create_parents,
            } => {
                let target = if *create_parents {
                    let root = canonical_root(&policy.workspace_root)?;
                    let candidate = if path.is_absolute() {
                        path.clone()
                    } else {
                        root.join(path)
                    };
                    let parent = candidate
                        .parent()
                        .ok_or_else(|| anyhow::anyhow!("target has no parent"))?;
                    let mut ancestor = parent.to_path_buf();
                    while !ancestor.exists() {
                        if !ancestor.pop() {
                            anyhow::bail!("no existing parent for target");
                        }
                    }
                    let canonical_ancestor = std::fs::canonicalize(&ancestor)?;
                    if !canonical_ancestor.starts_with(&root) {
                        anyhow::bail!("target parent escapes workflow workspace");
                    }
                    std::fs::create_dir_all(parent)?;
                    ensure_parent_inside(&root, &candidate)?
                } else {
                    ensure_parent_inside(&policy.workspace_root, path)?
                };
                atomic_write(&target, content.as_bytes())?;
                (
                    "write_file",
                    Some(0),
                    target.display().to_string(),
                    String::new(),
                    true,
                )
            }
            Action::CopyFile { from, to } => {
                let source = ensure_existing_inside(&policy.workspace_root, from)?;
                let target = ensure_parent_inside(&policy.workspace_root, to)?;
                std::fs::copy(&source, &target)?;
                (
                    "copy_file",
                    Some(0),
                    format!("{} -> {}", source.display(), target.display()),
                    String::new(),
                    true,
                )
            }
            Action::TermuxApi { command, args } => {
                let mut cmd = Command::new(command);
                cmd.args(args)
                    .env_clear()
                    .kill_on_drop(true)
                    .stdout(Stdio::piped())
                    .stderr(Stdio::piped());
                #[cfg(unix)]
                {
                    use std::os::unix::process::CommandExt;
                    cmd.as_std_mut().process_group(0);
                }
                for key in [
                    "PATH",
                    "HOME",
                    "TMPDIR",
                    "PREFIX",
                    "TERM",
                    "LANG",
                    "LC_ALL",
                    "ANDROID_ROOT",
                    "ANDROID_DATA",
                ] {
                    if let Ok(value) = std::env::var(key) {
                        cmd.env(key, value);
                    }
                }
                match cmd.spawn() {
                    Ok(mut child) => {
                        let out = child
                            .stdout
                            .take()
                            .ok_or_else(|| anyhow::anyhow!("Termux stdout pipe unavailable"))?;
                        let err = child
                            .stderr
                            .take()
                            .ok_or_else(|| anyhow::anyhow!("Termux stderr pipe unavailable"))?;
                        let out_task = tokio::spawn(drain_capped(out, 16_000));
                        let err_task = tokio::spawn(drain_capped(err, 16_000));
                        let status = match timeout(Duration::from_secs(15), child.wait()).await {
                            Ok(Ok(status)) => Some(status),
                            Ok(Err(e)) => {
                                let _ = out_task.await;
                                let _ = err_task.await;
                                return Err(e.into());
                            }
                            Err(_) => {
                                terminate_process_tree(&mut child).await;
                                None
                            }
                        };
                        let stdout = out_task.await??;
                        let stderr = err_task.await??;
                        match status {
                            Some(st) => ("termux_api", st.code(), stdout, stderr, st.success()),
                            None => (
                                "termux_api",
                                None,
                                stdout,
                                "Termux API command timed out".into(),
                                false,
                            ),
                        }
                    }
                    Err(e) => ("termux_api", None, String::new(), e.to_string(), false),
                }
            }
            Action::Delay { milliseconds } => {
                tokio::time::sleep(Duration::from_millis(*milliseconds)).await;
                ("delay", Some(0), String::new(), String::new(), true)
            }
        };
        results.push(ActionResult {
            index,
            kind: kind.into(),
            success,
            exit_code,
            stdout,
            stderr,
            elapsed_ms: step_start.elapsed().as_millis(),
        });
        if !success {
            break;
        }
    }
    let success = results.len() == spec.actions.len() && results.iter().all(|r| r.success);
    Ok(WorkflowResult {
        run_id,
        success,
        actions: results,
    })
}
/// Terminate the complete action process group on Unix. On non-Unix platforms,
/// Tokio's child kill is the portable fallback; platform job objects are a later adapter.
pub(crate) async fn terminate_process_tree(child: &mut tokio::process::Child) {
    #[cfg(unix)]
    {
        if let Some(pid) = child.id() {
            if let Ok(pid) = i32::try_from(pid) {
                // Negative PID addresses the process group created with process_group(0).
                // ESRCH means the group already exited; wait still reaps the direct child.
                unsafe {
                    libc::kill(-pid, libc::SIGKILL);
                }
            }
        }
    }
    #[cfg(not(unix))]
    {
        let _ = child.kill().await;
    }
    let _ = child.wait().await;
}

/// Content+metadata fingerprint for bounded local polling. Existing files must be regular,
/// inside the canonical workspace and no larger than 1 MiB; a missing leaf is represented
/// explicitly so creation/deletion can be detected. This is a change detector,
/// not a cryptographic integrity primitive or a kernel event watcher.
pub fn file_fingerprint(root: &Path, path: &Path) -> anyhow::Result<String> {
    use std::hash::{Hash, Hasher};
    let root = canonical_root(root)?;
    let candidate = if path.is_absolute() {
        path.to_path_buf()
    } else {
        root.join(path)
    };
    let file = match std::fs::canonicalize(&candidate) {
        Ok(file) => {
            if !file.starts_with(&root) {
                anyhow::bail!("watched path escapes workflow workspace");
            }
            file
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            let parent = candidate
                .parent()
                .ok_or_else(|| anyhow::anyhow!("watched path has no parent"))?;
            let canonical_parent = std::fs::canonicalize(parent)?;
            if !canonical_parent.starts_with(&root) {
                anyhow::bail!("watched path parent escapes workflow workspace");
            }
            return Ok("missing".to_owned());
        }
        Err(error) => return Err(error.into()),
    };
    let metadata = std::fs::metadata(&file)?;
    if !metadata.is_file() || metadata.len() > 1024 * 1024 {
        anyhow::bail!("file watcher supports regular files up to 1 MiB");
    }
    let bytes = std::fs::read(&file)?;
    let modified = metadata
        .modified()?
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    bytes.hash(&mut hasher);
    metadata.len().hash(&mut hasher);
    modified.hash(&mut hasher);
    Ok(format!("{:016x}", hasher.finish()))
}

pub(crate) fn is_shell_interpreter(program: &str) -> bool {
    matches!(
        program.to_ascii_lowercase().as_str(),
        "sh" | "bash"
            | "zsh"
            | "fish"
            | "dash"
            | "ash"
            | "ksh"
            | "csh"
            | "tcsh"
            | "cmd"
            | "cmd.exe"
            | "powershell"
            | "powershell.exe"
            | "pwsh"
            | "busybox"
    )
}
pub(crate) async fn drain_capped<R: AsyncRead + Unpin + Send + 'static>(
    mut reader: R,
    cap: usize,
) -> std::io::Result<String> {
    use tokio::io::AsyncReadExt;
    let mut kept = Vec::with_capacity(cap.min(8192));
    let mut buf = [0u8; 8192];
    loop {
        let n = reader.read(&mut buf).await?;
        if n == 0 {
            break;
        }
        let room = cap.saturating_sub(kept.len());
        kept.extend_from_slice(&buf[..n.min(room)]);
    }
    Ok(String::from_utf8_lossy(&kept).into_owned())
}
fn atomic_write(target: &Path, bytes: &[u8]) -> anyhow::Result<()> {
    use std::io::Write;
    let temp = target.with_extension(format!("aflyx-tmp-{}", Uuid::new_v4()));
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temp)?;
    if let Err(e) = file.write_all(bytes).and_then(|_| file.sync_all()) {
        let _ = std::fs::remove_file(&temp);
        return Err(e.into());
    }
    drop(file);
    if let Err(e) = std::fs::rename(&temp, target) {
        let _ = std::fs::remove_file(&temp);
        return Err(e.into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn policy(root: &Path) -> RuntimePolicy {
        RuntimePolicy {
            workspace_root: root.to_path_buf(),
            allowed_executables: vec!["echo".into()],
            allowed_termux_commands: vec!["termux-toast".into()],
            max_runtime_seconds: 30,
            max_actions: 8,
        }
    }
    #[test]
    fn rejects_shell_and_unapproved_termux_commands() {
        let root = std::env::current_dir().unwrap();
        let mut p = policy(&root);
        p.allowed_executables.push("sh".into());
        let bad = WorkflowSpec {
            name: "bad".into(),
            trigger: Trigger::Manual,
            actions: vec![Action::Process {
                program: "sh".into(),
                args: vec!["-c".into(), "echo unsafe".into()],
                cwd: root.clone(),
                timeout_seconds: None,
            }],
            max_runtime_seconds: 10,
            enabled: false,
        };
        assert!(bad.validate(&p).is_err());
        let bad2 = WorkflowSpec {
            name: "bad".into(),
            trigger: Trigger::Manual,
            actions: vec![Action::TermuxApi {
                command: "termux-sms-list".into(),
                args: vec![],
            }],
            max_runtime_seconds: 10,
            enabled: false,
        };
        assert!(bad2.validate(&p).is_err());
    }
    #[tokio::test]
    async fn local_file_workflow_writes_atomically_inside_workspace() {
        let d = tempfile::tempdir().unwrap();
        let p = RuntimePolicy {
            workspace_root: d.path().to_path_buf(),
            allowed_executables: vec![],
            allowed_termux_commands: vec![],
            max_runtime_seconds: 30,
            max_actions: 8,
        };
        let w = WorkflowSpec {
            name: "write".into(),
            trigger: Trigger::Manual,
            actions: vec![Action::WriteFile {
                path: "out.txt".into(),
                content: "hello".into(),
                create_parents: false,
            }],
            max_runtime_seconds: 10,
            enabled: false,
        };
        let result = execute(&w, &p).await.unwrap();
        assert!(result.success);
        assert_eq!(
            std::fs::read_to_string(d.path().join("out.txt")).unwrap(),
            "hello"
        );
    }
    #[tokio::test]
    async fn create_parents_creates_only_inside_workspace() {
        let d = tempfile::tempdir().unwrap();
        let p = RuntimePolicy {
            workspace_root: d.path().to_path_buf(),
            allowed_executables: vec![],
            allowed_termux_commands: vec![],
            max_runtime_seconds: 30,
            max_actions: 8,
        };
        let w = WorkflowSpec {
            name: "mkdir-write".into(),
            trigger: Trigger::Manual,
            actions: vec![Action::WriteFile {
                path: "nested/deep/out.txt".into(),
                content: "ok".into(),
                create_parents: true,
            }],
            max_runtime_seconds: 10,
            enabled: false,
        };
        assert!(execute(&w, &p).await.unwrap().success);
        assert_eq!(
            std::fs::read_to_string(d.path().join("nested/deep/out.txt")).unwrap(),
            "ok"
        );
    }
    #[test]
    fn file_change_trigger_requires_bounded_workspace_file_and_ten_second_poll() {
        let d = tempfile::tempdir().unwrap();
        let file = d.path().join("watch.txt");
        std::fs::write(&file, "initial").unwrap();
        let p = RuntimePolicy {
            workspace_root: d.path().to_path_buf(),
            allowed_executables: vec![],
            allowed_termux_commands: vec![],
            max_runtime_seconds: 30,
            max_actions: 8,
        };
        let valid = WorkflowSpec {
            name: "watch".into(),
            trigger: Trigger::FileChanged {
                path: file.clone(),
                poll_seconds: 10,
            },
            actions: vec![Action::Delay { milliseconds: 1 }],
            max_runtime_seconds: 10,
            enabled: false,
        };
        assert!(valid.validate(&p).is_ok());
        let too_fast = WorkflowSpec {
            trigger: Trigger::FileChanged {
                path: file,
                poll_seconds: 2,
            },
            ..valid
        };
        assert!(too_fast.validate(&p).is_err());
    }

    #[test]
    fn rejects_path_outside_workspace() {
        let d = tempfile::tempdir().unwrap();
        let p = RuntimePolicy {
            workspace_root: d.path().to_path_buf(),
            allowed_executables: vec![],
            allowed_termux_commands: vec![],
            max_runtime_seconds: 30,
            max_actions: 8,
        };
        let outside = std::env::temp_dir().join("aflyx-outside-marker");
        let w = WorkflowSpec {
            name: "escape".into(),
            trigger: Trigger::Manual,
            actions: vec![Action::WriteFile {
                path: outside,
                content: "x".into(),
                create_parents: false,
            }],
            max_runtime_seconds: 10,
            enabled: false,
        };
        assert!(w.validate(&p).is_err());
    }
    #[test]
    fn file_fingerprint_tracks_content_and_missing_to_created_transition() {
        let d = tempfile::tempdir().unwrap();
        let target = d.path().join("watch.txt");
        assert_eq!(
            file_fingerprint(d.path(), Path::new("watch.txt")).unwrap(),
            "missing"
        );
        std::fs::write(&target, "first").unwrap();
        let first = file_fingerprint(d.path(), Path::new("watch.txt")).unwrap();
        std::fs::write(&target, "other").unwrap();
        let second = file_fingerprint(d.path(), Path::new("watch.txt")).unwrap();
        assert_ne!(first, second);
        std::fs::remove_file(&target).unwrap();
        assert_eq!(
            file_fingerprint(d.path(), Path::new("watch.txt")).unwrap(),
            "missing"
        );
    }

    #[test]
    fn rejects_interval_that_would_spin() {
        let root = std::env::current_dir().unwrap();
        let p = policy(&root);
        let w = WorkflowSpec {
            name: "fast".into(),
            trigger: Trigger::Interval { every_seconds: 1 },
            actions: vec![Action::Delay { milliseconds: 1 }],
            max_runtime_seconds: 10,
            enabled: false,
        };
        assert!(w.validate(&p).is_err());
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn terminating_the_group_kills_grandchildren() {
        use std::{os::unix::process::CommandExt, process::Stdio};
        let mut cmd = tokio::process::Command::new("sh");
        cmd.args(["-c", "sleep 5; true"])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .as_std_mut()
            .process_group(0);
        let mut child = cmd.spawn().unwrap();
        let stdout = child.stdout.take().unwrap();
        let drain = tokio::spawn(drain_capped(stdout, 1024));
        let started = std::time::Instant::now();
        terminate_process_tree(&mut child).await;
        // The grandchild `sleep` inherited stdout; if it survived the drain would
        // block for the full 5 seconds.
        let _ = tokio::time::timeout(std::time::Duration::from_secs(2), drain)
            .await
            .expect("grandchild kept the pipe open")
            .unwrap();
        assert!(started.elapsed() < std::time::Duration::from_secs(2));
    }
}
