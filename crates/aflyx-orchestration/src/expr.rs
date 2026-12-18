//! Evaluador seguro de expresiones y plantillas para workflows 2.0.
//!
//! No usa `eval` ni intérpretes externos: tokeniza y parsea una gramática acotada
//! (rutas, literales, comparaciones, booleanos, aritmética básica, filtros y funciones
//! puras) con límite de longitud, profundidad y pasos. Un error de sintaxis o de datos
//! se informa explícitamente; nunca se ejecuta código.

use serde_json::{Map, Value, json};

pub const MAX_EXPR_LEN: usize = 4096;
pub const MAX_TEMPLATE_LEN: usize = 256 * 1024;
pub const MAX_TEMPLATE_PARTS: usize = 256;
pub const MAX_DEPTH: usize = 32;
pub const MAX_STEPS: usize = 20_000;

#[derive(Clone, Debug, PartialEq)]
enum Token {
    Number(f64),
    Str(String),
    Ident(String),
    LParen,
    RParen,
    LBracket,
    RBracket,
    Dot,
    Comma,
    Pipe,
    EqEq,
    NotEq,
    Gt,
    Gte,
    Lt,
    Lte,
    AndAnd,
    OrOr,
    Bang,
    Plus,
    Minus,
    Star,
    Slash,
    Percent,
}

#[derive(Clone, Debug, PartialEq)]
enum Expr {
    Literal(Value),
    Root {
        sigil: bool,
        name: String,
        path: Vec<Segment>,
    },
    Call {
        name: String,
        args: Vec<Expr>,
    },
    Filter {
        base: Box<Expr>,
        name: String,
        args: Vec<Expr>,
    },
    Unary {
        op: UnaryOp,
        value: Box<Expr>,
    },
    Binary {
        op: BinaryOp,
        left: Box<Expr>,
        right: Box<Expr>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum UnaryOp {
    Not,
    Neg,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum BinaryOp {
    Or,
    And,
    Eq,
    Ne,
    Gt,
    Ge,
    Lt,
    Le,
    Add,
    Sub,
    Mul,
    Div,
    Rem,
}

#[derive(Clone, Debug, PartialEq)]
enum Segment {
    Key(String),
    Index(Box<Expr>),
}

struct Parser {
    tokens: Vec<Token>,
    pos: usize,
    depth: usize,
}

fn tokenize(source: &str) -> Result<Vec<Token>, String> {
    if source.len() > MAX_EXPR_LEN {
        return Err(format!("expression exceeds {MAX_EXPR_LEN} bytes"));
    }
    if source.contains('\0') {
        return Err("expression cannot contain NUL".into());
    }
    let chars: Vec<char> = source.chars().collect();
    let mut i = 0;
    let mut tokens = Vec::new();
    while i < chars.len() {
        let ch = chars[i];
        if ch.is_whitespace() {
            i += 1;
            continue;
        }
        let next = chars.get(i + 1).copied();
        let token = match ch {
            '(' => {
                i += 1;
                Token::LParen
            }
            ')' => {
                i += 1;
                Token::RParen
            }
            '[' => {
                i += 1;
                Token::LBracket
            }
            ']' => {
                i += 1;
                Token::RBracket
            }
            '.' => {
                i += 1;
                Token::Dot
            }
            ',' => {
                i += 1;
                Token::Comma
            }
            '|' => {
                i += 1;
                if next == Some('|') {
                    i += 1;
                    Token::OrOr
                } else {
                    Token::Pipe
                }
            }
            '&' if next == Some('&') => {
                i += 2;
                Token::AndAnd
            }
            '=' if next == Some('=') => {
                i += 2;
                Token::EqEq
            }
            '!' => {
                if next == Some('=') {
                    i += 2;
                    Token::NotEq
                } else {
                    i += 1;
                    Token::Bang
                }
            }
            '>' => {
                if next == Some('=') {
                    i += 2;
                    Token::Gte
                } else {
                    i += 1;
                    Token::Gt
                }
            }
            '<' => {
                if next == Some('=') {
                    i += 2;
                    Token::Lte
                } else {
                    i += 1;
                    Token::Lt
                }
            }
            '+' => {
                i += 1;
                Token::Plus
            }
            '-' => {
                i += 1;
                Token::Minus
            }
            '*' => {
                i += 1;
                Token::Star
            }
            '/' => {
                i += 1;
                Token::Slash
            }
            '%' => {
                i += 1;
                Token::Percent
            }
            '"' | '\'' => {
                let quote = ch;
                i += 1;
                let mut out = String::new();
                let mut closed = false;
                while i < chars.len() {
                    let c = chars[i];
                    i += 1;
                    if c == quote {
                        closed = true;
                        break;
                    }
                    if c == '\\' {
                        let Some(escaped) = chars.get(i).copied() else {
                            return Err("dangling escape in string literal".into());
                        };
                        i += 1;
                        match escaped {
                            'n' => out.push('\n'),
                            'r' => out.push('\r'),
                            't' => out.push('\t'),
                            '\\' => out.push('\\'),
                            '\'' => out.push('\''),
                            '"' => out.push('"'),
                            'u' => {
                                let mut hex = String::new();
                                for _ in 0..4 {
                                    let Some(h) = chars.get(i).copied() else {
                                        return Err("short unicode escape".into());
                                    };
                                    if !h.is_ascii_hexdigit() {
                                        return Err("invalid unicode escape".into());
                                    }
                                    hex.push(h);
                                    i += 1;
                                }
                                let code = u32::from_str_radix(&hex, 16)
                                    .map_err(|_| "invalid unicode escape")?;
                                let c = char::from_u32(code)
                                    .ok_or_else(|| "invalid unicode scalar".to_string())?;
                                out.push(c);
                            }
                            other => return Err(format!("unsupported escape \\{other}")),
                        }
                    } else {
                        out.push(c);
                    }
                }
                if !closed {
                    return Err("unterminated string literal".into());
                }
                Token::Str(out)
            }
            c if c.is_ascii_digit() => {
                let start = i;
                i += 1;
                while i < chars.len() && chars[i].is_ascii_digit() {
                    i += 1;
                }
                if chars.get(i) == Some(&'.')
                    && chars.get(i + 1).is_some_and(|c| c.is_ascii_digit())
                {
                    i += 1;
                    while i < chars.len() && chars[i].is_ascii_digit() {
                        i += 1;
                    }
                }
                let raw: String = chars[start..i].iter().collect();
                let value: f64 = raw
                    .parse()
                    .map_err(|_| format!("invalid number literal {raw:?}"))?;
                if !value.is_finite() {
                    return Err("number literal must be finite".into());
                }
                Token::Number(value)
            }
            c if c.is_ascii_alphabetic() || c == '_' || c == '$' => {
                let start = i;
                i += 1;
                while i < chars.len() && (chars[i].is_ascii_alphanumeric() || chars[i] == '_') {
                    i += 1;
                }
                let raw: String = chars[start..i].iter().collect();
                Token::Ident(raw)
            }
            other => return Err(format!("unexpected character {other:?} in expression")),
        };
        tokens.push(token);
        if tokens.len() > 2048 {
            return Err("expression has too many tokens".into());
        }
    }
    Ok(tokens)
}

impl Parser {
    fn new(tokens: Vec<Token>) -> Self {
        Self {
            tokens,
            pos: 0,
            depth: 0,
        }
    }

    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.pos)
    }

    fn next(&mut self) -> Option<Token> {
        let token = self.tokens.get(self.pos).cloned();
        if token.is_some() {
            self.pos += 1;
        }
        token
    }

    fn expect(&mut self, expected: &Token) -> Result<(), String> {
        match self.next() {
            Some(token) if &token == expected => Ok(()),
            Some(other) => Err(format!("expected {expected:?}, found {other:?}")),
            None => Err(format!("expected {expected:?}, found end of expression")),
        }
    }

    fn enter(&mut self) -> Result<(), String> {
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            return Err("expression nesting exceeds limit".into());
        }
        Ok(())
    }

    fn leave(&mut self) {
        self.depth = self.depth.saturating_sub(1);
    }

    fn parse(mut self) -> Result<Expr, String> {
        if self.tokens.is_empty() {
            return Err("empty expression".into());
        }
        let expr = self.parse_or()?;
        if self.pos != self.tokens.len() {
            return Err(format!(
                "unexpected token at position {}: {:?}",
                self.pos,
                self.tokens.get(self.pos)
            ));
        }
        Ok(expr)
    }

    fn parse_or(&mut self) -> Result<Expr, String> {
        let mut left = self.parse_and()?;
        while matches!(self.peek(), Some(Token::OrOr)) {
            self.next();
            let right = self.parse_and()?;
            left = Expr::Binary {
                op: BinaryOp::Or,
                left: Box::new(left),
                right: Box::new(right),
            };
        }
        Ok(left)
    }

    fn parse_and(&mut self) -> Result<Expr, String> {
        let mut left = self.parse_compare()?;
        while matches!(self.peek(), Some(Token::AndAnd)) {
            self.next();
            let right = self.parse_compare()?;
            left = Expr::Binary {
                op: BinaryOp::And,
                left: Box::new(left),
                right: Box::new(right),
            };
        }
        Ok(left)
    }

    fn parse_compare(&mut self) -> Result<Expr, String> {
        let mut left = self.parse_add()?;
        loop {
            let op = match self.peek() {
                Some(Token::EqEq) => BinaryOp::Eq,
                Some(Token::NotEq) => BinaryOp::Ne,
                Some(Token::Gt) => BinaryOp::Gt,
                Some(Token::Gte) => BinaryOp::Ge,
                Some(Token::Lt) => BinaryOp::Lt,
                Some(Token::Lte) => BinaryOp::Le,
                _ => break,
            };
            self.next();
            let right = self.parse_add()?;
            left = Expr::Binary {
                op,
                left: Box::new(left),
                right: Box::new(right),
            };
        }
        Ok(left)
    }

    fn parse_add(&mut self) -> Result<Expr, String> {
        let mut left = self.parse_mul()?;
        loop {
            let op = match self.peek() {
                Some(Token::Plus) => BinaryOp::Add,
                Some(Token::Minus) => BinaryOp::Sub,
                _ => break,
            };
            self.next();
            let right = self.parse_mul()?;
            left = Expr::Binary {
                op,
                left: Box::new(left),
                right: Box::new(right),
            };
        }
        Ok(left)
    }

    fn parse_mul(&mut self) -> Result<Expr, String> {
        let mut left = self.parse_unary()?;
        loop {
            let op = match self.peek() {
                Some(Token::Star) => BinaryOp::Mul,
                Some(Token::Slash) => BinaryOp::Div,
                Some(Token::Percent) => BinaryOp::Rem,
                _ => break,
            };
            self.next();
            let right = self.parse_unary()?;
            left = Expr::Binary {
                op,
                left: Box::new(left),
                right: Box::new(right),
            };
        }
        Ok(left)
    }

    fn parse_unary(&mut self) -> Result<Expr, String> {
        match self.peek() {
            Some(Token::Bang) => {
                self.next();
                self.enter()?;
                let value = self.parse_unary()?;
                self.leave();
                Ok(Expr::Unary {
                    op: UnaryOp::Not,
                    value: Box::new(value),
                })
            }
            Some(Token::Minus) => {
                self.next();
                self.enter()?;
                let value = self.parse_unary()?;
                self.leave();
                Ok(Expr::Unary {
                    op: UnaryOp::Neg,
                    value: Box::new(value),
                })
            }
            _ => self.parse_filter(),
        }
    }

    fn parse_filter(&mut self) -> Result<Expr, String> {
        let mut base = self.parse_postfix()?;
        while matches!(self.peek(), Some(Token::Pipe)) {
            self.next();
            let name = match self.next() {
                Some(Token::Ident(name)) => name,
                other => return Err(format!("expected filter name after '|', found {other:?}")),
            };
            if !known_filter(&name) {
                return Err(format!("unknown filter {name:?}"));
            }
            let args = if matches!(self.peek(), Some(Token::LParen)) {
                self.parse_args()?
            } else {
                Vec::new()
            };
            base = Expr::Filter {
                base: Box::new(base),
                name,
                args,
            };
        }
        Ok(base)
    }

    fn parse_args(&mut self) -> Result<Vec<Expr>, String> {
        self.expect(&Token::LParen)?;
        self.enter()?;
        let mut args = Vec::new();
        if !matches!(self.peek(), Some(Token::RParen)) {
            loop {
                args.push(self.parse_or()?);
                if matches!(self.peek(), Some(Token::Comma)) {
                    self.next();
                    continue;
                }
                break;
            }
        }
        self.leave();
        self.expect(&Token::RParen)?;
        if args.len() > 16 {
            return Err("call has too many arguments".into());
        }
        Ok(args)
    }

    fn parse_postfix(&mut self) -> Result<Expr, String> {
        let mut expr = self.parse_primary()?;
        loop {
            match self.peek() {
                Some(Token::Dot) => {
                    self.next();
                    let key = match self.next() {
                        Some(Token::Ident(key)) => key,
                        Some(Token::Str(key)) => key,
                        other => {
                            return Err(format!("expected field name after '.', found {other:?}"));
                        }
                    };
                    if key.is_empty() || key.len() > 128 {
                        return Err("invalid field name".into());
                    }
                    match &mut expr {
                        Expr::Root { path, .. } => path.push(Segment::Key(key)),
                        _ => {
                            return Err("field access is only supported on path expressions".into());
                        }
                    }
                }
                Some(Token::LBracket) => {
                    self.next();
                    let segment = if let Some(Token::Str(key)) = self.peek().cloned() {
                        self.next();
                        Segment::Key(key)
                    } else {
                        self.enter()?;
                        let index = self.parse_or()?;
                        self.leave();
                        Segment::Index(Box::new(index))
                    };
                    self.expect(&Token::RBracket)?;
                    match &mut expr {
                        Expr::Root { path, .. } => path.push(segment),
                        _ => {
                            return Err("index access is only supported on path expressions".into());
                        }
                    }
                }
                _ => break,
            }
        }
        Ok(expr)
    }

    fn parse_primary(&mut self) -> Result<Expr, String> {
        let token = self
            .next()
            .ok_or_else(|| "unexpected end of expression".to_string())?;
        match token {
            Token::Number(number) => Ok(Expr::Literal(number_to_value(number)?)),
            Token::Str(value) => Ok(Expr::Literal(Value::String(value))),
            Token::LParen => {
                self.enter()?;
                let expr = self.parse_or()?;
                self.leave();
                self.expect(&Token::RParen)?;
                Ok(expr)
            }
            Token::Ident(name) => {
                if name == "true" {
                    return Ok(Expr::Literal(Value::Bool(true)));
                }
                if name == "false" {
                    return Ok(Expr::Literal(Value::Bool(false)));
                }
                if name == "null" {
                    return Ok(Expr::Literal(Value::Null));
                }
                if matches!(self.peek(), Some(Token::LParen)) {
                    if !known_function(&name) {
                        return Err(format!("unknown function {name:?}"));
                    }
                    let args = self.parse_args()?;
                    return Ok(Expr::Call { name, args });
                }
                let sigil = name.starts_with('$');
                let clean = if sigil { &name[1..] } else { &name[..] };
                if clean.is_empty()
                    || clean.len() > 64
                    || !clean.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
                {
                    return Err(format!("invalid identifier {name:?}"));
                }
                Ok(Expr::Root {
                    sigil,
                    name: clean.to_string(),
                    path: Vec::new(),
                })
            }
            other => Err(format!("unexpected token {other:?}")),
        }
    }
}

fn known_function(name: &str) -> bool {
    matches!(
        name,
        "len"
            | "length"
            | "lower"
            | "upper"
            | "trim"
            | "contains"
            | "starts_with"
            | "ends_with"
            | "coalesce"
            | "default"
            | "first"
            | "last"
            | "json"
            | "keys"
            | "values"
            | "join"
            | "number"
            | "string"
            | "bool"
            | "abs"
            | "min"
            | "max"
    )
}

fn known_filter(name: &str) -> bool {
    matches!(
        name,
        "length"
            | "len"
            | "upper"
            | "lower"
            | "trim"
            | "default"
            | "first"
            | "last"
            | "json"
            | "keys"
            | "values"
            | "join"
            | "string"
            | "number"
            | "bool"
            | "abs"
    )
}

struct Eval {
    steps: usize,
}

/// Truthiness used by conditions: `null`, `false`, `0`, empty strings/arrays/objects are false.
pub fn truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(value) => *value,
        Value::Number(number) => number.as_f64().is_some_and(|n| n != 0.0),
        Value::String(text) => !text.is_empty(),
        Value::Array(items) => !items.is_empty(),
        Value::Object(map) => !map.is_empty(),
    }
}

fn render_value(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        other => other.to_string(),
    }
}

fn as_number(value: &Value) -> Result<f64, String> {
    match value {
        Value::Number(number) => number
            .as_f64()
            .filter(|n| n.is_finite())
            .ok_or_else(|| "number is not finite".to_string()),
        _ => Err("expected a number".into()),
    }
}

fn string_arg<'a>(value: &'a Value) -> Result<&'a str, String> {
    match value {
        Value::String(text) => Ok(text),
        _ => Err("expected a string".into()),
    }
}

fn number_to_value(number: f64) -> Result<Value, String> {
    if !number.is_finite() {
        return Err("arithmetic result is not finite".into());
    }
    if number.fract() == 0.0 && number >= i64::MIN as f64 && number <= i64::MAX as f64 {
        Ok(json!(number as i64))
    } else {
        Ok(json!(number))
    }
}

impl Eval {
    fn step(&mut self) -> Result<(), String> {
        self.steps += 1;
        if self.steps > MAX_STEPS {
            return Err("expression evaluation exceeded step limit".into());
        }
        Ok(())
    }

    fn eval(&mut self, expr: &Expr, ctx: &Value) -> Result<Value, String> {
        self.step()?;
        match expr {
            Expr::Literal(value) => Ok(value.clone()),
            Expr::Root { sigil, name, path } => {
                let root = self.resolve_root(*sigil, name, ctx)?;
                let mut current = root;
                for segment in path {
                    self.step()?;
                    current =
                        match segment {
                            Segment::Key(key) => match current {
                                Value::Object(map) => map
                                    .get(key)
                                    .cloned()
                                    .ok_or_else(|| format!("missing field {key:?}"))?,
                                Value::Array(items) => key
                                    .parse::<usize>()
                                    .ok()
                                    .and_then(|index| items.get(index).cloned())
                                    .ok_or_else(|| format!("invalid array index {key:?}"))?,
                                _ => return Err(format!("cannot access field {key:?} on scalar")),
                            },
                            Segment::Index(expr) => {
                                let index = self.eval(expr, ctx)?;
                                match (&current, &index) {
                                    (Value::Array(items), Value::Number(number)) => {
                                        let idx = number
                                            .as_u64()
                                            .and_then(|n| usize::try_from(n).ok())
                                            .ok_or_else(|| {
                                                "array index must be non-negative".to_string()
                                            })?;
                                        items.get(idx).cloned().ok_or_else(|| {
                                            format!("array index {idx} out of bounds")
                                        })?
                                    }
                                    (Value::Object(map), Value::String(key)) => map
                                        .get(key)
                                        .cloned()
                                        .ok_or_else(|| format!("missing field {key:?}"))?,
                                    _ => return Err(
                                        "index must be a number for arrays or a string for objects"
                                            .into(),
                                    ),
                                }
                            }
                        };
                }
                Ok(current)
            }
            Expr::Call { name, args } => {
                // `coalesce` tolera operandos ausentes evaluándolos como null hasta encontrar
                // un valor utilizable (p. ej. `coalesce($json.missing, null, 'x')`).
                if name == "coalesce" {
                    let mut values = Vec::with_capacity(args.len());
                    for arg in args {
                        values.push(self.eval(arg, ctx).unwrap_or(Value::Null));
                    }
                    return apply_function(name, &values);
                }
                let mut values = Vec::with_capacity(args.len());
                for arg in args {
                    values.push(self.eval(arg, ctx)?);
                }
                apply_function(name, &values)
            }
            Expr::Filter { base, name, args } => {
                let base_value = match self.eval(base, ctx) {
                    Ok(value) => value,
                    Err(error) if name == "default" || name == "coalesce" => {
                        if args.is_empty() {
                            return Err(format!("filter {name:?} requires a fallback"));
                        }
                        return self.eval(&args[0], ctx);
                    }
                    Err(error) => return Err(error),
                };
                let mut values = Vec::with_capacity(args.len() + 1);
                values.push(base_value);
                for arg in args {
                    values.push(self.eval(arg, ctx)?);
                }
                apply_filter(name, &values)
            }
            Expr::Unary { op, value } => {
                let value = self.eval(value, ctx)?;
                match op {
                    UnaryOp::Not => Ok(Value::Bool(!truthy(&value))),
                    UnaryOp::Neg => {
                        let number = as_number(&value)?;
                        number_to_value(-number)
                    }
                }
            }
            Expr::Binary { op, left, right } => match op {
                BinaryOp::Or => {
                    // Un operando ausente a la izquierda se trata como falso (null) para que
                    // `$json.missing || $json.fallback` no aborte antes de evaluar el fallback.
                    let left = self.eval(left, ctx).unwrap_or(Value::Null);
                    if truthy(&left) {
                        return Ok(Value::Bool(true));
                    }
                    let right = self.eval(right, ctx)?;
                    Ok(Value::Bool(truthy(&right)))
                }
                BinaryOp::And => {
                    let left = self.eval(left, ctx).unwrap_or(Value::Null);
                    if !truthy(&left) {
                        return Ok(Value::Bool(false));
                    }
                    let right = self.eval(right, ctx)?;
                    Ok(Value::Bool(truthy(&right)))
                }
                _ => {
                    let left = self.eval(left, ctx)?;
                    let right = self.eval(right, ctx)?;
                    self.binary(*op, &left, &right)
                }
            },
        }
    }

    fn resolve_root(&self, sigil: bool, name: &str, ctx: &Value) -> Result<Value, String> {
        if !sigil {
            if let Some(value) = ctx.get(name) {
                return Ok(value.clone());
            }
            if let Some(value) = ctx.get("vars").and_then(|vars| vars.get(name)) {
                return Ok(value.clone());
            }
            return Err(format!("unknown variable {name:?}"));
        }
        let key = match name {
            "json" => ["json", "item"]
                .into_iter()
                .find_map(|key| ctx.get(key).map(|v| v.clone()))
                .ok_or_else(|| "missing $json context".to_string())?,
            "item" => ctx
                .get("item")
                .cloned()
                .or_else(|| ctx.get("json").cloned())
                .ok_or_else(|| "missing $item context".to_string())?,
            "node" => ctx
                .get("nodes")
                .cloned()
                .or_else(|| ctx.get("node").cloned())
                .ok_or_else(|| "missing $node context".to_string())?,
            "run" => ctx
                .get("run")
                .cloned()
                .ok_or_else(|| "missing $run context".to_string())?,
            "vars" => ctx
                .get("vars")
                .cloned()
                .ok_or_else(|| "missing $vars context".to_string())?,
            "env" => ctx
                .get("env")
                .cloned()
                .ok_or_else(|| "missing $env context".to_string())?,
            "secrets" => ctx
                .get("secrets")
                .cloned()
                .ok_or_else(|| "missing $secrets context".to_string())?,
            other => return Err(format!("unknown context root ${other}")),
        };
        Ok(key)
    }

    fn binary(&self, op: BinaryOp, left: &Value, right: &Value) -> Result<Value, String> {
        match op {
            BinaryOp::Eq => Ok(Value::Bool(values_equal(left, right))),
            BinaryOp::Ne => Ok(Value::Bool(!values_equal(left, right))),
            BinaryOp::Gt | BinaryOp::Ge | BinaryOp::Lt | BinaryOp::Le => {
                let ordering = match (left, right) {
                    (Value::Number(a), Value::Number(b)) => {
                        let (a, b) = (
                            as_number(&Value::Number(a.clone()))?,
                            as_number(&Value::Number(b.clone()))?,
                        );
                        a.partial_cmp(&b)
                            .ok_or_else(|| "cannot compare numbers".to_string())?
                    }
                    (Value::String(a), Value::String(b)) => a.cmp(b),
                    _ => return Err("comparison requires two numbers or two strings".into()),
                };
                let result = match op {
                    BinaryOp::Gt => ordering.is_gt(),
                    BinaryOp::Ge => ordering.is_ge(),
                    BinaryOp::Lt => ordering.is_lt(),
                    BinaryOp::Le => ordering.is_le(),
                    _ => unreachable!(),
                };
                Ok(Value::Bool(result))
            }
            BinaryOp::Add => match (left, right) {
                (Value::String(a), _) => Ok(Value::String(format!("{a}{}", render_value(right)))),
                (_, Value::String(b)) => Ok(Value::String(format!("{}{b}", render_value(left)))),
                _ => number_to_value(as_number(left)? + as_number(right)?),
            },
            BinaryOp::Sub => number_to_value(as_number(left)? - as_number(right)?),
            BinaryOp::Mul => number_to_value(as_number(left)? * as_number(right)?),
            BinaryOp::Div => {
                let divisor = as_number(right)?;
                if divisor == 0.0 {
                    return Err("division by zero".into());
                }
                number_to_value(as_number(left)? / divisor)
            }
            BinaryOp::Rem => {
                let divisor = as_number(right)?;
                if divisor == 0.0 {
                    return Err("remainder by zero".into());
                }
                number_to_value(as_number(left)? % divisor)
            }
            BinaryOp::Or | BinaryOp::And => unreachable!(),
        }
    }
}

fn values_equal(left: &Value, right: &Value) -> bool {
    match (left, right) {
        (Value::Number(a), Value::Number(b)) => a.as_f64() == b.as_f64(),
        _ => left == right,
    }
}

fn apply_function(name: &str, args: &[Value]) -> Result<Value, String> {
    match name {
        "len" | "length" => {
            expect_args(name, args, 1, 1)?;
            let length = match &args[0] {
                Value::String(text) => text.chars().count(),
                Value::Array(items) => items.len(),
                Value::Object(map) => map.len(),
                _ => return Err("len expects a string, array or object".into()),
            };
            Ok(json!(length))
        }
        "lower" => {
            expect_args(name, args, 1, 1)?;
            Ok(Value::String(string_arg(&args[0])?.to_lowercase()))
        }
        "upper" => {
            expect_args(name, args, 1, 1)?;
            Ok(Value::String(string_arg(&args[0])?.to_uppercase()))
        }
        "trim" => {
            expect_args(name, args, 1, 1)?;
            Ok(Value::String(string_arg(&args[0])?.trim().to_string()))
        }
        "contains" => {
            expect_args(name, args, 2, 2)?;
            let result = match &args[0] {
                Value::String(text) => text.contains(string_arg(&args[1])?),
                Value::Array(items) => items.iter().any(|item| values_equal(item, &args[1])),
                Value::Object(map) => map.contains_key(string_arg(&args[1])?),
                _ => return Err("contains expects a string, array or object".into()),
            };
            Ok(Value::Bool(result))
        }
        "starts_with" | "ends_with" => {
            expect_args(name, args, 2, 2)?;
            let text = string_arg(&args[0])?;
            let needle = string_arg(&args[1])?;
            Ok(Value::Bool(if name == "starts_with" {
                text.starts_with(needle)
            } else {
                text.ends_with(needle)
            }))
        }
        "coalesce" => {
            if args.is_empty() {
                return Err("coalesce requires at least one argument".into());
            }
            Ok(args
                .iter()
                .find(|value| !value.is_null())
                .cloned()
                .unwrap_or(Value::Null))
        }
        "default" => {
            expect_args(name, args, 1, 2)?;
            if args.len() == 1 {
                return Err("default requires a value".into());
            }
            if args[0].is_null() {
                Ok(args[1].clone())
            } else {
                Ok(args[0].clone())
            }
        }
        "first" => {
            expect_args(name, args, 1, 1)?;
            Ok(match &args[0] {
                Value::Array(items) => items.first().cloned().unwrap_or(Value::Null),
                Value::String(text) => text
                    .chars()
                    .next()
                    .map(|c| Value::String(c.to_string()))
                    .unwrap_or(Value::Null),
                _ => return Err("first expects an array or string".into()),
            })
        }
        "last" => {
            expect_args(name, args, 1, 1)?;
            Ok(match &args[0] {
                Value::Array(items) => items.last().cloned().unwrap_or(Value::Null),
                Value::String(text) => text
                    .chars()
                    .last()
                    .map(|c| Value::String(c.to_string()))
                    .unwrap_or(Value::Null),
                _ => return Err("last expects an array or string".into()),
            })
        }
        "json" => {
            expect_args(name, args, 1, 1)?;
            Ok(Value::String(
                serde_json::to_string(&args[0]).map_err(|e| e.to_string())?,
            ))
        }
        "keys" => {
            expect_args(name, args, 1, 1)?;
            match &args[0] {
                Value::Object(map) => Ok(Value::Array(
                    map.keys().map(|key| Value::String(key.clone())).collect(),
                )),
                _ => Err("keys expects an object".into()),
            }
        }
        "values" => {
            expect_args(name, args, 1, 1)?;
            match &args[0] {
                Value::Object(map) => Ok(Value::Array(map.values().cloned().collect())),
                _ => Err("values expects an object".into()),
            }
        }
        "join" => {
            expect_args(name, args, 1, 2)?;
            let separator = if args.len() == 2 {
                string_arg(&args[1])?
            } else {
                ","
            };
            match &args[0] {
                Value::Array(items) => Ok(Value::String(
                    items
                        .iter()
                        .map(render_value)
                        .collect::<Vec<_>>()
                        .join(separator),
                )),
                _ => Err("join expects an array".into()),
            }
        }
        "string" => {
            expect_args(name, args, 1, 1)?;
            Ok(Value::String(render_value(&args[0])))
        }
        "number" => {
            expect_args(name, args, 1, 1)?;
            match &args[0] {
                Value::Number(number) => Ok(Value::Number(number.clone())),
                Value::String(text) => {
                    let number: f64 = text
                        .trim()
                        .parse()
                        .map_err(|_| "string is not a number".to_string())?;
                    number_to_value(number)
                }
                _ => Err("number expects a number or numeric string".into()),
            }
        }
        "bool" => {
            expect_args(name, args, 1, 1)?;
            Ok(Value::Bool(truthy(&args[0])))
        }
        "abs" => {
            expect_args(name, args, 1, 1)?;
            number_to_value(as_number(&args[0])?.abs())
        }
        "min" | "max" => {
            expect_args(name, args, 2, 2)?;
            let a = as_number(&args[0])?;
            let b = as_number(&args[1])?;
            number_to_value(if name == "min" { a.min(b) } else { a.max(b) })
        }
        other => Err(format!("unknown function {other:?}")),
    }
}

fn apply_filter(name: &str, args: &[Value]) -> Result<Value, String> {
    match name {
        "length" | "len" => apply_function("len", args),
        "upper" => apply_function("upper", args),
        "lower" => apply_function("lower", args),
        "trim" => apply_function("trim", args),
        "default" => {
            if args.len() != 2 {
                return Err("default filter takes a fallback".into());
            }
            if args[0].is_null() {
                Ok(args[1].clone())
            } else {
                Ok(args[0].clone())
            }
        }
        "first" => apply_function("first", args),
        "last" => apply_function("last", args),
        "json" => apply_function("json", args),
        "keys" => apply_function("keys", args),
        "values" => apply_function("values", args),
        "join" => apply_function("join", args),
        "string" => apply_function("string", args),
        "number" => apply_function("number", args),
        "bool" => apply_function("bool", args),
        "abs" => apply_function("abs", args),
        other => Err(format!("unknown filter {other:?}")),
    }
}

fn expect_args(name: &str, args: &[Value], min: usize, max: usize) -> Result<(), String> {
    if args.len() < min || args.len() > max {
        return Err(format!(
            "{name} expects {min}..={max} arguments, got {}",
            args.len()
        ));
    }
    Ok(())
}

fn parse(source: &str) -> Result<Expr, String> {
    let tokens = tokenize(source.trim())?;
    Parser::new(tokens).parse()
}

/// Valida sintaxis y funciones sin evaluar datos.
pub fn validate(source: &str) -> Result<(), String> {
    parse(source).map(|_| ())
}

/// Evalúa una expresión contra un contexto JSON.
pub fn evaluate(source: &str, ctx: &Value) -> Result<Value, String> {
    let expr = parse(source)?;
    let mut eval = Eval { steps: 0 };
    eval.eval(&expr, ctx)
}

/// Evalúa una condición booleana (truthiness de la expresión).
pub fn evaluate_condition(source: &str, ctx: &Value) -> Result<bool, String> {
    evaluate(source, ctx).map(|value| truthy(&value))
}

/// Renderiza `texto {{ expr }} texto`. Los valores no-string se serializan como JSON.
pub fn render_template(template: &str, ctx: &Value) -> Result<String, String> {
    if template.len() > MAX_TEMPLATE_LEN {
        return Err(format!("template exceeds {MAX_TEMPLATE_LEN} bytes"));
    }
    if template.contains('\0') {
        return Err("template cannot contain NUL".into());
    }
    let bytes = template.as_bytes();
    let mut out = String::with_capacity(template.len());
    let mut cursor = 0usize;
    let mut parts = 0usize;
    while cursor < bytes.len() {
        let Some(open_rel) = template[cursor..].find("{{") else {
            out.push_str(&template[cursor..]);
            break;
        };
        let open = cursor + open_rel;
        out.push_str(&template[cursor..open]);
        let Some(close_rel) = template[open + 2..].find("}}") else {
            return Err("unterminated {{ in template".into());
        };
        let close = open + 2 + close_rel;
        let inner = &template[open + 2..close];
        if inner.len() > MAX_EXPR_LEN {
            return Err("template expression is too long".into());
        }
        parts += 1;
        if parts > MAX_TEMPLATE_PARTS {
            return Err("template has too many expressions".into());
        }
        let value = evaluate(inner, ctx)?;
        out.push_str(&render_value(&value));
        if out.len() > MAX_TEMPLATE_LEN {
            return Err("rendered template exceeds size limit".into());
        }
        cursor = close + 2;
    }
    Ok(out)
}

/// Valida la sintaxis de una plantilla `texto {{ expr }}` sin evaluarla.
pub fn validate_template_syntax(template: &str) -> Result<(), String> {
    if template.len() > MAX_TEMPLATE_LEN {
        return Err(format!("template exceeds {MAX_TEMPLATE_LEN} bytes"));
    }
    if template.contains('\0') {
        return Err("template cannot contain NUL".into());
    }
    let mut cursor = 0usize;
    let mut parts = 0usize;
    while let Some(open_rel) = template[cursor..].find("{{") {
        let open = cursor + open_rel;
        let Some(close_rel) = template[open + 2..].find("}}") else {
            return Err("unterminated {{ in template".into());
        };
        let close = open + 2 + close_rel;
        parts += 1;
        if parts > MAX_TEMPLATE_PARTS {
            return Err("template has too many expressions".into());
        }
        validate(&template[open + 2..close])?;
        cursor = close + 2;
    }
    Ok(())
}

/// Convierte un objeto JSON en mapa de variables de contexto puro.
pub fn context_from_pairs(pairs: &[(&str, Value)]) -> Value {
    let mut map = Map::new();
    for (key, value) in pairs {
        map.insert((*key).to_string(), value.clone());
    }
    Value::Object(map)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctx() -> Value {
        json!({
            "json": {"message": "  demo valor  ", "count": 2, "items": ["a", "b"], "nested": {"ok": true}},
            "nodes": {"fetch": {"output": {"value": 4}}},
            "vars": {"threshold": 3},
            "run": {"id": "run-1"},
            "env": {"SAFE": "yes"},
            "secrets": {"API": "s3cr3t"}
        })
    }

    #[test]
    fn paths_operators_filters_and_functions() {
        let context = ctx();
        assert_eq!(
            evaluate("$json.message | trim | lower", &context).unwrap(),
            json!("demo valor")
        );
        assert_eq!(
            evaluate("$json.count + $vars.threshold", &context).unwrap(),
            json!(5)
        );
        assert_eq!(
            evaluate("$node.fetch.output.value", &context).unwrap(),
            json!(4)
        );
        assert_eq!(evaluate("$json['items'][1]", &context).unwrap(), json!("b"));
        assert_eq!(evaluate("len($json.items)", &context).unwrap(), json!(2));
        assert_eq!(
            evaluate("$json.nested.ok && $json.count >= 2", &context).unwrap(),
            json!(true)
        );
        assert_eq!(
            evaluate("!($json.count == 3)", &context).unwrap(),
            json!(true)
        );
        assert_eq!(
            evaluate("$node.missing.deep | default('fallback')", &context).unwrap(),
            json!("fallback")
        );
        assert_eq!(
            evaluate("coalesce($json.missing, null, 'x')", &context).unwrap(),
            json!("x")
        );
        assert_eq!(
            evaluate("first($json.items) + last($json.items)", &context).unwrap(),
            json!("ab")
        );
        assert_eq!(evaluate("$run.id", &context).unwrap(), json!("run-1"));
        assert_eq!(truthy(&json!({})), false);
        assert!(evaluate("$json.count / 0", &context).is_err());
        assert!(evaluate("$unknown", &context).is_err());
    }

    #[test]
    fn rejects_hostile_syntax_and_oversized_input() {
        for expression in [
            "process.exit()",
            "eval('1')",
            "$json.__proto__",
            "1; 2",
            "`rm -rf /`",
            "a == ",
            "'unterminated",
            "unknown_fn(1)",
            "$json | unknown",
            "(((((((((((((((((((((((((((((((((((1)))))))))))))))))))))))))))))))))))",
        ] {
            assert!(
                evaluate(expression, &ctx()).is_err(),
                "accepted: {expression}"
            );
        }
        assert!(evaluate(&"1+".repeat(MAX_EXPR_LEN), &ctx()).is_err());
    }

    #[test]
    fn templates_interpolate_without_code_execution() {
        let context = ctx();
        assert_eq!(
            render_template(
                "valor {{ $json.message | trim }} #{{ $json.count }}",
                &context
            )
            .unwrap(),
            "valor demo valor #2"
        );
        assert_eq!(
            render_template("node={{ $json.nested }}", &context).unwrap(),
            r#"node={"ok":true}"#
        );
        assert!(render_template("{{ $json.message", &context).is_err());
        let bomb = "{{ 1 }}".repeat(MAX_TEMPLATE_PARTS + 1);
        assert!(render_template(&bomb, &context).is_err());
    }

    #[test]
    fn boolean_short_circuit_avoids_missing_right_side() {
        let context = ctx();
        assert_eq!(
            evaluate("$json.missing && $json.also_missing", &context).unwrap(),
            json!(false)
        );
        assert!(evaluate("true || $json.missing", &context).unwrap() == json!(true));
    }
}
