use crate::{
    config::AutomationConfig,
    store::{Store, StoredJob},
};
use serde::{Deserialize, Serialize};
use std::{
    path::{Path, PathBuf},
    process::Stdio,
    time::Duration,
};
use tokio::{process::Command, time::timeout};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AutomationSpec {
    pub name: String,
    pub executable: String,
    #[serde(default)]
    pub args: Vec<String>,
    pub working_dir: PathBuf,
    pub interval_seconds: u64,
    pub first_run_at: i64,
    #[serde(default)]
    pub disable_on_failure: bool,
}
#[derive(Clone)]
pub struct AutomationEngine {
    store: Store,
    cfg: AutomationConfig,
    workspace_root: PathBuf,
}
impl AutomationEngine {
    pub fn new(store: Store, cfg: AutomationConfig, workspace_root: PathBuf) -> Self {
        Self {
            store,
            cfg,
            workspace_root,
        }
    }
    pub fn validate(&self, s: &AutomationSpec) -> anyhow::Result<()> {
        if !self
            .cfg
            .allowed_executables
            .iter()
            .any(|x| x == &s.executable)
            || crate::local_automation::is_shell_interpreter(&s.executable)
        {
            anyhow::bail!(
                "executable is not allowlisted or is a shell interpreter: {}",
                s.executable
            )
        }
        if s.args.len() > 128 || s.args.iter().any(|a| a.len() > 16 * 1024) {
            anyhow::bail!("automation arguments exceed policy limits")
        }
        if !(5..=31_536_000).contains(&s.interval_seconds) {
            anyhow::bail!("interval_seconds must be between 5 seconds and one year")
        }
        let root = std::fs::canonicalize(&self.workspace_root)?;
        let cwd = std::fs::canonicalize(&s.working_dir)?;
        if !cwd.starts_with(&root) {
            anyhow::bail!("working_dir must be inside workspace root")
        }
        if !Path::new(&s.executable).components().count().eq(&1) {
            anyhow::bail!("executable must be a bare allowlisted name, not a path")
        }
        Ok(())
    }
    /// Ejecuta una automatización por id (endpoint experimental v2.4.6+).
    pub async fn run_by_id(&self, id: &str) -> anyhow::Result<()> {
        let job = self
            .store
            .get_job(id)?
            .ok_or_else(|| anyhow::anyhow!("automatización '{id}' no existe"))?;
        self.run_one(job).await
    }
    pub async fn run_due(&self) {
        let now = chrono::Utc::now().timestamp();
        let jobs = match self.store.due_jobs(now) {
            Ok(v) => v,
            Err(e) => {
                tracing::error!(error=%e,"cannot load due automations");
                return;
            }
        };
        for job in jobs {
            if let Err(e) = self.run_one(job).await {
                tracing::error!(error=%e,"automation failed before completion")
            }
        }
    }
    async fn run_one(&self, job: StoredJob) -> anyhow::Result<()> {
        self.validate(&job.spec)?;
        // Resolve the directory once so the child and the policy check agree on the real path.
        let working_dir = std::fs::canonicalize(&job.spec.working_dir)?;
        let run = self.store.begin_run(&job.id)?;
        // Releases the runtime lock on every exit path, including errors below.
        let mut lock_guard = crate::store::RuntimeLockGuard::new(self.store.clone(), run.clone());
        let mut cmd = Command::new(&job.spec.executable);
        cmd.args(&job.spec.args)
            .current_dir(&working_dir)
            .kill_on_drop(true)
            .env_clear()
            .env("CI", "1");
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
        cmd.stdout(Stdio::piped()).stderr(Stdio::piped());
        let (exit, out, err, failed) = match cmd.spawn() {
            Ok(mut child) => {
                let stdout = child.stdout.take();
                let stderr = child.stderr.take();
                match (stdout, stderr) {
                    (Some(out), Some(err)) => {
                        let out_task =
                            tokio::spawn(crate::local_automation::drain_capped(out, 100_000));
                        let err_task =
                            tokio::spawn(crate::local_automation::drain_capped(err, 100_000));
                        match timeout(
                            Duration::from_secs(self.cfg.max_runtime_seconds),
                            child.wait(),
                        )
                        .await
                        {
                            Ok(Ok(status)) => {
                                let (stdout, out_failed) = drain_after_exit(out_task).await;
                                let (stderr, err_failed) = drain_after_exit(err_task).await;
                                (
                                    status.code(),
                                    stdout,
                                    stderr,
                                    !status.success() || out_failed || err_failed,
                                )
                            }
                            Ok(Err(e)) => {
                                // Waiting failed: the child may still be running, so kill the
                                // whole group and report the failure instead of returning early.
                                crate::local_automation::terminate_process_tree(&mut child).await;
                                let _ = drain_after_exit(out_task).await;
                                let _ = drain_after_exit(err_task).await;
                                (
                                    None,
                                    String::new(),
                                    format!("failed to wait for automation process: {e}"),
                                    true,
                                )
                            }
                            Err(_) => {
                                crate::local_automation::terminate_process_tree(&mut child).await;
                                let (stdout, _) = drain_after_exit(out_task).await;
                                let (stderr, _) = drain_after_exit(err_task).await;
                                let stderr = if stderr.is_empty() {
                                    "automation timed out and process was killed".to_string()
                                } else {
                                    format!("automation timed out and process was killed\n{stderr}")
                                };
                                (None, stdout, stderr, true)
                            }
                        }
                    }
                    _ => {
                        // Missing pipes: terminate the child and still persist the run below.
                        crate::local_automation::terminate_process_tree(&mut child).await;
                        (
                            None,
                            String::new(),
                            "automation stdio pipes unavailable".into(),
                            true,
                        )
                    }
                }
            }
            Err(e) => (None, String::new(), e.to_string(), true),
        };
        let next = chrono::Utc::now().timestamp() + job.spec.interval_seconds as i64;
        let finished = self.store.finish_run(
            &run,
            &job.id,
            exit,
            &out,
            &err,
            next,
            failed && job.spec.disable_on_failure,
        );
        lock_guard.completed(finished.is_ok());
        finished?;
        Ok(())
    }
    pub fn create(&self, spec: AutomationSpec) -> anyhow::Result<String> {
        self.validate(&spec)?;
        self.store.create_automation(&spec)
    }
    pub fn approve(&self, id: &str) -> anyhow::Result<bool> {
        self.store.approve_automation(id)
    }
}

/// Awaits a drain task with a short bound so a grandchild holding the pipe open
/// cannot hang the automation engine forever. Returns the text and whether it
/// should be treated as a failure.
async fn drain_after_exit(
    mut task: tokio::task::JoinHandle<std::io::Result<String>>,
) -> (String, bool) {
    match timeout(Duration::from_secs(5), &mut task).await {
        Ok(Ok(Ok(text))) => (text, false),
        Ok(Ok(Err(e))) => (format!("automation output error: {e}"), true),
        Ok(Err(e)) => (format!("automation output task failed: {e}"), true),
        Err(_) => {
            task.abort();
            (
                "automation output was truncated after process exit".into(),
                true,
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::AutomationConfig;

    #[tokio::test]
    async fn timeout_kills_the_job_and_persists_the_run() {
        let dir = tempfile::tempdir().unwrap();
        let workspace = dir.path().canonicalize().unwrap();
        let store = Store::open(&workspace.join("aflyx.sqlite3")).unwrap();
        let cfg = AutomationConfig {
            tick_seconds: 5,
            allowed_executables: vec!["sleep".into()],
            allowed_termux_commands: vec![],
            max_runtime_seconds: 1,
        };
        let engine = AutomationEngine::new(store.clone(), cfg, workspace.clone());
        let spec = AutomationSpec {
            name: "timeout".into(),
            executable: "sleep".into(),
            args: vec!["5".into()],
            working_dir: workspace,
            interval_seconds: 60,
            first_run_at: 0,
            disable_on_failure: false,
        };
        let id = store.create_automation(&spec).unwrap();
        assert!(store.approve_automation(&id).unwrap());
        let started = std::time::Instant::now();
        engine.run_due().await;
        assert!(
            started.elapsed() < std::time::Duration::from_secs(4),
            "took {:?}",
            started.elapsed()
        );
        // finish_run (or the guard) released the runtime lock, so another run can start.
        let run = store.begin_run(&id).unwrap();
        store.release_runtime_lock(&run).unwrap();
    }
}
