//! Render y flujos reales de los comandos TUI de orquestación contra un servidor HTTP mock.

use super::catchup225_tests::{Handler, drive_until, flow};
use super::tests::render;
use serde_json::{Value, json};
use std::sync::Arc;

fn route() -> Handler {
    Arc::new(|method: &str, path: &str| match (method, path) {
        ("GET", "/api/security/policy") => (
            200,
            json!({"data": {
                "directory": "/workspace",
                "policyFile": null,
                "sandbox": {"profile": "workspace", "maxRuntimeSeconds": 300},
                "capabilities": {"effective": "landlock", "degraded": false, "landlockAbi": 4, "notes": []},
                "vendorPolicy": {"statements": [{"permission": "edit", "action": "deny"}]}
            }}),
        ),
        ("GET", "/api/lsp") => (
            200,
            json!({"data": {
                "workspace": "/workspace",
                "enabled": true,
                "servers": [
                    {
                        "id": "mock",
                        "source": "config",
                        "command": ["python3", "mock_lsp.py"],
                        "extensions": [".txt"],
                        "available": true,
                        "disabled": false,
                        "running": true
                    },
                    {
                        "id": "rust-analyzer",
                        "source": "builtin",
                        "command": ["rust-analyzer"],
                        "extensions": [".rs"],
                        "available": false,
                        "disabled": false,
                        "running": false
                    }
                ]
            }}),
        ),
        ("POST", "/api/lsp/query") => (
            200,
            json!({"data": {
                "server": "mock",
                "source": "config",
                "operation": "hover",
                "path": "doc.txt",
                "line": 1,
                "character": 1,
                "result": {"contents": {"kind": "markdown", "value": "Mock hover SERVER-REQUEST-OK at 0:0"}}
            }}),
        ),
        ("POST", "/api/lsp/problems") => (
            200,
            json!({"data": {
                "workspace": "/workspace",
                "entries": [{
                    "path": "doc.txt",
                    "line": 2,
                    "character": 1,
                    "severity": 1,
                    "message": "mock broken token",
                    "source": "mock-lsp",
                    "server": "mock"
                }],
                "files": 1,
                "truncated": false,
                "errors": []
            }}),
        ),
        ("POST", "/api/lsp/view") => (
            200,
            json!({"data": {
                "path": "doc.txt",
                "content": "hello world\nBROKEN here\n",
                "diagnostics": [{
                    "path": "doc.txt",
                    "line": 2,
                    "character": 1,
                    "severity": 1,
                    "message": "mock broken token",
                    "source": "mock-lsp",
                    "server": "mock"
                }],
                "diagnostics_error": null
            }}),
        ),
        ("GET", "/api/workflow") => (
            200,
            json!({"data": [{
                "id": "wf_1",
                "spec": "name: demo\ntrigger: { type: manual }\nactions: []",
                "approved": true,
                "enabled": true,
                "next_run_at": 1_700_000_000_000_i64
            }]}),
        ),
        ("POST", "/api/workflow/wf_1/run") => (
            200,
            json!({"data": {
                "id": "run_1",
                "run_id": "run_1",
                "success": true,
                "actions": [
                    {"index": 0, "kind": "delay", "success": true},
                    {"index": 1, "kind": "write_file", "success": false, "error": "disk full"}
                ],
                "error": null
            }}),
        ),
        ("GET", "/api/task") => (
            200,
            json!({"data": [{
                "id": "task_1",
                "title": "Portar vendor",
                "state": "pending",
                "attempts": 1,
                "max_attempts": 3
            }]}),
        ),
        ("GET", "/api/memory") => (
            200,
            json!({"data": [{
                "id": "mem_1",
                "kind": "fact",
                "content": "AflyxCode ejecuta Rust nativo"
            }]}),
        ),
        ("GET", "/api/cron/next") => (
            200,
            json!({"data": {"next": "2026-12-16T10:00:00+00:00", "next_ms": 1_800_000_000_000_i64}}),
        ),
        _ => (404, Value::Null),
    })
}

fn assert_contains(lines: &[String], needle: &str) {
    assert!(
        lines.iter().any(|line| line.contains(needle)),
        "no se encontró {needle:?} en:\n{}",
        lines.join("\n")
    );
}

#[tokio::test]
async fn policy_command_fetches_and_renders_dialog() {
    let (mut app, mut rx, log) = flow(route()).await;
    app.run_command("aflyx.policy", None);
    drive_until(&mut app, &mut rx, 1000, |app| !app.dialogs.is_empty()).await;
    assert_eq!(log.calls(), vec!["GET /api/security/policy"]);
    let lines = render(&mut app, 110, 32);
    assert_contains(&lines, "Security policy");
    assert_contains(&lines, "effective isolation: landlock");
    assert_contains(&lines, "degraded: false");
}

#[tokio::test]
async fn lsp_command_fetches_and_renders_dialog() {
    let (mut app, mut rx, log) = flow(route()).await;
    app.run_command("aflyx.lsp", None);
    drive_until(&mut app, &mut rx, 1000, |app| !app.dialogs.is_empty()).await;
    assert_eq!(log.calls(), vec!["GET /api/lsp"]);
    let lines = render(&mut app, 110, 32);
    assert_contains(&lines, "LSP servers");
    assert_contains(&lines, "enabled: true");
    assert_contains(&lines, "[OK] mock [config] (running)");
    assert_contains(&lines, "[MISS] rust-analyzer [builtin]");
}

#[tokio::test]
async fn workflows_command_fetches_and_renders_dialog() {
    let (mut app, mut rx, log) = flow(route()).await;
    app.run_command("aflyx.workflows", None);
    drive_until(&mut app, &mut rx, 1000, |app| !app.dialogs.is_empty()).await;
    assert_eq!(log.calls(), vec!["GET /api/workflow"]);
    let lines = render(&mut app, 110, 32);
    assert_contains(&lines, "Workflows");
    assert_contains(&lines, "wf_1");
    assert_contains(&lines, "demo");
    assert_contains(&lines, "approved=true");
    assert_contains(&lines, "enabled=true");
}

#[tokio::test]
async fn workflow_run_command_renders_success_and_action_failures() {
    let (mut app, mut rx, log) = flow(route()).await;
    app.run_command("aflyx.workflow_run", Some("wf_1 extra-ignored".to_string()));
    drive_until(&mut app, &mut rx, 1000, |app| !app.dialogs.is_empty()).await;
    assert_eq!(log.calls(), vec!["POST /api/workflow/wf_1/run"]);
    let lines = render(&mut app, 110, 32);
    assert_contains(&lines, "Workflow run");
    assert_contains(&lines, "success: true");
    assert_contains(&lines, "run: run_1");
    assert_contains(&lines, "#0 delay success=true");
    assert_contains(&lines, "#1 write_file success=false disk full");
    // El argumento ausente no llama al servidor y muestra el uso.
    let (mut app, mut rx, log) = flow(route()).await;
    app.run_command("aflyx.workflow_run", None);
    let lines = render(&mut app, 110, 32);
    assert_contains(&lines, "Usage: /workflow-run <workflow-id>");
    assert!(log.calls().is_empty());
    let _ = &mut rx;
}

#[tokio::test]
async fn tasks_memories_and_cron_commands_fetch_and_render() {
    let (mut app, mut rx, log) = flow(route()).await;
    app.run_command("aflyx.tasks", None);
    drive_until(&mut app, &mut rx, 1000, |app| !app.dialogs.is_empty()).await;
    let lines = render(&mut app, 110, 32);
    assert_contains(&lines, "Task queue");
    assert_contains(&lines, "task_1");
    assert_contains(&lines, "[pending] Portar vendor");
    assert_contains(&lines, "attempts=1/3");
    assert_eq!(log.calls(), vec!["GET /api/task"]);

    let (mut app, mut rx, log) = flow(route()).await;
    app.run_command("aflyx.memories", None);
    drive_until(&mut app, &mut rx, 1000, |app| !app.dialogs.is_empty()).await;
    let lines = render(&mut app, 110, 32);
    assert_contains(&lines, "Memories");
    assert_contains(&lines, "mem_1");
    assert_contains(&lines, "(fact) AflyxCode ejecuta Rust nativo");
    assert_eq!(log.calls(), vec!["GET /api/memory"]);

    let (mut app, mut rx, log) = flow(route()).await;
    app.run_command("aflyx.cron_next", Some("*/5 * * * *".to_string()));
    drive_until(&mut app, &mut rx, 1000, |app| !app.dialogs.is_empty()).await;
    let lines = render(&mut app, 110, 32);
    assert_contains(&lines, "Cron next run");
    assert_contains(&lines, "2026-12-16T10:00:00+00:00");
    assert_eq!(log.calls(), vec!["GET /api/cron/next"]);
}

#[tokio::test]
async fn command_palette_lists_orchestration_commands() {
    let (mut app, mut rx, _log) = flow(route()).await;
    app.run_command("command.palette.show", None);
    drive_until(&mut app, &mut rx, 1000, |app| !app.dialogs.is_empty()).await;
    // La paleta se renderiza sin errores y las entradas nuevas están registradas en el catálogo.
    let _ = render(&mut app, 110, 32);
    let ids: Vec<String> = app
        .commands()
        .into_iter()
        .map(|command| command.id)
        .collect();
    for expected in [
        "aflyx.workflows",
        "aflyx.workflow_run",
        "aflyx.tasks",
        "aflyx.memories",
        "aflyx.cron_next",
    ] {
        assert!(
            ids.iter().any(|id| id.as_str() == expected),
            "falta {expected} en {ids:?}"
        );
    }
}

#[tokio::test]
async fn lsp_query_and_problems_commands_render_real_sections() {
    let (mut app, mut rx, log) = flow(route()).await;
    app.run_command("aflyx.lsp", Some("hover doc.txt 1 1".to_string()));
    drive_until(&mut app, &mut rx, 1000, |app| !app.dialogs.is_empty()).await;
    assert_eq!(log.calls(), vec!["POST /api/lsp/query"]);
    let lines = render(&mut app, 110, 32);
    assert_contains(&lines, "LSP hover");
    assert_contains(&lines, "Mock hover SERVER-REQUEST-OK");
    app.dialogs.clear();

    let (mut app, mut rx, log) = flow(route()).await;
    app.run_command("aflyx.problems", None);
    drive_until(&mut app, &mut rx, 1000, |app| !app.dialogs.is_empty()).await;
    assert_eq!(log.calls(), vec!["POST /api/lsp/problems"]);
    let lines = render(&mut app, 110, 32);
    assert_contains(&lines, "Problems");
    assert_contains(&lines, "Scanned 1 file");
    assert_contains(&lines, "doc.txt:2:1");
    assert_contains(&lines, "mock broken token");
}

#[tokio::test]
async fn view_command_shows_gutter_and_diagnostics_for_file() {
    let (mut app, mut rx, log) = flow(route()).await;
    app.run_command("aflyx.view", Some("doc.txt".to_string()));
    drive_until(&mut app, &mut rx, 1000, |app| !app.dialogs.is_empty()).await;
    assert_eq!(log.calls(), vec!["POST /api/lsp/view"]);
    let lines = render(&mut app, 110, 32);
    assert_contains(&lines, "View doc.txt");
    assert_contains(&lines, "1   hello world");
    assert_contains(&lines, "2 ! BROKEN here");
    assert_contains(&lines, "doc.txt:2:1 mock broken token");
}
