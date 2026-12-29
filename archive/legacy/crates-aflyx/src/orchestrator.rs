use crate::store::{Store, TaskRecord};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TaskSpec {
    pub title: String,
    pub description: String,
    #[serde(default)]
    pub depends_on: Vec<String>,
    #[serde(default)]
    pub priority: i32,
    #[serde(default = "default_attempts")]
    pub max_attempts: u32,
    #[serde(default)]
    pub budget_usd: f64,
    #[serde(default)]
    pub project_id: String,
}
fn default_attempts() -> u32 {
    3
}
#[derive(Clone)]
pub struct Orchestrator {
    store: Store,
}
impl Orchestrator {
    pub fn new(store: Store) -> Self {
        Self { store }
    }
    pub fn create(&self, spec: TaskSpec) -> anyhow::Result<String> {
        if spec.title.trim().is_empty() {
            anyhow::bail!("task title cannot be empty")
        }
        if spec.title.len() > 300 || spec.description.len() > 20_000 {
            anyhow::bail!("task fields exceed size limits")
        }
        if spec.max_attempts == 0 || spec.max_attempts > 20 {
            anyhow::bail!("max_attempts must be between 1 and 20")
        }
        if spec.budget_usd < 0.0 {
            anyhow::bail!("budget_usd cannot be negative")
        }
        if spec.depends_on.len() > 100 {
            anyhow::bail!("a task may have at most 100 dependencies")
        }
        let mut unique = std::collections::HashSet::new();
        for dep in &spec.depends_on {
            if !unique.insert(dep) {
                anyhow::bail!("duplicate dependency: {dep}")
            }
        }
        self.store.create_task(&spec)
    }
    pub fn claim(&self, worker: &str) -> anyhow::Result<Option<TaskRecord>> {
        self.store.requeue_expired_tasks()?;
        if worker.trim().is_empty() || worker.len() > 128 {
            anyhow::bail!("worker id must contain 1..=128 characters")
        }
        self.store.claim_task(worker)
    }
    pub fn heartbeat(&self, id: &str, worker: &str) -> anyhow::Result<bool> {
        self.store.heartbeat_task(id, worker)
    }
    pub fn finish(
        &self,
        id: &str,
        worker: &str,
        success: bool,
        output: &str,
        error: &str,
    ) -> anyhow::Result<()> {
        if output.len() > 100_000 || error.len() > 20_000 {
            anyhow::bail!("task result exceeds storage limits")
        }
        self.store.finish_task(id, worker, success, output, error)
    }
    pub fn list(&self, limit: u32) -> anyhow::Result<Vec<TaskRecord>> {
        self.store.list_tasks(limit.clamp(1, 500))
    }
}
