//! Native security policy endpoint: exposes sandbox policy, detected isolation backends
//! and the vendor configuration policy statements (without duplicating permission logic).

use std::collections::{BTreeSet, HashMap};
use std::path::PathBuf;
use std::sync::Arc;

use aflyx_sandbox::{SandboxConfig, canonical_workspace, detect_capabilities};
use axum::Json;
use axum::body::Bytes;
use axum::extract::{Query, State};
use axum::http::StatusCode;
use axum::http::header::{CONTENT_DISPOSITION, CONTENT_TYPE};
use axum::response::{IntoResponse, Response};
use axum::routing::{MethodRouter, get, post};
use rusqlite::types::Value as SqlValue;
use serde_json::{Value, json};

use crate::app::App;

fn ok(data: serde_json::Value) -> Response {
    (StatusCode::OK, Json(json!({ "data": data }))).into_response()
}

fn error(status: StatusCode, message: &str) -> Response {
    (
        status,
        Json(json!({ "error": { "code": status.as_u16(), "message": message } })),
    )
        .into_response()
}

pub(crate) fn routes() -> Vec<(&'static str, MethodRouter<Arc<App>>)> {
    vec![
        ("/api/security/policy", get(policy)),
        ("/api/security/policy/preview", post(policy_preview)),
        ("/api/security/policy/update", post(policy_update)),
        ("/api/security/policy/audit", get(policy_audit_list)),
        (
            "/api/security/policy/audit/export",
            get(policy_audit_export),
        ),
        ("/api/security/policy/audit/prune", post(policy_audit_prune)),
    ]
}

async fn policy(
    State(app): State<Arc<App>>,
    Query(query): Query<HashMap<String, String>>,
) -> Response {
    let raw_directory = query
        .get("directory")
        .cloned()
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| app.meta.cwd.clone());
    let root = match canonical_workspace(&PathBuf::from(&raw_directory)) {
        Ok(root) => root,
        Err(err) => return error(StatusCode::BAD_REQUEST, &err.to_string()),
    };
    let (config, policy_path) = match SandboxConfig::load(&root) {
        Ok(config) => config,
        Err(err) => return error(StatusCode::BAD_REQUEST, &err.to_string()),
    };
    let capabilities = detect_capabilities();
    let (statements, config_warning) = match aflyx_config::load::load_directory(&root) {
        Ok(entries) => (aflyx_config::policy::statements(&entries), None),
        Err(error) => (Vec::new(), Some(error.to_string())),
    };
    let integrity_sha256 = config.integrity_sha256.clone();
    let integrity_valid = config.verify_integrity().is_ok();
    let signed = !config.integrity_sha256.is_empty();

    ok(json!({
        "directory": root.to_string_lossy(),
        "policyFile": policy_path.map(|p| p.to_string_lossy().into_owned()),
        "sandbox": config,
        "integritySha256": integrity_sha256,
        "integrityValid": integrity_valid,
        "signed": signed,
        "capabilities": capabilities,
        "auditLatest": audit_rows(&app, &AuditFilter {
            directory: Some(root.to_string_lossy().into_owned()),
            ..AuditFilter::default()
        }, 5, 0).unwrap_or_default(),
        "vendorPolicy": {
            "source": "aflyx-config",
            "statements": statements,
            "warning": config_warning,
        }
    }))
}

const AUDIT_COLUMNS: &str = "id, directory, path, actor, action, source, before_json, after_json, diff_json, integrity_before, integrity_after, created_at";

#[derive(Debug, Clone, Default)]
struct AuditFilter {
    directory: Option<String>,
    actor: Option<String>,
    action: Option<String>,
    from_ms: Option<i64>,
    to_ms: Option<i64>,
    q: Option<String>,
}

fn audit_where(filter: &AuditFilter) -> (String, Vec<SqlValue>) {
    let mut clauses: Vec<String> = Vec::new();
    let mut values: Vec<SqlValue> = Vec::new();
    let mut next = 1usize;
    let mut push = |clause: String,
                    value: SqlValue,
                    clauses: &mut Vec<String>,
                    values: &mut Vec<SqlValue>,
                    next: &mut usize| {
        clauses.push(clause.replace("?", &format!("?{next}")));
        values.push(value);
        *next += 1;
    };
    if let Some(directory) = &filter.directory {
        push(
            "directory = ?".to_string(),
            SqlValue::Text(directory.clone()),
            &mut clauses,
            &mut values,
            &mut next,
        );
    }
    if let Some(actor) = &filter.actor {
        push(
            "actor = ?".to_string(),
            SqlValue::Text(actor.clone()),
            &mut clauses,
            &mut values,
            &mut next,
        );
    }
    if let Some(action) = &filter.action {
        push(
            "action = ?".to_string(),
            SqlValue::Text(action.clone()),
            &mut clauses,
            &mut values,
            &mut next,
        );
    }
    if let Some(from) = filter.from_ms {
        push(
            "created_at >= ?".to_string(),
            SqlValue::Integer(from),
            &mut clauses,
            &mut values,
            &mut next,
        );
    }
    if let Some(to) = filter.to_ms {
        push(
            "created_at <= ?".to_string(),
            SqlValue::Integer(to),
            &mut clauses,
            &mut values,
            &mut next,
        );
    }
    if let Some(q) = &filter.q {
        let pattern = format!("%{}%", q.replace('%', "\\%").replace('_', "\\_"));
        let idx = next;
        clauses.push(format!(
            "(actor LIKE ?{idx} ESCAPE '\\' OR action LIKE ?{idx} ESCAPE '\\' OR path LIKE ?{idx} ESCAPE '\\' OR source LIKE ?{idx} ESCAPE '\\')"
        ));
        values.push(SqlValue::Text(pattern));
    }
    let clause = if clauses.is_empty() {
        String::new()
    } else {
        format!(" WHERE {}", clauses.join(" AND "))
    };
    (clause, values)
}

fn parse_json_text(raw: Option<String>) -> Value {
    match raw {
        Some(text) => serde_json::from_str(&text).unwrap_or(Value::String(text)),
        None => Value::Null,
    }
}

fn audit_row(row: &rusqlite::Row<'_>) -> Result<Value, rusqlite::Error> {
    Ok(json!({
        "id": row.get::<_, i64>(0)?,
        "directory": row.get::<_, String>(1)?,
        "path": row.get::<_, String>(2)?,
        "actor": row.get::<_, String>(3)?,
        "action": row.get::<_, String>(4)?,
        "source": row.get::<_, String>(5)?,
        "before": parse_json_text(row.get::<_, Option<String>>(6)?),
        "after": parse_json_text(row.get::<_, Option<String>>(7)?),
        "diff": parse_json_text(Some(row.get::<_, String>(8)?)),
        "integrityBefore": row.get::<_, String>(9)?,
        "integrityAfter": row.get::<_, String>(10)?,
        "createdAt": row.get::<_, i64>(11)?,
    }))
}

fn audit_rows(
    app: &App,
    filter: &AuditFilter,
    limit: usize,
    offset: usize,
) -> Result<Vec<Value>, String> {
    let (where_clause, mut values) = audit_where(filter);
    values.push(SqlValue::Integer(limit as i64));
    values.push(SqlValue::Integer(offset as i64));
    let sql = format!(
        "SELECT {AUDIT_COLUMNS} FROM aflyx_policy_audit{where_clause} ORDER BY id DESC LIMIT ?{} OFFSET ?{}",
        values.len() - 1,
        values.len()
    );
    app.db
        .with(|conn| {
            let mut stmt = conn.prepare(&sql)?;
            let mapped = stmt.query_map(rusqlite::params_from_iter(values.iter()), audit_row)?;
            let mut rows = Vec::new();
            for row in mapped {
                rows.push(row?);
            }
            Ok(rows)
        })
        .map_err(|error| error.to_string())
}

fn audit_count(app: &App, filter: &AuditFilter) -> Result<i64, String> {
    let (where_clause, values) = audit_where(filter);
    let sql = format!("SELECT COUNT(*) FROM aflyx_policy_audit{where_clause}");
    app.db
        .with(|conn| {
            conn.query_row(&sql, rusqlite::params_from_iter(values.iter()), |row| {
                row.get::<_, i64>(0)
            })
        })
        .map_err(|error| error.to_string())
}

fn insert_audit(
    app: &App,
    directory: &str,
    path: &str,
    actor: &str,
    action: &str,
    source: &str,
    before: Option<&Value>,
    after: Option<&Value>,
    diff: &Value,
    integrity_before: &str,
    integrity_after: &str,
) -> Result<i64, String> {
    let encode = |value: Option<&Value>| -> Option<String> {
        value.map(|v| serde_json::to_string(v).unwrap_or_else(|_| "null".to_string()))
    };
    let before_text = encode(before);
    let after_text = encode(after);
    let diff_text = serde_json::to_string(diff).unwrap_or_else(|_| "[]".to_string());
    let created_at = aflyx_storage::db::now_ms();
    app.db
        .with(|conn| {
            conn.execute(
                "INSERT INTO aflyx_policy_audit(directory,path,actor,action,source,before_json,after_json,diff_json,integrity_before,integrity_after,created_at) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)",
                rusqlite::params![
                    directory,
                    path,
                    actor,
                    action,
                    source,
                    before_text,
                    after_text,
                    diff_text,
                    integrity_before,
                    integrity_after,
                    created_at
                ],
            )?;
            Ok(conn.last_insert_rowid())
        })
        .map_err(|error| error.to_string())
}

fn parse_i64_query(query: &HashMap<String, String>, name: &str) -> Result<Option<i64>, Response> {
    match query.get(name) {
        None => Ok(None),
        Some(raw) if raw.trim().is_empty() => Ok(None),
        Some(raw) => raw
            .trim()
            .parse::<i64>()
            .map(Some)
            .map_err(|_| error(StatusCode::BAD_REQUEST, &format!("invalid {name}"))),
    }
}

fn audit_filter_from_query(
    app: &App,
    query: &HashMap<String, String>,
) -> Result<AuditFilter, Response> {
    let directory = match query.get("directory") {
        Some(raw) if !raw.trim().is_empty() => {
            let root = canonical_workspace(&PathBuf::from(raw))
                .map_err(|e| error(StatusCode::BAD_REQUEST, &e.to_string()))?;
            Some(root.to_string_lossy().into_owned())
        }
        _ => None,
    };
    let _ = app;
    Ok(AuditFilter {
        directory,
        actor: query
            .get("actor")
            .cloned()
            .filter(|value| !value.trim().is_empty()),
        action: query
            .get("action")
            .cloned()
            .filter(|value| !value.trim().is_empty()),
        from_ms: parse_i64_query(query, "from")?
            .or_else(|| parse_i64_query(query, "fromMs").ok().flatten()),
        to_ms: parse_i64_query(query, "to")?
            .or_else(|| parse_i64_query(query, "toMs").ok().flatten()),
        q: query
            .get("q")
            .cloned()
            .filter(|value| !value.trim().is_empty()),
    })
}

async fn policy_audit_list(
    State(app): State<std::sync::Arc<App>>,
    Query(query): Query<HashMap<String, String>>,
) -> Response {
    let filter = match audit_filter_from_query(&app, &query) {
        Ok(filter) => filter,
        Err(response) => return response,
    };
    let limit = parse_i64_query(&query, "limit")
        .ok()
        .flatten()
        .unwrap_or(100)
        .clamp(1, 1000) as usize;
    let offset = parse_i64_query(&query, "offset")
        .ok()
        .flatten()
        .unwrap_or(0)
        .max(0) as usize;
    match (
        audit_count(&app, &filter),
        audit_rows(&app, &filter, limit, offset),
    ) {
        (Ok(total), Ok(rows)) => ok(json!({
            "entries": rows,
            "total": total,
            "limit": limit,
            "offset": offset,
        })),
        (Err(message), _) | (_, Err(message)) => error(StatusCode::INTERNAL_SERVER_ERROR, &message),
    }
}

async fn policy_audit_export(
    State(app): State<std::sync::Arc<App>>,
    Query(query): Query<HashMap<String, String>>,
) -> Response {
    let filter = match audit_filter_from_query(&app, &query) {
        Ok(filter) => filter,
        Err(response) => return response,
    };
    match audit_rows(&app, &filter, 10_000, 0) {
        Ok(rows) => {
            let mut text = String::new();
            for row in rows {
                text.push_str(&serde_json::to_string(&row).unwrap_or_else(|_| "{}".to_string()));
                text.push('\n');
            }
            match axum::response::Response::builder()
                .status(StatusCode::OK)
                .header(CONTENT_TYPE, "application/x-ndjson; charset=utf-8")
                .header(
                    CONTENT_DISPOSITION,
                    "attachment; filename=\"aflyx-policy-audit.ndjson\"",
                )
                .body(axum::body::Body::from(text))
            {
                Ok(response) => response,
                Err(err) => error(StatusCode::INTERNAL_SERVER_ERROR, &err.to_string()),
            }
        }
        Err(message) => error(StatusCode::INTERNAL_SERVER_ERROR, &message),
    }
}

fn body_value(raw: &Bytes) -> Result<Value, Response> {
    serde_json::from_slice(raw)
        .map_err(|e| error(StatusCode::BAD_REQUEST, &format!("invalid JSON body: {e}")))
}

fn body_directory(app: &App, body: &Value) -> Result<PathBuf, Response> {
    let raw = body
        .get("directory")
        .and_then(Value::as_str)
        .filter(|value| !value.trim().is_empty())
        .unwrap_or(&app.meta.cwd);
    canonical_workspace(&PathBuf::from(raw))
        .map_err(|e| error(StatusCode::BAD_REQUEST, &e.to_string()))
}

fn clean_label(raw: Option<&Value>, fallback: &str) -> String {
    let text = raw
        .and_then(Value::as_str)
        .unwrap_or(fallback)
        .trim()
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .take(80)
        .collect::<String>()
        .trim()
        .to_string();
    if text.is_empty() {
        fallback.to_string()
    } else {
        text
    }
}

fn merge_patch(base: &mut Value, patch: &Value) {
    match (base.as_object_mut(), patch.as_object()) {
        (Some(base_object), Some(patch_object)) => {
            let keys: Vec<String> = patch_object.keys().cloned().collect();
            for key in keys {
                let patch_value = &patch_object[&key];
                if patch_value.is_null() {
                    base_object.remove(&key);
                } else if let Some(current) = base_object.get_mut(&key) {
                    merge_patch(current, patch_value);
                } else {
                    base_object.insert(key, patch_value.clone());
                }
            }
        }
        (base_object, _) => {
            let _ = base_object;
            *base = patch.clone();
        }
    }
}

fn validate_patch_keys(patch: &Value) -> Result<(), String> {
    let Some(object) = patch.as_object() else {
        return Err("patch must be a JSON object".to_string());
    };
    const TOP: &[&str] = &[
        "profile",
        "maxRuntimeSeconds",
        "maxOutputBytes",
        "allowCommands",
        "denyCommands",
        "allowNetwork",
        "requireIsolation",
        "minimalEnvironment",
        "environment",
        "programAllowlist",
        "scratchRoot",
        "protectPolicyFiles",
        "limits",
        "integritySha256",
    ];
    const LIMITS: &[&str] = &[
        "cpuSeconds",
        "addressSpaceBytes",
        "maxProcesses",
        "maxOpenFiles",
        "maxFileSizeBytes",
        "allowCoreDumps",
    ];
    for key in object.keys() {
        if !TOP.contains(&key.as_str()) {
            return Err(format!("unknown policy field: {key}"));
        }
    }
    if let Some(limits) = object.get("limits") {
        if let Some(limits_object) = limits.as_object() {
            for key in limits_object.keys() {
                if !LIMITS.contains(&key.as_str()) {
                    return Err(format!("unknown limits field: {key}"));
                }
            }
        } else if !limits.is_null() {
            return Err("limits must be an object".to_string());
        }
    }
    Ok(())
}

fn json_diff(before: &Value, after: &Value, path: &str, out: &mut Vec<Value>) {
    match (before, after) {
        (Value::Object(before_map), Value::Object(after_map)) => {
            let mut keys: BTreeSet<String> = BTreeSet::new();
            keys.extend(before_map.keys().cloned());
            keys.extend(after_map.keys().cloned());
            for key in keys {
                if path.is_empty() && key == "integritySha256" {
                    continue;
                }
                let child_path = if path.is_empty() {
                    key.clone()
                } else {
                    format!("{path}.{key}")
                };
                json_diff(
                    before_map.get(&key).unwrap_or(&Value::Null),
                    after_map.get(&key).unwrap_or(&Value::Null),
                    &child_path,
                    out,
                );
            }
        }
        (Value::Array(before_items), Value::Array(after_items)) if before_items == after_items => {}
        _ => {
            if before != after {
                out.push(json!({
                    "path": if path.is_empty() { "/" } else { path },
                    "before": before,
                    "after": after,
                }));
            }
        }
    }
}

fn prepare_policy_update(
    app: &App,
    body: &Value,
) -> Result<
    (
        PathBuf,
        Option<PathBuf>,
        SandboxConfig,
        SandboxConfig,
        Value,
        Value,
    ),
    Response,
> {
    let root = body_directory(app, body)?;
    let (current, policy_path) =
        SandboxConfig::load(&root).map_err(|e| error(StatusCode::BAD_REQUEST, &e.to_string()))?;
    let patch = body.get("patch").cloned().unwrap_or(Value::Null);
    if patch.is_null() {
        return Err(error(StatusCode::BAD_REQUEST, "patch object is required"));
    }
    validate_patch_keys(&patch).map_err(|message| error(StatusCode::BAD_REQUEST, &message))?;
    let before = current.canonical_value();
    let mut merged = before.clone();
    merge_patch(&mut merged, &patch);
    if let Some(object) = merged.as_object_mut() {
        object.remove("integritySha256");
    }
    let updated: SandboxConfig = serde_json::from_value(merged).map_err(|e| {
        error(
            StatusCode::BAD_REQUEST,
            &format!("invalid merged policy: {e}"),
        )
    })?;
    updated
        .validate()
        .map_err(|e| error(StatusCode::BAD_REQUEST, &e.to_string()))?;
    let after = updated.canonical_value();
    let mut diff = Vec::new();
    json_diff(&before, &after, "", &mut diff);
    Ok((
        root,
        policy_path,
        current,
        updated,
        Value::Array(diff),
        after,
    ))
}

async fn policy_preview(State(app): State<std::sync::Arc<App>>, body: Bytes) -> Response {
    let value = match body_value(&body) {
        Ok(value) => value,
        Err(response) => return response,
    };
    match prepare_policy_update(&app, &value) {
        Ok((root, policy_path, _current, _updated, diff, after)) => ok(json!({
            "directory": root.to_string_lossy(),
            "policyFile": policy_path.map(|p| p.to_string_lossy().into_owned()),
            "before": _current.canonical_value(),
            "after": after,
            "diff": diff,
            "valid": true,
            "confirmRequired": true,
        })),
        Err(response) => response,
    }
}

async fn policy_update(State(app): State<std::sync::Arc<App>>, body: Bytes) -> Response {
    let value = match body_value(&body) {
        Ok(value) => value,
        Err(response) => return response,
    };
    if value.get("confirm").and_then(Value::as_bool) != Some(true) {
        return error(
            StatusCode::CONFLICT,
            "confirmation required; preview the diff and send confirm=true",
        );
    }
    let (root, _policy_path, current, updated, diff, _after) =
        match prepare_policy_update(&app, &value) {
            Ok(prepared) => prepared,
            Err(response) => return response,
        };
    let actor = clean_label(value.get("actor"), "local-api");
    let source = clean_label(value.get("source"), "api");
    let before_value = current.canonical_value();
    let integrity_before = current.integrity_sha256.clone();
    let changed = diff
        .as_array()
        .map(|items| !items.is_empty())
        .unwrap_or(false);
    if !changed && !integrity_before.is_empty() {
        return ok(json!({
            "directory": root.to_string_lossy(),
            "sandbox": current,
            "diff": diff,
            "changed": false,
            "auditId": Value::Null,
        }));
    }
    let (written_path, signed) = match SandboxConfig::save_to(&root, &updated) {
        Ok(written) => written,
        Err(err) => return error(StatusCode::BAD_REQUEST, &err.to_string()),
    };
    let after_value = signed.canonical_value();
    let action = if changed { "update" } else { "sign" };
    let audit_id = match insert_audit(
        &app,
        &root.to_string_lossy(),
        &written_path.to_string_lossy(),
        &actor,
        action,
        &source,
        Some(&before_value),
        Some(&after_value),
        &diff,
        &integrity_before,
        &signed.integrity_sha256,
    ) {
        Ok(id) => Value::from(id),
        Err(message) => {
            return error(
                StatusCode::INTERNAL_SERVER_ERROR,
                &format!("policy written but audit insert failed: {message}"),
            );
        }
    };
    ok(json!({
        "directory": root.to_string_lossy(),
        "path": written_path.to_string_lossy(),
        "sandbox": signed,
        "diff": diff,
        "changed": changed,
        "auditId": audit_id,
    }))
}

async fn policy_audit_prune(State(app): State<std::sync::Arc<App>>, body: Bytes) -> Response {
    let value = if body.is_empty() {
        json!({})
    } else {
        match body_value(&body) {
            Ok(value) => value,
            Err(response) => return response,
        }
    };
    let retention_days = value
        .get("retentionDays")
        .or_else(|| value.get("retention_days"))
        .and_then(Value::as_i64)
        .unwrap_or(90);
    if !(1..=3650).contains(&retention_days) {
        return error(
            StatusCode::BAD_REQUEST,
            "retentionDays must be between 1 and 3650",
        );
    }
    let cutoff = aflyx_storage::db::now_ms() - retention_days * 86_400_000;
    let deleted = match app.db.with(|conn| {
        conn.execute(
            "DELETE FROM aflyx_policy_audit WHERE created_at < ?1",
            rusqlite::params![cutoff],
        )
    }) {
        Ok(count) => count,
        Err(err) => return error(StatusCode::INTERNAL_SERVER_ERROR, &err.to_string()),
    };
    let actor = clean_label(value.get("actor"), "local-api");
    let source = clean_label(value.get("source"), "api");
    let diff = json!([{
        "path": "/retentionDays",
        "before": Value::Null,
        "after": retention_days,
    }]);
    let audit_id = insert_audit(
        &app, "*", "", &actor, "prune", &source, None, None, &diff, "", "",
    )
    .unwrap_or_default();
    ok(json!({
        "deleted": deleted,
        "cutoff": cutoff,
        "retentionDays": retention_days,
        "auditId": if audit_id == 0 { Value::Null } else { Value::from(audit_id) },
    }))
}
