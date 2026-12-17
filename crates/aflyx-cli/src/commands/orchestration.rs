//! Comandos CLI nativos para workflows, tareas, memoria y cron.
//!
//! Hablan con las rutas propias `/api/*` del único servidor usando el mismo endpoint,
//! autenticación y resolución de conexión que el resto de la CLI.

use std::io::Read;

use aflyx_util::Global;
use serde_json::{Value, json};

use super::{cwd, pretty, report, server_args};
use crate::cli::parse::Input;
use crate::client::encode_component;
use crate::connection::{self, Resolved};
use crate::term::{EOL, write_stdout};

async fn request(
    server: &Resolved,
    method: &str,
    path_and_query: &str,
    body: Option<Value>,
) -> anyhow::Result<Value> {
    let mut headers = Vec::new();
    if let Some(auth) = server.endpoint.authorization() {
        headers.push(("authorization".to_string(), auth));
    }
    let body_text = match body {
        Some(value) => {
            headers.push(("content-type".to_string(), "application/json".to_string()));
            Some(value.to_string())
        }
        None => None,
    };
    let client = server.client();
    let response = client
        .raw(method, path_and_query, &headers, body_text)
        .await?;
    let status = response.status();
    let bytes = response
        .bytes()
        .await
        .map_err(|error| anyhow::anyhow!("reading response failed: {error}"))?;
    let value = if bytes.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice::<Value>(&bytes)
            .unwrap_or_else(|_| Value::String(String::from_utf8_lossy(&bytes).into_owned()))
    };
    if !status.is_success() {
        let message = value
            .pointer("/error/message")
            .and_then(Value::as_str)
            .or_else(|| value.get("message").and_then(Value::as_str))
            .map(str::to_string)
            .unwrap_or_else(|| format!("server returned HTTP {}", status.as_u16()));
        anyhow::bail!(message);
    }
    Ok(value.get("data").cloned().unwrap_or(value))
}

pub(crate) async fn call(
    global: &Global,
    input: &Input,
    method: &str,
    path_and_query: &str,
    body: Option<Value>,
) -> anyhow::Result<Value> {
    let server = connection::resolve(global, server_args(input)).await?;
    request(&server, method, path_and_query, body).await
}

pub(crate) fn print_json(value: &Value) {
    write_stdout(&format!("{}{EOL}", pretty(value)));
}

fn required(value: Option<String>, name: &str) -> anyhow::Result<String> {
    value
        .filter(|v| !v.trim().is_empty())
        .ok_or_else(|| anyhow::anyhow!("--{name} is required"))
}

fn read_source(file: &str) -> anyhow::Result<String> {
    if file == "-" {
        let mut source = String::new();
        std::io::stdin()
            .read_to_string(&mut source)
            .map_err(|e| anyhow::anyhow!("cannot read stdin: {e}"))?;
        return Ok(source);
    }
    std::fs::read_to_string(file).map_err(|e| anyhow::anyhow!("cannot read {file}: {e}"))
}

fn query(pairs: &[(&str, String)]) -> String {
    pairs
        .iter()
        .map(|(key, value)| format!("{key}={}", encode_component(value)))
        .collect::<Vec<_>>()
        .join("&")
}

pub async fn workflow(global: &Global, input: &Input, sub: &str) -> anyhow::Result<i32> {
    let inner = async {
        match sub {
            "list" => print_json(&call(global, input, "GET", "/api/workflow", None).await?),
            "get" => {
                let id = required(input.str("id"), "id")?;
                let url = format!("/api/workflow/{}", encode_component(&id));
                print_json(&call(global, input, "GET", &url, None).await?);
            }
            "create" => {
                let file = required(input.str("file"), "file")?;
                let spec = read_source(&file)?;
                let body = json!({ "spec": spec, "enabled": input.flag("enabled") });
                print_json(&call(global, input, "POST", "/api/workflow", Some(body)).await?);
            }
            "update" => {
                let id = required(input.str("id"), "id")?;
                let file = required(input.str("file"), "file")?;
                let spec = read_source(&file)?;
                let url = format!("/api/workflow/{}", encode_component(&id));
                print_json(
                    &call(global, input, "PATCH", &url, Some(json!({ "spec": spec }))).await?,
                );
            }
            "validate" => {
                let file = required(input.str("file"), "file")?;
                let spec = read_source(&file)?;
                print_json(
                    &call(
                        global,
                        input,
                        "POST",
                        "/api/workflow/validate",
                        Some(json!({ "spec": spec })),
                    )
                    .await?,
                );
            }
            "approve" => {
                let id = required(input.str("id"), "id")?;
                let url = format!("/api/workflow/{}", encode_component(&id));
                let body = json!({ "approved": !input.flag("revoke") });
                print_json(&call(global, input, "PATCH", &url, Some(body)).await?);
            }
            "enable" | "disable" => {
                let id = required(input.str("id"), "id")?;
                let url = format!("/api/workflow/{}", encode_component(&id));
                let body = json!({ "enabled": sub == "enable" });
                print_json(&call(global, input, "PATCH", &url, Some(body)).await?);
            }
            "delete" => {
                let id = required(input.str("id"), "id")?;
                let url = format!("/api/workflow/{}", encode_component(&id));
                print_json(&call(global, input, "DELETE", &url, None).await?);
            }
            "run" => {
                let id = required(input.str("id"), "id")?;
                let url = format!("/api/workflow/{}/run", encode_component(&id));
                let mut body = serde_json::Map::new();
                body.insert(
                    "directory".to_string(),
                    Value::String(input.str("directory").unwrap_or_else(cwd)),
                );
                if let Some(session) = input.str("session") {
                    body.insert("session_id".to_string(), Value::String(session));
                }
                let result = call(global, input, "POST", &url, Some(Value::Object(body))).await?;
                print_json(&result);
                if result.get("success").and_then(Value::as_bool) == Some(false) {
                    let error = result
                        .get("error")
                        .and_then(Value::as_str)
                        .unwrap_or("workflow run failed");
                    anyhow::bail!("{error}");
                }
            }
            "runs" => {
                let id = required(input.str("id"), "id")?;
                let mut url = format!("/api/workflow/{}/runs", encode_component(&id));
                if let Some(limit) = input.int("limit") {
                    url.push_str(&format!("?limit={limit}"));
                }
                print_json(&call(global, input, "GET", &url, None).await?);
            }
            "export" => {
                print_json(&call(global, input, "GET", "/api/workflow/export", None).await?)
            }
            "import" => {
                let source = match input.str("file") {
                    Some(file) => read_source(&file)?,
                    None => read_source("-")?,
                };
                let body: Value = serde_json::from_str(&source)
                    .map_err(|e| anyhow::anyhow!("invalid import JSON: {e}"))?;
                print_json(&call(global, input, "POST", "/api/workflow/import", Some(body)).await?);
            }
            other => anyhow::bail!("unknown workflow subcommand: {other}"),
        }
        Ok::<(), anyhow::Error>(())
    };
    Ok(match inner.await {
        Ok(()) => 0,
        Err(error) => report(error),
    })
}

pub async fn task(global: &Global, input: &Input, sub: &str) -> anyhow::Result<i32> {
    let inner = async {
        match sub {
            "list" => {
                let project = required(input.str("project"), "project")?;
                let mut pairs = vec![("project_id", project)];
                if let Some(state) = input.str("state") {
                    pairs.push(("state", state));
                }
                let url = format!("/api/task?{}", query(&pairs));
                print_json(&call(global, input, "GET", &url, None).await?);
            }
            "create" => {
                let project = required(input.str("project"), "project")?;
                let title = required(input.str("title"), "title")?;
                let mut body = serde_json::Map::new();
                body.insert("project_id".into(), Value::String(project));
                body.insert("title".into(), Value::String(title));
                if let Some(description) = input.str("description") {
                    body.insert("description".into(), Value::String(description));
                }
                if let Some(priority) = input.int("priority") {
                    body.insert("priority".into(), json!(priority));
                }
                if let Some(max_attempts) = input.int("maxAttempts") {
                    body.insert("max_attempts".into(), json!(max_attempts));
                }
                print_json(
                    &call(
                        global,
                        input,
                        "POST",
                        "/api/task",
                        Some(Value::Object(body)),
                    )
                    .await?,
                );
            }
            "get" => {
                let id = required(input.str("id"), "id")?;
                let url = format!("/api/task/{}", encode_component(&id));
                print_json(&call(global, input, "GET", &url, None).await?);
            }
            "claim" => {
                let worker = required(input.str("worker"), "worker")?;
                let mut body = serde_json::Map::new();
                body.insert("worker_id".into(), Value::String(worker));
                if let Some(lease_ms) = input.int("leaseMs") {
                    body.insert("lease_ms".into(), json!(lease_ms));
                }
                print_json(
                    &call(
                        global,
                        input,
                        "POST",
                        "/api/task/claim",
                        Some(Value::Object(body)),
                    )
                    .await?,
                );
            }
            "complete" => {
                let id = required(input.str("id"), "id")?;
                let mut body = serde_json::Map::new();
                if let Some(output) = input.str("output") {
                    body.insert("output".into(), Value::String(output));
                }
                if let Some(worker) = input.str("worker") {
                    body.insert("worker_id".into(), Value::String(worker));
                }
                let url = format!("/api/task/{}/complete", encode_component(&id));
                print_json(&call(global, input, "POST", &url, Some(Value::Object(body))).await?);
            }
            "fail" => {
                let id = required(input.str("id"), "id")?;
                let message = required(input.str("error"), "error")?;
                let mut body = serde_json::Map::new();
                body.insert("error".into(), Value::String(message));
                if let Some(retry_at) = input.int("retryAt") {
                    body.insert("retry_at".into(), json!(retry_at));
                }
                if let Some(worker) = input.str("worker") {
                    body.insert("worker_id".into(), Value::String(worker));
                }
                let url = format!("/api/task/{}/fail", encode_component(&id));
                print_json(&call(global, input, "POST", &url, Some(Value::Object(body))).await?);
            }
            "dependencies" => {
                let id = required(input.str("id"), "id")?;
                let url = format!("/api/task/{}/dependencies", encode_component(&id));
                print_json(&call(global, input, "GET", &url, None).await?);
            }
            "depend" => {
                let id = required(input.str("id"), "id")?;
                let depends_on = required(input.str("dependsOn"), "depends-on")?;
                let url = format!("/api/task/{}/dependencies", encode_component(&id));
                print_json(
                    &call(
                        global,
                        input,
                        "POST",
                        &url,
                        Some(json!({ "depends_on": depends_on })),
                    )
                    .await?,
                );
            }
            "undepend" => {
                let id = required(input.str("id"), "id")?;
                let depends_on = required(input.str("dependsOn"), "depends-on")?;
                let url = format!(
                    "/api/task/{}/dependencies?depends_on={}",
                    encode_component(&id),
                    encode_component(&depends_on)
                );
                print_json(&call(global, input, "DELETE", &url, None).await?);
            }
            other => anyhow::bail!("unknown task subcommand: {other}"),
        }
        Ok::<(), anyhow::Error>(())
    };
    Ok(match inner.await {
        Ok(()) => 0,
        Err(error) => report(error),
    })
}

pub async fn memory(global: &Global, input: &Input, sub: &str) -> anyhow::Result<i32> {
    let inner = async {
        match sub {
            "list" => {
                let scope = required(input.str("scope"), "scope")?;
                let scope_id = required(input.str("scopeId"), "scope-id")?;
                let mut pairs = vec![("scope", scope), ("scope_id", scope_id)];
                if input.flag("includeForgotten") {
                    pairs.push(("include_forgotten", "true".to_string()));
                }
                if let Some(limit) = input.int("limit") {
                    pairs.push(("limit", limit.to_string()));
                }
                let url = format!("/api/memory?{}", query(&pairs));
                print_json(&call(global, input, "GET", &url, None).await?);
            }
            "search" => {
                let search = required(input.str("query"), "query")?;
                let mut pairs = vec![("search", search)];
                if let Some(scope) = input.str("scope") {
                    pairs.push(("scope", scope));
                }
                if let Some(scope_id) = input.str("scopeId") {
                    pairs.push(("scope_id", scope_id));
                }
                if let Some(limit) = input.int("limit") {
                    pairs.push(("limit", limit.to_string()));
                }
                let url = format!("/api/memory?{}", query(&pairs));
                print_json(&call(global, input, "GET", &url, None).await?);
            }
            "add" => {
                let scope = required(input.str("scope"), "scope")?;
                let scope_id = required(input.str("scopeId"), "scope-id")?;
                let content = required(input.str("content"), "content")?;
                let mut body = serde_json::Map::new();
                body.insert("scope".into(), Value::String(scope));
                body.insert("scope_id".into(), Value::String(scope_id));
                body.insert("content".into(), Value::String(content));
                if let Some(kind) = input.str("kind") {
                    body.insert("kind".into(), Value::String(kind));
                }
                if let Some(source) = input.str("source") {
                    body.insert("source".into(), Value::String(source));
                }
                if let Some(raw) = input.str("confidence") {
                    let confidence: f64 = raw
                        .parse()
                        .map_err(|_| anyhow::anyhow!("--confidence must be a number"))?;
                    body.insert("confidence".into(), json!(confidence));
                }
                if let Some(expires_at) = input.int("expiresAt") {
                    body.insert("expires_at".into(), json!(expires_at));
                }
                print_json(
                    &call(
                        global,
                        input,
                        "POST",
                        "/api/memory",
                        Some(Value::Object(body)),
                    )
                    .await?,
                );
            }
            "get" => {
                let id = required(input.str("id"), "id")?;
                let url = format!("/api/memory/{}", encode_component(&id));
                print_json(&call(global, input, "GET", &url, None).await?);
            }
            "forget" => {
                let id = required(input.str("id"), "id")?;
                let url = format!("/api/memory/{}", encode_component(&id));
                print_json(&call(global, input, "DELETE", &url, None).await?);
            }
            "supersede" => {
                let id = required(input.str("id"), "id")?;
                let new_id = required(input.str("newId"), "new-id")?;
                let url = format!("/api/memory/{}/supersede", encode_component(&id));
                print_json(
                    &call(
                        global,
                        input,
                        "PATCH",
                        &url,
                        Some(json!({ "new_id": new_id })),
                    )
                    .await?,
                );
            }
            other => anyhow::bail!("unknown memory subcommand: {other}"),
        }
        Ok::<(), anyhow::Error>(())
    };
    Ok(match inner.await {
        Ok(()) => 0,
        Err(error) => report(error),
    })
}

pub async fn cron(global: &Global, input: &Input, sub: &str) -> anyhow::Result<i32> {
    let inner = async {
        match sub {
            "next" => {
                let expression = required(input.str("expression"), "expression")?;
                let timezone = input.str("timezone").unwrap_or_else(|| "UTC".to_string());
                let url = format!(
                    "/api/cron/next?{}",
                    query(&[("expression", expression), ("timezone", timezone)])
                );
                print_json(&call(global, input, "GET", &url, None).await?);
            }
            other => anyhow::bail!("unknown cron subcommand: {other}"),
        }
        Ok::<(), anyhow::Error>(())
    };
    Ok(match inner.await {
        Ok(()) => 0,
        Err(error) => report(error),
    })
}
