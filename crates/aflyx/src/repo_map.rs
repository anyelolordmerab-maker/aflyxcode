//! Mapa de repositorio nativo en Rust: símbolos por archivo, referencias y un
//! outline con presupuesto. Sustituye a tree-sitter para lo que el agente
//! necesita (saber dónde está cada cosa) sin dependencias externas.

use serde::Serialize;
use std::{collections::BTreeMap, fs, path::Path};

#[derive(Clone, Debug, Serialize)]
pub struct Symbol {
    pub name: String,
    pub kind: String,
    pub file: String,
    pub line: usize,
    pub references: usize,
}

#[derive(Clone, Debug, Serialize)]
pub struct RepoMap {
    pub files: usize,
    pub symbols: Vec<Symbol>,
    pub outline: String,
    pub truncated: bool,
}

const CODE_EXTENSIONS: &[&str] = &[
    "rs", "py", "js", "jsx", "ts", "tsx", "go", "java", "kt", "rb", "php", "cs", "c", "h", "cpp",
    "hpp", "swift", "scala",
];

pub fn build(root: &Path, query: Option<&str>, budget: usize) -> RepoMap {
    let budget = budget.clamp(64, 200_000);
    let files = crate::tools::codemode::glob_files(root, "*").unwrap_or_default();
    let mut sources: BTreeMap<String, String> = BTreeMap::new();
    for file in &files {
        let path = root.join(file);
        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
        if !CODE_EXTENSIONS.contains(&ext) {
            continue;
        }
        let Ok(metadata) = fs::metadata(&path) else {
            continue;
        };
        if metadata.len() > 2 * 1024 * 1024 {
            continue;
        }
        if let Ok(text) = fs::read_to_string(&path) {
            sources.insert(file.clone(), text);
        }
    }
    let mut occurrences: BTreeMap<String, usize> = BTreeMap::new();
    for text in sources.values() {
        for word in text.split(|c: char| !(c.is_alphanumeric() || c == '_')) {
            if word.len() > 2 {
                *occurrences.entry(word.to_string()).or_default() += 1;
            }
        }
    }
    let mut symbols = Vec::new();
    for (file, text) in &sources {
        for (index, line) in text.lines().enumerate() {
            if let Some((kind, name)) = parse_line(line) {
                let references = occurrences.get(&name).copied().unwrap_or(0);
                symbols.push(Symbol {
                    name,
                    kind,
                    file: file.clone(),
                    line: index + 1,
                    references,
                });
            }
        }
    }
    let needle = query.map(str::to_lowercase).unwrap_or_default();
    if !needle.is_empty() {
        symbols.retain(|symbol| {
            symbol.name.to_lowercase().contains(&needle)
                || symbol.file.to_lowercase().contains(&needle)
        });
    }
    symbols.sort_by(|a, b| {
        b.references
            .cmp(&a.references)
            .then_with(|| b.name.len().cmp(&a.name.len()))
            .then_with(|| a.file.cmp(&b.file))
            .then_with(|| a.line.cmp(&b.line))
    });
    let mut outline = String::new();
    let mut truncated = false;
    let mut last_file = String::new();
    for symbol in &symbols {
        if symbol.file != last_file {
            let header = format!("\n{}:\n", symbol.file);
            if outline.len() + header.len() > budget {
                truncated = true;
                break;
            }
            outline.push_str(&header);
            last_file = symbol.file.clone();
        }
        let line = format!(
            "  {} {} ({} refs) :{}\n",
            symbol.kind, symbol.name, symbol.references, symbol.line
        );
        if outline.len() + line.len() > budget {
            truncated = true;
            break;
        }
        outline.push_str(&line);
    }
    RepoMap {
        files: sources.len(),
        symbols,
        outline,
        truncated,
    }
}

fn parse_line(line: &str) -> Option<(String, String)> {
    let trimmed = line.trim_start();
    if trimmed.starts_with("//")
        || trimmed.starts_with('#')
        || trimmed.starts_with('*')
        || trimmed.starts_with("--")
    {
        return None;
    }
    // Prefijos más largos primero para no confundir `pub fn` con `fn`.
    let candidates: &[(&str, &str)] = &[
        ("export function ", "fn"),
        ("export interface ", "interface"),
        ("export const ", "const"),
        ("export type ", "type"),
        ("async def ", "def"),
        ("pub struct ", "struct"),
        ("pub trait ", "trait"),
        ("pub enum ", "enum"),
        ("pub fn ", "fn"),
        ("pub mod ", "mod"),
        ("function ", "fn"),
        ("interface ", "interface"),
        ("const ", "const"),
        ("class ", "class"),
        ("struct ", "struct"),
        ("trait ", "trait"),
        ("enum ", "enum"),
        ("impl ", "impl"),
        ("fn ", "fn"),
        ("mod ", "mod"),
        ("def ", "def"),
        ("func ", "func"),
        ("fun ", "fun"),
        ("object ", "object"),
        ("type ", "type"),
    ];
    let (kind, rest) = candidates
        .iter()
        .find_map(|(prefix, kind)| trimmed.strip_prefix(prefix).map(|rest| (*kind, rest)))?;
    let name: String = rest
        .chars()
        .take_while(|c| c.is_alphanumeric() || *c == '_' || *c == ':')
        .collect();
    let name = name
        .trim_matches(':')
        .split("::")
        .next()
        .unwrap_or("")
        .to_string();
    (!name.is_empty()).then_some((kind.to_string(), name))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn workspace() -> std::path::PathBuf {
        let root = std::env::temp_dir().join(format!("aflyx-repomap-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("src")).unwrap();
        fs::write(
            root.join("src/lib.rs"),
            "pub struct Motor {}\nimpl Motor {\n  pub fn arrancar() {}\n}\n",
        )
        .unwrap();
        fs::write(
            root.join("app.py"),
            "class Servicio:\n    def correr(self):\n        pass\n",
        )
        .unwrap();
        fs::write(
            root.join("web.ts"),
            "export interface Opcion {}\nexport function pintar() {}\n",
        )
        .unwrap();
        root
    }

    #[test]
    fn extrae_simbolos_referencias_y_filtra() {
        let root = workspace();
        let map = build(&root, None, 10_000);
        assert_eq!(map.files, 3);
        let names: Vec<&str> = map.symbols.iter().map(|s| s.name.as_str()).collect();
        for expected in [
            "Motor", "arrancar", "Servicio", "correr", "Opcion", "pintar",
        ] {
            assert!(names.contains(&expected), "falta {expected}: {names:?}");
        }
        let motor = map.symbols.iter().find(|s| s.name == "Motor").unwrap();
        assert!(motor.references >= 2, "Motor debe tener referencias");
        assert!(map.outline.contains("src/lib.rs:"));
        let filtered = build(&root, Some("pintar"), 10_000);
        assert!(filtered.symbols.iter().all(|s| s.name.contains("pintar")));
        let small = build(&root, None, 40);
        assert!(small.truncated);
    }

    fn rng(seed: &mut u64) -> u64 {
        *seed = seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        *seed >> 33
    }

    #[test]
    fn propiedades_con_casos_aleatorios() {
        let mut seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .subsec_nanos() as u64;
        for case in 0..20 {
            let root =
                std::env::temp_dir().join(format!("aflyx-prop-{}-{case}", std::process::id()));
            let _ = fs::remove_dir_all(&root);
            fs::create_dir_all(&root).unwrap();
            let files = 1 + rng(&mut seed) % 5;
            for index in 0..files {
                let ext = ["rs", "py", "ts"][(rng(&mut seed) % 3) as usize];
                let name = format!("f{index}.{ext}");
                let symbol = format!("Simbolo{index}_{}", rng(&mut seed) % 100);
                let body = match ext {
                    "rs" => format!("pub struct {symbol};\nimpl {symbol} {{}}\n"),
                    "py" => {
                        format!("class {symbol}:\n    def metodo_{index}(self):\n        pass\n")
                    }
                    _ => format!(
                        "export interface {symbol} {{}}\nexport function pintar_{index}() {{}}\n"
                    ),
                };
                fs::write(root.join(name), body).unwrap();
            }
            let budget = 64 + (rng(&mut seed) % 400) as usize;
            let map = build(&root, None, budget);
            assert!(map.outline.len() <= budget, "outline excede {budget}");
            for symbol in &map.symbols {
                assert!(root.join(&symbol.file).exists());
                assert!(symbol.references >= 1, "{} sin referencias", symbol.name);
            }
            let needle = map
                .symbols
                .first()
                .map(|symbol| symbol.name.clone())
                .unwrap_or_default();
            let filtered = build(&root, Some(&needle), budget);
            assert!(filtered.symbols.iter().all(|symbol| symbol
                .name
                .to_lowercase()
                .contains(&needle.to_lowercase())
                || symbol.file.to_lowercase().contains(&needle.to_lowercase())));
            let _ = fs::remove_dir_all(&root);
        }
    }
}
