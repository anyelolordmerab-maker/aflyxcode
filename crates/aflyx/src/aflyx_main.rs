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
    let Some(cmd) = extract_command(argv) else {
        // Root help remains on the compatibility CLI until the remaining legacy commands are migrated.
        return true;
    };
    if argv.iter().any(|a| a == "--help" || a == "-h") {
        return matches!(
            cmd,
            "new"
                | "port"
                | "reverse"
                | "diff"
                | "settings"
                | "checkpoint"
                | "agent"
                | "plugins"
                | "skills"
                | "status"
                | "capabilities"
                | "mcp-tools"
                | "mcp-call"
                | "events"
                | "providers"
                | "pair"
                | "completions"
                | "code"
                | "post"
        );
    }
    if cmd == "tui" && std::env::var_os("AFLYX_LEGACY_TUI").is_some() {
        return true;
    }
    match cmd {
        "new" | "port" | "reverse" | "diff" | "settings" | "checkpoint" | "agent" | "plugins"
        | "skills" | "status" | "capabilities" | "mcp-tools" | "mcp-call" | "events"
        | "providers" | "pair" | "completions" | "code" | "post" => true,
        "models" | "stats" => argv.iter().any(|a| a == "--json"),
        "tui" => false,
        _ => false,
    }
}

fn command_index(argv: &[String]) -> Option<usize> {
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
        let arg = &argv[i];
        if arg == "--" {
            return (i + 1 < argv.len()).then_some(i + 1);
        }
        if value_flags.contains(&arg.as_str()) {
            i += 2;
            continue;
        }
        if arg.starts_with('-') {
            i += 1;
            continue;
        }
        return Some(i);
    }
    None
}

fn map_core_args(mut argv: Vec<String>) -> Vec<String> {
    // Move the legacy Aflyx workflow aliases onto the vendor-backed CLI. The
    // target commands call /api/workflow and execute through the shared Engine;
    // do not route these operations through the old Store or local executor.
    if let Some(pos) = command_index(&argv) {
        let alias = argv[pos].as_str();
        let mapped = match alias {
            "workflows" => Some(vec!["workflow".to_string(), "list".to_string()]),
            "workflow-create" => Some(vec!["workflow".to_string(), "create".to_string()]),
            "workflows-export" => Some(vec!["workflow".to_string(), "export-yaml".to_string()]),
            "workflows-import" => Some(vec!["workflow".to_string(), "import-yaml".to_string()]),
            "workflow-validate" => Some(vec!["workflow".to_string(), "validate".to_string()]),
            "workflow-run" | "run-workflow" => {
                Some(vec!["workflow".to_string(), "run".to_string()])
            }
            "disable" => Some(vec!["workflow".to_string(), "disable".to_string()]),
            "approve" => Some(vec!["workflow".to_string(), "approve".to_string()]),
            // The old ACP server only echoed prompts; route the alias to the real vendor ACP adapter.
            "acp-server" => Some(vec!["acp".to_string()]),
            "connect" => Some(vec!["auth".to_string(), "login".to_string()]),
            "runs" => Some(vec!["workflow".to_string(), "runs".to_string()]),
            _ => None,
        };
        if let Some(mut prefix) = mapped {
            prefix.extend(argv.drain(pos + 1..));
            argv.truncate(pos);
            argv.extend(prefix);
        }
    }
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

#[cfg(test)]
mod tests {
    use super::map_core_args;

    #[test]
    fn legacy_migration_command_and_help_use_the_vendor_cli() {
        assert!(!super::use_local_cli(&[
            "migrate".into(),
            "legacy".into(),
            "/data/legacy.sqlite".into(),
        ]));
        assert!(!super::use_local_cli(&[
            "migrate".into(),
            "legacy".into(),
            "--help".into(),
        ]));
    }

    #[test]
    fn legacy_workflow_aliases_use_the_vendor_cli() {
        assert_eq!(
            map_core_args(vec!["workflows".into()]),
            vec!["workflow".to_string(), "list".to_string()]
        );
        assert_eq!(
            map_core_args(vec!["workflow-create".into(), "build.yaml".into()]),
            vec![
                "workflow".to_string(),
                "create".to_string(),
                "build.yaml".to_string()
            ]
        );
        assert_eq!(
            map_core_args(vec!["workflow-validate".into(), "build.yaml".into()]),
            vec![
                "workflow".to_string(),
                "validate".to_string(),
                "build.yaml".to_string()
            ]
        );
        assert_eq!(
            map_core_args(vec!["workflow-run".into(), "wf_123".into()]),
            vec![
                "workflow".to_string(),
                "run".to_string(),
                "wf_123".to_string()
            ]
        );
        assert_eq!(
            map_core_args(vec!["run-workflow".into(), "wf_123".into()]),
            vec!["workflow", "run", "wf_123"]
        );
        assert_eq!(
            map_core_args(vec!["disable".into(), "wf_123".into()]),
            vec![
                "workflow".to_string(),
                "disable".to_string(),
                "wf_123".to_string()
            ]
        );
        assert_eq!(
            map_core_args(vec!["runs".into(), "wf_123".into()]),
            vec![
                "workflow".to_string(),
                "runs".to_string(),
                "wf_123".to_string()
            ]
        );
    }

    #[test]
    fn legacy_workflow_bundle_aliases_use_vendor_workflow_commands() {
        assert_eq!(
            map_core_args(vec!["workflows-export".into()]),
            vec!["workflow".to_string(), "export-yaml".to_string()]
        );
        assert_eq!(
            map_core_args(vec!["workflows-import".into(), "bundle.yaml".into()]),
            vec![
                "workflow".to_string(),
                "import-yaml".to_string(),
                "bundle.yaml".to_string()
            ]
        );
        assert!(!super::use_local_cli(&["workflows-export".into()]));
        assert!(!super::use_local_cli(&["workflows-import".into()]));
    }

    #[test]
    fn legacy_workflow_approval_alias_uses_vendor_workflow_command() {
        assert_eq!(
            map_core_args(vec!["approve".into(), "wf_123".into()]),
            vec![
                "workflow".to_string(),
                "approve".to_string(),
                "wf_123".to_string()
            ]
        );
        assert!(!super::use_local_cli(&["approve".into()]));
    }

    #[test]
    fn legacy_lsp_command_uses_vendor_lsp_client() {
        assert!(!super::use_local_cli(&["lsp".into(), "status".into()]));
        assert_eq!(
            map_core_args(vec![
                "lsp".into(),
                "query".into(),
                "hover".into(),
                "file.rs".into()
            ]),
            vec![
                "lsp".to_string(),
                "query".to_string(),
                "hover".to_string(),
                "file.rs".to_string()
            ]
        );
    }

    #[test]
    fn legacy_connect_alias_and_vendor_auth_use_canonical_cli() {
        assert_eq!(
            map_core_args(vec!["connect".into(), "github".into()]),
            vec![
                "auth".to_string(),
                "login".to_string(),
                "github".to_string()
            ]
        );
        assert!(super::use_local_cli(&["plugins".into(), "list".into()]));
        assert!(!super::use_local_cli(&["auth".into(), "list".into()]));
    }

    #[test]
    fn legacy_acp_server_alias_uses_vendor_acp_adapter() {
        assert_eq!(
            map_core_args(vec!["acp-server".into()]),
            vec!["acp".to_string()]
        );
        assert!(!super::use_local_cli(&["acp-server".into()]));
    }

    #[test]
    fn workflow_alias_mapping_preserves_global_options() {
        assert_eq!(
            map_core_args(vec![
                "--config".into(),
                "aflyx.toml".into(),
                "workflow-run".into(),
                "wf_123".into(),
            ]),
            vec![
                "--config".to_string(),
                "aflyx.toml".to_string(),
                "workflow".to_string(),
                "run".to_string(),
                "wf_123".to_string(),
            ]
        );
    }
}
