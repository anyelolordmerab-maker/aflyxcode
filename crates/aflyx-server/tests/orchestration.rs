//! Operaciones propias montadas en el router vendor: workflows, tareas y memoria.

mod common;

use axum::http::StatusCode;
use common::*;
use serde_json::json;

#[tokio::test]
async fn workflow_approval_and_runs_http() {
    let h = harness(Some(PASSWORD));
    let r = h
        .req(
            "POST",
            "/api/workflow",
            Some(json!({"spec": "name: demo\non: manual\n", "enabled": true})),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK);
    let id = r.json()["data"]["id"].as_str().unwrap().to_string();
    assert_eq!(r.json()["data"]["approved"], false);

    let r = h
        .req("POST", &format!("/api/workflow/{id}/run"), None)
        .await;
    assert_eq!(r.status, StatusCode::CONFLICT);

    let r = h
        .req(
            "PATCH",
            &format!("/api/workflow/{id}"),
            Some(json!({"approved": true})),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.json()["data"]["approved"], true);

    let r = h
        .req("POST", &format!("/api/workflow/{id}/run"), None)
        .await;
    assert_eq!(r.status, StatusCode::OK);
    let run = r.json()["data"]["id"].as_str().unwrap().to_string();

    let r = h
        .req(
            "PATCH",
            &format!("/api/workflow-runs/{run}"),
            Some(json!({"success": true, "result": {"steps": 1}})),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK);
    let r = h.get(&format!("/api/workflow/{id}/runs")).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.json()["data"][0]["success"], true);

    let r = h.req("DELETE", &format!("/api/workflow/{id}"), None).await;
    assert_eq!(r.status, StatusCode::OK);
    let r = h.get(&format!("/api/workflow/{id}")).await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn tasks_and_memory_http_roundtrip() {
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
        .req("POST", "/api/task/claim", Some(json!({"worker_id": "w1"})))
        .await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.json()["data"]["id"], task_id.as_str());
    let r = h
        .req(
            "POST",
            &format!("/api/task/{task_id}/complete"),
            Some(json!({"output": "ok"})),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK);

    let r = h
        .req(
            "POST",
            "/api/memory",
            Some(json!({
                "scope": "project", "scope_id": "p1", "content": "El backend usa Rust", "source": "user"
            })),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK);
    let mem_id = r.json()["data"]["id"].as_str().unwrap().to_string();
    let r = h
        .get("/api/memory?search=Rust&scope=project&scope_id=p1")
        .await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.json()["data"][0]["id"], mem_id.as_str());
    let r = h
        .req("DELETE", &format!("/api/memory/{mem_id}"), None)
        .await;
    assert_eq!(r.status, StatusCode::OK);
    let r = h
        .get("/api/memory?search=Rust&scope=project&scope_id=p1")
        .await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.json()["data"].as_array().unwrap().len(), 0);
}
