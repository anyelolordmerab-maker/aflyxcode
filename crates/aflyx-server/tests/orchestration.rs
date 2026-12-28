//! Operaciones propias montadas en el router vendor: workflows, tareas, memoria y cron.

mod common;

use aflyx_orchestration::spec::{ActionResult, WorkflowResult};
use axum::http::StatusCode;
use common::*;
use serde_json::{Value, json};

fn workflow_spec(name: &str) -> String {
    format!(
        "name: {name}\ntrigger: {{ type: interval, every_seconds: 60 }}\nactions:\n  - kind: delay\n    milliseconds: 1\n"
    )
}

fn success_result(run_id: &str) -> WorkflowResult {
    WorkflowResult {
        run_id: run_id.to_string(),
        success: true,
        actions: vec![ActionResult {
            index: 0,
            kind: "delay".into(),
            tool: None,
            success: true,
            exit_code: None,
            stdout: String::new(),
            stderr: String::new(),
            output: None,
            error: None,
            elapsed_ms: 0,
        }],
        error: None,
        session_id: Some("ses_test".into()),
    }
}

#[tokio::test]
async fn workflow_validation_crud_approval_execution_and_runs_http() {
    let h = harness(Some(PASSWORD));

    // Especificación inválida: sin acciones.
    let r = h
        .req(
            "POST",
            "/api/workflow",
            Some(json!({"spec": "name: bad\ntrigger: {type: manual}\nactions: []"})),
        )
        .await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST);
    assert!(
        r.json()["error"]["message"]
            .as_str()
            .unwrap()
            .contains("action")
    );

    // Validación explícita no persiste nada.
    let r = h
        .req(
            "POST",
            "/api/workflow/validate",
            Some(json!({"spec": workflow_spec("validate")})),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.json()["data"]["valid"], true);
    assert_eq!(r.json()["data"]["actions"], 1);

    let r = h
        .req(
            "POST",
            "/api/workflow",
            Some(json!({"spec": workflow_spec("demo"), "enabled": true})),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK);
    let id = r.json()["data"]["id"].as_str().unwrap().to_string();
    assert_eq!(r.json()["data"]["approved"], false);
    assert_eq!(r.json()["data"]["next_run_at"], 0);

    // No aprobado => 409 y sin run persistido.
    let r = h
        .req(
            "POST",
            &format!("/api/workflow/{id}/run"),
            Some(json!({"directory": h.dir()})),
        )
        .await;
    assert_eq!(r.status, StatusCode::CONFLICT);
    let r = h.get(&format!("/api/workflow/{id}/runs")).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.json()["data"].as_array().unwrap().len(), 0);

    // Aprobar programa el trigger y no ejecuta por sí solo.
    let r = h
        .req(
            "PATCH",
            &format!("/api/workflow/{id}"),
            Some(json!({"approved": true})),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.json()["data"]["approved"], true);
    assert!(r.json()["data"]["next_run_at"].as_i64().unwrap() > 0);

    h.mock.set_workflow_execution(Ok(success_result("ignored")));
    let r = h
        .req(
            "POST",
            &format!("/api/workflow/{id}/run"),
            Some(json!({"directory": h.dir()})),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK);
    let body = r.json();
    let run_id = body["data"]["id"].as_str().unwrap().to_string();
    assert_eq!(body["data"]["run_id"], run_id);
    assert_eq!(body["data"]["success"], true);
    assert_eq!(
        h.mock.calls.lock().last().cloned().unwrap(),
        (
            "workflow.execute".to_string(),
            h.dir(),
            format!("{id}:{run_id}")
        )
    );

    let r = h.get(&format!("/api/workflow/{id}/runs")).await;
    assert_eq!(r.status, StatusCode::OK);
    let runs = r.json();
    assert_eq!(runs["data"][0]["id"], run_id);
    assert_eq!(runs["data"][0]["success"], true);
    assert!(runs["data"][0]["finished_at"].as_i64().is_some());
    assert!(
        runs["data"][0]["result_json"]
            .as_str()
            .unwrap()
            .contains("success")
    );

    // Un run terminado no puede reescribirse.
    let r = h
        .req(
            "PATCH",
            &format!("/api/workflow-runs/{run_id}"),
            Some(json!({"success": false, "error": "tamper"})),
        )
        .await;
    assert_eq!(r.status, StatusCode::CONFLICT);
    let r = h
        .req(
            "PATCH",
            "/api/workflow-runs/missing",
            Some(json!({"success": true})),
        )
        .await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);

    // Cambiar la spec revoca la aprobación y clean next_run_at.
    let r = h
        .req(
            "PATCH",
            &format!("/api/workflow/{id}"),
            Some(json!({"spec": workflow_spec("demo2")})),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.json()["data"]["approved"], false);
    assert_eq!(r.json()["data"]["next_run_at"], 0);

    // Aprobar y deshabilitar => 409; rehabilitar y aprobar de nuevo.
    let r = h
        .req(
            "PATCH",
            &format!("/api/workflow/{id}"),
            Some(json!({"enabled": false, "approved": true})),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.json()["data"]["next_run_at"], 0);
    let r = h
        .req(
            "POST",
            &format!("/api/workflow/{id}/run"),
            Some(json!({"directory": h.dir()})),
        )
        .await;
    assert_eq!(r.status, StatusCode::CONFLICT);
    let r = h
        .req(
            "PATCH",
            &format!("/api/workflow/{id}"),
            Some(json!({"enabled": true})),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK);
    assert!(r.json()["data"]["next_run_at"].as_i64().unwrap() > 0);

    // Error del Engine: se persiste el run fallido y se responde 500.
    h.mock.set_workflow_execution(Err("engine down".into()));
    let r = h
        .req(
            "POST",
            &format!("/api/workflow/{id}/run"),
            Some(json!({"directory": h.dir()})),
        )
        .await;
    assert_eq!(r.status, StatusCode::INTERNAL_SERVER_ERROR);
    let r = h.get(&format!("/api/workflow/{id}/runs")).await;
    assert_eq!(r.json()["data"][0]["success"], false);
    assert!(
        r.json()["data"][0]["error"]
            .as_str()
            .unwrap()
            .contains("engine down")
    );

    // Body inválido y directorio inexistente.
    let r = h
        .req(
            "POST",
            &format!("/api/workflow/{id}/run"),
            Some(json!({"directory": "/definitely/missing/aflyx-dir"})),
        )
        .await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST);
    let r = h
        .req(
            "POST",
            &format!("/api/workflow/{id}/run"),
            Some(json!([1, 2])),
        )
        .await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST);

    // Export / import / list / delete.
    let r = h.get("/api/workflow/export").await;
    assert_eq!(r.status, StatusCode::OK);
    let exported = r.json();
    assert_eq!(exported["data"]["workflows"].as_array().unwrap().len(), 1);
    let r = h
        .req(
            "POST",
            "/api/workflow/import",
            Some(json!({"workflows": [{"spec": workflow_spec("imported"), "enabled": false}]})),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.json()["data"]["workflows"].as_array().unwrap().len(), 1);
    let r = h
        .req(
            "POST",
            "/api/workflow/import",
            Some(json!({"workflows": [{"spec": "name: x\ntrigger: {type: manual}\nactions: []"}]})),
        )
        .await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST);
    let r = h.get("/api/workflow").await;
    assert_eq!(r.json()["data"].as_array().unwrap().len(), 2);
    let r = h.get(&format!("/api/workflow/{id}")).await;
    assert_eq!(r.status, StatusCode::OK);
    let r = h.req("DELETE", &format!("/api/workflow/{id}"), None).await;
    assert_eq!(r.status, StatusCode::OK);
    let r = h.get(&format!("/api/workflow/{id}")).await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
    let r = h.get(&format!("/api/workflow/{id}/runs")).await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
    let r = h.get("/api/workflow").await;
    assert_eq!(r.json()["data"].as_array().unwrap().len(), 1);
}

#[tokio::test]
async fn tasks_dependencies_lease_and_validation_http() {
    let h = harness(Some(PASSWORD));
    let r = h
        .req(
            "POST",
            "/api/task",
            Some(json!({"project_id": "p1", "title": "portar vendor", "priority": 2})),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK);
    let task_id = r.json()["data"]["id"].as_str().unwrap().to_string();
    let r = h
        .req(
            "POST",
            "/api/task",
            Some(json!({"project_id": "p1", "title": "segunda", "priority": 1, "max_attempts": 2})),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK);
    let second_id = r.json()["data"]["id"].as_str().unwrap().to_string();

    // Validaciones 400 / 404.
    let r = h
        .req(
            "POST",
            "/api/task",
            Some(json!({"project_id": "p", "title": "x", "max_attempts": 0})),
        )
        .await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST);
    let r = h
        .req(
            "POST",
            "/api/task",
            Some(json!({"project_id": "p", "title": "x", "priority": "high"})),
        )
        .await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST);
    let r = h.get("/api/task?project_id=p").await;
    assert_eq!(r.status, StatusCode::OK);
    let r = h.get("/api/task").await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST);
    let r = h.get("/api/task?project_id=p&state=bogus").await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST);
    let r = h.get("/api/task/missing").await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);

    // Dependencias: alta, duplicado, self, missing y ciclo.
    let r = h
        .req(
            "POST",
            &format!("/api/task/{second_id}/dependencies"),
            Some(json!({"depends_on": task_id})),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.json()["data"]["changed"], true);
    let r = h
        .req(
            "POST",
            &format!("/api/task/{second_id}/dependencies"),
            Some(json!({"depends_on": task_id})),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.json()["data"]["changed"], false);
    let r = h
        .req(
            "POST",
            &format!("/api/task/{second_id}/dependencies"),
            Some(json!({"depends_on": second_id})),
        )
        .await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST);
    let r = h
        .req(
            "POST",
            &format!("/api/task/{second_id}/dependencies"),
            Some(json!({"depends_on": "missing"})),
        )
        .await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
    let r = h
        .req(
            "POST",
            &format!("/api/task/{task_id}/dependencies"),
            Some(json!({"depends_on": second_id})),
        )
        .await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST);
    assert!(
        r.json()["error"]["message"]
            .as_str()
            .unwrap()
            .contains("cycle")
    );
    let r = h.get(&format!("/api/task/{second_id}/dependencies")).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.json()["data"], json!([task_id]));
    let r = h.get("/api/task/missing/dependencies").await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);

    // Claim: solo la primera está lista; el segundo claim devuelve null.
    let r = h
        .req(
            "POST",
            "/api/task/claim",
            Some(json!({"worker_id": "w1", "lease_ms": 5000})),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.json()["data"]["id"], task_id.as_str());
    let r = h
        .req(
            "POST",
            "/api/task/claim",
            Some(json!({"worker_id": "w2", "lease_ms": 5000})),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK);
    assert!(r.json()["data"].is_null());
    let r = h
        .req(
            "POST",
            "/api/task/claim",
            Some(json!({"worker_id": "w1", "lease_ms": 10})),
        )
        .await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST);

    // Completar/fail: dueño correcto y estados válidos.
    let r = h
        .req(
            "POST",
            &format!("/api/task/{task_id}/complete"),
            Some(json!({"worker_id": "w2", "output": "wrong"})),
        )
        .await;
    assert_eq!(r.status, StatusCode::CONFLICT);
    let r = h
        .req(
            "POST",
            &format!("/api/task/{task_id}/complete"),
            Some(json!({"worker_id": "w1", "output": "ok"})),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK);
    let r = h
        .req(
            "POST",
            &format!("/api/task/{task_id}/complete"),
            Some(json!({})),
        )
        .await;
    assert_eq!(r.status, StatusCode::CONFLICT);
    let r = h
        .req(
            "POST",
            &format!("/api/task/{task_id}/fail"),
            Some(json!({"error": "late"})),
        )
        .await;
    assert_eq!(r.status, StatusCode::CONFLICT);
    let r = h
        .req(
            "POST",
            "/api/task/missing/fail",
            Some(json!({"error": "x"})),
        )
        .await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);

    // Al completar la primera, la segunda ya se puede reclamar.
    let r = h
        .req("POST", "/api/task/claim", Some(json!({"worker_id": "w2"})))
        .await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.json()["data"]["id"], second_id.as_str());
    let r = h
        .req(
            "POST",
            &format!("/api/task/{second_id}/fail"),
            Some(json!({"worker_id": "w2", "error": "boom", "retry_at": 0})),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK);
    let r = h.get(&format!("/api/task/{second_id}")).await;
    assert_eq!(r.json()["data"]["state"], "pending");
    let r = h
        .req(
            "DELETE",
            &format!("/api/task/{second_id}/dependencies?depends_on={task_id}"),
            None,
        )
        .await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.json()["data"]["changed"], true);
    let r = h.get("/api/task?project_id=p1&state=done").await;
    assert_eq!(r.json()["data"].as_array().unwrap().len(), 1);
}

#[tokio::test]
async fn memory_http_validation_fts_scope_expiry_and_supersede() {
    let h = harness(Some(PASSWORD));
    let add = |body: Value| {
        let h = &h;
        async move { h.req("POST", "/api/memory", Some(body)).await }
    };
    let r = add(json!({
        "scope": "project", "scope_id": "p1", "content": "El backend usa Rust", "source": "user"
    }))
    .await;
    assert_eq!(r.status, StatusCode::OK);
    let mem_id = r.json()["data"]["id"].as_str().unwrap().to_string();
    assert_eq!(r.json()["data"]["kind"], "fact");

    let r = add(json!({
        "scope": "project", "scope_id": "p1", "content": "otra", "confidence": "high"
    }))
    .await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST);
    let r =
        add(json!({"scope": "project", "scope_id": "p1", "content": "", "confidence": 1.0})).await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST);
    let r = add(json!({"scope": "", "scope_id": "p1", "content": "x"})).await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST);

    let r = add(json!({
        "scope": "project", "scope_id": "p1", "content": "La base es SQLite compartida"
    }))
    .await;
    assert_eq!(r.status, StatusCode::OK);
    let replacement_id = r.json()["data"]["id"].as_str().unwrap().to_string();

    let r = h
        .get("/api/memory?search=Rust&scope=project&scope_id=p1")
        .await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.json()["data"][0]["id"], mem_id.as_str());
    let r = h.get("/api/memory?search=%22%20OR%201%3D1%20--").await;
    assert_eq!(r.status, StatusCode::OK);
    assert!(r.json()["data"].as_array().unwrap().is_empty());
    let r = h.get("/api/memory?search=NEAR(foo%20bar)").await;
    assert_eq!(r.status, StatusCode::OK);
    let r = h.get("/api/memory?scope=project").await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST);
    let r = h.get("/api/memory?scope=project&scope_id=p1&limit=0").await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST);
    let r = h.get("/api/memory?scope=project&scope_id=p2").await;
    assert_eq!(r.status, StatusCode::OK);
    assert!(r.json()["data"].as_array().unwrap().is_empty());

    // Supersede y forget.
    let r = h
        .req(
            "PATCH",
            &format!("/api/memory/{mem_id}/supersede"),
            Some(json!({"new_id": replacement_id})),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK);
    let r = h
        .req(
            "PATCH",
            &format!("/api/memory/{mem_id}/supersede"),
            Some(json!({"new_id": replacement_id})),
        )
        .await;
    assert_eq!(r.status, StatusCode::CONFLICT);
    let r = h
        .req(
            "PATCH",
            &format!("/api/memory/{mem_id}/supersede"),
            Some(json!({"new_id": mem_id})),
        )
        .await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST);
    let r = h
        .req(
            "PATCH",
            "/api/memory/missing/supersede",
            Some(json!({"new_id": replacement_id})),
        )
        .await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
    let r = h
        .get("/api/memory?search=Rust&scope=project&scope_id=p1")
        .await;
    assert!(r.json()["data"].as_array().unwrap().is_empty());

    let r = h
        .req("DELETE", &format!("/api/memory/{replacement_id}"), None)
        .await;
    assert_eq!(r.status, StatusCode::OK);
    // Idempotente mientras la memoria exista.
    let r = h
        .req("DELETE", &format!("/api/memory/{replacement_id}"), None)
        .await;
    assert_eq!(r.status, StatusCode::OK);
    let r = h.req("DELETE", "/api/memory/missing", None).await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
    let r = h.get(&format!("/api/memory/{replacement_id}")).await;
    assert_eq!(r.status, StatusCode::OK);
    assert!(r.json()["data"]["forgotten_at"].as_i64().is_some());
    let r = h
        .get("/api/memory?scope=project&scope_id=p1&include_forgotten=true")
        .await;
    let listed = r.json();
    assert!(
        listed["data"]
            .as_array()
            .unwrap()
            .iter()
            .any(|m| m["id"] == replacement_id.as_str())
    );
}

#[tokio::test]
async fn legacy_memory_routes_delegate_to_vendor_memory_domain() {
    let h = harness(Some(PASSWORD));
    let created = h
        .req(
            "POST",
            "/v1/memory",
            Some(json!({
                "scope": "project",
                "scope_id": "legacy-project",
                "content": "legacy memory is stored by the vendor domain",
                "kind": "fact",
                "source": "user",
                "confidence": 0.9
            })),
        )
        .await;
    assert_eq!(created.status, StatusCode::OK);
    let id = created.json()["data"]["id"].as_str().unwrap().to_string();
    assert_eq!(created.json()["data"]["stored"], true);
    assert_eq!(created.json()["data"]["consent_required"], true);

    let searched = h
        .req(
            "POST",
            "/v1/memory/search",
            Some(json!({
                "scope": "project",
                "scope_id": "legacy-project",
                "query": "vendor domain",
                "limit": 10
            })),
        )
        .await;
    assert_eq!(searched.status, StatusCode::OK);
    assert_eq!(searched.json()["data"]["memories"][0]["id"], id);

    let invalid = h
        .req(
            "POST",
            "/v1/memory/search",
            Some(json!({"scope": "project", "scope_id": "legacy-project", "limit": 0})),
        )
        .await;
    assert_eq!(invalid.status, StatusCode::BAD_REQUEST);

    let forgotten = h
        .req("POST", &format!("/v1/memory/{id}/forget"), None)
        .await;
    assert_eq!(forgotten.status, StatusCode::OK);
    assert_eq!(forgotten.json()["data"]["forgotten"], true);
    assert_eq!(forgotten.json()["data"]["id"], id);
}

#[tokio::test]
async fn cron_auth_and_legacy_experimental_routes_http() {
    let h = harness(Some(PASSWORD));
    let r = h.get("/api/cron/next?expression=*%20*%20*%20*%20*").await;
    assert_eq!(r.status, StatusCode::OK);
    let next_ms = r.json()["data"]["next_ms"].as_i64().unwrap();
    assert!(next_ms > chrono::Utc::now().timestamp_millis());
    assert!(r.json()["data"]["next"].as_str().unwrap().contains('T'));
    let r = h.get("/api/cron/next?expression=bad").await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST);
    let r = h.get("/api/cron/next").await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST);
    let r = h
        .get("/api/cron/next?expression=*%20*%20*%20*%20*&timezone=UTC%2B05%3A30")
        .await;
    assert_eq!(r.status, StatusCode::OK);

    // Sin autenticación no se exponen rutas propias.
    let unauth = harness(Some(PASSWORD));
    let res = unauth
        .send(
            axum::http::Request::builder()
                .method("GET")
                .uri("/api/workflow")
                .body(axum::body::Body::empty())
                .unwrap(),
        )
        .await;
    assert!(res.status == StatusCode::UNAUTHORIZED || res.status == StatusCode::FORBIDDEN);

    // Las rutas legacy experimentales no existen.
    for uri in [
        "/api/experimental/aflyx/workflow",
        "/api/ext/workflow",
        "/api/ext",
        "/v1/session",
        "/v1/workflow",
    ] {
        let r = h.get(uri).await;
        assert_eq!(r.status, StatusCode::NOT_FOUND, "{uri}");
    }
}

#[tokio::test]
async fn security_policy_and_context_plan_routes() {
    let h = harness(Some(PASSWORD));
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("README.md"), "# Demo\nhello context\n").unwrap();
    let encoded = enc(dir.path().to_str().unwrap());

    let r = h
        .get(&format!("/api/security/policy?directory={encoded}"))
        .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    let body = r.json();
    let data = &body["data"];
    assert_eq!(data["directory"], dir.path().to_string_lossy().as_ref());
    assert!(data["policyFile"].is_null(), "{data}");
    assert_eq!(data["sandbox"]["profile"], "workspace");
    assert_eq!(data["sandbox"]["maxRuntimeSeconds"], 300);
    assert_eq!(data["sandbox"]["protectPolicyFiles"], true);
    assert_eq!(data["sandbox"]["allowNetwork"], false);
    assert_eq!(data["sandbox"]["allowCommands"], json!(["*"]));
    let effective = data["capabilities"]["effective"].as_str().unwrap();
    assert!(
        matches!(effective, "bwrap" | "landlock" | "workspace-confined"),
        "{data}"
    );
    assert_eq!(
        data["capabilities"]["degraded"],
        effective == "workspace-confined"
    );
    assert!(data["capabilities"]["platform"].is_string());
    assert!(data["capabilities"]["notes"].is_array());
    assert!(data["vendorPolicy"]["statements"].is_array());

    let r = h
        .get(&format!(
            "/api/security/policy?directory={}",
            enc("/definitely/missing/dir")
        ))
        .await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST);

    // A real .aflyx/policy.json overrides defaults and is reported back.
    std::fs::create_dir_all(dir.path().join(".aflyx")).unwrap();
    std::fs::write(
        dir.path().join(".aflyx/policy.json"),
        json!({
            "profile": "strict",
            "maxRuntimeSeconds": 45,
            "allowCommands": ["git"],
            "minimalEnvironment": true
        })
        .to_string(),
    )
    .unwrap();
    let r = h
        .get(&format!("/api/security/policy?directory={encoded}"))
        .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    let body = r.json();
    let data = &body["data"];
    assert_eq!(data["sandbox"]["profile"], "strict");
    assert_eq!(data["sandbox"]["maxRuntimeSeconds"], 45);
    assert_eq!(data["sandbox"]["allowCommands"], json!(["git"]));
    assert_eq!(data["sandbox"]["minimalEnvironment"], true);
    assert!(
        data["policyFile"]
            .as_str()
            .unwrap()
            .ends_with(".aflyx/policy.json"),
        "{data}"
    );

    // Malformed policy fails closed.
    std::fs::write(dir.path().join(".aflyx/policy.json"), "not-json").unwrap();
    let r = h
        .get(&format!("/api/security/policy?directory={encoded}"))
        .await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST, "{:?}", r.body);
    std::fs::remove_file(dir.path().join(".aflyx/policy.json")).unwrap();

    // Context plan creation and inspection.
    let r = h
        .req(
            "POST",
            "/api/context/plan",
            Some(json!({
                "directory": dir.path().to_string_lossy(),
                "files": ["README.md"],
                "budgetBytes": 4096,
                "create": true
            })),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    let body = r.json();
    let data = &body["data"];
    assert_eq!(data["created"], true, "{data}");
    assert_eq!(data["contextMdExists"], true, "{data}");
    assert_eq!(data["budgetBytes"], 4096);
    assert!(data["usedBytes"].as_u64().unwrap() > 0);
    assert!(data["context"].as_str().unwrap().contains("hello context"));
    let context_path = dir.path().join(".aflyx/context.md");
    assert!(context_path.is_file());
    let template = std::fs::read_to_string(&context_path).unwrap();
    assert!(template.contains("# AflyxCode context"), "{template}");
    assert!(template.contains("README.md"), "{template}");

    let r = h
        .get(&format!(
            "/api/context/plan?directory={encoded}&budgetBytes=2048"
        ))
        .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    let body = r.json();
    let data = &body["data"];
    assert_eq!(data["created"], false);
    assert_eq!(data["budgetBytes"], 2048);
    assert!(data["usedBytes"].as_u64().unwrap() > 0);

    // Creating again without overwrite warns instead of clobbering.
    let r = h
        .req(
            "POST",
            "/api/context/plan",
            Some(json!({
                "directory": dir.path().to_string_lossy(),
                "create": true
            })),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    let body = r.json();
    assert_eq!(body["data"]["created"], false, "{body}");
    assert!(
        body["data"]["warnings"]
            .as_array()
            .unwrap()
            .iter()
            .any(|warning| warning.as_str().unwrap().contains("already exists"))
    );

    // Requested context sources cannot escape the workspace.
    let r = h
        .req(
            "POST",
            "/api/context/plan",
            Some(json!({
                "directory": dir.path().to_string_lossy(),
                "files": ["../outside.txt"]
            })),
        )
        .await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST, "{:?}", r.body);
    assert!(
        r.json()["error"]["message"]
            .as_str()
            .unwrap()
            .contains("invalid context source")
    );

    // Malformed payloads.
    let r = h
        .req(
            "POST",
            "/api/context/plan",
            Some(json!({"directory": dir.path().to_string_lossy(), "budgetBytes": "x"})),
        )
        .await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST);
    let r = h
        .req(
            "POST",
            "/api/context/plan",
            Some(json!({"directory": dir.path().to_string_lossy(), "create": "yes"})),
        )
        .await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn workflow_directory_binding_is_validated_and_exported() {
    let h = harness(Some(PASSWORD));
    let dir = tempfile::tempdir().unwrap();
    let dir_text = dir.path().to_string_lossy().into_owned();
    let canonical = std::fs::canonicalize(dir.path()).unwrap();

    let r = h
        .req(
            "POST",
            "/api/workflow",
            Some(json!({
                "spec": workflow_spec("bound"),
                "enabled": true,
                "directory": dir_text
            })),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    let body = r.json();
    let id = body["data"]["id"].as_str().unwrap().to_string();
    assert_eq!(
        body["data"]["directory"],
        canonical.to_string_lossy().as_ref()
    );

    let r = h
        .req(
            "POST",
            "/api/workflow",
            Some(json!({
                "spec": workflow_spec("missing-dir"),
                "directory": "/definitely/missing/workspace"
            })),
        )
        .await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST, "{:?}", r.body);

    let r = h
        .req(
            "POST",
            "/api/workflow",
            Some(json!({
                "spec": workflow_spec("bad-type"),
                "directory": 42
            })),
        )
        .await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST, "{:?}", r.body);

    let r = h.get("/api/workflow/export").await;
    assert_eq!(r.status, StatusCode::OK);
    let exported = r.json();
    let exported_workflows = exported["data"]["workflows"].as_array().unwrap();
    assert_eq!(exported_workflows.len(), 1);
    assert_eq!(
        exported_workflows[0]["directory"],
        canonical.to_string_lossy().as_ref()
    );

    let dir2 = tempfile::tempdir().unwrap();
    let canonical2 = std::fs::canonicalize(dir2.path()).unwrap();
    let r = h
        .req(
            "POST",
            "/api/workflow/import",
            Some(json!({
                "workflows": [{
                    "spec": workflow_spec("imported-bound"),
                    "enabled": false,
                    "directory": dir2.path().to_string_lossy()
                }]
            })),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    let body = r.json();
    let imported = &body["data"]["workflows"][0];
    assert_eq!(imported["directory"], canonical2.to_string_lossy().as_ref());

    // Invalid import item rejects the whole batch before creating anything.
    let r = h
        .req(
            "POST",
            "/api/workflow/import",
            Some(json!({
                "workflows": [
                    {"spec": workflow_spec("would-be-created")},
                    {"spec": workflow_spec("bad-dir"), "directory": "/definitely/missing"}
                ]
            })),
        )
        .await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST, "{:?}", r.body);
    let r = h.get("/api/workflow").await;
    assert_eq!(r.json()["data"].as_array().unwrap().len(), 2);

    let r = h.req("DELETE", &format!("/api/workflow/{id}"), None).await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
}

#[tokio::test]
async fn task_board_memory_edit_and_inject_preview_routes() {
    let h = harness(Some(PASSWORD));

    // Board: two tasks, the second depends on the first.
    let r = h
        .req(
            "POST",
            "/api/task",
            Some(json!({"project_id": "p1", "title": "primera"})),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    let first = r.json()["data"]["id"].as_str().unwrap().to_string();
    let r = h
        .req(
            "POST",
            "/api/task",
            Some(json!({"project_id": "p1", "title": "segunda"})),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    let second = r.json()["data"]["id"].as_str().unwrap().to_string();
    let r = h
        .req(
            "POST",
            &format!("/api/task/{second}/dependencies"),
            Some(json!({"depends_on": first})),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);

    let r = h.get("/api/task/board?project_id=p1").await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    let board = r.json();
    assert_eq!(board["data"]["projectId"], "p1");
    let tasks = board["data"]["tasks"].as_array().unwrap();
    assert_eq!(tasks.len(), 2);
    let row = tasks.iter().find(|t| t["id"] == second.as_str()).unwrap();
    assert_eq!(row["dependencies"], json!([first]));

    // Memory edit.
    let r = h
        .req(
            "POST",
            "/api/memory",
            Some(json!({"scope": "project", "scope_id": "p1", "content": "Rust ownership"})),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    let mem = r.json()["data"]["id"].as_str().unwrap().to_string();
    let r = h
        .req(
            "PATCH",
            &format!("/api/memory/{mem}"),
            Some(json!({"content": "Rust ownership and borrows", "confidence": 0.9})),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    assert_eq!(r.json()["data"]["content"], "Rust ownership and borrows");
    assert_eq!(r.json()["data"]["confidence"], 0.9);

    // Injection preview reads the real bounded block from the DB.
    let r = h
        .req(
            "POST",
            "/api/memory/inject-preview",
            Some(json!({"query": "Rust", "location_key": "p1", "limit": 3})),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    let preview = r.json();
    assert_eq!(preview["data"]["locationKey"], "p1");
    assert_eq!(preview["data"]["injectedIds"], json!([mem]));
    assert!(
        preview["data"]["block"]
            .as_str()
            .unwrap()
            .contains("Rust ownership and borrows")
    );

    // Reindex recomputes hashes/fallback for the active memory.
    let r = h.req("POST", "/api/memory/reindex", Some(json!({}))).await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    let body = r.json();
    assert!(body["data"]["checked"].as_u64().unwrap() >= 1, "{body}");
    assert!(body["data"]["reindexed"].as_u64().unwrap() >= 1, "{body}");
}

#[tokio::test]
async fn policy_preview_update_audit_and_export() {
    let h = harness(Some(PASSWORD));
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".aflyx")).unwrap();
    std::fs::write(
        dir.path().join(".aflyx/policy.json"),
        json!({"profile": "workspace", "maxRuntimeSeconds": 300}).to_string(),
    )
    .unwrap();
    let directory = dir.path().to_string_lossy().into_owned();
    let patch = json!({
        "profile": "strict",
        "maxRuntimeSeconds": 45,
        "limits": {"maxOpenFiles": 128}
    });

    // Preview reports the diff without writing.
    let r = h
        .req(
            "POST",
            "/api/security/policy/preview",
            Some(json!({"directory": directory, "patch": patch})),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    let preview = r.json();
    let paths: Vec<&str> = preview["data"]["diff"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|d| d["path"].as_str())
        .collect();
    assert!(paths.contains(&"profile"), "{preview}");
    assert!(paths.contains(&"limits.maxOpenFiles"), "{preview}");
    assert!(paths.contains(&"maxRuntimeSeconds"), "{preview}");
    let on_disk = std::fs::read_to_string(dir.path().join(".aflyx/policy.json")).unwrap();
    assert!(on_disk.contains("\"workspace\""), "{on_disk}");
    assert!(!on_disk.contains("integritySha256"), "{on_disk}");

    // Update requires explicit confirmation.
    let r = h
        .req(
            "POST",
            "/api/security/policy/update",
            Some(json!({"directory": directory, "patch": patch, "actor": "policy-test", "source": "test"})),
        )
        .await;
    assert_eq!(r.status, StatusCode::CONFLICT, "{:?}", r.body);

    // Confirmed update writes the policy signed and records the audit row.
    let r = h
        .req(
            "POST",
            "/api/security/policy/update",
            Some(json!({
                "directory": directory,
                "patch": patch,
                "confirm": true,
                "actor": "policy-test",
                "source": "test"
            })),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    let updated = r.json();
    assert_eq!(updated["data"]["changed"], true);
    assert_eq!(
        updated["data"]["sandbox"]["integritySha256"]
            .as_str()
            .unwrap()
            .len(),
        64
    );
    let on_disk = std::fs::read_to_string(dir.path().join(".aflyx/policy.json")).unwrap();
    assert!(on_disk.contains("\"strict\""), "{on_disk}");
    assert!(on_disk.contains("integritySha256"), "{on_disk}");

    let encoded = enc(&directory);
    let r = h
        .get(&format!("/api/security/policy?directory={encoded}"))
        .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    let body = r.json();
    assert_eq!(body["data"]["signed"], true);
    assert_eq!(body["data"]["integrityValid"], true);

    // Audit list is filterable and exportable as NDJSON.
    let r = h
        .get(&format!(
            "/api/security/policy/audit?actor=policy-test&directory={encoded}"
        ))
        .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    let body = r.json();
    assert_eq!(body["data"]["total"], 1, "{body}");
    assert_eq!(body["data"]["entries"][0]["action"], "update");
    assert!(
        body["data"]["entries"][0]["diff"]
            .as_array()
            .unwrap()
            .iter()
            .any(|d| d["path"] == "profile")
    );

    let r = h
        .get("/api/security/policy/audit/export?actor=policy-test")
        .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    let text = String::from_utf8_lossy(&r.body);
    assert!(text.contains("\"action\":\"update\""), "{text}");

    let r = h
        .req(
            "POST",
            "/api/security/policy/audit/prune",
            Some(json!({"retentionDays": 3650, "actor": "policy-test", "source": "test"})),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    assert_eq!(r.json()["data"]["deleted"], 0);
}
