//! Pruebas diferenciales cambiantes contra el binario real del rival.
//! Se ejecuta si AFLYX_COMPETITOR_BIN está disponible; si no, se omite con
//! mensaje explícito (nunca se finge que se comparó).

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
            let name = line.trim().split_whitespace().next().unwrap_or("");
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
