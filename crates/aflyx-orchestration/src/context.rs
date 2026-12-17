//! Pre-run context planning and `.aflyx/context.md` support.
//!
//! Reads bounded context sources inside the canonical workspace using sandbox
//! confinement rules, builds a deterministic context plan and can create the
//! project context file when requested.

use std::collections::HashSet;
use std::io::Read;
use std::path::{Path, PathBuf};

use chrono::Utc;
use serde::{Deserialize, Serialize};

use aflyx_sandbox::confinement::{canonical_workspace, resolve_from_canonical};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ContextPlanRequest {
    pub directory: Option<String>,
    pub budget_bytes: Option<usize>,
    pub files: Vec<String>,
    pub create: bool,
    pub overwrite: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContextSource {
    pub path: String,
    pub kind: String,
    pub exists: bool,
    pub bytes: u64,
    pub included_bytes: usize,
    pub truncated: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContextPlan {
    pub directory: String,
    pub workspace: String,
    pub context_md_path: String,
    pub context_md_exists: bool,
    pub created: bool,
    pub budget_bytes: usize,
    pub used_bytes: usize,
    pub sources: Vec<ContextSource>,
    pub context: String,
    pub warnings: Vec<String>,
}

const DEFAULT_BUDGET: usize = 32_768;
const MAX_BUDGET: usize = 1_048_576;

fn resolve_directory(request: &ContextPlanRequest) -> Result<PathBuf, String> {
    let raw = request
        .directory
        .clone()
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| {
            std::env::current_dir()
                .map(|p| p.to_string_lossy().into_owned())
                .unwrap_or_else(|_| ".".to_string())
        });
    canonical_workspace(Path::new(&raw)).map_err(|e| e.to_string())
}

/// Build a context plan for a workspace. Never reads outside the canonical workspace.
pub fn plan_context(request: &ContextPlanRequest) -> Result<ContextPlan, String> {
    let root = resolve_directory(request)?;
    let budget = request
        .budget_bytes
        .unwrap_or(DEFAULT_BUDGET)
        .clamp(1024, MAX_BUDGET);

    let mut requested_sources: Vec<(String, &'static str)> = vec![
        (".aflyx/context.md".to_string(), "aflyx_context"),
        ("AGENTS.md".to_string(), "agents"),
        ("AFLYX.md".to_string(), "aflyx"),
        ("README.md".to_string(), "readme"),
    ];
    for file in &request.files {
        requested_sources.push((file.clone(), "requested"));
    }

    let mut seen: HashSet<PathBuf> = HashSet::new();
    let mut sources = Vec::new();
    let mut context = String::new();
    let mut used = 0usize;

    for (relative, kind) in requested_sources {
        let relative_path = Path::new(&relative);
        let resolved = resolve_from_canonical(&root, relative_path)
            .map_err(|e| format!("invalid context source {relative}: {e}"))?;
        if !seen.insert(resolved.clone()) {
            continue;
        }
        let metadata = std::fs::metadata(&resolved).ok();
        let exists = metadata.as_ref().is_some_and(|m| m.is_file());
        let bytes = metadata.as_ref().map(|m| m.len()).unwrap_or(0);
        let mut included = 0usize;
        let mut truncated = false;
        if exists && used < budget {
            let remaining = budget - used;
            let file = std::fs::File::open(&resolved)
                .map_err(|e| format!("cannot open context source {relative}: {e}"))?;
            let mut raw = Vec::new();
            let mut limited = file.take(remaining as u64 + 1);
            limited
                .read_to_end(&mut raw)
                .map_err(|e| format!("cannot read context source {relative}: {e}"))?;
            truncated = raw.len() > remaining;
            let take = raw.len().min(remaining);
            let text = String::from_utf8_lossy(&raw[..take]);
            context.push_str(&format!("\n## {relative}\n"));
            context.push_str(&text);
            included = take;
            used += take;
        } else if exists {
            truncated = true;
        }
        sources.push(ContextSource {
            path: relative,
            kind: kind.to_string(),
            exists,
            bytes,
            included_bytes: included,
            truncated,
        });
    }

    let context_md_target = resolve_from_canonical(&root, Path::new(".aflyx/context.md"))
        .map_err(|e| format!("invalid context.md path: {e}"))?;
    let context_md_exists = context_md_target.is_file();
    let mut created = false;
    let mut warnings = Vec::new();

    if request.create {
        if context_md_exists && !request.overwrite {
            warnings.push(
                ".aflyx/context.md already exists; use overwrite=true to replace it".to_string(),
            );
        } else {
            let dir = resolve_from_canonical(&root, Path::new(".aflyx"))
                .map_err(|e| format!("invalid .aflyx directory: {e}"))?;
            std::fs::create_dir_all(&dir)
                .map_err(|e| format!("cannot create .aflyx directory: {e}"))?;
            // Re-resolve after creation to reject symlink races/escapes.
            let target = resolve_from_canonical(&root, Path::new(".aflyx/context.md"))
                .map_err(|e| format!("invalid context.md path: {e}"))?;
            let workspace_name = root
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| root.to_string_lossy().into_owned());
            let source_list = sources
                .iter()
                .map(|s| {
                    if s.exists {
                        format!("- `{}` ({} bytes, {})", s.path, s.bytes, s.kind)
                    } else {
                        format!("- `{}` (not present, {})", s.path, s.kind)
                    }
                })
                .collect::<Vec<_>>()
                .join("\n");
            let template = format!(
                "# AflyxCode context\n\nWorkspace: **{workspace_name}**\nGenerated: {}\n\n## Sources\n{source_list}\n\n## Project notes\n\n- Add durable instructions, conventions and paths here.\n- This file is loaded as bounded pre-run context by `aflyx context plan`.\n",
                Utc::now().to_rfc3339()
            );
            std::fs::write(&target, template)
                .map_err(|e| format!("cannot write .aflyx/context.md: {e}"))?;
            created = true;
        }
    }

    Ok(ContextPlan {
        directory: root.to_string_lossy().into_owned(),
        workspace: root
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default(),
        context_md_path: ".aflyx/context.md".to_string(),
        context_md_exists: context_md_exists || created,
        created,
        budget_bytes: budget,
        used_bytes: used,
        sources,
        context,
        warnings,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plans_and_creates_context_md_inside_workspace() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("README.md"), "# Demo\nhello").unwrap();
        std::fs::write(dir.path().join("AGENTS.md"), "Be concise").unwrap();
        let req = ContextPlanRequest {
            directory: Some(dir.path().to_string_lossy().into_owned()),
            budget_bytes: Some(4096),
            files: vec!["src/lib.rs".to_string()],
            create: true,
            overwrite: false,
        };
        let plan = plan_context(&req).unwrap();
        assert!(plan.created);
        assert!(plan.used_bytes > 0);
        assert!(plan.context.contains("Be concise"));
        let context_path = dir.path().join(".aflyx/context.md");
        assert!(context_path.is_file());
        let again = plan_context(&ContextPlanRequest {
            directory: req.directory.clone(),
            create: true,
            overwrite: false,
            ..Default::default()
        })
        .unwrap();
        assert!(!again.created);
        assert!(again.warnings.iter().any(|w| w.contains("already exists")));
    }

    #[test]
    fn rejects_context_source_escaping_workspace() {
        let dir = tempfile::tempdir().unwrap();
        let req = ContextPlanRequest {
            directory: Some(dir.path().to_string_lossy().into_owned()),
            files: vec!["../secret.txt".to_string()],
            ..Default::default()
        };
        assert!(plan_context(&req).is_err());
    }
}
