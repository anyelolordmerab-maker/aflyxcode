//! Pruebas funcionales de la CLI de orquestación contra un servidor real activado por `service start`.

mod common;

use serde_json::{Value, json};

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
            }}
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
    serde_json::from_str(&common::text(&out.stdout))
        .unwrap_or_else(|e| panic!("stdout no es JSON ({e}): {:?}", common::text(&out.stdout)))
}

#[test]
fn orchestration_cli_commands_roundtrip_through_real_service() {
    let env = common::Env::new();
    write_config(&env);
    let port = free_port();
    let set_port = env.run(&["service", "set", "port", &port.to_string()]);
    assert_eq!(
        set_port.status.code(),
        Some(0),
        "stderr: {}",
        common::text(&set_port.stderr)
    );
    let start = env.run(&["service", "start"]);
    assert_eq!(
        start.status.code(),
        Some(0),
        "{}",
        common::text(&start.stderr)
    );

    // Render de ayuda propio: los comandos del dominio son visibles y se parsean.
    let help = env.run(&["workflow", "--help"]);
    assert_eq!(help.status.code(), Some(0));
    let help_text = common::text(&help.stdout);
    assert!(help_text.contains("workflow"));
    assert!(help_text.contains("validate"));
    let run_help = env.run(&["workflow", "run", "--help"]);
    assert_eq!(run_help.status.code(), Some(0));
    assert!(common::text(&run_help.stdout).contains("--directory"));

    let spec_path = env.path("work/cli-workflow.yaml");
    std::fs::write(
        &spec_path,
        "name: cli-e2e\ntrigger: { type: manual }\nmax_runtime_seconds: 30\nactions:\n  - kind: write_file\n    path: cli-out.txt\n    content: \"hecho por cli\"\n  - kind: delay\n    milliseconds: 1\n",
    )
    .unwrap();
    let spec_arg = spec_path.display().to_string();

    let validated = json_stdout(&env.run(&["workflow", "validate", &spec_arg]));
    assert_eq!(validated["valid"], true);
    assert_eq!(validated["actions"], 2);

    let created = json_stdout(&env.run(&["workflow", "create", &spec_arg, "--enabled"]));
    let id = created["id"].as_str().unwrap().to_string();
    assert_eq!(created["approved"], false);

    // Sin aprobar, el conflicto se comunica como error de dominio y no crea run.
    let denied = env.run(&["workflow", "run", &id]);
    assert_eq!(denied.status.code(), Some(1));
    assert!(
        !common::text(&denied.stderr).trim().is_empty(),
        "el error de dominio debe explicarse por stderr"
    );

    let approved = json_stdout(&env.run(&["workflow", "approve", &id]));
    assert_eq!(approved["approved"], true);

    let work = env.path("work").display().to_string();
    let run = json_stdout(&env.run(&["workflow", "run", &id, "--directory", &work]));
    assert_eq!(run["success"], true, "{run}");
    assert_eq!(run["actions"][0]["kind"], "write_file");
    assert_eq!(run["actions"][1]["kind"], "delay");
    assert_eq!(
        std::fs::read_to_string(env.path("work/cli-out.txt")).unwrap(),
        "hecho por cli"
    );

    let listed = json_stdout(&env.run(&["workflow", "list"]));
    assert_eq!(listed.as_array().unwrap().len(), 1);
    let runs = json_stdout(&env.run(&["workflow", "runs", &id, "--limit", "5"]));
    assert_eq!(runs[0]["success"], true);
    let exported = json_stdout(&env.run(&["workflow", "export"]));
    assert_eq!(exported["workflows"].as_array().unwrap().len(), 1);

    // Tareas: crear, listar, reclamar y completar.
    let task = json_stdout(&env.run(&[
        "task",
        "create",
        "--project",
        "p1",
        "--title",
        "tarea cli",
        "--priority",
        "3",
    ]));
    let task_id = task["id"].as_str().unwrap().to_string();
    let tasks = json_stdout(&env.run(&["task", "list", "--project", "p1"]));
    assert_eq!(tasks[0]["id"], task_id.as_str());
    let claimed = json_stdout(&env.run(&[
        "task",
        "claim",
        "--worker",
        "cli-worker",
        "--lease-ms",
        "5000",
    ]));
    assert_eq!(claimed["id"], task_id.as_str());
    let done = json_stdout(&env.run(&[
        "task",
        "complete",
        &task_id,
        "--worker",
        "cli-worker",
        "--output",
        "ok",
    ]));
    assert_eq!(done["updated"], true);
    let done_task = json_stdout(&env.run(&["task", "get", &task_id]));
    assert_eq!(done_task["state"], "done");
    assert_eq!(done_task["output"], "ok");

    // Memoria FTS5 y cron.
    let memory = json_stdout(&env.run(&[
        "memory",
        "add",
        "--scope",
        "project",
        "--scope-id",
        "p1",
        "--content",
        "AflyxCode usa Rust en el motor",
    ]));
    let memory_id = memory["id"].as_str().unwrap();
    let found = json_stdout(&env.run(&[
        "memory",
        "search",
        "Rust",
        "--scope",
        "project",
        "--scope-id",
        "p1",
    ]));
    assert_eq!(found[0]["id"], memory_id);
    let cron = json_stdout(&env.run(&["cron", "next", "*/5 * * * *", "--timezone", "UTC"]));
    assert!(cron["next_ms"].as_i64().unwrap() > 0);

    let stop = env.run(&["service", "stop"]);
    assert_eq!(stop.status.code(), Some(0));
}
