//! Pruebas reales de extensiones de producto: sesiones, conectores, voz, IM,
//! marketplace Git, worktrees y búsqueda. Los servicios externos se simulan
//! con un servidor HTTP local que verifica que la petición sale de verdad.

use serde_json::{Value, json};
use std::{
    fs,
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    path::PathBuf,
    process::{Child, Command, Stdio},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

struct Daemon {
    child: Child,
    base: String,
    dir: PathBuf,
    workspace: PathBuf,
    token: String,
}

impl Daemon {
    fn start(extra_env: &[(&str, String)]) -> Self {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let unique = NEXT.fetch_add(1, Ordering::SeqCst);
        let dir = std::env::temp_dir().join(format!("aflyx-ext-{}-{unique}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("crear dir");
        let db = dir.join("state.sqlite");
        let workspace = dir.join("ws");
        fs::create_dir_all(&workspace).expect("crear workspace");
        fs::write(
            workspace.join("nota.txt"),
            "contenido real\ncompactar contexto\n",
        )
        .expect("escribir nota");
        fs::write(workspace.join("AGENTS.md"), "reglas del proyecto\n").expect("agents");

        let listener = TcpListener::bind("127.0.0.1:0").expect("puerto libre");
        let port = listener.local_addr().expect("addr").port();
        drop(listener);
        let base = format!("http://127.0.0.1:{port}");
        let config_dir = dir.join("config");
        fs::create_dir_all(&config_dir).expect("config dir");
        let home = dir.join("home");
        fs::create_dir_all(home.join(".tool-a")).expect("tool-a");
        fs::create_dir_all(home.join(".tool-b")).expect("tool-b");
        fs::create_dir_all(home.join(".tool-c")).expect("tool-c");
        fs::create_dir_all(home.join(".tool-d")).expect("tool-d");
        fs::write(
            home.join(".tool-b/auth.json"),
            r#"{"openrouter":{"type":"api","key":"sk-or-fake-legacy-123"}}"#,
        )
        .expect("provider map");
        fs::write(
            home.join(".tool-c/auth.json"),
            r#"{"OPENAI_API_KEY":"sk-openai-fake-legacy-123","tokens":{"account_id":"acct-1"}}"#,
        )
        .expect("credential map");
        fs::write(
            home.join(".tool-c/credentials.yaml"),
            "version: 1\nrecords:\n  deepseek-account-platform/device:\n    kind: oauth\n    payload:\n      access_token: legacy-fake-token-123\n",
        )
        .expect("records yaml");
        fs::write(
            home.join(".tool-a/mcp.toml"),
            "[mcp_servers.demo]\ncommand = \"demo-mcp\"\nargs = [\"--stdio\"]\n",
        )
        .expect("toml servers");
        fs::write(
            home.join(".tool-d/servers.json"),
            r#"{"mcpServers":{"other-demo":{"command":"other-mcp","args":[]}}}"#,
        )
        .expect("json servers");
        let config = dir.join("aflyx.toml");
        let provider_from_env = extra_env
            .iter()
            .find(|(key, _)| *key == "AFLYX_TEST_PROVIDER_BASE")
            .map(|(_, value)| value.clone());
        let provider_block = provider_from_env
            .map(|base| format!("\n[[providers]]\nname = \"mock\"\nkind = \"openai_compatible\"\nbase_url = \"{base}/v1\"\napi_key_env = \"AFLYX_TEST_PROVIDER_KEY\"\nmodel = \"mock\"\npricing_mode = \"free\"\nenabled = true\n"))
            .unwrap_or_default();
        fs::write(
            &config,
            format!(
                "[server]\nbind = \"127.0.0.1:{port}\"\napi_token_env = \"AFLYX_API_TOKEN\"\n\
                 [storage]\ndatabase = \"{}\"\n\
                 [workspace]\nroot = \"{}\"\n\
                 [automation]\nmax_concurrent = 1\napproval_required = false\n\
                 [budgets]\ndaily_usd = 10.0\nper_task_usd = 1.0\n{}",
                db.display(),
                workspace.display(),
                provider_block
            ),
        )
        .expect("config");
        let token = "ext-token-123456789012345678901234567890".to_string();
        let mut command = Command::new(env!("CARGO_BIN_EXE_aflyxd"));
        command
            .args(["--config", config.to_string_lossy().as_ref(), "serve"])
            .env("AFLYX_API_TOKEN", &token)
            .env("AFLYX_API_SCOPES", "*")
            .env("AFLYX_CONFIG_DIR", &config_dir)
            .env("AFLYX_IMPORT_HOME", &home)
            .env("AFLYX_IMPORT_HOME", &home)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        for (key, value) in extra_env {
            command.env(key, value);
        }
        let child = command.spawn().expect("spawn aflyxd");
        let mut daemon = Self {
            child,
            base,
            dir,
            workspace,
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
                panic!("aflyxd terminó antes de responder: {status}");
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

    fn call(&self, method: reqwest::Method, path: &str, body: Option<Value>) -> (u16, Value) {
        let client = reqwest::blocking::Client::new();
        let mut request = client
            .request(method, format!("{}{}", self.base, path))
            .bearer_auth(&self.token);
        if let Some(body) = body {
            request = request.json(&body);
        }
        let response = request.send().expect("request");
        let status = response.status().as_u16();
        let text = response.text().expect("body");
        (
            status,
            serde_json::from_str(&text).unwrap_or(Value::String(text)),
        )
    }
}

impl Drop for Daemon {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = fs::remove_dir_all(&self.dir);
    }
}

struct Mock {
    base: String,
    requests: Arc<Mutex<Vec<String>>>,
    stop: Arc<AtomicBool>,
    handle: Option<thread::JoinHandle<()>>,
}

impl Mock {
    fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").expect("mock bind");
        listener.set_nonblocking(true).expect("nonblocking");
        let port = listener.local_addr().expect("addr").port();
        let base = format!("http://127.0.0.1:{port}");
        let requests = Arc::new(Mutex::new(Vec::new()));
        let stop = Arc::new(AtomicBool::new(false));
        let requests_for_thread = requests.clone();
        let stop_for_thread = stop.clone();
        let handle = thread::spawn(move || {
            while !stop_for_thread.load(Ordering::SeqCst) {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        let request = read_request(&mut stream);
                        requests_for_thread
                            .lock()
                            .expect("lock")
                            .push(request.clone());
                        let response = mock_response(&request);
                        let _ = stream.write_all(response.as_bytes());
                    }
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(10));
                    }
                    Err(_) => break,
                }
            }
        });
        Self {
            base,
            requests,
            stop,
            handle: Some(handle),
        }
    }

    fn requests(&self) -> Vec<String> {
        self.requests.lock().expect("lock").clone()
    }
}

impl Drop for Mock {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

fn read_request(stream: &mut TcpStream) -> String {
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .expect("timeout");
    let mut buffer = Vec::new();
    let mut chunk = [0u8; 4096];
    loop {
        match stream.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => {
                buffer.extend_from_slice(&chunk[..n]);
                if let Some(end) = find_header_end(&buffer) {
                    let header = String::from_utf8_lossy(&buffer[..end]).to_string();
                    let length = content_length(&header);
                    while buffer.len() < end + 4 + length {
                        match stream.read(&mut chunk) {
                            Ok(0) => break,
                            Ok(m) => buffer.extend_from_slice(&chunk[..m]),
                            Err(_) => break,
                        }
                    }
                    break;
                }
            }
            Err(_) => break,
        }
    }
    String::from_utf8_lossy(&buffer).to_string()
}

fn find_header_end(buffer: &[u8]) -> Option<usize> {
    buffer.windows(4).position(|w| w == b"\r\n\r\n")
}

fn content_length(header: &str) -> usize {
    for line in header.lines() {
        if let Some(value) = line.to_ascii_lowercase().strip_prefix("content-length:") {
            return value.trim().parse().unwrap_or(0);
        }
    }
    0
}

fn mock_response(request: &str) -> String {
    let first = request.lines().next().unwrap_or("");
    let (status, body) = if first.starts_with("POST /charges") {
        (200, r#"{"id":"ch-1","status":"pending"}"#.to_string())
    } else if first.starts_with("GET /charges/ch-1") {
        (200, r#"{"id":"ch-1","status":"paid"}"#.to_string())
    } else if first.starts_with("POST /bot") && first.contains("/sendMessage") {
        (200, r#"{"ok":true}"#.to_string())
    } else if first.starts_with("GET /releases/latest?channel=") {
        (200, r#"{"tag_name":"v9.9.9"}"#.to_string())
    } else if first.starts_with("POST /v2/create_invoice") {
        (
            200,
            r#"{"id":"inv-1","url":"https://pagar.test/inv-1","status":"pending"}"#.to_string(),
        )
    } else if first.starts_with("POST /v2/charge") {
        (200, r#"{"id":"ch-qvapay","status":"paid"}"#.to_string())
    } else if first.starts_with("POST /v2/balance") {
        (200, r#"{"available":100.0,"currency":"usd"}"#.to_string())
    } else if first.starts_with("POST /v1/chat/completions") {
        let content = if request.contains("\"model\":\"reference-a\"") {
            "respuesta-a"
        } else if request.contains("\"model\":\"reference-b\"") {
            "respuesta-b"
        } else if request.contains("\"model\":\"aggregator\"") {
            "agregado"
        } else {
            "respuesta mock"
        };
        (
            200,
            format!(
                r#"{{"choices":[{{"message":{{"role":"assistant","content":"{content}"}}}}],"usage":{{"prompt_tokens":1,"completion_tokens":1}}}}"#
            ),
        )
    } else if first.starts_with("POST /audio/transcriptions") {
        (200, r#"{"text":"hola desde asr"}"#.to_string())
    } else if first.starts_with("POST /audio/speech") {
        (200, "AUDIOBYTES".to_string())
    } else if first.starts_with("POST /device") {
        (
            200,
            r#"{"device_code":"dev-code","user_code":"ABCD-EFGH","verification_uri":"https://example.test/device","expires_in":600,"interval":1}"#.to_string(),
        )
    } else if first.starts_with("POST /token") {
        (
            200,
            r#"{"access_token":"oauth-demo-token-123","scope":"repo","token_type":"bearer"}"#
                .to_string(),
        )
    } else if first.starts_with("GET /repos/acme/demo/pulls?") {
        (
            200,
            r#"[{"number":1,"title":"PR de prueba","state":"open"}]"#.to_string(),
        )
    } else if first.starts_with("POST /repos/acme/demo/pulls/1/comments") {
        (200, r#"{"id":9,"body":"revisado"}"#.to_string())
    } else if first.starts_with("POST /api/experimental/space/sync") {
        (200, r#"{"proxied":true}"#.to_string())
    } else if first.starts_with("GET /user") {
        (200, r#"{"login":"octocat","id":1}"#.to_string())
    } else if first.contains("/getMe") {
        (
            200,
            r#"{"ok":true,"result":{"username":"demo_bot"}}"#.to_string(),
        )
    } else if first.contains("/sendMessage") {
        (200, r#"{"ok":true,"result":{"message_id":7}}"#.to_string())
    } else {
        (404, r#"{"error":"mock not found"}"#.to_string())
    };
    format!(
        "HTTP/1.1 {status} OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
}

fn git(cwd: &std::path::Path, args: &[&str]) {
    let status = Command::new("git")
        .args(args)
        .current_dir(cwd)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .expect("git");
    assert!(status.success(), "git {args:?} falló");
}

#[test]
fn ext_sesiones_referencias_compaccion_e_importacion() {
    let daemon = Daemon::start(&[]);
    let (status, _) = daemon.call(
        reqwest::Method::POST,
        "/api/session",
        Some(json!({"id":"s-ext"})),
    );
    assert_eq!(status, 200);

    let (status, body) = daemon.call(
        reqwest::Method::POST,
        "/api/ext/sessions/s-ext/unread",
        Some(json!({})),
    );
    assert_eq!(status, 200);
    assert_eq!(body["data"]["unread"], true);

    let (status, body) = daemon.call(
        reqwest::Method::POST,
        "/api/ext/sessions/s-ext/read",
        Some(json!({})),
    );
    assert_eq!(status, 200);
    assert_eq!(body["data"]["unread"], false);

    let (status, body) = daemon.call(
        reqwest::Method::POST,
        "/api/ext/sessions/s-ext/side",
        Some(json!({"title":"Lateral"})),
    );
    assert_eq!(status, 200);
    let side_id = body["data"]["id"].as_str().expect("side id").to_string();
    assert!(side_id.starts_with("side-s-ext-"));

    let (status, body) = daemon.call(reqwest::Method::GET, "/api/ext/sessions/s-ext/sides", None);
    assert_eq!(status, 200);
    assert_eq!(body["data"][0]["id"], side_id);

    let (status, body) = daemon.call(
        reqwest::Method::POST,
        "/api/ext/sessions/s-ext/resume",
        Some(json!({})),
    );
    assert_eq!(status, 200);
    assert_eq!(body["data"]["resumeCount"], 1);

    let (status, body) = daemon.call(
        reqwest::Method::POST,
        "/api/ext/sessions/s-ext/references",
        Some(json!({"path":"nota.txt"})),
    );
    assert_eq!(status, 200);
    assert_eq!(body["data"]["added"], 1);
    assert!(
        body["data"]["references"][0]["path"]
            .as_str()
            .unwrap()
            .ends_with("nota.txt")
    );

    let (status, body) = daemon.call(
        reqwest::Method::POST,
        "/api/ext/sessions/s-ext/compaction/preview",
        Some(json!({"messages":["uno","dos","tres","cuatro","cinco","seis"],"keepRecent":2})),
    );
    assert_eq!(status, 200);
    assert_eq!(body["data"]["keptRecent"], 2);
    assert_eq!(body["data"]["olderSummarized"], 4);
    assert_eq!(body["data"]["preview"], true);

    let (status, body) = daemon.call(
        reqwest::Method::PUT,
        "/api/ext/sessions/s-ext/reminders",
        Some(json!({"enabled":true,"afterMessages":5})),
    );
    assert_eq!(status, 200);
    assert_eq!(body["data"]["afterMessages"], 5);

    let (status, body) = daemon.call(reqwest::Method::GET, "/api/ext/sessions/s-ext/status", None);
    assert_eq!(status, 200);
    assert!(
        !body["data"]["sideConversations"]
            .as_array()
            .unwrap()
            .is_empty()
    );

    let (status, body) = daemon.call(
        reqwest::Method::POST,
        "/api/ext/sessions/import",
        Some(json!({
            "source":"deepseek",
            "conversations":[{"title":"Importada","messages":[
                {"role":"user","content":"hola"},
                {"role":"assistant","content":"qué tal"}
            ]}]
        })),
    );
    assert_eq!(status, 200);
    assert_eq!(body["data"]["imported"], 1);

    let (status, body) = daemon.call(
        reqwest::Method::GET,
        "/api/ext/sessions/s-ext/instructions",
        None,
    );
    assert_eq!(status, 200);
    assert!(
        body["data"]["sources"]
            .as_array()
            .unwrap()
            .iter()
            .any(|s| s["source"] == "agents")
    );

    // Credenciales: fichero 0600, respuesta enmascarada y sin mutar el entorno.
    let secret = "sk-fake-deepseek-1234567890";
    let (status, body) = daemon.call(
        reqwest::Method::POST,
        "/api/ext/credentials",
        Some(json!({"provider":"deepseek","key": secret})),
    );
    assert_eq!(status, 200, "{body}");
    assert!(body["data"]["hint"].as_str().unwrap().contains('…'));
    let (status, body) = daemon.call(reqwest::Method::GET, "/api/ext/credentials", None);
    assert_eq!(status, 200);
    let serialized = body.to_string();
    assert!(
        !serialized.contains(secret),
        "la API no debe devolver el secreto"
    );
    assert!(serialized.contains("sk-f…7890"));
    let auth_path = daemon.dir.join("config/auth.json");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = fs::metadata(&auth_path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600, "auth.json debe ser 0600");
    }
    let (status, body) = daemon.call(
        reqwest::Method::POST,
        "/api/ext/credentials",
        Some(json!({"provider":"deepseek","clear":true})),
    );
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["data"]["cleared"], true);

    let (status, body) = daemon.call(
        reqwest::Method::POST,
        "/api/ext/credentials/import",
        Some(json!({"sources":[
            {"name":"map-a","path":daemon.dir.join("home/.tool-b/auth.json"),"format":"provider-map"},
            {"name":"map-b","path":daemon.dir.join("home/.tool-c/auth.json"),"format":"credential-map"},
            {"name":"map-c","path":daemon.dir.join("home/.tool-c/credentials.yaml"),"format":"records-yaml"}
        ]})),
    );
    assert_eq!(status, 200, "{body}");
    let imported = body["data"]["imported"].as_array().unwrap();
    assert!(imported.iter().any(|v| v["source"] == "map-a"));
    assert!(imported.iter().any(|v| v["source"] == "map-b"));
    assert!(imported.iter().any(|v| v["source"] == "map-c"));
}

#[test]
fn ext_voz_oauth_im_y_conectores_alcanzan_servicios_reales() {
    let mock = Mock::start();
    let daemon = Daemon::start(&[
        (
            "AFLYX_ASR_URL",
            format!("{}/audio/transcriptions", mock.base),
        ),
        ("DEEPSEEK_API_KEY", "test-key".into()),
    ]);

    let audio = base64("hola");
    let (status, body) = daemon.call(
        reqwest::Method::POST,
        "/api/ext/voice/transcribe",
        Some(json!({"audio_base64": audio, "mime":"audio/wav", "language":"es"})),
    );
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["data"]["text"], "hola desde asr");

    let (status, body) = daemon.call(
        reqwest::Method::POST,
        "/api/ext/connectors",
        Some(json!({"name":"github","kind":"cli","url":"https://api.github.com"})),
    );
    assert_eq!(status, 200, "{body}");

    let (status, body) = daemon.call(
        reqwest::Method::POST,
        "/api/ext/connectors/github/auth",
        Some(json!({
            "method":"token",
            "token":"ghp_test_token",
            "userInfoUrl": format!("{}/user", mock.base)
        })),
    );
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["data"]["account"]["status"], "active");
    assert_eq!(body["data"]["account"]["user"]["login"], "octocat");

    let (status, body) = daemon.call(
        reqwest::Method::POST,
        "/api/ext/connectors/import",
        Some(json!({"sources":[
            {"name":"cfg-a","path":daemon.dir.join("home/.tool-a/mcp.toml"),"format":"toml-servers"},
            {"name":"cfg-b","path":daemon.dir.join("home/.tool-d/servers.json"),"format":"json-servers"}
        ]})),
    );
    assert_eq!(status, 200, "{body}");
    let imported = body["data"]["imported"].as_array().unwrap();
    assert!(imported.iter().any(|v| v == "demo"));
    assert!(imported.iter().any(|v| v == "other-demo"));

    let (status, body) = daemon.call(
        reqwest::Method::POST,
        "/api/ext/im/bots",
        Some(json!({
            "name":"demo",
            "platform":"telegram",
            "token":"TOKEN123",
            "baseUrl": mock.base
        })),
    );
    assert_eq!(status, 200, "{body}");

    let (status, body) = daemon.call(
        reqwest::Method::POST,
        "/api/ext/im/send",
        Some(json!({
            "bot":"demo","chatId":"42","text":"hola im","token":"TOKEN123"
        })),
    );
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["data"]["delivered"], true);

    let requests = mock.requests();
    let text = requests.join("\n");
    assert!(
        text.contains("authorization: Bearer test-key")
            || text.contains("Authorization: Bearer test-key")
    );
    assert!(text.contains("POST /audio/transcriptions"));
    assert!(text.contains("GET /user"));
    assert!(text.contains("/getMe"));
    assert!(text.contains("/sendMessage"));
    assert!(text.contains("hola im"));
}

#[test]
fn ext_marketplace_worktree_patch_y_busqueda() {
    let daemon = Daemon::start(&[]);
    git(&daemon.workspace, &["init", "-q"]);
    git(
        &daemon.workspace,
        &["config", "user.email", "test@example.com"],
    );
    git(&daemon.workspace, &["config", "user.name", "Test"]);
    git(&daemon.workspace, &["add", "."]);
    git(&daemon.workspace, &["commit", "-q", "-m", "inicial"]);

    let plugin_repo = daemon.dir.join("plugin-repo");
    fs::create_dir_all(&plugin_repo).expect("plugin repo");
    fs::write(
        plugin_repo.join("plugin.toml"),
        "id = \"demo-plugin\"\nversion = \"1.0.0\"\ndescription = \"demo\"\n",
    )
    .expect("manifest");
    git(&plugin_repo, &["init", "-q"]);
    git(&plugin_repo, &["config", "user.email", "test@example.com"]);
    git(&plugin_repo, &["config", "user.name", "Test"]);
    git(&plugin_repo, &["add", "."]);
    git(&plugin_repo, &["commit", "-q", "-m", "plugin"]);

    let (status, body) = daemon.call(
        reqwest::Method::POST,
        "/api/ext/marketplace/sources",
        Some(json!({"name":"local","url": plugin_repo.to_string_lossy()})),
    );
    assert_eq!(status, 200, "{body}");

    let (status, body) = daemon.call(
        reqwest::Method::POST,
        "/api/ext/marketplace/install",
        Some(json!({"source":"local","plugin":"demo-plugin"})),
    );
    assert_eq!(status, 200, "{body}");
    assert!(
        daemon
            .workspace
            .join(".aflyx/plugins/demo-plugin/plugin.toml")
            .exists()
    );

    let (status, body) = daemon.call(
        reqwest::Method::POST,
        "/api/ext/worktrees",
        Some(json!({"name":"wt","branch":"wt","base":"HEAD"})),
    );
    assert_eq!(status, 200, "{body}");
    let wt_path = daemon.dir.join(".aflyx-worktrees/wt");
    fs::write(wt_path.join("cambio.txt"), "cambio real\n").expect("cambio worktree");
    let (status, body) = daemon.call(
        reqwest::Method::POST,
        "/api/ext/worktrees/wt/stage",
        Some(json!({})),
    );
    assert_eq!(status, 200, "{body}");
    let (status, body) = daemon.call(
        reqwest::Method::POST,
        "/api/ext/worktrees/wt/commit",
        Some(json!({"message":"cambio wt"})),
    );
    assert_eq!(status, 200, "{body}");
    let (status, body) = daemon.call(reqwest::Method::GET, "/api/ext/worktrees", None);
    assert_eq!(status, 200);
    assert!(
        body["data"]
            .as_array()
            .unwrap()
            .iter()
            .any(|w| w["worktree"].as_str().unwrap_or("").contains("wt"))
    );

    let patch = "diff --git a/nuevo.txt b/nuevo.txt\nnew file mode 100644\n--- /dev/null\n+++ b/nuevo.txt\n@@ -0,0 +1 @@\n+hola patch\n";
    let (status, body) = daemon.call(
        reqwest::Method::POST,
        "/api/ext/tools/apply-patch",
        Some(json!({"patch": patch})),
    );
    assert_eq!(status, 200, "{body}");
    assert!(daemon.workspace.join("nuevo.txt").exists());

    let (status, body) = daemon.call(
        reqwest::Method::POST,
        "/api/ext/fs/write-bytes",
        Some(json!({"path":"bytes.bin","base64": base64("contenido binario")})),
    );
    assert_eq!(status, 200, "{body}");
    assert_eq!(
        fs::read(daemon.workspace.join("bytes.bin")).unwrap(),
        b"contenido binario"
    );

    let (status, body) = daemon.call(reqwest::Method::GET, "/api/ext/search?q=cpt", None);
    assert_eq!(status, 200);
    assert!(
        body["data"]["results"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["path"].as_str().unwrap_or("").contains("nota.txt"))
    );

    let (status, body) = daemon.call(reqwest::Method::GET, "/api/ext/fs/glob?pattern=*.txt", None);
    assert_eq!(status, 200);
    assert!(
        body["data"]["files"]
            .as_array()
            .unwrap()
            .iter()
            .any(|f| f.as_str().unwrap_or("").ends_with("nota.txt"))
    );
}

fn base64(value: &str) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let bytes = value.as_bytes();
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let b = [
            chunk[0],
            *chunk.get(1).unwrap_or(&0),
            *chunk.get(2).unwrap_or(&0),
        ];
        out.push(TABLE[(b[0] >> 2) as usize] as char);
        out.push(TABLE[(((b[0] & 0b11) << 4) | (b[1] >> 4)) as usize] as char);
        out.push(if chunk.len() > 1 {
            TABLE[(((b[1] & 0b1111) << 2) | (b[2] >> 6)) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[(b[2] & 0b111111) as usize] as char
        } else {
            '='
        });
    }
    out
}

#[test]
fn ext_archivo_timeline_agentes_automatizacion_modelos() {
    let daemon = Daemon::start(&[]);
    for id in ["s-a", "s-b"] {
        daemon.call(
            reqwest::Method::POST,
            "/api/session",
            Some(json!({"id": id})),
        );
    }
    let (status, body) = daemon.call(
        reqwest::Method::POST,
        "/api/ext/sessions/archive-all",
        Some(json!({})),
    );
    assert_eq!(status, 200, "{body}");
    assert!(body["data"]["archived"].as_u64().unwrap() >= 2);
    let (status, body) = daemon.call(reqwest::Method::GET, "/api/ext/sessions/s-a/status", None);
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["data"]["archived"], true);

    let (status, body) = daemon.call(reqwest::Method::GET, "/api/ext/sessions/s-a/timeline", None);
    assert_eq!(status, 200, "{body}");
    assert!(body["data"]["nodes"].is_array());
    assert!(body["data"]["progress"]["ratio"].is_number());

    let (status, body) = daemon.call(reqwest::Method::GET, "/api/ext/agents", None);
    assert_eq!(status, 200, "{body}");
    assert!(body["data"]["agents"].is_array());

    let (status, body) = daemon.call(
        reqwest::Method::POST,
        "/api/ext/agents/build/message",
        Some(json!({"sessionID":"s-b","text":"mensaje cruzado"})),
    );
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["data"]["delivered"], true);
    let (status, body) = daemon.call(
        reqwest::Method::POST,
        "/api/ext/agents/build/message",
        Some(json!({"sessionID":"no-existe","text":"x"})),
    );
    assert_eq!(status, 404, "{body}");

    let (status, body) = daemon.call(
        reqwest::Method::POST,
        "/api/ext/automations/a1/observations",
        Some(json!({"text":"observación real"})),
    );
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["data"]["observations"][0]["text"], "observación real");
    let (status, body) = daemon.call(
        reqwest::Method::GET,
        "/api/ext/automations/recommendations",
        None,
    );
    assert_eq!(status, 200, "{body}");
    assert!(body["data"]["items"].is_array());

    let (status, body) = daemon.call(
        reqwest::Method::PUT,
        "/api/ext/settings/models",
        Some(json!({"order":["b","a"]})),
    );
    assert_eq!(status, 200, "{body}");
    let (status, body) = daemon.call(reqwest::Method::GET, "/api/ext/settings/models", None);
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["data"]["order"][0], "b");
}

#[test]
fn ext_oauth_remoto_tts_revision_y_cloud() {
    let mock = Mock::start();
    let daemon = Daemon::start(&[
        ("AFLYX_TTS_URL", format!("{}/audio/speech", mock.base)),
        ("DEEPSEEK_API_KEY", "test-key".into()),
        ("AFLYX_GITHUB_API", mock.base.clone()),
        ("GITHUB_TOKEN", "ghp_mock_review".into()),
        ("AFLYX_CLOUD_BASE", mock.base.clone()),
        ("AFLYX_CLOUD_TOKEN", "cloud-token".into()),
    ]);
    git(&daemon.workspace, &["init", "-q"]);
    git(
        &daemon.workspace,
        &[
            "remote",
            "add",
            "origin",
            "https://github.com/acme/demo.git",
        ],
    );

    daemon.call(
        reqwest::Method::POST,
        "/api/ext/connectors",
        Some(json!({"name":"demo","kind":"cli","url":"https://example.test"})),
    );
    let (status, body) = daemon.call(
        reqwest::Method::POST,
        "/api/ext/connectors/demo/auth",
        Some(json!({
            "method":"device",
            "provider":"demo",
            "clientId":"demo-client",
            "deviceAuthorizationUrl": format!("{}/device", mock.base),
            "tokenUrl": format!("{}/token", mock.base),
            "scopes":"repo"
        })),
    );
    assert_eq!(status, 200, "{body}");
    let attempt = body["data"]["attemptID"]
        .as_str()
        .expect("attempt")
        .to_string();
    assert_eq!(body["data"]["userCode"], "ABCD-EFGH");
    let (status, body) = daemon.call(
        reqwest::Method::POST,
        &format!("/api/ext/oauth/{attempt}/complete"),
        Some(json!({})),
    );
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["data"]["status"], "complete");

    let (status, body) = daemon.call(reqwest::Method::GET, "/api/ext/credentials", None);
    assert_eq!(status, 200, "{body}");
    assert!(
        body["data"]["records"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["key"] == "connector:demo")
    );

    let (status, body) = daemon.call(
        reqwest::Method::POST,
        "/api/ext/remote/pair",
        Some(json!({"name":"móvil","ttlSeconds":120})),
    );
    assert_eq!(status, 200, "{body}");
    let device = body["data"]["device"]["id"].as_str().unwrap().to_string();
    assert!(
        body["data"]["loginUrl"]
            .as_str()
            .unwrap()
            .contains("/ext/pair")
    );
    let (status, body) = daemon.call(reqwest::Method::GET, "/api/ext/remote", None);
    assert_eq!(status, 200);
    assert!(
        body["data"]["devices"]
            .as_array()
            .unwrap()
            .iter()
            .any(|d| d["id"] == device)
    );
    let (status, body) = daemon.call(
        reqwest::Method::DELETE,
        &format!("/api/ext/remote/devices/{device}"),
        None,
    );
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["data"]["revoked"], device);

    let (status, body) = daemon.call(
        reqwest::Method::POST,
        "/api/ext/voice/speech",
        Some(json!({"text":"hola voz","voice":"alloy"})),
    );
    assert_eq!(status, 200, "{body}");
    assert!(body["data"]["bytes"].as_u64().unwrap() > 0);

    let (status, body) = daemon.call(reqwest::Method::GET, "/api/ext/code-review/prs", None);
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["data"][0]["number"], 1);
    let (status, body) = daemon.call(
        reqwest::Method::POST,
        "/api/ext/code-review/prs/1/comments",
        Some(json!({"body":"revisado"})),
    );
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["data"]["id"], 9);

    let (status, body) = daemon.call(
        reqwest::Method::POST,
        "/api/experimental/space/sync",
        Some(json!({})),
    );
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["proxied"], true);

    let text = mock.requests().join("\n");
    assert!(text.contains("POST /device"));
    assert!(text.contains("POST /token"));
    assert!(text.contains("grant_type=urn%3Aietf%3Aparams%3Aoauth%3Agrant-type%3Adevice_code"));
    assert!(text.contains("POST /audio/speech"));
    assert!(text.contains("GET /repos/acme/demo/pulls"));
    assert!(text.contains("POST /repos/acme/demo/pulls/1/comments"));
    assert!(text.contains("POST /api/experimental/space/sync"));
}

#[test]
fn ext_worktree_restore_cambios_grep_y_borrado() {
    let daemon = Daemon::start(&[]);
    git(&daemon.workspace, &["init", "-q"]);
    git(
        &daemon.workspace,
        &["config", "user.email", "test@example.com"],
    );
    git(&daemon.workspace, &["config", "user.name", "Test"]);
    git(&daemon.workspace, &["add", "."]);
    git(&daemon.workspace, &["commit", "-q", "-m", "inicial"]);

    let (status, body) = daemon.call(
        reqwest::Method::POST,
        "/api/ext/worktrees",
        Some(json!({"name":"wt2","branch":"wt2","base":"HEAD"})),
    );
    assert_eq!(status, 200, "{body}");
    let wt = daemon.dir.join(".aflyx-worktrees/wt2");
    fs::write(wt.join("nota.txt"), "cambiado\n").expect("modificar");
    daemon.call(
        reqwest::Method::POST,
        "/api/ext/worktrees/wt2/stage",
        Some(json!({})),
    );
    let (status, body) = daemon.call(
        reqwest::Method::POST,
        "/api/ext/worktrees/wt2/restore",
        Some(json!({})),
    );
    assert_eq!(status, 400, "restore sin confirm debe fallar: {body}");
    let (status, body) = daemon.call(
        reqwest::Method::POST,
        "/api/ext/worktrees/wt2/restore",
        Some(json!({"confirm":true})),
    );
    assert_eq!(status, 200, "{body}");
    assert_eq!(
        fs::read_to_string(wt.join("nota.txt")).unwrap(),
        "contenido real\ncompactar contexto\n"
    );

    fs::write(wt.join("nota.txt"), "segundo cambio\n").expect("modificar 2");
    daemon.call(
        reqwest::Method::POST,
        "/api/ext/worktrees/wt2/stage",
        Some(json!({})),
    );
    let (status, body) = daemon.call(
        reqwest::Method::POST,
        "/api/ext/worktrees/wt2/commit",
        Some(json!({"message":"commit wt2"})),
    );
    assert_eq!(status, 200, "{body}");
    let (status, body) = daemon.call(reqwest::Method::GET, "/api/ext/changes", None);
    assert_eq!(status, 200, "{body}");
    assert!(body["data"]["branches"].is_array());
    let (status, body) = daemon.call(reqwest::Method::DELETE, "/api/ext/worktrees/wt2", None);
    assert_eq!(status, 200, "{body}");
    let (status, body) = daemon.call(reqwest::Method::GET, "/api/ext/worktrees", None);
    assert_eq!(status, 200);
    assert!(
        !body["data"]
            .as_array()
            .unwrap()
            .iter()
            .any(|w| w["worktree"].as_str().unwrap_or("").contains("wt2"))
    );

    let (status, body) = daemon.call(
        reqwest::Method::GET,
        "/api/ext/fs/grep?pattern=compactar",
        None,
    );
    assert_eq!(status, 200, "{body}");
    assert!(!body["data"]["matches"].as_array().unwrap().is_empty());
}

#[test]
fn ext_cierre_bloque_c_modos_y_oauth_mcp() {
    let mock = Mock::start();
    let daemon = Daemon::start(&[
        ("AFLYX_TEST_PROVIDER_BASE", mock.base.clone()),
        ("AFLYX_TEST_PROVIDER_KEY", "test-key".into()),
    ]);

    let (status, body) = daemon.call(
        reqwest::Method::POST,
        "/api/ext/agents/team",
        Some(json!({
            "text":"haz un plan",
            "specialists":["storage","api"],
            "synthesizer":"lead"
        })),
    );
    assert_eq!(status, 200, "{body}");
    assert!(
        body["data"]["content"]
            .as_str()
            .unwrap()
            .contains("respuesta mock")
    );
    assert_eq!(body["data"]["specialists"].as_array().unwrap().len(), 2);

    let (status, body) = daemon.call(
        reqwest::Method::POST,
        "/api/ext/agents/arena",
        Some(json!({
            "text":"resuelve",
            "contestants":["A","B"],
            "judge":"juez"
        })),
    );
    assert_eq!(status, 200, "{body}");
    assert!(
        body["data"]["content"]
            .as_str()
            .unwrap()
            .contains("respuesta mock")
    );

    let (status, body) = daemon.call(
        reqwest::Method::POST,
        "/api/ext/goals",
        Some(json!({"text":"completa objetivo","maxRounds":1})),
    );
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["data"]["rounds"], 1);

    let (status, body) = daemon.call(
        reqwest::Method::POST,
        "/api/ext/workflows/author",
        Some(json!({"text":"```json\n{\"name\":\"saludo\",\"description\":\"Saluda\",\"trigger\":{\"type\":\"manual\"},\"max_runtime_seconds\":30,\"actions\":[{\"kind\":\"process\",\"program\":\"echo\",\"args\":[\"hola\"],\"cwd\":\".\"}]}\n```"})),
    );
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["data"]["name"], "saludo");
    let (status, body) = daemon.call(
        reqwest::Method::POST,
        "/api/ext/workflows/author",
        Some(json!({"text":"{\"name\":\"malo\",\"description\":\"x\",\"trigger\":{\"type\":\"manual\"},\"max_runtime_seconds\":9999,\"actions\":[]}"})),
    );
    assert_eq!(status, 400, "workflow inválido debe rechazarse: {body}");

    let oauth = mock.base.trim_start_matches("http://").to_string();
    let (status, body) = daemon.call(
        reqwest::Method::POST,
        "/api/ext/mcp/oauth/start",
        Some(json!({
            "server":"remoto",
            "authorizationEndpoint": format!("http://{oauth}/authorize"),
            "tokenEndpoint": format!("http://{oauth}/token"),
            "clientId":"cid",
            "redirectUri":"http://127.0.0.1/callback",
            "scope":"mcp.read"
        })),
    );
    assert_eq!(status, 200, "{body}");
    let url = body["data"]["authorizationUrl"].as_str().unwrap();
    assert!(url.contains("code_challenge_method=S256"));
    let state = body["data"]["state"].as_str().unwrap().to_string();
    let (status, body) = daemon.call(
        reqwest::Method::POST,
        "/api/ext/mcp/oauth/complete",
        Some(
            json!({"server":"remoto","state":"estado-malvado","code":"abc","configHash":"hash-1"}),
        ),
    );
    assert_eq!(status, 400, "state malvado debe rechazarse: {body}");
    let (status, body) = daemon.call(
        reqwest::Method::POST,
        "/api/ext/mcp/oauth/complete",
        Some(json!({"server":"remoto","state":state,"code":"abc","configHash":"hash-1"})),
    );
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["data"]["trusted"], true);
    let (status, body) = daemon.call(
        reqwest::Method::GET,
        "/api/ext/mcp/trust/check?server=remoto&hash=hash-1",
        None,
    );
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["data"]["trusted"], true);
    let (status, body) = daemon.call(reqwest::Method::DELETE, "/api/ext/mcp/trust/remoto", None);
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["data"]["revoked"], true);
    std::env::remove_var("AFLYX_TEST_PROVIDER_KEY");
}

#[test]
fn ext_auto_skill_con_propuesta_y_confirmacion() {
    let daemon = Daemon::start(&[]);
    daemon.call(
        reqwest::Method::POST,
        "/api/session",
        Some(json!({"id":"s-skill"})),
    );
    let (msg_status, msg_body) = daemon.call(
        reqwest::Method::POST,
        "/api/session/s-skill/message",
        Some(json!({
            "role":"user",
            "content":"shell: listar archivos\nshell: ver logs\nread: abrir nota\n",
            "text":"shell: listar archivos\nshell: ver logs\nread: abrir nota\n"
        })),
    );
    println!("POSTMSG {msg_status} {msg_body}");
    let (_, messages) = daemon.call(reqwest::Method::GET, "/api/session/s-skill/message", None);
    println!("MENSAJES {messages}");
    let (status, body) = daemon.call(
        reqwest::Method::POST,
        "/api/ext/skills/learn",
        Some(json!({"sessionID":"s-skill","confirm":false})),
    );
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["data"]["written"], false);
    assert_eq!(body["data"]["tools"][0][0], "shell");
    let (status, body) = daemon.call(
        reqwest::Method::POST,
        "/api/ext/skills/learn",
        Some(json!({"sessionID":"s-skill","confirm":true})),
    );
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["data"]["written"], true);
    let path = body["data"]["path"].as_str().unwrap();
    let content = fs::read_to_string(path).expect("SKILL.md escrita");
    assert!(content.contains("shell"));
    assert!(content.contains("Herramientas observadas"));
}

#[test]
fn ext_bloques_defh_con_efectos_reales() {
    let mock = Mock::start();
    let daemon = Daemon::start(&[
        ("AFLYX_TEST_PROVIDER_BASE", mock.base.clone()),
        ("AFLYX_WEBHOOK_SECRET", "clave-webhook".into()),
        ("AFLYX_CHANNEL_BASE", mock.base.clone()),
        ("AFLYX_TEST_PROVIDER_KEY", "test-key".into()),
    ]);
    daemon.call(
        reqwest::Method::POST,
        "/api/session",
        Some(json!({"id":"s-defh"})),
    );
    daemon.call(
        reqwest::Method::POST,
        "/api/session/s-defh/message",
        Some(json!({"role":"user","content":"hola"})),
    );
    fs::write(daemon.dir.join("ws/AGENTS.md"), "base\n").unwrap();
    fs::create_dir_all(daemon.dir.join("ws/.aflyx")).unwrap();
    fs::write(daemon.dir.join("ws/.aflyx/context.md"), "propio\n").unwrap();

    let (status, saved) = daemon.call(
        reqwest::Method::POST,
        "/v1/memory",
        Some(json!({
            "scope":"user","scope_id":"*","kind":"preference",
            "content":"preferir respuestas cortas","source":"user","confidence":0.9,
            "user_consented":true
        })),
    );
    assert_eq!(status, 201, "{saved}");
    let (status, found) = daemon.call(
        reqwest::Method::POST,
        "/v1/memory/search",
        Some(json!({"scope":"user","scope_id":"*","query":"respuestas"})),
    );
    assert_eq!(status, 200, "{found}");
    assert!(found.to_string().contains("preferir respuestas cortas"));
    let (status, profile) = daemon.call(
        reqwest::Method::GET,
        "/api/ext/memory/profile?scope=user&scopeId=*",
        None,
    );
    assert_eq!(status, 200, "{profile}");
    assert!(
        !profile["data"]["preferences"]
            .as_array()
            .unwrap()
            .is_empty()
    );

    let (status, context) = daemon.call(
        reqwest::Method::GET,
        "/api/ext/context/files?budget=1000",
        None,
    );
    assert_eq!(status, 200, "{context}");
    assert_eq!(context["data"]["layers"].as_array().unwrap().len(), 2);
    let (status, metrics) = daemon.call(reqwest::Method::GET, "/api/ext/metrics/insights", None);
    assert_eq!(status, 200, "{metrics}");
    assert!(metrics["data"]["messages"].as_u64().unwrap() >= 1);

    let (status, _page) = daemon.call(reqwest::Method::GET, "/dashboard", None);
    assert_eq!(status, 200);
    let (status, info) = daemon.call(
        reqwest::Method::GET,
        &format!("/dashboard/ws?token={}", daemon.token),
        None,
    );
    assert_eq!(status, 200, "{info}");
    assert!(info["url"].as_str().unwrap().starts_with("ws://"));
    let (status, chat) = daemon.call(
        reqwest::Method::POST,
        "/v1/chat/completions",
        Some(json!({
            "model":"mock",
            "messages":[{"role":"user","content":"hola"}]
        })),
    );
    assert_eq!(status, 200, "{chat}");
    assert_eq!(chat["object"], "chat.completion");
    assert_eq!(chat["choices"][0]["message"]["content"], "respuesta mock");
    assert_eq!(chat["choices"][0]["finish_reason"], "stop");

    let body = json!({"event":"webhook"});
    use hmac::Mac;
    let mut mac =
        <hmac::Hmac<sha2::Sha256> as hmac::digest::KeyInit>::new_from_slice(b"clave-webhook")
            .unwrap();
    mac.update(&serde_json::to_vec(&body).unwrap());
    let signature = format!("sha256={}", hex::encode(mac.finalize().into_bytes()));
    let url = format!("/api/ext/webhooks/github?signature={signature}");
    let (status, accepted) = daemon.call(reqwest::Method::POST, &url, Some(body));
    assert_eq!(status, 200, "{accepted}");
    assert_eq!(accepted["data"]["accepted"], true);
    let (status, rejected) = daemon.call(
        reqwest::Method::POST,
        "/api/ext/webhooks/github?signature=sha256=00",
        Some(json!({"event":"malvado"})),
    );
    assert_eq!(status, 401, "{rejected}");

    let (status, sent) = daemon.call(
        reqwest::Method::POST,
        "/api/ext/channels/telegram/send",
        Some(json!({"text":"hola canal","token":"tok"})),
    );
    assert_eq!(status, 200, "{sent}");
    assert_eq!(sent["data"]["ok"], true);
    let (status, backend) = daemon.call(
        reqwest::Method::GET,
        "/api/ext/backends/docker?command=echo%20hola",
        None,
    );
    assert_eq!(status, 200, "{backend}");
    assert_eq!(backend["data"]["program"], "docker");
    let (status, update) = daemon.call(
        reqwest::Method::GET,
        &format!("/api/ext/updater/check?base={}&channel=stable", mock.base),
        None,
    );
    assert_eq!(status, 200, "{update}");
    assert_eq!(update["data"]["latest"], "v9.9.9");

    let text = mock.requests().join("\n");
    assert!(text.contains("POST /bottok/sendMessage"));
    assert!(text.contains("GET /releases/latest?channel=stable"));
}

#[test]
fn ext_bloque_g_facturacion_licencias_y_marketplace() {
    let mock = Mock::start();
    use ed25519_dalek::SigningKey;
    let mut rng = rand::rngs::OsRng;
    let signing = SigningKey::generate(&mut rng);
    let license_seed = hex::encode(signing.to_bytes());
    let license_public = hex::encode(signing.verifying_key().to_bytes());
    let daemon = Daemon::start(&[
        ("AFLYX_BILLING_BASE", mock.base.clone()),
        ("AFLYX_QVAPAY_BASE", mock.base.clone()),
        ("AFLYX_QVAPAY_APP_ID", "app-1".into()),
        ("AFLYX_QVAPAY_APP_SECRET", "sec-1".into()),
        ("AFLYX_QVAPAY_WEBHOOK_SECRET", "webhook-secret".into()),
        ("AFLYX_LICENSE_KEY", license_seed.clone()),
        ("AFLYX_LICENSE_PUBLIC_KEY", license_public.clone()),
    ]);
    let (status, charge) = daemon.call(
        reqwest::Method::POST,
        "/api/ext/billing/charge",
        Some(json!({"amountCents":500,"currency":"usd"})),
    );
    assert_eq!(status, 200, "{charge}");
    assert_eq!(charge["data"]["id"], "ch-1");
    let (status, paid) = daemon.call(reqwest::Method::GET, "/api/ext/billing/charge/ch-1", None);
    assert_eq!(status, 200, "{paid}");
    assert_eq!(paid["data"]["status"], "paid");
    let (status, bad) = daemon.call(
        reqwest::Method::POST,
        "/api/ext/billing/charge",
        Some(json!({"amountCents":0,"currency":"usd"})),
    );
    assert_eq!(status, 400, "{bad}");

    let draft = json!({
        "holder":"demo","tier":"pro","expires_at":9_999_999_999i64,
        "features":["skills"],"signature":""
    });
    let (status, signed) =
        daemon.call(reqwest::Method::POST, "/api/ext/licenses/sign", Some(draft));
    assert_eq!(status, 200, "{signed}");
    let license = signed["data"].clone();
    let (status, verified) = daemon.call(
        reqwest::Method::POST,
        "/api/ext/licenses/verify",
        Some(serde_json::to_value(&license).unwrap()),
    );
    assert_eq!(status, 200, "{verified}");
    assert_eq!(verified["data"]["valid"], true);
    let tampered = json!({
        "holder":"demo","tier":"enterprise","expires_at":9_999_999_999i64,
        "features":["skills"],"signature":license["signature"].clone()
    });
    let (status, rejected) = daemon.call(
        reqwest::Method::POST,
        "/api/ext/licenses/verify",
        Some(serde_json::to_value(tampered).unwrap()),
    );
    assert_eq!(status, 200, "{rejected}");
    assert_eq!(rejected["data"]["valid"], false);

    let (status, fee) = daemon.call(
        reqwest::Method::POST,
        "/api/ext/marketplace/commission",
        Some(json!({"grossCents":1000,"rateBps":1500})),
    );
    assert_eq!(status, 200, "{fee}");
    assert_eq!(fee["data"]["commission_cents"], 150);
    let (status, trust) = daemon.call(
        reqwest::Method::GET,
        "/api/ext/marketplace/trust?downloads=1200&signed=1",
        None,
    );
    assert_eq!(status, 200, "{trust}");
    assert_eq!(trust["data"]["tier"], "verified");

    let text = mock.requests().join("\n");
    assert!(text.contains("POST /charges"));
    assert!(text.contains("GET /charges/ch-1"));
}

#[test]
fn ext_moa_y_qvapay_exacto_con_servidor_real() {
    let mock = Mock::start();
    let daemon = Daemon::start(&[
        ("AFLYX_TEST_PROVIDER_BASE", mock.base.clone()),
        ("AFLYX_TEST_PROVIDER_KEY", "test-key".into()),
        ("AFLYX_QVAPAY_BASE", mock.base.clone()),
        ("AFLYX_QVAPAY_APP_ID", "app-1".into()),
        ("AFLYX_QVAPAY_APP_SECRET", "sec-1".into()),
        ("AFLYX_QVAPAY_WEBHOOK_SECRET", "webhook-secret".into()),
    ]);

    let preset = json!({
        "text": "resume el proyecto",
        "models": [
            {"provider":"mock","model":"reference-a","weight":1.0},
            {"provider":"mock","model":"reference-b","weight":1.0}
        ],
        "aggregator": {"provider":"mock","model":"aggregator","weight":1.0},
        "max_reference_calls": 5
    });
    let (status, moa) = daemon.call(reqwest::Method::POST, "/api/ext/agents/moa", Some(preset));
    assert_eq!(status, 200, "{moa}");
    assert_eq!(moa["data"]["content"], "agregado");
    assert_eq!(moa["data"]["models"].as_array().unwrap().len(), 2);
    assert_eq!(moa["data"]["aggregator"], "aggregator");

    let (status, inv) = daemon.call(
        reqwest::Method::POST,
        "/api/ext/billing/invoice",
        Some(json!({
            "amount":12.5,
            "description":"plan pro",
            "callbackUrl":"https://callback.test/hook",
            "remoteId":"user-1"
        })),
    );
    assert_eq!(status, 200, "{inv}");
    assert_eq!(inv["data"]["url"], "https://pagar.test/inv-1");

    let (status, charge) = daemon.call(
        reqwest::Method::POST,
        "/api/ext/billing/qvapay/charge",
        Some(json!({
            "authSecret":"auth-1","amount":12.5,"currency":"usd",
            "remoteId":"user-1","orderId":"order-1","description":"plan",
            "callbackUrl":"https://callback.test/hook","idempotencyKey":"idem-1"
        })),
    );
    assert_eq!(status, 200, "{charge}");
    assert_eq!(charge["data"]["id"], "ch-qvapay");
    let (status, balance) = daemon.call(reqwest::Method::GET, "/api/ext/billing/balance", None);
    assert_eq!(status, 200, "{balance}");
    assert_eq!(balance["data"]["available"], 100.0);

    let raw = br#"{"id":"tx-1","status":"paid"}"#;
    use hmac::Mac;
    let mut mac =
        <hmac::Hmac<sha2::Sha256> as hmac::digest::KeyInit>::new_from_slice(b"webhook-secret")
            .unwrap();
    mac.update(raw);
    let token = hex::encode(mac.finalize().into_bytes());
    use base64::Engine;
    let data_b64 = base64::engine::general_purpose::STANDARD.encode(raw);
    let (status, callback) = daemon.call(
        reqwest::Method::POST,
        "/api/ext/billing/callback",
        Some(json!({"data":data_b64,"token":token})),
    );
    assert_eq!(status, 200, "{callback}");
    assert_eq!(callback["data"]["data"]["status"], "paid");
    let (status, bad) = daemon.call(
        reqwest::Method::POST,
        "/api/ext/billing/callback",
        Some(json!({"data":data_b64,"token":"malvado"})),
    );
    assert_eq!(status, 400, "{bad}");

    let text = mock.requests().join("\n");
    assert!(text.contains("POST /v2/create_invoice"));
    assert!(text.contains("POST /v2/charge"));
    assert!(text.contains("POST /v2/balance"));
}
