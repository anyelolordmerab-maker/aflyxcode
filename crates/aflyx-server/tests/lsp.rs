mod common;

use std::path::PathBuf;

use axum::http::StatusCode;
use common::*;
use serde_json::json;

fn fixture_server() -> String {
    let path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../aflyx-lsp/tests/fixtures/mock_lsp.py");
    std::fs::canonicalize(path)
        .expect("mock_lsp.py fixture exists")
        .to_string_lossy()
        .into_owned()
}

fn workspace_with_config() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("aflyx.json"),
        json!({
            "lsp": {
                "mock": {
                    "command": ["python3", fixture_server()],
                    "extensions": [".txt"]
                }
            }
        })
        .to_string(),
    )
    .unwrap();
    std::fs::write(dir.path().join("doc.txt"), "hello world\nBROKEN here\n").unwrap();
    dir
}

#[tokio::test]
async fn lsp_status_and_query_routes_work_over_http() {
    let h = harness(Some(PASSWORD));
    let dir = workspace_with_config();
    let encoded = enc(dir.path().to_str().unwrap());

    let r = h.get(&format!("/api/lsp?directory={encoded}")).await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    let body = r.json();
    let data = &body["data"];
    assert_eq!(data["enabled"], true);
    assert_eq!(
        data["workspace"],
        std::fs::canonicalize(dir.path())
            .unwrap()
            .to_string_lossy()
            .as_ref()
    );
    let mock = data["servers"]
        .as_array()
        .unwrap()
        .iter()
        .find(|server| server["id"] == "mock")
        .expect("mock server listed");
    assert_eq!(mock["available"], true);
    assert_eq!(mock["running"], false);

    let r = h
        .req(
            "POST",
            "/api/lsp/query",
            Some(json!({
                "directory": dir.path().to_string_lossy(),
                "operation": "hover",
                "path": "doc.txt",
                "line": 2,
                "character": 3
            })),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    let body = r.json();
    assert_eq!(body["data"]["server"], "mock");
    assert_eq!(body["data"]["path"], "doc.txt");
    assert_eq!(body["data"]["line"], 2);
    let hover = body["data"]["result"]["contents"]["value"]
        .as_str()
        .unwrap();
    assert!(
        hover.contains("Mock hover SERVER-REQUEST-OK at 1:2"),
        "{hover}"
    );

    let r = h
        .req(
            "POST",
            "/api/lsp/query",
            Some(json!({
                "directory": dir.path().to_string_lossy(),
                "operation": "diagnostics",
                "path": "doc.txt"
            })),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    let body = r.json();
    let diagnostics = body["data"]["result"].as_array().unwrap();
    assert_eq!(diagnostics.len(), 1, "{body}");
    assert_eq!(diagnostics[0]["message"], "mock broken token");

    let r = h
        .req(
            "POST",
            "/api/lsp/query",
            Some(json!({
                "directory": dir.path().to_string_lossy(),
                "operation": "rename",
                "path": "doc.txt",
                "line": 1,
                "character": 1,
                "query": "renamed_symbol"
            })),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    let body = r.json();
    assert!(
        body["data"]["result"]["changes"]
            .to_string()
            .contains("renamed_symbol")
    );

    // Server process is now reported as running.
    let r = h.get(&format!("/api/lsp?directory={encoded}")).await;
    let body = r.json();
    let mock = body["data"]["servers"]
        .as_array()
        .unwrap()
        .iter()
        .find(|server| server["id"] == "mock")
        .unwrap();
    assert_eq!(mock["running"], true);
}

#[tokio::test]
async fn lsp_routes_validate_inputs_and_fail_closed() {
    let h = harness(Some(PASSWORD));
    let dir = workspace_with_config();
    let encoded = enc(dir.path().to_str().unwrap());

    let r = h
        .get(&format!(
            "/api/lsp?directory={}",
            enc("/definitely/missing/workspace")
        ))
        .await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST, "{:?}", r.body);

    let r = h.get("/api/lsp/query").await;
    // Unknown method/path combinations use the router's empty 404 fallback.
    assert_eq!(r.status, StatusCode::NOT_FOUND, "{:?}", r.body);
    assert!(r.body.is_empty());

    for body in [
        json!({"directory": dir.path().to_string_lossy()}),
        json!({"directory": dir.path().to_string_lossy(), "operation": "hover"}),
        json!({"directory": dir.path().to_string_lossy(), "operation": "hover", "path": "doc.txt", "line": 0}),
        json!({"directory": dir.path().to_string_lossy(), "operation": "hover", "path": "doc.txt", "line": "2"}),
        json!({"directory": dir.path().to_string_lossy(), "operation": "hover", "path": "doc.txt", "server": 3}),
        json!({"directory": dir.path().to_string_lossy(), "operation": "not-real", "path": "doc.txt"}),
        json!({"directory": dir.path().to_string_lossy(), "operation": "hover", "path": "../outside.txt"}),
        json!({"directory": dir.path().to_string_lossy(), "operation": "rename", "path": "doc.txt"}),
    ] {
        let r = h.req("POST", "/api/lsp/query", Some(body.clone())).await;
        assert_eq!(
            r.status,
            StatusCode::BAD_REQUEST,
            "body {body}: {:?}",
            r.body
        );
    }

    // Invalid JSON body is rejected.
    let request = axum::http::Request::builder()
        .method("POST")
        .uri("/api/lsp/query")
        .header("content-type", "application/json")
        .header("authorization", basic(PASSWORD))
        .body(axum::body::Body::from("{ not json"))
        .unwrap();
    let response = h.send(request).await;
    assert_eq!(response.status, StatusCode::BAD_REQUEST);

    // Malformed config fails closed (does not silently fall back to builtins).
    std::fs::write(dir.path().join("aflyx.json"), "{ not json").unwrap();
    let r = h.get(&format!("/api/lsp?directory={encoded}")).await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST, "{:?}", r.body);
    let r = h
        .req(
            "POST",
            "/api/lsp/query",
            Some(json!({
                "directory": dir.path().to_string_lossy(),
                "operation": "hover",
                "path": "doc.txt"
            })),
        )
        .await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST, "{:?}", r.body);

    // lsp: false disables queries cleanly.
    std::fs::write(
        dir.path().join("aflyx.json"),
        json!({ "lsp": false }).to_string(),
    )
    .unwrap();
    let r = h.get(&format!("/api/lsp?directory={encoded}")).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.json()["data"]["enabled"], false);
    assert!(r.json()["data"]["servers"].as_array().unwrap().is_empty());
    let r = h
        .req(
            "POST",
            "/api/lsp/query",
            Some(json!({
                "directory": dir.path().to_string_lossy(),
                "operation": "hover",
                "path": "doc.txt"
            })),
        )
        .await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST, "{:?}", r.body);
}

#[tokio::test]
async fn lsp_problems_scans_workspace_and_validates_input() {
    let h = harness(Some(PASSWORD));
    let dir = workspace_with_config();
    std::fs::write(dir.path().join("clean.txt"), "all good\n").unwrap();
    std::fs::write(
        dir.path().join("ignored.unknown"),
        "BROKEN ignored extension\n",
    )
    .unwrap();

    let r = h
        .req(
            "POST",
            "/api/lsp/problems",
            Some(json!({ "directory": dir.path().to_string_lossy() })),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    let body = r.json();
    let data = &body["data"];
    assert_eq!(data["files"], 2, "{body}");
    assert_eq!(data["truncated"], false);
    let entries = data["entries"].as_array().unwrap();
    assert_eq!(entries.len(), 1, "{body}");
    assert_eq!(entries[0]["path"], "doc.txt");
    assert_eq!(entries[0]["line"], 2);
    assert_eq!(entries[0]["character"], 1);
    assert_eq!(entries[0]["message"], "mock broken token");
    assert_eq!(entries[0]["server"], "mock");

    // Explicit path queries only that file.
    let r = h
        .req(
            "POST",
            "/api/lsp/problems",
            Some(json!({ "directory": dir.path().to_string_lossy(), "path": "clean.txt" })),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    assert_eq!(r.json()["data"]["entries"].as_array().unwrap().len(), 0);

    for body in [
        json!("not-an-object"),
        json!({"directory": 3}),
        json!({"path": 4}),
        json!({"maxFiles": 0}),
        json!({"maxFiles": 101}),
        json!({"path": "../outside.txt"}),
        json!({"directory": "/definitely/missing/workspace"}),
    ] {
        let r = h.req("POST", "/api/lsp/problems", Some(body.clone())).await;
        assert_eq!(
            r.status,
            StatusCode::BAD_REQUEST,
            "body {body}: {:?}",
            r.body
        );
    }
}

#[tokio::test]
async fn lsp_view_reads_confined_files_with_diagnostics_gutter_data() {
    let h = harness(Some(PASSWORD));
    let dir = workspace_with_config();
    std::fs::write(dir.path().join("nested.txt"), "hello\nworld\n").unwrap();

    let r = h
        .req(
            "POST",
            "/api/lsp/view",
            Some(json!({ "directory": dir.path().to_string_lossy(), "path": "doc.txt" })),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    let body = r.json();
    assert_eq!(body["data"]["path"], "doc.txt");
    assert!(body["data"]["content"].as_str().unwrap().contains("BROKEN"));
    let diagnostics = body["data"]["diagnostics"].as_array().unwrap();
    assert_eq!(diagnostics.len(), 1, "{body}");
    assert_eq!(diagnostics[0]["line"], 2);
    assert_eq!(diagnostics[0]["message"], "mock broken token");

    let r = h
        .req(
            "POST",
            "/api/lsp/view",
            Some(json!({ "directory": dir.path().to_string_lossy(), "path": "nested.txt" })),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    assert_eq!(r.json()["data"]["diagnostics"].as_array().unwrap().len(), 0);

    let outside = dir.path().parent().unwrap().join("outside.txt");
    std::fs::write(&outside, "secret\n").unwrap();
    for (body, expected) in [
        (
            json!({ "path": "missing.txt", "directory": dir.path().to_string_lossy() }),
            StatusCode::NOT_FOUND,
        ),
        (
            json!({ "path": "../outside.txt", "directory": dir.path().to_string_lossy() }),
            StatusCode::BAD_REQUEST,
        ),
        (
            json!({ "path": outside.to_string_lossy(), "directory": dir.path().to_string_lossy() }),
            StatusCode::BAD_REQUEST,
        ),
        (
            json!({ "path": "doc.txt", "directory": "/definitely/missing" }),
            StatusCode::BAD_REQUEST,
        ),
        (
            json!({ "path": "", "directory": dir.path().to_string_lossy() }),
            StatusCode::BAD_REQUEST,
        ),
        (json!({ "path": 7 }), StatusCode::BAD_REQUEST),
        (json!("doc.txt"), StatusCode::BAD_REQUEST),
    ] {
        let r = h.req("POST", "/api/lsp/view", Some(body.clone())).await;
        assert_eq!(r.status, expected, "body {body}: {:?}", r.body);
    }
    let r = h.req("POST", "/api/lsp/view", None).await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn lsp_save_previews_diff_requires_confirmation_and_writes_atomically() {
    let h = harness(Some(PASSWORD));
    let dir = workspace_with_config();
    let doc = dir.path().join("doc.txt");
    let original = std::fs::read_to_string(&doc).unwrap();
    let new_content = "hello world\nFIXED here\n";

    // Preview: diff and token only, original file untouched.
    let r = save_call(
        &h,
        "call_2",
        Some(json!({
            "directory": dir.path().to_string_lossy(),
            "path": "doc.txt",
            "content": new_content
        })),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    let body = r.json();
    let data = &body["data"];
    assert_eq!(data["path"], "doc.txt");
    assert_eq!(data["changed"], true);
    assert_eq!(data["delta"]["added"], 1);
    assert_eq!(data["delta"]["removed"], 1);
    assert_eq!(data["applied"], false);
    let diff = data["diff"].as_str().unwrap();
    assert!(diff.contains("--- a/doc.txt"), "{diff}");
    assert!(diff.contains("+++ b/doc.txt"), "{diff}");
    assert!(diff.contains("-BROKEN here"), "{diff}");
    assert!(diff.contains("+FIXED here"), "{diff}");
    let token = data["token"].as_str().unwrap().to_string();
    assert_eq!(token.len(), 64);
    assert_eq!(std::fs::read_to_string(&doc).unwrap(), original);

    // Wrong or missing token is rejected and leaves the file intact.
    for (bad, expected) in [
        (json!({}), StatusCode::BAD_REQUEST),
        (json!({ "token": "not-the-token" }), StatusCode::CONFLICT),
    ] {
        let mut request = json!({
            "directory": dir.path().to_string_lossy(),
            "path": "doc.txt",
            "content": new_content,
            "apply": true
        });
        if let Some(token) = bad.get("token") {
            request["token"] = token.clone();
        }
        let r = save_call(&h, "call_3", Some(request)).await;
        assert_eq!(r.status, expected, "{:?}", r.body);
        assert_eq!(std::fs::read_to_string(&doc).unwrap(), original);
    }

    // Approved apply writes the exact content and reports applied=true.
    let r = save_call(
        &h,
        "call_4",
        Some(json!({
            "directory": dir.path().to_string_lossy(),
            "path": "doc.txt",
            "content": new_content,
            "apply": true,
            "token": token
        })),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    let body = r.json();
    assert_eq!(body["data"]["applied"], true, "{body}");
    assert_eq!(std::fs::read_to_string(&doc).unwrap(), new_content);

    // Reusing the old token after the file changed is a conflict.
    let r = save_call(
        &h,
        "call_5",
        Some(json!({
            "directory": dir.path().to_string_lossy(),
            "path": "doc.txt",
            "content": "third version\n",
            "apply": true,
            "token": token
        })),
    )
    .await;
    assert_eq!(r.status, StatusCode::CONFLICT, "{:?}", r.body);
    assert_eq!(std::fs::read_to_string(&doc).unwrap(), new_content);

    // No-op saves preview changed=false and apply writes nothing.
    let r = save_call(
        &h,
        "call_6",
        Some(json!({
            "directory": dir.path().to_string_lossy(),
            "path": "doc.txt",
            "content": new_content
        })),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.json()["data"]["changed"], false);
    let noop_token = r.json()["data"]["token"].as_str().unwrap().to_string();
    let r = save_call(
        &h,
        "call_7",
        Some(json!({
            "directory": dir.path().to_string_lossy(),
            "path": "doc.txt",
            "content": new_content,
            "apply": true,
            "token": noop_token
        })),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    assert_eq!(r.json()["data"]["applied"], false);

    // Atomic write leaves no temporary save files behind.
    let leftovers: Vec<_> = std::fs::read_dir(dir.path())
        .unwrap()
        .filter_map(Result::ok)
        .filter(|entry| entry.file_name().to_string_lossy().contains(".aflyx-save-"))
        .collect();
    assert!(leftovers.is_empty(), "{leftovers:?}");

    // Confinement and validation.
    let outside = dir.path().parent().unwrap().join("outside-save.txt");
    std::fs::write(&outside, "outside\n").unwrap();
    for (body, expected) in [
        (
            json!({ "path": "missing.txt", "content": "x", "directory": dir.path().to_string_lossy() }),
            StatusCode::NOT_FOUND,
        ),
        (
            json!({ "path": "../outside-save.txt", "content": "x", "directory": dir.path().to_string_lossy() }),
            StatusCode::BAD_REQUEST,
        ),
        (
            json!({ "path": outside.to_string_lossy(), "content": "x", "directory": dir.path().to_string_lossy() }),
            StatusCode::BAD_REQUEST,
        ),
        (
            json!({ "path": "doc.txt", "content": 5, "directory": dir.path().to_string_lossy() }),
            StatusCode::BAD_REQUEST,
        ),
        (
            json!({ "path": "doc.txt", "content": "x", "apply": "yes", "directory": dir.path().to_string_lossy() }),
            StatusCode::BAD_REQUEST,
        ),
        (
            json!({ "path": "doc.txt", "content": "x", "token": 7, "directory": dir.path().to_string_lossy() }),
            StatusCode::BAD_REQUEST,
        ),
        (
            json!({ "path": "doc.txt", "content": "x", "directory": 3 }),
            StatusCode::BAD_REQUEST,
        ),
        (
            json!({ "path": "doc.txt", "content": "x".repeat(2 * 1024 * 1024 + 1) }),
            StatusCode::BAD_REQUEST,
        ),
        (json!("bad"), StatusCode::BAD_REQUEST),
    ] {
        let r = save_call(&h, "call_8", Some(body.clone())).await;
        assert_eq!(r.status, expected, "body {body}: {:?}", r.body);
    }
    let r = save_call(&h, "call_9", None).await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST);
    assert_eq!(std::fs::read_to_string(&outside).unwrap(), "outside\n");
    let _ = std::fs::remove_file(outside);
}

async fn save_call(
    h: &common::Harness,
    label: &str,
    body: Option<serde_json::Value>,
) -> common::Res {
    eprintln!("SAVE-STAGE begin {label}");
    let result = tokio::time::timeout(
        std::time::Duration::from_secs(8),
        h.req("POST", "/api/lsp/save", body),
    )
    .await
    .unwrap_or_else(|_| panic!("save call timed out at stage: {label}"));
    eprintln!("SAVE-STAGE end {label} status={}", result.status);
    result
}
