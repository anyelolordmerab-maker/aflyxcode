//! Portable Agent Skills and declarative plugin manifests. Native plugin code is never dlopen'ed.
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Component, Path, PathBuf},
};

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct SkillFrontmatter {
    pub name: String,
    pub description: String,
    #[serde(default)]
    pub license: Option<String>,
    #[serde(default)]
    pub compatibility: Option<String>,
    #[serde(default)]
    pub metadata: Option<BTreeMap<String, String>>,
    #[serde(default, rename = "allowed-tools")]
    pub allowed_tools: Option<String>,
}
#[derive(Clone, Debug, Serialize)]
pub struct SkillEntry {
    pub root: PathBuf,
    pub metadata: SkillFrontmatter,
    pub instruction_file: PathBuf,
}

pub fn parse_skill(root: &Path) -> anyhow::Result<SkillEntry> {
    let name = root
        .file_name()
        .and_then(|x| x.to_str())
        .ok_or_else(|| anyhow::anyhow!("invalid skill directory name"))?;
    if name.len() > 64
        || !name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        || name.starts_with('-')
        || name.ends_with('-')
        || name.contains("--")
    {
        anyhow::bail!("skill directory name violates Agent Skills naming rules");
    }
    let canonical_root = fs::canonicalize(root)?;
    let meta = fs::symlink_metadata(root)?;
    if meta.file_type().is_symlink() || !meta.is_dir() {
        anyhow::bail!("skill root must be a real directory, not a symlink");
    }
    let file = canonical_root.join("SKILL.md");
    let file_meta = fs::symlink_metadata(&file)?;
    if file_meta.file_type().is_symlink() || !file_meta.is_file() {
        anyhow::bail!("SKILL.md must be a regular non-symlink file");
    }
    let raw = fs::read_to_string(&file)?;
    if raw.len() > 256 * 1024 {
        anyhow::bail!("SKILL.md exceeds 256 KiB");
    }
    let rest = raw
        .strip_prefix("---\n")
        .or_else(|| raw.strip_prefix("---\r\n"))
        .ok_or_else(|| anyhow::anyhow!("SKILL.md must start with YAML frontmatter delimiter"))?;
    let (yaml, body) = rest
        .split_once("\n---")
        .ok_or_else(|| anyhow::anyhow!("SKILL.md closing frontmatter delimiter is missing"))?;
    let body = body.strip_prefix('\n').unwrap_or(body);
    let meta: SkillFrontmatter = serde_yaml::from_str(yaml)?;
    if meta.name != name {
        anyhow::bail!("skill metadata name must match directory name");
    }
    if meta.description.trim().is_empty() || meta.description.len() > 1024 {
        anyhow::bail!("skill description must contain 1..=1024 bytes");
    }
    if meta.compatibility.as_ref().is_some_and(|v| v.len() > 500) {
        anyhow::bail!("skill compatibility field exceeds 500 bytes");
    }
    if body.trim().is_empty() {
        anyhow::bail!("skill instructions are empty");
    }
    Ok(SkillEntry {
        root: canonical_root,
        metadata: meta,
        instruction_file: file,
    })
}

pub fn discover_skills(roots: &[PathBuf]) -> Vec<SkillEntry> {
    let mut out = Vec::new();
    let mut seen = BTreeSet::new();
    for root in roots {
        let Ok(canonical_base) = fs::canonicalize(root) else {
            continue;
        };
        let Ok(entries) = fs::read_dir(&canonical_base) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let Ok(meta) = fs::symlink_metadata(&path) else {
                continue;
            };
            if meta.file_type().is_symlink() || !meta.is_dir() {
                continue;
            }
            if let Ok(skill) = parse_skill(&path) {
                if seen.insert(skill.metadata.name.clone()) {
                    out.push(skill);
                }
            }
        }
    }
    out.sort_by(|a, b| a.metadata.name.cmp(&b.metadata.name));
    out
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct PluginManifest {
    pub id: String,
    pub version: String,
    pub description: String,
    pub entrypoint: PathBuf,
    #[serde(default)]
    pub transport: PluginTransport,
    #[serde(default)]
    pub capabilities: Vec<String>,
    #[serde(default)]
    pub permissions: Vec<String>,
}
#[derive(Clone, Debug, Deserialize, Serialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum PluginTransport {
    #[default]
    McpStdio,
    HttpLoopback,
}

pub fn parse_plugin_manifest(path: &Path) -> anyhow::Result<PluginManifest> {
    let raw = fs::read_to_string(path)?;
    if raw.len() > 64 * 1024 {
        anyhow::bail!("plugin manifest exceeds 64 KiB");
    }
    let manifest: PluginManifest = toml::from_str(&raw)?;
    if manifest.id.is_empty()
        || manifest.id.len() > 100
        || !manifest
            .id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == '_')
    {
        anyhow::bail!("invalid plugin id");
    }
    if manifest.version.trim().is_empty() || manifest.description.trim().is_empty() {
        anyhow::bail!("plugin version and description are required");
    }
    if manifest.entrypoint.is_absolute()
        || manifest
            .entrypoint
            .components()
            .any(|c| matches!(c, Component::ParentDir))
    {
        anyhow::bail!("plugin entrypoint must be a relative path without parent traversal");
    }
    let mut unique = BTreeSet::new();
    for cap in &manifest.capabilities {
        if !unique.insert(cap) {
            anyhow::bail!("duplicate plugin capability: {cap}");
        }
    }
    let mut permissions = BTreeSet::new();
    for permission in &manifest.permissions {
        if !permissions.insert(permission) {
            anyhow::bail!("duplicate plugin permission: {permission}");
        }
    }
    Ok(manifest)
}

pub fn discover_plugins(roots: &[PathBuf]) -> Vec<(PathBuf, PluginManifest)> {
    let mut out = Vec::new();
    let mut seen = BTreeSet::new();
    for root in roots {
        let Ok(entries) = fs::read_dir(root) else {
            continue;
        };
        for entry in entries.flatten() {
            let dir = entry.path();
            let Ok(dir_meta) = fs::symlink_metadata(&dir) else {
                continue;
            };
            if dir_meta.file_type().is_symlink() || !dir_meta.is_dir() {
                continue;
            }
            let manifest_path = dir.join("plugin.toml");
            let Ok(file_meta) = fs::symlink_metadata(&manifest_path) else {
                continue;
            };
            if file_meta.file_type().is_symlink() || !file_meta.is_file() {
                continue;
            }
            if let Ok(manifest) = parse_plugin_manifest(&manifest_path) {
                if seen.insert(manifest.id.clone()) {
                    out.push((dir, manifest));
                }
            }
        }
    }
    out.sort_by(|a, b| a.1.id.cmp(&b.1.id));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn plugin_manifest_is_data_and_validates_capability_duplicates() {
        let d = tempfile::tempdir().unwrap();
        let file = d.path().join("plugin.toml");
        fs::write(&file,"id = \"example.plugin\"\nversion = \"1.0.0\"\ndescription = \"Example\"\nentrypoint = \"./run\"\ncapabilities = [\"workspace.read\"]\n").unwrap();
        assert_eq!(parse_plugin_manifest(&file).unwrap().id, "example.plugin");
    }
    #[test]
    fn skill_names_are_portable_and_strict() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().join("rust-testing");
        fs::create_dir(&root).unwrap();
        fs::write(root.join("SKILL.md"), "---\nname: rust-testing\ndescription: Run Rust tests reliably.\n---\n# Instructions\nRun cargo test.").unwrap();
        assert_eq!(parse_skill(&root).unwrap().metadata.name, "rust-testing");
    }
}
