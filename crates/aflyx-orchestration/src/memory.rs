//! Memoria persistente con búsqueda FTS5, en la misma base del vendor.
//!
//! Las consultas de usuario se convierten en términos FTS5 entrecomillados para que
//! operadores o comillas hostiles se traten como texto y nunca rompan la búsqueda.

use std::collections::{BTreeMap, BTreeSet};

use aflyx_storage::Database;
use anyhow::Result;
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};

use crate::error::{self};
use crate::vector::{self, FALLBACK_MODEL, HybridWeights};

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
    let content_hash = content_hash(content);
    let fallback = vector::fallback_embedding(content);
    let embedding = vector::encode_vector(&fallback).map_err(error::invalid)?;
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
    db.immediate(|c| {
        c.execute(
            "INSERT INTO aflyx_memory \
             (id, scope, scope_id, kind, content, source, confidence, time_created, expires_at, \
              superseded_by, forgotten_at, content_hash, embedding, embedding_model) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, NULL, NULL, ?10, ?11, ?12)",
            params![
                mem.id,
                mem.scope,
                mem.scope_id,
                mem.kind,
                mem.content,
                mem.source,
                mem.confidence,
                mem.time_created,
                mem.expires_at,
                content_hash,
                embedding,
                FALLBACK_MODEL
            ],
        )?;
        c.execute(
            "INSERT INTO aflyx_memory_hash (memory_id, model, content_hash, dim, embedding, updated_at) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                mem.id,
                FALLBACK_MODEL,
                content_hash,
                fallback.len() as i64,
                embedding,
                ts
            ],
        )?;
        Ok(())
    })?;
    Ok(mem)
}

/// Edita una memoria activa: contenido, tipo, confianza y expiración. Al cambiar el
/// contenido invalida embeddings cacheados y regenera el fallback determinista.
pub fn update_memory(
    db: &Database,
    id: &str,
    content: Option<&str>,
    kind: Option<&str>,
    confidence: Option<f64>,
    set_expires: bool,
    expires_at: Option<i64>,
) -> Result<Option<Memory>> {
    validate_label(id, "memory id", 200)?;
    if let Some(content) = content {
        if content.trim().is_empty() || content.len() > MAX_CONTENT || content.contains('\0') {
            return Err(error::invalid(format!(
                "content must contain 1..={MAX_CONTENT} bytes without NUL"
            )));
        }
    }
    if let Some(kind) = kind {
        validate_label(kind, "kind", 64)?;
    }
    if let Some(confidence) = confidence {
        if !confidence.is_finite() || !(0.0..=1.0).contains(&confidence) {
            return Err(error::invalid(
                "confidence must be finite and between 0 and 1",
            ));
        }
    }
    let ts = now();
    db.immediate(|c| {
        let existing: Option<Memory> = c
            .query_row(
                &format!("SELECT {MEMORY_COLS} FROM aflyx_memory WHERE id = ?1"),
                params![id],
                memory_from_row,
            )
            .optional()?;
        let Some(existing) = existing else {
            return Ok(None);
        };
        if existing.forgotten_at.is_some() {
            return Err(error::invalid("forgotten memory cannot be edited"));
        }
        let new_content = content.unwrap_or(&existing.content).to_string();
        let new_kind = kind.unwrap_or(&existing.kind).to_string();
        let new_confidence = confidence.unwrap_or(existing.confidence);
        let new_expires = if set_expires {
            expires_at
        } else {
            existing.expires_at
        };
        let hash = content_hash(&new_content);
        c.execute(
            "UPDATE aflyx_memory SET content = ?2, kind = ?3, confidence = ?4, \
             expires_at = ?5, content_hash = ?6 WHERE id = ?1",
            params![id, new_content, new_kind, new_confidence, new_expires, hash],
        )?;
        if new_content != existing.content {
            let fallback = vector::fallback_embedding(&new_content);
            let embedding = vector::encode_vector(&fallback).map_err(error::invalid)?;
            c.execute(
                "UPDATE aflyx_memory SET embedding = ?2, embedding_model = ?3 WHERE id = ?1",
                params![id, embedding, FALLBACK_MODEL],
            )?;
            c.execute("DELETE FROM aflyx_memory_hash WHERE memory_id = ?1", params![id])?;
            c.execute(
                "INSERT INTO aflyx_memory_hash (memory_id, model, content_hash, dim, embedding, updated_at) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![id, FALLBACK_MODEL, hash, fallback.len() as i64, embedding, ts],
            )?;
        }
        let current = c.query_row(
            &format!("SELECT {MEMORY_COLS} FROM aflyx_memory WHERE id = ?1"),
            params![id],
            memory_from_row,
        )?;
        Ok(Some(current))
    })
}

/// Selecciona memorias inyectables en el prompt de agente para una ubicación:
/// solo scopes `project:<loc.key>`, `global:global` y `user:user`, nunca otros.
pub fn injection_hits(
    db: &Database,
    query: &str,
    location_key: &str,
    limit: usize,
) -> Result<Vec<HybridHit>> {
    let limit = limit.clamp(1, 8);
    if query.trim().is_empty() {
        return Ok(Vec::new());
    }
    let weights = HybridWeights {
        semantic: 0.6,
        lexical: 0.4,
    };
    let mut hits: Vec<HybridHit> = Vec::new();
    let mut seen: BTreeSet<String> = BTreeSet::new();
    let mut scopes: Vec<(&str, &str)> = vec![("global", "global"), ("user", "user")];
    if !location_key.trim().is_empty() {
        scopes.insert(0, ("project", location_key));
    }
    for (scope, scope_id) in scopes {
        let found =
            search_memories_hybrid(db, query, Some(scope), Some(scope_id), 3, None, weights)?;
        for hit in found {
            if hit.score >= 0.05 && seen.insert(hit.memory.id.clone()) {
                hits.push(hit);
            }
        }
    }
    hits.sort_by(|a, b| {
        b.score
            .partial_cmp(&a.score)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| b.memory.time_created.cmp(&a.memory.time_created))
    });
    hits.truncate(limit);
    Ok(hits)
}

/// Bloque acotado de contexto de memoria para anteponer al prompt (máx. 1200 chars).
pub fn injection_block(
    db: &Database,
    query: &str,
    location_key: &str,
    limit: usize,
) -> Result<(String, Vec<HybridHit>)> {
    let hits = injection_hits(db, query, location_key, limit)?;
    let mut lines: Vec<String> = Vec::new();
    let mut used = 0usize;
    let mut chosen: Vec<HybridHit> = Vec::new();
    for hit in hits {
        if hit.memory.confidence < 0.2 {
            continue;
        }
        let clipped: String = hit.memory.content.chars().take(400).collect();
        let line = format!(
            "- [{}|{}:{}|conf={:.2}|score={:.2}] {}",
            hit.memory.kind,
            hit.memory.scope,
            hit.memory.scope_id,
            hit.memory.confidence,
            hit.score,
            clipped.replace('\n', " ")
        );
        if used + line.chars().count() + 1 > 1_100 {
            break;
        }
        used += line.chars().count() + 1;
        lines.push(line);
        chosen.push(hit);
    }
    if lines.is_empty() {
        return Ok((String::new(), Vec::new()));
    }
    let block = format!(
        "<aflyx-memory context=\"bounded\">\n{}\n</aflyx-memory>",
        lines.join("\n")
    );
    Ok((block, chosen))
}

pub(crate) fn content_hash(content: &str) -> String {
    use sha2::{Digest, Sha256};
    hex::encode(Sha256::digest(content.as_bytes()))
}

fn validate_model(model: &str) -> Result<()> {
    if model.is_empty()
        || model.len() > 128
        || model.starts_with('/')
        || model.contains("..")
        || model.contains('\\')
        || model.chars().any(|c| c.is_control() || c.is_whitespace())
        || !model
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-' | b':' | b'/'))
    {
        return Err(error::invalid("embedding model name is invalid"));
    }
    Ok(())
}

/// Guarda un embedding (externo o local) para una memoria y actualiza la caché
/// por hash de contenido. Devuelve el modelo y la dimensión normalizada.
pub fn store_embedding(
    db: &Database,
    memory_id: &str,
    model: &str,
    values: &[f32],
) -> Result<(String, usize)> {
    validate_label(memory_id, "memory id", 200)?;
    validate_model(model)?;
    let vector = vector::validate_vector(values).map_err(error::invalid)?;
    let bytes = vector::encode_vector(&vector).map_err(error::invalid)?;
    let ts = now();
    db.immediate(|c| {
        let content: Option<String> = c
            .query_row(
                "SELECT content FROM aflyx_memory WHERE id = ?1 AND forgotten_at IS NULL",
                params![memory_id],
                |r| r.get(0),
            )
            .optional()?;
        let Some(content) = content else {
            return Err(error::not_found("memory not found"));
        };
        let hash = content_hash(&content);
        c.execute(
            "UPDATE aflyx_memory SET content_hash = ?2, embedding = ?3, embedding_model = ?4 \
             WHERE id = ?1",
            params![memory_id, hash, bytes, model],
        )?;
        c.execute(
            "INSERT INTO aflyx_memory_hash (memory_id, model, content_hash, dim, embedding, updated_at) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6) \
             ON CONFLICT(memory_id, model) DO UPDATE SET \
               content_hash = excluded.content_hash, dim = excluded.dim, \
               embedding = excluded.embedding, updated_at = excluded.updated_at",
            params![memory_id, model, hash, vector.len() as i64, bytes, ts],
        )?;
        Ok(())
    })?;
    Ok((model.to_string(), vector.len()))
}

pub fn get_embedding(db: &Database, memory_id: &str, model: &str) -> Result<Option<Vec<f32>>> {
    validate_label(memory_id, "memory id", 200)?;
    validate_model(model)?;
    let row: Option<(String, Vec<u8>)> = db.with(|c| {
        c.query_row(
            "SELECT content_hash, embedding FROM aflyx_memory_hash \
             WHERE memory_id = ?1 AND model = ?2",
            params![memory_id, model],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
    })?;
    let Some((stored_hash, bytes)) = row else {
        return Ok(None);
    };
    let Some(memory) = get_memory(db, memory_id)? else {
        return Ok(None);
    };
    if stored_hash != content_hash(&memory.content) {
        return Ok(None);
    }
    vector::decode_vector(&bytes)
        .map(Some)
        .map_err(error::invalid)
}

/// Resultado de un reindexado completo de la memoria activa.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReindexStats {
    pub checked: usize,
    pub reindexed: usize,
    pub pruned_hashes: usize,
}

/// Recalcula `content_hash` y el embedding fallback de toda memoria activa y
/// poda filas de hash de otros modelos cuyo hash ya no coincide con el contenido.
/// Los embeddings externos vigentes (hash correcto) se conservan intactos.
pub fn reindex_memories(db: &Database) -> Result<ReindexStats> {
    db.immediate(|c| {
        let mut stmt =
            c.prepare("SELECT id, content FROM aflyx_memory WHERE forgotten_at IS NULL")?;
        let rows: Vec<(String, String)> = stmt
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        drop(stmt);
        let ts = now();
        let mut stats = ReindexStats {
            checked: 0,
            reindexed: 0,
            pruned_hashes: 0,
        };
        for (id, content) in rows {
            stats.checked += 1;
            let hash = content_hash(&content);
            let fallback = vector::fallback_embedding(&content);
            let encoded = vector::encode_vector(&fallback).map_err(error::invalid)?;
            c.execute(
                "UPDATE aflyx_memory SET content_hash = ?2 WHERE id = ?1",
                params![id, hash],
            )?;
            c.execute(
                "INSERT INTO aflyx_memory_hash (memory_id, model, content_hash, dim, embedding, updated_at) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6) \
                 ON CONFLICT(memory_id, model) DO UPDATE SET \
                   content_hash = excluded.content_hash, dim = excluded.dim, \
                   embedding = excluded.embedding, updated_at = excluded.updated_at",
                params![id, FALLBACK_MODEL, hash, fallback.len() as i64, encoded, ts],
            )?;
            let pruned = c.execute(
                "DELETE FROM aflyx_memory_hash WHERE memory_id = ?1 AND model != ?2 AND content_hash != ?3",
                params![id, FALLBACK_MODEL, hash],
            )?;
            stats.pruned_hashes += pruned;
            stats.reindexed += 1;
        }
        Ok(stats)
    })
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HybridHit {
    pub memory: Memory,
    pub score: f32,
    pub lexical_score: f32,
    pub semantic_score: f32,
    pub model: String,
    pub fallback: bool,
}

#[derive(Clone, Debug)]
struct VectorCacheEntry {
    content_hash: String,
    embedding: Vec<u8>,
}

fn load_active_for_search(
    c: &Connection,
    scope: Option<&str>,
    scope_id: Option<&str>,
    limit: usize,
) -> rusqlite::Result<Vec<Memory>> {
    let ts = now();
    let mut stmt = c.prepare(&format!(
        "SELECT {MEMORY_COLS} FROM aflyx_memory \
         WHERE forgotten_at IS NULL AND superseded_by IS NULL \
           AND (expires_at IS NULL OR expires_at > ?1) \
           AND (?2 IS NULL OR scope = ?2) \
           AND (?3 IS NULL OR scope_id = ?3) \
         ORDER BY time_created DESC, id DESC LIMIT ?4"
    ))?;
    let rows = stmt.query_map(params![ts, scope, scope_id, limit as i64], memory_from_row)?;
    rows.collect()
}

fn load_vector_cache(
    c: &Connection,
    model: &str,
) -> rusqlite::Result<BTreeMap<String, VectorCacheEntry>> {
    let mut stmt = c.prepare(
        "SELECT memory_id, content_hash, embedding FROM aflyx_memory_hash WHERE model = ?1",
    )?;
    let rows = stmt.query_map(params![model], |r| {
        Ok((
            r.get::<_, String>(0)?,
            VectorCacheEntry {
                content_hash: r.get(1)?,
                embedding: r.get(2)?,
            },
        ))
    })?;
    let mut map = BTreeMap::new();
    for row in rows {
        let (id, entry) = row?;
        map.insert(id, entry);
    }
    Ok(map)
}

/// Búsqueda híbrida: candidatos léxicos reales de FTS5 + similitud semántica
/// (embedding suministrado o fallback determinista `hash-v1`), con fusión
/// ponderada configurable y desglose de scores para UI/API.
pub fn search_memories_hybrid(
    db: &Database,
    query: &str,
    scope: Option<&str>,
    scope_id: Option<&str>,
    limit: u32,
    query_embedding: Option<(&str, &[f32])>,
    weights: HybridWeights,
) -> Result<Vec<HybridHit>> {
    if query.len() > MAX_QUERY || query.contains('\0') {
        return Err(error::invalid(format!(
            "search query exceeds {MAX_QUERY} bytes"
        )));
    }
    if let Some(scope) = scope {
        validate_label(scope, "scope", 64)?;
    }
    if let Some(scope_id) = scope_id {
        validate_label(scope_id, "scope_id", 200)?;
    }
    let (semantic_weight, lexical_weight) = weights.normalized().map_err(error::invalid)?;
    let (model, fallback, query_vector) = match query_embedding {
        Some((model, values)) => {
            validate_model(model)?;
            (
                model.to_string(),
                model == FALLBACK_MODEL,
                vector::validate_vector(values).map_err(error::invalid)?,
            )
        }
        None => (
            FALLBACK_MODEL.to_string(),
            true,
            vector::fallback_embedding(query),
        ),
    };
    let limit = limit.clamp(1, 200) as usize;
    let lexical_hits = if query.trim().is_empty() {
        Vec::new()
    } else {
        search_memories(db, query, scope, scope_id, (limit * 4).min(500) as u32)?
    };
    let lexical_scores: BTreeMap<String, f32> = {
        let total = lexical_hits.len().max(1) as f32;
        lexical_hits
            .iter()
            .enumerate()
            .map(|(rank, memory)| (memory.id.clone(), 1.0 - (rank as f32 / total) * 0.5))
            .collect()
    };
    let (mut candidates, cache) = db.with(|c| {
        let candidates = load_active_for_search(c, scope, scope_id, 2_000)?;
        let cache = load_vector_cache(c, &model)?;
        Ok((candidates, cache))
    })?;
    let mut known: BTreeSet<String> = candidates.iter().map(|m| m.id.clone()).collect();
    for memory in lexical_hits {
        if known.insert(memory.id.clone()) {
            candidates.push(memory);
        }
    }
    let mut hits = Vec::new();
    for memory in candidates {
        let current_hash = content_hash(&memory.content);
        let embedding = cache
            .get(&memory.id)
            .filter(|entry| entry.content_hash == current_hash)
            .map(|entry| vector::decode_vector(&entry.embedding))
            .transpose()
            .map_err(error::invalid)?;
        let embedding = match embedding {
            Some(vector) => Some(vector),
            None if model == FALLBACK_MODEL => Some(vector::fallback_embedding(&memory.content)),
            None => None,
        };
        let semantic_score = embedding
            .as_deref()
            .map(|embedding| vector::cosine(&query_vector, embedding).max(0.0))
            .unwrap_or(0.0);
        let lexical_score = lexical_scores.get(&memory.id).copied().unwrap_or(0.0);
        let score = semantic_score * semantic_weight + lexical_score * lexical_weight;
        if score <= 0.0 {
            continue;
        }
        hits.push(HybridHit {
            memory,
            score,
            lexical_score,
            semantic_score,
            model: model.clone(),
            fallback,
        });
    }
    hits.sort_by(|left, right| {
        right
            .score
            .partial_cmp(&left.score)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| right.memory.time_created.cmp(&left.memory.time_created))
            .then_with(|| left.memory.id.cmp(&right.memory.id))
    });
    hits.truncate(limit);
    Ok(hits)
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

    #[test]
    fn hybrid_combines_fts5_and_weighted_vectors_with_breakdown() {
        let db = Database::memory().unwrap();
        let lexical = remember(
            &db,
            "project",
            "p1",
            "fact",
            "rust compiler notes",
            "user",
            1.0,
            None,
        )
        .unwrap();
        let semantic = remember(
            &db,
            "project",
            "p1",
            "fact",
            "notas de despliegue",
            "user",
            1.0,
            None,
        )
        .unwrap();
        let model = "test-embed";
        store_embedding(&db, &lexical.id, model, &[1.0, 0.0]).unwrap();
        store_embedding(&db, &semantic.id, model, &[0.0, 1.0]).unwrap();
        assert_eq!(
            get_embedding(&db, &lexical.id, model)
                .unwrap()
                .unwrap()
                .len(),
            2
        );
        assert!(
            get_embedding(&db, &lexical.id, "other-model")
                .unwrap()
                .is_none()
        );

        let query_vector = [0.0f32, 1.0];
        let semantic_first = search_memories_hybrid(
            &db,
            "rust",
            Some("project"),
            Some("p1"),
            10,
            Some((model, &query_vector)),
            HybridWeights {
                semantic: 0.8,
                lexical: 0.2,
            },
        )
        .unwrap();
        assert_eq!(semantic_first[0].memory.id, semantic.id);
        assert_eq!(semantic_first[0].semantic_score, 1.0);
        assert_eq!(semantic_first[0].lexical_score, 0.0);
        let lexical_hit = semantic_first
            .iter()
            .find(|hit| hit.memory.id == lexical.id)
            .unwrap();
        assert_eq!(lexical_hit.lexical_score, 1.0);
        assert_eq!(lexical_hit.semantic_score, 0.0);
        assert!(!semantic_first[0].fallback);

        let lexical_first = search_memories_hybrid(
            &db,
            "rust",
            Some("project"),
            Some("p1"),
            10,
            Some((model, &query_vector)),
            HybridWeights {
                semantic: 0.2,
                lexical: 0.8,
            },
        )
        .unwrap();
        assert_eq!(lexical_first[0].memory.id, lexical.id);
        assert!(lexical_first[0].score > lexical_first[1].score);

        // Sin embedding externo: fallback determinista explícito y real.
        let fallback = search_memories_hybrid(
            &db,
            "rust compiler",
            Some("project"),
            Some("p1"),
            10,
            None,
            HybridWeights::default(),
        )
        .unwrap();
        assert!(!fallback.is_empty());
        assert!(
            fallback
                .iter()
                .all(|hit| hit.fallback && hit.model == FALLBACK_MODEL)
        );
        assert_eq!(fallback[0].memory.id, lexical.id);
        assert!(fallback[0].lexical_score > 0.0);

        // Caché obsoleta (hash no coincide) no se usa como vector válido.
        db.with(|c| {
            c.execute(
                "UPDATE aflyx_memory_hash SET content_hash = 'stale' WHERE memory_id = ?1 AND model = ?2",
                params![semantic.id, model],
            )
        })
        .unwrap();
        assert!(get_embedding(&db, &semantic.id, model).unwrap().is_none());
        let stale = search_memories_hybrid(
            &db,
            "rust",
            Some("project"),
            Some("p1"),
            10,
            Some((model, &query_vector)),
            HybridWeights {
                semantic: 1.0,
                lexical: 0.0,
            },
        )
        .unwrap();
        assert!(stale.iter().all(|hit| hit.memory.id != semantic.id));
        assert!(store_embedding(&db, &lexical.id, "../bad", &[1.0]).is_err());
        assert!(store_embedding(&db, "missing", model, &[1.0]).is_err());
        assert!(store_embedding(&db, &lexical.id, model, &[0.0, 0.0]).is_err());
    }
}
