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
        "60000",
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

    // Cancelación y reintento de runs.
    let run_id = runs[0]["id"].as_str().unwrap().to_string();
    let cancelled = json_stdout(&env.run(&["workflow", "cancel", &run_id]));
    assert_eq!(cancelled["id"], run_id.as_str());
    assert_eq!(cancelled["cancelled"], false);
    let retried = json_stdout(&env.run(&["workflow", "retry", &run_id, "--directory", &work]));
    assert_eq!(retried["success"], true, "{retried}");
    assert_ne!(retried["id"].as_str().unwrap(), run_id.as_str());

    // Tareas: dependencia, fallo definitivo, tablero y reintento.
    let task2 = json_stdout(&env.run(&[
        "task",
        "create",
        "--project",
        "p1",
        "--title",
        "tarea dos",
        "--max-attempts",
        "1",
    ]));
    let task2_id = task2["id"].as_str().unwrap().to_string();
    let depended = json_stdout(&env.run(&["task", "depend", &task2_id, &task_id]));
    assert_eq!(depended["changed"], true, "{depended}");
    let claimed2 = json_stdout(&env.run(&[
        "task",
        "claim",
        "--worker",
        "cli-worker",
        "--lease-ms",
        "60000",
    ]));
    assert_eq!(claimed2["id"], task2_id.as_str());
    let failed = json_stdout(&env.run(&[
        "task",
        "fail",
        &task2_id,
        "--error",
        "fallo controlado",
        "--worker",
        "cli-worker",
    ]));
    assert_eq!(failed["updated"], true);
    let failed_task = json_stdout(&env.run(&["task", "get", &task2_id]));
    assert_eq!(failed_task["state"], "failed");
    let board = env.run(&["task", "board", "--project", "p1"]);
    assert_eq!(board.status.code(), Some(0));
    let board_text = common::text(&board.stdout);
    assert!(board_text.contains("Tablero p1"), "{board_text}");
    assert!(board_text.contains(task2_id.as_str()), "{board_text}");
    assert!(board_text.contains("depende de"), "{board_text}");
    assert!(board_text.contains(task_id.as_str()), "{board_text}");
    let task_retried = json_stdout(&env.run(&["task", "retry", &task2_id]));
    assert_eq!(task_retried["retried"], true);
    let retried_task = json_stdout(&env.run(&["task", "get", &task2_id]));
    assert_eq!(retried_task["state"], "pending");
    assert_eq!(retried_task["attempts"], 0);

    // Memoria: explorar híbrido, preview de inyección y edición.
    let explore = env.run(&[
        "memory",
        "explore",
        "Rust",
        "--scope",
        "project",
        "--scope-id",
        "p1",
    ]);
    assert_eq!(explore.status.code(), Some(0));
    let explore_text = common::text(&explore.stdout);
    assert!(
        explore_text.contains("explorador híbrido"),
        "{explore_text}"
    );
    assert!(
        explore_text.contains("AflyxCode usa Rust en el motor"),
        "{explore_text}"
    );
    let preview = json_stdout(&env.run(&[
        "memory",
        "inject-preview",
        "Rust",
        "--location-key",
        "p1",
        "--limit",
        "3",
    ]));
    assert!(
        preview["block"]
            .as_str()
            .unwrap_or("")
            .contains("AflyxCode usa Rust en el motor"),
        "{preview}"
    );
    let edited = json_stdout(&env.run(&[
        "memory",
        "edit",
        memory_id,
        "--content",
        "AflyxCode usa Rust y SQLite en el motor",
        "--kind",
        "fact",
    ]));
    assert_eq!(edited["content"], "AflyxCode usa Rust y SQLite en el motor");
    let got = json_stdout(&env.run(&["memory", "get", memory_id]));
    assert_eq!(got["content"], "AflyxCode usa Rust y SQLite en el motor");

    let stop = env.run(&["service", "stop"]);
    assert_eq!(stop.status.code(), Some(0));
}
