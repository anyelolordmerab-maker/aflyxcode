//! Pruebas funcionales de la CLI del Bloque 2: policy, context y sandbox.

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
fn security_policy_and_context_cli_roundtrip_through_real_service() {
    let env = common::Env::new();
    write_config(&env);
    let port = free_port();
    let set_port = env.run(&["service", "set", "port", &port.to_string()]);
    assert_eq!(set_port.status.code(), Some(0));
    let start = env.run(&["service", "start"]);
    assert_eq!(
        start.status.code(),
        Some(0),
        "stderr: {}",
        common::text(&start.stderr)
    );

    let work = env.path("work");
    let work_arg = work.display().to_string();

    // Política por defecto: sin archivo, perfil workspace y capabilities honestas.
    let default_policy = json_stdout(&env.run(&["policy", &work_arg, "--json"]));
    assert_eq!(
        default_policy["sandbox"]["profile"], "workspace",
        "{default_policy}"
    );
    assert_eq!(default_policy["sandbox"]["maxRuntimeSeconds"], 300);
    assert_eq!(default_policy["sandbox"]["allowCommands"], json!(["*"]));
    assert!(default_policy["policyFile"].is_null(), "{default_policy}");
    let effective = default_policy["capabilities"]["effective"]
        .as_str()
        .unwrap();
    assert!(
        matches!(effective, "bwrap" | "landlock" | "workspace-confined"),
        "{default_policy}"
    );
    assert_eq!(
        default_policy["capabilities"]["degraded"],
        effective == "workspace-confined"
    );
    assert!(default_policy["vendorPolicy"]["statements"].is_array());

    let human = env.run(&["policy", &work_arg]);
    assert_eq!(human.status.code(), Some(0));
    let human_text = common::text(&human.stdout);
    assert!(
        human_text.contains("AflyxCode security policy"),
        "{human_text}"
    );
    assert!(human_text.contains("profile: workspace"), "{human_text}");
    assert!(human_text.contains("effective isolation:"), "{human_text}");

    // Política estricta real en .aflyx/policy.json.
    std::fs::create_dir_all(work.join(".aflyx")).unwrap();
    let policy_path = work.join(".aflyx/policy.json");
    std::fs::write(
        &policy_path,
        json!({
            "profile": "strict",
            "maxRuntimeSeconds": 45,
            "allowCommands": ["git"],
            "minimalEnvironment": true
        })
        .to_string(),
    )
    .unwrap();
    let strict = json_stdout(&env.run(&["policy", &work_arg, "--json"]));
    assert_eq!(strict["sandbox"]["profile"], "strict", "{strict}");
    assert_eq!(strict["sandbox"]["maxRuntimeSeconds"], 45);
    assert_eq!(strict["sandbox"]["allowCommands"], json!(["git"]));
    assert_eq!(strict["sandbox"]["minimalEnvironment"], true);
    assert!(
        strict["policyFile"]
            .as_str()
            .unwrap()
            .ends_with(".aflyx/policy.json"),
        "{strict}"
    );
    let strict_human = common::text(&env.run(&["policy", &work_arg]).stdout);
    assert!(strict_human.contains("profile: strict"), "{strict_human}");
    assert!(
        strict_human.contains("minimal environment: true"),
        "{strict_human}"
    );

    // Plan de contexto: lectura acotada, creación de .aflyx/context.md y fuentes faltantes.
    std::fs::write(work.join("README.md"), "# Demo\ncontexto de prueba\n").unwrap();
    let created = json_stdout(&env.run(&[
        "context",
        "plan",
        &work_arg,
        "--file",
        "README.md",
        "--file",
        "MISSING.md",
        "--budget-bytes",
        "4096",
        "--create",
        "--json",
    ]));
    assert_eq!(created["created"], true, "{created}");
    assert_eq!(created["contextMdExists"], true, "{created}");
    assert_eq!(created["budgetBytes"], 4096);
    assert!(created["usedBytes"].as_u64().unwrap() > 0);
    assert!(
        created["context"]
            .as_str()
            .unwrap()
            .contains("contexto de prueba")
    );
    let sources = created["sources"].as_array().unwrap();
    let readme = sources
        .iter()
        .find(|source| source["path"] == "README.md")
        .unwrap_or_else(|| panic!("README source missing: {created}"));
    assert_eq!(readme["exists"], true);
    assert!(readme["includedBytes"].as_u64().unwrap() > 0);
    let missing = sources
        .iter()
        .find(|source| source["path"] == "MISSING.md")
        .unwrap_or_else(|| panic!("requested source missing: {created}"));
    assert_eq!(missing["exists"], false);
    let context_md = work.join(".aflyx/context.md");
    assert!(context_md.is_file());
    let template = std::fs::read_to_string(&context_md).unwrap();
    assert!(template.contains("# AflyxCode context"), "{template}");
    assert!(template.contains("README.md"), "{template}");

    let inspected = json_stdout(&env.run(&[
        "context",
        "plan",
        &work_arg,
        "--budget-bytes",
        "2048",
        "--json",
    ]));
    assert_eq!(inspected["created"], false, "{inspected}");
    assert_eq!(inspected["budgetBytes"], 2048);
    assert_eq!(inspected["contextMdExists"], true, "{inspected}");

    let context_human = common::text(
        &env.run(&["context", "plan", &work_arg, "--file", "README.md"])
            .stdout,
    );
    assert!(context_human.contains("Context plan"), "{context_human}");
    assert!(context_human.contains("README.md"), "{context_human}");

    // Una política corrupta falla cerrada y explica el error por stderr.
    std::fs::write(&policy_path, "not-json").unwrap();
    let broken = env.run(&["policy", &work_arg, "--json"]);
    assert_eq!(broken.status.code(), Some(1));
    let broken_err = common::text(&broken.stderr);
    assert!(broken_err.to_lowercase().contains("policy"), "{broken_err}");

    let stop = env.run(&["service", "stop"]);
    assert_eq!(stop.status.code(), Some(0));
}

#[test]
fn sandbox_cli_status_and_exec_enforce_rootless_confinement() {
    let env = common::Env::new();
    let ws = env.path("work/sandbox-ws");
    std::fs::create_dir_all(ws.join("sub")).unwrap();
    let ws_arg = ws.display().to_string();

    // sandbox status es local (no requiere servidor).
    let status_json = json_stdout(&env.run(&["sandbox", "status", &ws_arg, "--json"]));
    assert_eq!(status_json["sandbox"]["profile"], "workspace");
    let effective = status_json["capabilities"]["effective"].as_str().unwrap();
    assert!(
        matches!(effective, "bwrap" | "landlock" | "workspace-confined"),
        "{status_json}"
    );
    assert_eq!(
        status_json["capabilities"]["degraded"],
        effective == "workspace-confined"
    );
    let status_human = common::text(&env.run(&["sandbox", "status", &ws_arg]).stdout);
    assert!(status_human.contains("AflyxCode sandbox"), "{status_human}");
    assert!(
        status_human.contains(&format!("effective isolation: {effective}")),
        "{status_human}"
    );

    // sandbox exec: workspace, HOME, scratch por ejecución, 0700 y marcador real.
    let script = "test -d \"$AFLYX_SCRATCH\" && touch \"$AFLYX_SCRATCH/probe\" && printf '%s|%s|%s' \"$AFLYX_SANDBOX\" \"$HOME\" \"$AFLYX_SCRATCH\"";
    let out = env.run(&[
        "sandbox",
        "exec",
        "--workspace",
        &ws_arg,
        "--cwd",
        ".",
        "--",
        "sh",
        "-c",
        script,
    ]);
    assert_eq!(
        out.status.code(),
        Some(0),
        "stderr: {}",
        common::text(&out.stderr)
    );
    let stdout = common::text(&out.stdout);
    let parts: Vec<&str> = stdout.split('|').collect();
    assert_eq!(parts.len(), 3, "{stdout}");
    assert!(
        matches!(parts[0], "bwrap" | "landlock" | "workspace-confined"),
        "unexpected isolation marker: {stdout}"
    );
    assert_eq!(parts[1], ws_arg, "{stdout}");
    assert!(!parts[2].is_empty(), "{stdout}");
    assert!(
        !std::path::Path::new(parts[2]).starts_with(&ws),
        "scratch must live outside the workspace: {stdout}"
    );

    // cwd relativo dentro del workspace.
    let pwd = env.run(&[
        "sandbox",
        "exec",
        "--workspace",
        &ws_arg,
        "--cwd",
        "sub",
        "--",
        "sh",
        "-c",
        "pwd",
    ]);
    assert_eq!(pwd.status.code(), Some(0), "{}", common::text(&pwd.stderr));
    assert_eq!(
        common::text(&pwd.stdout).trim(),
        ws.join("sub").display().to_string()
    );

    // --env propaga variables explícitas y rechaza nombres reservados o mal formados.
    let with_env = env.run(&[
        "sandbox",
        "exec",
        "--workspace",
        &ws_arg,
        "--env",
        "FOO=bar",
        "--",
        "sh",
        "-c",
        "printf %s \"$FOO\"",
    ]);
    assert_eq!(
        with_env.status.code(),
        Some(0),
        "stderr: {}",
        common::text(&with_env.stderr)
    );
    assert_eq!(common::text(&with_env.stdout), "bar");

    let reserved = env.run(&[
        "sandbox",
        "exec",
        "--workspace",
        &ws_arg,
        "--env",
        "HOME=/tmp/evil",
        "--",
        "sh",
        "-c",
        "true",
    ]);
    assert_eq!(reserved.status.code(), Some(1));
    assert!(
        common::text(&reserved.stderr).contains("environment variable"),
        "{}",
        common::text(&reserved.stderr)
    );
    let malformed = env.run(&[
        "sandbox",
        "exec",
        "--workspace",
        &ws_arg,
        "--env",
        "MISSING_EQUALS",
        "--",
        "sh",
        "-c",
        "true",
    ]);
    assert_eq!(malformed.status.code(), Some(1));
    assert!(
        common::text(&malformed.stderr).contains("KEY=VALUE"),
        "{}",
        common::text(&malformed.stderr)
    );

    // --require-isolation falla cerrado cuando no hay backend, y funciona si lo hay.
    let isolated = env.run(&[
        "sandbox",
        "exec",
        "--workspace",
        &ws_arg,
        "--require-isolation",
        "--",
        "sh",
        "-c",
        "printf isolated",
    ]);
    if effective == "workspace-confined" {
        assert_eq!(isolated.status.code(), Some(1));
        assert!(
            common::text(&isolated.stderr).contains("isolation"),
            "{}",
            common::text(&isolated.stderr)
        );
    } else {
        assert_eq!(
            isolated.status.code(),
            Some(0),
            "stderr: {}",
            common::text(&isolated.stderr)
        );
        assert_eq!(common::text(&isolated.stdout), "isolated");
    }

    // allowCommands restringe también la ejecución directa.
    let denied_ws = env.path("work/denied-ws");
    std::fs::create_dir_all(denied_ws.join(".aflyx")).unwrap();
    std::fs::write(
        denied_ws.join(".aflyx/policy.json"),
        json!({"allowCommands": ["git"]}).to_string(),
    )
    .unwrap();
    let denied = env.run(&[
        "sandbox",
        "exec",
        "--workspace",
        &denied_ws.display().to_string(),
        "--",
        "sh",
        "-c",
        "true",
    ]);
    assert_eq!(denied.status.code(), Some(1));
    assert!(
        common::text(&denied.stderr).contains("not allowed"),
        "{}",
        common::text(&denied.stderr)
    );

    // Un --scratch arbitrario o con permisos abiertos se rechaza antes de aislar.
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let scratch_ws = env.path("work/scratch-ws");
        std::fs::create_dir_all(&scratch_ws).unwrap();
        let open_scratch = scratch_ws.join("open-scratch");
        std::fs::create_dir(&open_scratch).unwrap();
        std::fs::set_permissions(&open_scratch, std::fs::Permissions::from_mode(0o755)).unwrap();
        let bad = env.run(&[
            "sandbox",
            "exec",
            "--workspace",
            &scratch_ws.display().to_string(),
            "--scratch",
            &open_scratch.display().to_string(),
            "--",
            "sh",
            "-c",
            "true",
        ]);
        assert_eq!(bad.status.code(), Some(1));
        let stderr = common::text(&bad.stderr);
        assert!(stderr.contains("scratch"), "{stderr}");
    }
}

#[test]
fn policy_audit_edit_and_sandbox_visual_cli_roundtrip() {
    let env = common::Env::new();
    write_config(&env);
    let port = free_port();
    assert_eq!(
        env.run(&["service", "set", "port", &port.to_string()])
            .status
            .code(),
        Some(0)
    );
    assert_eq!(env.run(&["service", "start"]).status.code(), Some(0));

    let work = env.path("work");
    std::fs::create_dir_all(work.join(".aflyx")).unwrap();
    std::fs::write(
        work.join(".aflyx/policy.json"),
        json!({"profile": "workspace", "maxRuntimeSeconds": 300}).to_string(),
    )
    .unwrap();
    let dir = work.display().to_string();
    let patch = r#"{"profile":"strict","limits":{"maxOpenFiles":128}}"#;

    // Preview only: the file stays unsigned/workspace.
    let preview = env.run(&["policy", &dir, "--edit", "--patch", patch]);
    assert_eq!(
        preview.status.code(),
        Some(0),
        "{}",
        common::text(&preview.stderr)
    );
    let text = common::text(&preview.stdout);
    assert!(text.contains("policy preview"), "{text}");
    assert!(text.contains("profile:"), "{text}");
    assert!(text.contains("limits.maxOpenFiles:"), "{text}");
    let on_disk = std::fs::read_to_string(work.join(".aflyx/policy.json")).unwrap();
    assert!(on_disk.contains("\"workspace\""), "{on_disk}");
    assert!(!on_disk.contains("integritySha256"), "{on_disk}");

    // Confirmed edit signs the policy.
    let applied = env.run(&["policy", &dir, "--edit", "--confirm", "--patch", patch]);
    assert_eq!(
        applied.status.code(),
        Some(0),
        "{}",
        common::text(&applied.stderr)
    );
    let text = common::text(&applied.stdout);
    assert!(text.contains("policy updated"), "{text}");
    let on_disk = std::fs::read_to_string(work.join(".aflyx/policy.json")).unwrap();
    assert!(on_disk.contains("\"strict\""), "{on_disk}");
    assert!(on_disk.contains("integritySha256"), "{on_disk}");

    // Audit list (JSON) and export (NDJSON).
    let audit = json_stdout(&env.run(&["policy", &dir, "--audit", "--json"]));
    assert_eq!(audit["total"], 1, "{audit}");
    assert_eq!(audit["entries"][0]["action"], "update");
    assert_eq!(audit["entries"][0]["actor"], "cli");

    let exported = env.run(&["policy", &dir, "--audit", "--export"]);
    assert_eq!(
        exported.status.code(),
        Some(0),
        "{}",
        common::text(&exported.stderr)
    );
    assert!(
        common::text(&exported.stdout).contains("\"action\":\"update\""),
        "{}",
        common::text(&exported.stdout)
    );

    // Visual sandbox status renders a framed panel with the signed state.
    let visual = env.run(&["sandbox", "status", &dir, "--visual"]);
    assert_eq!(
        visual.status.code(),
        Some(0),
        "{}",
        common::text(&visual.stderr)
    );
    let text = common::text(&visual.stdout);
    assert!(text.contains("AflyxCode sandbox"), "{text}");
    assert!(text.contains("integrity : signed"), "{text}");
    assert!(text.starts_with('+'), "{text}");
}
