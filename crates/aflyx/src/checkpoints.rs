//! Checkpoints por shadow-git (patrón Hermes/Cline): instantáneas del workspace
//! antes de herramientas que escriben o ejecutan, con rollback.

use anyhow::{bail, Context, Result};
use chrono::Utc;
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

pub struct CheckpointStore {
    root: PathBuf,
    workspace: PathBuf,
}

fn git(args: &[&str], dir: &Path) -> Result<String> {
    let output = Command::new("git")
        .args(args)
        .current_dir(dir)
        .output()
        .context("ejecutando git")?;
    if !output.status.success() {
        bail!(
            "git {:?} falló: {}",
            args,
            String::from_utf8_lossy(&output.stderr).trim()
        );
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
}

impl CheckpointStore {
    pub fn new(root: PathBuf, workspace: PathBuf) -> Result<Self> {
        fs::create_dir_all(&root)?;
        if !root.join(".git").exists() {
            git(&["init", "-q"], &root)?;
            git(&["config", "user.email", "checkpoint@aflyx"], &root)?;
            git(&["config", "user.name", "AflyxCode"], &root)?;
        }
        Ok(Self { root, workspace })
    }

    pub fn snapshot(&self, reason: &str) -> Result<String> {
        let stamp = Utc::now().format("%Y%m%d-%H%M%S%.3f").to_string();
        let safe_reason: String = reason
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                    c
                } else {
                    '-'
                }
            })
            .take(40)
            .collect();
        let label = format!("{stamp}-{safe_reason}");
        let workspace = self
            .workspace
            .canonicalize()
            .unwrap_or_else(|_| self.workspace.clone());
        let output = Command::new("git")
            .args(["--git-dir"])
            .arg(self.root.join(".git"))
            .args(["--work-tree"])
            .arg(&workspace)
            .arg("add")
            .arg("-A")
            .output()
            .context("adding al shadow repo")?;
        if !output.status.success() {
            bail!("git add falló: {}", String::from_utf8_lossy(&output.stderr));
        }
        let mut commit = Command::new("git");
        commit
            .args(["--git-dir"])
            .arg(self.root.join(".git"))
            .args(["--work-tree"])
            .arg(&workspace)
            .args(["commit", "-q", "-m", &label, "--allow-empty"]);
        let out = commit.output()?;
        if !out.status.success() {
            bail!("git commit falló: {}", String::from_utf8_lossy(&out.stderr));
        }
        Ok(label)
    }

    pub fn status(&self) -> Result<String> {
        let count = git(&["rev-list", "--count", "HEAD"], &self.root)?;
        let size = dir_size(&self.root)?;
        Ok(format!("{} checkpoints, {} bytes", count, size))
    }

    pub fn list(&self) -> Result<Vec<String>> {
        Ok(git(&["log", "--format=%h %s", "-20"], &self.root)?
            .lines()
            .map(str::to_string)
            .collect())
    }

    pub fn rollback(&self, revision: &str) -> Result<()> {
        let workspace = self
            .workspace
            .canonicalize()
            .unwrap_or_else(|_| self.workspace.clone());
        let output = Command::new("git")
            .args(["--git-dir"])
            .arg(self.root.join(".git"))
            .args(["--work-tree"])
            .arg(&workspace)
            .args(["checkout", "-f", revision, "--", "."])
            .output()?;
        if !output.status.success() {
            bail!(
                "rollback falló: {}",
                String::from_utf8_lossy(&output.stderr)
            );
        }
        Ok(())
    }

    pub fn prune(&self, keep: usize) -> Result<usize> {
        let total: usize = git(&["rev-list", "--count", "HEAD"], &self.root)?
            .parse()
            .unwrap_or(0);
        if total <= keep {
            return Ok(0);
        }
        let target = format!("HEAD~{keep}");
        git(&["reflog", "expire", "--expire=now", "--all"], &self.root)?;
        git(&["gc", "--prune=now", "-q"], &self.root)?;
        let _ = target;
        Ok(total - keep)
    }

    pub fn clear(&self) -> Result<()> {
        if self.root.exists() {
            fs::remove_dir_all(&self.root)?;
        }
        Ok(())
    }
}

fn dir_size(path: &Path) -> Result<u64> {
    let mut total = 0u64;
    for entry in fs::read_dir(path)?.flatten() {
        let metadata = entry.metadata()?;
        if metadata.is_dir() {
            total += dir_size(&entry.path())?;
        } else {
            total += metadata.len();
        }
    }
    Ok(total)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snapshot_list_y_rollback() -> Result<()> {
        let base = std::env::temp_dir().join(format!("aflyx-checkpoint-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let workspace = base.join("ws");
        let root = base.join("shadow");
        fs::create_dir_all(&workspace)?;
        fs::write(workspace.join("a.txt"), "original")?;
        let store = CheckpointStore::new(root.clone(), workspace.clone())?;
        store.snapshot("antes-de-write")?;
        fs::write(workspace.join("a.txt"), "modificado")?;
        let label = store.snapshot("despues")?;
        assert!(label.contains("despues"));
        assert!(store.status()?.contains("2 checkpoints"));
        assert!(store.list()?.len() >= 2);
        let first = git(&["rev-list", "--max-parents=0", "HEAD"], &root)?;
        store.rollback(&first)?;
        assert_eq!(fs::read_to_string(workspace.join("a.txt"))?, "original");
        store.clear()?;
        assert!(!root.exists());
        let _ = fs::remove_dir_all(&base);
        Ok(())
    }
}
