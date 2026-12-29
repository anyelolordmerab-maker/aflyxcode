use std::{fs, process::Command};
use tempfile::TempDir;

struct Cli {
    dir: TempDir,
}

impl Cli {
    fn new() -> Self {
        Self {
            dir: tempfile::tempdir().expect("config temporal"),
        }
    }

    fn run(&self, args: &[&str]) -> std::process::Output {
        Command::new(env!("CARGO_BIN_EXE_aflyx"))
            .args(args)
            .env("AFLYX_CONFIG_DIR", self.dir.path())
            .env_remove("AFLYX_API_TOKEN")
            .stdin(std::process::Stdio::null())
            .output()
            .expect("ejecutar aflyx")
    }

    fn ok(&self, args: &[&str]) -> String {
        let out = self.run(args);
        assert!(
            out.status.success(),
            "aflyx {args:?} falló: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8_lossy(&out.stdout).into_owned()
    }
}

#[test]
fn auth_guarda_enmascara_y_elimina_sin_mostrar_el_secreto() {
    let cli = Cli::new();
    let key = "sk-demo-1234567890abcdef1234567890";
    let saved = cli.ok(&["auth", "set", "demo", key]);
    assert!(saved.contains("demo"));
    assert!(
        !saved.contains(key),
        "el secreto no debe imprimirse: {saved}"
    );

    let list = cli.ok(&["auth", "list", "--format", "json"]);
    assert!(list.contains("provider:demo"), "{list}");
    assert!(
        !list.contains(key),
        "la lista no debe revelar el secreto: {list}"
    );
    let value: serde_json::Value = serde_json::from_str(&list).expect("json de credenciales");
    assert_eq!(value["records"][0]["key"], "provider:demo");

    let file = cli.dir.path().join("auth.json");
    assert!(file.exists(), "debe escribirse auth.json");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = fs::metadata(&file).expect("metadata").permissions().mode() & 0o777;
        assert_eq!(mode, 0o600, "auth.json debe ser privado");
    }

    let removed = cli.ok(&["auth", "remove", "demo"]);
    assert!(removed.contains("eliminadas"), "{removed}");
    let list = cli.ok(&["auth", "list"]);
    assert!(!list.contains("provider:demo"), "{list}");
}

#[test]
fn modelos_y_completions_se_generan_de_la_misma_fuente_que_el_cli() {
    let cli = Cli::new();
    let models = cli.ok(&["models", "--json"]);
    let models: serde_json::Value = serde_json::from_str(&models).expect("json de modelos");
    let models = models.as_array().expect("lista de modelos");
    assert!(!models.is_empty());
    assert!(models.iter().all(|m| m["id"].is_string()));

    for shell in ["bash", "zsh", "fish", "powershell"] {
        let script = cli.ok(&["completions", shell]);
        assert!(script.contains("aflyx"), "{shell} sin binario");
        for command in ["auth", "models", "completions", "tui", "settings"] {
            assert!(script.contains(command), "{shell} sin {command}: {script}");
        }
    }
}

#[test]
fn sin_argumentos_en_tubo_muestra_ayuda_y_la_tui_se_describe_como_interactiva() {
    let cli = Cli::new();
    let help = cli.ok(&[]);
    assert!(help.contains("Usage"), "{help}");
    let tui = cli.ok(&["tui", "--help"]);
    assert!(tui.to_lowercase().contains("interactive tui"), "{tui}");
}

#[test]
fn servicio_y_stats_con_daemon_real() {
    let cli = Cli::new();
    let config = cli.dir.path().join("aflyx.toml");
    let db = cli.dir.path().join("db.sqlite3");
    fs::write(
        &config,
        format!(
            "[server]\nbind = \"127.0.0.1:18831\"\napi_token_env = \"AFLYX_API_TOKEN\"\n[storage]\ndatabase = \"{}\"\n[automation]\n[budgets]\ndaily_usd = 10.0\n",
            db.display()
        ),
    )
    .unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_aflyx"))
        .args(["--config", config.to_str().unwrap(), "service", "start"])
        .env("AFLYX_CONFIG_DIR", cli.dir.path())
        .env(
            "AFLYX_API_TOKEN",
            "token-muy-largo-para-el-servicio-local-123456789",
        )
        .stdin(std::process::Stdio::null())
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "service start falló: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let started: serde_json::Value =
        serde_json::from_slice(&out.stdout).expect("JSON de service start");
    assert_eq!(started["started"], true);
    std::thread::sleep(std::time::Duration::from_millis(800));
    let status = Command::new(env!("CARGO_BIN_EXE_aflyx"))
        .args(["--config", config.to_str().unwrap(), "service", "status"])
        .env("AFLYX_CONFIG_DIR", cli.dir.path())
        .output()
        .unwrap();
    println!("SERVICE STATUS {}", String::from_utf8_lossy(&status.stdout));
    println!(
        "SERVICE LOGS {}",
        fs::read_to_string(cli.dir.path().join("service.log")).unwrap_or_default()
    );
    let status: serde_json::Value = serde_json::from_slice(&status.stdout).unwrap();
    assert_eq!(status["running"], true);

    let stats = Command::new(env!("CARGO_BIN_EXE_aflyx"))
        .args(["--config", config.to_str().unwrap(), "stats", "--json"])
        .env("AFLYX_CONFIG_DIR", cli.dir.path())
        .output()
        .unwrap();
    assert!(
        stats.status.success(),
        "{}",
        String::from_utf8_lossy(&stats.stderr)
    );
    let stats: serde_json::Value = serde_json::from_slice(&stats.stdout).unwrap();
    assert!(stats["sessions"].is_number());

    let stopped = Command::new(env!("CARGO_BIN_EXE_aflyx"))
        .args(["--config", config.to_str().unwrap(), "service", "stop"])
        .env("AFLYX_CONFIG_DIR", cli.dir.path())
        .output()
        .unwrap();
    let stopped: serde_json::Value = serde_json::from_slice(&stopped.stdout).unwrap();
    assert_eq!(stopped["stopped"], true);
}
