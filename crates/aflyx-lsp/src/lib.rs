//! Native Language Server Protocol (LSP) client for AflyxCode.
//!
//! Pure-Rust stdio JSON-RPC client with Content-Length framing, persistent servers per
//! workspace, configuration via `lsp` in the project config (`aflyx.json`/`aflyx.jsonc`),
//! built-in server discovery and fail-closed error reporting.

use std::collections::{BTreeMap, HashMap};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, anyhow, bail};
use serde_json::{Value, json};

use aflyx_config::load::load_directory;
use aflyx_config::schema::{Entry, Lsp, LspEntry};

const INIT_TIMEOUT: Duration = Duration::from_secs(15);
const QUERY_TIMEOUT: Duration = Duration::from_secs(10);
const DIAGNOSTICS_TIMEOUT: Duration = Duration::from_millis(1500);
const MAX_MESSAGE_BYTES: usize = 16 * 1024 * 1024;

const BUILTINS: &[(&str, &[&str], &[&str])] = &[
    ("rust-analyzer", &["rust-analyzer"], &[".rs"]),
    (
        "typescript",
        &["typescript-language-server", "--stdio"],
        &[".ts", ".tsx", ".js", ".jsx", ".mjs", ".cjs"],
    ),
    ("go", &["gopls"], &[".go"]),
    (
        "python",
        &["pyright-langserver", "--stdio"],
        &[".py", ".pyi"],
    ),
    (
        "clangd",
        &["clangd"],
        &[".c", ".cc", ".cpp", ".cxx", ".h", ".hh", ".hpp"],
    ),
    (
        "bash",
        &["bash-language-server", "start"],
        &[".sh", ".bash"],
    ),
];

/// Request for an LSP query. `line` and `character` are 1-based (default 1).
#[derive(Debug, Clone, Default)]
pub struct LspQuery {
    pub operation: String,
    pub path: String,
    pub line: Option<u32>,
    pub character: Option<u32>,
    pub server: Option<String>,
    pub query: Option<String>,
}

impl LspQuery {
    pub fn new(operation: impl Into<String>, path: impl Into<String>) -> Self {
        Self {
            operation: operation.into(),
            path: path.into(),
            ..Self::default()
        }
    }

    pub fn with_position(mut self, line: Option<u32>, character: Option<u32>) -> Self {
        self.line = line;
        self.character = character;
        self
    }

    pub fn with_server(mut self, server: Option<String>) -> Self {
        self.server = server;
        self
    }

    pub fn with_query(mut self, query: Option<String>) -> Self {
        self.query = query;
        self
    }
}

#[derive(Debug, Clone)]
struct ServerConfig {
    id: String,
    source: String,
    command: Vec<String>,
    extensions: Vec<String>,
    env: Vec<(String, String)>,
    initialization: Option<Value>,
    disabled: bool,
    available: bool,
}

#[derive(Debug, Default)]
struct LspConfig {
    enabled: bool,
    servers: Vec<ServerConfig>,
}

enum ConfigState {
    Disabled,
    Server(ServerConfig),
}

fn is_executable(path: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        path.metadata()
            .map(|meta| meta.is_file() && meta.permissions().mode() & 0o111 != 0)
            .unwrap_or(false)
    }
    #[cfg(not(unix))]
    {
        path.is_file()
    }
}

fn executable_exists(program: &str, env: &[(String, String)]) -> bool {
    if program.is_empty() {
        return false;
    }
    if program.contains('/') {
        return is_executable(Path::new(program));
    }
    let path = env
        .iter()
        .rev()
        .find(|(key, _)| key == "PATH")
        .map(|(_, value)| value.clone())
        .or_else(|| std::env::var("PATH").ok())
        .unwrap_or_default();
    std::env::split_paths(&path).any(|dir| is_executable(&dir.join(program)))
}

fn normalize_extension(extension: &str) -> String {
    let trimmed = extension.trim().to_ascii_lowercase();
    if trimmed.starts_with('.') {
        trimmed
    } else {
        format!(".{trimmed}")
    }
}

fn config_initialization(value: &aflyx_config::schema::JsonRecord) -> Value {
    let mut object = serde_json::Map::new();
    for (key, value) in value {
        object.insert(key.clone(), value.clone());
    }
    Value::Object(object)
}

fn resolve_config(workspace: &Path) -> Result<LspConfig> {
    // `load_directory` treats unparsable documents as absent; for LSP configuration we fail
    // closed instead of silently falling back to built-in servers.
    for name in ["aflyx.json", "aflyx.jsonc"] {
        let path = workspace.join(name);
        if std::fs::metadata(&path).is_ok() {
            let entry = aflyx_config::load::load_file(&path)
                .map_err(|error| anyhow!("failed to load configuration: {error}"))?;
            if entry.is_none() {
                bail!("invalid configuration in {}", path.display());
            }
        }
    }
    let entries: Vec<Entry> = load_directory(workspace)
        .map_err(|error| anyhow!("failed to load configuration: {error}"))?;
    let mut enabled = true;
    let mut configured: BTreeMap<String, ConfigState> = BTreeMap::new();
    for info in entries.iter().filter_map(Entry::info) {
        let Some(lsp) = &info.lsp else {
            continue;
        };
        match lsp {
            Lsp::Enabled(false) => {
                enabled = false;
            }
            Lsp::Enabled(true) => {
                enabled = true;
            }
            Lsp::Entries(servers) => {
                for (id, entry) in servers {
                    match entry {
                        LspEntry::Disabled => {
                            configured.insert(id.clone(), ConfigState::Disabled);
                        }
                        LspEntry::Server(server) => {
                            if server.disabled == Some(true) {
                                configured.insert(id.clone(), ConfigState::Disabled);
                                continue;
                            }
                            if server.command.is_empty()
                                || server.command.iter().any(|part| part.contains('\0'))
                            {
                                bail!("LSP server {id:?} has an empty or invalid command");
                            }
                            let env: Vec<(String, String)> = server
                                .env
                                .as_ref()
                                .map(|values| {
                                    values
                                        .iter()
                                        .map(|(key, value)| (key.clone(), value.clone()))
                                        .collect()
                                })
                                .unwrap_or_default();
                            let available = executable_exists(&server.command[0], &env);
                            configured.insert(
                                id.clone(),
                                ConfigState::Server(ServerConfig {
                                    id: id.clone(),
                                    source: "config".to_string(),
                                    command: server.command.clone(),
                                    extensions: server
                                        .extensions
                                        .clone()
                                        .unwrap_or_default()
                                        .into_iter()
                                        .map(|extension| normalize_extension(&extension))
                                        .collect(),
                                    env,
                                    initialization: server
                                        .initialization
                                        .as_ref()
                                        .map(config_initialization),
                                    disabled: false,
                                    available,
                                }),
                            );
                        }
                    }
                }
            }
        }
    }
    if !enabled {
        return Ok(LspConfig {
            enabled: false,
            servers: Vec::new(),
        });
    }
    let mut servers = Vec::new();
    for (id, state) in &configured {
        match state {
            ConfigState::Disabled => servers.push(ServerConfig {
                id: id.clone(),
                source: "config".to_string(),
                command: Vec::new(),
                extensions: Vec::new(),
                env: Vec::new(),
                initialization: None,
                disabled: true,
                available: false,
            }),
            ConfigState::Server(server) => servers.push(server.clone()),
        }
    }
    for (id, command, extensions) in BUILTINS {
        if configured.contains_key(*id) {
            continue;
        }
        let command: Vec<String> = command.iter().map(|part| (*part).to_string()).collect();
        let available = executable_exists(&command[0], &[]);
        servers.push(ServerConfig {
            id: (*id).to_string(),
            source: "builtin".to_string(),
            command,
            extensions: extensions
                .iter()
                .map(|extension| normalize_extension(extension))
                .collect(),
            env: Vec::new(),
            initialization: None,
            disabled: false,
            available,
        });
    }
    Ok(LspConfig { enabled, servers })
}

fn file_uri(path: &Path) -> String {
    let raw = path.to_string_lossy();
    let mut uri = String::from("file://");
    if !raw.starts_with('/') {
        uri.push('/');
    }
    for byte in raw.as_bytes() {
        let byte = *byte;
        if byte.is_ascii_alphanumeric() || matches!(byte, b'/' | b'-' | b'_' | b'.' | b'~' | b'+') {
            uri.push(byte as char);
        } else {
            uri.push_str(&format!("%{byte:02X}"));
        }
    }
    uri
}

fn language_id_for(path: &Path) -> &'static str {
    let extension = path
        .extension()
        .and_then(|value| value.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    match extension.as_str() {
        "rs" => "rust",
        "ts" => "typescript",
        "tsx" => "typescriptreact",
        "js" | "mjs" | "cjs" => "javascript",
        "jsx" => "javascriptreact",
        "py" | "pyi" => "python",
        "go" => "go",
        "c" | "h" => "c",
        "cc" | "cpp" | "cxx" | "hh" | "hpp" | "hxx" => "cpp",
        "sh" | "bash" => "shellscript",
        "json" => "json",
        "md" => "markdown",
        "toml" => "toml",
        "yaml" | "yml" => "yaml",
        "html" => "html",
        "css" => "css",
        "java" => "java",
        "kt" => "kotlin",
        "rb" => "ruby",
        "php" => "php",
        "cs" => "csharp",
        _ => "plaintext",
    }
}

fn canonical_workspace(workspace: &Path) -> Result<PathBuf> {
    let root = std::fs::canonicalize(workspace)
        .with_context(|| format!("workspace does not exist: {}", workspace.display()))?;
    if !root.is_dir() {
        bail!("workspace is not a directory: {}", workspace.display());
    }
    Ok(root)
}

fn resolve_file(root: &Path, file: &str) -> Result<(PathBuf, String)> {
    if file.trim().is_empty() {
        bail!("file path is required");
    }
    let requested = Path::new(file);
    let candidate = if requested.is_absolute() {
        requested.to_path_buf()
    } else {
        root.join(requested)
    };
    let canonical =
        std::fs::canonicalize(&candidate).with_context(|| format!("file not found: {file}"))?;
    if !canonical.starts_with(root) {
        bail!("file escapes the workspace: {file}");
    }
    if !canonical.is_file() {
        bail!("not a regular file: {file}");
    }
    let relative = canonical
        .strip_prefix(root)
        .unwrap_or(Path::new(""))
        .to_string_lossy()
        .replace('\\', "/");
    Ok((canonical, relative))
}

fn canonical_operation(raw: &str) -> Result<&'static str> {
    let normalized = raw.trim().to_ascii_lowercase().replace('-', "_");
    Ok(match normalized.as_str() {
        "hover" => "hover",
        "definition" | "goto_definition" => "definition",
        "declaration" => "declaration",
        "type_definition" | "typedefinition" => "type_definition",
        "implementation" => "implementation",
        "references" => "references",
        "symbols" | "document_symbols" | "documentsymbol" | "document_symbol" => "symbols",
        "workspace_symbol" | "workspace_symbols" | "workspacesymbol" => "workspace_symbol",
        "diagnostics" | "diagnostic" => "diagnostics",
        "code_action" | "codeaction" => "code_action",
        "rename" => "rename",
        "prepare_rename" | "preparerename" => "prepare_rename",
        "formatting" | "format" => "formatting",
        "completion" | "completions" => "completion",
        other => {
            bail!(
                "unsupported LSP operation {other:?}; supported: hover, definition, declaration, type_definition, implementation, references, symbols, workspace_symbol, diagnostics, code_action, rename, prepare_rename, formatting, completion"
            )
        }
    })
}

fn select_server<'a>(
    config: &'a LspConfig,
    file: &Path,
    requested: Option<&str>,
) -> Result<&'a ServerConfig> {
    if let Some(id) = requested {
        let server = config
            .servers
            .iter()
            .find(|server| server.id == id)
            .ok_or_else(|| anyhow!("unknown LSP server {id:?}"))?;
        if server.disabled {
            bail!("LSP server {id:?} is disabled");
        }
        if !server.available {
            bail!(
                "LSP server {id:?} is not installed (command: {})",
                server.command.join(" ")
            );
        }
        return Ok(server);
    }
    let extension = file
        .extension()
        .and_then(|value| value.to_str())
        .map(|value| normalize_extension(value))
        .unwrap_or_default();
    let mut missing: Option<&ServerConfig> = None;
    for server in &config.servers {
        if server.disabled || !server.extensions.iter().any(|item| item == &extension) {
            continue;
        }
        if server.available {
            return Ok(server);
        }
        if missing.is_none() {
            missing = Some(server);
        }
    }
    if let Some(server) = missing {
        bail!(
            "LSP server {:?} matches {extension} but is not installed (command: {})",
            server.id,
            server.command.join(" ")
        );
    }
    let available: Vec<String> = config
        .servers
        .iter()
        .filter(|server| !server.disabled && server.available)
        .map(|server| format!("{} ({})", server.id, server.extensions.join(",")))
        .collect();
    bail!(
        "no LSP server configured for extension {}; available: {}",
        if extension.is_empty() {
            "(none)".to_string()
        } else {
            extension
        },
        if available.is_empty() {
            "none".to_string()
        } else {
            available.join("; ")
        }
    );
}

#[derive(Debug, Default)]
struct DiagnosticStore {
    latest: HashMap<String, Value>,
    events: HashMap<String, u64>,
}

enum ReaderEvent {
    Message(Value),
    Closed(String),
}

fn read_message(reader: &mut BufReader<std::process::ChildStdout>) -> Result<Option<Value>> {
    let mut content_length: Option<usize> = None;
    let mut saw_header = false;
    loop {
        let mut line = String::new();
        let read = reader.read_line(&mut line)?;
        if read == 0 {
            if !saw_header {
                return Ok(None);
            }
            bail!("unexpected EOF while reading LSP headers");
        }
        let trimmed = line.trim_end_matches(['\r', '\n']);
        if trimmed.is_empty() {
            break;
        }
        saw_header = true;
        if let Some((name, value)) = trimmed.split_once(':') {
            if name.eq_ignore_ascii_case("Content-Length") {
                content_length = value.trim().parse::<usize>().ok();
            }
        }
    }
    let Some(length) = content_length else {
        bail!("LSP message missing Content-Length header");
    };
    if length > MAX_MESSAGE_BYTES {
        bail!("LSP message too large: {length} bytes");
    }
    let mut body = vec![0u8; length];
    reader.read_exact(&mut body)?;
    let value: Value = serde_json::from_slice(&body).context("invalid JSON from LSP server")?;
    Ok(Some(value))
}

fn write_message(stdin: &Arc<Mutex<ChildStdin>>, value: &Value) -> Result<()> {
    let body = serde_json::to_vec(value)?;
    let mut guard = stdin.lock().unwrap_or_else(|error| error.into_inner());
    write!(guard, "Content-Length: {}\r\n\r\n", body.len())?;
    guard.write_all(&body)?;
    guard.flush()?;
    Ok(())
}

fn reply_for_server_request(method: &str, params: Option<&Value>) -> Value {
    match method {
        "workspace/configuration" => {
            let count = params
                .and_then(|value| value.get("items"))
                .and_then(Value::as_array)
                .map(Vec::len)
                .unwrap_or(0);
            Value::Array(vec![Value::Null; count])
        }
        "workspace/workspaceFolders" => Value::Null,
        "workspace/applyEdit" => json!({ "applied": false }),
        _ => Value::Null,
    }
}

fn spawn_reader(
    stdout: std::process::ChildStdout,
    stdin: Arc<Mutex<ChildStdin>>,
    diagnostics: Arc<Mutex<DiagnosticStore>>,
    sender: Sender<ReaderEvent>,
) {
    std::thread::spawn(move || {
        let mut reader = BufReader::new(stdout);
        loop {
            match read_message(&mut reader) {
                Ok(Some(message)) => {
                    if let Some(method) = message.get("method").and_then(Value::as_str) {
                        let id = message.get("id").cloned();
                        if method == "textDocument/publishDiagnostics" {
                            if let Some(params) = message.get("params") {
                                if let Some(uri) = params.get("uri").and_then(Value::as_str) {
                                    let list = params
                                        .get("diagnostics")
                                        .cloned()
                                        .unwrap_or_else(|| json!([]));
                                    let mut store = diagnostics
                                        .lock()
                                        .unwrap_or_else(|error| error.into_inner());
                                    store.latest.insert(uri.to_string(), list);
                                    *store.events.entry(uri.to_string()).or_insert(0) += 1;
                                }
                            }
                            continue;
                        }
                        if let Some(id) = id {
                            let result = reply_for_server_request(method, message.get("params"));
                            let response = json!({
                                "jsonrpc": "2.0",
                                "id": id,
                                "result": result,
                            });
                            let _ = write_message(&stdin, &response);
                        }
                        continue;
                    }
                    if sender.send(ReaderEvent::Message(message)).is_err() {
                        break;
                    }
                }
                Ok(None) => {
                    let _ = sender.send(ReaderEvent::Closed("server closed stdout".to_string()));
                    break;
                }
                Err(error) => {
                    let _ = sender.send(ReaderEvent::Closed(error.to_string()));
                    break;
                }
            }
        }
    });
}

fn merge_initialization(base: &mut Value, overlay: &Value) {
    match (base, overlay) {
        (Value::Object(base), Value::Object(overlay)) => {
            for (key, value) in overlay {
                match base.get_mut(key) {
                    Some(existing) => merge_initialization(existing, value),
                    None => {
                        base.insert(key.clone(), value.clone());
                    }
                }
            }
        }
        (base, overlay) => *base = overlay.clone(),
    }
}

struct Client {
    config: ServerConfig,
    workspace: PathBuf,
    root_uri: String,
    child: Child,
    stdin: Arc<Mutex<ChildStdin>>,
    receiver: Receiver<ReaderEvent>,
    diagnostics: Arc<Mutex<DiagnosticStore>>,
    next_id: u64,
    opened: HashMap<String, i64>,
    capabilities: Value,
}

impl Client {
    fn start(config: ServerConfig, workspace: &Path) -> Result<Self> {
        let program = config
            .command
            .first()
            .cloned()
            .ok_or_else(|| anyhow!("LSP server {:?} has no command", config.id))?;
        let mut command = Command::new(&program);
        command
            .args(&config.command[1..])
            .current_dir(workspace)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        for (key, value) in &config.env {
            command.env(key, value);
        }
        let mut child = command
            .spawn()
            .with_context(|| format!("failed to start LSP server {:?} ({program})", config.id))?;
        let stdin =
            Arc::new(Mutex::new(child.stdin.take().ok_or_else(|| {
                anyhow!("LSP server {:?} has no stdin", config.id)
            })?));
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| anyhow!("LSP server {:?} has no stdout", config.id))?;
        let diagnostics = Arc::new(Mutex::new(DiagnosticStore::default()));
        let (sender, receiver) = mpsc::channel();
        spawn_reader(stdout, stdin.clone(), diagnostics.clone(), sender);
        let root_uri = file_uri(workspace);
        let mut client = Self {
            config,
            workspace: workspace.to_path_buf(),
            root_uri,
            child,
            stdin,
            receiver,
            diagnostics,
            next_id: 1,
            opened: HashMap::new(),
            capabilities: Value::Null,
        };
        client.initialize()?;
        Ok(client)
    }

    fn alive(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(None))
    }

    fn send_request(&mut self, method: &str, params: Value, timeout: Duration) -> Result<Value> {
        let id = self.next_id;
        self.next_id += 1;
        write_message(
            &self.stdin,
            &json!({
                "jsonrpc": "2.0",
                "id": id,
                "method": method,
                "params": params,
            }),
        )?;
        let deadline = Instant::now() + timeout;
        loop {
            let remaining = deadline
                .checked_duration_since(Instant::now())
                .ok_or_else(|| anyhow!("LSP {method} timed out after {timeout:?}"))?;
            match self.receiver.recv_timeout(remaining) {
                Ok(ReaderEvent::Message(message)) => {
                    if message.get("id").and_then(Value::as_u64) == Some(id) {
                        if let Some(error) = message.get("error") {
                            bail!("LSP {method} failed: {error}");
                        }
                        return Ok(message.get("result").cloned().unwrap_or(Value::Null));
                    }
                }
                Ok(ReaderEvent::Closed(reason)) => {
                    bail!("LSP server {:?} closed: {reason}", self.config.id)
                }
                Err(RecvTimeoutError::Timeout) => {
                    bail!("LSP {method} timed out after {timeout:?}")
                }
                Err(RecvTimeoutError::Disconnected) => {
                    bail!("LSP server {:?} exited", self.config.id)
                }
            }
        }
    }

    fn send_notification(&self, method: &str, params: Value) -> Result<()> {
        write_message(
            &self.stdin,
            &json!({
                "jsonrpc": "2.0",
                "method": method,
                "params": params,
            }),
        )
    }

    fn initialize(&mut self) -> Result<()> {
        let mut params = json!({
            "processId": std::process::id(),
            "rootUri": self.root_uri,
            "workspaceFolders": [{
                "uri": self.root_uri,
                "name": self.workspace.file_name().and_then(|name| name.to_str()).unwrap_or("workspace"),
            }],
            "capabilities": {
                "workspace": {
                    "workspaceFolders": true,
                    "configuration": false,
                    "symbol": { "symbolKind": { "valueSet": [1,2,3,4,5,6,7,8,9,10,11,12,13,14,15,16,17,18,19,20,21,22,23,24,25,26] } },
                },
                "textDocument": {
                    "synchronization": { "dynamicRegistration": false, "willSave": false, "didSave": true },
                    "publishDiagnostics": { "relatedInformation": true, "versionSupport": false },
                    "hover": { "contentFormat": ["markdown", "plaintext"] },
                    "definition": { "linkSupport": false },
                    "declaration": { "linkSupport": false },
                    "typeDefinition": { "linkSupport": false },
                    "implementation": { "linkSupport": false },
                    "references": {},
                    "documentSymbol": { "hierarchicalDocumentSymbolSupport": true },
                    "symbol": { "symbolKind": { "valueSet": [1,2,3,4,5,6,7,8,9,10,11,12,13,14,15,16,17,18,19,20,21,22,23,24,25,26] } },
                    "codeAction": { "codeActionLiteralSupport": { "codeActionKind": { "valueSet": ["quickfix", "refactor"] } } },
                    "rename": { "prepareSupport": true },
                    "formatting": {},
                    "completion": { "completionItem": { "snippetSupport": false } },
                    "diagnostic": { "dynamicRegistration": false }
                },
                "window": { "workDoneProgress": false }
            }
        });
        if let Some(initialization) = &self.config.initialization {
            merge_initialization(&mut params, initialization);
        }
        let result = self.send_request("initialize", params, INIT_TIMEOUT)?;
        self.capabilities = result.get("capabilities").cloned().unwrap_or(Value::Null);
        self.send_notification("initialized", json!({}))?;
        Ok(())
    }

    fn open_or_update(&mut self, uri: &str, path: &Path, text: &str) -> Result<()> {
        let version = {
            let entry = self.opened.entry(uri.to_string()).or_insert(0);
            *entry += 1;
            *entry
        };
        if version == 1 {
            self.send_notification(
                "textDocument/didOpen",
                json!({
                    "textDocument": {
                        "uri": uri,
                        "languageId": language_id_for(path),
                        "version": version,
                        "text": text,
                    }
                }),
            )
        } else {
            self.send_notification(
                "textDocument/didChange",
                json!({
                    "textDocument": { "uri": uri, "version": version },
                    "contentChanges": [{ "text": text }],
                }),
            )
        }
    }

    fn diagnostic_snapshot(&self, uri: &str) -> (u64, Value) {
        let store = self
            .diagnostics
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        (
            *store.events.get(uri).unwrap_or(&0),
            store.latest.get(uri).cloned().unwrap_or(Value::Null),
        )
    }

    fn wait_diagnostics(&self, uri: &str, baseline: u64) -> Value {
        let deadline = Instant::now() + DIAGNOSTICS_TIMEOUT;
        loop {
            let (count, latest) = self.diagnostic_snapshot(uri);
            if count > baseline {
                return latest;
            }
            let now = Instant::now();
            if now >= deadline {
                return if latest.is_null() { json!([]) } else { latest };
            }
            let remaining = (deadline - now).min(Duration::from_millis(50));
            std::thread::sleep(remaining);
        }
    }

    fn query(
        &mut self,
        file: &Path,
        relative: &str,
        operation: &'static str,
        line: u32,
        character: u32,
        query: Option<&str>,
    ) -> Result<Value> {
        let text = std::fs::read_to_string(file)
            .with_context(|| format!("cannot read {relative} as UTF-8 text"))?;
        let uri = file_uri(file);
        let baseline = self.diagnostic_snapshot(&uri).0;
        self.open_or_update(&uri, file, &text)?;
        let position = json!({
            "line": line.saturating_sub(1),
            "character": character.saturating_sub(1),
        });
        let text_document = json!({ "uri": uri });
        let result = match operation {
            "hover" => self.send_request(
                "textDocument/hover",
                json!({ "textDocument": text_document, "position": position }),
                QUERY_TIMEOUT,
            )?,
            "definition" => self.send_request(
                "textDocument/definition",
                json!({ "textDocument": text_document, "position": position }),
                QUERY_TIMEOUT,
            )?,
            "declaration" => self.send_request(
                "textDocument/declaration",
                json!({ "textDocument": text_document, "position": position }),
                QUERY_TIMEOUT,
            )?,
            "type_definition" => self.send_request(
                "textDocument/typeDefinition",
                json!({ "textDocument": text_document, "position": position }),
                QUERY_TIMEOUT,
            )?,
            "implementation" => self.send_request(
                "textDocument/implementation",
                json!({ "textDocument": text_document, "position": position }),
                QUERY_TIMEOUT,
            )?,
            "references" => self.send_request(
                "textDocument/references",
                json!({
                    "textDocument": text_document,
                    "position": position,
                    "context": { "includeDeclaration": true }
                }),
                QUERY_TIMEOUT,
            )?,
            "symbols" => self.send_request(
                "textDocument/documentSymbol",
                json!({ "textDocument": text_document }),
                QUERY_TIMEOUT,
            )?,
            "workspace_symbol" => self.send_request(
                "workspace/symbol",
                json!({ "query": query.unwrap_or("") }),
                QUERY_TIMEOUT,
            )?,
            "diagnostics" => {
                let mut result = self.wait_diagnostics(&uri, baseline);
                let empty = result
                    .as_array()
                    .map(Vec::is_empty)
                    .unwrap_or_else(|| result.is_null());
                let supports_pull = self
                    .capabilities
                    .get("diagnosticProvider")
                    .is_some_and(|value| !value.is_null());
                if empty && supports_pull {
                    if let Ok(pulled) = self.send_request(
                        "textDocument/diagnostic",
                        json!({ "textDocument": text_document }),
                        QUERY_TIMEOUT,
                    ) {
                        if let Some(items) = pulled.get("items") {
                            result = items.clone();
                        }
                    }
                }
                result
            }
            "code_action" => {
                let (_count, diagnostics) = self.diagnostic_snapshot(&uri);
                let diagnostics = if diagnostics.is_null() {
                    json!([])
                } else {
                    diagnostics
                };
                self.send_request(
                    "textDocument/codeAction",
                    json!({
                        "textDocument": text_document,
                        "range": { "start": position, "end": position },
                        "context": { "diagnostics": diagnostics }
                    }),
                    QUERY_TIMEOUT,
                )?
            }
            "rename" => {
                let new_name = query
                    .filter(|value| !value.trim().is_empty())
                    .ok_or_else(|| anyhow!("rename requires a non-empty new name"))?;
                self.send_request(
                    "textDocument/rename",
                    json!({
                        "textDocument": text_document,
                        "position": position,
                        "newName": new_name
                    }),
                    QUERY_TIMEOUT,
                )?
            }
            "prepare_rename" => self.send_request(
                "textDocument/prepareRename",
                json!({ "textDocument": text_document, "position": position }),
                QUERY_TIMEOUT,
            )?,
            "formatting" => self.send_request(
                "textDocument/formatting",
                json!({
                    "textDocument": text_document,
                    "options": { "tabSize": 4, "insertSpaces": true }
                }),
                QUERY_TIMEOUT,
            )?,
            "completion" => self.send_request(
                "textDocument/completion",
                json!({ "textDocument": text_document, "position": position }),
                QUERY_TIMEOUT,
            )?,
            other => bail!("unsupported LSP operation {other:?}"),
        };
        Ok(json!({
            "server": self.config.id,
            "source": self.config.source,
            "operation": operation,
            "path": relative,
            "line": line,
            "character": character,
            "result": result,
        }))
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Persistent LSP client manager. One server process per workspace/server id/command.
#[derive(Default)]
pub struct Manager {
    clients: Mutex<HashMap<String, Arc<Mutex<Client>>>>,
}

impl Manager {
    pub fn new() -> Self {
        Self::default()
    }

    fn workspace_key(root: &Path) -> String {
        root.to_string_lossy().into_owned()
    }

    fn client_key(root: &Path, server: &ServerConfig) -> String {
        format!(
            "{}|{}|{}",
            Self::workspace_key(root),
            server.id,
            server.command.join("\u{0}")
        )
    }

    fn is_running(&self, root: &Path, server: &ServerConfig) -> bool {
        let prefix = format!("{}|{}|", Self::workspace_key(root), server.id);
        let clients = self
            .clients
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        for (key, client) in clients.iter() {
            if !key.starts_with(&prefix) {
                continue;
            }
            let mut guard = client.lock().unwrap_or_else(|error| error.into_inner());
            if guard.alive() {
                return true;
            }
        }
        false
    }

    /// Whether the workspace has LSP enabled and at least one usable server.
    pub fn available(&self, workspace: &Path) -> bool {
        let Ok(root) = canonical_workspace(workspace) else {
            return false;
        };
        let Ok(config) = resolve_config(&root) else {
            return false;
        };
        config.enabled
            && config
                .servers
                .iter()
                .any(|server| server.available && !server.disabled)
    }

    /// Best-effort diagnostics used to annotate edits when the project configures LSP.
    pub fn diagnostics(&self, workspace: &Path, path: &str) -> Result<Value> {
        self.query(workspace, &LspQuery::new("diagnostics", path))
    }

    /// Return configuration, availability and running state for LSP servers.
    pub fn status(&self, workspace: &Path) -> Result<Value> {
        let root = canonical_workspace(workspace)?;
        let config = resolve_config(&root)?;
        let mut servers = Vec::new();
        for server in &config.servers {
            servers.push(json!({
                "id": server.id,
                "source": server.source,
                "command": server.command,
                "extensions": server.extensions,
                "available": server.available,
                "disabled": server.disabled,
                "running": self.is_running(&root, server),
            }));
        }
        Ok(json!({
            "workspace": root.to_string_lossy(),
            "enabled": config.enabled,
            "servers": servers,
        }))
    }

    /// Execute one LSP query against a persistent per-workspace server process.
    pub fn query(&self, workspace: &Path, request: &LspQuery) -> Result<Value> {
        let root = canonical_workspace(workspace)?;
        let config = resolve_config(&root)?;
        if !config.enabled {
            bail!("LSP is disabled in configuration (lsp: false)");
        }
        let operation = canonical_operation(&request.operation)?;
        let (file, relative) = resolve_file(&root, &request.path)?;
        let server = select_server(&config, &file, request.server.as_deref())?.clone();
        let key = Self::client_key(&root, &server);

        let client = {
            let mut clients = self
                .clients
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            // Drop stale processes for the same workspace/server with an older command.
            let prefix = format!("{}|{}|", Self::workspace_key(&root), server.id);
            clients.retain(|existing, _| existing == &key || !existing.starts_with(&prefix));
            if let Some(client) = clients.get(&key) {
                client.clone()
            } else {
                let mut fresh = Client::start(server.clone(), &root)?;
                // Sanity: the process stayed alive after initialize.
                if !fresh.alive() {
                    bail!("LSP server {:?} exited during initialization", server.id);
                }
                let client = Arc::new(Mutex::new(fresh));
                clients.insert(key.clone(), client.clone());
                client
            }
        };

        let line = request.line.unwrap_or(1).max(1);
        let character = request.character.unwrap_or(1).max(1);
        let result = {
            let mut guard = client.lock().unwrap_or_else(|error| error.into_inner());
            guard.query(
                &file,
                &relative,
                operation,
                line,
                character,
                request.query.as_deref(),
            )
        };
        if result.is_err() {
            let mut clients = self
                .clients
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            clients.remove(&key);
        }
        result
    }
}

impl Drop for Manager {
    fn drop(&mut self) {
        let mut clients = self
            .clients
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        for (_, client) in clients.drain() {
            if let Ok(mut guard) = client.lock() {
                let _ = guard.child.kill();
                let _ = guard.child.wait();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_workspace() -> tempfile::TempDir {
        tempfile::tempdir().unwrap()
    }

    #[test]
    fn extension_and_language_mapping_is_normalized() {
        assert_eq!(normalize_extension("RS"), ".rs");
        assert_eq!(normalize_extension(".Ts"), ".ts");
        assert_eq!(language_id_for(Path::new("a.rs")), "rust");
        assert_eq!(language_id_for(Path::new("a.tsx")), "typescriptreact");
        assert_eq!(language_id_for(Path::new("a.unknown")), "plaintext");
    }

    #[test]
    fn file_uri_percent_encodes_spaces() {
        let uri = file_uri(Path::new("/tmp/hello world/a+b.rs"));
        assert_eq!(uri, "file:///tmp/hello%20world/a+b.rs");
    }

    #[test]
    fn resolve_file_rejects_traversal_and_symlink_escape() {
        let dir = temp_workspace();
        let root = canonical_workspace(dir.path()).unwrap();
        std::fs::write(root.join("ok.txt"), "hello").unwrap();
        let (path, relative) = resolve_file(&root, "ok.txt").unwrap();
        assert_eq!(relative, "ok.txt");
        assert!(path.starts_with(&root));
        assert!(resolve_file(&root, "../outside.txt").is_err());
        assert!(resolve_file(&root, "/etc/passwd").is_err());

        let outside = tempfile::tempdir().unwrap();
        std::fs::write(outside.path().join("secret.txt"), "secret").unwrap();
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(outside.path().join("secret.txt"), root.join("link.txt"))
                .unwrap();
            let error = resolve_file(&root, "link.txt").unwrap_err().to_string();
            assert!(error.contains("escapes"), "{error}");
        }
    }

    #[test]
    fn status_lists_configured_and_builtin_servers_and_honors_disable() {
        let dir = temp_workspace();
        std::fs::write(
            dir.path().join("aflyx.json"),
            json!({
                "lsp": {
                    "mock": {
                        "command": ["sh", "-c", "exit 0"],
                        "extensions": [".txt", "md"]
                    },
                    "rust-analyzer": { "disabled": true }
                }
            })
            .to_string(),
        )
        .unwrap();
        let manager = Manager::new();
        let status = manager.status(dir.path()).unwrap();
        assert_eq!(status["enabled"], true);
        let servers = status["servers"].as_array().unwrap();
        let mock = servers
            .iter()
            .find(|server| server["id"] == "mock")
            .expect("mock server");
        assert_eq!(mock["source"], "config");
        assert_eq!(mock["disabled"], false);
        assert_eq!(mock["extensions"], json!([".txt", ".md"]));
        assert_eq!(mock["running"], false);
        // Configured disabled overrides the builtin entry (no duplicate id).
        let rust = servers
            .iter()
            .filter(|server| server["id"] == "rust-analyzer")
            .collect::<Vec<_>>();
        assert_eq!(rust.len(), 1);
        assert_eq!(rust[0]["disabled"], true);
        assert_eq!(rust[0]["available"], false);
        // Unconfigured builtins are listed.
        assert!(
            servers
                .iter()
                .any(|server| server["id"] == "python" && server["source"] == "builtin")
        );

        // lsp: false disables everything.
        std::fs::write(
            dir.path().join("aflyx.json"),
            json!({ "lsp": false }).to_string(),
        )
        .unwrap();
        let disabled = manager.status(dir.path()).unwrap();
        assert_eq!(disabled["enabled"], false);
        assert!(disabled["servers"].as_array().unwrap().is_empty());
    }

    #[test]
    fn invalid_config_and_empty_command_fail_closed() {
        let dir = temp_workspace();
        std::fs::write(
            dir.path().join("aflyx.json"),
            json!({ "lsp": { "broken": { "command": [] } } }).to_string(),
        )
        .unwrap();
        let manager = Manager::new();
        let error = manager.status(dir.path()).unwrap_err().to_string();
        assert!(error.contains("invalid command"), "{error}");

        // Malformed JSON is reported as a configuration error, never ignored.
        std::fs::write(dir.path().join("aflyx.json"), "{ not json").unwrap();
        assert!(manager.status(dir.path()).is_err());
    }

    #[test]
    fn query_reports_missing_server_and_unsupported_operations() {
        let dir = temp_workspace();
        std::fs::write(dir.path().join("main.rs"), "fn main() {}").unwrap();
        std::fs::write(dir.path().join("notes.unknown"), "plain").unwrap();
        let manager = Manager::new();
        let request = LspQuery::new("hover", "notes.unknown");
        let error = manager.query(dir.path(), &request).unwrap_err().to_string();
        assert!(error.contains("no LSP server"), "{error}");

        // Configure a server whose binary is missing; selecting it gives a clear error.
        std::fs::write(
            dir.path().join("aflyx.json"),
            json!({
                "lsp": {
                    "missing": {
                        "command": ["aflyx-definitely-missing-lsp"],
                        "extensions": [".rs"]
                    }
                }
            })
            .to_string(),
        )
        .unwrap();
        let request = LspQuery::new("hover", "main.rs").with_server(Some("missing".into()));
        let error = manager.query(dir.path(), &request).unwrap_err().to_string();
        assert!(error.contains("not installed"), "{error}");

        let error = manager
            .query(
                dir.path(),
                &LspQuery::new("not-an-op", "main.rs").with_server(Some("missing".into())),
            )
            .unwrap_err()
            .to_string();
        assert!(error.contains("unsupported LSP operation"), "{error}");

        let error = manager
            .query(
                dir.path(),
                &LspQuery::new("rename", "main.rs").with_server(Some("missing".into())),
            )
            .unwrap_err()
            .to_string();
        assert!(error.contains("not installed"), "{error}");
    }
}
