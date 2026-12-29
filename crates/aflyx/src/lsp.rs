//! Cliente LSP stdio real (JSON-RPC con `Content-Length`) y fallback de índice.
//!
//! El servidor se configura por `AFLYX_LSP_COMMAND` (args separados por espacio),
//! como hacen Qwen Code / Copilot CLI. Sin servidor, el fallback indexa texto real
//! del workspace para `definition`, `references` y `diagnostics` básicos.

use anyhow::{Context, Result, anyhow, bail};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    io::{BufRead, BufReader, Read, Write},
    path::{Path, PathBuf},
    process::{Child, ChildStdin, ChildStdout, Command, Stdio},
};

#[allow(dead_code)] // Parte del contrato LSP, expuesto para clientes futuros.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Position {
    pub line: u32,
    pub character: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Location {
    pub uri: String,
    pub range: serde_json::Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Diagnostic {
    pub range: serde_json::Value,
    pub message: String,
    pub severity: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LspResult {
    pub server: String,
    pub hover: Option<String>,
    pub definition: Vec<Location>,
    pub references: Vec<Location>,
    pub diagnostics: Vec<Diagnostic>,
    pub used_fallback: bool,
}

struct LspProcess {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
    id: i64,
}

impl LspProcess {
    fn start(command: &str, args: &[String], root: &Path) -> Result<Self> {
        let mut child = Command::new(command)
            .args(args)
            .current_dir(root)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .with_context(|| format!("lanzando servidor LSP {command}"))?;
        let stdin = child.stdin.take().expect("stdin");
        let stdout = BufReader::new(child.stdout.take().expect("stdout"));
        Ok(Self {
            child,
            stdin,
            stdout,
            id: 0,
        })
    }

    fn send(&mut self, method: &str, params: Value) -> Result<()> {
        self.id += 1;
        let message = json!({
            "jsonrpc":"2.0",
            "id":self.id,
            "method":method,
            "params":params,
        });
        let payload = serde_json::to_string(&message)?;
        write!(
            self.stdin,
            "Content-Length: {}\r\n\r\n{}",
            payload.len(),
            payload
        )?;
        self.stdin.flush()?;
        Ok(())
    }

    fn notify(&mut self, method: &str, params: Value) -> Result<()> {
        let message = json!({"jsonrpc":"2.0","method":method,"params":params});
        let payload = serde_json::to_string(&message)?;
        write!(
            self.stdin,
            "Content-Length: {}\r\n\r\n{}",
            payload.len(),
            payload
        )?;
        self.stdin.flush()?;
        Ok(())
    }

    fn response(&mut self) -> Result<Value> {
        let mut length = None;
        loop {
            let mut line = String::new();
            self.stdout.read_line(&mut line)?;
            if line.is_empty() {
                bail!("servidor LSP cerró stdout");
            }
            let trimmed = line.trim();
            if trimmed.is_empty() {
                break;
            }
            if let Some(value) = trimmed.strip_prefix("Content-Length:") {
                length = Some(value.trim().parse::<usize>()?);
            }
        }
        let length = length.ok_or_else(|| anyhow!("respuesta LSP sin Content-Length"))?;
        let mut buffer = vec![0u8; length];
        self.stdout.read_exact(&mut buffer)?;
        Ok(serde_json::from_slice(&buffer)?)
    }

    fn request(&mut self, method: &str, params: Value) -> Result<Value> {
        self.send(method, params)?;
        loop {
            let value = self.response()?;
            if value.get("id").and_then(Value::as_i64) == Some(self.id) {
                if let Some(error) = value.get("error") {
                    bail!("error LSP: {error}");
                }
                return Ok(value.get("result").cloned().unwrap_or(Value::Null));
            }
        }
    }
}

impl Drop for LspProcess {
    fn drop(&mut self) {
        let _ = self.notify("shutdown", Value::Null);
        let _ = self.notify("exit", Value::Null);
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn configured_server() -> (String, Vec<String>) {
    let raw = std::env::var("AFLYX_LSP_COMMAND").unwrap_or_default();
    let mut parts = raw.split_whitespace().map(str::to_string);
    match parts.next() {
        Some(command) if !command.is_empty() => (command, parts.collect()),
        _ => ("rust-analyzer".to_string(), Vec::new()),
    }
}

pub fn query(root: &Path, file: &str, line: u32, character: u32) -> Result<LspResult> {
    let path = root.join(file);
    let text =
        std::fs::read_to_string(&path).with_context(|| format!("leyendo {}", path.display()))?;
    let uri = format!("file://{}", path.canonicalize().unwrap_or(path).display());
    let (command, args) = configured_server();
    if std::env::var_os("AFLYX_LSP_COMMAND").is_none() {
        return fallback(root, file, &text, line, character);
    }
    let mut lsp = LspProcess::start(&command, &args, root)?;
    lsp.request(
        "initialize",
        json!({"processId":std::process::id(),"rootUri":format!("file://{}",root.display()),"capabilities":{}}),
    )?;
    lsp.notify("initialized", json!({}))?;
    lsp.notify(
        "textDocument/didOpen",
        json!({"textDocument":{"uri":uri,"languageId":"rust","version":1,"text":text}}),
    )?;
    let params = json!({"textDocument":{"uri":uri},"position":{"line":line,"character":character}});
    let hover = lsp.request("textDocument/hover", params.clone())?;
    let definition = lsp.request("textDocument/definition", params.clone())?;
    let references = lsp.request(
        "textDocument/references",
        json!({"textDocument":{"uri":uri},"position":{"line":line,"character":character},"context":{"includeDeclaration":true}}),
    )?;
    let hover_text = hover
        .pointer("/contents/value")
        .and_then(Value::as_str)
        .map(str::to_string);
    Ok(LspResult {
        server: command,
        hover: hover_text,
        definition: serde_json::from_value(definition).unwrap_or_default(),
        references: serde_json::from_value(references).unwrap_or_default(),
        diagnostics: Vec::new(),
        used_fallback: false,
    })
}

fn fallback(root: &Path, file: &str, text: &str, line: u32, character: u32) -> Result<LspResult> {
    let lines: Vec<&str> = text.lines().collect();
    let current = lines
        .get(line as usize)
        .ok_or_else(|| anyhow!("línea {line} fuera de {file}"))?;
    let symbol = symbol_at(current, character as usize)
        .ok_or_else(|| anyhow!("no hay símbolo bajo el cursor en {file}:{line}:{character}; configura AFLYX_LSP_COMMAND"))?;
    let mut definition = Vec::new();
    let mut references = Vec::new();
    let mut diagnostics = Vec::new();
    for entry in walk_rust(root)? {
        let content = std::fs::read_to_string(&entry)?;
        for (index, source_line) in content.lines().enumerate() {
            if source_line.contains(&symbol) {
                let location = Location {
                    uri: format!("file://{}", entry.display()),
                    range: json!({
                        "start":{"line":index,"character":source_line.find(&symbol).unwrap_or(0)},
                        "end":{"line":index,"character":source_line.find(&symbol).unwrap_or(0)+symbol.len()}
                    }),
                };
                if definition.is_empty()
                    && source_line.contains("fn ")
                    && source_line.contains(&symbol)
                {
                    definition.push(location.clone());
                }
                references.push(location);
            }
            if source_line.contains("unimplemented!") || source_line.contains("todo!") {
                diagnostics.push(Diagnostic {
                    range: json!({"start":{"line":index,"character":0},"end":{"line":index,"character":source_line.len()}}),
                    message: "marcador incompleto detectado por el índice local".into(),
                    severity: Some(2),
                });
            }
        }
    }
    if definition.is_empty() {
        definition = references.first().cloned().into_iter().collect();
    }
    Ok(LspResult {
        server: "local-index".into(),
        hover: Some(format!("símbolo `{symbol}` indexado localmente")),
        definition,
        references,
        diagnostics,
        used_fallback: true,
    })
}

fn symbol_at(line: &str, character: usize) -> Option<String> {
    let chars: Vec<char> = line.chars().collect();
    if character >= chars.len() {
        let index = chars.len().saturating_sub(1);
        if !chars.get(index)?.is_alphanumeric() {
            return None;
        }
        return Some(chars[index].to_string());
    }
    let mut start = character;
    while start > 0 && chars[start - 1].is_alphanumeric() {
        start -= 1;
    }
    let mut end = character;
    while end < chars.len() && chars[end].is_alphanumeric() {
        end += 1;
    }
    if start == end {
        None
    } else {
        Some(chars[start..end].iter().collect())
    }
}

fn walk_rust(root: &Path) -> Result<Vec<PathBuf>> {
    let mut out = Vec::new();
    fn visit(dir: &Path, out: &mut Vec<PathBuf>) -> Result<()> {
        for entry in std::fs::read_dir(dir)?.flatten() {
            let path = entry.path();
            if path.is_dir() {
                if path.file_name().and_then(|n| n.to_str()) == Some("target") {
                    continue;
                }
                visit(&path, out)?;
            } else if path.extension().and_then(|e| e.to_str()) == Some("rs") {
                out.push(path);
            }
        }
        Ok(())
    }
    visit(root, &mut out)?;
    out.sort();
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_repo(name: &str, source: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!("aflyx-lsp-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).expect("crear root");
        std::fs::write(root.join("main.rs"), source).expect("escribir main.rs");
        root
    }

    #[test]
    fn fallback_idx_symbolos_y_referencias_reales() {
        std::env::remove_var("AFLYX_LSP_COMMAND");
        let root = temp_repo(
            "fallback",
            "fn suma(a: i32) -> i32 { a }\nfn main() { let x = suma(2); }\n",
        );
        let result = query(&root, "main.rs", 1, 22).expect("query");
        assert!(result.used_fallback);
        assert_eq!(
            result.hover.as_deref(),
            Some("símbolo `suma` indexado localmente")
        );
        assert!(!result.definition.is_empty());
        assert_eq!(result.references.len(), 2);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn fallback_marca_incompletos() {
        std::env::remove_var("AFLYX_LSP_COMMAND");
        let root = temp_repo("diag", "fn roto() { todo!(); }\nfn main() { roto(); }\n");
        let result = query(&root, "main.rs", 1, 14).expect("query");
        assert!(
            result
                .diagnostics
                .iter()
                .any(|item| item.message.contains("incompleto"))
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn sin_simbolo_falla_con_accionable() {
        std::env::remove_var("AFLYX_LSP_COMMAND");
        let root = temp_repo("vacio", "  \n");
        let error = query(&root, "main.rs", 0, 0).expect_err("debe fallar");
        assert!(
            error.to_string().contains("AFLYX_LSP_COMMAND")
                || error.to_string().contains("símbolo")
        );
        let _ = std::fs::remove_dir_all(&root);
    }
}
