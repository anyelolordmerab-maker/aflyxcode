//! Component-by-component workspace path confinement.
//!
//! Every path is resolved relative to a canonical workspace root. Existing symlinks
//! are canonicalized and must stay inside the root; broken symlinks, `..` components,
//! absolute paths and ancestors escaping the root are rejected (fail-closed).

use std::path::{Component, Path, PathBuf};

use crate::error::SandboxError;

/// Canonicalize and validate a workspace directory.
pub fn canonical_workspace(root: &Path) -> Result<PathBuf, SandboxError> {
    let canonical = std::fs::canonicalize(root).map_err(|e| {
        SandboxError::Workspace(format!("cannot access workspace {}: {e}", root.display()))
    })?;
    if !canonical.is_dir() {
        return Err(SandboxError::Workspace(format!(
            "workspace is not a directory: {}",
            root.display()
        )));
    }
    Ok(canonical)
}

/// Resolve a relative path inside an already canonical workspace root.
pub fn resolve_from_canonical(root: &Path, candidate: &Path) -> Result<PathBuf, SandboxError> {
    let display = candidate.display();
    if candidate.as_os_str().is_empty() {
        return Ok(root.to_path_buf());
    }
    let mut parts: Vec<std::ffi::OsString> = Vec::new();
    for component in candidate.components() {
        match component {
            Component::Normal(part) => parts.push(part.to_os_string()),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(SandboxError::PathEscape(display.to_string()));
            }
        }
    }

    let mut current = root.to_path_buf();
    let mut missing = false;
    for part in &parts {
        if missing {
            current.push(part);
            continue;
        }
        let next = current.join(part);
        match std::fs::symlink_metadata(&next) {
            Ok(metadata) => {
                if metadata.file_type().is_symlink() {
                    let target = std::fs::canonicalize(&next)
                        .map_err(|_| SandboxError::BrokenSymlink(display.to_string()))?;
                    if !target.starts_with(root) {
                        return Err(SandboxError::PathEscape(display.to_string()));
                    }
                    current = target;
                } else {
                    current = next;
                }
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                missing = true;
                current = next;
            }
            Err(error) => return Err(SandboxError::Io(error)),
        }
    }
    if !current.starts_with(root) {
        return Err(SandboxError::PathEscape(display.to_string()));
    }
    Ok(current)
}

/// Resolve a relative path inside `root`, canonicalizing the root first.
pub fn resolve_workspace_path(root: &Path, candidate: &Path) -> Result<PathBuf, SandboxError> {
    let root = canonical_workspace(root)?;
    resolve_from_canonical(&root, candidate)
}

/// Convert an absolute path inside `root` (or a relative path) into a canonical path.
/// Absolute paths outside the root are rejected.
pub fn resolve_inside_root(
    root: &Path,
    path: &Path,
    allow_root_absolute: bool,
) -> Result<PathBuf, SandboxError> {
    let root = canonical_workspace(root)?;
    if path.is_absolute() {
        let canonical = std::fs::canonicalize(path).map_err(|e| {
            SandboxError::Workspace(format!("cannot access {}: {e}", path.display()))
        })?;
        if !canonical.starts_with(&root) || (!allow_root_absolute && canonical == root) {
            return Err(SandboxError::PathEscape(path.display().to_string()));
        }
        return Ok(canonical);
    }
    resolve_from_canonical(&root, path)
}

/// True if `relative` is one of the sandbox policy files protected from workflow writes.
pub fn is_protected_policy_path(relative: &Path) -> bool {
    let normalized: Vec<String> = relative
        .components()
        .filter_map(|component| match component {
            Component::Normal(part) => Some(part.to_string_lossy().into_owned()),
            _ => None,
        })
        .collect();
    matches!(
        normalized
            .iter()
            .map(String::as_str)
            .collect::<Vec<_>>()
            .as_slice(),
        [".aflyx", "policy.json"] | [".aflyx", "policy.jsonc"]
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_parent_and_absolute_paths() {
        let dir = tempfile::tempdir().unwrap();
        let root = canonical_workspace(dir.path()).unwrap();
        assert!(resolve_from_canonical(&root, Path::new("../escape")).is_err());
        assert!(resolve_from_canonical(&root, Path::new("/etc/passwd")).is_err());
        assert_eq!(
            resolve_from_canonical(&root, Path::new("a/./b")).unwrap(),
            root.join("a").join("b")
        );
    }

    #[test]
    #[cfg(unix)]
    fn rejects_symlink_escape_and_broken_symlink() {
        let dir = tempfile::tempdir().unwrap();
        let root = canonical_workspace(dir.path()).unwrap();
        let outside = tempfile::tempdir().unwrap();
        std::os::unix::fs::symlink(outside.path(), root.join("link")).unwrap();
        assert!(resolve_from_canonical(&root, Path::new("link/file")).is_err());
        std::os::unix::fs::symlink(root.join("missing"), root.join("broken")).unwrap();
        assert!(resolve_from_canonical(&root, Path::new("broken")).is_err());
    }
}
