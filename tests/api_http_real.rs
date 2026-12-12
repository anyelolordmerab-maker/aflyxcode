//! Test HTTP real contra `aflyxd`: arranca el binario, usa token y comprueba
//! estados persistidos, no solo códigos de respuesta.

use serde_json::{json, Value};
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
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("spawn aflyxd");

        let daemon = Self {
            child,
            base,
            dir,
            token,
        };
        daemon.wait_ready();
        daemon
    }

    fn wait_ready(&self) {
        let client = reqwest::blocking::Client::new();
        let started = Instant::now();
        while started.elapsed() < Duration::from_secs(10) {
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
        panic!("aflyxd no respondió en 10s");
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
    assert_eq!(info["operations"], 195);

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
    assert!(sessions
        .as_array()
        .expect("array")
        .iter()
        .any(|session| session["id"] == "s-http"));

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
