//! Function and contract discovery (textual, Rust/Rattle-like syntax).
//!
//! Supported contract forms:
//! - Rattle clauses after the signature: `requires { expr }`, `ensures { expr }`
//! - Attributes above the function: `#[requires("expr")]`, `#[ensures = "expr"]`,
//!   `#[aflyx::requires(expr)]`, `#[total]` / `#[never_panics]`
//! - Comment directives above the function: `//@ requires: expr`,
//!   `//@ ensures: expr`, `//@ total`

use crate::mask::{
    LineMap, find_matching, is_ident_continue, is_ident_start, read_ident, slice_string,
    trimmed_slice, word_at,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ContractKind {
    Requires,
    Ensures,
}

#[derive(Clone, Debug)]
pub struct RawContract {
    pub kind: ContractKind,
    pub expr: String,
    pub line: usize,
    pub column: usize,
}

#[derive(Clone, Debug)]
pub struct Function {
    pub name: String,
    pub pub_fn: bool,
    pub unsafe_fn: bool,
    pub line: usize,
    pub column: usize,
    pub body_open: usize,
    pub body_close: usize,
    pub params: Vec<String>,
    pub return_type: Option<String>,
    pub contracts: Vec<RawContract>,
    pub total: bool,
}

pub fn find_functions(chars: &[char], masked: &[char], lines: &LineMap) -> Vec<Function> {
    let mut functions = Vec::new();
    let mut i = 0usize;
    while i < masked.len() {
        if is_ident_start(masked[i]) {
            if let Some((ident, end)) = read_ident(masked, i) {
                if ident == "fn" {
                    if let Some((func, next)) = parse_function(chars, masked, lines, i) {
                        functions.push(func);
                        i = next;
                        continue;
                    }
                }
                i = end;
                continue;
            }
        }
        i += 1;
    }
    functions
}

fn parse_function(
    chars: &[char],
    masked: &[char],
    lines: &LineMap,
    fn_pos: usize,
) -> Option<(Function, usize)> {
    let mut j = fn_pos + 2;
    while j < masked.len() && masked[j].is_whitespace() {
        j += 1;
    }
    let (name, ident_end) = read_ident(masked, j)?;
    j = ident_end;
    while j < masked.len() && masked[j].is_whitespace() {
        j += 1;
    }
    if j < masked.len() && masked[j] == '<' {
        j = skip_angle_generics(masked, j)?;
        while j < masked.len() && masked[j].is_whitespace() {
            j += 1;
        }
    }
    if j >= masked.len() || masked[j] != '(' {
        return None;
    }
    let params_open = j;
    let params_close = find_matching(masked, params_open, '(', ')')?;
    let params = split_params(&trimmed_slice(chars, masked, params_open + 1, params_close));
    j = params_close + 1;

    let mut contracts: Vec<RawContract> = Vec::new();
    let mut sig_end: Option<usize> = None;
    let mut body_open: Option<usize> = None;
    let mut paren_depth = 0usize;
    let mut bracket_depth = 0usize;
    while j < masked.len() {
        let is_requires = word_at(masked, j, "requires");
        let is_ensures = word_at(masked, j, "ensures");
        if is_requires || is_ensures {
            if sig_end.is_none() {
                sig_end = Some(j);
            }
            let kind = if is_requires {
                ContractKind::Requires
            } else {
                ContractKind::Ensures
            };
            let kw_len = if is_requires { 8 } else { 7 };
            let mut k = j + kw_len;
            while k < masked.len() && masked[k].is_whitespace() {
                k += 1;
            }
            if k < masked.len() && masked[k] == '{' {
                if let Some(close) = find_matching(masked, k, '{', '}') {
                    let expr = trimmed_slice(chars, masked, k + 1, close);
                    let (line, column) = lines.line_col(k);
                    contracts.push(RawContract {
                        kind,
                        expr,
                        line,
                        column,
                    });
                    j = close + 1;
                    continue;
                }
            }
            j = k;
            continue;
        }
        let c = masked[j];
        if c == '{' && paren_depth == 0 && bracket_depth == 0 {
            if sig_end.is_none() {
                sig_end = Some(j);
            }
            body_open = Some(j);
            break;
        }
        if c == ';' && paren_depth == 0 && bracket_depth == 0 {
            return None;
        }
        match c {
            '(' => paren_depth += 1,
            ')' => paren_depth = paren_depth.saturating_sub(1),
            '[' => bracket_depth += 1,
            ']' => bracket_depth = bracket_depth.saturating_sub(1),
            _ => {}
        }
        j += 1;
    }
    let body_open = body_open?;
    let body_close = find_matching(masked, body_open, '{', '}')?;
    let sig_end = sig_end.unwrap_or(body_open);
    let raw_ret = trimmed_slice(chars, masked, params_close + 1, sig_end);
    let return_type = parse_return_type(&raw_ret);

    let (fn_line, fn_col) = lines.line_col(fn_pos);
    let (line_start, line_end) = lines.line_span(chars.len(), fn_line);
    let prefix = slice_string(chars, line_start, fn_pos.min(line_end));
    let pub_fn = contains_word(&prefix, "pub");
    let unsafe_fn = contains_word(&prefix, "unsafe");

    let mut total = false;
    let mut previous: Vec<(usize, String)> = Vec::new();
    let mut line_no = fn_line.saturating_sub(1);
    while line_no >= 1 {
        let (ls, le) = lines.line_span(chars.len(), line_no);
        let text = slice_string(chars, ls, le);
        let trimmed = text.trim();
        if trimmed.is_empty() {
            break;
        }
        if !(trimmed.starts_with("#[") || trimmed.starts_with("//")) {
            break;
        }
        previous.push((line_no, text));
        if line_no == 1 {
            break;
        }
        line_no -= 1;
    }
    for (ln, text) in previous.into_iter().rev() {
        parse_directive_line(&text, ln, &mut contracts, &mut total);
    }

    Some((
        Function {
            name,
            pub_fn,
            unsafe_fn,
            line: fn_line,
            column: fn_col,
            body_open,
            body_close,
            params,
            return_type,
            contracts,
            total,
        },
        body_close + 1,
    ))
}

fn skip_angle_generics(chars: &[char], open: usize) -> Option<usize> {
    let mut depth = 0usize;
    let mut i = open;
    while i < chars.len() {
        let c = chars[i];
        if c == '<' {
            depth += 1;
        } else if c == '-' && i + 1 < chars.len() && chars[i + 1] == '>' {
            i += 2;
            continue;
        } else if c == '>' {
            depth = depth.saturating_sub(1);
            if depth == 0 {
                return Some(i + 1);
            }
        }
        i += 1;
    }
    None
}

fn split_params(inner: &str) -> Vec<String> {
    let mut params = Vec::new();
    let mut current = String::new();
    let mut paren = 0i32;
    let mut bracket = 0i32;
    let mut brace = 0i32;
    let mut angle = 0i32;
    for c in inner.chars() {
        match c {
            '(' => paren += 1,
            ')' => paren -= 1,
            '[' => bracket += 1,
            ']' => bracket -= 1,
            '{' => brace += 1,
            '}' => brace -= 1,
            '<' => angle += 1,
            '>' => {
                if angle > 0 {
                    angle -= 1;
                }
            }
            ',' if paren == 0 && bracket == 0 && brace == 0 && angle == 0 => {
                params.push(std::mem::take(&mut current));
                continue;
            }
            _ => {}
        }
        current.push(c);
    }
    if !current.trim().is_empty() {
        params.push(current);
    }
    params
        .into_iter()
        .map(|p| collapse_ws(p.trim()))
        .filter(|p| !p.is_empty() && !is_self_param(p))
        .collect()
}

fn is_self_param(param: &str) -> bool {
    let before_colon = param.split(':').next().unwrap_or(param).trim();
    let receiver = before_colon.trim_start_matches('&').trim_start();
    let receiver = receiver.strip_prefix("mut ").unwrap_or(receiver).trim();
    receiver == "self"
}

fn parse_return_type(raw: &str) -> Option<String> {
    let raw = raw.trim();
    let raw = raw.strip_prefix("->").unwrap_or(raw).trim();
    if raw.is_empty() {
        return None;
    }
    let raw = match find_keyword_byte(raw, "where") {
        Some(idx) => raw[..idx].trim(),
        None => raw,
    };
    if raw.is_empty() || raw == "()" {
        return None;
    }
    Some(collapse_ws(raw))
}

fn collapse_ws(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn find_keyword_byte(s: &str, word: &str) -> Option<usize> {
    let mut prev_is_ident = false;
    for (i, c) in s.char_indices() {
        if !prev_is_ident && s[i..].starts_with(word) {
            let after = i + word.len();
            let after_ok = s[after..]
                .chars()
                .next()
                .map(|c| !is_ident_continue(c))
                .unwrap_or(true);
            if after_ok {
                return Some(i);
            }
        }
        prev_is_ident = is_ident_continue(c);
    }
    None
}

fn contains_word(text: &str, word: &str) -> bool {
    find_keyword_byte(text, word).is_some()
}

fn directive_is(rest: &str, name: &str) -> bool {
    if !rest.starts_with(name) {
        return false;
    }
    let after = rest[name.len()..].chars().next();
    after.is_none_or(|c| c.is_whitespace() || c == ':' || c == '(')
}

fn directive_value(rest: &str, name: &str) -> Option<String> {
    if !rest.starts_with(name) {
        return None;
    }
    let mut after = rest[name.len()..].trim_start();
    let boundary = after
        .chars()
        .next()
        .is_none_or(|c| c == ':' || c == '=' || c == '(' || c.is_whitespace());
    if !boundary {
        return None;
    }
    if let Some(rest) = after.strip_prefix(':') {
        after = rest.trim_start();
    } else if let Some(rest) = after.strip_prefix('=') {
        after = rest.trim_start();
    }
    let mut value = after.trim();
    if value.starts_with('(') && value.ends_with(')') && value.len() >= 2 {
        value = value[1..value.len() - 1].trim();
    }
    Some(unquote(value))
}

fn parse_directive_line(
    line: &str,
    line_no: usize,
    contracts: &mut Vec<RawContract>,
    total: &mut bool,
) {
    let trimmed = line.trim();
    if let Some(rest) = trimmed.strip_prefix("//@") {
        let rest = rest.trim();
        if directive_is(rest, "total") || directive_is(rest, "never_panics") {
            *total = true;
        }
        if let Some(expr) = directive_value(rest, "requires") {
            if !expr.is_empty() {
                contracts.push(RawContract {
                    kind: ContractKind::Requires,
                    expr,
                    line: line_no,
                    column: 1,
                });
            }
        }
        if let Some(expr) = directive_value(rest, "ensures") {
            if !expr.is_empty() {
                contracts.push(RawContract {
                    kind: ContractKind::Ensures,
                    expr,
                    line: line_no,
                    column: 1,
                });
            }
        }
        return;
    }
    let mut search_from = 0usize;
    while let Some(rel) = trimmed[search_from..].find("#[") {
        let start = search_from + rel + 2;
        let Some(close) = find_attr_close(trimmed, start) else {
            break;
        };
        let inner = trimmed[start..close].trim();
        if attribute_named(inner, "total").is_some()
            || attribute_named(inner, "never_panics").is_some()
        {
            *total = true;
        }
        for (name, kind) in [
            ("requires", ContractKind::Requires),
            ("ensures", ContractKind::Ensures),
        ] {
            if let Some(expr) = attribute_named(inner, name) {
                let expr = expr.trim();
                if !expr.is_empty() {
                    contracts.push(RawContract {
                        kind,
                        expr: expr.to_string(),
                        line: line_no,
                        column: 1,
                    });
                }
            }
        }
        search_from = close + 1;
        if search_from >= trimmed.len() {
            break;
        }
    }
}

/// Find the `]` closing an attribute whose inner content starts at `start`
/// (i.e. `start` is just after `#[`). Returns the byte index of that `]`.
fn find_attr_close(line: &str, start: usize) -> Option<usize> {
    let bytes = line.as_bytes();
    let mut depth = 1usize;
    let mut in_string = false;
    let mut escaped = false;
    let mut i = start;
    while i < bytes.len() {
        let b = bytes[i];
        if in_string {
            if escaped {
                escaped = false;
            } else if b == b'\\' {
                escaped = true;
            } else if b == b'"' {
                in_string = false;
            }
            i += 1;
            continue;
        }
        match b {
            b'"' => in_string = true,
            b'[' => depth += 1,
            b']' => {
                depth -= 1;
                if depth == 0 {
                    return Some(i);
                }
            }
            _ => {}
        }
        i += 1;
    }
    None
}

/// Parse one attribute body (text between `#[` and `]`). Returns `Some(expr)`
/// when the attribute is `name` (optionally prefixed with `aflyx::`).
fn attribute_named(inner: &str, name: &str) -> Option<String> {
    let inner = inner.trim();
    let inner = inner.strip_prefix("aflyx::").unwrap_or(inner).trim();
    if !inner.starts_with(name) {
        return None;
    }
    let rest = inner[name.len()..].trim();
    let next = rest.chars().next();
    if let Some(c) = next {
        if !matches!(c, '(' | '{' | '=') {
            return None;
        }
    }
    if rest.is_empty() {
        return Some(String::new());
    }
    if rest.starts_with('(') && rest.ends_with(')') && rest.len() >= 2 {
        return Some(unquote(rest[1..rest.len() - 1].trim()));
    }
    if rest.starts_with('{') && rest.ends_with('}') && rest.len() >= 2 {
        return Some(rest[1..rest.len() - 1].trim().to_string());
    }
    if let Some(value) = rest.strip_prefix('=') {
        return Some(unquote(value.trim()));
    }
    None
}

fn unquote(value: &str) -> String {
    let value = value.trim();
    if value.len() >= 2 && value.starts_with('"') && value.ends_with('"') {
        let mut out = String::new();
        let mut chars = value[1..value.len() - 1].chars();
        while let Some(c) = chars.next() {
            if c == '\\' {
                match chars.next() {
                    Some('n') | Some('t') | Some('r') => out.push(' '),
                    Some(other) => out.push(other),
                    None => {}
                }
            } else {
                out.push(c);
            }
        }
        out
    } else {
        value.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mask::mask_chars;

    fn parse(source: &str) -> Vec<Function> {
        let chars: Vec<char> = source.chars().collect();
        let masked = mask_chars(&chars);
        let lines = LineMap::new(&chars);
        find_functions(&chars, &masked, &lines)
    }

    #[test]
    fn finds_functions_and_rattle_clauses() {
        let source = r#"
pub fn max(x: u8, y: u8) -> u8
    requires { x > 0 }
    ensures { result >= x }
{
    if x < y { y } else { x }
}

fn no_body(x: u32);
"#;
        let fns = parse(source);
        assert_eq!(fns.len(), 1);
        let f = &fns[0];
        assert_eq!(f.name, "max");
        assert!(f.pub_fn);
        assert_eq!(f.params, vec!["x: u8", "y: u8"]);
        assert_eq!(f.return_type.as_deref(), Some("u8"));
        assert_eq!(f.contracts.len(), 2);
        assert_eq!(f.contracts[0].kind, ContractKind::Requires);
        assert_eq!(f.contracts[0].expr, "x > 0");
        assert_eq!(f.contracts[1].kind, ContractKind::Ensures);
        assert_eq!(f.contracts[1].expr, "result >= x");
        assert_eq!(f.line, 2);
    }

    #[test]
    fn parses_attributes_comments_and_totals() {
        let source = r#"
#[total]
//@ requires: n > 0
//@ ensures: result == n
fn id<T>(n: T) -> T where T: Copy {
    n
}

#[aflyx::total]
#[ensures("result == 0")]
pub(crate) fn zero() -> u32 { 0 }
"#;
        let fns = parse(source);
        assert_eq!(fns.len(), 2);
        let id = &fns[0];
        assert!(id.total);
        assert_eq!(id.params, vec!["n: T"]);
        assert_eq!(id.return_type.as_deref(), Some("T"));
        assert_eq!(id.contracts.len(), 2);
        assert_eq!(id.contracts[0].kind, ContractKind::Requires);
        assert_eq!(id.contracts[0].expr, "n > 0");
        assert_eq!(id.contracts[1].kind, ContractKind::Ensures);
        assert_eq!(id.contracts[1].expr, "result == n");
        let zero = &fns[1];
        assert!(zero.total);
        assert!(zero.pub_fn);
        assert_eq!(zero.contracts.len(), 1);
        assert_eq!(zero.contracts[0].expr, "result == 0");
    }

    #[test]
    fn ignores_masked_keywords_and_function_pointer_types() {
        let source = r#"
fn real(cb: fn(u32) -> u32) -> u32 {
    // fn fake() { .unwrap() }
    let s = "fn other() { }";
    cb(1)
}
"#;
        let fns = parse(source);
        assert_eq!(fns.len(), 1);
        assert_eq!(fns[0].name, "real");
        assert_eq!(fns[0].params, vec!["cb: fn(u32) -> u32"]);
        assert_eq!(fns[0].return_type.as_deref(), Some("u32"));
    }
}
