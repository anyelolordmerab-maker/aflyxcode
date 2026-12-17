//! Pruebas funcionales de la CLI LSP contra un servicio real.

mod common;

use std::path::PathBuf;

use serde_json::{Value, json};

fn fixture_server() -> String {
    let path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../aflyx-lsp/tests/fixtures/mock_lsp.py");
    std::fs::canonicalize(path)
        .expect("mock_lsp.py fixture exists")
        .to_string_lossy()
        .into_owned()
}

fn write_config(env: &common::Env) {
    std::fs::write(
        env.path("work/aflyx.json"),
        json!({
            "model": "mock/m1",
            "permission": {"*": "allow"},
            "providers": {"mock": {
                "name": "Mock",
                "package": "@aflyx/ai/providers/openai-compatible",
                "settings": {"baseURL": "http://127.0.0.1:9/v1", "apiKey": "test-key"},
                "models": {"m1": {"name": "Mock One", "limit": {"context": 100000, "output": 4096}}}
            }},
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
}

fn free_port() -> u16 {
    std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}

fn json_stdout(out: &std::process::Output) -> Value {
    assert_eq!(
        out.status.code(),
        Some(0),
        "stderr: {}",
        common::text(&out.stderr)
    );
    serde_json::from_str(&common::text(&out.stdout)).unwrap_or_else(|error| {
        panic!(
            "stdout no es JSON ({error}): {:?}",
            common::text(&out.stdout)
        )
    })
}

#[test]
fn lsp_cli_status_and_query_against_real_service() {
    let env = common::Env::new();
    write_config(&env);
    let work = env.path("work");
    let work_arg = work.display().to_string();
    std::fs::write(
        work.join("doc.txt"),
        "hello world\nBROKEN here\nthird line\n",
    )
    .unwrap();
    let port = free_port();
    assert_eq!(
        env.run(&["service", "set", "port", &port.to_string()])
            .status
            .code(),
        Some(0)
    );
    let start = env.run(&["service", "start"]);
    assert_eq!(
        start.status.code(),
        Some(0),
        "stderr: {}",
        common::text(&start.stderr)
    );

    // status --json
    let status_json = json_stdout(&env.run(&["lsp", "status", &work_arg, "--json"]));
    assert_eq!(status_json["enabled"], true);
    let mock = status_json["servers"]
        .as_array()
        .unwrap()
        .iter()
        .find(|server| server["id"] == "mock")
        .expect("mock server in status");
    assert_eq!(mock["available"], true);
    assert_eq!(mock["extensions"], json!([".txt"]));

    // status human
    let status_human = env.run(&["lsp", "status", &work_arg]);
    assert_eq!(status_human.status.code(), Some(0));
    let text = common::text(&status_human.stdout);
    assert!(text.contains("AflyxCode LSP"), "{text}");
    assert!(text.contains("enabled: true"), "{text}");
    assert!(text.contains("[OK] mock [config]"), "{text}");

    // hover --json
    let hover_json = json_stdout(&env.run(&[
        "lsp",
        "query",
        "hover",
        "doc.txt",
        &work_arg,
        "--line",
        "2",
        "--character",
        "3",
        "--json",
    ]));
    assert_eq!(hover_json["server"], "mock");
    assert_eq!(hover_json["operation"], "hover");
    assert_eq!(hover_json["line"], 2);
    let hover_text = hover_json["result"]["contents"]["value"].as_str().unwrap();
    assert!(
        hover_text.contains("SERVER-REQUEST-OK at 1:2"),
        "{hover_text}"
    );

    // hover human
    let hover_human = env.run(&[
        "lsp",
        "query",
        "hover",
        "doc.txt",
        &work_arg,
        "--line",
        "2",
        "--character",
        "3",
    ]);
    assert_eq!(
        hover_human.status.code(),
        Some(0),
        "stderr: {}",
        common::text(&hover_human.stderr)
    );
    let hover_out = common::text(&hover_human.stdout);
    assert!(hover_out.contains("LSP hover doc.txt"), "{hover_out}");
    assert!(hover_out.contains("Mock hover"), "{hover_out}");

    // diagnostics --json and human
    let diag_json = json_stdout(&env.run(&[
        "lsp",
        "query",
        "diagnostics",
        "doc.txt",
        &work_arg,
        "--json",
    ]));
    let diags = diag_json["result"].as_array().unwrap();
    assert_eq!(diags.len(), 1, "{diag_json}");
    assert_eq!(diags[0]["message"], "mock broken token");
    let diag_human = env.run(&["lsp", "query", "diagnostics", "doc.txt", &work_arg]);
    let diag_out = common::text(&diag_human.stdout);
    assert!(diag_out.contains("[error] doc.txt:2:1"), "{diag_out}");
    assert!(diag_out.contains("mock broken token"), "{diag_out}");

    // symbols human
    let symbols_human = env.run(&["lsp", "query", "symbols", "doc.txt", &work_arg]);
    let symbols_out = common::text(&symbols_human.stdout);
    assert!(symbols_out.contains("mock_fn"), "{symbols_out}");

    // rename human
    let rename_human = env.run(&[
        "lsp",
        "query",
        "rename",
        "doc.txt",
        &work_arg,
        "--query",
        "renamed_symbol",
    ]);
    let rename_out = common::text(&rename_human.stdout);
    assert!(rename_out.contains("renamed_symbol"), "{rename_out}");

    // Error cases: unsupported operation and path escaping the workspace.
    let bad = env.run(&["lsp", "query", "not-real", "doc.txt", &work_arg]);
    assert_eq!(bad.status.code(), Some(1));
    assert!(
        common::text(&bad.stderr).contains("unsupported LSP operation"),
        "{}",
        common::text(&bad.stderr)
    );
    let escape = env.run(&["lsp", "query", "hover", "/etc/passwd", &work_arg]);
    assert_eq!(escape.status.code(), Some(1));
    assert!(
        common::text(&escape.stderr).contains("escapes"),
        "{}",
        common::text(&escape.stderr)
    );

    let stop = env.run(&["service", "stop"]);
    assert_eq!(stop.status.code(), Some(0));
}
