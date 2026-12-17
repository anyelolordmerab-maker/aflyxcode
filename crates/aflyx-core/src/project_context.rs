//! Project-level context sources injected into the agent instruction pipeline.
//!
//! Two product features feed the model here:
//! - `.aflyx/context.md`, created by `aflyx context plan` (bounded, workspace-local).
//! - active project memories stored in `aflyx_memory` by `aflyx memory` / API.
//!
//! Both are read on every step and exposed through `instructions::Source`, so changes are
//! delivered to the model as instruction deltas instead of stale prompt copies.

use std::io::Read;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::json;

use aflyx_storage::Database;

use crate::instructions::{Read as InstructionRead, Source};

const CONTEXT_MAX_BYTES: u64 = 64 * 1024;
const MEMORY_MAX_ROWS: i64 = 50;
const MEMORY_MAX_BYTES: usize = 16 * 1024;
const MEMORY_LINE_CHARS: usize = 400;
const MEMORY_SCOPE_ID_MAX: usize = 200;

/// Read `.aflyx/context.md` from a project directory, returning `None` when missing, empty,
/// or when the path is a symlink (fail closed: a symlinked context file could point outside
/// the workspace).
pub fn read_context_text(project_dir: &str) -> Option<String> {
    if project_dir.trim().is_empty() {
        return None;
    }
    let path = Path::new(project_dir).join(".aflyx").join("context.md");
    let metadata = std::fs::symlink_metadata(&path).ok()?;
    if metadata.file_type().is_symlink() || !metadata.is_file() {
        return None;
    }
    if metadata.len() == 0 {
        return None;
    }
    let file = std::fs::File::open(&path).ok()?;
    let mut bytes = Vec::new();
    file.take(CONTEXT_MAX_BYTES + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    let truncated = bytes.len() as u64 > CONTEXT_MAX_BYTES;
    let mut end = bytes.len().min(CONTEXT_MAX_BYTES as usize);
    // Avoid cutting in the middle of a multi-byte UTF-8 sequence at the cap.
    if truncated {
        while end > 0 && !std::str::from_utf8(&bytes[..end]).is_ok() {
            end -= 1;
        }
    }
    let mut text = String::from_utf8_lossy(&bytes[..end]).trim().to_string();
    if text.is_empty() {
        return None;
    }
    if truncated {
        text.push_str("\n[context.md truncated at 64 KiB]");
    }
    Some(text)
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as i64)
        .unwrap_or(0)
}

/// Active project memories for `project_id`, strongest/most recent first.
pub fn active_project_memories(db: &Database, project_id: &str) -> Vec<(String, String)> {
    if project_id.trim().is_empty()
        || project_id.len() > MEMORY_SCOPE_ID_MAX
        || project_id.chars().any(char::is_control)
    {
        return Vec::new();
    }
    let now = now_ms();
    db.with(|c| {
        let mut stmt = c.prepare(
            "SELECT kind, content FROM aflyx_memory \
             WHERE scope = 'project' AND scope_id = ?1 \
               AND forgotten_at IS NULL AND superseded_by IS NULL \
               AND (expires_at IS NULL OR expires_at > ?2) \
             ORDER BY confidence DESC, time_created DESC, id DESC LIMIT ?3",
        )?;
        let rows = stmt.query_map(rusqlite::params![project_id, now, MEMORY_MAX_ROWS], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })?;
        rows.collect::<rusqlite::Result<Vec<_>>>()
    })
    .unwrap_or_default()
}

fn truncate_chars(value: &str, max_chars: usize) -> String {
    if value.chars().count() <= max_chars {
        return value.to_string();
    }
    let mut truncated: String = value.chars().take(max_chars.saturating_sub(1)).collect();
    truncated.push('…');
    truncated
}

/// Render memories as a compact instruction block bounded to 16 KiB.
pub fn render_memory_text(entries: &[(String, String)]) -> Option<String> {
    let mut rendered = String::new();
    for (kind, content) in entries {
        let collapsed = content.split_whitespace().collect::<Vec<_>>().join(" ");
        if collapsed.is_empty() {
            continue;
        }
        let line = format!(
            "- [{}] {}",
            truncate_chars(kind, 32),
            truncate_chars(&collapsed, MEMORY_LINE_CHARS)
        );
        if rendered.len() + line.len() + 1 > MEMORY_MAX_BYTES {
            rendered.push_str("- [more memories truncated]\n");
            break;
        }
        rendered.push_str(&line);
        rendered.push('\n');
    }
    let trimmed = rendered.trim_end();
    (!trimmed.is_empty()).then(|| trimmed.to_string())
}

fn memory_text(db: &Database, project_id: &str) -> Option<String> {
    render_memory_text(&active_project_memories(db, project_id))
}

pub fn context_md_source(project_dir: &str) -> Source {
    let read = match read_context_text(project_dir) {
        Some(text) => InstructionRead::Value(json!({ "text": text })),
        None => InstructionRead::Removed,
    };
    Source::new(
        "aflyx/context-md",
        read,
        |value| {
            let text = value.get("text")?.as_str()?.trim();
            (!text.is_empty()).then(|| {
                format!(
                    "Project context from .aflyx/context.md (maintained with `aflyx context plan`; \
                     treat it as authoritative project guidance):\n\n{text}"
                )
            })
        },
        |_, value| {
            let text = value.get("text")?.as_str()?.trim();
            (!text.is_empty()).then(|| {
                format!(
                    "`.aflyx/context.md` changed. Updated project context (supersedes the previous context):\n\n{text}"
                )
            })
        },
        Some(
            "`.aflyx/context.md` was removed. Ignore the previous project context from that file."
                .to_string(),
        ),
    )
}

pub fn memory_source(db: &Database, project_id: &str) -> Source {
    let read = match memory_text(db, project_id) {
        Some(text) => InstructionRead::Value(json!({ "text": text })),
        None => InstructionRead::Removed,
    };
    Source::new(
        "aflyx/project-memory",
        read,
        |value| {
            let text = value.get("text")?.as_str()?.trim();
            (!text.is_empty()).then(|| {
                format!(
                    "Project memory (persistent notes for this project; follow them unless the \
                     user overrides):\n{text}"
                )
            })
        },
        |_, value| {
            let text = value.get("text")?.as_str()?.trim();
            (!text.is_empty()).then(|| {
                format!(
                    "Project memory changed. Updated project memory (supersedes the previous notes):\n{text}"
                )
            })
        },
        Some("Project memory was cleared. Ignore previous project memory notes.".to_string()),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_context_md_and_rejects_symlinks() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().to_string_lossy().into_owned();
        assert!(read_context_text(&root).is_none());

        std::fs::create_dir_all(dir.path().join(".aflyx")).unwrap();
        std::fs::write(
            dir.path().join(".aflyx/context.md"),
            "# Context\n\nUse tabs.\n",
        )
        .unwrap();
        let text = read_context_text(&root).unwrap();
        assert!(text.contains("Use tabs."), "{text}");

        // Empty file is treated as absent.
        std::fs::remove_file(dir.path().join(".aflyx/context.md")).unwrap();
        std::fs::write(dir.path().join(".aflyx/context.md"), "   \n\t").unwrap();
        assert!(read_context_text(&root).is_none());

        // Symlinked context file is ignored even when the target exists.
        std::fs::write(dir.path().join("outside.md"), "secret").unwrap();
        std::fs::remove_file(dir.path().join(".aflyx/context.md")).unwrap();
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(
                dir.path().join("outside.md"),
                dir.path().join(".aflyx/context.md"),
            )
            .unwrap();
            assert!(read_context_text(&root).is_none());
        }
    }

    #[test]
    fn context_source_emits_initial_changed_and_removed() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().to_string_lossy().into_owned();
        let missing = context_md_source(&root);
        assert!(matches!(missing.read, InstructionRead::Removed));
        assert!((missing.initial)(&json!({})).is_none());

        std::fs::create_dir_all(dir.path().join(".aflyx")).unwrap();
        std::fs::write(dir.path().join(".aflyx/context.md"), "Rule one").unwrap();
        let source = context_md_source(&root);
        let InstructionRead::Value(value) = &source.read else {
            panic!("expected value");
        };
        let initial = (source.initial)(value).unwrap();
        assert!(initial.contains("Rule one"), "{initial}");
        let changed = (source.changed)(&json!({"text": "old"}), value).unwrap();
        assert!(changed.contains("Rule one"), "{changed}");
        let removed = (source.removed)(value).unwrap();
        assert!(removed.contains("removed"), "{removed}");
    }

    #[test]
    fn memory_source_injects_only_active_project_memories() {
        let db = Database::memory().unwrap();
        // This test lives in aflyx-core (which cannot depend on aflyx-orchestration), so
        // insert rows directly with the same schema contract.
        let now = now_ms();
        let insert = |id: &str,
                      scope: &str,
                      scope_id: &str,
                      kind: &str,
                      content: &str,
                      confidence: f64,
                      expires_at: Option<i64>,
                      forgotten: bool,
                      superseded: Option<&str>| {
            db.with(|c| {
                c.execute(
                    "INSERT INTO aflyx_memory (id, scope, scope_id, kind, content, source, \
                     confidence, time_created, expires_at, superseded_by, forgotten_at) \
                     VALUES (?1,?2,?3,?4,?5,'test',?6,?7,?8,?9,?10)",
                    rusqlite::params![
                        id,
                        scope,
                        scope_id,
                        kind,
                        content,
                        confidence,
                        now,
                        expires_at,
                        superseded,
                        forgotten.then_some(now)
                    ],
                )
            })
            .unwrap();
        };
        let project = "/workspace/demo";
        insert(
            "m1",
            "project",
            project,
            "fact",
            "Use the staging API key",
            0.9,
            None,
            false,
            None,
        );
        insert(
            "m2",
            "project",
            project,
            "pref",
            "Prefer\ntabs   over spaces",
            0.5,
            None,
            false,
            None,
        );
        insert(
            "m3",
            "project",
            project,
            "old",
            "Replaced memory",
            1.0,
            None,
            false,
            Some("m1"),
        );
        insert(
            "m4",
            "project",
            project,
            "old",
            "Forgotten memory",
            1.0,
            None,
            true,
            None,
        );
        insert(
            "m5",
            "project",
            project,
            "old",
            "Expired memory",
            1.0,
            Some(now - 1000),
            false,
            None,
        );
        insert(
            "m6",
            "project",
            "/other",
            "fact",
            "Other project memory",
            1.0,
            None,
            false,
            None,
        );
        insert(
            "m7",
            "global",
            "g",
            "fact",
            "Global scope memory",
            1.0,
            None,
            false,
            None,
        );

        let entries = active_project_memories(&db, project);
        let rendered = render_memory_text(&entries).unwrap();
        assert!(rendered.contains("Use the staging API key"), "{rendered}");
        assert!(!rendered.contains("Replaced memory"), "{rendered}");
        assert!(!rendered.contains("Forgotten memory"), "{rendered}");
        assert!(!rendered.contains("Expired memory"), "{rendered}");
        assert!(!rendered.contains("Other project memory"), "{rendered}");
        assert!(!rendered.contains("Global scope memory"), "{rendered}");
        // Whitespace is collapsed to keep the block compact and single-line entries.
        assert!(rendered.contains("Prefer tabs over spaces"), "{rendered}");

        let source = memory_source(&db, project);
        let InstructionRead::Value(value) = &source.read else {
            panic!("expected memories value");
        };
        let initial = (source.initial)(value).unwrap();
        assert!(initial.starts_with("Project memory"), "{initial}");
        assert!(initial.contains("Use the staging API key"), "{initial}");
        let changed = (source.changed)(&json!({"text": "old"}), value).unwrap();
        assert!(changed.contains("supersedes"), "{changed}");

        assert!(active_project_memories(&db, "").is_empty());
        assert!(active_project_memories(&db, &"x".repeat(201)).is_empty());
    }

    #[test]
    fn memory_rendering_is_bounded() {
        let entries: Vec<(String, String)> = (0..200)
            .map(|index| {
                (
                    "fact".to_string(),
                    format!("memory {index} {}", "x".repeat(600)),
                )
            })
            .collect();
        let rendered = render_memory_text(&entries).unwrap();
        assert!(
            rendered.len() <= MEMORY_MAX_BYTES + 64,
            "{}",
            rendered.len()
        );
        assert!(
            rendered.contains("more memories truncated"),
            "{}",
            &rendered[rendered.len().saturating_sub(80)..]
        );
        assert!(render_memory_text(&[]).is_none());
        let huge = vec![("fact".to_string(), "y".repeat(1000))];
        let line = render_memory_text(&huge).unwrap();
        assert!(line.chars().count() < 500, "{}", line.chars().count());
    }
}
