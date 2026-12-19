//! Persistencia de historial 2.0: versiones de workflow, ejecuciones por nodo,
//! aprobaciones ligadas a revisión, checkpoints reanudables, webhooks y eventos.

use std::path::PathBuf;

use aflyx_storage::Database;
use anyhow::Result;
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::error;
use crate::spec::{Trigger, WorkflowSpec};
use crate::workflows::{Workflow, list_workflows};

const NODE_RUN_COLS: &str = "id, run_id, workflow_id, node_id, node_path, node_kind, status, \
    attempt, input_json, output_json, error, started_at, finished_at, elapsed_ms";
const APPROVAL_COLS: &str = "id, workflow_id, run_id, revision, node_id, node_path, message, \
    risk, status, reason, requested_at, decided_at, decided_by";
const VERSION_COLS: &str = "id, workflow_id, revision, spec, graph_json, spec_hash, created_at";

fn now() -> i64 {
    aflyx_schema::id::now_ms() as i64
}

fn json_text(value: Option<&Value>) -> Option<String> {
    value.and_then(|v| serde_json::to_string(v).ok())
}

// ---------------------------------------------------------------------------
// Versiones
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkflowVersion {
    pub id: String,
    pub workflow_id: String,
    pub revision: i64,
    pub spec: String,
    pub graph_json: String,
    pub spec_hash: String,
    pub created_at: i64,
}

fn version_from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<WorkflowVersion> {
    Ok(WorkflowVersion {
        id: row.get(0)?,
        workflow_id: row.get(1)?,
        revision: row.get(2)?,
        spec: row.get(3)?,
        graph_json: row.get(4)?,
        spec_hash: row.get(5)?,
        created_at: row.get(6)?,
    })
}

pub(crate) fn insert_version_tx(
    c: &Connection,
    workflow_id: &str,
    revision: i64,
    spec: &str,
    secret_refs: &str,
    graph_json: &str,
    created_at: i64,
) -> rusqlite::Result<()> {
    let id = aflyx_schema::id::ascending("wfv");
    c.execute(
        "INSERT INTO aflyx_workflow_version \
         (id, workflow_id, revision, spec, secret_refs, graph_json, spec_hash, created_at) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        params![
            id,
            workflow_id,
            revision,
            spec,
            secret_refs,
            graph_json,
            crate::workflows::spec_hash(spec),
            created_at
        ],
    )?;
    Ok(())
}

pub fn list_workflow_versions(
    db: &Database,
    workflow_id: &str,
    limit: u32,
) -> Result<Vec<WorkflowVersion>> {
    let limit = limit.clamp(1, 200) as i64;
    db.with(|c| {
        let mut stmt = c.prepare(&format!(
            "SELECT {VERSION_COLS} FROM aflyx_workflow_version \
             WHERE workflow_id = ?1 ORDER BY revision DESC LIMIT ?2"
        ))?;
        let rows = stmt.query_map(params![workflow_id, limit], version_from_row)?;
        rows.collect::<rusqlite::Result<Vec<_>>>()
    })
    .map_err(Into::into)
}

pub fn get_workflow_version(
    db: &Database,
    workflow_id: &str,
    revision: i64,
) -> Result<Option<WorkflowVersion>> {
    db.with(|c| {
        c.query_row(
            &format!(
                "SELECT {VERSION_COLS} FROM aflyx_workflow_version \
                 WHERE workflow_id = ?1 AND revision = ?2"
            ),
            params![workflow_id, revision],
            version_from_row,
        )
        .optional()
    })
    .map_err(Into::into)
}

/// Diff de líneas entre dos revisiones (LCS acotado; si excede el presupuesto,
/// devuelve un diff de reemplazo completo explícito).
pub fn version_diff(db: &Database, workflow_id: &str, from: i64, to: i64) -> Result<Option<Value>> {
    let Some(left) = get_workflow_version(db, workflow_id, from)? else {
        return Ok(None);
    };
    let Some(right) = get_workflow_version(db, workflow_id, to)? else {
        return Ok(None);
    };
    let left_lines: Vec<&str> = left.spec.lines().collect();
    let right_lines: Vec<&str> = right.spec.lines().collect();
    if left_lines.len().saturating_mul(right_lines.len()) > 4_000_000 {
        let removed: Vec<&str> = left_lines.iter().map(|line| *line).collect();
        let added: Vec<&str> = right_lines.iter().map(|line| *line).collect();
        return Ok(Some(serde_json::json!({
            "from": from, "to": to, "truncated": true,
            "removed": removed, "added": added
        })));
    }
    let (n, m) = (left_lines.len(), right_lines.len());
    let mut table = vec![vec![0u32; m + 1]; n + 1];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            table[i][j] = if left_lines[i] == right_lines[j] {
                table[i + 1][j + 1] + 1
            } else {
                table[i + 1][j].max(table[i][j + 1])
            };
        }
    }
    let mut lines = Vec::new();
    let (mut i, mut j) = (0usize, 0usize);
    while i < n || j < m {
        if i < n && j < m && left_lines[i] == right_lines[j] {
            lines.push(format!(" {}", left_lines[i]));
            i += 1;
            j += 1;
        } else if j < m && (i == n || table[i][j + 1] >= table[i + 1][j]) {
            lines.push(format!("+{}", right_lines[j]));
            j += 1;
        } else {
            lines.push(format!("-{}", left_lines[i]));
            i += 1;
        }
    }
    Ok(Some(serde_json::json!({
        "from": from, "to": to, "truncated": false, "lines": lines
    })))
}

// ---------------------------------------------------------------------------
// Ejecuciones por nodo
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NodeRun {
    pub id: String,
    pub run_id: String,
    pub workflow_id: String,
    pub node_id: String,
    pub node_path: String,
    pub node_kind: String,
    pub status: String,
    pub attempt: i64,
    pub input_json: Option<String>,
    pub output_json: Option<String>,
    pub error: Option<String>,
    pub started_at: i64,
    pub finished_at: Option<i64>,
    pub elapsed_ms: Option<i64>,
}

fn node_run_from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<NodeRun> {
    Ok(NodeRun {
        id: row.get(0)?,
        run_id: row.get(1)?,
        workflow_id: row.get(2)?,
        node_id: row.get(3)?,
        node_path: row.get(4)?,
        node_kind: row.get(5)?,
        status: row.get(6)?,
        attempt: row.get(7)?,
        input_json: row.get(8)?,
        output_json: row.get(9)?,
        error: row.get(10)?,
        started_at: row.get(11)?,
        finished_at: row.get(12)?,
        elapsed_ms: row.get(13)?,
    })
}

/// Registra el inicio de un intento de nodo. `node_path` incluye el nodo y la
/// iteración (p.ej. `loop[2]/node`) para que loops anidados no colisionen.
pub fn begin_node_run(
    db: &Database,
    run_id: &str,
    workflow_id: &str,
    node_id: &str,
    node_path: &str,
    node_kind: &str,
    attempt: u32,
    input: Option<&Value>,
) -> Result<String> {
    let ts = now();
    let id = aflyx_schema::id::ascending("nrun");
    let input_json = json_text(input);
    db.immediate(|c| {
        c.execute(
            "INSERT INTO aflyx_workflow_node_run \
             (id, run_id, workflow_id, node_id, node_path, node_kind, status, attempt, input_json, output_json, error, started_at, finished_at, elapsed_ms) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'running', ?7, ?8, NULL, NULL, ?9, NULL, NULL) \
             ON CONFLICT(run_id, node_path) DO UPDATE SET \
               node_kind = excluded.node_kind, status = 'running', attempt = excluded.attempt, \
               input_json = excluded.input_json, output_json = NULL, error = NULL, \
               started_at = excluded.started_at, finished_at = NULL, elapsed_ms = NULL",
            params![
                id,
                run_id,
                workflow_id,
                node_id,
                node_path,
                node_kind,
                attempt as i64,
                input_json,
                ts
            ],
        )?;
        let stored: String = c.query_row(
            "SELECT id FROM aflyx_workflow_node_run WHERE run_id = ?1 AND node_path = ?2",
            params![run_id, node_path],
            |r| r.get(0),
        )?;
        Ok(stored)
    })
}

pub fn finish_node_run(
    db: &Database,
    run_id: &str,
    node_path: &str,
    status: &str,
    output: Option<&Value>,
    error_text: Option<&str>,
) -> Result<bool> {
    if !matches!(
        status,
        "succeeded" | "failed" | "skipped" | "cancelled" | "waiting_approval"
    ) {
        return Err(error::invalid("invalid node run status"));
    }
    let ts = now();
    let output_json = json_text(output);
    let changed = db.with(|c| {
        c.execute(
            "UPDATE aflyx_workflow_node_run \
             SET status = ?3, output_json = ?4, error = ?5, \
                 finished_at = CASE WHEN ?3 = 'waiting_approval' THEN NULL ELSE ?6 END, \
                 elapsed_ms = CASE WHEN ?3 = 'waiting_approval' THEN NULL ELSE MAX(0, (?6 - started_at)) END \
             WHERE run_id = ?1 AND node_path = ?2",
            params![run_id, node_path, status, output_json, error_text, ts],
        )
    })?;
    Ok(changed > 0)
}

pub fn list_node_runs(db: &Database, run_id: &str) -> Result<Vec<NodeRun>> {
    db.with(|c| {
        let mut stmt = c.prepare(&format!(
            "SELECT {NODE_RUN_COLS} FROM aflyx_workflow_node_run \
             WHERE run_id = ?1 ORDER BY started_at ASC, id ASC LIMIT 2000"
        ))?;
        let rows = stmt.query_map(params![run_id], node_run_from_row)?;
        rows.collect::<rusqlite::Result<Vec<_>>>()
    })
    .map_err(Into::into)
}

// ---------------------------------------------------------------------------
// Aprobaciones
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Approval {
    pub id: String,
    pub workflow_id: String,
    pub run_id: String,
    pub revision: i64,
    pub node_id: String,
    pub node_path: String,
    pub message: String,
    pub risk: String,
    pub status: String,
    pub reason: Option<String>,
    pub requested_at: i64,
    pub decided_at: Option<i64>,
    pub decided_by: Option<String>,
}

fn approval_from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<Approval> {
    Ok(Approval {
        id: row.get(0)?,
        workflow_id: row.get(1)?,
        run_id: row.get(2)?,
        revision: row.get(3)?,
        node_id: row.get(4)?,
        node_path: row.get(5)?,
        message: row.get(6)?,
        risk: row.get(7)?,
        status: row.get(8)?,
        reason: row.get(9)?,
        requested_at: row.get(10)?,
        decided_at: row.get(11)?,
        decided_by: row.get(12)?,
    })
}

/// Crea (o devuelve, si ya existe) la aprobación pendiente de un nodo. La
/// aprobación queda ligada a la revisión del workflow que se está ejecutando.
pub fn request_approval(
    db: &Database,
    workflow_id: &str,
    run_id: &str,
    revision: i64,
    node_id: &str,
    node_path: &str,
    message: &str,
    risk: &str,
) -> Result<Approval> {
    if message.trim().is_empty() || message.len() > 500 {
        return Err(error::invalid("approval message must be 1..=500 bytes"));
    }
    let ts = now();
    let id = aflyx_schema::id::ascending("apr");
    db.immediate(|c| {
        c.execute(
            "INSERT OR IGNORE INTO aflyx_approval \
             (id, workflow_id, run_id, revision, node_id, node_path, message, risk, status, requested_at) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 'pending', ?9)",
            params![
                id,
                workflow_id,
                run_id,
                revision,
                node_id,
                node_path,
                message,
                risk,
                ts
            ],
        )?;
        Ok(c.query_row(
            &format!(
                "SELECT {APPROVAL_COLS} FROM aflyx_approval WHERE run_id = ?1 AND node_path = ?2"
            ),
            params![run_id, node_path],
            approval_from_row,
        )?)
    })
    .map_err(Into::into)
}

pub fn list_approvals(
    db: &Database,
    status: Option<&str>,
    run_id: Option<&str>,
    workflow_id: Option<&str>,
    limit: u32,
) -> Result<Vec<Approval>> {
    let limit = limit.clamp(1, 500) as i64;
    db.with(|c| {
        let mut conditions = Vec::new();
        let mut values: Vec<rusqlite::types::Value> = Vec::new();
        if let Some(status) = status {
            conditions.push("status = ?".to_string());
            values.push(status.to_string().into());
        }
        if let Some(run_id) = run_id {
            conditions.push("run_id = ?".to_string());
            values.push(run_id.to_string().into());
        }
        if let Some(workflow_id) = workflow_id {
            conditions.push("workflow_id = ?".to_string());
            values.push(workflow_id.to_string().into());
        }
        let where_clause = if conditions.is_empty() {
            String::new()
        } else {
            format!(" WHERE {}", conditions.join(" AND "))
        };
        let sql = format!(
            "SELECT {APPROVAL_COLS} FROM aflyx_approval{where_clause} \
             ORDER BY requested_at DESC, id DESC LIMIT ?"
        );
        values.push(limit.into());
        let mut stmt = c.prepare(&sql)?;
        let rows = stmt.query_map(rusqlite::params_from_iter(values), approval_from_row)?;
        rows.collect::<rusqlite::Result<Vec<_>>>()
    })
    .map_err(Into::into)
}

pub fn get_approval(db: &Database, id: &str) -> Result<Option<Approval>> {
    db.with(|c| {
        c.query_row(
            &format!("SELECT {APPROVAL_COLS} FROM aflyx_approval WHERE id = ?1"),
            params![id],
            approval_from_row,
        )
        .optional()
    })
    .map_err(Into::into)
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ApprovalDecision {
    Decided(Approval),
    AlreadyDecided(Approval),
    NotFound,
}

/// Decide una aprobación pendiente de forma atómica. Si la revisión actual del
/// workflow ya no coincide con la revisión aprobada, la aprobación se invalida.
pub fn decide_approval(
    db: &Database,
    id: &str,
    approve: bool,
    reason: Option<&str>,
    decided_by: Option<&str>,
) -> Result<ApprovalDecision> {
    let ts = now();
    let status = if approve { "approved" } else { "denied" };
    db.immediate(|c| {
        let existing: Option<(String, i64, String)> = c
            .query_row(
                "SELECT status, revision, workflow_id FROM aflyx_approval WHERE id = ?1",
                params![id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?;
        let Some((current_status, revision, workflow_id)) = existing else {
            return Ok(ApprovalDecision::NotFound);
        };
        if current_status != "pending" {
            let current = c.query_row(
                &format!("SELECT {APPROVAL_COLS} FROM aflyx_approval WHERE id = ?1"),
                params![id],
                approval_from_row,
            )?;
            return Ok(ApprovalDecision::AlreadyDecided(current));
        }
        let live_revision: Option<i64> = c
            .query_row(
                "SELECT revision FROM aflyx_local_workflow WHERE id = ?1",
                params![workflow_id],
                |r| r.get(0),
            )
            .optional()?;
        if approve && live_revision != Some(revision) {
            c.execute(
                "UPDATE aflyx_approval SET status = 'cancelled', reason = 'workflow revision changed', \
                 decided_at = ?2, decided_by = ?3 WHERE id = ?1 AND status = 'pending'",
                params![id, ts, decided_by.unwrap_or("system")],
            )?;
            let current = c.query_row(
                &format!("SELECT {APPROVAL_COLS} FROM aflyx_approval WHERE id = ?1"),
                params![id],
                approval_from_row,
            )?;
            return Ok(ApprovalDecision::AlreadyDecided(current));
        }
        c.execute(
            "UPDATE aflyx_approval SET status = ?2, reason = ?3, decided_at = ?4, decided_by = ?5 \
             WHERE id = ?1 AND status = 'pending'",
            params![id, status, reason, ts, decided_by],
        )?;
        let current = c.query_row(
            &format!("SELECT {APPROVAL_COLS} FROM aflyx_approval WHERE id = ?1"),
            params![id],
            approval_from_row,
        )?;
        Ok(ApprovalDecision::Decided(current))
    })
}

/// Marca una aprobación pendiente como "cambios pedidos" con motivo, sin aprobar el run.
/// El checkpoint se descarta en la capa API: el usuario editará la spec y volverá a lanzar.
pub fn request_approval_change(
    db: &Database,
    id: &str,
    reason: Option<&str>,
    decided_by: Option<&str>,
) -> Result<ApprovalDecision> {
    let ts = now();
    db.immediate(|c| {
        let existing: Option<String> = c
            .query_row(
                "SELECT status FROM aflyx_approval WHERE id = ?1",
                params![id],
                |r| r.get(0),
            )
            .optional()?;
        let Some(current_status) = existing else {
            return Ok(ApprovalDecision::NotFound);
        };
        if current_status != "pending" {
            let current = c.query_row(
                &format!("SELECT {APPROVAL_COLS} FROM aflyx_approval WHERE id = ?1"),
                params![id],
                approval_from_row,
            )?;
            return Ok(ApprovalDecision::AlreadyDecided(current));
        }
        c.execute(
            "UPDATE aflyx_approval SET status = 'changes_requested', reason = ?2, \
             decided_at = ?3, decided_by = ?4 WHERE id = ?1 AND status = 'pending'",
            params![id, reason, ts, decided_by.unwrap_or("user")],
        )?;
        let current = c.query_row(
            &format!("SELECT {APPROVAL_COLS} FROM aflyx_approval WHERE id = ?1"),
            params![id],
            approval_from_row,
        )?;
        Ok(ApprovalDecision::Decided(current))
    })
}

pub fn cancel_pending_approvals_for_workflow(db: &Database, workflow_id: &str) -> Result<usize> {
    let ts = now();
    let changed = db.with(|c| {
        c.execute(
            "UPDATE aflyx_approval SET status = 'cancelled', reason = 'workflow updated', \
             decided_at = ?2, decided_by = 'system' \
             WHERE workflow_id = ?1 AND status = 'pending'",
            params![workflow_id, ts],
        )
    })?;
    Ok(changed)
}

pub fn expire_approvals(db: &Database, max_age_ms: i64) -> Result<usize> {
    if max_age_ms <= 0 {
        return Err(error::invalid("max age must be positive"));
    }
    let cutoff = now().saturating_sub(max_age_ms);
    let ts = now();
    let changed = db.with(|c| {
        c.execute(
            "UPDATE aflyx_approval SET status = 'expired', reason = 'expired', \
             decided_at = ?2, decided_by = 'system' \
             WHERE status = 'pending' AND requested_at <= ?1",
            params![cutoff, ts],
        )
    })?;
    Ok(changed)
}

// ---------------------------------------------------------------------------
// Checkpoints
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Checkpoint {
    pub run_id: String,
    pub workflow_id: String,
    pub revision: i64,
    pub node_id: String,
    pub node_path: String,
    pub context: Value,
    pub session_id: Option<String>,
    pub directory: String,
    pub created_at: i64,
    pub updated_at: i64,
}

fn checkpoint_from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<Checkpoint> {
    let context_json: String = row.get(5)?;
    Ok(Checkpoint {
        run_id: row.get(0)?,
        workflow_id: row.get(1)?,
        revision: row.get(2)?,
        node_id: row.get(3)?,
        node_path: row.get(4)?,
        context: serde_json::from_str(&context_json).unwrap_or(Value::Null),
        session_id: row.get(6)?,
        directory: row.get(7)?,
        created_at: row.get(8)?,
        updated_at: row.get(9)?,
    })
}

pub fn save_checkpoint(db: &Database, checkpoint: &Checkpoint) -> Result<()> {
    let context_json = serde_json::to_string(&checkpoint.context)?;
    let ts = now();
    db.immediate(|c| {
        c.execute(
            "INSERT INTO aflyx_workflow_checkpoint \
             (run_id, workflow_id, revision, node_id, node_path, context_json, session_id, directory, created_at, updated_at) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?9) \
             ON CONFLICT(run_id) DO UPDATE SET \
               workflow_id = excluded.workflow_id, revision = excluded.revision, \
               node_id = excluded.node_id, node_path = excluded.node_path, \
               context_json = excluded.context_json, session_id = excluded.session_id, \
               directory = excluded.directory, updated_at = excluded.updated_at",
            params![
                checkpoint.run_id,
                checkpoint.workflow_id,
                checkpoint.revision,
                checkpoint.node_id,
                checkpoint.node_path,
                context_json,
                checkpoint.session_id,
                checkpoint.directory,
                ts
            ],
        )?;
        Ok(())
    })?;
    Ok(())
}

pub fn get_checkpoint(db: &Database, run_id: &str) -> Result<Option<Checkpoint>> {
    db.with(|c| {
        c.query_row(
            "SELECT run_id, workflow_id, revision, node_id, node_path, context_json, session_id, directory, created_at, updated_at \
             FROM aflyx_workflow_checkpoint WHERE run_id = ?1",
            params![run_id],
            checkpoint_from_row,
        )
        .optional()
    })
    .map_err(Into::into)
}

pub fn clear_checkpoint(db: &Database, run_id: &str) -> Result<bool> {
    let changed = db.with(|c| {
        c.execute(
            "DELETE FROM aflyx_workflow_checkpoint WHERE run_id = ?1",
            params![run_id],
        )
    })?;
    Ok(changed > 0)
}

// ---------------------------------------------------------------------------
// Webhooks
// ---------------------------------------------------------------------------

fn valid_webhook_path(path: &str) -> bool {
    !path.is_empty()
        && path.len() <= 64
        && !path.starts_with('.')
        && path
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
}

pub fn hash_webhook_token(token: &str) -> String {
    use sha2::{Digest, Sha256};
    hex::encode(Sha256::digest(token.as_bytes()))
}

/// Emite/rota el token de webhook del workflow. Devuelve el token en claro una
/// sola vez; en la base solo queda su hash SHA-256 y el path declarado.
pub fn issue_webhook(db: &Database, workflow_id: &str) -> Result<Option<(String, String)>> {
    let Some(workflow) = crate::workflows::get_workflow(db, workflow_id)? else {
        return Ok(None);
    };
    let spec = WorkflowSpec::parse(&workflow.spec).map_err(error::invalid)?;
    let Trigger::Webhook { path } = spec.trigger else {
        return Err(error::invalid("workflow trigger is not webhook"));
    };
    if !valid_webhook_path(&path) {
        return Err(error::invalid("webhook path is invalid"));
    }
    let token = format!(
        "whk_{}{}",
        aflyx_schema::id::create(false, None),
        aflyx_schema::id::create(true, None)
    );
    let hash = hash_webhook_token(&token);
    let ts = now();
    db.immediate(|c| {
        c.execute(
            "INSERT INTO aflyx_workflow_webhook \
             (workflow_id, token_hash, path, created_at, last_used_at, trigger_count) \
             VALUES (?1, ?2, ?3, ?4, NULL, 0) \
             ON CONFLICT(workflow_id) DO UPDATE SET \
               token_hash = excluded.token_hash, path = excluded.path, \
               created_at = excluded.created_at, last_used_at = NULL, trigger_count = 0",
            params![workflow_id, hash, path, ts],
        )?;
        Ok(())
    })?;
    Ok(Some((token, path)))
}

/// Resuelve un token de webhook por path + hash. Devuelve el workflow que debe
/// dispararse y actualiza contadores de uso de forma atómica.
pub fn resolve_webhook(db: &Database, path: &str, token: &str) -> Result<Option<String>> {
    if !valid_webhook_path(path) || token.len() > 256 || token.is_empty() {
        return Ok(None);
    }
    let hash = hash_webhook_token(token);
    let ts = now();
    db.immediate(|c| {
        let workflow_id: Option<String> = c
            .query_row(
                "SELECT workflow_id FROM aflyx_workflow_webhook \
                 WHERE token_hash = ?1 AND path = ?2",
                params![hash, path],
                |r| r.get(0),
            )
            .optional()?;
        let Some(workflow_id) = workflow_id else {
            return Ok(None);
        };
        c.execute(
            "UPDATE aflyx_workflow_webhook SET last_used_at = ?2, trigger_count = trigger_count + 1 \
             WHERE workflow_id = ?1",
            params![workflow_id, ts],
        )?;
        Ok(Some(workflow_id))
    })
}

/// Metadatos públicos del webhook (sin token ni hash).
pub fn webhook_info(db: &Database, workflow_id: &str) -> Result<Option<Value>> {
    db.with(|c| {
        c.query_row(
            "SELECT path, created_at, last_used_at, trigger_count FROM aflyx_workflow_webhook \
             WHERE workflow_id = ?1",
            params![workflow_id],
            |r| {
                let path: String = r.get(0)?;
                let created_at: i64 = r.get(1)?;
                let last_used_at: Option<i64> = r.get(2)?;
                let trigger_count: i64 = r.get(3)?;
                Ok(serde_json::json!({
                    "workflowId": workflow_id,
                    "path": path,
                    "url": format!("/api/webhook/{path}"),
                    "createdAt": created_at,
                    "lastUsedAt": last_used_at,
                    "triggerCount": trigger_count,
                }))
            },
        )
        .optional()
    })
    .map_err(Into::into)
}

// ---------------------------------------------------------------------------
// Eventos de trigger y dispatch por evento
// ---------------------------------------------------------------------------

pub(crate) fn record_trigger_event_tx(
    c: &Connection,
    workflow_id: &str,
    kind: &str,
    fingerprint: &str,
    payload: Option<&Value>,
    fired_at: i64,
) -> rusqlite::Result<()> {
    let id = aflyx_schema::id::ascending("wte");
    let payload_json = json_text(payload);
    c.execute(
        "INSERT INTO aflyx_workflow_trigger_event \
         (id, workflow_id, kind, fingerprint, payload_json, fired_at) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![id, workflow_id, kind, fingerprint, payload_json, fired_at],
    )?;
    Ok(())
}

pub fn list_trigger_events(db: &Database, workflow_id: &str, limit: u32) -> Result<Vec<Value>> {
    let limit = limit.clamp(1, 200) as i64;
    db.with(|c| {
        let mut stmt = c.prepare(
            "SELECT id, workflow_id, kind, fingerprint, payload_json, fired_at \
             FROM aflyx_workflow_trigger_event WHERE workflow_id = ?1 \
             ORDER BY fired_at DESC, id DESC LIMIT ?2",
        )?;
        let rows = stmt.query_map(params![workflow_id, limit], |r| {
            let payload_json: Option<String> = r.get(4)?;
            Ok(serde_json::json!({
                "id": r.get::<_, String>(0)?,
                "workflowId": r.get::<_, String>(1)?,
                "kind": r.get::<_, String>(2)?,
                "fingerprint": r.get::<_, String>(3)?,
                "payload": payload_json.and_then(|s| serde_json::from_str::<Value>(&s).ok()),
                "firedAt": r.get::<_, i64>(5)?,
            }))
        })?;
        rows.collect::<rusqlite::Result<Vec<_>>>()
    })
    .map_err(Into::into)
}

/// Dispara workflows con `trigger: event` que coincidan con `topic`. Deduplica
/// por `event_id` y workflow (idempotencia de eventos SSE reenviados).
pub fn claim_event_workflows(
    db: &Database,
    topic: &str,
    event_id: Option<&str>,
    payload: &Value,
    now_ms: i64,
) -> Result<Vec<Workflow>> {
    if topic.is_empty() || topic.len() > 128 {
        return Err(error::invalid("event topic is invalid"));
    }
    let workflows = list_workflows(db)?;
    let mut triggered = Vec::new();
    for workflow in workflows {
        if !workflow.enabled || !workflow.approved {
            continue;
        }
        let Ok(spec) = WorkflowSpec::parse(&workflow.spec) else {
            continue;
        };
        let Trigger::Event { topic: wanted } = &spec.trigger else {
            continue;
        };
        if wanted != topic {
            continue;
        }
        let fingerprint = event_id
            .filter(|id| !id.is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| {
                use sha2::{Digest, Sha256};
                hex::encode(Sha256::digest(
                    serde_json::to_vec(payload).unwrap_or_default().as_slice(),
                ))
            });
        let fired = db.immediate(|c| {
            let duplicate: Option<i64> = c
                .query_row(
                    "SELECT 1 FROM aflyx_workflow_trigger_event \
                     WHERE workflow_id = ?1 AND kind = 'event' AND fingerprint = ?2 LIMIT 1",
                    params![workflow.id, fingerprint],
                    |r| r.get(0),
                )
                .optional()?;
            if duplicate.is_some() {
                return Ok(false);
            }
            record_trigger_event_tx(
                c,
                &workflow.id,
                "event",
                &fingerprint,
                Some(payload),
                now_ms,
            )?;
            Ok(true)
        })?;
        if fired {
            triggered.push(workflow);
        }
    }
    Ok(triggered)
}

/// Lista workflows habilitados/aprobados con trigger webhook (para UI y CLI).
pub fn list_webhook_workflows(db: &Database) -> Result<Vec<(Workflow, String)>> {
    let mut out = Vec::new();
    for workflow in list_workflows(db)? {
        if !workflow.enabled || !workflow.approved {
            continue;
        }
        let Ok(spec) = WorkflowSpec::parse(&workflow.spec) else {
            continue;
        };
        if let Trigger::Webhook { path } = &spec.trigger {
            out.push((workflow, path.clone()));
        }
    }
    Ok(out)
}

/// Archiva los ficheros de una carpeta drop_folder que participaron en una
/// ejecución exitosa. Devuelve los nombres archivados; nunca sale del workspace.
pub fn archive_drop_files(
    workspace: &str,
    workflow_id: &str,
    folder_rel: &std::path::Path,
    file_names: &[String],
) -> Result<Vec<String>> {
    let root = aflyx_sandbox::confinement::canonical_workspace(std::path::Path::new(workspace))
        .map_err(|e| error::invalid(format!("workspace: {e}")))?;
    let folder = aflyx_sandbox::confinement::resolve_from_canonical(&root, folder_rel)
        .map_err(|e| error::invalid(format!("drop folder: {e}")))?;
    let folder_meta = std::fs::symlink_metadata(&folder)
        .map_err(|e| error::invalid(format!("drop folder: {e}")))?;
    if folder_meta.file_type().is_symlink() || !folder_meta.is_dir() {
        return Err(error::invalid("drop folder must be a real directory"));
    }
    let archive_rel: PathBuf = PathBuf::from(".aflyx/drop-archive").join(workflow_id);
    let archive_dir = aflyx_sandbox::confinement::resolve_from_canonical(&root, &archive_rel)
        .map_err(|e| error::invalid(format!("archive dir: {e}")))?;
    std::fs::create_dir_all(&archive_dir)
        .map_err(|e| error::invalid(format!("archive dir: {e}")))?;
    let mut archived = Vec::new();
    let stamp = aflyx_schema::id::now_ms();
    for name in file_names {
        if name.is_empty()
            || name.contains('/')
            || name.contains('\\')
            || name == "."
            || name == ".."
            || name.contains('\0')
        {
            continue;
        }
        let from = folder.join(name);
        let metadata = match std::fs::symlink_metadata(&from) {
            Ok(metadata) => metadata,
            Err(_) => continue,
        };
        if metadata.file_type().is_symlink() || !metadata.is_file() {
            continue;
        }
        let target_name = format!("{stamp}-{}", aflyx_schema::id::create(false, None));
        let target = archive_dir.join(target_name);
        std::fs::rename(&from, &target)
            .map_err(|e| error::invalid(format!("archive {name}: {e}")))?;
        archived.push(name.clone());
    }
    Ok(archived)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const SPEC: &str = r#"
name: demo
trigger: { type: manual }
actions:
  - kind: delay
    milliseconds: 1
"#;

    fn setup() -> (Database, String, String) {
        let db = Database::memory().unwrap();
        let wf = crate::workflows::create_workflow(&db, SPEC, true, "").unwrap();
        let run = crate::workflows::start_run(&db, &wf.id).unwrap();
        (db, wf.id, run)
    }

    #[test]
    fn drop_files_are_archived_confined_once() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("inbox")).unwrap();
        std::fs::write(dir.path().join("inbox/a.txt"), "uno").unwrap();
        let moved = archive_drop_files(
            dir.path().to_str().unwrap(),
            "wf-test",
            std::path::Path::new("inbox"),
            &["a.txt".to_string(), "../escape".to_string()],
        )
        .unwrap();
        assert_eq!(moved, vec!["a.txt".to_string()]);
        assert!(!dir.path().join("inbox/a.txt").exists());
        let archive = dir.path().join(".aflyx/drop-archive/wf-test");
        assert_eq!(std::fs::read_dir(archive).unwrap().count(), 1);
        assert_eq!(
            archive_drop_files(
                dir.path().to_str().unwrap(),
                "wf-test",
                std::path::Path::new("inbox"),
                &[]
            )
            .unwrap()
            .len(),
            0
        );
    }

    #[test]
    fn versions_are_append_only_and_restorable() {
        let db = Database::memory().unwrap();
        let wf = crate::workflows::create_workflow(&db, SPEC, true, "").unwrap();
        assert_eq!(wf.revision, 1);
        let versions = list_workflow_versions(&db, &wf.id, 10).unwrap();
        assert_eq!(versions.len(), 1);
        assert_eq!(versions[0].revision, 1);
        assert_eq!(versions[0].spec_hash.len(), 64);

        let changed = SPEC.replace("milliseconds: 1", "milliseconds: 2");
        assert!(crate::workflows::update_workflow_spec(&db, &wf.id, &changed).unwrap());
        let current = crate::workflows::get_workflow(&db, &wf.id)
            .unwrap()
            .unwrap();
        assert_eq!(current.revision, 2);
        assert!(!current.approved);
        assert_eq!(current.approved_revision, 0);
        let diff = version_diff(&db, &wf.id, 1, 2).unwrap().unwrap();
        assert!(
            diff["lines"]
                .as_array()
                .unwrap()
                .iter()
                .any(|line| line.as_str() == Some("-    milliseconds: 1"))
        );

        let restored = crate::workflows::restore_workflow_version(&db, &wf.id, 1)
            .unwrap()
            .unwrap();
        assert_eq!(restored.revision, 3);
        assert!(restored.spec.contains("milliseconds: 1"));
        assert_eq!(list_workflow_versions(&db, &wf.id, 10).unwrap().len(), 3);
    }

    #[test]
    fn node_runs_are_idempotent_per_path_and_attempts_update() {
        let (db, workflow_id, run_id) = setup();
        let first = begin_node_run(
            &db,
            &run_id,
            &workflow_id,
            "n1",
            "n1",
            "action",
            1,
            Some(&json!({"x": 1})),
        )
        .unwrap();
        finish_node_run(&db, &run_id, "n1", "failed", None, Some("boom")).unwrap();
        let second = begin_node_run(
            &db,
            &run_id,
            &workflow_id,
            "n1",
            "n1",
            "action",
            2,
            Some(&json!({"x": 2})),
        )
        .unwrap();
        assert_eq!(first, second);
        finish_node_run(
            &db,
            &run_id,
            "n1",
            "succeeded",
            Some(&json!({"ok": true})),
            None,
        )
        .unwrap();
        let runs = list_node_runs(&db, &run_id).unwrap();
        assert_eq!(runs.len(), 1);
        assert_eq!(runs[0].attempt, 2);
        assert_eq!(runs[0].status, "succeeded");
        assert!(runs[0].elapsed_ms.is_some());
        assert!(finish_node_run(&db, &run_id, "n1", "bogus", None, None).is_err());
    }

    #[test]
    fn approvals_are_atomic_revision_bound_and_expire() {
        let (db, workflow_id, run_id) = setup();
        let wf = crate::workflows::get_workflow(&db, &workflow_id)
            .unwrap()
            .unwrap();
        let approval = request_approval(
            &db,
            &workflow_id,
            &run_id,
            wf.revision,
            "gate",
            "gate",
            "¿Publicar?",
            "high",
        )
        .unwrap();
        assert_eq!(approval.status, "pending");
        let again = request_approval(
            &db,
            &workflow_id,
            &run_id,
            wf.revision,
            "gate",
            "gate",
            "¿Publicar?",
            "high",
        )
        .unwrap();
        assert_eq!(approval.id, again.id);

        let decided = decide_approval(&db, &approval.id, true, Some("ok"), Some("tester")).unwrap();
        let ApprovalDecision::Decided(decided) = decided else {
            panic!("expected decided");
        };
        assert_eq!(decided.status, "approved");
        assert_eq!(decided.decided_by.as_deref(), Some("tester"));
        let repeat = decide_approval(&db, &approval.id, false, None, None).unwrap();
        assert!(matches!(repeat, ApprovalDecision::AlreadyDecided(_)));

        // Revisión nueva: la aprobación pendiente antigua ya no es válida.
        crate::workflows::update_workflow_spec(
            &db,
            &workflow_id,
            &SPEC.replace("milliseconds: 1", "milliseconds: 5"),
        )
        .unwrap();
        let run2 = crate::workflows::start_run(&db, &workflow_id).unwrap();
        let wf2 = crate::workflows::get_workflow(&db, &workflow_id)
            .unwrap()
            .unwrap();
        let pending = request_approval(
            &db,
            &workflow_id,
            &run2,
            wf2.revision - 1,
            "gate",
            "gate",
            "otra",
            "normal",
        )
        .unwrap();
        let invalid = decide_approval(&db, &pending.id, true, None, None).unwrap();
        let ApprovalDecision::AlreadyDecided(cancelled) = invalid else {
            panic!("expected cancelled");
        };
        assert_eq!(cancelled.status, "cancelled");

        let pending2 = request_approval(
            &db,
            &workflow_id,
            &run2,
            wf2.revision,
            "gate2",
            "gate2",
            "otra2",
            "normal",
        )
        .unwrap();
        // La expiración se mide en milisegundos: asegurar que la aprobación tiene edad real.
        std::thread::sleep(std::time::Duration::from_millis(3));
        assert_eq!(expire_approvals(&db, 1).unwrap(), 1);
        let expired = get_approval(&db, &pending2.id).unwrap().unwrap();
        assert_eq!(expired.status, "expired");
    }

    #[test]
    fn checkpoint_roundtrip_and_clear() {
        let (db, workflow_id, run_id) = setup();
        let checkpoint = Checkpoint {
            run_id: run_id.clone(),
            workflow_id: workflow_id.clone(),
            revision: 1,
            node_id: "gate".into(),
            node_path: "gate".into(),
            context: json!({"json": {"a": 1}, "nodes": {}}),
            session_id: Some("ses_1".into()),
            directory: "/tmp/ws".into(),
            created_at: 0,
            updated_at: 0,
        };
        save_checkpoint(&db, &checkpoint).unwrap();
        let loaded = get_checkpoint(&db, &run_id).unwrap().unwrap();
        assert_eq!(loaded.context, checkpoint.context);
        assert_eq!(loaded.node_id, "gate");
        assert!(clear_checkpoint(&db, &run_id).unwrap());
        assert!(get_checkpoint(&db, &run_id).unwrap().is_none());
    }

    #[test]
    fn webhook_tokens_are_hashed_and_rotated() {
        let db = Database::memory().unwrap();
        let spec = r#"
name: hook
trigger: { type: webhook, path: deploy }
actions:
  - kind: delay
    milliseconds: 1
"#;
        let wf = crate::workflows::create_workflow(&db, spec, true, "").unwrap();
        let (token, path) = issue_webhook(&db, &wf.id).unwrap().unwrap();
        assert_eq!(path, "deploy");
        assert!(!token.is_empty());
        let stored: String = db
            .with(|c| {
                c.query_row(
                    "SELECT token_hash FROM aflyx_workflow_webhook WHERE workflow_id = ?1",
                    params![wf.id],
                    |r| r.get(0),
                )
            })
            .unwrap();
        assert_ne!(stored, token);
        assert_eq!(stored, hash_webhook_token(&token));
        assert_eq!(
            resolve_webhook(&db, "deploy", &token).unwrap().as_deref(),
            Some(wf.id.as_str())
        );
        assert!(resolve_webhook(&db, "other", &token).unwrap().is_none());
        assert!(resolve_webhook(&db, "deploy", "wrong").unwrap().is_none());
        assert!(issue_webhook(&db, &wf.id).unwrap().is_some());
        assert!(resolve_webhook(&db, "deploy", &token).unwrap().is_none());
        assert!(matches!(
            decide_approval(&db, "missing", true, None, None).unwrap(),
            ApprovalDecision::NotFound
        ));
    }

    #[test]
    fn event_claims_are_deduplicated_per_workflow() {
        let db = Database::memory().unwrap();
        let spec = r#"
name: event
trigger: { type: event, topic: session.done }
actions:
  - kind: delay
    milliseconds: 1
"#;
        let wf = crate::workflows::create_workflow(&db, spec, true, "").unwrap();
        assert!(crate::workflows::approve_workflow(&db, &wf.id, true).unwrap());
        let first = claim_event_workflows(
            &db,
            "session.done",
            Some("evt-1"),
            &json!({"session": "s1"}),
            1_000,
        )
        .unwrap();
        assert_eq!(first.len(), 1);
        let duplicate = claim_event_workflows(
            &db,
            "session.done",
            Some("evt-1"),
            &json!({"session": "s1"}),
            2_000,
        )
        .unwrap();
        assert!(duplicate.is_empty());
        let other = claim_event_workflows(
            &db,
            "session.done",
            Some("evt-2"),
            &json!({"session": "s2"}),
            3_000,
        )
        .unwrap();
        assert_eq!(other.len(), 1);
        let events = list_trigger_events(&db, &wf.id, 10).unwrap();
        assert_eq!(events.len(), 2);
    }
}
