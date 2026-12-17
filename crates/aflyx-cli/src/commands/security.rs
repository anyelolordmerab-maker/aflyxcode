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

pub async fn policy(global: &Global, input: &Input) -> anyhow::Result<i32> {
    let inner = async {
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
    let data = json!({
        "directory": root.to_string_lossy(),
        "policyFile": policy_path.map(|p| p.to_string_lossy().into_owned()),
        "sandbox": config,
        "capabilities": caps,
    });
    if input.flag("json") {
        print_json(&data);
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
