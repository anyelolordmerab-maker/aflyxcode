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
        let run = self.store.begin_run(&job.id)?;
        let mut cmd = Command::new(&job.spec.executable);
        cmd.args(&job.spec.args)
            .current_dir(&job.spec.working_dir)
            .kill_on_drop(true)
            .env_clear()
            .env("CI", "1");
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
                let out = child
                    .stdout
                    .take()
                    .ok_or_else(|| anyhow::anyhow!("automation stdout pipe unavailable"))?;
                let err = child
                    .stderr
                    .take()
                    .ok_or_else(|| anyhow::anyhow!("automation stderr pipe unavailable"))?;
                let out_task = tokio::spawn(crate::local_automation::drain_capped(out, 100_000));
                let err_task = tokio::spawn(crate::local_automation::drain_capped(err, 100_000));
                let status = match timeout(
                    Duration::from_secs(self.cfg.max_runtime_seconds),
                    child.wait(),
                )
                .await
                {
                    Ok(Ok(status)) => Some(status),
                    Ok(Err(e)) => {
                        let _ = out_task.await;
                        let _ = err_task.await;
                        return Err(e.into());
                    }
                    Err(_) => {
                        let _ = child.kill().await;
                        let _ = child.wait().await;
                        None
                    }
                };
                let stdout = out_task.await??;
                let stderr = err_task.await??;
                match status {
                    Some(st) => (st.code(), stdout, stderr, !st.success()),
                    None => (
                        None,
                        stdout,
                        "automation timed out and process was killed".into(),
                        true,
                    ),
                }
            }
            Err(e) => (None, String::new(), e.to_string(), true),
        };
        let next = chrono::Utc::now().timestamp() + job.spec.interval_seconds as i64;
        self.store.finish_run(
            &run,
            &job.id,
            exit,
            &out,
            &err,
            next,
            failed && job.spec.disable_on_failure,
        )?;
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
