//! Prompt buffer lógico: disparadores `/` y `@`, búsqueda difusa con
//! frecencia, rangos `@archivo:12-40`, resolución confinada y expansión de
//! menciones a adjuntos de texto para el modelo.
//!
//! Comportamiento de referencia (OpenCode 2.4.3 instalado): el disparador es
//! `@` en límite de token; el popup mezcla archivos, directorios, agentes y
//! skills; al seleccionar se inserta la mención y al enviar el contenido se
//! adjunta (aquí se expande, porque nuestro contrato de chat es texto).

use std::{
    collections::{BTreeMap, HashMap},
    fs,
    path::{Component, Path, PathBuf},
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TriggerKind {
    Slash,
    Mention,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Trigger {
    pub kind: TriggerKind,
    pub start: usize,
    pub end: usize,
    pub query: String,
}

/// Encuentra el disparador activo al final de `input`.
/// `/` solo al inicio; `@` en límite de token (inicio o tras espacio).
pub fn current_trigger(input: &str) -> Option<Trigger> {
    current_trigger_at(input, input.len())
}

pub fn current_trigger_at(input: &str, cursor: usize) -> Option<Trigger> {
    let cursor = cursor.min(input.len());
    let text = &input[..cursor];
    let bytes = text.as_bytes();
    let mut i = bytes.len();
    while i > 0 {
        i -= 1;
        let ch = bytes[i] as char;
        if ch.is_whitespace() {
            return None;
        }
        if ch == '@' && (i == 0 || (bytes[i - 1] as char).is_whitespace()) {
            return Some(Trigger {
                kind: TriggerKind::Mention,
                start: i,
                end: cursor,
                query: text[i + 1..].to_string(),
            });
        }
        if ch == '/' && i == 0 {
            return Some(Trigger {
                kind: TriggerKind::Slash,
                start: 0,
                end: cursor,
                query: text[1..].to_string(),
            });
        }
    }
    None
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Candidate {
    pub insert: String,
    pub label: String,
    pub kind: &'static str,
    pub score: i64,
}

pub fn fuzzy_score(query: &str, candidate: &str) -> Option<i64> {
    if query.is_empty() {
        return Some(0);
    }
    let q = query.to_lowercase();
    let c = candidate.to_lowercase();
    if c == q {
        return Some(1000);
    }
    if let Some(pos) = c.find(&q) {
        return Some(800 - pos as i64);
    }
    if c.starts_with(&q) {
        return Some(900);
    }
    // Subsecuencia.
    let mut qi = q.chars().peekable();
    for ch in c.chars() {
        if qi.peek() == Some(&ch) {
            qi.next();
        }
    }
    if qi.next().is_none() {
        Some(100)
    } else {
        None
    }
}

pub fn rank(
    query: &str,
    mut items: Vec<(String, &'static str)>,
    frecency: &BTreeMap<String, u64>,
) -> Vec<Candidate> {
    let mut out: Vec<Candidate> = items
        .drain(..)
        .filter_map(|(label, kind)| {
            let score = fuzzy_score(query, &label)?
                + frecency.get(&label).copied().unwrap_or(0).min(50) as i64;
            Some(Candidate {
                insert: label.clone(),
                label,
                kind,
                score,
            })
        })
        .collect();
    out.sort_by(|a, b| b.score.cmp(&a.score).then_with(|| a.label.cmp(&b.label)));
    out
}

#[allow(dead_code)]
const SKIP_DIRS: &[&str] = &[".git", "target", "node_modules"];

#[allow(dead_code)]
fn walk(root: &Path, dir: &Path, depth: usize, out: &mut Vec<(String, &'static str)>) {
    if depth > 6 || out.len() > 4000 {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut entries: Vec<_> = entries.flatten().collect();
    entries.sort_by_key(|e| e.file_name());
    for entry in entries {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        if SKIP_DIRS.contains(&name.as_str()) {
            continue;
        }
        let rel = path
            .strip_prefix(root)
            .unwrap_or(&path)
            .display()
            .to_string()
            .replace('\\', "/");
        let is_dir = path.is_dir();
        out.push((rel.clone(), if is_dir { "directory" } else { "file" }));
        if is_dir {
            walk(root, &path, depth + 1, out);
        }
    }
}

#[allow(dead_code)]
pub fn file_candidates(root: &Path) -> Vec<(String, &'static str)> {
    let mut out = Vec::new();
    walk(root, root, 0, &mut out);
    out
}

pub fn parse_range(spec: &str) -> (String, Option<(u32, u32)>) {
    if let Some((path, tail)) = spec.rsplit_once(':') {
        if !tail.is_empty() && tail.chars().all(|c| c.is_ascii_digit() || c == '-') {
            let mut parts = tail.split('-');
            let start: u32 = parts.next().unwrap_or("0").parse().unwrap_or(0);
            let end: u32 = parts.next().and_then(|v| v.parse().ok()).unwrap_or(start);
            if parts.next().is_none() && start >= 1 {
                return (path.to_string(), Some((start, end)));
            }
        }
    }
    (spec.to_string(), None)
}

fn confine(root: &Path, rel: &str) -> anyhow::Result<PathBuf> {
    let path = Path::new(rel);
    if path.is_absolute() {
        anyhow::bail!("ruta absoluta rechazada: {rel}");
    }
    let mut target = root.to_path_buf();
    for component in path.components() {
        match component {
            Component::Normal(part) => target.push(part),
            Component::CurDir => {}
            _ => anyhow::bail!("componente no permitido en {rel}"),
        }
    }
    let root = root
        .canonicalize()
        .map_err(|error| anyhow::anyhow!("workspace inválido: {error}"))?;
    let target = target
        .canonicalize()
        .map_err(|error| anyhow::anyhow!("no existe {rel}: {error}"))?;
    if !target.starts_with(&root) {
        anyhow::bail!("ruta fuera del workspace: {rel}");
    }
    Ok(target)
}

pub fn resolve_file(root: &Path, spec: &str) -> anyhow::Result<String> {
    let (rel, range) = parse_range(spec);
    let path = confine(root, &rel)?;
    if path.is_dir() {
        let mut names = Vec::new();
        for entry in fs::read_dir(&path)?.flatten() {
            names.push(entry.file_name().to_string_lossy().to_string());
        }
        names.sort();
        return Ok(format!("{rel}/\n{}", names.join("\n")));
    }
    let bytes = fs::read(&path)?;
    if bytes.contains(&0) {
        anyhow::bail!("archivo binario: {rel}");
    }
    let text = String::from_utf8_lossy(&bytes);
    let lines: Vec<&str> = text.lines().collect();
    let (start, end) = match range {
        Some((start, end)) => {
            if end < start || start as usize > lines.len() || end as usize > lines.len() {
                anyhow::bail!(
                    "rango inválido {start}-{end} para {rel} ({} líneas)",
                    lines.len()
                );
            }
            (start as usize - 1, end as usize)
        }
        None => (0, lines.len()),
    };
    let mut out = String::new();
    for (index, line) in lines[start..end].iter().enumerate() {
        out.push_str(&format!("{:05}| {line}\n", start + index + 1));
        if out.len() > 20_000 {
            out.push_str("(truncado)\n");
            break;
        }
    }
    Ok(out)
}

pub fn parse_slash(text: &str) -> (String, String) {
    let trimmed = text.trim();
    let mut parts = trimmed.splitn(2, char::is_whitespace);
    let name = parts.next().unwrap_or("").to_string();
    let args = parts.next().unwrap_or("").trim().to_string();
    (name, args)
}

#[allow(dead_code)]
pub fn known_commands() -> &'static [&'static str] {
    KNOWN_COMMANDS
}

#[allow(dead_code)]
const KNOWN_COMMANDS: &[&str] = &[
    "/help",
    "/settings",
    "/models",
    "/agents",
    "/provider",
    "/model",
    "/btw",
    "/chat.undo",
    "/redo",
    "/editor",
    "/queue",
    "/terminal",
    "/terminal.new",
    "/terminal.next",
    "/terminal.replay",
    "/terminal.export",
    "/image",
    "/images",
    "/rewind",
    "/thinking",
    "/effort",
    "/variants",
    "/continue",
    "/resume",
    "/sessions",
    "/open",
    "/project",
    "/projects",
    "/pair",
    "/web",
    "/connect",
    "/update",
    "/compact",
    "/theme",
    "/themes",
    "/journey",
    "/cost",
    "/metrics",
    "/stats",
    "/status",
    "/diff",
    "/session.save",
    "/doctor",
    "/debug",
    "/audit",
    "/cd",
    "/goal",
    "/spec",
    "/learn",
    "/mcp-config",
    "/mcps",
    "/loop",
    "/arena",
    "/team",
    "/sidebar",
    "/checkpoint",
    "/undo",
    "/worktree",
    "/worktrees",
    "/share",
    "/copy",
    "/export",
    "/new",
    "/clear",
    "/fork",
    "/init",
    "/rename",
    "/reload",
    "/review",
    "/plugin",
    "/plugins",
    "/skill",
    "/skills",
    "/code",
    "/lsp",
    "/port",
    "/reverse",
    "/quit",
    "/exit",
    "/q",
    "/providers",
];

pub fn canonical_command(name: &str) -> Option<&'static str> {
    Some(match name {
        "/exit" | "/q" => "/quit",
        "/providers" => "/provider",
        "/themes" => "/theme",
        "/worktrees" => "/worktree",
        "/stats" | "/status" => "/metrics",
        "/skills" => "/skill-list",
        "/plugins" => "/plugin-list",
        "/mcps" => "/mcp-config",
        "/web" | "/connect" => "/pair",
        "/copy" | "/export" => "/share",
        "/debug" | "/audit" | "/cd" => "/doctor",
        "/update" => "/update-dialog",
        "/speak" => "/speak",
        "/speed" => "/speed",
        "/clear" | "/fork" => "/new",
        "/init" | "/rename" | "/reload" => "/session.save",
        "/review" => "/diff",
        "/team" => "/arena",
        "/spec" => "/goal",
        "/continue" | "/resume" | "/sessions" | "/open" | "/project" | "/projects" => {
            "/sessions-list"
        }
        "/effort" | "/variants" => "/variant-cycle",
        "/variant" => "/variant-dialog",
        "/experiments" => "/experiments",
        "/grep" => "/search-dialog",
        "/session-search" => "/session-search",
        "/git" => "/git-panel",
        "/problems" => "/problems-dialog",
        "/workspace" => "/workspace-dialog",
        "/debug-mode" => "/debug-mode",
        "/upsell" => "/upsell-dialog",
        "/marketplace" => "/marketplace-dialog",
        "/hooks" => "/hooks-dialog",
        "/keybinds" => "/keybinds-dialog",
        "/skill-trust" => "/skill-trust",
        "/mcp-add" => "/mcp-add-dialog",
        "/animations" => "/toggle-animations",
        "/diffwrap" => "/toggle-diffwrap",
        "/paste-summary" => "/toggle-paste-summary",
        "/file-context" => "/toggle-file-context",
        "/grouping" => "/toggle-grouping",
        "/verbosity" => "/verbosity",
        "/voice" => "/voice",
        "/changes" => "/changes-dialog",
        "/instructions" => "/instructions-dialog",
        other if KNOWN_COMMANDS.contains(&other) => KNOWN_COMMANDS
            .iter()
            .copied()
            .find(|known| *known == other)
            .unwrap(),
        _ => return None,
    })
}

#[allow(dead_code)]
pub fn command_takes_args(name: &str) -> bool {
    matches!(
        name,
        "/btw"
            | "/cd"
            | "/continue"
            | "/copy"
            | "/export"
            | "/fork"
            | "/goal"
            | "/image"
            | "/init"
            | "/learn"
            | "/loop"
            | "/open"
            | "/project"
            | "/rename"
            | "/resume"
            | "/review"
            | "/spec"
            | "/team"
            | "/terminal.export"
            | "/terminal.replay"
    )
}

pub fn expand_mentions(
    text: &str,
    root: &Path,
    agents: &HashMap<String, String>,
    skills: &HashMap<String, String>,
) -> anyhow::Result<String> {
    let mut out = String::new();
    let mut rest = text;
    loop {
        let Some(at) = find_trigger(rest) else {
            out.push_str(rest);
            break;
        };
        out.push_str(&rest[..at]);
        let token_end = rest[at..]
            .find(char::is_whitespace)
            .map(|i| at + i)
            .unwrap_or(rest.len());
        let token = &rest[at..token_end];
        let spec = &token[1..];
        if spec.is_empty() {
            out.push_str(token);
            rest = &rest[token_end..];
            continue;
        }
        let file_like = spec.contains('/') || spec.contains('.');
        let resolved = (file_like || confine(root, &parse_range(spec).0).is_ok())
            .then(|| resolve_file(root, spec))
            .transpose()?;
        let block = match resolved {
            Some(content) => format!("\n--- @{spec} ---\n{content}\n---\n"),
            None => {
                let base = parse_range(spec).0;
                if let Some(instructions) = agents.get(&base) {
                    format!("\n--- agente @{base} ---\n{instructions}\n---\n")
                } else if let Some(instructions) = skills.get(&base) {
                    format!("\n--- skill @{base} ---\n{instructions}\n---\n")
                } else {
                    anyhow::bail!("mención no encontrada: @{spec}");
                }
            }
        };
        out.push_str(&block);
        rest = &rest[token_end..];
    }
    Ok(out)
}

fn find_trigger(text: &str) -> Option<usize> {
    let bytes = text.as_bytes();
    (0..bytes.len())
        .find(|&i| bytes[i] == b'@' && (i == 0 || (bytes[i - 1] as char).is_whitespace()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn root_with_files() -> PathBuf {
        let root = std::env::temp_dir().join(format!("aflyx-prompt-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("src")).unwrap();
        fs::write(
            root.join("src/main.rs"),
            "fn main() {}\n// TODO\nfn otra() {}\n",
        )
        .unwrap();
        fs::write(root.join("nota.txt"), "hola\nsegunda\n").unwrap();
        root
    }

    #[test]
    fn disparador_solo_en_limite_de_token() {
        assert_eq!(current_trigger("/ag").unwrap().kind, TriggerKind::Slash);
        assert_eq!(current_trigger("hola @src").unwrap().query, "src");
        assert_eq!(
            current_trigger("hola @src").unwrap().kind,
            TriggerKind::Mention
        );
        assert!(current_trigger("correo@dominio.com").is_none());
        assert!(
            current_trigger("hola /ag").is_none(),
            "slash solo al inicio"
        );
        assert!(current_trigger("hola mundo").is_none());
    }

    #[test]
    fn ranking_difuso_y_frecencia() {
        let frecency: BTreeMap<String, u64> = [("src/main.rs".into(), 40)].into();
        let ranked = rank(
            "main",
            vec![
                ("src/main.rs".into(), "file"),
                ("nota.txt".into(), "file"),
                ("src/otro.rs".into(), "file"),
            ],
            &frecency,
        );
        assert_eq!(ranked[0].label, "src/main.rs");
        assert!(fuzzy_score("mnrs", "src/main.rs").is_some());
        assert!(fuzzy_score("xyz", "src/main.rs").is_none());
        assert!(fuzzy_score("", "cualquiera").is_some());
    }

    #[test]
    fn rangos_validos_e_invalidos() {
        assert_eq!(parse_range("a.rs:12-40"), ("a.rs".into(), Some((12, 40))));
        assert_eq!(parse_range("a.rs:7"), ("a.rs".into(), Some((7, 7))));
        assert_eq!(parse_range("a.rs"), ("a.rs".into(), None));
        assert_eq!(parse_range("a.rs:x"), ("a.rs:x".into(), None));
        let root = root_with_files();
        let content = resolve_file(&root, "src/main.rs:2-3").unwrap();
        assert!(content.contains("00002| // TODO"));
        assert!(content.contains("00003| fn otra"));
        assert!(resolve_file(&root, "src/main.rs:9-20").is_err());
        assert!(resolve_file(&root, "src/main.rs:3-2").is_err());
        assert!(resolve_file(&root, "../fuera").is_err());
        assert!(resolve_file(&root, "no-existe.txt").is_err());
    }

    #[test]
    fn expansion_archivo_agente_skill_y_error() {
        let root = root_with_files();
        let agents: HashMap<String, String> =
            [("revisor".into(), "instrucciones del revisor".into())].into();
        let skills: HashMap<String, String> =
            [("auditor".into(), "instrucciones de auditoría".into())].into();
        let expanded = expand_mentions(
            "revisa @src/main.rs:1 y @revisor con @auditor",
            &root,
            &agents,
            &skills,
        )
        .unwrap();
        assert!(expanded.contains("--- @src/main.rs:1 ---"));
        assert!(expanded.contains("fn main()"));
        assert!(expanded.contains("instrucciones del revisor"));
        assert!(expanded.contains("instrucciones de auditoría"));
        assert!(expand_mentions("mira @inexistente", &root, &agents, &skills).is_err());
        assert!(
            expand_mentions("correo@dominio.com no es mención", &root, &agents, &skills)
                .unwrap()
                .contains("correo@dominio.com")
        );
    }

    #[test]
    fn slash_parsea_nombre_y_argumentos() {
        assert_eq!(parse_slash("/cd /tmp/x"), ("/cd".into(), "/tmp/x".into()));
        assert_eq!(parse_slash("/quit"), ("/quit".into(), String::new()));
        assert_eq!(canonical_command("/exit"), Some("/quit"));
        assert_eq!(canonical_command("/themes"), Some("/theme"));
        assert_eq!(canonical_command("/stats"), Some("/metrics"));
        assert_eq!(canonical_command("/review"), Some("/diff"));
        assert_eq!(canonical_command("/spec"), Some("/goal"));
        assert!(canonical_command("/no-existe").is_none());
        for name in [
            "/agents",
            "/audit",
            "/btw",
            "/cd",
            "/chat.undo",
            "/checkpoint",
            "/clear",
            "/code",
            "/compact",
            "/connect",
            "/continue",
            "/copy",
            "/cost",
            "/debug",
            "/diff",
            "/doctor",
            "/editor",
            "/effort",
            "/exit",
            "/export",
            "/fork",
            "/goal",
            "/help",
            "/image",
            "/images",
            "/init",
            "/journey",
            "/learn",
            "/loop",
            "/lsp",
            "/mcp-config",
            "/mcps",
            "/metrics",
            "/model",
            "/models",
            "/new",
            "/open",
            "/pair",
            "/plugin",
            "/plugins",
            "/port",
            "/provider",
            "/project",
            "/projects",
            "/q",
            "/queue",
            "/redo",
            "/reload",
            "/rename",
            "/resume",
            "/review",
            "/reverse",
            "/rewind",
            "/session.save",
            "/sessions",
            "/settings",
            "/share",
            "/sidebar",
            "/skill",
            "/skills",
            "/spec",
            "/stats",
            "/status",
            "/team",
            "/terminal",
            "/terminal.export",
            "/terminal.new",
            "/terminal.next",
            "/terminal.replay",
            "/theme",
            "/themes",
            "/thinking",
            "/undo",
            "/update",
            "/variants",
            "/worktree",
            "/worktrees",
            "/web",
        ] {
            assert!(canonical_command(name).is_some(), "falta {name}");
        }
    }

    #[test]
    fn casos_cambiantes_con_semilla() {
        let mut seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .subsec_nanos() as u64;
        let mut rng = move || {
            seed = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (seed >> 33) as usize
        };
        for case in 0..30 {
            let root = std::env::temp_dir()
                .join(format!("aflyx-prompt-prop-{case}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&root);
            fs::create_dir_all(&root).unwrap();
            let lines = 1 + rng() % 8;
            let body = (1..=lines)
                .map(|i| format!("línea {i}"))
                .collect::<Vec<_>>()
                .join("\n");
            fs::write(root.join("f.txt"), format!("{body}\n")).unwrap();
            let start = 1 + rng() % lines;
            let end = start + rng() % (lines - start + 1);
            let resolved = resolve_file(&root, &format!("f.txt:{start}-{end}")).unwrap();
            assert!(
                resolved.contains(&format!("línea {start}")),
                "seed caso {case}"
            );
            assert!(
                resolved.contains(&format!("línea {end}")),
                "seed caso {case}"
            );
            assert!(
                !resolved.contains(&format!("{:05}|", end + 1)),
                "seed caso {case}"
            );
            let _ = fs::remove_dir_all(&root);
        }
    }
}
