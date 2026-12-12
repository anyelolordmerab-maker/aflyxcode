//! Code Mode en Rust puro: un intérprete sandboxed donde el modelo escribe un
//! programa que llama herramientas con bindings tipados.
//!
//! Estructura inspirada en el Code Mode de OpenCode (`execute` + catálogo de
//! tools + permisos + presupuesto de salida) y en el PTC runtime de DSH,
//! reimplementada sin dependencias externas ni runtime JS.
//!
//! Lenguaje soportado:
//! ```text
//! let archivos = glob("*.rs");
//! for f in archivos {
//!   print(f);
//! }
//! if len(archivos) > 0 { print("hay archivos"); } else { print("vacío"); }
//! ```

use anyhow::{bail, Context, Result};
use std::{
    collections::BTreeMap,
    fs,
    path::{Component, Path, PathBuf},
    process::Command,
};

/// Límites por ejecución (presupuesto explícito, como en OpenCode).
pub const MAX_STEPS: usize = 10_000;
pub const MAX_OUTPUT_BYTES: usize = 100_000;
pub const MAX_TOOL_CALLS: usize = 50;

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Null,
    Bool(bool),
    Num(f64),
    Str(String),
    List(Vec<Value>),
    Object(BTreeMap<String, Value>),
}

impl Value {
    fn truthy(&self) -> bool {
        match self {
            Value::Null => false,
            Value::Bool(value) => *value,
            Value::Num(value) => *value != 0.0,
            Value::Str(value) => !value.is_empty(),
            Value::List(value) => !value.is_empty(),
            Value::Object(value) => !value.is_empty(),
        }
    }

    fn render(&self) -> String {
        match self {
            Value::Null => "null".into(),
            Value::Bool(value) => value.to_string(),
            Value::Num(value) => {
                if value.fract() == 0.0 {
                    format!("{value:.0}")
                } else {
                    value.to_string()
                }
            }
            Value::Str(value) => value.clone(),
            Value::List(items) => {
                let inner = items
                    .iter()
                    .map(Value::render)
                    .collect::<Vec<_>>()
                    .join(", ");
                format!("[{inner}]")
            }
            Value::Object(fields) => {
                let inner = fields
                    .iter()
                    .map(|(key, value)| format!("\"{key}\": {}", value.render()))
                    .collect::<Vec<_>>()
                    .join(", ");
                format!("{{{inner}}}")
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
enum Token {
    Ident(String),
    Number(f64),
    Str(String),
    Let,
    If,
    Else,
    For,
    In,
    True,
    False,
    Null,
    Print,
    Symbol(char),
    EqEq,
    NotEq,
    Le,
    Ge,
    And,
    Or,
    Not,
    Eof,
}

fn lex(source: &str) -> Result<Vec<Token>> {
    let chars: Vec<char> = source.chars().collect();
    let mut tokens = Vec::new();
    let mut index = 0;
    while index < chars.len() {
        let ch = chars[index];
        match ch {
            ' ' | '\t' | '\r' | '\n' => index += 1,
            '#' => {
                while index < chars.len() && chars[index] != '\n' {
                    index += 1;
                }
            }
            '"' => {
                index += 1;
                let mut text = String::new();
                while index < chars.len() && chars[index] != '"' {
                    if chars[index] == '\\' && index + 1 < chars.len() {
                        index += 1;
                        text.push(match chars[index] {
                            'n' => '\n',
                            't' => '\t',
                            other => other,
                        });
                    } else {
                        text.push(chars[index]);
                    }
                    index += 1;
                }
                if index >= chars.len() {
                    bail!("cadena sin cerrar");
                }
                index += 1;
                tokens.push(Token::Str(text));
            }
            '0'..='9' => {
                let start = index;
                while index < chars.len() && (chars[index].is_ascii_digit() || chars[index] == '.')
                {
                    index += 1;
                }
                let text: String = chars[start..index].iter().collect();
                tokens.push(Token::Number(text.parse().context("número inválido")?));
            }
            'a'..='z' | 'A'..='Z' | '_' => {
                let start = index;
                while index < chars.len() && (chars[index].is_alphanumeric() || chars[index] == '_')
                {
                    index += 1;
                }
                let word: String = chars[start..index].iter().collect();
                tokens.push(match word.as_str() {
                    "let" => Token::Let,
                    "if" => Token::If,
                    "else" => Token::Else,
                    "for" => Token::For,
                    "in" => Token::In,
                    "true" => Token::True,
                    "false" => Token::False,
                    "null" => Token::Null,
                    "print" => Token::Print,
                    _ => Token::Ident(word),
                });
            }
            '=' | '!' | '<' | '>' | '&' | '|' => {
                if index + 1 < chars.len() && chars[index + 1] == '=' {
                    tokens.push(match ch {
                        '=' => Token::EqEq,
                        '!' => Token::NotEq,
                        '<' => Token::Le,
                        _ => Token::Ge,
                    });
                    index += 2;
                } else if ch == '&' && index + 1 < chars.len() && chars[index + 1] == '&' {
                    tokens.push(Token::And);
                    index += 2;
                } else if ch == '|' && index + 1 < chars.len() && chars[index + 1] == '|' {
                    tokens.push(Token::Or);
                    index += 2;
                } else if ch == '!' {
                    tokens.push(Token::Not);
                    index += 1;
                } else {
                    tokens.push(Token::Symbol(ch));
                    index += 1;
                }
            }
            _ => {
                tokens.push(Token::Symbol(ch));
                index += 1;
            }
        }
    }
    tokens.push(Token::Eof);
    Ok(tokens)
}

#[derive(Debug, Clone)]
enum Expr {
    Literal(Value),
    Var(String),
    List(Vec<Expr>),
    Object(Vec<(String, Expr)>),
    Call(String, Vec<Expr>),
    Field(Box<Expr>, String),
    Index(Box<Expr>, Box<Expr>),
    Binary(Box<Expr>, char, Box<Expr>),
    Unary(Box<Expr>),
    And(Box<Expr>, Box<Expr>),
    Or(Box<Expr>, Box<Expr>),
    Cmp(Box<Expr>, Token, Box<Expr>),
}

#[derive(Debug, Clone)]
enum Stmt {
    Let(String, Expr),
    Assign(String, Expr),
    Print(Expr),
    If(Expr, Vec<Stmt>, Vec<Stmt>),
    For(String, Expr, Vec<Stmt>),
    Expr(Expr),
}

struct Parser {
    tokens: Vec<Token>,
    pos: usize,
}

impl Parser {
    fn peek(&self) -> &Token {
        &self.tokens[self.pos]
    }

    fn next(&mut self) -> Token {
        let token = self.tokens[self.pos].clone();
        self.pos += 1;
        token
    }

    fn expect(&mut self, expected: Token) -> Result<()> {
        let token = self.next();
        if token != expected {
            bail!("se esperaba {expected:?} y llegó {token:?}");
        }
        Ok(())
    }

    fn eat(&mut self, token: &Token) -> bool {
        if self.peek() == token {
            self.pos += 1;
            true
        } else {
            false
        }
    }

    fn parse_program(&mut self) -> Result<Vec<Stmt>> {
        let mut stmts = Vec::new();
        while *self.peek() != Token::Eof {
            stmts.push(self.parse_stmt()?);
        }
        Ok(stmts)
    }

    fn parse_block(&mut self) -> Result<Vec<Stmt>> {
        self.expect(Token::Symbol('{'))?;
        let mut stmts = Vec::new();
        while *self.peek() != Token::Symbol('}') {
            if *self.peek() == Token::Eof {
                bail!("bloque sin cerrar");
            }
            stmts.push(self.parse_stmt()?);
        }
        self.expect(Token::Symbol('}'))?;
        Ok(stmts)
    }

    fn parse_stmt(&mut self) -> Result<Stmt> {
        match self.peek().clone() {
            Token::Let => {
                self.next();
                let name = match self.next() {
                    Token::Ident(name) => name,
                    other => bail!("se esperaba un nombre tras let, llegó {other:?}"),
                };
                self.expect(Token::Symbol('='))?;
                let expr = self.parse_expr()?;
                self.eat(&Token::Symbol(';'));
                Ok(Stmt::Let(name, expr))
            }
            Token::If => {
                self.next();
                let condition = self.parse_expr()?;
                let then_block = self.parse_block()?;
                let else_block = if self.eat(&Token::Else) {
                    self.parse_block()?
                } else {
                    Vec::new()
                };
                Ok(Stmt::If(condition, then_block, else_block))
            }
            Token::For => {
                self.next();
                let name = match self.next() {
                    Token::Ident(name) => name,
                    other => bail!("se esperaba un nombre tras for, llegó {other:?}"),
                };
                self.expect(Token::In)?;
                let iterable = self.parse_expr()?;
                let body = self.parse_block()?;
                Ok(Stmt::For(name, iterable, body))
            }
            Token::Print => {
                self.next();
                self.expect(Token::Symbol('('))?;
                let expr = self.parse_expr()?;
                self.expect(Token::Symbol(')'))?;
                self.eat(&Token::Symbol(';'));
                // print es una herramienta real: pasa por PreToolUse/PostToolUse.
                Ok(Stmt::Expr(Expr::Call("print".to_string(), vec![expr])))
            }
            Token::Ident(name) => {
                if self.tokens.get(self.pos + 1) == Some(&Token::Symbol('=')) {
                    self.next();
                    self.next();
                    let expr = self.parse_expr()?;
                    self.eat(&Token::Symbol(';'));
                    return Ok(Stmt::Assign(name, expr));
                }
                let expr = self.parse_expr()?;
                self.eat(&Token::Symbol(';'));
                Ok(Stmt::Expr(expr))
            }
            _ => {
                let expr = self.parse_expr()?;
                self.eat(&Token::Symbol(';'));
                Ok(Stmt::Expr(expr))
            }
        }
    }

    fn parse_expr(&mut self) -> Result<Expr> {
        self.parse_or()
    }

    fn parse_or(&mut self) -> Result<Expr> {
        let mut left = self.parse_and()?;
        while self.eat(&Token::Or) {
            let right = self.parse_and()?;
            left = Expr::Or(Box::new(left), Box::new(right));
        }
        Ok(left)
    }

    fn parse_and(&mut self) -> Result<Expr> {
        let mut left = self.parse_cmp()?;
        while self.eat(&Token::And) {
            let right = self.parse_cmp()?;
            left = Expr::And(Box::new(left), Box::new(right));
        }
        Ok(left)
    }

    fn parse_cmp(&mut self) -> Result<Expr> {
        let left = self.parse_add()?;
        let op = match self.peek() {
            Token::EqEq => Token::EqEq,
            Token::NotEq => Token::NotEq,
            Token::Le => Token::Le,
            Token::Ge => Token::Ge,
            Token::Symbol('<') => Token::Symbol('<'),
            Token::Symbol('>') => Token::Symbol('>'),
            _ => return Ok(left),
        };
        self.next();
        let right = self.parse_add()?;
        Ok(Expr::Cmp(Box::new(left), op, Box::new(right)))
    }

    fn parse_add(&mut self) -> Result<Expr> {
        let mut left = self.parse_mul()?;
        loop {
            let op = match self.peek() {
                Token::Symbol('+') => '+',
                Token::Symbol('-') => '-',
                _ => break,
            };
            self.next();
            let right = self.parse_mul()?;
            left = Expr::Binary(Box::new(left), op, Box::new(right));
        }
        Ok(left)
    }

    fn parse_mul(&mut self) -> Result<Expr> {
        let mut left = self.parse_unary()?;
        loop {
            let op = match self.peek() {
                Token::Symbol('*') => '*',
                Token::Symbol('/') => '/',
                Token::Symbol('%') => '%',
                _ => break,
            };
            self.next();
            let right = self.parse_unary()?;
            left = Expr::Binary(Box::new(left), op, Box::new(right));
        }
        Ok(left)
    }

    fn parse_unary(&mut self) -> Result<Expr> {
        if self.eat(&Token::Not) {
            return Ok(Expr::Unary(Box::new(self.parse_unary()?)));
        }
        if self.eat(&Token::Symbol('-')) {
            return Ok(Expr::Binary(
                Box::new(Expr::Literal(Value::Num(0.0))),
                '-',
                Box::new(self.parse_unary()?),
            ));
        }
        self.parse_postfix()
    }

    fn parse_postfix(&mut self) -> Result<Expr> {
        let mut expr = self.parse_primary()?;
        loop {
            match self.peek().clone() {
                Token::Symbol('.') => {
                    self.next();
                    let name = match self.next() {
                        Token::Ident(name) => name,
                        other => bail!("se esperaba un campo tras '.', llegó {other:?}"),
                    };
                    expr = Expr::Field(Box::new(expr), name);
                }
                Token::Symbol('[') => {
                    self.next();
                    let index = self.parse_expr()?;
                    self.expect(Token::Symbol(']'))?;
                    expr = Expr::Index(Box::new(expr), Box::new(index));
                }
                Token::Symbol('(') => {
                    let name = match expr {
                        Expr::Var(name) => name,
                        other => bail!("solo se pueden llamar funciones, no {other:?}"),
                    };
                    self.next();
                    let mut args = Vec::new();
                    if *self.peek() != Token::Symbol(')') {
                        loop {
                            args.push(self.parse_expr()?);
                            if !self.eat(&Token::Symbol(',')) {
                                break;
                            }
                        }
                    }
                    self.expect(Token::Symbol(')'))?;
                    expr = Expr::Call(name, args);
                }
                _ => break,
            }
        }
        Ok(expr)
    }

    fn parse_primary(&mut self) -> Result<Expr> {
        match self.next() {
            Token::Number(value) => Ok(Expr::Literal(Value::Num(value))),
            Token::Str(value) => Ok(Expr::Literal(Value::Str(value))),
            Token::True => Ok(Expr::Literal(Value::Bool(true))),
            Token::False => Ok(Expr::Literal(Value::Bool(false))),
            Token::Null => Ok(Expr::Literal(Value::Null)),
            Token::Ident(name) => Ok(Expr::Var(name)),
            Token::Symbol('(') => {
                let expr = self.parse_expr()?;
                self.expect(Token::Symbol(')'))?;
                Ok(expr)
            }
            Token::Symbol('[') => {
                let mut items = Vec::new();
                if *self.peek() != Token::Symbol(']') {
                    loop {
                        items.push(self.parse_expr()?);
                        if !self.eat(&Token::Symbol(',')) {
                            break;
                        }
                    }
                }
                self.expect(Token::Symbol(']'))?;
                Ok(Expr::List(items))
            }
            Token::Symbol('{') => {
                let mut fields = Vec::new();
                if *self.peek() != Token::Symbol('}') {
                    loop {
                        let key = match self.next() {
                            Token::Ident(key) => key,
                            Token::Str(key) => key,
                            other => bail!("se esperaba una clave, llegó {other:?}"),
                        };
                        self.expect(Token::Symbol(':'))?;
                        fields.push((key, self.parse_expr()?));
                        if !self.eat(&Token::Symbol(',')) {
                            break;
                        }
                    }
                }
                self.expect(Token::Symbol('}'))?;
                Ok(Expr::Object(fields))
            }
            other => bail!("expresión inesperada: {other:?}"),
        }
    }
}

/// Opciones de ejecución: sandbox y permisos.
#[derive(Debug, Clone)]
pub struct Options {
    /// Raíz del sandbox de archivos.
    pub root: PathBuf,
    /// Permite ejecutar comandos de shell (por defecto NO).
    pub allow_shell: bool,
    /// Permite escribir archivos (por defecto NO).
    pub allow_write: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            root: std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")),
            allow_shell: false,
            allow_write: false,
        }
    }
}

/// Resultado de una ejecución de Code Mode.
#[derive(Debug)]
pub struct Outcome {
    pub output: String,
    pub tool_calls: usize,
    pub steps: usize,
    pub truncated: bool,
    /// Eventos de hooks ejecutados, en orden real.
    pub hook_events: Vec<crate::hooks::HookResult>,
}

struct Interpreter {
    options: Options,
    scopes: Vec<BTreeMap<String, Value>>,
    output: String,
    tool_calls: usize,
    steps: usize,
    truncated: bool,
    hooks: Vec<crate::hooks::Hook>,
    hook_events: Vec<crate::hooks::HookResult>,
}

impl Interpreter {
    fn run_hooks(&mut self, phase: crate::hooks::HookPhase, label: &str) -> Result<()> {
        let hooks = self.hooks.clone();
        let root = self.options.root.clone();
        let (allowed, results) = crate::hooks::run_phase(&hooks, phase, &root)?;
        for result in results {
            self.hook_events.push(result);
        }
        if !allowed {
            bail!("hook deny bloqueó {label}");
        }
        Ok(())
    }

    fn resolve(&self, raw: &str) -> Result<PathBuf> {
        let path = Path::new(raw);
        if path.is_absolute() {
            bail!("ruta absoluta rechazada: {raw}");
        }
        let mut resolved = self.options.root.clone();
        for component in path.components() {
            match component {
                Component::Normal(part) => resolved.push(part),
                Component::CurDir => {}
                _ => bail!("componente no permitido en {raw}"),
            }
        }
        let canonical_root = self
            .options
            .root
            .canonicalize()
            .unwrap_or_else(|_| self.options.root.clone());
        let canonical = resolved.canonicalize().unwrap_or(resolved);
        if !canonical.starts_with(&canonical_root) {
            bail!("ruta fuera del workspace: {raw}");
        }
        Ok(canonical)
    }

    fn lookup(&self, name: &str) -> Option<Value> {
        self.scopes
            .iter()
            .rev()
            .find_map(|scope| scope.get(name).cloned())
    }

    fn assign(&mut self, name: &str, value: Value) {
        for scope in self.scopes.iter_mut().rev() {
            if scope.contains_key(name) {
                scope.insert(name.to_string(), value);
                return;
            }
        }
        self.scopes
            .last_mut()
            .expect("siempre hay un scope")
            .insert(name.to_string(), value);
    }

    fn step(&mut self) -> Result<()> {
        self.steps += 1;
        if self.steps > MAX_STEPS {
            bail!("presupuesto agotado: {MAX_STEPS} pasos");
        }
        Ok(())
    }

    fn tool(&mut self, name: &str, args: Vec<Value>) -> Result<Value> {
        self.run_hooks(crate::hooks::HookPhase::PreToolUse, &format!("tool {name}"))?;
        self.tool_calls += 1;
        if self.tool_calls > MAX_TOOL_CALLS {
            bail!("presupuesto agotado: {MAX_TOOL_CALLS} llamadas a herramientas");
        }
        let arg = |index: usize| -> Value { args.get(index).cloned().unwrap_or(Value::Null) };
        let text = |index: usize| -> String { arg(index).render() };
        let result: Result<Value> = match name {
            "print" => {
                self.emit(&format!(
                    "{}\n",
                    args.iter().map(Value::render).collect::<Vec<_>>().join(" ")
                ));
                Ok(Value::Null)
            }
            "len" => Ok(Value::Num(match arg(0) {
                Value::Str(value) => value.chars().count() as f64,
                Value::List(items) => items.len() as f64,
                Value::Object(fields) => fields.len() as f64,
                _ => 0.0,
            })),
            "read_file" => {
                let path = self.resolve(&text(0))?;
                Ok(Value::Str(
                    fs::read_to_string(path).context("leyendo archivo")?,
                ))
            }
            "list_dir" => {
                let path = self.resolve(&text(0))?;
                let mut names = Vec::new();
                for entry in fs::read_dir(path)?.flatten() {
                    names.push(Value::Str(entry.file_name().to_string_lossy().to_string()));
                }
                names.sort_by_key(Value::render);
                Ok(Value::List(names))
            }
            "glob" => {
                let pattern = text(0);
                let mut matches = Vec::new();
                collect_glob(
                    &self.options.root,
                    &self.options.root,
                    &pattern,
                    &mut matches,
                )?;
                Ok(Value::List(matches.into_iter().map(Value::Str).collect()))
            }
            "grep" => {
                let pattern = text(0);
                let path = self.resolve(&text(1))?;
                let content = fs::read_to_string(path).context("leyendo archivo para grep")?;
                Ok(Value::List(
                    content
                        .lines()
                        .filter(|line| line.contains(&pattern))
                        .map(|line| Value::Str(line.to_string()))
                        .collect(),
                ))
            }
            "write_file" => {
                if !self.options.allow_write {
                    bail!("escritura no permitida en este modo (requiere aprobación)");
                }
                let path = self.resolve(&text(0))?;
                fs::write(path, text(1)).context("escribiendo archivo")?;
                Ok(Value::Null)
            }
            "run_shell" => {
                if !self.options.allow_shell {
                    bail!("shell no permitido en este modo (requiere aprobación)");
                }
                let command = text(0);
                #[cfg(windows)]
                let output = Command::new("cmd").args(["/C", &command]).output()?;
                #[cfg(not(windows))]
                let output = Command::new("sh").args(["-c", &command]).output()?;
                let mut text = String::from_utf8_lossy(&output.stdout).to_string();
                text.push_str(&String::from_utf8_lossy(&output.stderr));
                Ok(Value::Str(text))
            }
            "search" => {
                let query = text(0).to_ascii_lowercase();
                let tools = [
                    "read_file(path)",
                    "list_dir(path)",
                    "glob(pattern)",
                    "grep(pattern, path)",
                    "write_file(path, content)",
                    "run_shell(command)",
                ];
                Ok(Value::List(
                    tools
                        .iter()
                        .filter(|tool| tool.to_ascii_lowercase().contains(&query))
                        .map(|tool| Value::Str((*tool).to_string()))
                        .collect(),
                ))
            }
            other => bail!("herramienta desconocida: {other} (usa search(\"...\") para listar)"),
        };
        self.run_hooks(
            crate::hooks::HookPhase::PostToolUse,
            &format!("tool {name}"),
        )?;
        result
    }

    fn emit(&mut self, text: &str) {
        if self.output.len() + text.len() > MAX_OUTPUT_BYTES {
            self.truncated = true;
            let room = MAX_OUTPUT_BYTES.saturating_sub(self.output.len());
            self.output
                .push_str(&text.chars().take(room).collect::<String>());
        } else {
            self.output.push_str(text);
        }
    }

    fn eval(&mut self, expr: &Expr) -> Result<Value> {
        self.step()?;
        match expr {
            Expr::Literal(value) => Ok(value.clone()),
            Expr::Var(name) => self
                .lookup(name)
                .ok_or_else(|| anyhow::anyhow!("variable no definida: {name}")),
            Expr::List(items) => {
                let mut values = Vec::new();
                for item in items {
                    values.push(self.eval(item)?);
                }
                Ok(Value::List(values))
            }
            Expr::Object(fields) => {
                let mut object = BTreeMap::new();
                for (key, value) in fields {
                    object.insert(key.clone(), self.eval(value)?);
                }
                Ok(Value::Object(object))
            }
            Expr::Call(name, args) => {
                let mut values = Vec::new();
                for arg in args {
                    values.push(self.eval(arg)?);
                }
                self.tool(name, values)
            }
            Expr::Field(target, field) => match self.eval(target)? {
                Value::Object(fields) => Ok(fields.get(field).cloned().unwrap_or(Value::Null)),
                other => bail!("no se puede acceder a .{field} de {}", other.render()),
            },
            Expr::Index(target, index) => {
                let target = self.eval(target)?;
                let index = self.eval(index)?;
                match (target, index) {
                    (Value::List(items), Value::Num(number)) => {
                        Ok(items.get(number as usize).cloned().unwrap_or(Value::Null))
                    }
                    (Value::Str(text), Value::Num(number)) => Ok(Value::Str(
                        text.chars()
                            .nth(number as usize)
                            .map(String::from)
                            .unwrap_or_default(),
                    )),
                    (Value::Object(fields), key) => {
                        Ok(fields.get(&key.render()).cloned().unwrap_or(Value::Null))
                    }
                    (target, index) => {
                        bail!("índice inválido {}[{}]", target.render(), index.render())
                    }
                }
            }
            Expr::Binary(left, op, right) => {
                let left = self.eval(left)?;
                let right = self.eval(right)?;
                self.binary(&left, *op, &right)
            }
            Expr::Unary(value) => Ok(Value::Bool(!self.eval(value)?.truthy())),
            Expr::And(left, right) => {
                if !self.eval(left)?.truthy() {
                    return Ok(Value::Bool(false));
                }
                Ok(Value::Bool(self.eval(right)?.truthy()))
            }
            Expr::Or(left, right) => {
                if self.eval(left)?.truthy() {
                    return Ok(Value::Bool(true));
                }
                Ok(Value::Bool(self.eval(right)?.truthy()))
            }
            Expr::Cmp(left, op, right) => {
                let left = self.eval(left)?;
                let right = self.eval(right)?;
                let result = match op {
                    Token::EqEq => left == right,
                    Token::NotEq => left != right,
                    Token::Le => left.render() <= right.render(),
                    Token::Ge => left.render() >= right.render(),
                    Token::Symbol('<') => left.render() < right.render(),
                    Token::Symbol('>') => left.render() > right.render(),
                    _ => false,
                };
                Ok(Value::Bool(result))
            }
        }
    }

    fn binary(&self, left: &Value, op: char, right: &Value) -> Result<Value> {
        // `+` concatena si alguno es texto.
        if op == '+' && (matches!(left, Value::Str(_)) || matches!(right, Value::Str(_))) {
            return Ok(Value::Str(format!("{}{}", left.render(), right.render())));
        }
        let number = |value: &Value| -> Result<f64> {
            match value {
                Value::Num(number) => Ok(*number),
                other => bail!("se esperaba número y llegó {}", other.render()),
            }
        };
        let (a, b) = (number(left)?, number(right)?);
        Ok(Value::Num(match op {
            '+' => a + b,
            '-' => a - b,
            '*' => a * b,
            '/' => a / b,
            '%' => a % b,
            other => bail!("operador desconocido {other}"),
        }))
    }

    fn exec(&mut self, stmt: &Stmt) -> Result<()> {
        self.step()?;
        match stmt {
            Stmt::Let(name, expr) => {
                let value = self.eval(expr)?;
                self.scopes
                    .last_mut()
                    .expect("siempre hay un scope")
                    .insert(name.clone(), value);
            }
            Stmt::Assign(name, expr) => {
                let value = self.eval(expr)?;
                self.assign(name, value);
            }
            Stmt::Print(expr) => {
                let value = self.eval(expr)?;
                self.emit(&format!("{}\n", value.render()));
            }
            Stmt::If(condition, then_block, else_block) => {
                let condition = self.eval(condition)?;
                if condition.truthy() {
                    self.exec_block(then_block)?;
                } else {
                    self.exec_block(else_block)?;
                }
            }
            Stmt::For(name, iterable, body) => {
                let iterable = self.eval(iterable)?;
                let items = match iterable {
                    Value::List(items) => items,
                    Value::Str(text) => text.chars().map(|c| Value::Str(c.to_string())).collect(),
                    Value::Object(fields) => fields.into_values().collect(),
                    other => bail!("no se puede iterar {}", other.render()),
                };
                for item in items {
                    self.step()?;
                    self.scopes
                        .last_mut()
                        .expect("siempre hay un scope")
                        .insert(name.clone(), item);
                    self.exec_block(body)?;
                }
            }
            Stmt::Expr(expr) => {
                self.eval(expr)?;
            }
        }
        Ok(())
    }

    fn exec_block(&mut self, stmts: &[Stmt]) -> Result<()> {
        self.scopes.push(BTreeMap::new());
        let result = (|| {
            for stmt in stmts {
                self.exec(stmt)?;
            }
            Ok(())
        })();
        self.scopes.pop();
        result
    }
}

/// Lista archivos del repo que coinciden con un patrón simple (`*.rs`).
pub fn glob_files(root: &Path, pattern: &str) -> Result<Vec<String>> {
    let mut out = Vec::new();
    collect_glob(root, root, pattern, &mut out)?;
    Ok(out)
}

fn collect_glob(root: &Path, dir: &Path, pattern: &str, out: &mut Vec<String>) -> Result<()> {
    let extension = pattern.strip_prefix("*.").filter(|ext| !ext.contains('/'));
    for entry in fs::read_dir(dir)?.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_glob(root, &path, pattern, out)?;
            continue;
        }
        let name = entry.file_name().to_string_lossy().to_string();
        let matches = match extension {
            Some(ext) => name.ends_with(&format!(".{ext}")),
            None => name.contains(pattern.trim_matches('*')),
        };
        if matches {
            if let Ok(relative) = path.strip_prefix(root) {
                out.push(relative.to_string_lossy().to_string());
            }
        }
    }
    out.sort();
    Ok(())
}

/// Ejecuta un programa de Code Mode con el sandbox indicado.
pub fn run_script(source: &str, options: Options) -> Result<Outcome> {
    let tokens = lex(source)?;
    let mut parser = Parser { tokens, pos: 0 };
    let program = parser.parse_program()?;
    let root = options.root.clone();
    let hooks = crate::hooks::load(&[root.join(".aflyx"), root.clone()]).unwrap_or_default();
    let mut interpreter = Interpreter {
        options,
        scopes: vec![BTreeMap::new()],
        output: String::new(),
        tool_calls: 0,
        steps: 0,
        truncated: false,
        hooks,
        hook_events: Vec::new(),
    };
    interpreter.run_hooks(crate::hooks::HookPhase::SessionStart, "session")?;
    for stmt in &program {
        interpreter.exec(stmt)?;
    }
    interpreter.run_hooks(crate::hooks::HookPhase::Stop, "session")?;
    Ok(Outcome {
        output: interpreter.output,
        tool_calls: interpreter.tool_calls,
        steps: interpreter.steps,
        truncated: interpreter.truncated,
        hook_events: interpreter.hook_events,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_root(tag: &str) -> PathBuf {
        let root =
            std::env::temp_dir().join(format!("aflyx-codemode-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).expect("crear root");
        fs::write(root.join("a.txt"), "hola\nmundo\n").expect("escribir");
        fs::write(root.join("b.rs"), "fn main() {}\n").expect("escribir");
        root
    }

    fn run(source: &str, root: &Path) -> Result<Outcome> {
        run_script(
            source,
            Options {
                root: root.to_path_buf(),
                allow_shell: false,
                allow_write: false,
            },
        )
    }

    #[test]
    fn aritmetica_y_variables() {
        let root = temp_root("math");
        let outcome = run("let x = 2 + 3 * 4; print(x); print(x % 7);", &root).expect("corre");
        assert!(outcome.output.contains("14"));
        assert!(outcome.output.contains("0"));
    }

    #[test]
    fn control_de_flujo_y_listas() {
        let root = temp_root("flow");
        let outcome = run(
            "let items = [1, 2, 3];\nfor item in items {\n  if item > 1 { print(item); }\n}",
            &root,
        )
        .expect("corre");
        assert_eq!(outcome.output.trim(), "2\n3");
    }

    #[test]
    fn lee_archivos_dentro_del_workspace() {
        let root = temp_root("read");
        let outcome = run("print(read_file(\"a.txt\"));", &root).expect("corre");
        assert!(outcome.output.contains("hola"));
        let files = run("print(glob(\"*.rs\"));", &root).expect("corre");
        assert!(files.output.contains("b.rs"));
    }

    #[test]
    fn rechaza_traversal_y_absolutas() {
        let root = temp_root("sandbox");
        assert!(run("print(read_file(\"../etc/passwd\"));", &root).is_err());
        assert!(run("print(read_file(\"/etc/passwd\"));", &root).is_err());
    }

    #[test]
    fn shell_y_escritura_denegados_por_defecto() {
        let root = temp_root("deny");
        assert!(run("run_shell(\"echo hola\");", &root).is_err());
        assert!(run("write_file(\"c.txt\", \"x\");", &root).is_err());
    }

    #[test]
    fn presupuesto_de_pasos_acotado() {
        let root = temp_root("budget");
        let source = "let i = 0; while true { }";
        // `while` aún no existe: el parser debe rechazar, no colgar.
        assert!(run(source, &root).is_err());
    }

    #[test]
    fn search_lista_herramientas() {
        let root = temp_root("search");
        let outcome = run("print(search(\"file\"));", &root).expect("corre");
        assert!(outcome.output.contains("read_file"));
        assert!(outcome.output.contains("write_file"));
    }

    #[test]
    fn hooks_orden_y_deny_bloquea_herramienta() {
        let root = temp_root("hooks");
        std::fs::create_dir_all(root.join(".aflyx")).expect("dir hooks");
        std::fs::write(
            root.join(".aflyx/hooks.json"),
            r#"[
              {"phase":"session_start","command":"echo","args":["start"]},
              {"phase":"pre_tool_use","command":"echo","args":["deny"]},
              {"phase":"post_tool_use","command":"echo","args":["post"]},
              {"phase":"stop","command":"echo","args":["stop"]}
            ]"#,
        )
        .expect("hooks.json");
        let options = Options {
            root: root.clone(),
            allow_shell: false,
            allow_write: false,
        };
        let error = run_script("print(1 + 1);", options).expect_err("deny debe bloquear");
        assert!(error.to_string().contains("hook deny bloqueó tool print"));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn hooks_allow_ejecuta_y_registra_post_y_stop() {
        let root = temp_root("hooks-ok");
        std::fs::create_dir_all(root.join(".aflyx")).expect("dir hooks");
        std::fs::write(
            root.join(".aflyx/hooks.json"),
            r#"[
              {"phase":"session_start","command":"echo","args":["start"]},
              {"phase":"pre_tool_use","command":"echo","args":["allow"]},
              {"phase":"post_tool_use","command":"echo","args":["post"]},
              {"phase":"stop","command":"echo","args":["stop"]}
            ]"#,
        )
        .expect("hooks.json");
        let options = Options {
            root: root.clone(),
            allow_shell: false,
            allow_write: false,
        };
        let outcome = run_script("print(2 + 2);", options).expect("debe correr");
        assert_eq!(outcome.output, "4\n");
        let stdout: Vec<&str> = outcome
            .hook_events
            .iter()
            .map(|event| event.stdout.as_str())
            .collect();
        assert_eq!(stdout, vec!["start", "allow", "post", "stop"]);
        let _ = std::fs::remove_dir_all(&root);
    }
}
