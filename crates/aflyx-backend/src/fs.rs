//! `fs.*` (`core/src/filesystem.ts`, `core/src/filesystem/search.ts`).

use std::cmp::Ordering;
use std::io::Read;
use std::path::{MAIN_SEPARATOR, Path, PathBuf};

use aflyx_git::paths;
use aflyx_server::{ApiError, FsFile, FsSource};
use serde_json::{Value, json};

use crate::locations::Loc;

/// `FileSystem.read`: resolve a location-relative path, confined to the location.
pub fn read(loc: &Loc, key: &str, input: &str) -> Result<FsFile, ApiError> {
    let missing = || ApiError::file_not_found(input);
    if input.contains('\0') {
        return Err(missing());
    }
    let base = Path::new(key);
    let absolute = paths::resolve(base, input);
    if !paths::contains(base, &absolute) {
        return Err(missing());
    }
    let real = aflyx_util::fs::canonicalize(&absolute).map_err(|_| missing())?;
    let root = aflyx_util::fs::canonicalize(base).unwrap_or_else(|_| loc.directory().to_path_buf());
    if !paths::contains(&root, &real) {
        return Err(missing());
    }
    let meta = std::fs::metadata(&real).map_err(|_| missing())?;
    if !meta.is_file() {
        return Err(missing());
    }
    let mtime_ms = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as i64);
    Ok(FsFile {
        size: meta.len(),
        mtime_ms,
        mime: mime_type(&real),
        source: FsSource::Path(real),
    })
}

/// Reads a location-relative UTF-8 file through an already-open handle and verifies that the
/// handle still identifies the confined path after open. This closes the symlink-swap window
/// between canonicalization and the actual read for MCP file access.
pub fn read_confined_text(
    root: &Path,
    input: &str,
    max_bytes: u64,
) -> Result<String, ApiError> {
    let missing = || ApiError::file_not_found(input);
    if input.contains('\0') {
        return Err(missing());
    }
    let root = aflyx_sandbox::confinement::canonical_workspace(root)
        .map_err(|_| missing())?;
    let requested = Path::new(input);
    let relative = if requested.is_absolute() {
        requested.strip_prefix(&root).map_err(|_| missing())?
    } else {
        requested
    };
    let resolved = aflyx_sandbox::confinement::resolve_from_canonical(&root, relative)
        .map_err(|_| missing())?;
    let file = std::fs::File::open(&resolved).map_err(|_| missing())?;
    let opened = file.metadata().map_err(|_| missing())?;
    if !opened.is_file() || opened.len() > max_bytes {
        return Err(missing());
    }
    let after_open = aflyx_util::fs::canonicalize(&resolved).map_err(|_| missing())?;
    if !paths::contains(&root, &after_open) {
        return Err(missing());
    }
    let path_metadata = std::fs::metadata(&after_open).map_err(|_| missing())?;
    if !same_file_identity(&opened, &path_metadata) {
        return Err(missing());
    }
    let mut bytes = Vec::new();
    file.take(max_bytes.saturating_add(1))
        .read_to_end(&mut bytes)
        .map_err(|_| missing())?;
    if bytes.len() as u64 > max_bytes {
        return Err(missing());
    }
    String::from_utf8(bytes).map_err(|_| missing())
}

#[cfg(unix)]
fn same_file_identity(opened: &std::fs::Metadata, path: &std::fs::Metadata) -> bool {
    use std::os::unix::fs::MetadataExt;
    opened.dev() == path.dev() && opened.ino() == path.ino()
}

#[cfg(windows)]
fn same_file_identity(opened: &std::fs::Metadata, path: &std::fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    match (
        opened.volume_serial_number(),
        opened.file_index(),
        path.volume_serial_number(),
        path.file_index(),
    ) {
        (Some(opened_volume), Some(opened_index), Some(path_volume), Some(path_index)) => {
            opened_volume == path_volume && opened_index == path_index
        }
        _ => false,
    }
}

#[cfg(not(any(unix, windows)))]
fn same_file_identity(_opened: &std::fs::Metadata, _path: &std::fs::Metadata) -> bool {
    false
}

/// `FSUtil.mimeType` (`mime-types.lookup` or `application/octet-stream`).
pub fn mime_type(p: &Path) -> String {
    // `FSUtil.mimeType`: npm mime-types lookup (util/src/fs-util.ts).
    aflyx_tools::mime::lookup(p)
}

fn entry(path: String, kind: &str) -> Value {
    json!({"path": path, "type": kind})
}

/// Resolve a requested directory without allowing lexical traversal or canonical symlink escape.
fn confined_directory(root: &Path, shown: &str) -> Result<PathBuf, ApiError> {
    let missing = || ApiError::directory_not_found(shown);
    let requested = paths::resolve(root, shown);
    if !paths::contains(root, &requested) {
        return Err(missing());
    }
    let canonical_root = aflyx_util::fs::canonicalize(root).map_err(|_| missing())?;
    let directory = aflyx_util::fs::canonicalize(&requested).map_err(|_| missing())?;
    if !paths::contains(&canonical_root, &directory) {
        return Err(missing());
    }
    Ok(directory)
}

/// Opens the directory first and enumerates through a stable descriptor path on Unix. Windows
/// verifies file identity before and after enumeration; unsupported targets fail closed.
fn read_directory_confined(
    root: &Path,
    directory: &Path,
    shown: &str,
) -> Result<std::fs::ReadDir, ApiError> {
    let missing = || ApiError::directory_not_found(shown);
    #[cfg(unix)]
    {
        use std::os::fd::AsRawFd;

        let handle = std::fs::File::open(directory).map_err(|_| missing())?;
        if !handle.metadata().map_err(|_| missing())?.is_dir() {
            return Err(missing());
        }
        #[cfg(any(target_os = "linux", target_os = "android"))]
        let descriptor_root = "/proc/self/fd";
        #[cfg(not(any(target_os = "linux", target_os = "android")))]
        let descriptor_root = "/dev/fd";
        let descriptor_path =
            PathBuf::from(format!("{descriptor_root}/{}", handle.as_raw_fd()));
        let opened_path = aflyx_util::fs::canonicalize(&descriptor_path).map_err(|_| missing())?;
        if !paths::contains(root, &opened_path) {
            return Err(missing());
        }
        let entries = std::fs::read_dir(&descriptor_path)
            .map_err(|error| ApiError::defect(error.to_string()))?;
        drop(handle);
        Ok(entries)
    }
    #[cfg(windows)]
    {
        let handle = std::fs::File::open(directory).map_err(|_| missing())?;
        let opened = handle.metadata().map_err(|_| missing())?;
        if !opened.is_dir() {
            return Err(missing());
        }
        let canonical = aflyx_util::fs::canonicalize(directory).map_err(|_| missing())?;
        if !paths::contains(root, &canonical) {
            return Err(missing());
        }
        let metadata = std::fs::metadata(&canonical).map_err(|_| missing())?;
        if !same_file_identity(&opened, &metadata) {
            return Err(missing());
        }
        let entries =
            std::fs::read_dir(&canonical).map_err(|error| ApiError::defect(error.to_string()))?;
        let after = aflyx_util::fs::canonicalize(directory).map_err(|_| missing())?;
        let after_metadata = std::fs::metadata(after).map_err(|_| missing())?;
        if !same_file_identity(&opened, &after_metadata) {
            return Err(missing());
        }
        Ok(entries)
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = (root, directory);
        Err(ApiError::defect(
            "descriptor-confined directory listing is unavailable on this target",
        ))
    }
}

/// `FileSystem.list`: direct children (files and directories), directories first.
pub fn list(loc: &Loc, key: &str, input: Option<&str>) -> Result<Vec<Value>, ApiError> {
    let base = Path::new(key);
    let shown = input.unwrap_or(".");
    let missing = || ApiError::directory_not_found(shown);
    let root = aflyx_util::fs::canonicalize(base)
        .unwrap_or_else(|_| loc.directory().to_path_buf());
    let directory = confined_directory(&root, shown)?;
    let meta = std::fs::metadata(&directory).map_err(|_| missing())?;
    if !meta.is_dir() {
        return Err(missing());
    }
    let read = read_directory_confined(&root, &directory, shown)?;
    let mut items: Vec<(String, bool)> = Vec::new();
    for item in read.flatten() {
        let Ok(ft) = item.file_type() else { continue };
        // Dirent types: symlinks are neither files nor directories.
        if !(ft.is_file() || ft.is_dir()) {
            continue;
        }
        let absolute = directory.join(item.file_name());
        let mut relative = paths::relative(&root, &absolute);
        if relative.is_empty() {
            relative = ".".into();
        }
        if ft.is_dir() {
            relative.push(MAIN_SEPARATOR);
        }
        items.push((relative, ft.is_dir()));
    }
    items.sort_by(|a, b| match (a.1, b.1) {
        (true, false) => Ordering::Less,
        (false, true) => Ordering::Greater,
        _ => aflyx_git::vcs::locale_compare(&a.0, &b.0),
    });
    Ok(items
        .into_iter()
        .map(|(p, d)| entry(p, if d { "directory" } else { "file" }))
        .collect())
}

/// `FileSystem.write`: absolute or location-relative, creating parents; not confined.
pub fn write(key: &str, path: &str, data: &[u8]) -> Result<Value, ApiError> {
    let target = paths::resolve(Path::new(key), path);
    if let Some(parent) = target.parent() {
        std::fs::create_dir_all(parent).map_err(|e| ApiError::defect(e.to_string()))?;
    }
    std::fs::write(&target, data).map_err(|e| ApiError::defect(e.to_string()))?;
    Ok(json!({"path": target.display().to_string()}))
}

/// `rg --files --hidden --glob=!**/.git/**` equivalent: respects ignore files and keeps hidden entries (2.3.1,
/// #62577), but nothing inside a `.git` directory.
fn scan(root: &Path, limit: usize) -> Vec<String> {
    let mut out = Vec::new();
    let walker = ignore::WalkBuilder::new(root)
        .hidden(false)
        .follow_links(false)
        .build();
    for item in walker.flatten() {
        if !item.file_type().is_some_and(|t| t.is_file()) {
            continue;
        }
        let Ok(rel) = item.path().strip_prefix(root) else {
            continue;
        };
        let rel = rel.to_string_lossy().replace('\\', "/");
        let parts: Vec<&str> = rel.split('/').collect();
        if parts[..parts.len() - 1].contains(&".git") {
            continue;
        }
        out.push(rel);
        if out.len() >= limit {
            break;
        }
    }
    out
}

/// `FileSystem.find`: fuzzy-ranked files and directories under the location.
pub fn find(
    root: PathBuf,
    query: &str,
    kind: Option<&str>,
    limit: Option<i64>,
    vcs: bool,
) -> Vec<Value> {
    let files = scan(&root, if vcs { usize::MAX } else { 100_000 });
    let mut dirs: indexmap::IndexSet<String> = indexmap::IndexSet::new();
    for f in &files {
        let parts: Vec<&str> = f.split('/').collect();
        for i in 0..parts.len().saturating_sub(1) {
            dirs.insert(format!("{}{}", parts[..=i].join("/"), MAIN_SEPARATOR));
        }
    }
    let items: Vec<&str> = match kind {
        Some("file") => files.iter().map(String::as_str).collect(),
        Some("directory") => dirs.iter().map(String::as_str).collect(),
        _ => files
            .iter()
            .map(String::as_str)
            .chain(dirs.iter().map(String::as_str))
            .collect(),
    };
    let limit = limit.unwrap_or(50).max(0) as usize;
    let mut scored: Vec<(f64, &str)> = items
        .into_iter()
        .filter_map(|t| crate::fuzzy::score(query, t).map(|s| (s, t)))
        .collect();
    scored.sort_by(|a, b| {
        b.0.partial_cmp(&a.0)
            .unwrap_or(Ordering::Equal)
            .then(a.1.len().cmp(&b.1.len()))
    });
    scored
        .into_iter()
        .take(limit)
        .map(|(_, t)| {
            entry(
                t.to_string(),
                if t.ends_with(MAIN_SEPARATOR) {
                    "directory"
                } else {
                    "file"
                },
            )
        })
        .collect()
}

#[cfg(test)]
mod confinement_tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn confined_text_read_uses_open_file_identity_and_limit() {
        let root = tempdir().unwrap();
        std::fs::write(root.path().join("safe.txt"), "safe content").unwrap();
        assert_eq!(
            read_confined_text(root.path(), "safe.txt", 1024).unwrap(),
            "safe content"
        );
        assert!(read_confined_text(root.path(), "safe.txt", 3).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn confined_text_read_rejects_symlink_escape() {
        use std::os::unix::fs::symlink;

        let root = tempdir().unwrap();
        let outside = tempdir().unwrap();
        std::fs::write(outside.path().join("secret.txt"), "not for MCP").unwrap();
        symlink(outside.path().join("secret.txt"), root.path().join("escape.txt")).unwrap();
        assert!(read_confined_text(root.path(), "escape.txt", 1024).is_err());
    }

    #[cfg(any(target_os = "linux", target_os = "android"))]
    #[test]
    fn directory_listing_uses_confined_open_descriptor() {
        let root = tempdir().unwrap();
        std::fs::write(root.path().join("inside.txt"), "inside").unwrap();
        let canonical = aflyx_sandbox::confinement::canonical_workspace(root.path()).unwrap();
        let entries = read_directory_confined(&canonical, &canonical, ".").unwrap();
        let names = entries
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect::<Vec<_>>();
        assert_eq!(names, vec!["inside.txt"]);
    }

    #[test]
    fn directory_listing_rejects_parent_traversal() {
        let root = tempdir().unwrap();
        let outside = tempdir().unwrap();
        let relative = format!("../{}", outside.path().file_name().unwrap().to_string_lossy());
        assert!(confined_directory(root.path(), &relative).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn directory_listing_rejects_symlink_escape() {
        use std::os::unix::fs::symlink;

        let root = tempdir().unwrap();
        let outside = tempdir().unwrap();
        symlink(outside.path(), root.path().join("escape")).unwrap();
        assert!(confined_directory(root.path(), "escape").is_err());
    }
}
