//! CLI commands for security policy, context planning and the rootless sandbox.

use std::path::{Path, PathBuf};

use aflyx_sandbox::{
    ExecRequest, Sandbox, SandboxConfig, canonical_workspace, detect_capabilities, run_confined,
};
use aflyx_util::Global;
use serde_json::{Value, json};

use super::{cwd, orchestration::call, orchestration::print_json};
use crate::cli::parse::Input;
use crate::term::{EOL, write_stdout};

fn query_value(value: &str) -> String {
    value
        .bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                (b as char).to_string()
            }
            _ => format!("%{:02X}", b),
        })
        .collect()
}

fn directory_arg(input: &Input) -> String {
    input
        .str("directory")
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(cwd)
}

async fn fetch_policy(global: &Global, input: &Input) -> anyhow::Result<Value> {
    let directory = directory_arg(input);
    let url = format!("/api/security/policy?directory={}", query_value(&directory));
    call(global, input, "GET", &url, None).await
}

fn audit_query(global_directory: &str, input: &Input, export: bool) -> String {
    let mut url = format!(
        "/api/security/policy/audit?directory={}",
        query_value(global_directory)
    );
    let mut add = |key: &str, value: String| {
        if !value.trim().is_empty() {
            url.push_str(&format!("&{key}={}", query_value(&value)));
        }
    };
    if let Some(value) = input.str("actor") {
        add("actor", value);
    }
    if let Some(value) = input.str("action") {
        add("action", value);
    }
    if let Some(value) = input.str("from") {
        add("from", value);
    }
    if let Some(value) = input.str("to") {
        add("to", value);
    }
    let limit = if export {
        10_000
    } else {
        input.int("limit").unwrap_or(100).clamp(1, 1000)
    };
    url.push_str(&format!("&limit={limit}"));
    if let Some(offset) = input.int("offset") {
        url.push_str(&format!("&offset={}", offset.max(0)));
    }
    url
}

fn audit_line(entry: &Value) -> String {
    format!(
        "#{id} {created} actor={actor} action={action} source={source} path={path} changes={changes}{EOL}",
        id = entry["id"].as_i64().unwrap_or(0),
        created = entry["createdAt"].as_i64().unwrap_or(0),
        actor = entry["actor"].as_str().unwrap_or(""),
        action = entry["action"].as_str().unwrap_or(""),
        source = entry["source"].as_str().unwrap_or(""),
        path = entry["path"].as_str().unwrap_or(""),
        changes = entry["diff"].as_array().map(|d| d.len()).unwrap_or(0)
    )
}

fn print_audit(data: &Value, input: &Input, export: bool) {
    if input.flag("json") && !export {
        print_json(data);
        return;
    }
    let Some(entries) = data["entries"].as_array() else {
        return;
    };
    let mut out = String::new();
    for entry in entries {
        if export {
            out.push_str(&serde_json::to_string(entry).unwrap_or_else(|_| "{}".to_string()));
            out.push_str(EOL);
        } else {
            out.push_str(&audit_line(entry));
        }
    }
    if entries.is_empty() && !export {
        out.push_str(&format!("(no audit entries){EOL}"));
    }
    write_stdout(&out);
}

fn print_diff(diff: &Value) {
    let Some(entries) = diff.as_array() else {
        return;
    };
    let mut out = String::new();
    if entries.is_empty() {
        out.push_str(&format!("  (no changes){EOL}"));
    }
    for entry in entries {
        let before = serde_json::to_string(&entry["before"]).unwrap_or_default();
        let after = serde_json::to_string(&entry["after"]).unwrap_or_default();
        out.push_str(&format!(
            "  {}: {} -> {}{EOL}",
            entry["path"].as_str().unwrap_or("/"),
            before.chars().take(120).collect::<String>(),
            after.chars().take(120).collect::<String>()
        ));
    }
    write_stdout(&out);
}

fn pad_line(text: &str, width: usize) -> String {
    let truncated: String = text.chars().take(width).collect();
    let len = truncated.chars().count();
    format!("| {truncated}{} |", " ".repeat(width.saturating_sub(len)))
}

fn visual_panel(data: &Value) -> String {
    let width = crate::term::columns().unwrap_or(80).clamp(40, 100);
    let inner = width.saturating_sub(4);
    let sandbox = &data["sandbox"];
    let caps = &data["capabilities"];
    let border = format!("+{}+", "-".repeat(width - 2));
    let mut rows = vec![
        "AflyxCode sandbox".to_string(),
        format!("workspace : {}", data["directory"].as_str().unwrap_or("")),
        format!(
            "policy    : {}",
            data["policyFile"].as_str().unwrap_or("(defaults)")
        ),
        format!(
            "profile   : {}",
            sandbox["profile"].as_str().unwrap_or("workspace")
        ),
        format!(
            "isolation : {}",
            caps["effective"].as_str().unwrap_or("workspace-confined")
        ),
        format!("degraded  : {}", caps["degraded"].as_bool().unwrap_or(true)),
        format!(
            "network   : {}",
            if sandbox["allowNetwork"].as_bool().unwrap_or(false) {
                "allowed"
            } else {
                "blocked (best effort)"
            }
        ),
        format!(
            "integrity : {}",
            if data["signed"].as_bool().unwrap_or(false) {
                "signed"
            } else {
                "unsigned"
            }
        ),
    ];
    if let Some(abi) = caps["landlockAbi"].as_u64() {
        rows.push(format!("landlock  : ABI {abi}"));
    }
    if let Some(notes) = caps["notes"].as_array() {
        for note in notes.iter().filter_map(Value::as_str) {
            rows.push(format!("note      : {note}"));
        }
    }
    let mut out = format!("{border}{EOL}");
    for row in rows {
        out.push_str(&pad_line(&row, inner));
        out.push_str(EOL);
    }
    out.push_str(&format!("{border}{EOL}"));
    out
}

pub async fn policy(global: &Global, input: &Input) -> anyhow::Result<i32> {
    let inner = async {
        let directory = directory_arg(input);
        if input.flag("prune") {
            let body = json!({
                "retentionDays": input.int("retentionDays").unwrap_or(90),
                "actor": input.str("actor").unwrap_or_else(|| "cli".to_string()),
                "source": input.str("source").unwrap_or_else(|| "cli".to_string()),
            });
            let data = call(
                global,
                input,
                "POST",
                "/api/security/policy/audit/prune",
                Some(body),
            )
            .await?;
            if input.flag("json") {
                print_json(&data);
            } else {
                write_stdout(&format!(
                    "pruned {} audit entr{} older than {} day(s){EOL}",
                    data["deleted"].as_u64().unwrap_or(0),
                    if data["deleted"].as_u64().unwrap_or(0) == 1 {
                        "y"
                    } else {
                        "ies"
                    },
                    data["retentionDays"].as_i64().unwrap_or(90)
                ));
            }
            return Ok::<(), anyhow::Error>(());
        }
        if input.flag("edit") {
            let raw_patch = input.str("patch").unwrap_or_default();
            let patch: Value = serde_json::from_str(&raw_patch)
                .map_err(|e| anyhow::anyhow!("--patch must be a JSON object: {e}"))?;
            if !patch.is_object() {
                anyhow::bail!("--patch must be a JSON object");
            }
            let confirm = input.flag("confirm");
            let endpoint = if confirm {
                "/api/security/policy/update"
            } else {
                "/api/security/policy/preview"
            };
            let body = json!({
                "directory": directory,
                "patch": patch,
                "confirm": confirm,
                "actor": input.str("actor").unwrap_or_else(|| "cli".to_string()),
                "source": input.str("source").unwrap_or_else(|| "cli".to_string()),
            });
            let data = call(global, input, "POST", endpoint, Some(body)).await?;
            if input.flag("json") {
                print_json(&data);
            } else {
                if confirm {
                    write_stdout(&format!(
                        "policy updated ({}){EOL}",
                        data["path"].as_str().unwrap_or("")
                    ));
                } else {
                    write_stdout(&format!("policy preview (no changes written){EOL}"));
                }
                print_diff(&data["diff"]);
                if !confirm {
                    write_stdout(&format!("re-run with --confirm to apply{EOL}"));
                }
            }
            return Ok::<(), anyhow::Error>(());
        }
        if input.flag("audit") {
            let export = input.flag("export");
            if input.flag("watch") {
                let url = audit_query(&directory, input, export);
                let mut last_id: i64 = 0;
                loop {
                    let data = call(global, input, "GET", &url, None).await?;
                    if let Some(entries) = data["entries"].as_array() {
                        let mut fresh: Vec<&Value> = entries
                            .iter()
                            .filter(|e| e["id"].as_i64().unwrap_or(0) > last_id)
                            .collect();
                        fresh.sort_by_key(|e| e["id"].as_i64().unwrap_or(0));
                        for entry in fresh {
                            last_id = entry["id"].as_i64().unwrap_or(last_id);
                            if export || input.flag("json") {
                                write_stdout(&format!(
                                    "{}{EOL}",
                                    serde_json::to_string(entry)
                                        .unwrap_or_else(|_| "{}".to_string())
                                ));
                            } else {
                                write_stdout(&audit_line(entry));
                            }
                        }
                    }
                    tokio::time::sleep(std::time::Duration::from_secs(1)).await;
                }
            }
            let url = audit_query(&directory, input, export);
            let data = call(global, input, "GET", &url, None).await?;
            print_audit(&data, input, export);
            return Ok::<(), anyhow::Error>(());
        }
        let data = fetch_policy(global, input).await?;
        if input.flag("json") {
            print_json(&data);
            return Ok::<(), anyhow::Error>(());
        }
        let sandbox = &data["sandbox"];
        let caps = &data["capabilities"];
        let mut out = String::new();
        out.push_str(&format!(
            "AflyxCode security policy{EOL}  workspace: {}{EOL}",
            data["directory"].as_str().unwrap_or("")
        ));
        out.push_str(&format!(
            "  policy file: {}{EOL}",
            data["policyFile"].as_str().unwrap_or("(defaults)")
        ));
        out.push_str(&format!(
            "  profile: {}{EOL}",
            sandbox["profile"].as_str().unwrap_or("workspace")
        ));
        out.push_str(&format!(
            "  max runtime: {}s{EOL}",
            sandbox["maxRuntimeSeconds"].as_u64().unwrap_or(0)
        ));
        out.push_str(&format!(
            "  max output: {} bytes{EOL}",
            sandbox["maxOutputBytes"].as_u64().unwrap_or(0)
        ));
        out.push_str(&format!(
            "  integrity: {}{EOL}",
            if data["signed"].as_bool().unwrap_or(false) {
                format!(
                    "signed ({})",
                    data["integritySha256"].as_str().unwrap_or("")
                )
            } else {
                "unsigned".to_string()
            }
        ));
        out.push_str(&format!(
            "  minimal environment: {}{EOL}",
            sandbox["minimalEnvironment"].as_bool().unwrap_or(true)
        ));
        out.push_str(&format!(
            "  network: {}{EOL}",
            if sandbox["allowNetwork"].as_bool().unwrap_or(false) {
                "allowed"
            } else {
                "blocked when isolation supports it"
            }
        ));
        out.push_str(&format!(
            "  effective isolation: {}{EOL}",
            caps["effective"].as_str().unwrap_or("workspace-confined")
        ));
        out.push_str(&format!(
            "  degraded: {}{EOL}",
            caps["degraded"].as_bool().unwrap_or(true)
        ));
        if let Some(abi) = caps["landlockAbi"].as_u64() {
            out.push_str(&format!("  landlock ABI: {abi}{EOL}"));
        }
        if let Some(notes) = caps["notes"].as_array() {
            for note in notes.iter().filter_map(Value::as_str) {
                out.push_str(&format!("  note: {note}{EOL}"));
            }
        }
        if let Some(statements) = data["vendorPolicy"]["statements"].as_array() {
            out.push_str(&format!(
                "  vendor permission statements: {} (evaluated by the vendor policy engine){EOL}",
                statements.len()
            ));
        }
        write_stdout(&out);
        Ok::<(), anyhow::Error>(())
    };
    match inner.await {
        Ok(()) => Ok(0),
        Err(error) => Ok(super::report(error)),
    }
}

pub async fn context(global: &Global, input: &Input, sub: &str) -> anyhow::Result<i32> {
    if sub != "plan" {
        anyhow::bail!("unknown context command: {sub}");
    }
    let inner = async {
        let body = json!({
            "directory": directory_arg(input),
            "budgetBytes": input.int("budgetBytes").map(|value| value as usize),
            "files": input.list("file"),
            "create": input.flag("create"),
            "overwrite": input.flag("overwrite"),
        });
        let data = call(global, input, "POST", "/api/context/plan", Some(body)).await?;
        if input.flag("json") {
            print_json(&data);
            return Ok::<(), anyhow::Error>(());
        }
        let mut out = String::new();
        out.push_str(&format!(
            "Context plan{EOL}  workspace: {}{EOL}  context file: {}{EOL}  budget: {} bytes, used: {} bytes{EOL}",
            data["directory"].as_str().unwrap_or(""),
            data["contextMdPath"].as_str().unwrap_or(".aflyx/context.md"),
            data["budgetBytes"].as_u64().unwrap_or(0),
            data["usedBytes"].as_u64().unwrap_or(0)
        ));
        if data["created"].as_bool() == Some(true) {
            out.push_str(&format!("  created .aflyx/context.md{EOL}"));
        }
        if let Some(sources) = data["sources"].as_array() {
            out.push_str(&format!("  sources:{EOL}"));
            for source in sources {
                let path = source["path"].as_str().unwrap_or("");
                let exists = source["exists"].as_bool().unwrap_or(false);
                let included = source["includedBytes"].as_u64().unwrap_or(0);
                let truncated = source["truncated"].as_bool().unwrap_or(false);
                out.push_str(&format!(
                    "    - {path}: {}{} ({} bytes included){EOL}",
                    if exists { "present" } else { "missing" },
                    if truncated { ", truncated" } else { "" },
                    included
                ));
            }
        }
        if let Some(warnings) = data["warnings"].as_array() {
            for warning in warnings.iter().filter_map(Value::as_str) {
                out.push_str(&format!("  warning: {warning}{EOL}"));
            }
        }
        write_stdout(&out);
        Ok::<(), anyhow::Error>(())
    };
    match inner.await {
        Ok(()) => Ok(0),
        Err(error) => Ok(super::report(error)),
    }
}

pub async fn sandbox(_global: &Global, input: &Input, sub: &str) -> anyhow::Result<i32> {
    match sub {
        "status" => sandbox_status(input),
        "exec" => sandbox_exec(input),
        other => anyhow::bail!("unknown sandbox command: {other}"),
    }
}

fn sandbox_status(input: &Input) -> anyhow::Result<i32> {
    let raw = directory_arg(input);
    let root = canonical_workspace(Path::new(&raw))?;
    let (config, policy_path) = SandboxConfig::load(&root)?;
    let caps = detect_capabilities();
    let signed = !config.integrity_sha256.is_empty();
    let data = json!({
        "directory": root.to_string_lossy(),
        "policyFile": policy_path.map(|p| p.to_string_lossy().into_owned()),
        "sandbox": config,
        "signed": signed,
        "capabilities": caps,
    });
    if input.flag("json") {
        print_json(&data);
        return Ok(0);
    }
    if input.flag("visual") {
        write_stdout(&visual_panel(&data));
        return Ok(0);
    }
    let mut out = String::new();
    out.push_str(&format!(
        "AflyxCode sandbox{EOL}  workspace: {}{EOL}  policy file: {}{EOL}  profile: {}{EOL}  effective isolation: {}{EOL}  degraded: {}{EOL}",
        data["directory"].as_str().unwrap_or(""),
        data["policyFile"].as_str().unwrap_or("(defaults)"),
        data["sandbox"]["profile"].as_str().unwrap_or("workspace"),
        data["capabilities"]["effective"].as_str().unwrap_or("workspace-confined"),
        data["capabilities"]["degraded"].as_bool().unwrap_or(true)
    ));
    if let Some(abi) = data["capabilities"]["landlockAbi"].as_u64() {
        out.push_str(&format!("  landlock ABI: {abi}{EOL}"));
    }
    if let Some(path) = data["capabilities"]["bwrapPath"].as_str() {
        out.push_str(&format!("  bwrap: {path}{EOL}"));
    }
    if let Some(path) = data["capabilities"]["prootPath"].as_str() {
        out.push_str(&format!("  proot: {path}{EOL}"));
    }
    write_stdout(&out);
    Ok(0)
}

fn sandbox_exec(input: &Input) -> anyhow::Result<i32> {
    let raw_workspace = input
        .str("workspace")
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(cwd);
    let root = canonical_workspace(Path::new(&raw_workspace))?;
    let (scratch, _sandbox_holder) = match input
        .str("scratch")
        .filter(|value| !value.trim().is_empty())
    {
        Some(raw) => (PathBuf::from(raw), None),
        None => {
            let sandbox = Sandbox::for_workspace(&root)?;
            let scratch = sandbox.scratch().to_path_buf();
            (scratch, Some(sandbox))
        }
    };
    let command = input.list("command");
    let Some((program, args)) = command.split_first() else {
        anyhow::bail!("missing command after --");
    };
    let mut env = Vec::new();
    for entry in input.list("env") {
        let Some((key, value)) = entry.split_once('=') else {
            anyhow::bail!("--env expects KEY=VALUE");
        };
        env.push((key.to_string(), value.to_string()));
    }
    let code = run_confined(&ExecRequest {
        workspace: root,
        scratch,
        cwd: input.str("cwd").map(PathBuf::from),
        require_isolation: input.flag("requireIsolation"),
        program: program.clone(),
        args: args.to_vec(),
        env,
    })?;
    Ok(code)
}
