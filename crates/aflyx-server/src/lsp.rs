//! Native LSP status/query routes backed by `aflyx-lsp` (pure-Rust JSON-RPC client).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use aflyx_lsp::LspQuery;
use axum::Json;
use axum::body::Bytes;
use axum::extract::{DefaultBodyLimit, Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{MethodRouter, get};
use serde_json::{Value, json};

use crate::app::App;

fn ok(data: Value) -> Response {
    (StatusCode::OK, Json(json!({ "data": data }))).into_response()
}

fn error_response(status: StatusCode, message: &str) -> Response {
    (
        status,
        Json(json!({ "error": { "code": status.as_u16(), "message": message } })),
    )
        .into_response()
}

pub(crate) fn routes() -> Vec<(&'static str, MethodRouter<Arc<App>>)> {
    vec![
        ("/api/lsp", get(status)),
        ("/api/lsp/query", axum::routing::post(query)),
        ("/api/lsp/problems", axum::routing::post(problems)),
        ("/api/lsp/view", axum::routing::post(view)),
        (
            "/api/lsp/save",
            axum::routing::post(save).layer(DefaultBodyLimit::max(3 * 1024 * 1024)),
        ),
    ]
}

fn query_directory(app: &App, query: &HashMap<String, String>) -> String {
    query
        .get("directory")
        .cloned()
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| app.meta.cwd.clone())
}

async fn status(
    State(app): State<Arc<App>>,
    Query(query): Query<HashMap<String, String>>,
) -> Response {
    let directory = query_directory(&app, &query);
    if directory.contains('\0') {
        return error_response(
            StatusCode::BAD_REQUEST,
            "directory contains an invalid character",
        );
    }
    let manager = app.lsp.clone();
    let path = PathBuf::from(directory);
    match tokio::task::spawn_blocking(move || manager.status(&path)).await {
        Ok(Ok(value)) => ok(value),
        Ok(Err(error)) => error_response(StatusCode::BAD_REQUEST, &error.to_string()),
        Err(error) => error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            &format!("LSP status task failed: {error}"),
        ),
    }
}

async fn query(State(app): State<Arc<App>>, body: Bytes) -> Response {
    let value: Value = if body.is_empty() {
        json!({})
    } else {
        match serde_json::from_slice(&body) {
            Ok(value) => value,
            Err(_) => return error_response(StatusCode::BAD_REQUEST, "invalid JSON body"),
        }
    };
    let Some(object) = value.as_object() else {
        return error_response(StatusCode::BAD_REQUEST, "JSON body must be an object");
    };
    let string_field = |key: &str| -> Result<Option<String>, Response> {
        match object.get(key) {
            None | Some(Value::Null) => Ok(None),
            Some(Value::String(value)) => Ok(Some(value.clone())),
            Some(_) => Err(error_response(
                StatusCode::BAD_REQUEST,
                &format!("{key} must be a string"),
            )),
        }
    };
    let position_field = |key: &str| -> Result<Option<u32>, Response> {
        match object.get(key) {
            None | Some(Value::Null) => Ok(None),
            Some(Value::Number(number)) => match number.as_u64() {
                Some(value) if value >= 1 && value <= u32::MAX as u64 => Ok(Some(value as u32)),
                _ => Err(error_response(
                    StatusCode::BAD_REQUEST,
                    &format!("{key} must be an integer >= 1"),
                )),
            },
            Some(_) => Err(error_response(
                StatusCode::BAD_REQUEST,
                &format!("{key} must be an integer >= 1"),
            )),
        }
    };
    let directory = match string_field("directory") {
        Ok(Some(value)) if !value.trim().is_empty() => value,
        Ok(_) => app.meta.cwd.clone(),
        Err(response) => return response,
    };
    if directory.contains('\0') {
        return error_response(
            StatusCode::BAD_REQUEST,
            "directory contains an invalid character",
        );
    }
    let operation = match string_field("operation") {
        Ok(Some(value)) if !value.trim().is_empty() => value,
        Ok(_) => return error_response(StatusCode::BAD_REQUEST, "operation is required"),
        Err(response) => return response,
    };
    let path = match string_field("path") {
        Ok(Some(value)) if !value.trim().is_empty() => value,
        Ok(_) => return error_response(StatusCode::BAD_REQUEST, "path is required"),
        Err(response) => return response,
    };
    let line = match position_field("line") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let character = match position_field("character") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let server = match string_field("server") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let extra_query = match string_field("query") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let request = LspQuery {
        operation,
        path,
        line,
        character,
        server,
        query: extra_query,
    };
    let manager = app.lsp.clone();
    let workspace = PathBuf::from(directory);
    match tokio::task::spawn_blocking(move || manager.query(&workspace, &request)).await {
        Ok(Ok(value)) => ok(value),
        Ok(Err(error)) => error_response(StatusCode::BAD_REQUEST, &error.to_string()),
        Err(error) => error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            &format!("LSP query task failed: {error}"),
        ),
    }
}

fn collect_diagnostics(path: &str, server: &str, result: &Value, entries: &mut Vec<Value>) {
    let Some(items) = result.get("result").and_then(Value::as_array) else {
        return;
    };
    for item in items.iter().take(50) {
        let line = item
            .pointer("/range/start/line")
            .and_then(Value::as_u64)
            .map(|value| value + 1)
            .unwrap_or(1);
        let character = item
            .pointer("/range/start/character")
            .and_then(Value::as_u64)
            .map(|value| value + 1)
            .unwrap_or(1);
        entries.push(json!({
            "path": path,
            "line": line,
            "character": character,
            "severity": item.get("severity").and_then(Value::as_u64).unwrap_or(1),
            "message": item.get("message").and_then(Value::as_str).unwrap_or("diagnostic"),
            "source": item.get("source").and_then(Value::as_str).unwrap_or(""),
            "server": server,
        }));
    }
}

fn scan_workspace_files(
    root: &std::path::Path,
    extensions: &[String],
    max_files: usize,
) -> (Vec<String>, bool) {
    let mut files = Vec::new();
    let mut truncated = false;
    let mut stack = vec![(root.to_path_buf(), 0usize)];
    while let Some((directory, depth)) = stack.pop() {
        if depth > 8 {
            truncated = true;
            continue;
        }
        let Ok(read) = std::fs::read_dir(&directory) else {
            continue;
        };
        let mut items: Vec<_> = read.filter_map(Result::ok).collect();
        items.sort_by_key(|entry| entry.file_name());
        for entry in items.into_iter().rev() {
            let name = entry.file_name().to_string_lossy().to_string();
            if name.starts_with('.')
                || matches!(
                    name.as_str(),
                    "target" | "node_modules" | "vendor" | "dist" | "build"
                )
            {
                continue;
            }
            let Ok(file_type) = entry.file_type() else {
                continue;
            };
            if file_type.is_symlink() {
                continue;
            }
            let path = entry.path();
            if file_type.is_dir() {
                stack.push((path, depth + 1));
                continue;
            }
            if !file_type.is_file() {
                continue;
            }
            let matches_extension = path
                .extension()
                .and_then(|extension| extension.to_str())
                .is_some_and(|extension| {
                    extensions
                        .iter()
                        .any(|wanted| wanted.trim_start_matches('.') == extension)
                });
            if !matches_extension {
                continue;
            }
            if path
                .metadata()
                .map(|meta| meta.len() > 1_048_576)
                .unwrap_or(true)
            {
                continue;
            }
            let Ok(relative) = path.strip_prefix(root) else {
                continue;
            };
            if files.len() >= max_files {
                truncated = true;
                return (files, truncated);
            }
            files.push(relative.to_string_lossy().replace('\\', "/"));
        }
    }
    files.sort();
    (files, truncated)
}

async fn problems(State(app): State<Arc<App>>, body: Bytes) -> Response {
    let value: Value = if body.is_empty() {
        json!({})
    } else {
        match serde_json::from_slice(&body) {
            Ok(value) => value,
            Err(_) => return error_response(StatusCode::BAD_REQUEST, "invalid JSON body"),
        }
    };
    let Some(object) = value.as_object() else {
        return error_response(StatusCode::BAD_REQUEST, "JSON body must be an object");
    };
    let directory = match object.get("directory") {
        None | Some(Value::Null) => app.meta.cwd.clone(),
        Some(Value::String(value)) if !value.trim().is_empty() => value.clone(),
        Some(Value::String(_)) => app.meta.cwd.clone(),
        Some(_) => return error_response(StatusCode::BAD_REQUEST, "directory must be a string"),
    };
    if directory.contains('\0') {
        return error_response(
            StatusCode::BAD_REQUEST,
            "directory contains an invalid character",
        );
    }
    let path = match object.get("path") {
        None | Some(Value::Null) => None,
        Some(Value::String(value)) if !value.trim().is_empty() => Some(value.clone()),
        Some(Value::String(_)) => None,
        Some(_) => return error_response(StatusCode::BAD_REQUEST, "path must be a string"),
    };
    let max_files = match object.get("maxFiles") {
        None | Some(Value::Null) => 20usize,
        Some(Value::Number(number)) => match number.as_u64() {
            Some(value) if (1..=100).contains(&value) => value as usize,
            _ => {
                return error_response(
                    StatusCode::BAD_REQUEST,
                    "maxFiles must be an integer between 1 and 100",
                );
            }
        },
        Some(_) => return error_response(StatusCode::BAD_REQUEST, "maxFiles must be an integer"),
    };
    let manager = app.lsp.clone();
    let workspace = PathBuf::from(directory);
    let outcome = tokio::task::spawn_blocking(move || -> Result<Value, String> {
        let root = std::fs::canonicalize(&workspace)
            .map_err(|error| format!("cannot resolve workspace: {error}"))?;
        let mut entries = Vec::new();
        let mut errors = Vec::new();
        let mut scanned = 0usize;
        let mut truncated = false;
        if let Some(path) = path {
            let result = manager
                .diagnostics(&root, &path)
                .map_err(|error| error.to_string())?;
            let server = result.get("server").and_then(Value::as_str).unwrap_or("");
            collect_diagnostics(&path, server, &result, &mut entries);
            scanned = 1;
        } else {
            let status = manager.status(&root).map_err(|error| error.to_string())?;
            if !status
                .get("enabled")
                .and_then(Value::as_bool)
                .unwrap_or(false)
            {
                return Ok(json!({
                    "workspace": root.to_string_lossy(),
                    "entries": [],
                    "files": 0,
                    "truncated": false,
                    "errors": [],
                }));
            }
            let mut extensions: Vec<String> = Vec::new();
            for server in status
                .get("servers")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
            {
                if server
                    .get("available")
                    .and_then(Value::as_bool)
                    .unwrap_or(false)
                    && !server
                        .get("disabled")
                        .and_then(Value::as_bool)
                        .unwrap_or(false)
                {
                    for extension in server
                        .get("extensions")
                        .and_then(Value::as_array)
                        .into_iter()
                        .flatten()
                    {
                        if let Some(extension) = extension.as_str() {
                            let extension = extension.to_string();
                            if !extensions.contains(&extension) {
                                extensions.push(extension);
                            }
                        }
                    }
                }
            }
            let (files, scan_truncated) = scan_workspace_files(&root, &extensions, max_files);
            truncated = scan_truncated;
            for relative in files {
                scanned += 1;
                match manager.diagnostics(&root, &relative) {
                    Ok(result) => {
                        let server = result.get("server").and_then(Value::as_str).unwrap_or("");
                        collect_diagnostics(&relative, server, &result, &mut entries);
                    }
                    Err(error) => {
                        errors.push(json!({ "path": relative, "error": error.to_string() }))
                    }
                }
            }
        }
        entries.sort_by(|left, right| {
            let key = |value: &Value| {
                (
                    value
                        .get("path")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string(),
                    value.get("line").and_then(Value::as_u64).unwrap_or(0),
                    value.get("character").and_then(Value::as_u64).unwrap_or(0),
                )
            };
            key(left).cmp(&key(right))
        });
        Ok(json!({
            "workspace": root.to_string_lossy(),
            "entries": entries,
            "files": scanned,
            "truncated": truncated,
            "errors": errors,
        }))
    })
    .await;
    match outcome {
        Ok(Ok(value)) => ok(value),
        Ok(Err(error)) => error_response(StatusCode::BAD_REQUEST, &error),
        Err(error) => error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            &format!("LSP problems task failed: {error}"),
        ),
    }
}

async fn view(State(app): State<Arc<App>>, body: Bytes) -> Response {
    let value: Value = match serde_json::from_slice(&body) {
        Ok(value) => value,
        Err(_) => return error_response(StatusCode::BAD_REQUEST, "invalid JSON body"),
    };
    let Some(object) = value.as_object() else {
        return error_response(StatusCode::BAD_REQUEST, "JSON body must be an object");
    };
    let path = match object.get("path") {
        Some(Value::String(value)) if !value.trim().is_empty() && !value.contains('\0') => {
            value.clone()
        }
        _ => return error_response(StatusCode::BAD_REQUEST, "path must be a non-empty string"),
    };
    let directory = match object.get("directory") {
        None | Some(Value::Null) => app.meta.cwd.clone(),
        Some(Value::String(value)) if !value.trim().is_empty() && !value.contains('\0') => {
            value.clone()
        }
        _ => return error_response(StatusCode::BAD_REQUEST, "directory must be a string"),
    };
    let manager = app.lsp.clone();
    let workspace = PathBuf::from(directory);
    let outcome = tokio::task::spawn_blocking(move || -> Result<Value, (StatusCode, String)> {
        let root = std::fs::canonicalize(&workspace).map_err(|error| {
            (
                StatusCode::BAD_REQUEST,
                format!("cannot resolve workspace: {error}"),
            )
        })?;
        let requested = Path::new(&path);
        let joined = if requested.is_absolute() {
            requested.to_path_buf()
        } else {
            root.join(requested)
        };
        let canonical = std::fs::canonicalize(&joined)
            .map_err(|error| (StatusCode::NOT_FOUND, format!("file not found: {error}")))?;
        if !canonical.starts_with(&root) {
            return Err((
                StatusCode::BAD_REQUEST,
                "path escapes the workspace".to_string(),
            ));
        }
        let metadata = std::fs::metadata(&canonical).map_err(|error| {
            (
                StatusCode::BAD_REQUEST,
                format!("cannot stat file: {error}"),
            )
        })?;
        if !metadata.is_file() {
            return Err((StatusCode::BAD_REQUEST, "path is not a file".to_string()));
        }
        if metadata.len() > 2 * 1024 * 1024 {
            return Err((
                StatusCode::BAD_REQUEST,
                "file is larger than 2 MiB".to_string(),
            ));
        }
        let content = std::fs::read_to_string(&canonical).map_err(|error| {
            (
                StatusCode::BAD_REQUEST,
                format!("cannot read UTF-8 file: {error}"),
            )
        })?;
        let relative = canonical
            .strip_prefix(&root)
            .map_err(|_| {
                (
                    StatusCode::BAD_REQUEST,
                    "path escapes the workspace".to_string(),
                )
            })?
            .to_string_lossy()
            .replace('\\', "/");
        let mut entries = Vec::new();
        let mut diagnostics_error = None;
        match manager.diagnostics(&root, &relative) {
            Ok(result) => {
                let server = result.get("server").and_then(Value::as_str).unwrap_or("");
                collect_diagnostics(&relative, server, &result, &mut entries);
            }
            Err(error) => diagnostics_error = Some(error.to_string()),
        }
        entries.sort_by(|left, right| {
            let key = |value: &Value| {
                (
                    value.get("line").and_then(Value::as_u64).unwrap_or(0),
                    value.get("character").and_then(Value::as_u64).unwrap_or(0),
                )
            };
            key(left).cmp(&key(right))
        });
        Ok(json!({
            "path": relative,
            "content": content,
            "diagnostics": entries,
            "diagnostics_error": diagnostics_error,
        }))
    })
    .await;
    match outcome {
        Ok(Ok(value)) => ok(value),
        Ok(Err((status, message))) => error_response(status, &message),
        Err(error) => error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            &format!("LSP view task failed: {error}"),
        ),
    }
}

fn hex_bytes(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        use std::fmt::Write;
        let _ = write!(out, "{byte:02x}");
    }
    out
}

fn save_token(relative: &str, original: &str, content: &str) -> String {
    use sha2::{Digest, Sha256};
    let mut hasher = Sha256::new();
    hasher.update(relative.as_bytes());
    hasher.update([0]);
    hasher.update(original.as_bytes());
    hasher.update([0]);
    hasher.update(content.as_bytes());
    hex_bytes(&hasher.finalize())
}

fn write_atomic(path: &std::path::Path, content: &str) -> Result<(), String> {
    let directory = path.parent().ok_or("file has no parent directory")?;
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or("invalid file name")?;
    let temp = directory.join(format!(".{name}.aflyx-save-{}", std::process::id()));
    let _ = std::fs::remove_file(&temp);
    let result = (|| -> Result<(), String> {
        use std::io::Write;
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create_new(true);
        let mut file = options
            .open(&temp)
            .map_err(|error| format!("cannot create temporary file: {error}"))?;
        file.write_all(content.as_bytes())
            .map_err(|error| format!("cannot write temporary file: {error}"))?;
        file.sync_all()
            .map_err(|error| format!("cannot sync temporary file: {error}"))?;
        if let Ok(metadata) = std::fs::metadata(path) {
            let _ = std::fs::set_permissions(&temp, metadata.permissions());
        }
        drop(file);
        std::fs::rename(&temp, path).map_err(|error| format!("cannot replace file: {error}"))
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&temp);
    }
    result
}

fn build_diff(path: &str, original: &str, content: &str) -> (String, u64, u64) {
    use similar::{ChangeTag, TextDiff};
    let diff = TextDiff::from_lines(original, content);
    let mut added = 0u64;
    let mut removed = 0u64;
    for change in diff.iter_all_changes() {
        match change.tag() {
            ChangeTag::Insert => added += 1,
            ChangeTag::Delete => removed += 1,
            ChangeTag::Equal => {}
        }
    }
    let full = diff
        .unified_diff()
        .context_radius(3)
        .header(&format!("a/{path}"), &format!("b/{path}"))
        .to_string();
    let mut lines = full.lines();
    let mut out: Vec<&str> = lines.by_ref().take(240).collect();
    if lines.next().is_some() {
        out.push("... diff truncated for approval preview ...");
    }
    let mut rendered = out.join("\n");
    if !rendered.is_empty() {
        rendered.push('\n');
    }
    (rendered, added, removed)
}

async fn save(State(app): State<Arc<App>>, body: Bytes) -> Response {
    let value: Value = match serde_json::from_slice(&body) {
        Ok(value) => value,
        Err(_) => return error_response(StatusCode::BAD_REQUEST, "invalid JSON body"),
    };
    let Some(object) = value.as_object() else {
        return error_response(StatusCode::BAD_REQUEST, "JSON body must be an object");
    };
    let path = match object.get("path") {
        Some(Value::String(value)) if !value.trim().is_empty() && !value.contains('\0') => {
            value.clone()
        }
        _ => return error_response(StatusCode::BAD_REQUEST, "path must be a non-empty string"),
    };
    let content = match object.get("content") {
        Some(Value::String(value)) => value.clone(),
        _ => return error_response(StatusCode::BAD_REQUEST, "content must be a string"),
    };
    if content.len() > 2 * 1024 * 1024 {
        return error_response(StatusCode::BAD_REQUEST, "content is larger than 2 MiB");
    }
    let directory = match object.get("directory") {
        None | Some(Value::Null) => app.meta.cwd.clone(),
        Some(Value::String(value)) if !value.trim().is_empty() && !value.contains('\0') => {
            value.clone()
        }
        _ => return error_response(StatusCode::BAD_REQUEST, "directory must be a string"),
    };
    let apply = match object.get("apply") {
        None | Some(Value::Null) => false,
        Some(Value::Bool(value)) => *value,
        _ => return error_response(StatusCode::BAD_REQUEST, "apply must be a boolean"),
    };
    let requested_token = match object.get("token") {
        None | Some(Value::Null) => None,
        Some(Value::String(value)) => Some(value.clone()),
        _ => return error_response(StatusCode::BAD_REQUEST, "token must be a string"),
    };
    let workspace = PathBuf::from(directory);
    let outcome = tokio::task::spawn_blocking(move || -> Result<Value, (StatusCode, String)> {
        let root = std::fs::canonicalize(&workspace).map_err(|error| {
            (
                StatusCode::BAD_REQUEST,
                format!("cannot resolve workspace: {error}"),
            )
        })?;
        let requested = Path::new(&path);
        let joined = if requested.is_absolute() {
            requested.to_path_buf()
        } else {
            root.join(requested)
        };
        let canonical = std::fs::canonicalize(&joined)
            .map_err(|error| (StatusCode::NOT_FOUND, format!("file not found: {error}")))?;
        if !canonical.starts_with(&root) {
            return Err((
                StatusCode::BAD_REQUEST,
                "path escapes the workspace".to_string(),
            ));
        }
        let metadata = std::fs::metadata(&canonical).map_err(|error| {
            (
                StatusCode::BAD_REQUEST,
                format!("cannot stat file: {error}"),
            )
        })?;
        if !metadata.is_file() {
            return Err((StatusCode::BAD_REQUEST, "path is not a file".to_string()));
        }
        let original = std::fs::read_to_string(&canonical).map_err(|error| {
            (
                StatusCode::BAD_REQUEST,
                format!("cannot read UTF-8 file: {error}"),
            )
        })?;
        let relative = canonical
            .strip_prefix(&root)
            .map_err(|_| {
                (
                    StatusCode::BAD_REQUEST,
                    "path escapes the workspace".to_string(),
                )
            })?
            .to_string_lossy()
            .replace('\\', "/");
        let changed = original != content;
        let token = save_token(&relative, &original, &content);
        let (diff, added, removed) = if changed {
            build_diff(&relative, &original, &content)
        } else {
            (String::new(), 0, 0)
        };
        let new_lines = content.lines().count();
        let mut applied = false;
        if apply && changed {
            let provided = requested_token.as_deref().ok_or((
                StatusCode::BAD_REQUEST,
                "token is required to apply a save".to_string(),
            ))?;
            if provided != token {
                return Err((
                    StatusCode::CONFLICT,
                    "file changed since the preview or token is invalid; preview again".to_string(),
                ));
            }
            write_atomic(&canonical, &content)
                .map_err(|error| (StatusCode::INTERNAL_SERVER_ERROR, error))?;
            applied = true;
        }
        Ok(json!({
            "path": relative,
            "changed": changed,
            "diff": diff,
            "token": token,
            "applied": applied,
            "bytes": content.len(),
            "lines": new_lines,
            "delta": { "added": added, "removed": removed },
        }))
    })
    .await;
    match outcome {
        Ok(Ok(value)) => ok(value),
        Ok(Err((status, message))) => error_response(status, &message),
        Err(error) => error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            &format!("LSP save task failed: {error}"),
        ),
    }
}
