//! Ejecución real de workflows a través del Engine, registro de tools y permisos vendor.

mod common;

use std::sync::Arc;

use common::*;
use serde_json::{Value, json};

struct Api {
    engine: Arc<aflyx_backend::Engine>,
    router: axum::Router,
    cwd: std::path::PathBuf,
    _tmp: tempfile::TempDir,
}

fn write_config(dir: &std::path::Path, config: Value) {
    std::fs::create_dir_all(dir).unwrap();
    std::fs::write(dir.join("aflyx.json"), config.to_string()).unwrap();
}

fn api(permission: Value) -> Api {
    unsafe { std::env::set_var("AFLYX_DISABLE_MODELS_FETCH", "1") };
    let tmp = tempfile::tempdir().unwrap();
    let root = aflyx_util::fs::canonicalize(tmp.path()).unwrap();
    let cwd = root.join("work");
    write_config(&cwd, json!({ "permission": permission }));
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
    unsafe { std::env::set_var("AFLYX_DISABLE_MODELS_FETCH", "1") };
    let tmp = tempfile::tempdir().unwrap();
    let root = aflyx_util::fs::canonicalize(tmp.path()).unwrap();
    let cwd = root.join("work");
    write_config(&cwd, json!({ "permission": permission }));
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

    let _ = api.engine;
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
