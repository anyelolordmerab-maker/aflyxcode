//! Tests de integración: ejecutan el binario real `aflyx` como un usuario.

use serde_json::Value;
use std::{
    fs,
    path::PathBuf,
    process::{Command, Output},
    time::{SystemTime, UNIX_EPOCH},
};

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_aflyx")
}

fn temp_dir(tag: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("reloj")
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("aflyx-it-{tag}-{nanos}"));
    fs::create_dir_all(&dir).expect("crear temporal");
    dir
}

fn run(args: &[&str], config: Option<&std::path::Path>) -> Output {
    let mut command = Command::new(bin());
    command.args(args);
    if let Some(config) = config {
        command.env("AFLYX_CONFIG_DIR", config);
        command.env("AFLYX_DATA_DIR", config.join("data"));
    }
    command.output().expect("ejecutar aflyx")
}

fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).to_string()
}

#[test]
fn help_expone_la_cli_completa() {
    let output = run(&["--help"], None);
    assert!(output.status.success());
    let text = stdout(&output);
    for command in [
        "settings",
        "new",
        "port",
        "reverse",
        "diff",
        "plugins",
        "skills",
        "agent",
        "checkpoint",
        "code",
        "tui",
    ] {
        assert!(text.contains(command), "falta `{command}` en --help");
    }
}

#[test]
fn settings_por_capas_y_persistencia_reales() {
    let dir = temp_dir("settings");
    let config = dir.join("config");
    let set = run(&["settings", "set", "ui.theme", "nord"], Some(&config));
    assert!(
        set.status.success(),
        "{}",
        String::from_utf8_lossy(&set.stderr)
    );

    let settings_file = config.join("settings.toml");
    assert!(settings_file.is_file());
    let saved = fs::read_to_string(&settings_file).expect("leer settings");
    assert!(saved.contains("nord"));

    let shown = run(&["settings", "show", "--json"], Some(&config));
    assert!(shown.status.success());
    let value: Value = serde_json::from_str(&stdout(&shown)).expect("JSON de settings");
    assert_eq!(value["ui"]["theme"], "nord");
    assert_eq!(value["output"]["format"], "text");

    let invalid = run(&["settings", "set", "output.format", "yaml"], Some(&config));
    assert!(!invalid.status.success(), "formato inválido debe fallar");
    assert!(fs::read_to_string(&settings_file)
        .expect("leer settings")
        .contains("nord"));
}

#[test]
fn catalogo_opencode_zen_y_upgrade_reales() {
    let models = run(
        &["settings", "models", "--provider", "opencode", "--json"],
        None,
    );
    assert!(models.status.success());
    let value: Value = serde_json::from_str(&stdout(&models)).expect("JSON de modelos");
    let ids: Vec<&str> = value
        .as_array()
        .expect("array")
        .iter()
        .filter_map(|entry| entry["id"].as_str())
        .collect();
    assert!(ids.contains(&"hy4-flash-free"), "catálogo real: {ids:?}");

    let quota = run(
        &["settings", "quota", "--provider", "opencode", "--json"],
        None,
    );
    assert!(quota.status.success());
    let value: Value = serde_json::from_str(&stdout(&quota)).expect("JSON de quota");
    assert_eq!(value["upgrade_plan"], "Go");
    assert!(value["upgrade_url"]
        .as_str()
        .expect("url")
        .contains("opencode.ai"));
}

#[test]
fn codemode_ejecuta_programa_real_con_sandbox() {
    let output = run(
        &["code", "let n = 3 * 7; print(n); print(\"listo\");"],
        None,
    );
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(stdout(&output), "21\nlisto\n");

    let denied = run(&["code", "run_shell(\"echo x\");"], None);
    assert!(!denied.status.success());
    let stderr = String::from_utf8_lossy(&denied.stderr);
    assert!(stderr.contains("no permitido"));
}

#[test]
fn creator_mode_genera_plugin_y_skill_validos() {
    let dir = temp_dir("creator");
    let config = dir.join("config");
    let plugin = run(
        &["plugins", "new", "demo-plugin", "--transport", "mcp_stdio"],
        Some(&config),
    );
    assert!(plugin.status.success());
    let manifest = config.join("plugins/demo-plugin/plugin.toml");
    let text = fs::read_to_string(&manifest).expect("manifiesto");
    let value: toml::Value = toml::from_str(&text).expect("TOML válido");
    assert_eq!(value["id"].as_str(), Some("demo-plugin"));
    assert_eq!(value["version"].as_str(), Some("0.1.0"));

    let skill = run(&["skills", "new", "demo-skill"], Some(&config));
    assert!(skill.status.success());
    assert!(config.join("skills/demo-skill/SKILL.md").is_file());

    let list = run(&["plugins", "list"], Some(&config));
    assert!(stdout(&list).contains("demo-plugin"));
}

#[test]
fn plantillas_generan_proyecto_y_checkpoints_funcionan() {
    let dir = temp_dir("templates");
    let config = dir.join("config");
    let old = std::env::current_dir().expect("cwd");
    std::env::set_current_dir(&dir).expect("cd temporal");
    let new = run(&["new", "demo", "--template", "cli"], Some(&config));
    let created = dir.join("demo");
    assert!(
        new.status.success(),
        "{}",
        String::from_utf8_lossy(&new.stderr)
    );
    assert!(created.join("Cargo.toml").is_file());
    assert!(created.join("src/main.rs").is_file());

    let snap = run(&["checkpoint", "snapshot", "antes"], Some(&config));
    assert!(
        snap.status.success(),
        "{}",
        String::from_utf8_lossy(&snap.stderr)
    );
    assert!(stdout(&snap).contains("checkpoint:"));
    let status = run(&["checkpoint", "status"], Some(&config));
    assert!(status.status.success());
    assert!(stdout(&status).contains("checkpoints"));
    std::env::set_current_dir(old).expect("restaurar cwd");
}

#[test]
fn agentes_y_reverse_reales() {
    let dir = temp_dir("agents");
    let config = dir.join("config");
    let providers = run(&["agent", "providers"], Some(&config));
    assert!(providers.status.success());
    assert!(stdout(&providers).contains("local"));

    let reverse = run(&["reverse", bin()], Some(&config));
    assert!(
        reverse.status.success(),
        "{}",
        String::from_utf8_lossy(&reverse.stderr)
    );
    let text = stdout(&reverse);
    assert!(
        text.contains("ELF") || text.contains("PE") || text.contains("Mach-O"),
        "formato detectado: {text}"
    );
}
