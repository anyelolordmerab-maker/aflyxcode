use std::path::PathBuf;

use aflyx_lsp::{LspQuery, Manager};
use serde_json::json;

fn mock_server_path() -> String {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/mock_lsp.py")
        .to_string_lossy()
        .into_owned()
}

fn setup() -> (tempfile::TempDir, Manager) {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("aflyx.json"),
        json!({
            "lsp": {
                "mock": {
                    "command": ["python3", mock_server_path()],
                    "extensions": [".txt"]
                }
            }
        })
        .to_string(),
    )
    .unwrap();
    std::fs::write(
        dir.path().join("doc.txt"),
        "hello world\nBROKEN here\nthird line\n",
    )
    .unwrap();
    (dir, Manager::new())
}

#[test]
fn full_lsp_flow_over_real_stdio_and_server_requests() {
    let (dir, manager) = setup();

    // Status reflects the configured server and that it is not yet running.
    let status = manager.status(dir.path()).unwrap();
    let mock = status["servers"]
        .as_array()
        .unwrap()
        .iter()
        .find(|server| server["id"] == "mock")
        .unwrap();
    assert_eq!(mock["available"], true);
    assert_eq!(mock["running"], false);
    assert_eq!(mock["extensions"], json!([".txt"]));

    // Hover proves initialize handshake + reader-thread reply to workspace/configuration.
    let hover = manager
        .query(
            dir.path(),
            &LspQuery::new("hover", "doc.txt").with_position(Some(2), Some(3)),
        )
        .unwrap();
    assert_eq!(hover["server"], "mock");
    assert_eq!(hover["path"], "doc.txt");
    assert_eq!(hover["line"], 2);
    assert_eq!(hover["character"], 3);
    let hover_text = hover["result"]["contents"]["value"].as_str().unwrap();
    assert!(
        hover_text.contains("Mock hover SERVER-REQUEST-OK at 1:2"),
        "unexpected hover: {hover_text}"
    );

    // Persistent process is reported as running now.
    let status = manager.status(dir.path()).unwrap();
    let mock = status["servers"]
        .as_array()
        .unwrap()
        .iter()
        .find(|server| server["id"] == "mock")
        .unwrap();
    assert_eq!(mock["running"], true);

    // Definition / references / symbols / workspace symbols.
    let definition = manager
        .query(
            dir.path(),
            &LspQuery::new("definition", "doc.txt").with_position(Some(3), Some(1)),
        )
        .unwrap();
    let canonical_root = std::fs::canonicalize(dir.path()).unwrap();
    let expected_uri = format!("file://{}", canonical_root.join("doc.txt").display());
    assert_eq!(definition["result"][0]["uri"], expected_uri);
    assert_eq!(definition["result"][0]["range"]["start"]["line"], 1);

    let references = manager
        .query(
            dir.path(),
            &LspQuery::new("references", "doc.txt").with_position(Some(1), Some(1)),
        )
        .unwrap();
    assert_eq!(references["result"].as_array().unwrap().len(), 2);

    let symbols = manager
        .query(dir.path(), &LspQuery::new("symbols", "doc.txt"))
        .unwrap();
    assert_eq!(symbols["result"][0]["name"], "mock_fn");

    let workspace_symbol = manager
        .query(
            dir.path(),
            &LspQuery::new("workspace_symbol", "doc.txt").with_query(Some("needle".into())),
        )
        .unwrap();
    assert_eq!(workspace_symbol["result"][0]["name"], "needle");

    // Rename / prepare rename / code action / formatting / completion.
    let prepare = manager
        .query(
            dir.path(),
            &LspQuery::new("prepare_rename", "doc.txt").with_position(Some(1), Some(1)),
        )
        .unwrap();
    assert_eq!(prepare["result"]["start"]["line"], 0);

    let rename = manager
        .query(
            dir.path(),
            &LspQuery::new("rename", "doc.txt")
                .with_position(Some(1), Some(1))
                .with_query(Some("renamed_symbol".into())),
        )
        .unwrap();
    let changes = rename["result"]["changes"].as_object().unwrap();
    assert!(
        changes
            .values()
            .any(|edits| edits[0]["newText"] == "renamed_symbol")
    );

    let code_action = manager
        .query(
            dir.path(),
            &LspQuery::new("code_action", "doc.txt").with_position(Some(1), Some(1)),
        )
        .unwrap();
    assert_eq!(code_action["result"][0]["title"], "Mock quickfix");

    let formatting = manager
        .query(dir.path(), &LspQuery::new("formatting", "doc.txt"))
        .unwrap();
    assert_eq!(formatting["result"][0]["newText"], "OK");

    let completion = manager
        .query(
            dir.path(),
            &LspQuery::new("completion", "doc.txt").with_position(Some(1), Some(1)),
        )
        .unwrap();
    assert_eq!(completion["result"]["items"][0]["label"], "mockItem");

    // Unknown operation is rejected without killing the running server.
    assert!(
        manager
            .query(dir.path(), &LspQuery::new("not-real", "doc.txt"))
            .is_err()
    );
}

#[test]
fn diagnostics_update_on_document_change() {
    let (dir, manager) = setup();
    let first = manager
        .query(dir.path(), &LspQuery::new("diagnostics", "doc.txt"))
        .unwrap();
    let diagnostics = first["result"].as_array().unwrap();
    assert_eq!(diagnostics.len(), 1, "{first}");
    assert_eq!(diagnostics[0]["message"], "mock broken token");
    assert_eq!(diagnostics[0]["severity"], 1);
    assert_eq!(diagnostics[0]["range"]["start"]["line"], 1);

    // Edit the file so the diagnostic disappears; didChange publishes empty diagnostics.
    std::fs::write(dir.path().join("doc.txt"), "hello world\nclean line\n").unwrap();
    let second = manager
        .query(dir.path(), &LspQuery::new("diagnostics", "doc.txt"))
        .unwrap();
    assert_eq!(second["result"], json!([]), "{second}");
}

#[test]
fn crashed_server_is_removed_and_restarted_on_next_query() {
    let (dir, manager) = setup();
    std::fs::write(dir.path().join("crash.txt"), "CRASH\n").unwrap();

    let error = manager
        .query(
            dir.path(),
            &LspQuery::new("hover", "crash.txt").with_position(Some(1), Some(1)),
        )
        .unwrap_err()
        .to_string();
    assert!(
        error.contains("closed") || error.contains("exited") || error.contains("timed out"),
        "unexpected error: {error}"
    );

    // The manager dropped the dead client and starts a fresh process.
    let recovered = manager
        .query(
            dir.path(),
            &LspQuery::new("hover", "doc.txt").with_position(Some(1), Some(1)),
        )
        .unwrap();
    let text = recovered["result"]["contents"]["value"].as_str().unwrap();
    assert!(text.contains("SERVER-REQUEST-OK"), "{text}");
}
