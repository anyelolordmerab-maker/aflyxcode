use serde::Serialize;
use std::{
    fs,
    path::{Component, Path, PathBuf},
};
use uuid::Uuid;

const MAX_READ_BYTES: u64 = 2 * 1024 * 1024;
const MAX_WRITE_BYTES: usize = 2 * 1024 * 1024;
#[derive(Clone)]
pub struct Workspace {
    root: PathBuf,
}
#[derive(Debug, Serialize)]
pub struct FileEntry {
    pub path: String,
    pub is_dir: bool,
    pub size: u64,
}
impl Workspace {
    pub fn new(root: PathBuf) -> anyhow::Result<Self> {
        let root = fs::canonicalize(root)?;
        Ok(Self { root })
    }
    pub fn resolve_path(&self, relative: &str) -> anyhow::Result<PathBuf> {
        self.resolve(relative, false)
    }

    fn resolve(&self, relative: &str, allow_missing_leaf: bool) -> anyhow::Result<PathBuf> {
        let rel = Path::new(relative);
        if rel.as_os_str().is_empty() || rel.is_absolute() {
            anyhow::bail!("path must be a non-empty relative workspace path")
        }
        if rel.components().any(|c| {
            matches!(
                c,
                Component::ParentDir | Component::RootDir | Component::Prefix(_)
            )
        }) {
            anyhow::bail!("path traversal is not allowed")
        }
        let mut current = self.root.clone();
        let components: Vec<_> = rel.components().collect();
        for (i, c) in components.iter().enumerate() {
            current.push(c.as_os_str());
            match fs::symlink_metadata(&current) {
                Ok(m) => {
                    if m.file_type().is_symlink() {
                        anyhow::bail!("symlinks are not allowed in workspace tool paths")
                    }
                    if i + 1 < components.len() && !m.is_dir() {
                        anyhow::bail!("path component is not a directory")
                    }
                }
                Err(e)
                    if e.kind() == std::io::ErrorKind::NotFound
                        && allow_missing_leaf
                        && i + 1 == components.len() => {}
                Err(e) => return Err(e.into()),
            }
        }
        if !current.starts_with(&self.root) {
            anyhow::bail!("resolved path escaped workspace")
        };
        Ok(current)
    }
    pub fn list(&self, relative: &str) -> anyhow::Result<Vec<FileEntry>> {
        let dir = if relative.is_empty() {
            self.root.clone()
        } else {
            self.resolve(relative, false)?
        };
        if !dir.is_dir() {
            anyhow::bail!("not a directory")
        }
        let mut out = Vec::new();
        for item in fs::read_dir(dir)? {
            let item = item?;
            let meta = fs::symlink_metadata(item.path())?;
            if meta.file_type().is_symlink() {
                continue;
            }
            let name = item.file_name().to_string_lossy().to_string();
            if name == ".git" || name == "node_modules" || name == "target" || name == ".aflyx" {
                continue;
            }
            out.push(FileEntry {
                path: if relative.is_empty() {
                    name
                } else {
                    format!("{relative}/{name}")
                },
                is_dir: meta.is_dir(),
                size: meta.len(),
            });
        }
        out.sort_by(|a, b| b.is_dir.cmp(&a.is_dir).then(a.path.cmp(&b.path)));
        Ok(out)
    }
    pub fn read(&self, relative: &str) -> anyhow::Result<String> {
        let p = self.resolve(relative, false)?;
        let m = fs::metadata(&p)?;
        if !m.is_file() || m.len() > MAX_READ_BYTES {
            anyhow::bail!("file must be regular and at most 2 MiB")
        };
        Ok(fs::read_to_string(p)?)
    }
    pub fn write(
        &self,
        relative: &str,
        content: &str,
        approved: bool,
    ) -> anyhow::Result<Option<PathBuf>> {
        if !approved {
            anyhow::bail!("write requires explicit approval")
        };
        if content.len() > MAX_WRITE_BYTES {
            anyhow::bail!("content exceeds 2 MiB")
        }
        let target = self.resolve(relative, true)?;
        let parent = target
            .parent()
            .ok_or_else(|| anyhow::anyhow!("invalid target parent"))?;
        if !parent.is_dir() {
            anyhow::bail!("parent directory must already exist")
        };
        // Re-check all existing path components after directory creation.
        let checked = self.resolve(relative, true)?;
        let checkpoint = if checked.exists() {
            if !checked.is_file() {
                anyhow::bail!("target is not a regular file")
            };
            let meta = self.root.join(".aflyx");
            if let Ok(m) = fs::symlink_metadata(&meta) {
                if m.file_type().is_symlink() || !m.is_dir() {
                    anyhow::bail!("checkpoint directory is not a safe directory")
                }
            } else {
                fs::create_dir(&meta)?
            };
            let dir = meta.join("checkpoints");
            if let Ok(m) = fs::symlink_metadata(&dir) {
                if m.file_type().is_symlink() || !m.is_dir() {
                    anyhow::bail!("checkpoint directory is not a safe directory")
                }
            } else {
                fs::create_dir(&dir)?
            };
            let backup = dir.join(format!(
                "{}-{}",
                Uuid::new_v4(),
                checked
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("file")
                    .to_owned()
            ));
            fs::copy(&checked, &backup)?;
            Some(backup)
        } else {
            None
        };
        let tmp = parent.join(format!(".aflyx-tmp-{}", Uuid::new_v4()));
        fs::write(&tmp, content)?;
        fs::rename(&tmp, &checked)?;
        Ok(checkpoint)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_parent_traversal_and_requires_approval() {
        let root = std::env::temp_dir().join(format!("aflyx-workspace-{}", Uuid::new_v4()));
        fs::create_dir_all(&root).unwrap();
        let ws = Workspace::new(root.clone()).unwrap();
        assert!(ws.read("../outside").is_err());
        assert!(ws.write("new.txt", "x", false).is_err());
        assert!(ws.write("new.txt", "x", true).is_ok());
        assert_eq!(ws.read("new.txt").unwrap(), "x");
        let _ = fs::remove_dir_all(root);
    }
}
