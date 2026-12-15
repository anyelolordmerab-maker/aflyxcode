#![allow(dead_code)] // este binario comparte módulos con el daemon
#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;
mod acp;
mod acp_server;
mod agent_loop;
mod agent_pool;
mod agent_tools;
mod api_contract;
mod api_contract_generated;
mod automation;
mod checkpoints;
mod cli;
mod client;
mod config;
mod context_engine;
mod credentials;
mod cron;
mod dashboard;
mod error;
mod ext_compat;
mod extensions;
#[allow(dead_code)]
mod fuzzy;
mod hooks;
mod keymap;
mod local_automation;
mod lsp;
mod mcp;
mod mcp_auth;
mod mcp_client;
mod memory;
mod models;
mod monetization;
mod orchestrator;
mod pairing;
mod platform;
mod plugin_bridge;
mod policy;
#[allow(dead_code)]
mod prompt;
mod providers;
mod pty_pool;
mod qr;
mod repo_map;
mod router;
mod sandbox;
mod secrets;
mod server;
mod session_phases;
mod settings;
mod settings_catalog;
mod skill_layer;
mod store;
mod supervisor;
mod telemetry;
mod tool_registry;
mod tools;
mod tui;
mod voice;
mod workflow_authoring;
mod workflows_io;
mod workspace;
fn extract_command(argv: &[String]) -> Option<&str> {
    let value_flags = [
        "--config",
        "--server",
        "--prompt",
        "--log-level",
        "--session",
        "-s",
        "--effort",
        "--completions",
    ];
    let mut i = 0;
    while i < argv.len() {
        let a = &argv[i];
        if a == "--" {
            return argv.get(i + 1).map(String::as_str);
        }
        if value_flags.contains(&a.as_str()) {
            i += 2;
            continue;
        }
        if a.starts_with('-') {
            i += 1;
            continue;
        }
        return Some(a.as_str());
    }
    None
}

fn use_local_cli(argv: &[String]) -> bool {
    use std::io::IsTerminal as _;
    if argv.is_empty() {
        return !(std::io::stdin().is_terminal() && std::io::stdout().is_terminal());
    }
    if argv.iter().any(|a| a == "--help" || a == "-h") {
        return true;
    }
    let Some(cmd) = extract_command(argv) else {
        return true;
    };
    if cmd == "tui" && std::env::var_os("AFLYX_LEGACY_TUI").is_some() {
        return true;
    }
    match cmd {
        "new" | "port" | "reverse" | "diff" | "settings" | "checkpoint" | "lsp" | "agent"
        | "plugins" | "skills" | "status" | "capabilities" | "policy" | "workflows"
        | "workflow-create" | "workflow-validate" | "workflows-export" | "workflows-import"
        | "approve" | "workflow-run" | "run-workflow" | "mcp-tools" | "mcp-call" | "disable"
        | "runs" | "events" | "providers" | "connect" | "pair" | "completions" | "acp-server"
        | "code" | "post" | "service" | "auth" => true,
        "models" | "stats" => argv.iter().any(|a| a == "--json"),
        "tui" => false,
        _ => false,
    }
}

fn map_core_args(mut argv: Vec<String>) -> Vec<String> {
    if let Some(pos) = argv.iter().position(|a| a == "tui") {
        argv.remove(pos);
    }
    argv
}

fn main() {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    if use_local_cli(&argv) {
        let rt = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .expect("tokio runtime");
        if let Err(e) = rt.block_on(cli::run()) {
            eprintln!("Error: {e:?}");
            std::process::exit(1);
        }
        return;
    }
    aflyx_cli::main_with_argv(map_core_args(argv));
}
