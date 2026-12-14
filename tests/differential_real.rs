//! Pruebas diferenciales cambiantes contra el binario real del rival.
//! Se ejecuta si AFLYX_COMPETITOR_BIN está disponible; si no, se omite con
//! mensaje explícito (nunca se finge que se comparó).

#[path = "../crates/aflyx/src/api_contract_generated.rs"]
mod contract;

use std::{collections::BTreeSet, process::Command};

fn competitor() -> Option<String> {
    std::env::var("AFLYX_COMPETITOR_BIN").ok().or_else(|| {
        let default = "/data/data/com.termux/files/home/opencode-243-isolated/bin/opencode-243";
        std::path::Path::new(default)
            .is_file()
            .then(|| default.to_string())
    })
}

fn flags(text: &str) -> BTreeSet<String> {
    text.lines()
        .flat_map(|line| line.split_whitespace())
        .filter(|word| word.starts_with("--") || word.starts_with('-') && word.len() == 2)
        .filter(|word| !word.ends_with(','))
        .map(|word| word.trim_matches(',').to_string())
        .collect()
}

fn output(binary: &str, args: &[&str]) -> String {
    let out = Command::new(binary)
        .args(args)
        .env_remove("AFLYX_API_TOKEN")
        .output()
        .expect("ejecutar binario");
    format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

#[test]
fn interfaz_cli_cubre_las_banderas_reales_del_rival() {
    let Some(competitor) = competitor() else {
        eprintln!("OMITIDO: AFLYX_COMPETITOR_BIN no disponible");
        return;
    };
    let ours = env!("CARGO_BIN_EXE_aflyx");
    let rival_help = output(&competitor, &["--help"]);
    let our_help = output(ours, &["--help"]);
    let rival_flags = flags(&rival_help);
    let our_flags = flags(&our_help);
    for flag in [
        "--auto",
        "--continue",
        "--session",
        "--prompt",
        "--standalone",
        "--server",
        "--wizard",
        "--completions",
        "--log-level",
        "--print-logs",
    ] {
        assert!(
            our_flags.contains(flag),
            "falta {flag} en aflyx --help; banderas: {our_flags:?}"
        );
    }
    let rival_subcommands = [
        "run", "models", "stats", "auth", "session", "service", "mcp", "plugin", "serve", "acp",
    ];
    for subcommand in rival_subcommands {
        assert!(
            our_help.contains(subcommand),
            "falta subcomando {subcommand} en la ayuda de aflyx"
        );
    }
    let _rival_run = output(&competitor, &["run", "--help"]);
    let our_run = output(ours, &["run", "--help"]);
    for flag in [
        "--continue",
        "--session",
        "--fork",
        "--worktree",
        "--model",
        "--agent",
        "--format",
        "--file",
        "--title",
        "--thinking",
        "--auto",
    ] {
        assert!(
            flags(&our_run).contains(flag),
            "falta {flag} en aflyx run --help; banderas: {:?}",
            flags(&our_run)
        );
    }
    for subcommand in [
        "upgrade",
        "uninstall",
        "acp",
        "api",
        "debug",
        "auth",
        "mcp",
        "plugin",
        "models",
        "stats",
        "mini",
        "run",
        "session",
        "service",
        "reload",
        "machine",
        "pair",
        "serve",
    ] {
        let rival_sub = flags(&output(&competitor, &[subcommand, "--help"]));
        let our_sub = flags(&output(ours, &[subcommand, "--help"]));
        for flag in rival_sub.iter().filter(|flag| *flag != "--help") {
            assert!(
                our_sub.contains(flag),
                "falta {flag} en aflyx {subcommand} --help; banderas: {our_sub:?}"
            );
        }
    }
    eprintln!(
        "DIFERENCIAL seed=cli-help rival_flags={} our_flags={}",
        rival_flags.len(),
        our_flags.len()
    );
}

#[test]
fn todos_los_subcomandos_del_rival_existen_en_aflyx() {
    let Some(competitor) = competitor() else {
        eprintln!("OMITIDO: AFLYX_COMPETITOR_BIN no disponible");
        return;
    };
    let ours = env!("CARGO_BIN_EXE_aflyx");
    let rival_help = output(&competitor, &["--help"]);
    let mut in_subs = false;
    let mut subcommands = Vec::new();
    for line in rival_help.lines() {
        if line.trim().starts_with("SUBCOMMANDS") {
            in_subs = true;
            continue;
        }
        if in_subs {
            let name = line.split_whitespace().next().unwrap_or("");
            if name.is_empty() {
                if !subcommands.is_empty() {
                    break;
                }
                continue;
            }
            if name.chars().all(|c| c.is_ascii_lowercase() || c == '-')
                && !subcommands.contains(&name.to_string())
            {
                subcommands.push(name.to_string());
            }
        }
    }
    assert!(
        subcommands.len() >= 15,
        "parseo de subcomandos: {subcommands:?}"
    );
    for sub in &subcommands {
        let out = Command::new(ours)
            .args([sub, "--help"])
            .stdin(std::process::Stdio::null())
            .output()
            .expect("ejecutar aflyx");
        assert!(
            out.status.success(),
            "aflyx {sub} --help debe salir 0: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        let text = String::from_utf8_lossy(&out.stdout);
        assert!(
            text.contains("Usage"),
            "aflyx {sub} --help sin Usage: {text:.200}"
        );
    }
    eprintln!("DIFERENCIAL seed=subcommands count={}", subcommands.len());
}

fn free_port() -> u16 {
    std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}

#[test]
fn api_real_coincide_en_forma_con_aflyx() {
    let Some(competitor) = competitor() else {
        eprintln!("OMITIDO: AFLYX_COMPETITOR_BIN no disponible");
        return;
    };
    let rival_port = free_port();
    let mut rival = Command::new(&competitor)
        .args([
            "serve",
            "--port",
            &rival_port.to_string(),
            "--hostname",
            "127.0.0.1",
        ])
        .env("OPENCODE_SERVER_PASSWORD", "testpass123")
        .env("HOME", std::env::var("HOME").unwrap_or_default())
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .expect("rival serve");
    let own_port = free_port();
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("config")).unwrap();
    std::fs::create_dir_all(dir.path().join("workspace")).unwrap();
    let config = dir.path().join("aflyx.toml");
    std::fs::write(
        &config,
        format!(
            "[server]\nbind = \"127.0.0.1:{own_port}\"\napi_token_env = \"AFLYX_API_TOKEN\"\n[storage]\ndatabase = \"{}\"\n[automation]\n[budgets]\ndaily_usd = 10.0\n",
            dir.path().join("db.sqlite3").display()
        ),
    )
    .unwrap();
    let mut own = Command::new(env!("CARGO_BIN_EXE_aflyxd"))
        .args(["--config", config.to_str().unwrap(), "serve"])
        .env("AFLYX_API_TOKEN", "token-diferencial-12345678901234567890")
        .env("HOME", dir.path())
        .env("AFLYX_API_SCOPES", "*")
        .env("AFLYX_CONFIG_DIR", dir.path().join("config"))
        .env("AFLYX_WORKSPACE", dir.path().join("workspace"))
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .expect("aflyxd serve");

    let client = reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(3))
        .build()
        .unwrap();
    let wait_ok = |base: &str,
                   auth: std::sync::Arc<
        dyn Fn(reqwest::blocking::RequestBuilder) -> reqwest::blocking::RequestBuilder
            + Send
            + Sync,
    >| {
        let started = std::time::Instant::now();
        while started.elapsed() < std::time::Duration::from_secs(120) {
            let req = client.get(format!("{base}/api/global/health"));
            if auth(req)
                .send()
                .map(|r| r.status().is_success())
                .unwrap_or(false)
            {
                return true;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        false
    };
    let rival_base = format!("http://127.0.0.1:{rival_port}");
    let own_base = format!("http://127.0.0.1:{own_port}");
    let rival_ok = wait_ok(
        &rival_base,
        std::sync::Arc::new(|req: reqwest::blocking::RequestBuilder| {
            req.basic_auth("opencode", Some("testpass123"))
        }),
    );
    let own_ok = wait_ok(
        &own_base,
        std::sync::Arc::new(|req: reqwest::blocking::RequestBuilder| {
            req.bearer_auth("token-diferencial-12345678901234567890")
        }),
    );
    assert!(rival_ok, "el rival no respondió en /api/global/health");
    assert!(own_ok, "aflyxd no respondió en /api/global/health");

    for path in ["/api/session", "/api/config", "/api/provider", "/api/agent"] {
        let rival_resp = client
            .get(format!("{rival_base}{path}"))
            .basic_auth("opencode", Some("testpass123"))
            .send()
            .expect("rival GET");
        let own_resp = client
            .get(format!("{own_base}{path}"))
            .bearer_auth("token-diferencial-12345678901234567890")
            .send()
            .expect("aflyx GET");
        assert_eq!(
            rival_resp.status().is_success(),
            own_resp.status().is_success(),
            "{path}: rival {} vs aflyx {}",
            rival_resp.status(),
            own_resp.status()
        );
        if rival_resp.status().is_success() && own_resp.status().is_success() {
            let rival_keys: std::collections::BTreeSet<String> = rival_resp
                .json::<serde_json::Value>()
                .unwrap_or(serde_json::Value::Null)
                .as_object()
                .map(|o| o.keys().cloned().collect())
                .unwrap_or_default();
            let own_keys: std::collections::BTreeSet<String> = own_resp
                .json::<serde_json::Value>()
                .unwrap_or(serde_json::Value::Null)
                .as_object()
                .map(|o| o.keys().cloned().collect())
                .unwrap_or_default();
            assert_eq!(
                rival_keys, own_keys,
                "{path}: claves rival {rival_keys:?} vs aflyx {own_keys:?} seed=api-forma"
            );
        }
    }
    let _ = rival.kill();
    let _ = rival.wait();
    let _ = own.kill();
    let _ = own.wait();
}

fn fill(template: &str) -> String {
    let mut result = String::new();
    let mut rest = template;
    while let Some(start) = rest.find('{') {
        result.push_str(&rest[..start]);
        let tail = &rest[start + 1..];
        if let Some(end) = tail.find('}') {
            result.push_str("test");
            rest = &tail[end + 1..];
        } else {
            result.push('{');
            rest = tail;
        }
    }
    result.push_str(rest);
    result
}

#[test]
fn api_207_operaciones_coinciden_en_forma_con_el_rival() {
    let Some(competitor) = competitor() else {
        eprintln!("OMITIDO: AFLYX_COMPETITOR_BIN no disponible");
        return;
    };
    let rival_port = free_port();
    let mut rival = Command::new(&competitor)
        .args([
            "serve",
            "--port",
            &rival_port.to_string(),
            "--hostname",
            "127.0.0.1",
        ])
        .env("OPENCODE_SERVER_PASSWORD", "testpass123")
        .env("HOME", std::env::var("HOME").unwrap_or_default())
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .expect("rival serve");
    let own_port = free_port();
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("config")).unwrap();
    std::fs::create_dir_all(dir.path().join("workspace")).unwrap();
    let config = dir.path().join("aflyx.toml");
    std::fs::write(
        &config,
        format!(
            "[server]\nbind = \"127.0.0.1:{own_port}\"\napi_token_env = \"AFLYX_API_TOKEN\"\n[storage]\ndatabase = \"{}\"\n[automation]\n[budgets]\ndaily_usd = 10.0\n",
            dir.path().join("db.sqlite3").display()
        ),
    )
    .unwrap();
    let mut own = Command::new(env!("CARGO_BIN_EXE_aflyxd"))
        .args(["--config", config.to_str().unwrap(), "serve"])
        .env("AFLYX_API_TOKEN", "token-diferencial-12345678901234567890")
        .env("HOME", dir.path())
        .env("AFLYX_API_SCOPES", "*")
        .env("AFLYX_CONFIG_DIR", dir.path().join("config"))
        .env("AFLYX_WORKSPACE", dir.path().join("workspace"))
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .expect("aflyxd serve");

    let client = reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(4))
        .build()
        .unwrap();
    let wait_ok = |base: &str,
                   auth: std::sync::Arc<
        dyn Fn(reqwest::blocking::RequestBuilder) -> reqwest::blocking::RequestBuilder
            + Send
            + Sync,
    >| {
        let started = std::time::Instant::now();
        while started.elapsed() < std::time::Duration::from_secs(120) {
            // El rival usa /api/global/health; AflyxCode, /api/info.
            for path in ["/api/global/health", "/api/info"] {
                if auth(client.get(format!("{base}{path}")))
                    .send()
                    .map(|r| r.status().is_success())
                    .unwrap_or(false)
                {
                    return true;
                }
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        false
    };
    let rival_base = format!("http://127.0.0.1:{rival_port}");
    let own_base = format!("http://127.0.0.1:{own_port}");
    assert!(wait_ok(
        &rival_base,
        std::sync::Arc::new(|req: reqwest::blocking::RequestBuilder| {
            req.basic_auth("opencode", Some("testpass123"))
        })
    ));
    assert!(wait_ok(
        &own_base,
        std::sync::Arc::new(|req: reqwest::blocking::RequestBuilder| {
            req.bearer_auth("token-diferencial-12345678901234567890")
        })
    ));

    // Operaciones añadidas después de la 2.4.3 instalada: el rival local no
    // las tiene; se exige que AflyxCode responda sin 501/5xx.
    const NUEVAS_246: &[&str] = &[
        "experimental.automation.run",
        "experimental.blob.content",
        "experimental.blob.create",
        "experimental.blob.list",
        "experimental.blob.remove",
        "experimental.blob.update",
        "experimental.machine.file.list",
        "experimental.machine.file.read",
        "experimental.machine.file.ticket",
        "experimental.machine.update",
        "experimental.session.contextRaw",
        "experimental.session.contextUsage",
    ];
    let mut mismatches = Vec::new();
    for (method, template, operation) in contract::OPERATIONS.iter() {
        let path = fill(template);
        let parsed = match method.parse::<reqwest::Method>() {
            Ok(parsed) => parsed,
            Err(error) => {
                mismatches.push(format!("{operation}: método inválido {method}: {error}"));
                continue;
            }
        };
        let build = |base: &str| {
            let builder = client.request(parsed.clone(), format!("{base}{path}"));
            if matches!(parsed, reqwest::Method::GET | reqwest::Method::HEAD) {
                builder
            } else {
                builder.json(&serde_json::json!({}))
            }
        };
        let rival_resp = build(&rival_base)
            .basic_auth("opencode", Some("testpass123"))
            .send();
        let own_resp = build(&own_base)
            .bearer_auth("token-diferencial-12345678901234567890")
            .send();
        let (Ok(rival_resp), Ok(own_resp)) = (rival_resp, own_resp) else {
            mismatches.push(format!("{operation} ({method} {path}): timeout de red"));
            continue;
        };
        let rival_status = rival_resp.status();
        let own_status = own_resp.status();
        let rival_success = rival_status.is_success();
        let own_success = own_status.is_success();
        if NUEVAS_246.contains(operation) {
            if !own_success || own_status.is_server_error() {
                mismatches.push(format!(
                    "{operation} ({method} {path}): {own_status} (nueva en 2.4.6)"
                ));
            }
            continue;
        }
        if rival_success != own_success {
            mismatches.push(format!(
                "{operation} ({method} {path}): estado rival {} vs aflyx {}",
                rival_resp.status(),
                own_resp.status()
            ));
            continue;
        }
        if rival_success {
            let rival_keys: BTreeSet<String> = rival_resp
                .json::<serde_json::Value>()
                .unwrap_or(serde_json::Value::Null)
                .as_object()
                .map(|object| object.keys().cloned().collect())
                .unwrap_or_default();
            let own_keys: BTreeSet<String> = own_resp
                .json::<serde_json::Value>()
                .unwrap_or(serde_json::Value::Null)
                .as_object()
                .map(|object| object.keys().cloned().collect())
                .unwrap_or_default();
            if rival_keys != own_keys {
                mismatches.push(format!(
                    "{operation} ({method} {path}): claves rival {rival_keys:?} vs aflyx {own_keys:?}"
                ));
            }
        }
    }
    let _ = rival.kill();
    let _ = rival.wait();
    let _ = own.kill();
    let _ = own.wait();
    assert!(
        mismatches.is_empty(),
        "{} de 207 operaciones difieren (primeras 15): {:#?}",
        mismatches.len(),
        mismatches.iter().take(15).collect::<Vec<_>>()
    );
}

#[test]
fn api_207_sin_501_ni_5xx() {
    let port = free_port();
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("config")).unwrap();
    std::fs::create_dir_all(dir.path().join("workspace")).unwrap();
    let config = dir.path().join("aflyx.toml");
    std::fs::write(
        &config,
        format!(
            "[server]\nbind = \"127.0.0.1:{port}\"\napi_token_env = \"AFLYX_API_TOKEN\"\n[storage]\ndatabase = \"{}\"\n[automation]\n[budgets]\ndaily_usd = 10.0\n",
            dir.path().join("db.sqlite3").display()
        ),
    )
    .unwrap();
    let mut server = Command::new(env!("CARGO_BIN_EXE_aflyxd"))
        .args(["--config", config.to_str().unwrap(), "serve"])
        .env(
            "AFLYX_API_TOKEN",
            "token-207-123456789012345678901234567890",
        )
        .env("HOME", dir.path())
        .env("AFLYX_API_SCOPES", "*")
        .env("AFLYX_CONFIG_DIR", dir.path().join("config"))
        .env("AFLYX_WORKSPACE", dir.path().join("workspace"))
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .expect("aflyxd serve");
    let client = reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(4))
        .build()
        .unwrap();
    let base = format!("http://127.0.0.1:{port}");
    let started = std::time::Instant::now();
    while started.elapsed() < std::time::Duration::from_secs(120) {
        if let Ok(Some(status)) = server.try_wait() {
            panic!("aflyxd terminó antes de responder: {status}");
        }
        if client
            .get(format!("{base}/api/info"))
            .bearer_auth("token-207-123456789012345678901234567890")
            .send()
            .map(|r| r.status().is_success())
            .unwrap_or(false)
        {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    assert!(
        client
            .get(format!("{base}/api/info"))
            .bearer_auth("token-207-123456789012345678901234567890")
            .send()
            .map(|r| r.status().is_success())
            .unwrap_or(false),
        "aflyxd no respondió en /api/info (token o config inválidos)"
    );
    let mut bad = Vec::new();
    for (method, template, operation) in contract::OPERATIONS.iter() {
        let path = fill(template);
        let Ok(parsed) = method.parse::<reqwest::Method>() else {
            bad.push(format!("{operation}: método inválido"));
            continue;
        };
        let builder = client.request(parsed.clone(), format!("{base}{path}"));
        let builder = if matches!(parsed, reqwest::Method::GET | reqwest::Method::HEAD) {
            builder
        } else {
            builder.json(&serde_json::json!({}))
        };
        match builder
            .bearer_auth("token-207-123456789012345678901234567890")
            .send()
        {
            Ok(response) => {
                let status = response.status();
                if status.is_server_error() || status == reqwest::StatusCode::NOT_IMPLEMENTED {
                    bad.push(format!("{operation} ({method} {path}): {status}"));
                }
            }
            Err(error) => bad.push(format!("{operation} ({method} {path}): {error}")),
        }
    }
    let _ = server.kill();
    let _ = server.wait();
    assert!(
        bad.is_empty(),
        "operaciones con 501/5xx o error de red: {:#?}",
        bad.iter().take(20).collect::<Vec<_>>()
    );
}
