//! CLI commands for the native LSP client (status and queries).

use aflyx_util::Global;
use serde_json::{Value, json};

use super::{cwd, orchestration::call, orchestration::print_json};
use crate::cli::parse::Input;
use crate::term::{EOL, write_stdout};

fn encode_component(value: &str) -> String {
    value
        .bytes()
        .map(|byte| match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                (byte as char).to_string()
            }
            _ => format!("%{byte:02X}"),
        })
        .collect()
}

fn directory(input: &Input) -> String {
    input
        .str("directory")
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(cwd)
}

fn render_status(value: &Value) -> String {
    let mut out = String::new();
    out.push_str(&format!("AflyxCode LSP{EOL}"));
    out.push_str(&format!(
        "  workspace: {}{EOL}",
        value["workspace"].as_str().unwrap_or("")
    ));
    let enabled = value["enabled"].as_bool().unwrap_or(true);
    out.push_str(&format!("  enabled: {enabled}{EOL}"));
    let servers = value["servers"].as_array().cloned().unwrap_or_default();
    if servers.is_empty() {
        out.push_str(&format!("  no LSP servers configured{EOL}"));
        return out;
    }
    out.push_str(&format!("  servers: {}{EOL}", servers.len()));
    for server in &servers {
        let badge = if server["disabled"].as_bool().unwrap_or(false) {
            "[OFF]"
        } else if server["available"].as_bool().unwrap_or(false) {
            "[OK]"
        } else {
            "[MISS]"
        };
        let running = if server["running"].as_bool().unwrap_or(false) {
            " (running)"
        } else {
            ""
        };
        let command = server["command"]
            .as_array()
            .map(|parts| {
                parts
                    .iter()
                    .filter_map(Value::as_str)
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .unwrap_or_default();
        let extensions = server["extensions"]
            .as_array()
            .map(|items| {
                items
                    .iter()
                    .filter_map(Value::as_str)
                    .collect::<Vec<_>>()
                    .join(",")
            })
            .unwrap_or_default();
        out.push_str(&format!(
            "  {badge} {} [{}]{running}  {}{}{}{EOL}",
            server["id"].as_str().unwrap_or("?"),
            server["source"].as_str().unwrap_or("?"),
            if command.is_empty() {
                String::new()
            } else {
                format!(": {command}")
            },
            if extensions.is_empty() {
                String::from("")
            } else {
                String::from("  ext=")
            },
            extensions
        ));
    }
    out
}

fn render_positions(value: &Value, prefix: &str) -> Option<String> {
    let mut out = String::new();
    let items: Vec<&Value> = match value {
        Value::Array(items) => items.iter().collect(),
        Value::Object(_) => vec![value],
        _ => return None,
    };
    for item in items {
        let uri = item["uri"]
            .as_str()
            .or_else(|| item["targetUri"].as_str())
            .unwrap_or("?");
        let range = item
            .get("range")
            .or_else(|| item.get("targetSelectionRange"))
            .or_else(|| item.get("targetRange"));
        if let Some(range) = range {
            let line = range["start"]["line"].as_u64().unwrap_or(0) + 1;
            let character = range["start"]["character"].as_u64().unwrap_or(0) + 1;
            let uri = uri.strip_prefix("file://").unwrap_or(uri);
            out.push_str(&format!("{prefix}{uri}:{line}:{character}{EOL}"));
        } else {
            out.push_str(&format!("{prefix}{uri}{EOL}"));
        }
    }
    (!out.is_empty()).then_some(out)
}

fn severity_label(value: &Value) -> &'static str {
    match value.as_u64().unwrap_or(0) {
        1 => "error",
        2 => "warning",
        3 => "information",
        4 => "hint",
        _ => "info",
    }
}

fn render_result(operation: &str, path: &str, value: &Value) -> String {
    let result = &value["result"];
    match operation {
        "hover" => {
            let contents = &result["contents"];
            let text = contents
                .as_str()
                .map(str::to_string)
                .or_else(|| {
                    contents
                        .get("value")
                        .and_then(Value::as_str)
                        .map(str::to_string)
                })
                .unwrap_or_else(|| {
                    if result.is_null() {
                        "no hover information".to_string()
                    } else {
                        serde_json::to_string_pretty(result).unwrap_or_default()
                    }
                });
            format!("LSP hover {path}{EOL}{text}{EOL}")
        }
        "definition" | "declaration" | "type_definition" | "implementation" | "references" => {
            match render_positions(result, "  ") {
                Some(list) => format!("LSP {operation} {path}{EOL}{list}"),
                None => format!("LSP {operation} {path}{EOL}  no results{EOL}"),
            }
        }
        "symbols" | "workspace_symbol" => {
            let items = result.as_array().cloned().unwrap_or_default();
            if items.is_empty() {
                return format!("LSP {operation} {path}{EOL}  no symbols{EOL}");
            }
            let mut out = format!("LSP {operation} {path}{EOL}");
            for item in items {
                let name = item["name"].as_str().unwrap_or("?");
                let kind = item["kind"].as_u64().unwrap_or(0);
                let location = item
                    .get("location")
                    .and_then(|location| location.get("uri"))
                    .and_then(Value::as_str)
                    .map(|uri| format!("  {uri}"))
                    .unwrap_or_default();
                out.push_str(&format!("  [{kind}] {name}{location}{EOL}"));
            }
            out
        }
        "diagnostics" => {
            let items = result.as_array().cloned().unwrap_or_default();
            if items.is_empty() {
                return format!("LSP diagnostics {path}{EOL}  no diagnostics{EOL}");
            }
            let mut out = format!("LSP diagnostics {path} ({}):{EOL}", items.len());
            for item in items {
                let line = item["range"]["start"]["line"].as_u64().unwrap_or(0) + 1;
                let character = item["range"]["start"]["character"].as_u64().unwrap_or(0) + 1;
                let message = item["message"].as_str().unwrap_or("");
                let source = item["source"].as_str().unwrap_or("lsp");
                out.push_str(&format!(
                    "  [{}] {path}:{line}:{character} {message} ({source}){EOL}",
                    severity_label(&item["severity"])
                ));
            }
            out
        }
        "code_action" => {
            let items = result.as_array().cloned().unwrap_or_default();
            if items.is_empty() {
                return format!("LSP code_action {path}{EOL}  no actions{EOL}");
            }
            let mut out = format!("LSP code_action {path}{EOL}");
            for item in items {
                out.push_str(&format!(
                    "  {} {}{EOL}",
                    item["kind"].as_str().unwrap_or("action"),
                    item["title"].as_str().unwrap_or("?")
                ));
            }
            out
        }
        "rename" => {
            let mut out = format!("LSP rename {path}{EOL}");
            if let Some(changes) = result["changes"].as_object() {
                for (uri, edits) in changes {
                    let file = uri.strip_prefix("file://").unwrap_or(uri);
                    if let Some(edits) = edits.as_array() {
                        for edit in edits {
                            let line = edit["range"]["start"]["line"].as_u64().unwrap_or(0) + 1;
                            let character =
                                edit["range"]["start"]["character"].as_u64().unwrap_or(0) + 1;
                            out.push_str(&format!(
                                "  {file}:{line}:{character} -> {}{EOL}",
                                edit["newText"].as_str().unwrap_or("")
                            ));
                        }
                    }
                }
            } else {
                out.push_str(&format!(
                    "{}{EOL}",
                    serde_json::to_string_pretty(result).unwrap_or_default()
                ));
            }
            out
        }
        "prepare_rename" => format!(
            "LSP prepare_rename {path}{EOL}{}{EOL}",
            serde_json::to_string_pretty(result).unwrap_or_default()
        ),
        "formatting" => {
            let edits = result.as_array().map(Vec::len).unwrap_or(0);
            format!("LSP formatting {path}{EOL}  edits: {edits}{EOL}")
        }
        "completion" => {
            let items = result["items"].as_array().cloned().unwrap_or_default();
            let mut out = format!("LSP completion {path} ({}):{EOL}", items.len());
            for item in items.iter().take(50) {
                out.push_str(&format!(
                    "  {} kind={}{EOL}",
                    item["label"].as_str().unwrap_or("?"),
                    item["kind"].as_u64().unwrap_or(0)
                ));
            }
            out
        }
        _ => format!(
            "LSP {operation} {path}{EOL}{}{EOL}",
            serde_json::to_string_pretty(result).unwrap_or_default()
        ),
    }
}

pub async fn status(global: &Global, input: &Input) -> anyhow::Result<i32> {
    let inner = async {
        let directory = directory(input);
        let url = format!("/api/lsp?directory={}", encode_component(&directory));
        let data = call(global, input, "GET", &url, None).await?;
        if input.flag("json") {
            print_json(&data);
        } else {
            write_stdout(&render_status(&data));
        }
        Ok::<(), anyhow::Error>(())
    };
    match inner.await {
        Ok(()) => Ok(0),
        Err(error) => Ok(super::report(error)),
    }
}

pub async fn query(global: &Global, input: &Input) -> anyhow::Result<i32> {
    let inner = async {
        let operation = input
            .str("operation")
            .filter(|value| !value.trim().is_empty())
            .ok_or_else(|| anyhow::anyhow!("operation is required"))?;
        let path = input
            .str("path")
            .filter(|value| !value.trim().is_empty())
            .ok_or_else(|| anyhow::anyhow!("file path is required"))?;
        let directory = directory(input);
        let mut body = json!({
            "directory": directory,
            "operation": operation.clone(),
            "path": path.clone(),
        });
        if let Some(line) = input.int("line") {
            body["line"] = json!(line);
        }
        if let Some(character) = input.int("character") {
            body["character"] = json!(character);
        }
        if let Some(server) = input.str("server") {
            body["server"] = json!(server);
        }
        if let Some(extra) = input.str("query") {
            body["query"] = json!(extra);
        }
        let data = call(global, input, "POST", "/api/lsp/query", Some(body)).await?;
        if input.flag("json") {
            print_json(&data);
        } else {
            let operation = data["operation"].as_str().unwrap_or(operation.as_str());
            let path = data["path"].as_str().unwrap_or(path.as_str());
            let server = data["server"].as_str().unwrap_or("?");
            let line = data["line"].as_u64().unwrap_or(1);
            let character = data["character"].as_u64().unwrap_or(1);
            let mut out = format!(
                "server: {server}  operation: {operation}  position: {line}:{character}{EOL}"
            );
            out.push_str(&render_result(operation, path, &data));
            write_stdout(&out);
        }
        Ok::<(), anyhow::Error>(())
    };
    match inner.await {
        Ok(()) => Ok(0),
        Err(error) => Ok(super::report(error)),
    }
}
