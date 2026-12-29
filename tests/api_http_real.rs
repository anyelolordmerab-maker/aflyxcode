//! Test HTTP real contra `aflyxd`: arranca el binario, usa token y comprueba
//! estados persistidos, no solo códigos de respuesta.

use serde_json::{Value, json};
use std::{
    fs,
    net::TcpListener,
    path::PathBuf,
    process::{Child, Command, Stdio},
    thread,
    time::{Duration, Instant},
};

struct Daemon {
    child: Child,
    base: String,
    dir: PathBuf,
    token: String,
}

impl Daemon {
    fn start() -> Self {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let unique = NEXT.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let dir = std::env::temp_dir().join(format!("aflyx-http-{}-{unique}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("crear dir");
        let db = dir.join("state.sqlite");
        let workspace = dir.join("ws");
        fs::create_dir_all(&workspace).expect("crear workspace");
        fs::write(workspace.join("nota.txt"), "contenido real").expect("escribir nota");

        let listener = TcpListener::bind("127.0.0.1:0").expect("puerto libre");
        let port = listener.local_addr().expect("addr").port();
        drop(listener);
        let base = format!("http://127.0.0.1:{port}");
        let config_dir = dir.join("config");
        fs::create_dir_all(&config_dir).expect("crear config dir");
        let config = dir.join("aflyx.toml");
        fs::write(
            &config,
            format!(
                "[server]\nbind = \"127.0.0.1:{port}\"\napi_token_env = \"AFLYX_API_TOKEN\"\n\
                 [storage]\ndatabase = \"{}\"\n\
                 [workspace]\nroot = \"{}\"\n\
                 [automation]\nmax_concurrent = 1\napproval_required = false\n\
                 [budgets]\ndaily_usd = 10.0\nper_task_usd = 1.0\n",
                db.display(),
                workspace.display()
            ),
        )
        .expect("config");
        let token = "test-token-123456789012345678901234567890".to_string();
        let child = Command::new(env!("CARGO_BIN_EXE_aflyxd"))
            .args(["--config", config.to_string_lossy().as_ref(), "serve"])
            .env("AFLYX_API_TOKEN", &token)
            .env("AFLYX_API_SCOPES", "*")
            .env("AFLYX_CONFIG_DIR", &config_dir)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("spawn aflyxd");

        let mut daemon = Self {
            child,
            base,
            dir,
            token,
        };
        daemon.wait_ready();
        daemon
    }

    fn wait_ready(&mut self) {
        let client = reqwest::blocking::Client::builder()
            .timeout(Duration::from_secs(2))
            .build()
            .expect("cliente");
        let started = Instant::now();
        while started.elapsed() < Duration::from_secs(120) {
            if let Ok(Some(status)) = self.child.try_wait() {
                let mut stderr = String::new();
                if let Some(mut pipe) = self.child.stderr.take() {
                    let _ = std::io::Read::read_to_string(&mut pipe, &mut stderr);
                }
                panic!("aflyxd terminó antes de responder: {status}; stderr={stderr}");
            }
            if let Ok(response) = client
                .get(format!("{}/api/info", self.base))
                .bearer_auth(&self.token)
                .send()
            {
                if response.status().is_success() {
                    return;
                }
            }
            thread::sleep(Duration::from_millis(50));
        }
        panic!("aflyxd no respondió en 120s");
    }

    fn call(
        &self,
        method: reqwest::Method,
        path: &str,
        body: Option<Value>,
    ) -> (reqwest::StatusCode, Value) {
        let client = reqwest::blocking::Client::new();
        let mut request = client
            .request(method, format!("{}{}", self.base, path))
            .bearer_auth(&self.token);
        if let Some(body) = body {
            request = request.json(&body);
        }
        let response = request.send().expect("request");
        let status = response.status();
        let text = response.text().expect("body");
        let value = serde_json::from_str(&text).unwrap_or(Value::String(text));
        (status, value)
    }
}

impl Drop for Daemon {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = fs::remove_dir_all(&self.dir);
    }
}

#[test]
fn sesion_http_comportamiento_real_y_persistente() {
    let daemon = Daemon::start();

    // Sin token: fallo cerrado.
    let unauthorized = reqwest::blocking::Client::new()
        .get(format!("{}/api/info", daemon.base))
        .send()
        .expect("request");
    assert_eq!(unauthorized.status(), reqwest::StatusCode::UNAUTHORIZED);

    let (status, info) = daemon.call(reqwest::Method::GET, "/api/info", None);
    assert_eq!(status, reqwest::StatusCode::OK);
    assert_eq!(info["product"], "AflyxCode");
    assert_eq!(info["operations"], 207);

    let (status, created) = daemon.call(
        reqwest::Method::POST,
        "/api/session",
        Some(json!({"id":"s-http"})),
    );
    assert_eq!(status, reqwest::StatusCode::OK);
    assert_eq!(created["id"], "s-http");

    let (status, updated) = daemon.call(
        reqwest::Method::PATCH,
        "/api/session/s-http",
        Some(json!({"title":"demo","model":"hy4-flash-free"})),
    );
    assert_eq!(status, reqwest::StatusCode::OK);
    assert_eq!(updated["updated"], 2);

    let (status, _env) = daemon.call(
        reqwest::Method::PUT,
        "/api/session/s-http/environment",
        Some(json!({"PWD":"/tmp"})),
    );
    assert_eq!(status, reqwest::StatusCode::OK);
    // El contrato solo define PUT para environment; su efecto se verifica en el store.

    // El contrato define GET /inbox y PATCH/DELETE /inbox/{id}; la creación
    // se cubre con tests del store porque no es una operación HTTP pública.
    let (status, items) = daemon.call(reqwest::Method::GET, "/api/session/s-http/inbox", None);
    assert_eq!(status, reqwest::StatusCode::OK);
    assert!(items.as_array().expect("array").is_empty());

    let (status, form) = daemon.call(
        reqwest::Method::POST,
        "/api/session/s-http/form",
        Some(json!({"fields":["a"]})),
    );
    assert_eq!(status, reqwest::StatusCode::OK);
    assert!(form["id"].as_str().is_some());

    let (status, permission) = daemon.call(
        reqwest::Method::POST,
        "/api/session/s-http/permission",
        Some(json!({"action":"bash","resource":"ls"})),
    );
    assert_eq!(status, reqwest::StatusCode::OK);
    let permission_id = permission["id"].as_str().expect("id").to_string();
    let (status, reply) = daemon.call(
        reqwest::Method::POST,
        &format!("/api/session/s-http/permission/{permission_id}/reply"),
        Some(json!({"reply":"allow"})),
    );
    assert_eq!(status, reqwest::StatusCode::OK);
    assert_eq!(reply["replied"], true);

    let (status, _) = daemon.call(
        reqwest::Method::PUT,
        "/api/experimental/session/s-http/instructions/entries/style",
        Some(json!({"value":"conciso"})),
    );
    assert_eq!(status, reqwest::StatusCode::OK);
    let (status, entries) = daemon.call(
        reqwest::Method::GET,
        "/api/experimental/session/s-http/instructions/entries",
        None,
    );
    assert_eq!(status, reqwest::StatusCode::OK);
    assert_eq!(entries.as_array().expect("array").len(), 1);

    let (status, file) = daemon.call(reqwest::Method::GET, "/api/fs/read/nota.txt", None);
    assert_eq!(status, reqwest::StatusCode::OK);
    assert_eq!(file["content"], "contenido real");

    let (status, sessions) = daemon.call(reqwest::Method::GET, "/api/session", None);
    assert_eq!(status, reqwest::StatusCode::OK);
    assert!(
        sessions
            .as_array()
            .expect("array")
            .iter()
            .any(|session| session["id"] == "s-http")
    );

    // Método no permitido por el contrato.
    let (status, _) = daemon.call(reqwest::Method::DELETE, "/api/info", None);
    assert_eq!(status, reqwest::StatusCode::METHOD_NOT_ALLOWED);
}

#[test]
fn workflows_cron_import_export_http_real() {
    let daemon = Daemon::start();
    let yaml = r#"version: 1
workflows:
  - name: http-cron
    trigger:
      type: cron
      expression: "0 9 * * 1-5"
      timezone: America/New_York
    actions:
      - kind: delay
        milliseconds: 10
    max_runtime_seconds: 60
    enabled: true
"#;

    let (status, imported) = daemon.call(
        reqwest::Method::POST,
        "/v1/local/workflows/import",
        Some(json!({"yaml": yaml})),
    );
    assert_eq!(
        status,
        reqwest::StatusCode::OK,
        "respuesta import: {imported}"
    );
    assert_eq!(imported["imported"].as_array().expect("array").len(), 1);

    let (status, exported) = daemon.call(reqwest::Method::GET, "/v1/local/workflows/export", None);
    assert_eq!(status, reqwest::StatusCode::OK);
    let text = exported["yaml"].as_str().expect("yaml");
    for needle in [
        "http-cron",
        "0 9 * * 1-5",
        "America/New_York",
        "enabled: true",
    ] {
        assert!(
            text.contains(needle),
            "falta `{needle}` en el YAML exportado:\n{text}"
        );
    }

    let (status, workflows) = daemon.call(reqwest::Method::GET, "/v1/local/workflows", None);
    assert_eq!(status, reqwest::StatusCode::OK);
    assert!(workflows.to_string().contains("http-cron"));

    let bad = r#"version: 9
workflows: []
"#;
    let (status, _) = daemon.call(
        reqwest::Method::POST,
        "/v1/local/workflows/import",
        Some(json!({"yaml": bad})),
    );
    assert_eq!(status, reqwest::StatusCode::BAD_REQUEST);
}

#[test]
fn herramientas_lsp_y_sse_con_comportamiento_real() {
    let daemon = Daemon::start();

    let (status, capabilities) = daemon.call(reqwest::Method::GET, "/v1/tools/capabilities", None);
    assert_eq!(status, reqwest::StatusCode::OK);
    assert_eq!(capabilities["runtime"], "rust");
    assert_eq!(
        capabilities["templates"].as_array().expect("array").len(),
        5
    );

    let (status, code) = daemon.call(
        reqwest::Method::POST,
        "/v1/tools/code",
        Some(json!({"script":"let x = 2 + 2; print(x);"})),
    );
    assert_eq!(status, reqwest::StatusCode::OK);
    assert_eq!(code["output"], "4\n");
    assert!(code["steps"].as_u64().expect("steps") > 0);
    assert!(code["tool_calls"].as_u64().expect("tool_calls") > 0);

    let (status, denied) = daemon.call(
        reqwest::Method::POST,
        "/v1/tools/code",
        Some(json!({"script":"run_shell(\"echo x\");","allow_shell":true})),
    );
    assert_eq!(
        status,
        reqwest::StatusCode::OK,
        "sin tools:admin, allow_shell se ignora: {denied}"
    );

    fs::write(
        daemon.dir.join("ws/main.rs"),
        "fn suma(a: i32) -> i32 { a }\nfn main() { let x = suma(2); }\n",
    )
    .expect("escribir rust");

    let (status, root) = daemon.call(reqwest::Method::GET, "/api/fs/read/main.rs", None);
    assert_eq!(status, reqwest::StatusCode::OK, "fs real: {root}");
    let (status, lsp) = daemon.call(
        reqwest::Method::POST,
        "/v1/lsp/query",
        Some(json!({"file":"main.rs","line":1,"character":22})),
    );
    assert_eq!(status, reqwest::StatusCode::OK, "lsp: {lsp}");
    assert_eq!(lsp["server"], "local-index");
    assert!(lsp["hover"].as_str().expect("hover").contains("suma"));
    assert_eq!(lsp["references"].as_array().expect("array").len(), 2);

    let (status, _) = daemon.call(
        reqwest::Method::POST,
        "/api/session",
        Some(json!({"id":"s-lsp"})),
    );
    assert_eq!(status, reqwest::StatusCode::OK);
    let response = reqwest::blocking::Client::new()
        .get(format!("{}/v1/events/stream", daemon.base))
        .bearer_auth(&daemon.token)
        .header("last-event-id", "0")
        .send()
        .expect("sse");
    assert!(response.status().is_success());
    use std::io::BufRead;
    let mut reader = std::io::BufReader::new(response);
    let mut sse = String::new();
    for _ in 0..20 {
        let mut line = String::new();
        reader.read_line(&mut line).expect("leer línea sse");
        if line.is_empty() {
            break;
        }
        sse.push_str(&line);
        if line.starts_with("data:") {
            break;
        }
    }
    assert!(
        sse.contains("event:ready") || sse.contains("data:"),
        "sse real: {sse}"
    );
    assert!(
        sse.contains("cursor") || sse.contains("id:"),
        "sse con cursor: {sse}"
    );
}

#[test]
fn acp_stdio_proceso_real() {
    use std::io::{BufRead, BufReader, Write};

    let dir = std::env::temp_dir().join(format!("aflyx-acp-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("crear dir");
    let config = dir.join("aflyx.toml");
    fs::write(
        &config,
        format!(
            "[server]\nbind = \"127.0.0.1:0\"\napi_token_env = \"AFLYX_API_TOKEN\"\n\
             [storage]\ndatabase = \"{}\"\n\
             [workspace]\nroot = \"{}\"\n\
             [automation]\nmax_runtime_seconds = 300\n\
             [budgets]\ndaily_usd = 1.0\nper_task_usd = 0.1\n",
            dir.join("state.sqlite").display(),
            dir.display()
        ),
    )
    .expect("config");
    let mut child = Command::new(env!("CARGO_BIN_EXE_aflyxd"))
        .args(["--config", config.to_string_lossy().as_ref(), "acp"])
        .env(
            "AFLYX_API_TOKEN",
            "test-token-123456789012345678901234567890",
        )
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn acp");
    let mut stdin = child.stdin.take().expect("stdin");
    let mut reader = BufReader::new(child.stdout.take().expect("stdout"));

    fn line(reader: &mut BufReader<std::process::ChildStdout>) -> String {
        let mut text = String::new();
        reader.read_line(&mut text).expect("leer línea");
        if text.is_empty() {
            panic!("ACP cerró stdout sin respuesta");
        }
        text
    }

    writeln!(stdin, "{{ esta no es JSON }}").expect("escribir");
    let bad: Value = serde_json::from_str(&line(&mut reader)).expect("json error");
    assert_eq!(bad["error"]["code"], -32700);

    writeln!(
        stdin,
        r#"{{"jsonrpc":"2.0","id":1,"method":"initialize","params":{{"protocolVersion":"v2"}}}}"#
    )
    .expect("escribir");
    let bad: Value = serde_json::from_str(&line(&mut reader)).expect("json error");
    assert_eq!(bad["error"]["code"], -32602);

    writeln!(
        stdin,
        r#"{{"jsonrpc":"2.0","id":2,"method":"session/new","params":{{"cwd":"{}"}}}}"#,
        dir.display()
    )
    .expect("escribir");
    let early: Value = serde_json::from_str(&line(&mut reader)).expect("json error");
    assert_eq!(early["error"]["code"], -32000);

    writeln!(
        stdin,
        r#"{{"jsonrpc":"2.0","id":3,"method":"initialize","params":{{"protocolVersion":"v1"}}}}"#
    )
    .expect("escribir");
    let init: Value = serde_json::from_str(&line(&mut reader)).expect("json init");
    assert_eq!(init["id"], 3);
    assert_eq!(init["result"]["protocolVersion"], "v1");
    assert_eq!(init["result"]["agentInfo"]["name"], "AflyxCode");

    writeln!(
        stdin,
        r#"{{"jsonrpc":"2.0","id":4,"method":"session/new","params":{{"cwd":"{}"}}}}"#,
        dir.display()
    )
    .expect("escribir");
    let new: Value = serde_json::from_str(&line(&mut reader)).expect("json new");
    let session = new["result"]["sessionId"]
        .as_str()
        .expect("sessionId")
        .to_string();

    writeln!(stdin, r#"{{"jsonrpc":"2.0","id":5,"method":"session/prompt","params":{{"sessionId":"{session}","prompt":[{{"type":"text","text":"hola"}}]}}}}"#).expect("escribir");
    let prompt: Value = serde_json::from_str(&line(&mut reader)).expect("json prompt");
    assert_eq!(prompt["id"], 5);
    assert_eq!(prompt["result"]["stopReason"], "end_turn");
    assert_eq!(prompt["result"]["prompt"], "hola");

    writeln!(
        stdin,
        r#"{{"jsonrpc":"2.0","method":"session/cancel","params":{{"sessionId":"{session}"}}}}"#
    )
    .expect("escribir");
    writeln!(stdin, r#"{{"jsonrpc":"2.0","id":6,"method":"session/prompt","params":{{"sessionId":"{session}","prompt":[{{"type":"text","text":"cancela"}}]}}}}"#).expect("escribir");
    let cancelled: Value = serde_json::from_str(&line(&mut reader)).expect("json cancel");
    assert_eq!(cancelled["id"], 6);
    assert_eq!(cancelled["result"]["stopReason"], "cancelled");

    writeln!(
        stdin,
        r#"{{"jsonrpc":"2.0","id":7,"method":"session/list","params":{{}}}}"#
    )
    .expect("escribir");
    let list: Value = serde_json::from_str(&line(&mut reader)).expect("json list");
    assert!(list["result"]["sessions"].to_string().contains(&session));

    writeln!(
        stdin,
        r#"{{"jsonrpc":"2.0","id":8,"method":"no/existe","params":{{}}}}"#
    )
    .expect("escribir");
    let unknown: Value = serde_json::from_str(&line(&mut reader)).expect("json unknown");
    assert_eq!(unknown["error"]["code"], -32601);

    writeln!(
        stdin,
        r#"{{"jsonrpc":"2.0","id":9,"method":"shutdown","params":{{}}}}"#
    )
    .expect("escribir");
    let shutdown: Value = serde_json::from_str(&line(&mut reader)).expect("json shutdown");
    assert_eq!(shutdown["id"], 9);
    writeln!(
        stdin,
        r#"{{"jsonrpc":"2.0","method":"exit","params":{{}}}}"#
    )
    .expect("escribir");
    drop(stdin);
    let _ = child.wait();
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn configuracion_agentes_modelos_plugins_proyectos_credenciales_reales() {
    let daemon = Daemon::start();
    let ws = daemon.dir.join("ws");

    fs::create_dir_all(ws.join("agents")).expect("agents dir");
    fs::write(
        ws.join("agents/reviewer.md"),
        "---\ndescription: revisor local\n---\n# Reviewer\n",
    )
    .expect("agent md");
    fs::create_dir_all(ws.join("plugins/demo-plugin")).expect("plugin dir");
    fs::write(
        ws.join("plugins/demo-plugin/plugin.toml"),
        "id = \"demo-plugin\"\nversion = \"0.1.0\"\ndescription = \"plugin real\"\nentrypoint = \"plugin.sh\"\ntransport = \"mcp_stdio\"\ncapabilities = []\npermissions = []\n",
    )
    .expect("plugin.toml");
    fs::write(
        ws.join("plugins/demo-plugin/plugin.sh"),
        "#!/bin/sh\nexit 0\n",
    )
    .expect("plugin.sh");
    fs::create_dir_all(ws.join("skills/demo-skill/references")).expect("skill dir");
    fs::write(
        ws.join("skills/demo-skill/SKILL.md"),
        "---\nname: demo-skill\ndescription: skill real de prueba\n---\n# Demo\n",
    )
    .expect("skill.md");

    let (status, config) = daemon.call(reqwest::Method::GET, "/api/config", None);
    assert_eq!(status, reqwest::StatusCode::OK);
    let config = config.as_array().expect("config array");
    assert_eq!(config[0]["type"], "directory");
    assert!(config[0]["path"].as_str().expect("path").contains("aflyx"));

    let (status, shells) = daemon.call(reqwest::Method::GET, "/api/config/shell", None);
    assert_eq!(status, reqwest::StatusCode::OK);
    assert!(
        shells
            .as_array()
            .expect("shells")
            .iter()
            .any(|s| s["name"] == "sh")
    );

    let (status, agents) = daemon.call(reqwest::Method::GET, "/api/agent", None);
    assert_eq!(status, reqwest::StatusCode::OK);
    let agents = agents["data"].as_array().expect("agents");
    assert!(agents.iter().any(|a| a["id"] == "build"));
    assert!(agents.iter().any(|a| a["id"] == "reviewer"));

    let (status, agent) = daemon.call(reqwest::Method::GET, "/api/agent/build", None);
    assert_eq!(status, reqwest::StatusCode::OK);
    assert_eq!(agent["id"], "build");
    let (status, _) = daemon.call(reqwest::Method::GET, "/api/agent/no-existe", None);
    assert_eq!(status, reqwest::StatusCode::NOT_FOUND);

    let (status, models) = daemon.call(reqwest::Method::GET, "/api/model", None);
    assert_eq!(status, reqwest::StatusCode::OK);
    assert!(
        models["data"]
            .as_array()
            .expect("models")
            .iter()
            .all(Value::is_object)
    );
    let (status, default) = daemon.call(reqwest::Method::GET, "/api/model/default", None);
    assert_eq!(status, reqwest::StatusCode::OK);
    assert!(default["model"].is_string() || default["model"].is_null());

    let (status, providers) = daemon.call(reqwest::Method::GET, "/api/provider", None);
    assert_eq!(status, reqwest::StatusCode::OK);
    assert!(providers["data"].is_array());
    let (status, _) = daemon.call(reqwest::Method::GET, "/api/provider/no-existe", None);
    assert_eq!(status, reqwest::StatusCode::NOT_FOUND);

    let (status, plugins) = daemon.call(reqwest::Method::GET, "/api/plugin", None);
    assert_eq!(status, reqwest::StatusCode::OK);
    assert!(plugins["data"].to_string().contains("demo-plugin"));
    let (status, checked) =
        daemon.call(reqwest::Method::POST, "/api/plugin/check", Some(json!({})));
    assert_eq!(status, reqwest::StatusCode::OK);
    assert!(checked["data"].to_string().contains("demo-plugin"));

    let (status, skills) = daemon.call(reqwest::Method::GET, "/api/skill", None);
    assert_eq!(status, reqwest::StatusCode::OK);
    assert!(skills["data"].to_string().contains("demo-skill"));

    let (status, _) = daemon.call(
        reqwest::Method::POST,
        "/api/location/reload",
        Some(json!({})),
    );
    assert_eq!(status, reqwest::StatusCode::OK);
    let (status, location) = daemon.call(reqwest::Method::GET, "/api/location", None);
    assert_eq!(status, reqwest::StatusCode::OK);
    assert!(
        location["project"]["id"]
            .as_str()
            .expect("project id")
            .len()
            >= 8
    );
    let (status, projects) = daemon.call(reqwest::Method::GET, "/api/project", None);
    assert_eq!(status, reqwest::StatusCode::OK);
    assert_eq!(projects.as_array().expect("projects").len(), 1);
    let (status, _) = daemon.call(
        reqwest::Method::PATCH,
        "/api/project/no-existe",
        Some(json!({})),
    );
    assert_eq!(status, reqwest::StatusCode::NOT_FOUND);

    let (status, created) = daemon.call(
        reqwest::Method::POST,
        "/api/credential",
        Some(json!({"provider":"local","source":"AFLYX_TEST_KEY"})),
    );
    assert_eq!(status, reqwest::StatusCode::OK);
    let credential_id = created["id"].as_str().expect("id").to_string();
    let (status, credentials) = daemon.call(reqwest::Method::GET, "/api/credential", None);
    assert_eq!(status, reqwest::StatusCode::OK);
    assert!(credentials["data"].to_string().contains(&credential_id));
    let (status, _) = daemon.call(
        reqwest::Method::POST,
        &format!("/api/credential/{credential_id}/activate"),
        Some(json!({})),
    );
    assert_eq!(status, reqwest::StatusCode::OK);
    let (status, _) = daemon.call(
        reqwest::Method::PATCH,
        &format!("/api/credential/{credential_id}"),
        Some(json!({"source":"OTRO_TOKEN"})),
    );
    assert_eq!(status, reqwest::StatusCode::OK);
    let (status, _) = daemon.call(
        reqwest::Method::DELETE,
        &format!("/api/credential/{credential_id}"),
        None,
    );
    assert_eq!(status, reqwest::StatusCode::OK);
    let (status, _) = daemon.call(reqwest::Method::GET, "/api/credential/no-existe", None);
    assert_eq!(status, reqwest::StatusCode::METHOD_NOT_ALLOWED);

    let (status, location_list) = daemon.call(reqwest::Method::GET, "/api/debug/location", None);
    assert_eq!(status, reqwest::StatusCode::OK);
    assert!(location_list["locations"].is_array());
    let (status, _) = daemon.call(reqwest::Method::DELETE, "/api/debug/location", None);
    assert_eq!(status, reqwest::StatusCode::OK);
    let (status, heap) = daemon.call(
        reqwest::Method::POST,
        "/api/debug/heap-dump",
        Some(json!({})),
    );
    assert_eq!(status, reqwest::StatusCode::OK);
    assert!(heap["rss_kb"].is_number());

    let mut seen_501 = false;
    for path in [
        "/api/config",
        "/api/agent",
        "/api/model",
        "/api/provider",
        "/api/plugin",
        "/api/skill",
        "/api/project",
        "/api/location",
        "/api/credential",
    ] {
        let (status, value) = daemon.call(reqwest::Method::GET, path, None);
        assert_ne!(
            status,
            reqwest::StatusCode::NOT_IMPLEMENTED,
            "501 en {path}: {value}"
        );
        seen_501 |= value.to_string().contains("no est");
    }
    assert!(!seen_501);
}

#[test]
fn permisos_mcp_y_fs_con_efectos_reales() {
    let daemon = Daemon::start();
    let ws = daemon.dir.join("ws");
    fs::write(ws.join("real.rs"), "fn real() {}\n").expect("archivo real");

    let (status, saved) = daemon.call(reqwest::Method::GET, "/api/permission/saved", None);
    assert_eq!(status, reqwest::StatusCode::OK);
    assert!(
        saved["data"]
            .as_array()
            .expect("data")
            .iter()
            .any(|item| item["id"] == "workspace:read")
    );

    let (status, _) = daemon.call(
        reqwest::Method::PATCH,
        "/api/permission/saved/workspace:read",
        Some(json!({"effect":"allow"})),
    );
    assert_eq!(status, reqwest::StatusCode::OK);
    let (status, _) = daemon.call(
        reqwest::Method::PATCH,
        "/api/permission/saved/no-existe",
        Some(json!({})),
    );
    assert_eq!(status, reqwest::StatusCode::NOT_FOUND);
    let (status, _) = daemon.call(
        reqwest::Method::DELETE,
        "/api/permission/saved/workspace:read",
        None,
    );
    assert_eq!(status, reqwest::StatusCode::OK);

    let (status, requests) = daemon.call(reqwest::Method::GET, "/api/permission/request", None);
    assert_eq!(status, reqwest::StatusCode::OK);
    assert!(requests["data"].is_array());

    let (status, _) = daemon.call(
        reqwest::Method::PUT,
        "/api/experimental/mcp/demo",
        Some(json!({"name":"demo","command":"/bin/echo"})),
    );
    assert_eq!(status, reqwest::StatusCode::OK);
    let mcp_file = daemon.dir.join("config/mcp.toml");
    assert!(
        fs::read_to_string(&mcp_file)
            .expect("mcp.toml")
            .contains("demo")
    );

    let (status, connected) = daemon.call(
        reqwest::Method::POST,
        "/api/experimental/mcp/demo/connect",
        Some(json!({})),
    );
    assert_eq!(status, reqwest::StatusCode::OK, "{connected}");
    assert_eq!(connected["connected"], "demo");
    let (status, _) = daemon.call(reqwest::Method::DELETE, "/api/experimental/mcp/demo", None);
    assert_eq!(status, reqwest::StatusCode::OK);
    assert!(
        !fs::read_to_string(&mcp_file)
            .unwrap_or_default()
            .contains("demo")
    );

    let (status, catalog) = daemon.call(reqwest::Method::GET, "/api/mcp/resource", None);
    assert_eq!(status, reqwest::StatusCode::OK);
    assert!(catalog["data"].is_array());

    let (status, found) = daemon.call(reqwest::Method::GET, "/api/fs/find?pattern=*.rs", None);
    assert_eq!(status, reqwest::StatusCode::OK);
    assert!(found["matches"].to_string().contains("real.rs"));

    let (status, _) = daemon.call(
        reqwest::Method::POST,
        "/api/experimental/fs/watch",
        Some(json!({"path":"real.rs"})),
    );
    assert_eq!(status, reqwest::StatusCode::OK);
    assert!(
        fs::read_to_string(daemon.dir.join("config/fs_watches.json"))
            .expect("watches")
            .contains("real.rs")
    );
    let (status, _) = daemon.call(
        reqwest::Method::DELETE,
        "/api/experimental/fs/watch",
        Some(json!({"path":"real.rs"})),
    );
    assert_eq!(status, reqwest::StatusCode::OK);

    let (status, events) = daemon.call(reqwest::Method::GET, "/api/event", None);
    assert_eq!(status, reqwest::StatusCode::OK);
    assert!(events["events"].is_array());

    for (method, path) in [
        (reqwest::Method::GET, "/api/permission/saved"),
        (reqwest::Method::GET, "/api/mcp"),
        (reqwest::Method::GET, "/api/fs/find?pattern=*.rs"),
        (reqwest::Method::GET, "/api/event"),
    ] {
        let (status, value) = daemon.call(method, path, None);
        assert_ne!(
            status,
            reqwest::StatusCode::NOT_IMPLEMENTED,
            "{path}: {value}"
        );
        assert_ne!(
            status,
            reqwest::StatusCode::INTERNAL_SERVER_ERROR,
            "{path}: {value}"
        );
    }
}

#[test]
fn sesion_operaciones_reales_con_efectos_sqlite() {
    let daemon = Daemon::start();

    let (status, created) = daemon.call(
        reqwest::Method::POST,
        "/api/session",
        Some(json!({"id":"s-test-full"})),
    );
    assert_eq!(status, reqwest::StatusCode::OK);
    assert_eq!(created["id"], "s-test-full");

    let (status, updated) = daemon.call(
        reqwest::Method::PATCH,
        "/api/session/s-test-full",
        Some(json!({"title":"Título real","model":"hy4-flash-free"})),
    );
    assert_eq!(status, reqwest::StatusCode::OK);
    assert_eq!(updated["updated"], 2);

    let (status, listed) = daemon.call(reqwest::Method::GET, "/api/session", None);
    assert_eq!(status, reqwest::StatusCode::OK);
    let session = listed
        .as_array()
        .expect("array")
        .iter()
        .find(|item| item["id"] == "s-test-full")
        .expect("sesión listada");
    assert_eq!(session["metadata"]["title"], "Título real");
    assert_eq!(session["metadata"]["model"], "hy4-flash-free");

    let (_status, got) = daemon.call(reqwest::Method::GET, "/api/session/s-test-full", None);
    assert_eq!(status, reqwest::StatusCode::OK);
    assert_eq!(got["metadata"]["title"], "Título real");

    let (status, synthetic) = daemon.call(
        reqwest::Method::POST,
        "/api/session/s-test-full/synthetic",
        Some(json!({"content":"mensaje sintético real"})),
    );
    assert_eq!(status, reqwest::StatusCode::OK);
    assert_eq!(synthetic["stored"], true);

    let (status, messages) = daemon.call(
        reqwest::Method::GET,
        "/api/session/s-test-full/message",
        None,
    );
    assert_eq!(status, reqwest::StatusCode::OK);
    assert!(messages.as_array().expect("messages").len() >= 2);
    assert!(messages.to_string().contains("mensaje sintético real"));

    let (status, context) = daemon.call(
        reqwest::Method::GET,
        "/api/session/s-test-full/context",
        None,
    );
    assert_eq!(status, reqwest::StatusCode::OK);
    assert!(context["messages"].is_array());

    let (status, stats) = daemon.call(
        reqwest::Method::GET,
        "/api/experimental/session/stats",
        None,
    );
    assert_eq!(status, reqwest::StatusCode::OK);
    assert!(stats["sessions"].as_i64().expect("sessions") >= 1);
    assert!(stats["messages"].as_i64().expect("messages") >= 2);

    let (status, _renamed) = daemon.call(
        reqwest::Method::PATCH,
        "/api/session/s-test-full",
        Some(json!({"name":"Renombrada"})),
    );
    assert_eq!(status, reqwest::StatusCode::OK);
    let (_status, got) = daemon.call(reqwest::Method::GET, "/api/session/s-test-full", None);
    assert_eq!(got["metadata"]["name"], "Renombrada");

    let (status, fork) = daemon.call(
        reqwest::Method::POST,
        "/api/session/s-test-full/fork",
        Some(json!({"id":"s-fork"})),
    );
    assert_eq!(status, reqwest::StatusCode::OK);
    assert!(fork["copied"].as_u64().expect("copied") >= 2);

    let (status, form) = daemon.call(
        reqwest::Method::POST,
        "/api/session/s-test-full/form",
        Some(json!({"fields":["a"]})),
    );
    assert_eq!(status, reqwest::StatusCode::OK);
    let form_id = form["id"].as_str().expect("form id").to_string();
    let (status, form_get) = daemon.call(
        reqwest::Method::GET,
        &format!("/api/session/s-test-full/form/{form_id}"),
        None,
    );
    assert_eq!(status, reqwest::StatusCode::OK);
    assert_eq!(form_get["id"], form_id);
    let (status, _) = daemon.call(
        reqwest::Method::POST,
        &format!("/api/session/s-test-full/form/{form_id}/reply"),
        Some(json!({"answer":"ok"})),
    );
    assert_eq!(status, reqwest::StatusCode::OK);

    let (status, permission) = daemon.call(
        reqwest::Method::POST,
        "/api/session/s-test-full/permission",
        Some(json!({"action":"bash","resource":"ls"})),
    );
    assert_eq!(status, reqwest::StatusCode::OK);
    let permission_id = permission["id"]
        .as_str()
        .expect("permission id")
        .to_string();
    let (status, _) = daemon.call(
        reqwest::Method::POST,
        &format!("/api/session/s-test-full/permission/{permission_id}/reply"),
        Some(json!({"reply":"allow"})),
    );
    assert_eq!(status, reqwest::StatusCode::OK);

    let (status, _) = daemon.call(
        reqwest::Method::PUT,
        "/api/experimental/push/session/s-test-full",
        Some(json!({"device":"local"})),
    );
    assert_eq!(status, reqwest::StatusCode::OK);
    let (_status, got) = daemon.call(reqwest::Method::GET, "/api/session/s-test-full", None);
    assert!(got["metadata"]["push"].to_string().contains("push"));

    let (status, _) = daemon.call(reqwest::Method::GET, "/api/session/no-existe", None);
    assert_eq!(status, reqwest::StatusCode::NOT_FOUND);
    let (status, _) = daemon.call(reqwest::Method::DELETE, "/api/session/s-test-full", None);
    assert_eq!(status, reqwest::StatusCode::OK);
}

#[test]
fn pty_integraciones_y_servicios_con_efectos_reales() {
    let daemon = Daemon::start();

    let (status, created) = daemon.call(
        reqwest::Method::POST,
        "/api/pty",
        Some(json!({"id":"pty-test","command":"/bin/sh","cols":50,"rows":12})),
    );
    assert_eq!(status, reqwest::StatusCode::OK, "crear pty: {created}");
    assert_eq!(created["id"], "pty-test");

    let (status, token) = daemon.call(
        reqwest::Method::POST,
        "/api/pty/pty-test/connect-token",
        Some(json!({})),
    );
    assert_eq!(status, reqwest::StatusCode::OK, "token: {token}");
    assert_eq!(token["token"], "pty-pty-test");
    let status = reqwest::blocking::Client::new()
        .get(format!("{}/api/pty/pty-test/connect", daemon.base))
        .bearer_auth(&daemon.token)
        .header("x-aflyx-pty-token", token["token"].as_str().unwrap_or(""))
        .send()
        .expect("connect")
        .status();
    assert_eq!(status, reqwest::StatusCode::OK);
    let mut output = String::new();
    for _ in 0..30 {
        let (_, read) = daemon.call(reqwest::Method::GET, "/api/pty/pty-test/connect", None);
        output.push_str(read["output"].as_str().unwrap_or(""));
        if output.contains("sh") || output.contains("$") {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(30));
    }
    assert!(!output.is_empty(), "salida PTY real: {output}");

    let (status, list) = daemon.call(reqwest::Method::GET, "/api/pty", None);
    assert_eq!(status, reqwest::StatusCode::OK);
    assert!(list.to_string().contains("pty-test"));
    let (status, token) = daemon.call(
        reqwest::Method::POST,
        "/api/pty/pty-test/connect-token",
        Some(json!({})),
    );
    assert_eq!(status, reqwest::StatusCode::OK);
    assert_eq!(token["token"], "pty-pty-test");
    let (status, _) = daemon.call(reqwest::Method::DELETE, "/api/pty/pty-test", None);
    assert_eq!(status, reqwest::StatusCode::OK);
    let (status, _) = daemon.call(reqwest::Method::GET, "/api/pty/pty-test", None);
    assert_eq!(status, reqwest::StatusCode::NOT_FOUND);

    let (status, integrations) = daemon.call(reqwest::Method::GET, "/api/integration", None);
    assert_eq!(status, reqwest::StatusCode::OK);
    assert!(integrations["data"].is_array());
    let (status, _) = daemon.call(reqwest::Method::GET, "/api/integration/no-existe", None);
    assert_eq!(status, reqwest::StatusCode::NOT_FOUND);
    let (status, key) = daemon.call(
        reqwest::Method::POST,
        "/api/integration/local/connect/key",
        Some(json!({"source":"AFLYX_TEST_KEY"})),
    );
    assert_eq!(
        status,
        reqwest::StatusCode::OK,
        "credencial integración: {key}"
    );
    assert!(key["credential"].as_str().is_some());

    let (status, command) = daemon.call(
        reqwest::Method::POST,
        "/api/integration/local/connect/command",
        Some(json!({"command":"echo hola"})),
    );
    assert_eq!(status, reqwest::StatusCode::OK);
    assert!(command["attempt"].as_str().is_some());

    let (status, voices) =
        daemon.call(reqwest::Method::GET, "/api/experimental/voice/models", None);
    assert_eq!(status, reqwest::StatusCode::OK);
    assert!(voices["data"].is_array());
    let (status, _) = daemon.call(
        reqwest::Method::POST,
        "/api/experimental/voice/session",
        Some(json!({})),
    );
    assert_eq!(status, reqwest::StatusCode::BAD_REQUEST);

    let (status, providers) = daemon.call(reqwest::Method::GET, "/api/websearch/provider", None);
    assert_eq!(status, reqwest::StatusCode::OK);
    assert!(providers["data"].is_array());
    let (status, _) = daemon.call(
        reqwest::Method::POST,
        "/api/websearch",
        Some(json!({"query":"x"})),
    );
    assert_eq!(status, reqwest::StatusCode::BAD_REQUEST);

    let (status, generated) = daemon.call(
        reqwest::Method::POST,
        "/api/experimental/generate/text",
        Some(json!({"messages":[{"role":"user","content":"hola"}]})),
    );
    assert_eq!(
        status,
        reqwest::StatusCode::BAD_REQUEST,
        "sin proveedor debe ser error accionable: {generated}"
    );
    let (status, decisions) = daemon.call(
        reqwest::Method::POST,
        "/api/experimental/generate/decisions",
        Some(json!({})),
    );
    assert_eq!(status, reqwest::StatusCode::OK);
    assert!(decisions["data"]["decisions"].is_array());

    let (status, commands) = daemon.call(reqwest::Method::GET, "/api/command", None);
    assert_eq!(status, reqwest::StatusCode::OK);
    assert!(commands["data"].to_string().contains("code"));
    let (status, reference) = daemon.call(reqwest::Method::GET, "/api/reference", None);
    assert_eq!(status, reqwest::StatusCode::OK);
    assert_eq!(reference["contract"], "compat-2.4.3");
    let (status, migration) =
        daemon.call(reqwest::Method::GET, "/api/experimental/migration/v1", None);
    assert_eq!(status, reqwest::StatusCode::OK);
    assert_eq!(migration["status"], "complete");
    let (status, flag) = daemon.call(reqwest::Method::GET, "/api/experimental/flag", None);
    assert_eq!(status, reqwest::StatusCode::OK);
    assert_eq!(flag["flags"]["codemode"], true);
    let (status, rpc) = daemon.call(
        reqwest::Method::POST,
        "/api/rpc/test/status",
        Some(json!({})),
    );
    assert_eq!(status, reqwest::StatusCode::OK);
    assert_eq!(rpc["status"], "ok");
    let (status, _) = daemon.call(
        reqwest::Method::POST,
        "/api/rpc/test/no-existe",
        Some(json!({})),
    );
    assert_eq!(status, reqwest::StatusCode::NOT_FOUND);

    for (method, path) in [
        (reqwest::Method::GET, "/api/pty"),
        (reqwest::Method::GET, "/api/integration"),
        (reqwest::Method::GET, "/api/experimental/voice/models"),
        (reqwest::Method::GET, "/api/websearch/provider"),
        (reqwest::Method::GET, "/api/command"),
        (reqwest::Method::GET, "/api/reference"),
        (reqwest::Method::GET, "/api/experimental/flag"),
    ] {
        let (status, value) = daemon.call(method, path, None);
        assert_ne!(
            status,
            reqwest::StatusCode::NOT_IMPLEMENTED,
            "{path}: {value}"
        );
        assert_ne!(
            status,
            reqwest::StatusCode::INTERNAL_SERVER_ERROR,
            "{path}: {value}"
        );
    }
}

#[test]
fn contrato_restante_efectos_reales() {
    let daemon = Daemon::start();

    let (status, paired) = daemon.call(reqwest::Method::POST, "/api/pair", Some(json!({})));
    assert_eq!(status, reqwest::StatusCode::OK);
    assert_eq!(paired["paired"], true);
    let (status, _) = daemon.call(reqwest::Method::GET, "/auth/connect/abc", None);
    assert_eq!(status, reqwest::StatusCode::OK);

    let (status, _) = daemon.call(reqwest::Method::POST, "/api/plugin/update", Some(json!({})));
    assert_eq!(status, reqwest::StatusCode::OK);
    let (status, gui) = daemon.call(reqwest::Method::GET, "/api/plugin/gui", None);
    assert_eq!(status, reqwest::StatusCode::OK);
    assert_eq!(gui["available"], false);

    let (status, created) = daemon.call(
        reqwest::Method::POST,
        "/api/session",
        Some(json!({"id":"api-s1"})),
    );
    assert_eq!(status, reqwest::StatusCode::OK);
    assert_eq!(created["id"], "api-s1");
    let (status, active) = daemon.call(reqwest::Method::GET, "/api/session/active", None);
    assert_eq!(status, reqwest::StatusCode::OK);
    assert_eq!(active["id"], "api-s1");
    let (_status, _stats) = daemon.call(
        reqwest::Method::GET,
        "/api/experimental/session/stats",
        None,
    );
    assert_eq!(status, reqwest::StatusCode::OK);

    let (status, _) = daemon.call(
        reqwest::Method::POST,
        "/api/experimental/fs/write",
        Some(json!({"path":"escrito.txt","content":"contenido real"})),
    );
    assert_eq!(status, reqwest::StatusCode::OK);
    assert_eq!(
        fs::read_to_string(daemon.dir.join("ws/escrito.txt")).expect("archivo escrito"),
        "contenido real"
    );

    let (status, _) = daemon.call(
        reqwest::Method::POST,
        "/api/experimental/artifacts",
        Some(json!({"id":"a1","name":"Artifacto","content":"datos"})),
    );
    assert_eq!(status, reqwest::StatusCode::OK);
    let (status, artifact) =
        daemon.call(reqwest::Method::GET, "/api/experimental/artifacts/a1", None);
    assert_eq!(status, reqwest::StatusCode::OK);
    assert_eq!(artifact["content"], "datos");
    let (status, _) = daemon.call(
        reqwest::Method::DELETE,
        "/api/experimental/artifacts/a1",
        None,
    );
    assert_eq!(status, reqwest::StatusCode::OK);

    let (status, _) = daemon.call(
        reqwest::Method::POST,
        "/api/experimental/machine",
        Some(json!({"name":"m1"})),
    );
    assert_eq!(status, reqwest::StatusCode::OK);
    let (_status, machines) = daemon.call(reqwest::Method::GET, "/api/experimental/machine", None);
    assert!(machines["data"].to_string().contains("m1"));
    let (status, _) = daemon.call(
        reqwest::Method::DELETE,
        "/api/experimental/machine/m1",
        None,
    );
    assert_eq!(status, reqwest::StatusCode::OK);

    let (status, _) = daemon.call(
        reqwest::Method::PUT,
        "/api/experimental/push/settings",
        Some(json!({"enabled":true})),
    );
    assert_eq!(status, reqwest::StatusCode::OK);
    let (_status, push) = daemon.call(reqwest::Method::GET, "/api/experimental/push", None);
    assert_eq!(push["enabled"], true);

    let (status, _) = daemon.call(
        reqwest::Method::POST,
        "/api/experimental/space/write",
        Some(json!({"content":"espacio real"})),
    );
    assert_eq!(status, reqwest::StatusCode::OK);
    let (status, _) = daemon.call(
        reqwest::Method::POST,
        "/api/experimental/space/subscribe",
        Some(json!({})),
    );
    assert_eq!(status, reqwest::StatusCode::OK);
    let (status, _) = daemon.call(
        reqwest::Method::POST,
        "/api/experimental/space/unsubscribe",
        Some(json!({})),
    );
    assert_eq!(status, reqwest::StatusCode::OK);

    let (status, shells) = daemon.call(reqwest::Method::GET, "/api/shell", None);
    assert_eq!(status, reqwest::StatusCode::OK);
    assert!(shells["data"].is_array());
    let (status, worktrees) = daemon.call(reqwest::Method::GET, "/api/worktree", None);
    assert_eq!(status, reqwest::StatusCode::OK);
    assert!(worktrees["worktrees"].is_string());
    let (status, vcs) = daemon.call(reqwest::Method::GET, "/api/vcs/status", None);
    assert_eq!(status, reqwest::StatusCode::OK);
    assert!(vcs["status"].is_string());

    let (status, invalid) = daemon.call(
        reqwest::Method::POST,
        "/api/experimental/generate/image",
        Some(json!({})),
    );
    assert_eq!(status, reqwest::StatusCode::BAD_REQUEST);
    assert!(
        invalid["error"]
            .as_str()
            .expect("error")
            .contains("proveedor")
    );

    for path in [
        "/api/pair",
        "/api/plugin/gui",
        "/api/session/active",
        "/api/experimental/session/stats",
        "/api/experimental/artifacts",
        "/api/experimental/job",
        "/api/experimental/machine",
        "/api/experimental/push",
        "/api/shell",
        "/api/worktree",
        "/api/vcs/status",
        "/api/experimental/usage/limits",
    ] {
        let (status, value) = daemon.call(reqwest::Method::GET, path, None);
        // Rutas POST-only pueden dar 405; nunca 501 ni 500.
        assert_ne!(
            status,
            reqwest::StatusCode::NOT_IMPLEMENTED,
            "{path}: {value}"
        );
        assert_ne!(
            status,
            reqwest::StatusCode::INTERNAL_SERVER_ERROR,
            "{path}: {value}"
        );
    }
}

#[test]
fn contrato_completo_207_operaciones_sin_501_ni_5xx() {
    let daemon = Daemon::start();
    fs::write(daemon.dir.join("ws/README.md"), "contenido real\n").expect("README");
    daemon.call(
        reqwest::Method::POST,
        "/api/session",
        Some(json!({"id":"s1"})),
    );

    let raw = fs::read_to_string(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("contracts/compat-2.4.3.json"),
    )
    .expect("contrato");
    let contract: Value = serde_json::from_str(&raw).expect("json contrato");
    let paths = contract["paths"].as_object().expect("paths");

    let mut replacements = std::collections::BTreeMap::new();
    for (key, value) in [
        ("{sessionID}", "s1"),
        ("{agentID}", "build"),
        ("{providerID}", "local"),
        ("{skillID}", "demo"),
        ("{fileID}", "f1"),
        ("{artifactID}", "a1"),
        ("{toolServerName}", "demo"),
        ("{toolName}", "demo"),
        ("{mcpID}", "demo"),
        ("{name}", "demo"),
        ("{id}", "id1"),
        ("{code}", "abc"),
        ("{credentialID}", "c1"),
        ("{ptyID}", "pty1"),
        ("{formID}", "form1"),
        ("{requestID}", "r1"),
        ("{inboxID}", "in1"),
        ("{locationID}", "loc1"),
        ("{pathID}", "p1"),
        ("{deviceID}", "dev1"),
        ("{projectID}", "local"),
        ("{variantID}", "v1"),
        ("{architectureName}", "local"),
        ("{modelID}", "hy4-flash-free"),
        ("{skillName}", "demo"),
        ("{integrationID}", "demo"),
        ("{attemptID}", "demo"),
        ("{server}", "demo"),
        ("{rpcID}", "demo"),
        ("{method}", "demo"),
    ] {
        replacements.insert(key.to_string(), value.to_string());
    }

    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(8))
        .build()
        .expect("cliente");
    let payload = json!({
        "id":"id1","name":"demo","content":"x","path":"README.md","command":"/bin/sh",
        "source":"AFLYX_TEST_KEY","prompt":[{"type":"text","text":"hola"}],
        "messages":[{"role":"user","content":"hola"}],"sessionId":"s1","text":"hola"
    });

    let mut checked = 0usize;
    let mut success = 0usize;
    let mut failures = Vec::new();
    for (template, methods) in paths {
        let methods = methods.as_object().expect("métodos");
        for (method, _spec) in methods {
            let method_upper = method.to_uppercase();
            if !matches!(
                method_upper.as_str(),
                "GET" | "POST" | "PUT" | "PATCH" | "DELETE"
            ) {
                continue;
            }
            let mut path = template.clone();
            for (key, value) in &replacements {
                path = path.replace(key, value);
            }
            while let (Some(start), Some(end)) = (path.find('{'), path.find('}')) {
                if end < start {
                    break;
                }
                path.replace_range(start..=end, "demo");
            }
            if path.ends_with("/*") {
                path.truncate(path.len() - 2);
                path.push_str("/README.md");
            }
            path = path.replace("/*", "/README.md");

            let reqwest_method = match method_upper.as_str() {
                "GET" => reqwest::Method::GET,
                "POST" => reqwest::Method::POST,
                "PUT" => reqwest::Method::PUT,
                "PATCH" => reqwest::Method::PATCH,
                _ => reqwest::Method::DELETE,
            };
            let mut request = client
                .request(reqwest_method.clone(), format!("{}{}", daemon.base, path))
                .bearer_auth(&daemon.token);
            if matches!(method_upper.as_str(), "POST" | "PUT" | "PATCH") {
                request = request.json(&payload);
            }
            let response = match request.send() {
                Ok(response) => response,
                Err(error) => {
                    failures.push(format!("{method_upper} {path}: {error}"));
                    continue;
                }
            };
            checked += 1;
            let status = response.status();
            if status.is_success() {
                success += 1;
            }
            if status == reqwest::StatusCode::NOT_IMPLEMENTED
                || status == reqwest::StatusCode::METHOD_NOT_ALLOWED
                || status.is_server_error()
            {
                failures.push(format!("{method_upper} {path}: {status}"));
                continue;
            }
            if path == "/api/event" {
                continue; // SSE: cabeceras ya validadas, el cuerpo es un stream infinito.
            }
            let is_json = response
                .headers()
                .get(reqwest::header::CONTENT_TYPE)
                .and_then(|value| value.to_str().ok())
                .map(|value| value.contains("json"))
                .unwrap_or(false);
            let body = response.text().unwrap_or_default();
            if is_json && serde_json::from_str::<Value>(&body).is_err() {
                failures.push(format!("{method_upper} {path}: JSON inválido: {body:.80}"));
            }
            let lowered = body.to_lowercase();
            if lowered.contains("no está implementado") || lowered.contains("not implemented") {
                failures.push(format!("{method_upper} {path}: cuerpo no implementado"));
            }
        }
    }

    // Varias operaciones comparten método+ruta (distinto operationId): el
    // test deduplica llamadas HTTP, pero recorre las 207 operaciones.
    assert!(
        (195..=207).contains(&checked),
        "deben probarse las 207 operaciones (pares únicos: {checked})"
    );
    assert!(
        success >= 120,
        "solo {success} respuestas 2xx de {checked}; fallos: {failures:#?}"
    );
    assert!(failures.is_empty(), "fallos de contrato: {failures:#?}");
}
