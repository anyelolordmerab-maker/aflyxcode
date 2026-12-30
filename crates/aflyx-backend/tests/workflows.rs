//! Ejecución real de workflows a través del Engine, registro de tools y permisos vendor.

mod common;

use std::sync::Arc;

use common::*;
use serde_json::{Value, json};

struct Api {
    app: Arc<aflyx_core::app::App>,
    engine: Arc<aflyx_backend::Engine>,
    router: axum::Router,
    cwd: std::path::PathBuf,
    _tmp: tempfile::TempDir,
}

fn write_config(dir: &std::path::Path, config: Value) {
    std::fs::create_dir_all(dir).unwrap();
    std::fs::write(dir.join("aflyx.json"), config.to_string()).unwrap();
}

/// Test workflows explicitly allow only the programs their fixtures execute; production defaults remain deny-by-default.
fn write_test_sandbox_policy(dir: &std::path::Path) {
    let policy = dir.join(".aflyx");
    std::fs::create_dir_all(&policy).unwrap();
    std::fs::write(
        policy.join("policy.json"),
        json!({"allowCommands": ["cat", "env", "sleep", "python3", "false"]}).to_string(),
    )
    .unwrap();
}

fn api(permission: Value) -> Api {
    unsafe { std::env::set_var("AFLYX_DISABLE_MODELS_FETCH", "1") };
    let tmp = tempfile::tempdir().unwrap();
    let root = aflyx_util::fs::canonicalize(tmp.path()).unwrap();
    let cwd = root.join("work");
    write_config(&cwd, json!({ "permission": permission }));
    write_test_sandbox_policy(&cwd);
    let app = aflyx_core::app::App::new(
        global(&root.join("g")),
        aflyx_storage::Database::memory().unwrap(),
        "1.2.3",
    );
    let runner =
        aflyx_core::runner::Engine::new(app.clone(), &aflyx_core::services::default_services(&app));
    let engine = aflyx_backend::Engine::with_runner(runner);
    let opts = aflyx_server::ServerOptions {
        cwd: Some(cwd.display().to_string()),
        version: "1.2.3".into(),
        ready: true,
        ..Default::default()
    };
    let (router, _) =
        aflyx_server::router(engine.clone() as Arc<dyn aflyx_server::Backend>, &opts).unwrap();
    Api {
        app,
        engine,
        router,
        cwd,
        _tmp: tmp,
    }
}

impl Api {
    async fn req(&self, method: &str, uri: &str, body: Option<Value>) -> (u16, Value) {
        use tower::ServiceExt;
        let mut b = axum::http::Request::builder()
            .method(method)
            .uri(uri)
            .header("x-aflyx-directory", self.cwd.display().to_string());
        let body = match body {
            Some(v) => {
                b = b.header("content-type", "application/json");
                axum::body::Body::from(v.to_string())
            }
            None => axum::body::Body::empty(),
        };
        let res = self
            .router
            .clone()
            .oneshot(b.body(body).unwrap())
            .await
            .unwrap();
        let status = res.status().as_u16();
        let bytes = axum::body::to_bytes(res.into_body(), usize::MAX)
            .await
            .unwrap();
        (
            status,
            serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        )
    }

    async fn create_approved(&self, spec: &str) -> String {
        let (status, body) = self
            .req(
                "POST",
                "/api/workflow",
                Some(json!({ "spec": spec, "enabled": true })),
            )
            .await;
        assert_eq!(status, 200, "{body}");
        let id = body["data"]["id"].as_str().unwrap().to_string();
        let (status, body) = self
            .req(
                "PATCH",
                &format!("/api/workflow/{id}"),
                Some(json!({ "approved": true })),
            )
            .await;
        assert_eq!(status, 200, "{body}");
        id
    }

    async fn run(&self, id: &str) -> (u16, Value) {
        self.req(
            "POST",
            &format!("/api/workflow/{id}/run"),
            Some(json!({ "directory": self.cwd.display().to_string() })),
        )
        .await
    }
}

const REAL_SPEC: &str = r#"
name: real-engine
trigger: { type: manual }
max_runtime_seconds: 30
actions:
  - kind: write_file
    path: out.txt
    content: "hola desde engine\n"
  - kind: tool
    tool: read
    input: { path: out.txt }
  - kind: copy_file
    from: out.txt
    to: copy.txt
  - kind: process
    program: cat
    args: [copy.txt]
    cwd: .
"#;

async fn service(
    permission: Value,
) -> (
    aflyx_server::RunningServer,
    std::path::PathBuf,
    tempfile::TempDir,
) {
    service_with_config(permission, None, |_| {}).await
}

async fn service_with_config(
    permission: Value,
    password: Option<String>,
    configure: impl FnOnce(&mut Value),
) -> (
    aflyx_server::RunningServer,
    std::path::PathBuf,
    tempfile::TempDir,
) {
    unsafe { std::env::set_var("AFLYX_DISABLE_MODELS_FETCH", "1") };
    let tmp = tempfile::tempdir().unwrap();
    let root = aflyx_util::fs::canonicalize(tmp.path()).unwrap();
    let cwd = root.join("work");
    let mut config = json!({ "permission": permission });
    configure(&mut config);
    write_config(&cwd, config);
    write_test_sandbox_policy(&cwd);
    let app = aflyx_core::app::App::new(
        global(&root.join("g")),
        aflyx_storage::Database::memory().unwrap(),
        "1.2.3",
    );
    let runner =
        aflyx_core::runner::Engine::new(app.clone(), &aflyx_core::services::default_services(&app));
    let engine = aflyx_backend::Engine::with_runner(runner);
    let opts = aflyx_server::ServerOptions {
        port: Some(0),
        cwd: Some(cwd.display().to_string()),
        version: "1.2.3".into(),
        ready: true,
        password,
        ..Default::default()
    };
    let server = aflyx_server::serve(engine as Arc<dyn aflyx_server::Backend>, opts)
        .await
        .unwrap();
    (server, cwd, tmp)
}

#[tokio::test]
async fn orchestration_activates_a_real_http_server_and_executes_workflow() {
    let (server, cwd, _tmp) = service(json!({ "*": "allow" })).await;
    let client = reqwest::Client::new();
    let base = server.url().to_string();

    let spec = r#"
name: activated
trigger: { type: manual }
actions:
  - kind: write_file
    path: activated.txt
    content: "servidor real"
  - kind: process
    program: cat
    args: [activated.txt]
    cwd: .
"#;
    let created = client
        .post(format!("{base}/api/workflow"))
        .json(&json!({ "spec": spec, "enabled": true }))
        .send()
        .await
        .unwrap();
    assert_eq!(created.status(), reqwest::StatusCode::OK);
    let created: Value = created.json().await.unwrap();
    let id = created["data"]["id"].as_str().unwrap().to_string();

    let approved = client
        .patch(format!("{base}/api/workflow/{id}"))
        .json(&json!({ "approved": true }))
        .send()
        .await
        .unwrap();
    assert_eq!(approved.status(), reqwest::StatusCode::OK);

    let run = client
        .post(format!("{base}/api/workflow/{id}/run"))
        .json(&json!({ "directory": cwd.display().to_string() }))
        .send()
        .await
        .unwrap();
    assert_eq!(run.status(), reqwest::StatusCode::OK);
    let run: Value = run.json().await.unwrap();
    assert_eq!(run["data"]["success"], true, "{run}");
    assert_eq!(
        std::fs::read_to_string(cwd.join("activated.txt")).unwrap(),
        "servidor real"
    );
    assert!(
        run["data"]["actions"][1]["stdout"]
            .as_str()
            .unwrap()
            .contains("servidor real")
    );

    // El listado por el listener real confirma persistencia y que no es solo una respuesta en memoria.
    let listed = client
        .get(format!("{base}/api/workflow"))
        .send()
        .await
        .unwrap();
    assert_eq!(listed.status(), reqwest::StatusCode::OK);
    let listed: Value = listed.json().await.unwrap();
    assert_eq!(listed["data"][0]["id"], id.as_str());
    drop(server);
}

#[tokio::test]
async fn workflow_executes_real_tools_files_and_process_through_engine() {
    let api = api(json!({ "*": "allow" }));
    let id = api.create_approved(REAL_SPEC).await;
    let (status, body) = api.run(&id).await;
    assert_eq!(status, 200, "{body}");
    let data = &body["data"];
    assert_eq!(data["success"], true, "{data}");
    let actions = data["actions"].as_array().unwrap();
    assert_eq!(actions.len(), 4, "{data}");
    for (index, action) in actions.iter().enumerate() {
        assert_eq!(action["index"], index);
        assert_eq!(action["success"], true, "action {index}: {action}");
        assert!(action["error"].is_null() || action.get("error").is_none());
    }
    assert_eq!(actions[0]["kind"], "write_file");
    assert!(
        actions[1]["stdout"]
            .as_str()
            .unwrap()
            .contains("hola desde engine")
    );
    assert_eq!(actions[2]["kind"], "copy_file");
    assert_eq!(actions[2]["exit_code"], 0);
    assert_eq!(actions[3]["kind"], "process");
    assert_eq!(actions[3]["exit_code"], 0);
    assert!(
        actions[3]["stdout"]
            .as_str()
            .unwrap()
            .contains("hola desde engine")
    );

    // Efectos reales en disco.
    assert_eq!(
        std::fs::read_to_string(api.cwd.join("out.txt")).unwrap(),
        "hola desde engine\n"
    );
    assert_eq!(
        std::fs::read_to_string(api.cwd.join("copy.txt")).unwrap(),
        "hola desde engine\n"
    );

    // La ejecución crea una sesión real del vendor y ambos quedan ligados en DB.
    let session_id = data["session_id"].as_str().unwrap();
    let (status, session) = api
        .req("GET", &format!("/api/session/{session_id}"), None)
        .await;
    assert_eq!(status, 200, "{session}");
    assert_eq!(
        session["data"]["location"]["directory"],
        api.cwd.display().to_string()
    );
    let (status, runs) = api
        .req("GET", &format!("/api/workflow/{id}/runs"), None)
        .await;
    assert_eq!(status, 200);
    assert_eq!(runs["data"][0]["success"], true);
    assert!(
        runs["data"][0]["result_json"]
            .as_str()
            .unwrap()
            .contains(session_id)
    );

    // El mismo workflow puede re-ejecutarse y sobrescribe de forma determinista.
    std::fs::write(api.cwd.join("out.txt"), "stale").unwrap();
    let (status, body) = api.run(&id).await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["data"]["success"], true);
    assert_eq!(
        std::fs::read_to_string(api.cwd.join("out.txt")).unwrap(),
        "hola desde engine\n"
    );
}

#[tokio::test]
async fn workflow_permission_denial_prevents_side_effects() {
    let api = api(json!({ "*": "allow", "write": "deny", "edit": "deny" }));
    let spec = r#"
name: denied
trigger: { type: manual }
actions:
  - kind: write_file
    path: blocked.txt
    content: "must not exist"
"#;
    let id = api.create_approved(spec).await;
    let (status, body) = api.run(&id).await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["data"]["success"], false, "{body}");
    let actions = body["data"]["actions"].as_array().unwrap();
    assert_eq!(actions.len(), 1);
    assert_eq!(actions[0]["success"], false);
    let action_error = actions[0]["error"].as_str().unwrap();
    assert!(
        action_error.contains("permission")
            || action_error.contains("Permission")
            || action_error.contains("allow")
            || action_error.contains("not available")
            || action_error.contains("No tool named"),
        "unexpected error: {action_error}"
    );
    assert!(
        body["data"]["error"]
            .as_str()
            .unwrap()
            .contains("actions[0]")
    );
    assert!(!api.cwd.join("blocked.txt").exists());
    let (_, runs) = api
        .req("GET", &format!("/api/workflow/{id}/runs"), None)
        .await;
    assert_eq!(runs["data"][0]["success"], false);
    assert!(runs["data"][0]["error"].as_str().is_some());
}

#[tokio::test]
async fn workflow_process_failure_timeout_and_symlink_escape_are_failed_closed() {
    let api = api(json!({ "*": "allow" }));

    let failing = r#"
name: nonzero
trigger: { type: manual }
actions:
  - kind: process
    program: cat
    args: [missing-file.txt]
    cwd: .
"#;
    let id = api.create_approved(failing).await;
    let (status, body) = api.run(&id).await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["data"]["success"], false);
    assert_eq!(body["data"]["actions"][0]["success"], false);
    assert_ne!(body["data"]["actions"][0]["exit_code"], 0);
    assert!(
        body["data"]["actions"][0]["error"]
            .as_str()
            .unwrap()
            .contains("exited with status")
    );
    assert!(body["data"]["actions"][0]["stderr"].as_str().is_some());

    let slow = r#"
name: timeout
trigger: { type: manual }
max_runtime_seconds: 1
actions:
  - kind: delay
    milliseconds: 5000
  - kind: write_file
    path: never.txt
    content: "no"
"#;
    let id = api.create_approved(slow).await;
    let started = std::time::Instant::now();
    let (status, body) = api.run(&id).await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["data"]["success"], false);
    assert!(
        body["data"]["error"]
            .as_str()
            .unwrap()
            .contains("exceeded 1 seconds")
    );
    assert!(started.elapsed() < std::time::Duration::from_secs(4));
    assert!(!api.cwd.join("never.txt").exists());

    // La validación estática rechaza path traversal directo.
    let traversal = r#"
name: traversal
trigger: { type: manual }
actions:
  - kind: write_file
    path: ../escape.txt
    content: "no"
"#;
    let (status, body) = api
        .req(
            "POST",
            "/api/workflow",
            Some(json!({ "spec": traversal, "enabled": true })),
        )
        .await;
    assert_eq!(status, 400, "{body}");

    #[cfg(unix)]
    {
        let outside = std::env::temp_dir().join(format!("aflyx-outside-{}", std::process::id()));
        std::fs::create_dir_all(&outside).unwrap();
        std::os::unix::fs::symlink(&outside, api.cwd.join("link-out")).unwrap();
        let symlink_spec = r#"
name: symlink
trigger: { type: manual }
actions:
  - kind: write_file
    path: link-out/escaped.txt
    content: "no"
"#;
        let id = api.create_approved(symlink_spec).await;
        let (status, body) = api.run(&id).await;
        assert_eq!(status, 200, "{body}");
        assert_eq!(body["data"]["success"], false, "{body}");
        assert!(
            body["data"]["actions"][0]["error"]
                .as_str()
                .unwrap()
                .contains("escapes workspace")
        );
        assert!(!outside.join("escaped.txt").exists());

        // Un symlink roto hacia fuera tampoco se trata como hoja inexistente.
        let broken_target = outside.join("never-created.txt");
        std::os::unix::fs::symlink(&broken_target, api.cwd.join("broken-out")).unwrap();
        let broken_spec = r#"
name: broken-symlink
trigger: { type: manual }
actions:
  - kind: write_file
    path: broken-out
    content: "no"
"#;
        let id = api.create_approved(broken_spec).await;
        let (status, body) = api.run(&id).await;
        assert_eq!(status, 200, "{body}");
        assert_eq!(body["data"]["success"], false, "{body}");
        assert!(
            body["data"]["actions"][0]["error"]
                .as_str()
                .unwrap()
                .contains("broken symlink")
        );
        assert!(!broken_target.exists());
        std::fs::remove_dir_all(&outside).ok();
    }
}

#[tokio::test]
async fn workflow_session_workspace_must_match_and_errors_are_recorded() {
    let api = api(json!({ "*": "allow" }));
    let spec = r#"
name: session-bound
trigger: { type: manual }
actions:
  - kind: write_file
    path: session.txt
    content: "ok"
"#;
    let id = api.create_approved(spec).await;
    // Crear sesión real y ejecutar enlazado a ella.
    let (status, session) = api
        .req(
            "POST",
            "/api/session",
            Some(json!({ "location": { "directory": api.cwd.display().to_string() } })),
        )
        .await;
    assert_eq!(status, 200, "{session}");
    let session_id = session["data"]["id"].as_str().unwrap().to_string();
    let (status, body) = api
        .req(
            "POST",
            &format!("/api/workflow/{id}/run"),
            Some(json!({
                "directory": api.cwd.display().to_string(),
                "session_id": session_id,
            })),
        )
        .await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["data"]["success"], true);
    assert_eq!(body["data"]["session_id"], session_id.as_str());
    assert_eq!(
        std::fs::read_to_string(api.cwd.join("session.txt")).unwrap(),
        "ok"
    );

    // Un directorio distinto al de la sesión se rechaza y el run queda fallido en DB.
    let other = api.cwd.join("other");
    std::fs::create_dir_all(&other).unwrap();
    let (status, body) = api
        .req(
            "POST",
            &format!("/api/workflow/{id}/run"),
            Some(json!({
                "directory": other.display().to_string(),
                "session_id": session_id,
            })),
        )
        .await;
    assert_eq!(status, 400, "{body}");
    assert!(
        body["error"]["message"]
            .as_str()
            .unwrap()
            .contains("does not match")
    );
    let (_, runs) = api
        .req("GET", &format!("/api/workflow/{id}/runs"), None)
        .await;
    assert_eq!(runs["data"].as_array().unwrap().len(), 2);
    assert_eq!(runs["data"][0]["success"], false);
}

#[tokio::test]
async fn sandbox_policy_governs_process_env_scratch_and_protected_files() {
    let api = api(json!({ "*": "allow" }));
    std::fs::create_dir_all(api.cwd.join(".aflyx")).unwrap();
    let policy_path = api.cwd.join(".aflyx/policy.json");
    let original_policy = json!({
        "profile": "workspace",
        "maxRuntimeSeconds": 20,
        "maxOutputBytes": 4096,
        "minimalEnvironment": true,
        "envAllowlist": ["PATH"],
        "allowCommands": ["*"]
    })
    .to_string();
    std::fs::write(&policy_path, &original_policy).unwrap();
    unsafe { std::env::set_var("AFLYX_SANDBOX_TEST_SECRET", "must-not-leak") };

    let spec = r#"
name: sandbox-env
trigger: { type: manual }
max_runtime_seconds: 30
actions:
  - kind: process
    program: env
    args: []
    cwd: .
"#;
    let id = api.create_approved(spec).await;
    let (status, body) = api.run(&id).await;
    unsafe { std::env::remove_var("AFLYX_SANDBOX_TEST_SECRET") };
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["data"]["success"], true, "{body}");
    let action = &body["data"]["actions"][0];
    assert_eq!(action["success"], true, "{action}");
    let stdout = action["stdout"].as_str().unwrap();
    let pairs: std::collections::HashMap<&str, &str> = stdout
        .lines()
        .filter_map(|line| line.split_once('='))
        .collect();
    let isolation = pairs.get("AFLYX_SANDBOX").copied().unwrap_or("");
    assert!(
        matches!(isolation, "bwrap" | "landlock" | "workspace-confined"),
        "unexpected isolation marker: {stdout}"
    );
    assert_eq!(
        pairs.get("HOME").copied(),
        Some(api.cwd.display().to_string().as_str()),
        "{stdout}"
    );
    assert_eq!(
        pairs.get("AFLYX_WORKSPACE").copied(),
        Some(api.cwd.display().to_string().as_str()),
        "{stdout}"
    );
    let scratch = pairs.get("TMPDIR").copied().unwrap_or("");
    assert!(!scratch.is_empty(), "{stdout}");
    assert_eq!(
        pairs.get("AFLYX_SCRATCH").copied(),
        Some(scratch),
        "{stdout}"
    );
    assert_eq!(pairs.get("TMP").copied(), Some(scratch), "{stdout}");
    assert_eq!(pairs.get("TEMP").copied(), Some(scratch), "{stdout}");
    assert!(
        !std::path::Path::new(scratch).starts_with(&api.cwd),
        "scratch must be a per-run directory outside the workspace: {stdout}"
    );
    assert!(stdout.contains("PATH="), "{stdout}");
    assert!(
        !stdout.contains("AFLYX_SANDBOX_TEST_SECRET"),
        "minimal environment leaked a secret: {stdout}"
    );

    // Policies protected from workflow writes (direct and via copy_file).
    std::fs::write(api.cwd.join("seed.txt"), "seed").unwrap();
    let write_spec = r#"
name: protected-write
trigger: { type: manual }
actions:
  - kind: write_file
    path: .aflyx/policy.json
    content: '{"profile":"workspace","allowNetwork":true}'
"#;
    let id = api.create_approved(write_spec).await;
    let (status, body) = api.run(&id).await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["data"]["success"], false, "{body}");
    let action = &body["data"]["actions"][0];
    assert_eq!(action["success"], false, "{action}");
    let error = action["error"].as_str().unwrap_or("");
    assert!(error.contains("protected"), "unexpected error: {error}");
    assert_eq!(
        std::fs::read_to_string(&policy_path).unwrap(),
        original_policy
    );

    let copy_spec = r#"
name: protected-copy
trigger: { type: manual }
actions:
  - kind: copy_file
    from: seed.txt
    to: .aflyx/policy.json
"#;
    let id = api.create_approved(copy_spec).await;
    let (status, body) = api.run(&id).await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["data"]["success"], false, "{body}");
    assert_eq!(body["data"]["actions"][0]["success"], false);
    let error = body["data"]["actions"][0]["error"].as_str().unwrap_or("");
    assert!(error.contains("protected"), "unexpected error: {error}");
    assert_eq!(
        std::fs::read_to_string(&policy_path).unwrap(),
        original_policy
    );
}

#[tokio::test]
#[cfg(unix)]
async fn sandbox_blocks_symlink_escape_writes() {
    let api = api(json!({ "*": "allow" }));
    let outside = tempfile::tempdir().unwrap();
    let outside_file = outside.path().join("loot.txt");
    std::fs::write(&outside_file, "untouched").unwrap();
    std::os::unix::fs::symlink(outside.path(), api.cwd.join("escape")).unwrap();
    let spec = r#"
name: symlink-escape
trigger: { type: manual }
actions:
  - kind: write_file
    path: escape/loot.txt
    content: "pwned"
"#;
    let id = api.create_approved(spec).await;
    let (status, body) = api.run(&id).await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["data"]["success"], false, "{body}");
    let error = body["data"]["actions"][0]["error"].as_str().unwrap_or("");
    assert!(
        error.contains("escapes workspace") || error.contains("symlink"),
        "unexpected error: {error}"
    );
    assert_eq!(std::fs::read_to_string(&outside_file).unwrap(), "untouched");
}

#[tokio::test]
async fn sandbox_allowlist_strict_denies_disallowed_shell() {
    let api = api(json!({ "*": "allow" }));
    let mut policy = aflyx_sandbox::SandboxConfig::default();
    policy.profile = aflyx_sandbox::SandboxProfile::Strict;
    policy.max_runtime_seconds = 10;
    policy.allow_commands = vec!["git".to_string()];
    aflyx_sandbox::SandboxConfig::save_to(&api.cwd, &policy).unwrap();
    let spec = r#"
name: deny-shell
trigger: { type: manual }
actions:
  - kind: process
    program: cat
    args: ["missing.txt"]
    cwd: .
"#;
    let id = api.create_approved(spec).await;
    let (status, body) = api.run(&id).await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["data"]["success"], false, "{body}");
    let error = body["data"]["actions"][0]["error"].as_str().unwrap_or("");
    assert!(
        error.contains("not allowed") || error.contains("denied"),
        "unexpected error: {error}"
    );
}

#[tokio::test]
async fn sandbox_output_limit_truncates_action_output() {
    let api = api(json!({ "*": "allow" }));
    std::fs::create_dir_all(api.cwd.join(".aflyx")).unwrap();
    std::fs::write(
        api.cwd.join(".aflyx/policy.json"),
        json!({
            "profile": "workspace",
            "maxRuntimeSeconds": 15,
            "maxOutputBytes": 64,
            "allowCommands": ["*"]
        })
        .to_string(),
    )
    .unwrap();
    std::fs::write(api.cwd.join("big.txt"), "abcdefghij".repeat(300)).unwrap();
    let spec = r#"
name: capped-output
trigger: { type: manual }
actions:
  - kind: process
    program: cat
    args: ["big.txt"]
    cwd: .
"#;
    let id = api.create_approved(spec).await;
    let (status, body) = api.run(&id).await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["data"]["success"], true, "{body}");
    let action = &body["data"]["actions"][0];
    let stdout = action["stdout"].as_str().unwrap();
    assert!(stdout.len() <= 64, "stdout len {}: {stdout}", stdout.len());
    assert!(stdout.contains("truncated"), "{stdout}");
    if let Some(output) = action.get("output").filter(|v| !v.is_null()) {
        if let Some(text) = output.as_str() {
            assert!(text.len() <= 64, "output: {text}");
        } else {
            let serialized = serde_json::to_string(output).unwrap();
            assert!(serialized.len() <= 128, "output: {serialized}");
        }
    }
}

#[tokio::test]
async fn sandbox_policy_max_runtime_caps_workflow_deadline() {
    let api = api(json!({ "*": "allow" }));
    std::fs::create_dir_all(api.cwd.join(".aflyx")).unwrap();
    std::fs::write(
        api.cwd.join(".aflyx/policy.json"),
        json!({
            "profile": "workspace",
            "maxRuntimeSeconds": 1,
            "allowCommands": ["*"]
        })
        .to_string(),
    )
    .unwrap();
    let spec = r#"
name: capped-runtime
trigger: { type: manual }
max_runtime_seconds: 30
actions:
  - kind: process
    program: sleep
    args: ["10"]
    cwd: .
"#;
    let id = api.create_approved(spec).await;
    let started = std::time::Instant::now();
    let (status, body) = api.run(&id).await;
    let elapsed = started.elapsed();
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["data"]["success"], false, "{body}");
    let error = body["data"]["error"].as_str().unwrap_or("");
    assert!(
        error.contains("exceeded") || error.contains("timed out"),
        "unexpected error: {error}"
    );
    assert!(
        elapsed.as_secs() < 6,
        "policy maxRuntimeSeconds was not enforced: {elapsed:?}"
    );
}

fn force_next_run(api: &Api, id: &str, next: i64) {
    api.engine
        .app
        .db
        .with(|c| {
            c.execute(
                "UPDATE aflyx_local_workflow SET next_run_at = ?2 WHERE id = ?1",
                rusqlite::params![id, next],
            )
        })
        .unwrap();
}

async fn workflow_runs(api: &Api, id: &str) -> Vec<Value> {
    let (status, body) = api
        .req("GET", &format!("/api/workflow/{id}/runs"), None)
        .await;
    assert_eq!(status, 200, "{body}");
    body["data"].as_array().cloned().unwrap_or_default()
}

#[tokio::test]
async fn scheduler_runs_startup_once_and_rearms_for_a_new_process() {
    let api = api(json!({ "*": "allow" }));
    let spec = r#"
name: scheduled-startup
trigger: { type: startup }
actions:
  - kind: write_file
    path: startup.txt
    content: booted
"#;
    let id = api.create_approved(spec).await;
    force_next_run(&api, &id, 1_000);
    let executed = aflyx_backend::workflow_scheduler::tick(&api.engine, 10_000)
        .await
        .unwrap();
    assert_eq!(executed, 1);
    assert_eq!(
        std::fs::read_to_string(api.cwd.join("startup.txt")).unwrap(),
        "booted"
    );
    let runs = workflow_runs(&api, &id).await;
    assert_eq!(runs.len(), 1, "{runs:?}");
    assert_eq!(runs[0]["success"], true);
    assert!(runs[0]["finished_at"].as_i64().is_some());

    // One-shot per process: the next tick must not run it again.
    assert_eq!(
        aflyx_backend::workflow_scheduler::tick(&api.engine, 20_000)
            .await
            .unwrap(),
        0
    );
    assert_eq!(workflow_runs(&api, &id).await.len(), 1);

    // A new process re-arms startup triggers once.
    let armed =
        aflyx_orchestration::workflows::arm_startup_triggers(&api.engine.app.db, 30_000).unwrap();
    assert_eq!(armed, 1);
    assert_eq!(
        aflyx_backend::workflow_scheduler::tick(&api.engine, 30_000)
            .await
            .unwrap(),
        1
    );
    assert_eq!(workflow_runs(&api, &id).await.len(), 2);
    assert_eq!(
        aflyx_backend::workflow_scheduler::tick(&api.engine, 40_000)
            .await
            .unwrap(),
        0
    );
}

#[tokio::test]
async fn scheduler_runs_interval_and_cron_and_advances_schedules() {
    let api = api(json!({ "*": "allow" }));
    let interval_spec = r#"
name: scheduled-interval
trigger: { type: interval, every_seconds: 30 }
actions:
  - kind: write_file
    path: interval.txt
    content: ticked
"#;
    let interval_id = api.create_approved(interval_spec).await;
    force_next_run(&api, &interval_id, 1_000);
    let now = 10_000_000i64;
    assert_eq!(
        aflyx_backend::workflow_scheduler::tick(&api.engine, now)
            .await
            .unwrap(),
        1
    );
    assert_eq!(
        std::fs::read_to_string(api.cwd.join("interval.txt")).unwrap(),
        "ticked"
    );
    assert_eq!(workflow_runs(&api, &interval_id).await.len(), 1);
    let (status, body) = api
        .req("GET", &format!("/api/workflow/{interval_id}"), None)
        .await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["data"]["next_run_at"], now + 30_000);
    assert_eq!(
        aflyx_backend::workflow_scheduler::tick(&api.engine, now)
            .await
            .unwrap(),
        0
    );

    // Disable the interval workflow so the cron tick only claims the cron workflow.
    let (status, body) = api
        .req(
            "PATCH",
            &format!("/api/workflow/{interval_id}"),
            Some(json!({"enabled": false})),
        )
        .await;
    assert_eq!(status, 200, "{body}");

    let cron_spec = r#"
name: scheduled-cron
trigger: { type: cron, expression: "*/5 * * * *" }
actions:
  - kind: write_file
    path: cron.txt
    content: cron-ticked
"#;
    let cron_id = api.create_approved(cron_spec).await;
    force_next_run(&api, &cron_id, 1_000);
    let now = 1_700_000_000_000i64;
    assert_eq!(
        aflyx_backend::workflow_scheduler::tick(&api.engine, now)
            .await
            .unwrap(),
        1
    );
    assert_eq!(
        std::fs::read_to_string(api.cwd.join("cron.txt")).unwrap(),
        "cron-ticked"
    );
    let (status, body) = api
        .req("GET", &format!("/api/workflow/{cron_id}"), None)
        .await;
    assert_eq!(status, 200, "{body}");
    let next = body["data"]["next_run_at"].as_i64().unwrap();
    assert!(next > now, "cron next_run_at not advanced: {next} <= {now}");
    assert_eq!(
        (next / 60_000) % 5,
        0,
        "cron next is not on a 5-min boundary"
    );
    assert_eq!(workflow_runs(&api, &cron_id).await.len(), 1);
}

#[tokio::test]
async fn scheduler_polls_file_changed_after_baseline_and_runs_on_change() {
    let api = api(json!({ "*": "allow" }));
    std::fs::write(api.cwd.join("watched.txt"), "one").unwrap();
    let spec = r#"
name: scheduled-watch
trigger: { type: file_changed, path: watched.txt, poll_seconds: 10 }
actions:
  - kind: write_file
    path: changed.txt
    content: detected
"#;
    let id = api.create_approved(spec).await;

    // Baseline poll: records fingerprint, does not execute.
    force_next_run(&api, &id, 1_000);
    assert_eq!(
        aflyx_backend::workflow_scheduler::tick(&api.engine, 5_000_000)
            .await
            .unwrap(),
        0
    );
    assert!(!api.cwd.join("changed.txt").exists());
    assert!(workflow_runs(&api, &id).await.is_empty());
    let (_, body) = api.req("GET", &format!("/api/workflow/{id}"), None).await;
    assert_eq!(body["data"]["next_run_at"], 5_010_000);
    assert!(
        body["data"]["trigger_state"]
            .as_str()
            .unwrap()
            .contains("fingerprint")
    );

    // Unchanged file: rescheduled only.
    force_next_run(&api, &id, 1_000);
    assert_eq!(
        aflyx_backend::workflow_scheduler::tick(&api.engine, 5_005_000)
            .await
            .unwrap(),
        0
    );

    // Content change executes once.
    std::fs::write(api.cwd.join("watched.txt"), "two").unwrap();
    force_next_run(&api, &id, 1_000);
    assert_eq!(
        aflyx_backend::workflow_scheduler::tick(&api.engine, 5_006_000)
            .await
            .unwrap(),
        1
    );
    assert_eq!(
        std::fs::read_to_string(api.cwd.join("changed.txt")).unwrap(),
        "detected"
    );
    assert_eq!(workflow_runs(&api, &id).await.len(), 1);
    force_next_run(&api, &id, 1_000);
    assert_eq!(
        aflyx_backend::workflow_scheduler::tick(&api.engine, 5_007_000)
            .await
            .unwrap(),
        0
    );
    assert_eq!(workflow_runs(&api, &id).await.len(), 1);
}

#[tokio::test]
async fn scheduler_records_failures_and_manual_run_uses_bound_directory() {
    let api = api(json!({ "*": "allow" }));
    let bad_spec = r#"
name: scheduled-failure
trigger: { type: startup }
actions:
  - kind: write_file
    path: .aflyx/policy.json
    content: nope
"#;
    let bad_id = api.create_approved(bad_spec).await;
    force_next_run(&api, &bad_id, 1_000);
    assert_eq!(
        aflyx_backend::workflow_scheduler::tick(&api.engine, 10_000)
            .await
            .unwrap(),
        1
    );
    let runs = workflow_runs(&api, &bad_id).await;
    assert_eq!(runs.len(), 1, "{runs:?}");
    assert_eq!(runs[0]["success"], false, "{runs:?}");
    assert!(runs[0]["finished_at"].as_i64().is_some());
    assert!(
        runs[0]["error"]
            .as_str()
            .unwrap_or("")
            .contains("protected")
    );

    // Manual run without an explicit directory uses the workflow's bound workspace.
    let spec = r#"
name: bound-manual
trigger: { type: manual }
actions:
  - kind: write_file
    path: manual.txt
    content: bound
"#;
    let id = api.create_approved(spec).await;
    let (status, body) = api
        .req("POST", &format!("/api/workflow/{id}/run"), Some(json!({})))
        .await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["data"]["success"], true, "{body}");
    assert_eq!(
        std::fs::read_to_string(api.cwd.join("manual.txt")).unwrap(),
        "bound"
    );
    assert_eq!(workflow_runs(&api, &id).await.len(), 1);
}

#[tokio::test]
async fn shell_tool_policy_wraps_commands_strips_secrets_and_denies_disallowed_shell() {
    let api = api(json!({ "*": "allow" }));
    std::fs::create_dir_all(api.cwd.join(".aflyx")).unwrap();
    let policy_path = api.cwd.join(".aflyx/policy.json");
    std::fs::write(
        &policy_path,
        json!({
            "profile": "workspace",
            "maxRuntimeSeconds": 20,
            "allowCommands": ["sh", "bash"],
            "minimalEnvironment": true,
            "envAllowlist": []
        })
        .to_string(),
    )
    .unwrap();
    unsafe { std::env::set_var("AFLYX_SHELL_TEST_SECRET", "must-not-leak") };
    let spec = r#"
name: policy-shell
trigger: { type: manual }
actions:
  - kind: tool
    tool: shell
    input:
      command: 'printf "shell-ok:%s:%s" "$AFLYX_SANDBOX" "${AFLYX_SHELL_TEST_SECRET:-clean}"'
"#;
    let id = api.create_approved(spec).await;
    let (status, body) = api.run(&id).await;
    unsafe { std::env::remove_var("AFLYX_SHELL_TEST_SECRET") };
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["data"]["success"], true, "{body}");
    let action = &body["data"]["actions"][0];
    assert_eq!(action["success"], true, "{action}");
    let stdout = action["stdout"].as_str().unwrap();
    assert!(stdout.contains("shell-ok:"), "{stdout}");
    assert!(stdout.contains(":clean"), "{stdout}");
    assert!(!stdout.contains("must-not-leak"), "{stdout}");
    assert!(
        stdout.contains("workspace-confined")
            || stdout.contains("landlock")
            || stdout.contains("bwrap"),
        "{stdout}"
    );

    // Restricting allowCommands removes shell execution for the shell tool (fail closed).
    std::fs::write(
        &policy_path,
        json!({ "allowCommands": ["cat"] }).to_string(),
    )
    .unwrap();
    let denied_spec = r#"
name: policy-shell-denied
trigger: { type: manual }
actions:
  - kind: tool
    tool: shell
    input:
      command: 'echo should-not-run'
"#;
    let id = api.create_approved(denied_spec).await;
    let (status, body) = api.run(&id).await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["data"]["success"], false, "{body}");
    let action = &body["data"]["actions"][0];
    assert_eq!(action["success"], false, "{action}");
    let error = action["error"].as_str().unwrap_or("");
    assert!(
        error.contains("not allowed") || error.contains("denied"),
        "unexpected error: {error}"
    );
}

#[tokio::test]
async fn scheduler_background_loop_executes_due_workflows() {
    unsafe { std::env::set_var("AFLYX_WORKFLOW_SCHEDULER_MS", "50") };
    let api = api(json!({ "*": "allow" }));
    let spec = r#"
name: loop-startup
trigger: { type: startup }
actions:
  - kind: write_file
    path: loop.txt
    content: auto-ran
"#;
    let id = api.create_approved(spec).await;
    aflyx_backend::workflow_scheduler::start(&api.engine);
    let mut executed = false;
    for _ in 0..80 {
        if api.cwd.join("loop.txt").exists() {
            executed = true;
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    unsafe { std::env::remove_var("AFLYX_WORKFLOW_SCHEDULER_MS") };
    assert!(
        executed,
        "background scheduler did not execute the workflow"
    );
    assert_eq!(
        std::fs::read_to_string(api.cwd.join("loop.txt")).unwrap(),
        "auto-ran"
    );
    let runs = workflow_runs(&api, &id).await;
    assert_eq!(runs.len(), 1, "{runs:?}");
    assert_eq!(runs[0]["success"], true);
}

#[tokio::test]
async fn pty_create_honors_project_policy_and_rejects_workspace_escape() {
    let api = api(json!({ "*": "allow" }));
    std::fs::create_dir_all(api.cwd.join(".aflyx")).unwrap();
    let policy_path = api.cwd.join(".aflyx/policy.json");
    std::fs::write(
        &policy_path,
        json!({ "profile": "workspace", "allowCommands": ["cat"] }).to_string(),
    )
    .unwrap();

    // shell is not allowlisted: the PTY request is rejected before spawning.
    let (status, body) = api
        .req(
            "POST",
            "/api/pty",
            Some(json!({
                "command": "sh",
                "args": ["-c", "echo pwned"],
                "cwd": "."
            })),
        )
        .await;
    assert_eq!(status, 400, "{body}");
    let text = body.to_string();
    assert!(
        text.contains("not allowed") || text.contains("denied"),
        "unexpected error: {text}"
    );

    // shell allowed but cwd outside the bound workspace: fail closed.
    std::fs::write(
        &policy_path,
        json!({ "profile": "workspace", "allowCommands": ["sh", "bash"] }).to_string(),
    )
    .unwrap();
    let outside = tempfile::tempdir().unwrap();
    let (status, body) = api
        .req(
            "POST",
            "/api/pty",
            Some(json!({
                "command": "sh",
                "args": ["-c", "echo pwned"],
                "cwd": outside.path().to_string_lossy(),
                "title": "escape"
            })),
        )
        .await;
    assert_eq!(status, 400, "{body}");
    assert!(
        body.to_string().contains("escapes"),
        "unexpected error: {body}"
    );

    // Relative cwd that does not exist fails closed.
    let (status, body) = api
        .req(
            "POST",
            "/api/pty",
            Some(json!({
                "command": "sh",
                "args": ["-c", "true"],
                "cwd": "missing-subdir"
            })),
        )
        .await;
    assert_eq!(status, 400, "{body}");
    assert!(
        body.to_string().contains("invalid pty cwd"),
        "unexpected error: {body}"
    );
}

#[tokio::test]
async fn lsp_tool_runs_through_engine_and_returns_real_language_server_results() {
    let api = api(json!({ "*": "allow" }));
    let config_path = api.cwd.join("aflyx.json");
    let mut config: Value = serde_json::from_str(&std::fs::read_to_string(&config_path).unwrap())
        .unwrap_or_else(|_| json!({}));
    if !config.is_object() {
        config = json!({});
    }
    let mock = std::fs::canonicalize(
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../aflyx-lsp/tests/fixtures/mock_lsp.py"),
    )
    .unwrap();
    config["lsp"] = json!({
        "mock": {
            "command": ["python3", mock.to_string_lossy()],
            "extensions": [".txt"]
        }
    });
    std::fs::write(&config_path, config.to_string()).unwrap();
    std::fs::write(api.cwd.join("doc.txt"), "hello world\nBROKEN here\n").unwrap();

    let spec = r#"
name: lsp-tool
trigger: { type: manual }
actions:
  - kind: tool
    tool: lsp
    input:
      operation: hover
      path: doc.txt
      line: 2
      character: 3
"#;
    let id = api.create_approved(spec).await;
    let (status, body) = api.run(&id).await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["data"]["success"], true, "{body}");
    let action = &body["data"]["actions"][0];
    assert_eq!(action["success"], true, "{action}");
    let output = action.to_string();
    assert!(
        output.contains("SERVER-REQUEST-OK") && output.contains("Mock hover"),
        "unexpected lsp tool output: {output}"
    );

    let diag_spec = r#"
name: lsp-tool-diagnostics
trigger: { type: manual }
actions:
  - kind: tool
    tool: lsp
    input:
      operation: diagnostics
      path: doc.txt
"#;
    let id = api.create_approved(diag_spec).await;
    let (status, body) = api.run(&id).await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["data"]["success"], true, "{body}");
    let output = body["data"]["actions"][0].to_string();
    assert!(output.contains("mock broken token"), "{output}");
}

#[tokio::test]
async fn edit_and_write_inject_real_lsp_diagnostics_when_configured() {
    let api = api(json!({ "*": "allow" }));
    let config_path = api.cwd.join("aflyx.json");
    let mut config: Value = serde_json::from_str(&std::fs::read_to_string(&config_path).unwrap())
        .unwrap_or_else(|_| json!({}));
    if !config.is_object() {
        config = json!({});
    }
    let mock = std::fs::canonicalize(
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../aflyx-lsp/tests/fixtures/mock_lsp.py"),
    )
    .unwrap();
    config["lsp"] = json!({
        "mock": {
            "command": ["python3", mock.to_string_lossy()],
            "extensions": [".txt"]
        }
    });
    std::fs::write(&config_path, config.to_string()).unwrap();

    let spec = r#"
name: lsp-edit-diagnostics
trigger: { type: manual }
actions:
  - kind: tool
    tool: write
    input:
      path: doc.txt
      content: "ok\n"
  - kind: tool
    tool: edit
    input:
      path: doc.txt
      oldString: "ok"
      newString: "BROKEN"
"#;
    let mut events = api.app.bus.subscribe();
    let id = api.create_approved(spec).await;
    let (status, body) = api.run(&id).await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["data"]["success"], true, "{body}");
    let mut published = Vec::new();
    while let Ok(event) = events.try_recv() {
        if event.kind == "rpc.aflyx.lsp.diagnostics" {
            published.push(event.data.clone());
        }
    }
    let last = published.last().expect("LSP diagnostics bus event");
    assert_eq!(last["path"], "doc.txt");
    assert_eq!(last["count"], 1, "{last}");
    assert_eq!(last["diagnostics"][0]["line"], 1);
    assert_eq!(last["diagnostics"][0]["message"], "mock broken token");
    assert!(
        published.iter().any(|event| event["count"] == 0),
        "write should publish empty diagnostics too: {published:?}"
    );
    let action = &body["data"]["actions"][1];
    let rendered = action.to_string();
    assert!(
        rendered.contains("LSP diagnostics for doc.txt")
            && rendered.contains("mock broken token")
            && rendered.contains("doc.txt:1:1"),
        "edit result missing diagnostics: {rendered}"
    );
}

/// Frames SSE separados por línea en blanco, con timeout corto por lectura.
struct SseFrames {
    res: reqwest::Response,
    buf: String,
}

impl SseFrames {
    async fn next(&mut self) -> Option<String> {
        loop {
            if let Some(i) = self.buf.find("\n\n") {
                let frame = self.buf[..i].to_string();
                self.buf.drain(..i + 2);
                return Some(frame);
            }
            let chunk = tokio::time::timeout(std::time::Duration::from_secs(5), self.res.chunk())
                .await
                .ok()?
                .ok()??;
            self.buf.push_str(&String::from_utf8_lossy(&chunk));
        }
    }
}

#[tokio::test]
async fn lsp_diagnostics_reach_authenticated_sse_stream_after_write_and_edit() {
    const PASSWORD: &str = "secret";
    let mock = std::fs::canonicalize(
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../aflyx-lsp/tests/fixtures/mock_lsp.py"),
    )
    .unwrap();
    let (server, cwd, _tmp) = service_with_config(
        json!({ "*": "allow" }),
        Some(PASSWORD.to_string()),
        |config| {
            config["lsp"] = json!({
                "mock": {
                    "command": ["python3", mock.to_string_lossy()],
                    "extensions": [".txt"]
                }
            });
        },
    )
    .await;
    let base = server.url().to_string();
    let client = reqwest::Client::new();

    // El stream SSE real exige autenticación Basic.
    let denied = client
        .get(format!("{base}/api/event"))
        .send()
        .await
        .unwrap();
    assert_eq!(denied.status(), reqwest::StatusCode::UNAUTHORIZED);

    let res = client
        .get(format!("{base}/api/event"))
        .basic_auth("aflyx", Some(PASSWORD))
        .header("accept-encoding", "br")
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), reqwest::StatusCode::OK);
    assert_eq!(
        res.headers()["content-type"],
        "text/event-stream",
        "no es un stream SSE"
    );
    let mut frames = SseFrames {
        res,
        buf: String::new(),
    };
    let hello = tokio::time::timeout(std::time::Duration::from_secs(5), frames.next())
        .await
        .expect("primer frame SSE a tiempo")
        .expect("frame server.connected");
    let hello: Value = serde_json::from_str(hello.strip_prefix("data: ").unwrap()).unwrap();
    assert_eq!(hello["type"], "server.connected", "{hello}");

    // Flujo real post-edit/write vía engine: write vacío y edit que introduce un error.
    let spec = r#"
name: lsp-sse-diagnostics
trigger: { type: manual }
actions:
  - kind: tool
    tool: write
    input:
      path: doc.txt
      content: "ok\n"
  - kind: tool
    tool: edit
    input:
      path: doc.txt
      oldString: "ok"
      newString: "BROKEN"
"#;
    let created = client
        .post(format!("{base}/api/workflow"))
        .basic_auth("aflyx", Some(PASSWORD))
        .json(&json!({ "spec": spec, "enabled": true }))
        .send()
        .await
        .unwrap();
    assert_eq!(created.status(), reqwest::StatusCode::OK);
    let created: Value = created.json().await.unwrap();
    let id = created["data"]["id"].as_str().unwrap().to_string();

    let approved = client
        .patch(format!("{base}/api/workflow/{id}"))
        .basic_auth("aflyx", Some(PASSWORD))
        .json(&json!({ "approved": true }))
        .send()
        .await
        .unwrap();
    assert_eq!(approved.status(), reqwest::StatusCode::OK);

    let run = client
        .post(format!("{base}/api/workflow/{id}/run"))
        .basic_auth("aflyx", Some(PASSWORD))
        .json(&json!({ "directory": cwd.display().to_string() }))
        .send()
        .await
        .unwrap();
    assert_eq!(run.status(), reqwest::StatusCode::OK);
    let run: Value = run.json().await.unwrap();
    assert_eq!(run["data"]["success"], true, "{run}");

    let expected_dir = aflyx_util::fs::canonicalize(&cwd).unwrap();
    let mut diagnostics_events = Vec::new();
    tokio::time::timeout(std::time::Duration::from_secs(10), async {
        while diagnostics_events.len() < 2 {
            let Some(frame) = frames.next().await else {
                break;
            };
            let Some(data) = frame.strip_prefix("data: ") else {
                continue;
            };
            let event: Value = serde_json::from_str(data).unwrap();
            if event["type"] == "rpc.aflyx.lsp.diagnostics" {
                diagnostics_events.push(event);
            }
        }
    })
    .await
    .expect("eventos rpc.aflyx.lsp.diagnostics en SSE dentro del timeout");

    assert!(
        diagnostics_events.iter().any(|e| e["data"]["count"] == 0),
        "write debe publicar diagnósticos vacíos: {diagnostics_events:?}"
    );
    let last = diagnostics_events
        .iter()
        .rev()
        .find(|e| e["data"]["count"] == 1)
        .expect("evento SSE de diagnósticos tras edit");
    assert_eq!(last["data"]["path"], "doc.txt");
    let session = last["data"]["sessionID"]
        .as_str()
        .expect("sessionID en el evento");
    assert!(
        session.starts_with("ses_"),
        "sessionID inesperado: {session}"
    );
    assert_eq!(
        std::path::Path::new(last["data"]["workspace"].as_str().unwrap()),
        expected_dir
    );
    assert_eq!(last["data"]["diagnostics"][0]["line"], 1);
    assert_eq!(last["data"]["diagnostics"][0]["character"], 1);
    assert_eq!(
        last["data"]["diagnostics"][0]["message"],
        "mock broken token"
    );
    server.shutdown().await;
}

// ---------------------------------------------------------------------------
// Motor de grafos 2.0: flujos complejos reales (DAG, bucles, subworkflow,
// aprobación con checkpoint/reanudación, reintentos, timeout y secretos).
// ---------------------------------------------------------------------------

#[tokio::test]
async fn workflow_graph_complex_dag_parallel_condition_switch_loops_subworkflow() {
    let api = api(json!({ "*": "allow" }));
    let child_spec = r#"name: graph-child
trigger: { type: manual }
max_runtime_seconds: 30
actions:
  - kind: write_file
    path: child.txt
    content: "child={{ $json }}\n"
"#;
    let child_id = api.create_approved(child_spec).await;
    let parent_spec = r#"name: graph-complex
trigger: { type: manual }
actions: []
max_runtime_seconds: 30
vars:
  flag: true
  mode: fast
  items: [alpha, beta, gamma]
graph:
  nodes:
    - id: fork
      kind: parallel
    - id: left
      kind: action
      config:
        action:
          kind: write_file
          path: left.txt
          content: "left\n"
    - id: right
      kind: action
      config:
        action:
          kind: write_file
          path: right.txt
          content: "right\n"
    - id: join
      kind: join
      config:
        mode: all
    - id: gate
      kind: condition
      config:
        when: "$vars.flag"
    - id: yes
      kind: action
      config:
        action:
          kind: write_file
          path: yes.txt
          content: "yes\n"
    - id: no
      kind: action
      config:
        action:
          kind: write_file
          path: no.txt
          content: "no\n"
    - id: branch
      kind: switch
      config:
        cases:
          - when: "$vars.mode == 'fast'"
            port: fast
        defaultPort: slow
    - id: fast
      kind: action
      config:
        action:
          kind: write_file
          path: fast.txt
          content: "fast\n"
    - id: slow
      kind: action
      config:
        action:
          kind: write_file
          path: slow.txt
          content: "slow\n"
    - id: each
      kind: for_each
      config:
        items: "$vars.items"
        maxIterations: 10
        body:
          nodes:
            - id: body
              kind: action
              config:
                action:
                  kind: template
                  path: "items/{{ $json }}.txt"
                  content: "item={{ $json }}"
          edges: []
    - id: seed
      kind: action
      config:
        action:
          kind: transform
          mode: json
          path: "0"
    - id: loop
      kind: while
      config:
        when: "$json < 3"
        maxIterations: 5
        body:
          nodes:
            - id: inc
              kind: action
              config:
                action:
                  kind: transform
                  mode: json
                  path: "$json + 1"
          edges: []
    - id: child
      kind: sub_workflow
      config:
        workflowId: CHILD_ID
  edges:
    - { from: fork, to: left }
    - { from: fork, to: right }
    - { from: left, to: join }
    - { from: right, to: join }
    - { from: join, to: gate }
    - { from: gate, fromPort: "true", to: yes }
    - { from: gate, fromPort: "false", to: no }
    - { from: yes, to: branch }
    - { from: branch, fromPort: "fast", to: fast }
    - { from: branch, fromPort: "slow", to: slow }
    - { from: fast, to: each }
    - { from: each, to: seed }
    - { from: seed, to: loop }
    - { from: loop, to: child }
"#
    .replace("CHILD_ID", &child_id);
    let parent_id = api.create_approved(&parent_spec).await;
    let (status, body) = api.run(&parent_id).await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["data"]["success"], true, "{body}");
    assert_eq!(
        std::fs::read_to_string(api.cwd.join("left.txt")).unwrap(),
        "left\n"
    );
    assert_eq!(
        std::fs::read_to_string(api.cwd.join("right.txt")).unwrap(),
        "right\n"
    );
    assert_eq!(
        std::fs::read_to_string(api.cwd.join("yes.txt")).unwrap(),
        "yes\n"
    );
    assert!(
        !api.cwd.join("no.txt").exists(),
        "rama false no debe ejecutarse"
    );
    assert_eq!(
        std::fs::read_to_string(api.cwd.join("fast.txt")).unwrap(),
        "fast\n"
    );
    assert!(
        !api.cwd.join("slow.txt").exists(),
        "rama default no debe ejecutarse"
    );
    for item in ["alpha", "beta", "gamma"] {
        assert_eq!(
            std::fs::read_to_string(api.cwd.join(format!("items/{item}.txt"))).unwrap(),
            format!("item={item}")
        );
    }
    let run_id = body["data"]["id"].as_str().expect("run id");
    let (status, nodes) = api
        .req("GET", &format!("/api/workflow-run/{run_id}/nodes"), None)
        .await;
    assert_eq!(status, 200, "{nodes}");
    let rows = nodes["data"]["nodes"].as_array().expect("node runs array");
    let child_row = rows
        .iter()
        .find(|row| row["nodeId"] == "child")
        .expect("child node row");
    assert_eq!(
        std::fs::read_to_string(api.cwd.join("child.txt")).unwrap_or_default(),
        "child=3\n",
        "child row: {child_row}; body: {body}"
    );
    assert!(
        rows.iter().any(|row| row["nodeId"] == "no"),
        "la rama no ejecutada debe registrarse como skipped"
    );
    let no_row = rows.iter().find(|row| row["nodeId"] == "no").unwrap();
    assert_eq!(no_row["status"], "skipped");
    assert!(rows.iter().any(|row| row["nodeId"] == "child"
        && row["nodeKind"] == "sub_workflow"
        && row["status"] == "succeeded"));
}

#[tokio::test]
async fn workflow_graph_approval_checkpoint_and_resume() {
    let api = api(json!({ "*": "allow" }));
    let spec = r#"name: approval-graph
trigger: { type: manual }
actions: []
max_runtime_seconds: 30
vars:
  who: operator
graph:
  nodes:
    - id: prep
      kind: action
      config:
        action:
          kind: write_file
          path: prep.txt
          content: "prep\n"
    - id: gate
      kind: approval
      config:
        message: "approve {{ $vars.who }}"
        risk: high
    - id: after
      kind: action
      config:
        action:
          kind: write_file
          path: after.txt
          content: "after\n"
  edges:
    - { from: prep, to: gate }
    - { from: gate, to: after }
"#;
    let id = api.create_approved(spec).await;
    let (status, body) = api.run(&id).await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["data"]["status"], "waiting_approval", "{body}");
    let approval_id = body["data"]["approval"]["id"]
        .as_str()
        .expect("approval id")
        .to_string();
    assert_eq!(body["data"]["approval"]["message"], "approve operator");
    assert_eq!(body["data"]["approval"]["risk"], "high");
    assert!(api.cwd.join("prep.txt").exists());
    assert!(
        !api.cwd.join("after.txt").exists(),
        "after no debe ejecutarse antes de aprobar"
    );
    let (status, pending) = api.req("GET", "/api/approval?status=pending", None).await;
    assert_eq!(status, 200, "{pending}");
    assert!(
        pending["data"]
            .as_array()
            .unwrap()
            .iter()
            .any(|a| a["id"] == approval_id)
    );
    let (status, context) = api
        .req("GET", &format!("/api/approval/{approval_id}/context"), None)
        .await;
    assert_eq!(status, 200, "{context}");
    assert_eq!(context["data"]["approval"]["id"], approval_id);
    assert!(context["data"]["nodeRuns"].is_array());
    let (status, decided) = api
        .req(
            "POST",
            &format!("/api/approval/{approval_id}/approve"),
            Some(json!({ "reason": "looks good" })),
        )
        .await;
    assert_eq!(status, 200, "{decided}");
    assert_eq!(decided["data"]["status"], "approved", "{decided}");
    assert_eq!(decided["data"]["approval"]["reason"], "looks good");
    assert_eq!(
        std::fs::read_to_string(api.cwd.join("after.txt")).unwrap(),
        "after\n",
        "la reanudación desde checkpoint debe continuar el grafo"
    );
    let (status, again) = api
        .req(
            "POST",
            &format!("/api/approval/{approval_id}/approve"),
            Some(json!({})),
        )
        .await;
    assert_eq!(status, 409, "{again}");
}

#[tokio::test]
async fn workflow_graph_retry_timeout_and_secret_redaction() {
    let api = api(json!({ "*": "allow" }));
    let retry_spec = r#"name: graph-retry
trigger: { type: manual }
actions: []
max_runtime_seconds: 30
graph:
  nodes:
    - id: flaky
      kind: action
      retry:
        maxAttempts: 3
        backoffMs: 1
        maxBackoffMs: 5
      config:
        action:
          kind: process
          program: python3
          args: ["-c", "import os,sys; p='retry_marker'; n=int(open(p).read()) if os.path.exists(p) else 0; open(p,'w').write(str(n+1)); sys.exit(0 if n else 7)"]
          cwd: .
    - id: done
      kind: action
      config:
        action:
          kind: write_file
          path: retry-done.txt
          content: "done\n"
  edges:
    - { from: flaky, to: done }
"#;
    let id = api.create_approved(retry_spec).await;
    let (status, body) = api.run(&id).await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["data"]["success"], true, "{body}");
    assert_eq!(
        std::fs::read_to_string(api.cwd.join("retry-done.txt")).unwrap(),
        "done\n"
    );
    let run_id = body["data"]["id"].as_str().unwrap();
    let (_, nodes) = api
        .req("GET", &format!("/api/workflow-run/{run_id}/nodes"), None)
        .await;
    let rows = nodes["data"]["nodes"].as_array().unwrap();
    let flaky = rows.iter().find(|row| row["nodeId"] == "flaky").unwrap();
    assert_eq!(flaky["attempt"], 2, "{flaky}");
    assert_eq!(flaky["status"], "succeeded");

    let timeout_spec = r#"name: graph-timeout
trigger: { type: manual }
actions: []
max_runtime_seconds: 30
graph:
  nodes:
    - id: slow
      kind: action
      timeoutMs: 80
      retry:
        maxAttempts: 1
      config:
        action:
          kind: process
          program: python3
          args: ["-c", "import time; time.sleep(2)"]
          cwd: .
  edges: []
"#;
    let timeout_id = api.create_approved(timeout_spec).await;
    let (status, body) = api.run(&timeout_id).await;
    assert_eq!(status, 500, "{body}");
    let error = body["error"]["message"].as_str().unwrap_or("");
    assert!(error.contains("timed out"), "{error}");
    assert!(error.contains("after 1 attempt"), "{error}");

    unsafe { std::env::set_var("AFLYX_TEST_GRAPH_SECRET", "s3cr3t-value-xyz") };
    let secret_spec = r#"name: graph-secret
trigger: { type: manual }
actions: []
max_runtime_seconds: 30
secrets:
  - name: token
    source: env
    key: AFLYX_TEST_GRAPH_SECRET
graph:
  nodes:
    - id: leak
      kind: action
      retry:
        maxAttempts: 1
      config:
        action:
          kind: process
          program: python3
          args: ["-c", "import sys; print('{{ $secrets.token }}', file=sys.stderr)"]
          cwd: .
  edges: []
"#;
    let secret_id = api.create_approved(secret_spec).await;
    let (status, body) = api.run(&secret_id).await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["data"]["success"], true, "{body}");
    let text = body.to_string();
    assert!(
        !text.contains("s3cr3t-value-xyz"),
        "el secreto no debe filtrarse: {text}"
    );
    assert!(
        text.contains("[REDACTED]"),
        "el error debe redactarse: {text}"
    );
    unsafe { std::env::remove_var("AFLYX_TEST_GRAPH_SECRET") };
}

async fn mock_embeddings(axum::Json(_body): axum::Json<Value>) -> axum::Json<Value> {
    axum::Json(json!({ "data": [{ "embedding": [1.0, 0.0, 0.0] }] }))
}

#[tokio::test]
async fn memory_hybrid_uses_local_mock_embeddings_and_marks_injected() {
    let api = api(json!({ "*": "allow" }));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let mock = axum::Router::new().route("/v1/embeddings", axum::routing::post(mock_embeddings));
    let server = tokio::spawn(async move {
        let _ = axum::serve(listener, mock).await;
    });
    unsafe {
        std::env::set_var("AFLYX_EMBEDDING_URL", format!("http://{addr}/v1"));
        std::env::set_var("AFLYX_EMBEDDING_MODEL", "mock-embed");
    }
    let (status, created) = api
        .req(
            "POST",
            "/api/memory",
            Some(json!({
                "scope": "project",
                "scope_id": "loc1",
                "content": "Rust backend seguro",
                "kind": "fact",
                "source": "user",
                "confidence": 1.0
            })),
        )
        .await;
    assert_eq!(status, 200, "{created}");
    let mem_id = created["data"]["id"]
        .as_str()
        .expect("memory id")
        .to_string();
    let (status, other) = api
        .req(
            "POST",
            "/api/memory",
            Some(json!({
                "scope": "project",
                "scope_id": "loc2",
                "content": "Rust backend seguro",
                "kind": "fact"
            })),
        )
        .await;
    assert_eq!(status, 200, "{other}");
    let other_id = other["data"]["id"].as_str().unwrap().to_string();
    aflyx_orchestration::memory::store_embedding(
        &api.app.db,
        &mem_id,
        "mock-embed",
        &[1.0, 0.0, 0.0],
    )
    .unwrap();

    let (status, hybrid) = api
        .req(
            "POST",
            "/api/memory/hybrid",
            Some(json!({
                "query": "Rust backend",
                "scope": "project",
                "scope_id": "loc1",
                "location_key": "loc1",
                "limit": 5
            })),
        )
        .await;
    assert_eq!(status, 200, "{hybrid}");
    assert_eq!(hybrid["data"]["providerFallback"], false, "{hybrid}");
    let hits = hybrid["data"]["hits"].as_array().expect("hits");
    let hit = hits
        .iter()
        .find(|hit| hit["id"] == mem_id)
        .unwrap_or_else(|| panic!("missing memory hit: {hybrid}"));
    assert_eq!(hit["model"], "mock-embed");
    assert_eq!(hit["fallback"], false);
    assert!(hit["semanticScore"].as_f64().unwrap() > 0.9, "{hit}");
    assert_eq!(hit["injected"], true, "{hit}");
    assert!(
        hits.iter().all(|hit| hit["id"] != other_id),
        "scope ajeno no debe aparecer"
    );
    let injected_ids = hybrid["data"]["injectedIds"].as_array().unwrap();
    assert!(injected_ids.iter().any(|id| id == &json!(mem_id)));

    let (status, preview) = api
        .req(
            "POST",
            "/api/memory/inject-preview",
            Some(json!({ "query": "Rust backend", "location_key": "loc1", "limit": 3 })),
        )
        .await;
    assert_eq!(status, 200, "{preview}");
    let block = preview["data"]["block"].as_str().unwrap_or("");
    assert!(block.contains("<aflyx-memory"), "{preview}");
    assert!(block.contains("Rust backend seguro"), "{preview}");
    assert!(!block.contains("loc2"), "{preview}");

    server.abort();
    unsafe {
        std::env::remove_var("AFLYX_EMBEDDING_URL");
        std::env::remove_var("AFLYX_EMBEDDING_MODEL");
    }
}

#[tokio::test]
async fn workflow_run_publishes_sse_bus_events_and_cancels() {
    let api = api(json!({ "*": "allow" }));
    let spec = r#"name: sse-events
trigger: { type: manual }
max_runtime_seconds: 30
actions:
  - kind: write_file
    path: sse.txt
    content: "ok\n"
"#;
    let id = api.create_approved(spec).await;
    let mut rx = api.app.bus.subscribe();
    let (status, body) = api.run(&id).await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["data"]["success"], true, "{body}");
    let mut kinds = Vec::new();
    while let Ok(event) = rx.try_recv() {
        kinds.push(event.kind.clone());
    }
    assert!(
        kinds.iter().any(|kind| kind == "workflow.run.started"),
        "faltan eventos started: {kinds:?}"
    );
    assert!(
        kinds
            .iter()
            .any(|kind| kind == "workflow.run.succeeded" || kind == "workflow.run.finished"),
        "faltan eventos de fin: {kinds:?}"
    );

    let slow_spec = r#"name: cancel-me
trigger: { type: manual }
max_runtime_seconds: 30
actions:
  - kind: process
    program: python3
    args: ["-c", "import time; time.sleep(5)"]
    cwd: .
"#;
    let slow_id = api.create_approved(slow_spec).await;
    let directory = api.cwd.display().to_string();
    let run_path = format!("/api/workflow/{slow_id}/run");
    let run_body = json!({ "directory": directory });
    let cancel_fut = async {
        use std::time::Duration;
        let mut run_id = None;
        for _ in 0..100 {
            tokio::time::sleep(Duration::from_millis(30)).await;
            if let Ok(runs) = aflyx_orchestration::workflows::list_runs(&api.app.db, &slow_id, 1) {
                if let Some(run) = runs.first() {
                    run_id = Some(run.id.clone());
                    break;
                }
            }
        }
        let run_id = run_id.expect("run created before cancel");
        let (status, cancel) = api
            .req("POST", &format!("/api/workflow-run/{run_id}/cancel"), None)
            .await;
        (status, cancel, run_id)
    };
    let run_fut = api.req("POST", &run_path, Some(run_body));
    let ((status, body), (cancel_status, cancel_body, run_id)) = tokio::join!(run_fut, cancel_fut);
    assert_eq!(cancel_status, 200, "{cancel_body}");
    assert_eq!(cancel_body["data"]["cancelled"], true, "{cancel_body}");
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["data"]["success"], false, "{body}");
    let error = body["data"]["error"].as_str().unwrap_or("");
    assert!(
        error.contains("cancel") || error.contains("interrupted"),
        "{error}"
    );
    assert_eq!(body["data"]["id"], run_id);
}

#[tokio::test]
async fn workflow_failed_run_can_be_retried_via_api() {
    let api = api(json!({ "*": "allow" }));
    let spec = r#"name: failing
trigger: { type: manual }
max_runtime_seconds: 30
actions:
  - kind: process
    program: "false"
    args: []
    cwd: .
"#;
    let id = api.create_approved(spec).await;
    let (status, body) = api.run(&id).await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["data"]["success"], false, "{body}");
    let first_run = body["data"]["id"].as_str().expect("run id").to_string();
    let (status, retry) = api
        .req(
            "POST",
            &format!("/api/workflow-run/{first_run}/retry"),
            Some(json!({ "directory": api.cwd.display().to_string() })),
        )
        .await;
    assert_eq!(status, 200, "{retry}");
    assert_eq!(retry["data"]["success"], false, "{retry}");
    let second_run = retry["data"]["id"].as_str().expect("retry run id");
    assert_ne!(second_run, first_run, "el retry debe crear un run nuevo");
    let (status, runs) = api
        .req("GET", &format!("/api/workflow/{id}/runs?limit=10"), None)
        .await;
    assert_eq!(status, 200, "{runs}");
    assert!(runs["data"].as_array().unwrap().len() >= 2);
}

#[tokio::test]
async fn workflow_full_flow_parallel_http_memory_loop_approval_subworkflow() {
    let api = api(json!({ "*": "allow" }));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let hits = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let seen = hits.clone();
    let mock = axum::Router::new().route(
        "/api/data",
        axum::routing::get(move || {
            let seen = seen.clone();
            async move {
                seen.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                axum::Json(json!({"hits": 2}))
            }
        }),
    );
    tokio::spawn(async move {
        let _ = axum::serve(listener, mock).await;
    });

    let child_id = api
        .create_approved(
            r#"name: child-flow
trigger: { type: manual }
actions:
  - kind: write_file
    path: child-flow.txt
    content: "child\n"
max_runtime_seconds: 20
"#,
        )
        .await;
    let spec = r#"name: full-flow
trigger: { type: manual }
actions: []
max_runtime_seconds: 60
graph:
  nodes:
    - id: seed
      kind: action
      config:
        action:
          kind: transform
          mode: json
          path: "0"
    - id: fork
      kind: parallel
      config:
        maxBranches: 2
    - id: fetch
      kind: action
      config:
        action:
          kind: http_request
          url: "http://ADDR/api/data"
    - id: remember
      kind: action
      config:
        action:
          kind: memory_remember
          content: "flow-note"
          scope: project
          scope_id: p-flow
    - id: join
      kind: join
      config:
        mode: all
        nOf: 2
    - id: after
      kind: action
      config:
        action:
          kind: write_file
          path: joined.txt
          content: "joined\n"
    - id: reset
      kind: action
      config:
        action:
          kind: transform
          mode: json
          path: "0"
    - id: loop
      kind: while
      config:
        when: "$json < 2"
        maxIterations: 5
        body:
          nodes:
            - id: inc
              kind: action
              config:
                action:
                  kind: transform
                  mode: json
                  path: "$json + 1"
          edges: []
    - id: gate
      kind: approval
      config:
        message: "approve loop={{ $json }}"
        risk: medium
    - id: final
      kind: action
      config:
        action:
          kind: write_file
          path: final-flow.txt
          content: "final={{ $json }}\n"
    - id: child
      kind: sub_workflow
      config:
        workflowId: CHILD_ID
  edges:
    - { from: seed, to: fork }
    - { from: fork, to: fetch }
    - { from: fork, to: remember }
    - { from: fetch, to: join }
    - { from: remember, to: join }
    - { from: join, to: after }
    - { from: after, to: reset }
    - { from: reset, to: loop }
    - { from: loop, to: gate }
    - { from: gate, to: final }
    - { from: final, to: child }
"#
    .replace("ADDR", &addr.to_string())
    .replace("CHILD_ID", &child_id);
    let id = api.create_approved(&spec).await;
    let (status, body) = api.run(&id).await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["data"]["status"], "waiting_approval", "{body}");
    let approval_id = body["data"]["approval"]["id"]
        .as_str()
        .expect("approval id")
        .to_string();
    assert_eq!(body["data"]["approval"]["message"], "approve loop=2");
    assert!(api.cwd.join("joined.txt").exists());
    assert!(!api.cwd.join("final-flow.txt").exists());
    assert_eq!(hits.load(std::sync::atomic::Ordering::SeqCst), 1);

    let (status, decided) = api
        .req(
            "POST",
            &format!("/api/approval/{approval_id}/approve"),
            Some(json!({ "reason": "ok" })),
        )
        .await;
    assert_eq!(status, 200, "{decided}");
    assert_eq!(
        std::fs::read_to_string(api.cwd.join("final-flow.txt")).unwrap(),
        "final=2\n"
    );
    assert_eq!(
        std::fs::read_to_string(api.cwd.join("child-flow.txt")).unwrap(),
        "child\n"
    );

    let (status, memories) = api
        .req("GET", "/api/memory?scope=project&scope_id=p-flow", None)
        .await;
    assert_eq!(status, 200, "{memories}");
    assert!(
        memories["data"]
            .as_array()
            .unwrap()
            .iter()
            .any(|m| m["content"] == "flow-note"),
        "{memories}"
    );
}
