//! Memoria persistente con búsqueda FTS5, en la misma base del vendor.
//!
//! Las consultas de usuario se convierten en términos FTS5 entrecomillados para que
//! operadores o comillas hostiles se traten como texto y nunca rompan la búsqueda.

use aflyx_storage::Database;
use anyhow::Result;
use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};

use crate::error::{self};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Memory {
    pub id: String,
    pub scope: String,
    pub scope_id: String,
    pub kind: String,
    pub content: String,
    pub source: String,
    pub confidence: f64,
    pub time_created: i64,
    pub expires_at: Option<i64>,
    pub superseded_by: Option<String>,
    pub forgotten_at: Option<i64>,
}

const MEMORY_COLS: &str = "id, scope, scope_id, kind, content, source, confidence, \
time_created, expires_at, superseded_by, forgotten_at";

const MAX_CONTENT: usize = 1_000_000;
const MAX_QUERY: usize = 2_048;

fn now() -> i64 {
    aflyx_schema::id::now_ms() as i64
}

fn validate_label(value: &str, label: &str, max: usize) -> Result<()> {
    if value.trim().is_empty() || value.len() > max || value.chars().any(char::is_control) {
        return Err(error::invalid(format!(
            "{label} must contain 1..={max} printable bytes"
        )));
    }
    Ok(())
}

fn memory_from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<Memory> {
    Ok(Memory {
        id: row.get(0)?,
        scope: row.get(1)?,
        scope_id: row.get(2)?,
        kind: row.get(3)?,
        content: row.get(4)?,
        source: row.get(5)?,
        confidence: row.get(6)?,
        time_created: row.get(7)?,
        expires_at: row.get(8)?,
        superseded_by: row.get(9)?,
        forgotten_at: row.get(10)?,
    })
}

#[allow(clippy::too_many_arguments)]
pub fn remember(
    db: &Database,
    scope: &str,
    scope_id: &str,
    kind: &str,
    content: &str,
    source: &str,
    confidence: f64,
    expires_at: Option<i64>,
) -> Result<Memory> {
    validate_label(scope, "scope", 64)?;
    validate_label(scope_id, "scope_id", 200)?;
    validate_label(kind, "kind", 64)?;
    validate_label(source, "source", 64)?;
    if content.trim().is_empty() || content.len() > MAX_CONTENT || content.contains('\0') {
        return Err(error::invalid(format!(
            "content must contain 1..={MAX_CONTENT} bytes without NUL"
        )));
    }
    if !confidence.is_finite() || !(0.0..=1.0).contains(&confidence) {
        return Err(error::invalid(
            "confidence must be finite and between 0 and 1",
        ));
    }
    let id = aflyx_schema::id::ascending("mem");
    let ts = now();
    let mem = Memory {
        id,
        scope: scope.to_string(),
        scope_id: scope_id.to_string(),
        kind: kind.to_string(),
        content: content.to_string(),
        source: source.to_string(),
        confidence,
        time_created: ts,
        expires_at,
        superseded_by: None,
        forgotten_at: None,
    };
    db.with(|c| {
        c.execute(
            "INSERT INTO aflyx_memory \
             (id, scope, scope_id, kind, content, source, confidence, time_created, expires_at, \
              superseded_by, forgotten_at) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, NULL, NULL)",
            params![
                mem.id,
                mem.scope,
                mem.scope_id,
                mem.kind,
                mem.content,
                mem.source,
                mem.confidence,
                mem.time_created,
                mem.expires_at
            ],
        )
    })?;
    Ok(mem)
}

pub fn get_memory(db: &Database, id: &str) -> Result<Option<Memory>> {
    validate_label(id, "memory id", 200)?;
    db.with(|c| {
        c.query_row(
            &format!("SELECT {MEMORY_COLS} FROM aflyx_memory WHERE id = ?1"),
            params![id],
            memory_from_row,
        )
        .optional()
    })
    .map_err(Into::into)
}

pub fn list_memories(
    db: &Database,
    scope: &str,
    scope_id: &str,
    include_forgotten: bool,
    limit: u32,
) -> Result<Vec<Memory>> {
    validate_label(scope, "scope", 64)?;
    validate_label(scope_id, "scope_id", 200)?;
    let limit = limit.clamp(1, 500) as i64;
    let ts = now();
    db.with(|c| {
        let mut stmt = c.prepare(&format!(
            "SELECT {MEMORY_COLS} FROM aflyx_memory \
             WHERE scope = ?1 AND scope_id = ?2 \
               AND (?3 = 1 OR forgotten_at IS NULL) \
               AND (expires_at IS NULL OR expires_at > ?4) \
               AND superseded_by IS NULL \
             ORDER BY time_created DESC, id DESC LIMIT ?5"
        ))?;
        let rows = stmt.query_map(
            params![scope, scope_id, include_forgotten as i64, ts, limit],
            memory_from_row,
        )?;
        rows.collect::<rusqlite::Result<Vec<_>>>()
    })
    .map_err(Into::into)
}

pub fn forget_memory(db: &Database, id: &str) -> Result<bool> {
    validate_label(id, "memory id", 200)?;
    let ts = now();
    db.immediate(|c| {
        let exists: Option<i64> = c
            .query_row(
                "SELECT 1 FROM aflyx_memory WHERE id = ?1",
                params![id],
                |r| r.get(0),
            )
            .optional()?;
        if exists.is_none() {
            return Ok(false);
        }
        c.execute(
            "UPDATE aflyx_memory SET forgotten_at = COALESCE(forgotten_at, ?2) WHERE id = ?1",
            params![id, ts],
        )?;
        Ok(true)
    })
}

pub fn supersede_memory(db: &Database, old_id: &str, new_id: &str) -> Result<bool> {
    validate_label(old_id, "memory id", 200)?;
    validate_label(new_id, "new memory id", 200)?;
    if old_id == new_id {
        return Err(error::invalid("a memory cannot supersede itself"));
    }
    db.immediate(|c| {
        let old: Option<(Option<i64>, Option<String>)> = c
            .query_row(
                "SELECT forgotten_at, superseded_by FROM aflyx_memory WHERE id = ?1",
                params![old_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        let Some((old_forgotten_at, old_superseded_by)) = old else {
            return Err(error::not_found("memory not found"));
        };
        if old_forgotten_at.is_some() {
            return Err(error::conflict("forgotten memory cannot be superseded"));
        }
        if old_superseded_by.is_some() {
            return Err(error::conflict("memory is already superseded"));
        }
        let new: Option<(Option<i64>, Option<String>)> = c
            .query_row(
                "SELECT forgotten_at, superseded_by FROM aflyx_memory WHERE id = ?1",
                params![new_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        let Some((new_forgotten_at, new_superseded_by)) = new else {
            return Err(error::not_found("replacement memory not found"));
        };
        if new_forgotten_at.is_some() {
            return Err(error::conflict("replacement memory is forgotten"));
        }
        if new_superseded_by.is_some() {
            return Err(error::conflict("replacement memory is already superseded"));
        }
        let changed = c.execute(
            "UPDATE aflyx_memory SET superseded_by = ?2 WHERE id = ?1",
            params![old_id, new_id],
        )?;
        Ok(changed > 0)
    })
}

fn fts_query(raw: &str) -> Result<Option<String>> {
    if raw.len() > MAX_QUERY || raw.contains('\0') {
        return Err(error::invalid(format!(
            "search query exceeds {MAX_QUERY} bytes"
        )));
    }
    let mut terms = Vec::new();
    let mut current = String::new();
    let push = |current: &mut String, terms: &mut Vec<String>| {
        if current.is_empty() {
            return;
        }
        let term: String = current.chars().take(64).collect();
        if !terms.iter().any(|t| t == &term) {
            terms.push(term);
        }
        current.clear();
    };
    for ch in raw.chars() {
        if ch.is_alphanumeric() || ch == '_' {
            current.push(ch);
        } else {
            push(&mut current, &mut terms);
            if terms.len() >= 16 {
                break;
            }
        }
    }
    if terms.len() < 16 {
        push(&mut current, &mut terms);
    }
    if terms.is_empty() {
        return Ok(None);
    }
    let query = terms
        .into_iter()
        .map(|term| format!("\"{}\"", term.replace('"', "\"\"")))
        .collect::<Vec<_>>()
        .join(" AND ");
    Ok(Some(query))
}

pub fn search_memories(
    db: &Database,
    query: &str,
    scope: Option<&str>,
    scope_id: Option<&str>,
    limit: u32,
) -> Result<Vec<Memory>> {
    if let Some(scope) = scope {
        validate_label(scope, "scope", 64)?;
    }
    if let Some(scope_id) = scope_id {
        validate_label(scope_id, "scope_id", 200)?;
    }
    let Some(fts) = fts_query(query)? else {
        return Ok(Vec::new());
    };
    let limit = limit.clamp(1, 500) as i64;
    let ts = now();
    db.with(|c| {
        let mut stmt = c.prepare(&format!(
            "SELECT {MEMORY_COLS} FROM aflyx_memory \
             WHERE rowid IN (SELECT rowid FROM aflyx_memory_fts WHERE aflyx_memory_fts MATCH ?1) \
               AND forgotten_at IS NULL AND superseded_by IS NULL \
               AND (expires_at IS NULL OR expires_at > ?2) \
               AND (?3 IS NULL OR scope = ?3) \
               AND (?4 IS NULL OR scope_id = ?4) \
             ORDER BY time_created DESC, id DESC LIMIT ?5"
        ))?;
        let rows = stmt.query_map(params![fts, ts, scope, scope_id, limit], memory_from_row)?;
        rows.collect::<rusqlite::Result<Vec<_>>>()
    })
    .map_err(Into::into)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn memory_fts_and_forget() {
        let db = Database::memory().unwrap();
        let a = remember(
            &db,
            "project",
            "p1",
            "fact",
            "El backend usa Rust y axum",
            "user",
            1.0,
            None,
        )
        .unwrap();
        let _b = remember(
            &db,
            "project",
            "p1",
            "fact",
            "La base es SQLite compartida",
            "user",
            1.0,
            None,
        )
        .unwrap();
        assert_eq!(
            list_memories(&db, "project", "p1", false, 10)
                .unwrap()
                .len(),
            2
        );
        let found = search_memories(&db, "Rust", Some("project"), Some("p1"), 10).unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].id, a.id);
        assert!(forget_memory(&db, &a.id).unwrap());
        assert!(
            search_memories(&db, "Rust", None, None, 10)
                .unwrap()
                .is_empty()
        );
        assert_eq!(
            list_memories(&db, "project", "p1", true, 10).unwrap().len(),
            2
        );
        assert!(get_memory(&db, &a.id).unwrap().is_some());
    }

    #[test]
    fn scopes_expiry_supersede_and_hostile_queries() {
        let db = Database::memory().unwrap();
        let scope_a =
            remember(&db, "project", "a", "fact", "alpha rust", "user", 1.0, None).unwrap();
        let scope_b =
            remember(&db, "project", "b", "fact", "beta rust", "user", 1.0, None).unwrap();
        let expired = remember(
            &db,
            "project",
            "a",
            "fact",
            "expired rust",
            "user",
            1.0,
            Some(now() - 1),
        )
        .unwrap();
        let replacement =
            remember(&db, "project", "a", "fact", "gamma rust", "user", 1.0, None).unwrap();

        assert_eq!(
            search_memories(&db, "rust", Some("project"), Some("a"), 10)
                .unwrap()
                .len(),
            2
        );
        assert_eq!(
            search_memories(&db, "rust", None, None, 10).unwrap().len(),
            3
        );
        assert!(search_memories(&db, "", None, None, 10).unwrap().is_empty());

        assert!(supersede_memory(&db, &scope_a.id, &replacement.id).unwrap());
        assert!(supersede_memory(&db, &scope_a.id, &replacement.id).is_err());
        assert!(supersede_memory(&db, &scope_a.id, &scope_a.id).is_err());
        let listed = list_memories(&db, "project", "a", true, 10).unwrap();
        assert!(
            listed
                .iter()
                .all(|m| m.id != scope_a.id && m.id != expired.id)
        );
        assert_eq!(
            search_memories(&db, "rust", None, Some("a"), 10)
                .unwrap()
                .len(),
            1
        );
        assert!(
            search_memories(&db, "rust", None, Some("b"), 10)
                .unwrap()
                .len()
                == 1
        );
        assert_eq!(scope_b.scope_id, "b");

        for hostile in ["\"", "*", "NEAR(a b)", "rust OR 1=1", "title:rust", "-rust"] {
            let result = search_memories(&db, hostile, None, None, 10);
            assert!(result.is_ok(), "query failed: {hostile}: {result:?}");
        }
        assert!(search_memories(&db, &"a".repeat(MAX_QUERY + 1), None, None, 10).is_err());
        assert!(remember(&db, "", "p", "fact", "x", "user", 1.0, None).is_err());
        assert!(remember(&db, "p", "p", "fact", "x", "user", f64::NAN, None).is_err());
        assert!(remember(&db, "p", "p", "fact", "x", "user", 1.5, None).is_err());
    }
}
