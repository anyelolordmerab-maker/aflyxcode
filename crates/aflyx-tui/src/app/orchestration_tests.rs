//! Render y flujos reales de los comandos TUI de orquestación contra un servidor HTTP mock.

use super::catchup225_tests::{Handler, drive_until, flow};
use super::tests::{render, render_buf};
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
        ("POST", "/api/lsp/save") => (
            200,
            json!({"data": {
                "path": "doc.txt",
                "changed": true,
                "diff": "--- a/doc.txt\n+++ b/doc.txt\n@@ -1,2 +1,2 @@\n hello world\n-BROKEN here\n+BROKEN here fixed\n",
                "token": "confirm-token",
                "applied": true,
                "bytes": 29,
                "lines": 2,
                "delta": {"added": 1, "removed": 1}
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
        ("GET", "/api/workflow/wf_1") => (
            200,
            json!({"data": {
                "id": "wf_1",
                "spec": "name: demo",
                "graph_json": serde_json::to_string(&json!({
                    "version": 2,
                    "nodes": [
                        {"id": "start", "kind": "action", "retry": {"maxAttempts": 2}},
                        {"id": "gate", "kind": "condition"}
                    ],
                    "edges": [{"from": "start", "to": "gate", "fromPort": "default"}]
                })).unwrap(),
                "approved": true,
                "enabled": true
            }}),
        ),
        ("GET", "/api/workflow-run/run_1/nodes") => (
            200,
            json!({"data": {
                "runId": "run_1",
                "nodes": [{
                    "nodePath": "start",
                    "node_path": "start",
                    "status": "succeeded",
                    "attempt": 1,
                    "durationMs": 12,
                    "duration_ms": 12,
                    "error": null
                }]
            }}),
        ),
        ("GET", "/api/approval") => (
            200,
            json!({"data": [{
                "id": "ap_1",
                "run_id": "run_1",
                "workflow_id": "wf_1",
                "revision": 2,
                "node_id": "confirm",
                "status": "pending",
                "message": "desplegar cambios",
                "risk": "high"
            }]}),
        ),
        ("POST", "/api/approval/ap_1/approve") => (
            200,
            json!({"data": {
                "approval": {"id": "ap_1", "status": "approved"},
                "status": "approved",
                "result": {"success": true}
            }}),
        ),
        ("POST", "/api/memory/hybrid") => (
            200,
            json!({"data": {
                "providerFallback": true,
                "weights": {"semantic": 0.65, "lexical": 0.35},
                "hits": [{
                    "id": "mem_1",
                    "content": "AflyxCode ejecuta Rust nativo",
                    "score": 0.91,
                    "lexicalScore": 0.8,
                    "semanticScore": 0.95,
                    "model": "hash-v1",
                    "fallback": true
                }]
            }}),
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

/// Renderiza `app` en un buffer exacto `w`×`h` y devuelve las filas visibles junto al buffer.
fn render_exact(app: &mut super::App, w: u16, h: u16) -> (Vec<String>, ratatui::buffer::Buffer) {
    let buf = render_buf(app, w, h);
    let lines = (0..h)
        .map(|y| {
            let mut line = String::new();
            for x in 0..w {
                line.push_str(buf[(x, y)].symbol());
            }
            line.trim_end().to_string()
        })
        .collect();
    (lines, buf)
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
    assert_contains(&lines, "Edit doc.txt [NORMAL] 1:1");
    assert_contains(&lines, "1   hello world");
    assert_contains(&lines, "2 ! BROKEN here");
    assert_contains(&lines, "w:save");

    // Mínimo visual Termux 40x12: el editor cabe y conserva el gutter.
    let small = render(&mut app, 40, 12);
    assert_contains(&small, "Edit doc.txt");
    assert_contains(&small, "hello world");

    // Salir sin cambios cierra directamente.
    app.on_key(crate::keymap::Stroke::key("q"));
    assert!(app.dialogs.is_empty());
}

#[tokio::test]
async fn editor_render_matrix_fits_sizes_40x12_60x20_80x24_120x40() {
    let (mut app, mut rx, log) = flow(route()).await;
    app.run_command("aflyx.view", Some("doc.txt".to_string()));
    drive_until(&mut app, &mut rx, 1000, |app| !app.dialogs.is_empty()).await;
    assert_eq!(log.calls(), vec!["POST /api/lsp/view"]);

    // El editor usa Dialog con Size::Medium (60) y el ancho se limita a area-2
    // (DIALOG_INSET=3). La pista larga mide 79 columnas: a 40x12 el diálogo mide 38
    // (inner=32 < 46) y debe usar la corta; en 60x20/80x24/120x40 inner>=46.
    let cases: [(u16, u16, bool); 4] = [
        (40, 12, true),
        (60, 20, false),
        (80, 24, false),
        (120, 40, false),
    ];
    for (w, h, short_hint) in cases {
        let (lines, buf) = render_exact(&mut app, w, h);
        assert_eq!(
            (buf.area.width, buf.area.height),
            (w, h),
            "el buffer debe medir exactamente {w}x{h}"
        );
        assert_eq!(lines.len(), h as usize, "filas renderizadas en {w}x{h}");
        for (row, line) in lines.iter().enumerate() {
            assert!(
                line.chars().count() <= w as usize,
                "{w}x{h}: la fila {row} excede el ancho: {line:?}"
            );
        }

        // Encabezado/estado del editor, contenido y marcador de diagnóstico en el gutter.
        assert_contains(&lines, "Edit doc.txt [NORMAL] 1:1");
        assert_contains(&lines, "hello world");
        assert_contains(&lines, "2 ! BROKEN here");

        if short_hint {
            assert_contains(&lines, "i:edit w:save d:def q:close");
            assert!(
                !lines.iter().any(|line| line.contains("h:hover")),
                "{w}x{h}: inner<46 no debe mostrar la pista larga:\n{}",
                lines.join("\n")
            );
        } else {
            // La pista larga se recorta al ancho interior, pero su prefijo sigue visible
            // y nunca se degrada a la forma corta.
            assert_contains(&lines, "w:save q:close i:edit d:def h:hover r:refs s:syms");
            assert!(
                !lines.iter().any(|line| line.contains("i:edit w:save")),
                "{w}x{h}: inner>=46 no debe usar la pista corta:\n{}",
                lines.join("\n")
            );
        }
    }
}

#[tokio::test]
async fn editor_edits_undo_redo_and_requires_diff_approval_before_saving() {
    use crate::keymap::Stroke;
    let (mut app, mut rx, log) = flow(route()).await;
    app.run_command("aflyx.view", Some("doc.txt".to_string()));
    drive_until(&mut app, &mut rx, 1000, |app| !app.dialogs.is_empty()).await;

    // Insertar al final de la línea 2 y comprobar el marcador de cambios.
    app.on_key(Stroke::key("i"));
    app.on_key(Stroke::key("down"));
    app.on_key(Stroke::key("end"));
    for ch in " fixed".chars() {
        app.on_key(Stroke::key(&ch.to_string()));
    }
    let lines = render(&mut app, 110, 32);
    assert_contains(&lines, "Edit doc.txt [INSERT*] 2:18");
    assert_contains(&lines, "BROKEN here fixed");
    // Undo/redo nativos con teclas sin Ctrl.
    app.on_key(Stroke::key("escape"));
    app.on_key(Stroke::key("u"));
    let lines = render(&mut app, 110, 32);
    assert_contains(&lines, "BROKEN here");
    assert!(!lines.iter().any(|line| line.contains("BROKEN here fixed")));
    app.on_key(Stroke::key("U"));
    let lines = render(&mut app, 110, 32);
    assert_contains(&lines, "BROKEN here fixed");

    // w abre la vista de diff; el fichero aún no se ha escrito.
    app.on_key(Stroke::key("w"));
    drive_until(&mut app, &mut rx, 1000, |app| {
        app.dialogs
            .last()
            .is_some_and(|dialog| dialog.purpose == "editor-diff")
    })
    .await;
    assert_eq!(
        log.calls(),
        vec!["POST /api/lsp/view", "POST /api/lsp/save"]
    );
    let lines = render(&mut app, 110, 32);
    assert_contains(&lines, "Review changes: doc.txt");
    assert_contains(&lines, "Approve saving doc.txt (+1 -1)");
    assert_contains(&lines, "-BROKEN here");
    assert_contains(&lines, "+BROKEN here fixed");

    // q cancela la aprobación y vuelve al editor con los cambios intactos.
    app.on_key(Stroke::key("q"));
    assert_eq!(
        app.dialogs.last().map(|dialog| dialog.purpose.as_str()),
        Some("editor")
    );
    app.on_key(Stroke::key("w"));
    drive_until(&mut app, &mut rx, 1000, |app| {
        app.dialogs
            .last()
            .is_some_and(|dialog| dialog.purpose == "editor-diff")
    })
    .await;
    // w en el diff aplica el guardado con el token de confirmación.
    app.on_key(Stroke::key("w"));
    drive_until(&mut app, &mut rx, 1000, |app| {
        log.calls().len() >= 5
            && app
                .dialogs
                .last()
                .is_some_and(|dialog| dialog.purpose == "editor")
    })
    .await;
    assert_eq!(
        log.calls(),
        vec![
            "POST /api/lsp/view",
            "POST /api/lsp/save",
            "POST /api/lsp/save",
            "POST /api/lsp/save",
            "POST /api/lsp/view"
        ]
    );
    let lines = render(&mut app, 110, 32);
    assert_contains(&lines, "Edit doc.txt [NORMAL] 2:18");
    assert!(!lines.iter().any(|line| line.contains("[NORMAL*]")));
    assert_contains(&lines, "BROKEN here fixed");
}

#[tokio::test]
async fn editor_discard_requires_confirmation_and_can_cancel() {
    use crate::keymap::Stroke;
    let (mut app, mut rx, _log) = flow(route()).await;
    app.run_command("aflyx.view", Some("doc.txt".to_string()));
    drive_until(&mut app, &mut rx, 1000, |app| !app.dialogs.is_empty()).await;
    app.on_key(Stroke::key("i"));
    app.on_key(Stroke::key("x"));
    app.on_key(Stroke::key("escape"));
    app.on_key(Stroke::key("q"));
    let lines = render(&mut app, 110, 32);
    assert_contains(&lines, "Discard unsaved changes?");
    assert_eq!(
        app.dialogs.last().map(|dialog| dialog.purpose.as_str()),
        Some("editor-discard")
    );
    // Confirmar con el botón por defecto (No) vuelve al editor.
    app.on_key(Stroke::key("return"));
    assert_eq!(
        app.dialogs.last().map(|dialog| dialog.purpose.as_str()),
        Some("editor")
    );
    // Toggle con Tab y confirmar descarta y cierra el editor.
    app.on_key(Stroke::key("q"));
    app.on_key(Stroke::key("tab"));
    app.on_key(Stroke::key("return"));
    assert!(app.dialogs.is_empty());
}

#[tokio::test]
async fn editor_lsp_navigation_hover_symbols_references_and_problems() {
    use crate::keymap::Stroke;
    use std::sync::atomic::{AtomicUsize, Ordering};
    let queries = Arc::new(AtomicUsize::new(0));
    let views = Arc::new(AtomicUsize::new(0));
    let q = queries.clone();
    let v = views.clone();
    let handler: Handler = Arc::new(move |method: &str, path: &str| match (method, path) {
        ("POST", "/api/lsp/view") => {
            if v.fetch_add(1, Ordering::SeqCst) == 0 {
                (
                    200,
                    json!({"data": {
                        "path": "doc.txt",
                        "content": "hello world\nBROKEN here\n",
                        "diagnostics": [{
                            "path": "doc.txt", "line": 2, "character": 1, "severity": 1,
                            "message": "mock broken token", "source": "mock-lsp", "server": "mock"
                        }],
                        "diagnostics_error": null
                    }}),
                )
            } else {
                (
                    200,
                    json!({"data": {
                        "path": "other.txt",
                        "content": "line one\nline two\nline three\nline four\nline five\nother target\n",
                        "diagnostics": [],
                        "diagnostics_error": null
                    }}),
                )
            }
        }
        ("POST", "/api/lsp/query") => {
            let n = q.fetch_add(1, Ordering::SeqCst);
            match n {
                0 => (
                    200,
                    json!({"data": {"operation": "hover", "result": {"contents": "Mock hover for editor"}}}),
                ),
                1 => (
                    200,
                    json!({"data": {"operation": "definition", "result": [{
                        "uri": "file:///workspace/other.txt",
                        "range": {"start": {"line": 5, "character": 2}}
                    }]}}),
                ),
                2 => (
                    200,
                    json!({"data": {"operation": "references", "result": [
                        {"uri": "file:///workspace/other.txt", "range": {"start": {"line": 1, "character": 0}}},
                        {"uri": "/workspace/other.txt", "range": {"start": {"line": 4, "character": 1}}}
                    ]}}),
                ),
                _ => (
                    200,
                    json!({"data": {"operation": "symbols", "result": [{
                        "name": "main", "kind": 12,
                        "location": {"uri": "file:///workspace/other.txt", "range": {"start": {"line": 0, "character": 0}}}
                    }]}}),
                ),
            }
        }
        ("POST", "/api/lsp/problems") => (
            200,
            json!({"data": {
                "workspace": "/workspace", "files": 1, "truncated": false, "errors": [],
                "entries": [{
                    "path": "doc.txt", "line": 2, "character": 1, "severity": 1,
                    "message": "mock broken token", "source": "mock-lsp", "server": "mock"
                }]
            }}),
        ),
        _ => (404, Value::Null),
    });
    let (mut app, mut rx, log) = flow(handler).await;
    app.run_command("aflyx.view", Some("doc.txt".to_string()));
    drive_until(&mut app, &mut rx, 1000, |app| !app.dialogs.is_empty()).await;

    // h: hover como nota temporal sobre el editor.
    app.on_key(Stroke::key("h"));
    drive_until(&mut app, &mut rx, 1000, |app| {
        app.dialogs
            .last()
            .is_some_and(|dialog| dialog.purpose == "editor-note")
    })
    .await;
    let lines = render(&mut app, 110, 32);
    assert_contains(&lines, "hover doc.txt");
    assert_contains(&lines, "Mock hover for editor");
    app.on_key(Stroke::key("q"));
    assert_eq!(
        app.dialogs.last().map(|dialog| dialog.purpose.as_str()),
        Some("editor")
    );

    // d: definición única -> navega al fichero destino en línea:columna reales.
    app.on_key(Stroke::key("d"));
    drive_until(&mut app, &mut rx, 1000, |app| {
        app.dialogs.len() >= 2
            && matches!(&app.dialogs.last().unwrap().body, super::super::ui::dialog::Body::Editor(e) if e.path == "other.txt")
    })
    .await;
    let lines = render(&mut app, 110, 32);
    assert_contains(&lines, "Edit other.txt [NORMAL] 6:3");
    assert_contains(&lines, "other target");
    // q cierra el destino y devuelve el editor original saneado.
    app.on_key(Stroke::key("q"));
    assert_eq!(
        app.dialogs.last().map(|dialog| dialog.purpose.as_str()),
        Some("editor")
    );
    let lines = render(&mut app, 110, 32);
    assert_contains(&lines, "Edit doc.txt [NORMAL] 1:1");

    // r: múltiples referencias -> lista numerada; la tecla 2 salta a la segunda.
    app.on_key(Stroke::key("r"));
    drive_until(&mut app, &mut rx, 1000, |app| {
        app.dialogs
            .last()
            .is_some_and(|dialog| dialog.purpose == "editor-results")
    })
    .await;
    let lines = render(&mut app, 110, 32);
    assert_contains(&lines, "references (2 locations): doc.txt");
    assert_contains(&lines, "Press 1-9 to open a location");
    assert_contains(&lines, "2. /workspace/other.txt:5:2");
    app.on_key(Stroke::key("2"));
    drive_until(&mut app, &mut rx, 1000, |app| {
        app.dialogs.last().is_some_and(|dialog| {
            dialog.purpose == "editor"
                && matches!(&dialog.body, super::super::ui::dialog::Body::Editor(e) if e.path == "other.txt")
        })
    })
    .await;
    let lines = render(&mut app, 110, 32);
    assert_contains(&lines, "Edit other.txt [NORMAL] 5:2");

    // s: árbol de símbolos como JSON real del servidor.
    app.on_key(Stroke::key("s"));
    drive_until(&mut app, &mut rx, 1000, |app| {
        app.dialogs
            .last()
            .is_some_and(|dialog| dialog.purpose == "editor-note")
    })
    .await;
    let lines = render(&mut app, 110, 32);
    assert_contains(&lines, "symbols other.txt");
    assert_contains(&lines, "\"name\": \"main\"");
    app.on_key(Stroke::key("q"));

    // p: panel Problems sobre el editor actual.
    app.on_key(Stroke::key("p"));
    drive_until(&mut app, &mut rx, 1000, |app| {
        app.dialogs
            .last()
            .is_some_and(|dialog| dialog.purpose == "editor-problems")
    })
    .await;
    let lines = render(&mut app, 110, 32);
    assert_contains(&lines, "Problems");
    assert_contains(&lines, "[error] doc.txt:2:1 mock broken token (mock-lsp)");
    assert!(
        log.calls()
            .iter()
            .any(|call| call == "POST /api/lsp/problems")
    );
}

#[tokio::test]
async fn editor_consumes_native_lsp_diagnostics_sse_event() {
    let (mut app, mut rx, _log) = flow(route()).await;
    app.run_command("aflyx.view", Some("doc.txt".to_string()));
    drive_until(&mut app, &mut rx, 1000, |app| !app.dialogs.is_empty()).await;
    let lines = render(&mut app, 110, 32);
    assert_contains(&lines, "2 ! BROKEN here");

    let event = crate::api::types::Event {
        id: "evt_sse_lsp".into(),
        created: 1,
        kind: "rpc.aflyx.lsp.diagnostics".into(),
        location: Some(crate::api::types::LocationRef {
            directory: "/workspace".into(),
            workspace_id: Some("wrk".into()),
        }),
        metadata: None,
        data: json!({
            "path": "doc.txt",
            "workspace": "/workspace",
            "sessionID": "ses_test",
            "count": 1,
            "diagnostics": [{
                "line": 1,
                "character": 1,
                "severity": 2,
                "message": "sse warning",
                "source": "mock-lsp"
            }]
        }),
    };
    app.on_event(event);

    let dialog = app.dialogs.last().expect("editor still open");
    let super::super::ui::dialog::Body::Editor(editor) = &dialog.body else {
        panic!("editor dialog expected");
    };
    assert_eq!(editor.diagnostics.len(), 1);
    assert_eq!(editor.diagnostics[0].line, 1);
    assert_eq!(editor.diagnostics[0].message, "sse warning");
    let lines = render(&mut app, 110, 32);
    assert_contains(&lines, "1 ~ hello world");
    assert_contains(&lines, "hello world");
    assert!(!lines.iter().any(|line| line.contains("2 ! BROKEN here")));
}

#[tokio::test]
async fn workflow_graph_nodes_and_approvals_render_at_40x12() {
    let (mut app, mut rx, log) = flow(route()).await;
    app.run_command("aflyx.workflow_graph", Some("wf_1".into()));
    drive_until(&mut app, &mut rx, 1000, |app| !app.dialogs.is_empty()).await;
    let lines = render(&mut app, 110, 32);
    assert_contains(&lines, "DAG v2: 2 nodes, 1 edges");
    assert_contains(&lines, "edge start -> gate [default]");
    let infeasible = log.calls();
    assert_eq!(infeasible, vec!["GET /api/workflow/wf_1"]);
    let (small, _buf) = render_exact(&mut app, 40, 12);
    assert!(!small.is_empty());

    let (mut app, mut rx, log) = flow(route()).await;
    app.run_command("aflyx.workflow_nodes", Some("run_1".into()));
    drive_until(&mut app, &mut rx, 1000, |app| !app.dialogs.is_empty()).await;
    let lines = render(&mut app, 110, 32);
    assert_contains(&lines, "start [succeeded]");
    assert_eq!(log.calls(), vec!["GET /api/workflow-run/run_1/nodes"]);

    let (mut app, mut rx, log) = flow(route()).await;
    app.run_command("aflyx.approvals", None);
    drive_until(&mut app, &mut rx, 1000, |app| !app.dialogs.is_empty()).await;
    let lines = render(&mut app, 110, 32);
    assert_contains(&lines, "ap_1 [pending] rev=2 risk=high");
    assert_contains(&lines, "/approve <id>");
    let _ = render_exact(&mut app, 40, 12);
    assert_eq!(log.calls(), vec!["GET /api/approval"]);

    let (mut app, mut rx, log) = flow(route()).await;
    app.run_command("aflyx.approve", Some("ap_1".into()));
    drive_until(&mut app, &mut rx, 1000, |app| !app.dialogs.is_empty()).await;
    let lines = render(&mut app, 110, 32);
    assert_contains(&lines, "Approval decision");
    assert_contains(&lines, "approved");
    assert_eq!(log.calls(), vec!["POST /api/approval/ap_1/approve"]);
}

#[tokio::test]
async fn hybrid_memory_search_renders_score_breakdown_and_fallback() {
    let (mut app, mut rx, log) = flow(route()).await;
    app.run_command("aflyx.memory_search", Some("rust nativo".into()));
    drive_until(&mut app, &mut rx, 1000, |app| !app.dialogs.is_empty()).await;
    let lines = render(&mut app, 110, 32);
    assert_contains(&lines, "providerFallback=true");
    assert_contains(&lines, "lex=0.80 sem=0.95 hash-v1 fallback=true");
    assert_contains(&lines, "AflyxCode ejecuta Rust nativo");
    assert_eq!(log.calls(), vec!["POST /api/memory/hybrid"]);
    let (small, _buf) = render_exact(&mut app, 40, 12);
    assert!(!small.is_empty());
}
