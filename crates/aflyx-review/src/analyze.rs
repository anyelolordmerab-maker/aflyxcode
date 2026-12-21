//! Proof-obligation generation and heuristic discharging (Rattle-style).

use std::collections::BTreeSet;

use crate::mask::{
    LineMap, is_ident_continue, is_ident_start, read_ident, slice_string, squash, trimmed_slice,
};
use crate::parse::{ContractKind, Function, RawContract};
use crate::{ContractCounts, FileReview, Obligation, Severity, Status};

const MAX_PANICS: usize = 64;
const MAX_WARNINGS_PER_FUNCTION: usize = 10;
const MAX_FACTS: usize = 16;
const MAX_SNIPPET_CHARS: usize = 120;

pub fn analyze(
    functions: &[Function],
    file: &str,
    chars: &[char],
    masked: &[char],
    lines: &LineMap,
    strict: bool,
) -> FileReview {
    let mut obligations: Vec<Obligation> = Vec::new();
    let mut counts = ContractCounts::default();
    let mut seq = 0usize;

    for func in functions {
        let requires: Vec<&RawContract> = func
            .contracts
            .iter()
            .filter(|c| c.kind == ContractKind::Requires)
            .collect();
        let ensures: Vec<&RawContract> = func
            .contracts
            .iter()
            .filter(|c| c.kind == ContractKind::Ensures)
            .collect();
        counts.requires += requires.len();
        counts.ensures += ensures.len();
        if func.total {
            counts.total += 1;
        }

        let start_line = func.line;
        let end_line = lines.line_col(func.body_close).0;
        let mut proofs: Vec<String> = Vec::new();
        let mut invariants: Vec<(String, usize)> = Vec::new();
        let mut has_variant = false;
        for ln in start_line..=end_line {
            let (ls, le) = lines.line_span(chars.len(), ln);
            let text = slice_string(chars, ls, le);
            let trimmed = text.trim();
            let Some(rest) = trimmed.strip_prefix("//@") else {
                continue;
            };
            let rest = rest.trim();
            if let Some(expr) =
                directive_arg(rest, "proved").or_else(|| directive_arg(rest, "proof"))
            {
                let expr = expr.trim();
                let expr = expr.strip_prefix("ensures ").unwrap_or(&expr).trim();
                if !expr.is_empty() {
                    proofs.push(expr.to_string());
                }
            } else if let Some(expr) = directive_arg(rest, "invariant") {
                let expr = expr.trim();
                if !expr.is_empty() {
                    invariants.push((expr.to_string(), ln));
                }
            } else if directive_starts(rest, "variant") || directive_starts(rest, "decreases") {
                has_variant = true;
            }
        }
        counts.invariants += invariants.len();

        let (asserted_top, asserted_all) =
            scan_assertions(chars, masked, func.body_open, func.body_close);
        let (panics, unsafe_blocks, loops) = scan_panics(chars, masked, lines, func);
        let facts = build_facts(
            &func.params,
            func.return_type.as_deref(),
            &proofs,
            &asserted_top,
        );
        let proof_squashed: Vec<String> = proofs.iter().map(|p| squash(p)).collect();
        let top_squashed: Vec<String> = asserted_top.iter().map(|a| squash(a)).collect();
        let all_squashed: Vec<String> = asserted_all.iter().map(|a| squash(a)).collect();
        let result_expr = result_expression(chars, masked, func.body_open, func.body_close);
        let result_squashed = result_expr.as_deref().map(squash);
        let unsigned_ret = func.return_type.as_deref().is_some_and(is_unsigned_type);
        let has_contract = !func.contracts.is_empty() || func.total;
        let mut helper = ObPush {
            file,
            seq: &mut seq,
            obligations: &mut obligations,
        };

        for contract in &requires {
            helper.push(
                contract.line,
                contract.column,
                &func.name,
                "requires",
                contract.expr.clone(),
                Status::Assumed,
                Severity::Info,
                "precondition assumed inside the function; every caller must discharge it"
                    .to_string(),
                facts.clone(),
                "Check the precondition at each call site with assert!/debug_assert! or a //@ proved: line.",
            );
        }

        for contract in &ensures {
            let g = squash(&contract.expr);
            let (status, severity, detail, suggestion) = if g == "true" {
                (
                    Status::Discharged,
                    Severity::Info,
                    "trivial goal `true`".to_string(),
                    String::new(),
                )
            } else if g == "result==result" {
                (
                    Status::Discharged,
                    Severity::Info,
                    "reflexive goal".to_string(),
                    String::new(),
                )
            } else if proof_squashed.iter().any(|p| p.as_str() == g.as_str()) {
                (
                    Status::Discharged,
                    Severity::Info,
                    "handwritten proof (//@ proved)".to_string(),
                    String::new(),
                )
            } else if top_squashed.iter().any(|a| a.as_str() == g.as_str()) {
                (
                    Status::Discharged,
                    Severity::Info,
                    "discharged by an unconditional assert!/debug_assert! in the body".to_string(),
                    String::new(),
                )
            } else if result_squashed
                .as_ref()
                .is_some_and(|r| relation_matches_result(&contract.expr, r))
            {
                (
                    Status::Discharged,
                    Severity::Info,
                    "syntactically equal to the returned expression".to_string(),
                    String::new(),
                )
            } else if result_squashed.as_deref() == Some("true") && g == "result" {
                (
                    Status::Discharged,
                    Severity::Info,
                    "body returns true".to_string(),
                    String::new(),
                )
            } else if unsigned_ret && (g == "result>=0" || g == "0<=result") {
                (
                    Status::Discharged,
                    Severity::Info,
                    "unsigned return type cannot be negative".to_string(),
                    String::new(),
                )
            } else {
                (
                    Status::Open,
                    Severity::Error,
                    "could not be discharged heuristically".to_string(),
                    format!(
                        "Add an unconditional `assert!({})`/`debug_assert!({})`, write `//@ proved: {}` with its proof, or make the returned expression match the goal.",
                        contract.expr, contract.expr, contract.expr
                    ),
                )
            };
            helper.push(
                contract.line,
                contract.column,
                &func.name,
                "ensures",
                contract.expr.clone(),
                status,
                severity,
                detail,
                facts.clone(),
                &suggestion,
            );
        }

        for (expr, line) in &invariants {
            let g = squash(expr);
            let discharged = g == "true"
                || proof_squashed.iter().any(|p| p.as_str() == g.as_str())
                || all_squashed.iter().any(|a| a.as_str() == g.as_str());
            let (status, severity, detail, suggestion) = if discharged {
                (
                    Status::Discharged,
                    Severity::Info,
                    "loop invariant discharged".to_string(),
                    String::new(),
                )
            } else {
                (
                    Status::Open,
                    Severity::Error,
                    "loop invariant not proved".to_string(),
                    format!(
                        "Prove it with `//@ proved: {expr}` or an assert!/debug_assert! inside the loop."
                    ),
                )
            };
            helper.push(
                *line,
                1,
                &func.name,
                "invariant",
                format!("invariant: {expr}"),
                status,
                severity,
                detail,
                facts.clone(),
                &suggestion,
            );
        }

        if func.total {
            if panics.is_empty() {
                helper.push(
                    func.line,
                    func.column,
                    &func.name,
                    "total",
                    "total: no panics and no overflows".to_string(),
                    Status::Discharged,
                    Severity::Info,
                    "no heuristic panic/overflow sources in the body".to_string(),
                    facts.clone(),
                    "",
                );
            } else {
                let mut detail = format!("{} heuristic panic/overflow source(s): ", panics.len());
                for (idx, hit) in panics.iter().take(6).enumerate() {
                    if idx > 0 {
                        detail.push_str("; ");
                    }
                    detail.push_str(&format!(
                        "{} at line {} (`{}`)",
                        hit.kind,
                        hit.line,
                        clip(&hit.snippet, 60)
                    ));
                }
                if panics.len() > 6 {
                    detail.push_str(&format!("; +{} more", panics.len() - 6));
                }
                helper.push(
                    func.line,
                    func.column,
                    &func.name,
                    "total",
                    "total: no panics and no overflows".to_string(),
                    Status::Open,
                    Severity::Error,
                    detail,
                    facts.clone(),
                    "Replace unwrap/expect/panic with explicit handling, use get()/checked_*/saturating_* and proven indices, then add `//@ proved:` lines for what remains.",
                );
            }
            if loops > 0 {
                if has_variant {
                    helper.push(
                        func.line,
                        func.column,
                        &func.name,
                        "termination",
                        "termination: every loop needs a decreasing variant".to_string(),
                        Status::Discharged,
                        Severity::Info,
                        format!("{loops} loop(s) with a declared //@ variant"),
                        facts.clone(),
                        "",
                    );
                } else {
                    helper.push(
                        func.line,
                        func.column,
                        &func.name,
                        "termination",
                        "termination: every loop needs a decreasing variant".to_string(),
                        Status::Open,
                        Severity::Error,
                        format!("{loops} loop(s) without //@ variant:/decreases:"),
                        facts.clone(),
                        "Add `//@ variant: EXPR` with a measure that strictly decreases on each iteration.",
                    );
                }
            }
        } else {
            for hit in panics.iter().take(MAX_WARNINGS_PER_FUNCTION) {
                helper.push(
                    hit.line,
                    hit.column,
                    &func.name,
                    "panic_risk",
                    format!("{}: {}", hit.kind, clip(&hit.snippet, 80)),
                    Status::Open,
                    Severity::Warning,
                    format!(
                        "heuristic panic/overflow source ({}) outside a #[total] function",
                        hit.kind
                    ),
                    facts.clone(),
                    "Handle it explicitly, or mark the function #[total] and discharge the goal.",
                );
            }
            if panics.len() > MAX_WARNINGS_PER_FUNCTION {
                helper.push(
                    func.line,
                    func.column,
                    &func.name,
                    "panic_risk",
                    format!(
                        "+{} more panic/overflow sources",
                        panics.len() - MAX_WARNINGS_PER_FUNCTION
                    ),
                    Status::Open,
                    Severity::Warning,
                    "truncated warning list".to_string(),
                    facts.clone(),
                    "Handle them explicitly, or mark the function #[total] and discharge the goal.",
                );
            }
        }

        if !unsafe_blocks.is_empty() {
            let proved_unsafe = proof_squashed.iter().any(|p| p.as_str() == "unsafe");
            let goal = format!("unsafe {{ ... }} ({} block(s))", unsafe_blocks.len());
            if proved_unsafe {
                helper.push(
                    unsafe_blocks[0].0,
                    unsafe_blocks[0].1,
                    &func.name,
                    "memory_safety",
                    goal,
                    Status::Discharged,
                    Severity::Info,
                    "unsafe justified by //@ proved: unsafe".to_string(),
                    facts.clone(),
                    "",
                );
            } else {
                let mut detail = format!("{} unsafe block(s) at line(s) ", unsafe_blocks.len());
                detail.push_str(
                    &unsafe_blocks
                        .iter()
                        .map(|(line, _)| line.to_string())
                        .collect::<Vec<_>>()
                        .join(", "),
                );
                helper.push(
                    unsafe_blocks[0].0,
                    unsafe_blocks[0].1,
                    &func.name,
                    "memory_safety",
                    goal,
                    Status::Open,
                    Severity::Error,
                    detail,
                    facts.clone(),
                    "Shrink the unsafe block, document and prove its invariants, then add `//@ proved: unsafe`.",
                );
            }
        } else if func.unsafe_fn {
            helper.push(
                func.line,
                func.column,
                &func.name,
                "memory_safety",
                "unsafe fn safety contract".to_string(),
                Status::Open,
                Severity::Warning,
                "unsafe function: its # Safety contract is not documented as a contract"
                    .to_string(),
                facts.clone(),
                "Document `# Safety` and declare requires/ensures contracts.",
            );
        }

        if strict && !has_contract && (func.pub_fn || file.ends_with(".rt")) {
            helper.push(
                func.line,
                func.column,
                &func.name,
                "missing_contract",
                "contract".to_string(),
                Status::Open,
                Severity::Error,
                "public function without requires/ensures/#[total]".to_string(),
                facts.clone(),
                "Declare at least `requires { ... }`, `ensures { ... }` or `#[total]`.",
            );
        }
    }

    FileReview {
        functions: functions.len(),
        contracts: counts,
        obligations,
    }
}

struct ObPush<'a> {
    file: &'a str,
    seq: &'a mut usize,
    obligations: &'a mut Vec<Obligation>,
}

impl ObPush<'_> {
    #[allow(clippy::too_many_arguments)]
    fn push(
        &mut self,
        line: usize,
        column: usize,
        function: &str,
        kind: &str,
        goal: String,
        status: Status,
        severity: Severity,
        detail: String,
        facts: Vec<String>,
        suggestion: &str,
    ) {
        *self.seq += 1;
        self.obligations.push(Obligation {
            id: format!("{}#{}:{}:{}", self.file, self.seq, line, kind),
            file: self.file.to_string(),
            line,
            column,
            function: function.to_string(),
            kind: kind.to_string(),
            goal,
            status,
            severity,
            detail,
            facts,
            suggestion: suggestion.to_string(),
        });
    }
}

fn directive_arg(rest: &str, name: &str) -> Option<String> {
    if !rest.starts_with(name) {
        return None;
    }
    let after = &rest[name.len()..];
    let boundary = after
        .chars()
        .next()
        .is_none_or(|c| c == ':' || c == '=' || c == '(' || c.is_whitespace());
    if !boundary {
        return None;
    }
    let mut value = after.trim_start();
    if let Some(rest) = value.strip_prefix(':') {
        value = rest.trim_start();
    } else if let Some(rest) = value.strip_prefix('=') {
        value = rest.trim_start();
    }
    if value.starts_with('(') && value.ends_with(')') && value.len() >= 2 {
        value = value[1..value.len() - 1].trim();
    }
    Some(value.trim().to_string())
}

fn directive_starts(rest: &str, name: &str) -> bool {
    if !rest.starts_with(name) {
        return false;
    }
    rest[name.len()..]
        .chars()
        .next()
        .is_none_or(|c| c.is_whitespace() || c == ':' || c == '=' || c == '(')
}

fn is_unsigned_type(ty: &str) -> bool {
    let t = ty.trim();
    let t = t.strip_prefix("mut ").unwrap_or(t).trim();
    matches!(t, "u8" | "u16" | "u32" | "u64" | "u128" | "usize")
}

fn relation_matches_result(goal: &str, result_squashed: &str) -> bool {
    if result_squashed.is_empty() {
        return false;
    }
    let g = squash(goal);
    if let Some(rhs) = g.strip_prefix("result==") {
        return rhs == result_squashed;
    }
    if let Some(lhs) = g.strip_suffix("==result") {
        return lhs == result_squashed;
    }
    if let Some(rhs) = g.strip_prefix("result≡") {
        return rhs == result_squashed;
    }
    if let Some(lhs) = g.strip_suffix("≡result") {
        return lhs == result_squashed;
    }
    if !g.contains("==")
        && !g.contains("!=")
        && !g.contains("<=")
        && !g.contains(">=")
        && !g.contains("=>")
    {
        if let Some(pos) = g.find('=') {
            let lhs = &g[..pos];
            let rhs = &g[pos + 1..];
            if lhs == "result" {
                return rhs == result_squashed;
            }
            if rhs == "result" {
                return lhs == result_squashed;
            }
        }
    }
    false
}

fn build_facts(
    params: &[String],
    return_type: Option<&str>,
    proofs: &[String],
    asserted: &[String],
) -> Vec<String> {
    let mut facts: Vec<String> = Vec::new();
    for param in params {
        let fact = param_fact(param);
        if !fact.is_empty() {
            facts.push(fact);
        }
    }
    if let Some(ret) = return_type {
        facts.push(format!("result: {ret}"));
    }
    for proof in proofs.iter().rev().take(4) {
        facts.push(format!("proved: {proof}"));
    }
    for expr in asserted.iter().take(4) {
        facts.push(format!("asserted: {expr}"));
    }
    facts.truncate(MAX_FACTS);
    facts
}

fn param_fact(param: &str) -> String {
    let param = param.trim();
    let chars: Vec<char> = param.chars().collect();
    let mut paren = 0i32;
    let mut bracket = 0i32;
    let mut brace = 0i32;
    let mut angle = 0i32;
    for (i, c) in chars.iter().enumerate() {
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
            ':' if paren == 0 && bracket == 0 && brace == 0 && angle == 0 => {
                let name: String = chars[..i].iter().collect();
                let name = name.trim().trim_start_matches("mut ").trim();
                let ty: String = chars[i + 1..].iter().collect();
                let ty = ty.trim();
                if ty.is_empty() {
                    return name.to_string();
                }
                return format!("{name}: {ty}");
            }
            _ => {}
        }
    }
    param.to_string()
}

fn clip(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_string();
    }
    let mut out: String = text.chars().take(max.saturating_sub(1)).collect();
    out.push('…');
    out
}

fn line_snippet(chars: &[char], lines: &LineMap, pos: usize) -> String {
    let (line, _) = lines.line_col(pos);
    let (ls, le) = lines.line_span(chars.len(), line);
    let text: String = chars[ls..le].iter().collect();
    clip(text.trim(), MAX_SNIPPET_CHARS)
}

fn find_matching_in(
    chars: &[char],
    open: usize,
    limit: usize,
    open_ch: char,
    close_ch: char,
) -> Option<usize> {
    if open >= limit || chars[open] != open_ch {
        return None;
    }
    let mut depth = 0usize;
    let mut i = open;
    while i < limit {
        if chars[i] == open_ch {
            depth += 1;
        } else if chars[i] == close_ch {
            depth -= 1;
            if depth == 0 {
                return Some(i);
            }
        }
        i += 1;
    }
    None
}

fn scan_assertions(
    chars: &[char],
    masked: &[char],
    body_open: usize,
    body_close: usize,
) -> (Vec<String>, Vec<String>) {
    let mut top = Vec::new();
    let mut all = Vec::new();
    let mut depth = 0i32;
    let mut i = body_open + 1;
    while i < body_close {
        let c = masked[i];
        if c == '{' {
            depth += 1;
            i += 1;
            continue;
        }
        if c == '}' {
            depth -= 1;
            i += 1;
            continue;
        }
        if is_ident_start(c) {
            if let Some((ident, ident_end)) = read_ident(masked, i) {
                let is_assert = matches!(
                    ident.as_str(),
                    "assert" | "debug_assert" | "assert_eq" | "assert_ne"
                );
                if is_assert {
                    let mut k = ident_end;
                    while k < body_close && masked[k].is_whitespace() {
                        k += 1;
                    }
                    if k < body_close && masked[k] == '!' {
                        k += 1;
                        while k < body_close && masked[k].is_whitespace() {
                            k += 1;
                        }
                        if k < body_close && matches!(masked[k], '(' | '[' | '{') {
                            let open_ch = masked[k];
                            let close_ch = match open_ch {
                                '(' => ')',
                                '[' => ']',
                                _ => '}',
                            };
                            if let Some(close) =
                                find_matching_in(masked, k, body_close, open_ch, close_ch)
                            {
                                let inner = slice_string(chars, k + 1, close);
                                if let Some(expr) = assertion_expr(&ident, &inner) {
                                    all.push(expr.clone());
                                    if depth == 0 {
                                        top.push(expr);
                                    }
                                }
                                i = close + 1;
                                continue;
                            }
                        }
                    }
                }
                i = ident_end;
                continue;
            }
        }
        i += 1;
    }
    (top, all)
}

fn assertion_expr(ident: &str, inner: &str) -> Option<String> {
    let args = split_assert_args(inner);
    match ident {
        "assert" | "debug_assert" => args.first().map(|a| a.trim().to_string()),
        "assert_eq" => {
            if args.len() >= 2 {
                Some(format!("{} == {}", args[0].trim(), args[1].trim()))
            } else {
                None
            }
        }
        "assert_ne" => {
            if args.len() >= 2 {
                Some(format!("{} != {}", args[0].trim(), args[1].trim()))
            } else {
                None
            }
        }
        _ => None,
    }
}

fn split_assert_args(inner: &str) -> Vec<String> {
    let mut args = Vec::new();
    let mut current = String::new();
    let mut depth = 0i32;
    let mut in_string = false;
    let mut escaped = false;
    for c in inner.chars() {
        if in_string {
            current.push(c);
            if escaped {
                escaped = false;
            } else if c == '\\' {
                escaped = true;
            } else if c == '"' {
                in_string = false;
            }
            continue;
        }
        match c {
            '"' => {
                in_string = true;
                current.push(c);
            }
            '(' | '[' | '{' => {
                depth += 1;
                current.push(c);
            }
            ')' | ']' | '}' => {
                depth -= 1;
                current.push(c);
            }
            ',' if depth == 0 => {
                args.push(std::mem::take(&mut current));
            }
            _ => current.push(c),
        }
    }
    if !current.trim().is_empty() {
        args.push(current);
    }
    args
}

struct PanicHit {
    kind: &'static str,
    line: usize,
    column: usize,
    snippet: String,
}

fn scan_panics(
    chars: &[char],
    masked: &[char],
    lines: &LineMap,
    func: &Function,
) -> (Vec<PanicHit>, Vec<(usize, usize)>, usize) {
    let body_start = func.body_open + 1;
    let body_end = func.body_close;
    let mut hits: Vec<PanicHit> = Vec::new();
    let mut seen: BTreeSet<(usize, usize, &'static str)> = BTreeSet::new();
    let mut unsafe_blocks: Vec<(usize, usize)> = Vec::new();
    let mut loops = 0usize;
    let mut pos = body_start;

    while pos < body_end && hits.len() < MAX_PANICS {
        let c = masked[pos];
        if is_ident_start(c) {
            if let Some((ident, end)) = read_ident(masked, pos) {
                let macro_kind = match ident.as_str() {
                    "panic" => Some("panic"),
                    "unreachable" => Some("unreachable"),
                    "todo" => Some("todo"),
                    "unimplemented" => Some("unimplemented"),
                    "assert" => Some("assert"),
                    "assert_eq" => Some("assert_eq"),
                    "assert_ne" => Some("assert_ne"),
                    _ => None,
                };
                if let Some(kind) = macro_kind {
                    let mut k = end;
                    while k < body_end && masked[k].is_whitespace() {
                        k += 1;
                    }
                    if k < body_end && masked[k] == '!' {
                        let mut m = k + 1;
                        while m < body_end && masked[m].is_whitespace() {
                            m += 1;
                        }
                        let mut close = None;
                        if m < body_end && matches!(masked[m], '(' | '[' | '{') {
                            let open_ch = masked[m];
                            let close_ch = match open_ch {
                                '(' => ')',
                                '[' => ']',
                                _ => '}',
                            };
                            close = find_matching_in(masked, m, body_end, open_ch, close_ch);
                        }
                        let mut harmless = false;
                        if ident == "assert" {
                            if let Some(close) = close {
                                let inner = trimmed_slice(chars, masked, m + 1, close);
                                harmless = squash(&inner) == "true";
                            }
                        }
                        if !harmless {
                            push_hit(&mut hits, &mut seen, chars, lines, kind, pos, pos);
                        }
                        if let Some(close) = close {
                            pos = close + 1;
                        } else {
                            pos = end;
                        }
                        continue;
                    }
                    pos = end;
                    continue;
                }
                match ident.as_str() {
                    "unsafe" => {
                        let mut k = end;
                        while k < body_end && masked[k].is_whitespace() {
                            k += 1;
                        }
                        if k < body_end && masked[k] == '{' {
                            let (line, column) = lines.line_col(pos);
                            unsafe_blocks.push((line, column));
                        }
                        pos = end;
                        continue;
                    }
                    "while" | "loop" => {
                        loops += 1;
                        pos = end;
                        continue;
                    }
                    "for" => {
                        let mut k = end;
                        while k < body_end && masked[k].is_whitespace() {
                            k += 1;
                        }
                        if !(k < body_end && masked[k] == '<') {
                            loops += 1;
                        }
                        pos = end;
                        continue;
                    }
                    _ => {
                        pos = end;
                        continue;
                    }
                }
            }
        }
        if c == '.' {
            if let Some((ident, end)) = read_ident(masked, pos + 1) {
                let kind = match ident.as_str() {
                    "unwrap" | "unwrap_err" => Some("unwrap"),
                    "expect" | "expect_err" => Some("expect"),
                    _ => None,
                };
                if let Some(kind) = kind {
                    let mut k = end;
                    while k < body_end && masked[k].is_whitespace() {
                        k += 1;
                    }
                    if k < body_end && masked[k] == '(' {
                        push_hit(&mut hits, &mut seen, chars, lines, kind, pos, pos + 1);
                        pos = end;
                        continue;
                    }
                }
            }
            pos += 1;
            continue;
        }
        if c == '[' {
            if let Some(prev) = prev_non_space(masked, body_start, pos) {
                let p = masked[prev];
                if is_ident_continue(p) || p == ')' || p == ']' {
                    push_hit(&mut hits, &mut seen, chars, lines, "index", pos, pos);
                }
            }
            pos += 1;
            continue;
        }
        if matches!(c, '/' | '%') {
            if pos + 1 < body_end && masked[pos + 1] == '=' {
                if prev_is_expr_end(masked, body_start, pos)
                    && !prev_token_is_keyword(masked, body_start, pos)
                {
                    push_hit(&mut hits, &mut seen, chars, lines, "arithmetic", pos, pos);
                }
                pos += 2;
                continue;
            }
            if prev_is_expr_end(masked, body_start, pos)
                && !prev_token_is_keyword(masked, body_start, pos)
                && !rhs_is_safe_divisor(masked, pos + 1, body_end)
            {
                let kind = if c == '/' { "division" } else { "modulo" };
                push_hit(&mut hits, &mut seen, chars, lines, kind, pos, pos);
            }
            pos += 1;
            continue;
        }
        if matches!(c, '+' | '-' | '*') {
            if c == '-' && pos + 1 < body_end && masked[pos + 1] == '>' {
                pos += 2;
                continue;
            }
            if pos + 1 < body_end && masked[pos + 1] == '=' {
                if prev_is_expr_end(masked, body_start, pos)
                    && !prev_token_is_keyword(masked, body_start, pos)
                {
                    push_hit(&mut hits, &mut seen, chars, lines, "arithmetic", pos, pos);
                }
                pos += 2;
                continue;
            }
            if prev_is_expr_end(masked, body_start, pos)
                && !prev_token_is_keyword(masked, body_start, pos)
            {
                let lhs_safe = numeric_literal_before(masked, body_start, pos).is_some();
                let rhs_safe = numeric_literal_after(masked, pos + 1, body_end).is_some();
                if !(lhs_safe && rhs_safe) {
                    push_hit(&mut hits, &mut seen, chars, lines, "arithmetic", pos, pos);
                }
            }
            pos += 1;
            continue;
        }
        pos += 1;
    }
    (hits, unsafe_blocks, loops)
}

#[allow(clippy::too_many_arguments)]
fn push_hit(
    hits: &mut Vec<PanicHit>,
    seen: &mut BTreeSet<(usize, usize, &'static str)>,
    chars: &[char],
    lines: &LineMap,
    kind: &'static str,
    pos: usize,
    col_pos: usize,
) {
    if hits.len() >= MAX_PANICS {
        return;
    }
    let (line, _) = lines.line_col(pos);
    let (_, column) = lines.line_col(col_pos);
    if !seen.insert((line, column, kind)) {
        return;
    }
    hits.push(PanicHit {
        kind,
        line,
        column,
        snippet: line_snippet(chars, lines, pos),
    });
}

fn prev_non_space(masked: &[char], start: usize, pos: usize) -> Option<usize> {
    let mut i = pos;
    while i > start {
        i -= 1;
        if !masked[i].is_whitespace() {
            return Some(i);
        }
    }
    None
}

fn prev_is_expr_end(masked: &[char], start: usize, pos: usize) -> bool {
    let Some(prev) = prev_non_space(masked, start, pos) else {
        return false;
    };
    let p = masked[prev];
    is_ident_continue(p) || p == ')' || p == ']'
}

fn prev_token_is_keyword(masked: &[char], start: usize, pos: usize) -> bool {
    let Some(prev) = prev_non_space(masked, start, pos) else {
        return false;
    };
    if !is_ident_continue(masked[prev]) {
        return false;
    }
    let mut begin = prev;
    while begin > start && is_ident_continue(masked[begin - 1]) {
        begin -= 1;
    }
    let word: String = masked[begin..=prev].iter().collect();
    matches!(
        word.as_str(),
        "return"
            | "let"
            | "mut"
            | "in"
            | "if"
            | "else"
            | "while"
            | "for"
            | "loop"
            | "match"
            | "ref"
            | "move"
            | "unsafe"
            | "as"
            | "const"
            | "static"
            | "type"
            | "where"
    )
}

fn numeric_literal_before(masked: &[char], start: usize, pos: usize) -> Option<u128> {
    let prev = prev_non_space(masked, start, pos)?;
    if !is_ident_continue(masked[prev]) {
        return None;
    }
    let mut begin = prev;
    while begin > start && is_ident_continue(masked[begin - 1]) {
        begin -= 1;
    }
    let token: String = masked[begin..=prev].iter().collect();
    parse_numeric_literal(&token)
}

fn numeric_literal_after(masked: &[char], start: usize, end: usize) -> Option<u128> {
    let mut i = start;
    while i < end && masked[i].is_whitespace() {
        i += 1;
    }
    let begin = i;
    while i < end && is_ident_continue(masked[i]) {
        i += 1;
    }
    if i == begin {
        return None;
    }
    let token: String = masked[begin..i].iter().collect();
    parse_numeric_literal(&token)
}

fn parse_numeric_literal(token: &str) -> Option<u128> {
    let (radix, rest) = if let Some(rest) = token
        .strip_prefix("0x")
        .or_else(|| token.strip_prefix("0X"))
    {
        (16u32, rest)
    } else if let Some(rest) = token
        .strip_prefix("0b")
        .or_else(|| token.strip_prefix("0B"))
    {
        (2u32, rest)
    } else if let Some(rest) = token
        .strip_prefix("0o")
        .or_else(|| token.strip_prefix("0O"))
    {
        (8u32, rest)
    } else {
        (10u32, token)
    };
    let mut digits = String::new();
    let mut idx = 0usize;
    for (i, c) in rest.char_indices() {
        if c == '_' || c.is_digit(radix) {
            if c != '_' {
                digits.push(c);
            }
            idx = i + c.len_utf8();
        } else {
            break;
        }
    }
    if digits.is_empty() {
        return None;
    }
    let suffix = &rest[idx..];
    const SUFFIXES: &[&str] = &[
        "", "u8", "u16", "u32", "u64", "u128", "usize", "i8", "i16", "i32", "i64", "i128", "isize",
        "f32", "f64",
    ];
    if !SUFFIXES.contains(&suffix) {
        return None;
    }
    u128::from_str_radix(&digits, radix).ok()
}

fn rhs_is_safe_divisor(masked: &[char], start: usize, end: usize) -> bool {
    numeric_literal_after(masked, start, end).is_some_and(|value| value != 0)
}

fn result_expression(
    chars: &[char],
    masked: &[char],
    body_open: usize,
    body_close: usize,
) -> Option<String> {
    let start = body_open + 1;
    let end = body_close;
    let mut depth = 0i32;
    let mut i = start;
    let mut returns: Vec<String> = Vec::new();
    let mut nested_return = false;
    let mut last_top_semi: Option<usize> = None;
    let mut last_top_block_end: Option<usize> = None;
    while i < end {
        let c = masked[i];
        if c == '{' {
            depth += 1;
            i += 1;
            continue;
        }
        if c == '}' {
            depth -= 1;
            if depth == 0 {
                last_top_block_end = Some(i + 1);
            }
            i += 1;
            continue;
        }
        if c == ';' && depth == 0 {
            last_top_semi = Some(i);
            i += 1;
            continue;
        }
        if is_ident_start(c) {
            if let Some((ident, ident_end)) = read_ident(masked, i) {
                match ident.as_str() {
                    "return" => {
                        if depth == 0 {
                            let mut k = ident_end;
                            let mut paren = 0i32;
                            let mut bracket = 0i32;
                            let mut inner_brace = 0i32;
                            while k < end {
                                let ch = masked[k];
                                match ch {
                                    '(' => paren += 1,
                                    ')' => paren -= 1,
                                    '[' => bracket += 1,
                                    ']' => bracket -= 1,
                                    '{' => inner_brace += 1,
                                    '}' => {
                                        if inner_brace == 0 {
                                            break;
                                        }
                                        inner_brace -= 1;
                                    }
                                    ';' if paren == 0 && bracket == 0 && inner_brace == 0 => break,
                                    _ => {}
                                }
                                k += 1;
                            }
                            let expr = trimmed_slice(chars, masked, ident_end, k.min(end));
                            returns.push(expr);
                            if k < end && masked[k] == ';' {
                                last_top_semi = Some(k);
                                i = k + 1;
                                continue;
                            }
                            i = k;
                            continue;
                        }
                        nested_return = true;
                    }
                    _ => {}
                }
                i = ident_end;
                continue;
            }
        }
        i += 1;
    }
    if nested_return {
        return None;
    }
    let after_semi = last_top_semi.map(|p| p + 1).unwrap_or(start);
    let tail_start = last_top_block_end.map_or(after_semi, |end| end.max(after_semi));
    let tail = trimmed_slice(chars, masked, tail_start, end);
    let tail = tail.trim().trim_end_matches(';').trim();
    let tail = if tail.is_empty() || tail == "()" {
        None
    } else {
        Some(tail.to_string())
    };
    match (tail, returns.len()) {
        (Some(t), 0) => Some(t),
        (None, 1) => {
            let r = returns.into_iter().next().unwrap_or_default();
            let r = r.trim();
            if r.is_empty() || r == "()" {
                None
            } else {
                Some(r.to_string())
            }
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mask::mask_chars;
    use crate::parse::find_functions;

    fn analyze_source(source: &str, strict: bool) -> FileReview {
        let chars: Vec<char> = source.chars().collect();
        let masked = mask_chars(&chars);
        let lines = LineMap::new(&chars);
        let functions = find_functions(&chars, &masked, &lines);
        analyze(&functions, "test.rs", &chars, &masked, &lines, strict)
    }

    #[test]
    fn discharges_ensures_by_return_and_proof() {
        let source = r#"
pub fn add(x: u32, y: u32) -> u32
    ensures { result == x + y }
{
    x + y
}

#[total]
//@ ensures: result == x
fn id(x: u32) -> u32 {
    //@ proved: ensures result == x
    x
}
"#;
        let review = analyze_source(source, false);
        assert_eq!(review.functions, 2);
        assert_eq!(review.contracts.ensures, 2);
        assert_eq!(review.contracts.total, 1);
        let add_ensures = review
            .obligations
            .iter()
            .find(|o| o.function == "add" && o.kind == "ensures")
            .expect("add ensures");
        assert_eq!(add_ensures.status, Status::Discharged, "{add_ensures:?}");
        assert!(add_ensures.detail.contains("returned expression"));
        let id_ensures = review
            .obligations
            .iter()
            .find(|o| o.function == "id" && o.kind == "ensures")
            .expect("id ensures");
        assert_eq!(id_ensures.status, Status::Discharged, "{id_ensures:?}");
        assert!(id_ensures.detail.contains("handwritten proof"));
        let total = review
            .obligations
            .iter()
            .find(|o| o.function == "id" && o.kind == "total")
            .expect("id total");
        assert_eq!(total.status, Status::Discharged, "{total:?}");
        assert!(
            review
                .obligations
                .iter()
                .all(|o| !(o.status == Status::Open && o.severity == Severity::Error)),
            "{:?}",
            review.obligations
        );
    }

    #[test]
    fn requires_assumed_and_unsigned_goal_discharged() {
        let source = r#"
fn max(x: u8, y: u8) -> u8
    requires { x > 0 }
    ensures { result >= x }
{
    if x < y { y } else { x }
}

fn nonneg(x: u32) -> u32
    ensures { result >= 0 }
{
    if x > 0 { x } else { 0 }
}
"#;
        let review = analyze_source(source, false);
        let requires = review
            .obligations
            .iter()
            .find(|o| o.function == "max" && o.kind == "requires")
            .expect("requires");
        assert_eq!(requires.status, Status::Assumed);
        assert_eq!(requires.severity, Severity::Info);
        let max_ensures = review
            .obligations
            .iter()
            .find(|o| o.function == "max" && o.kind == "ensures")
            .expect("ensures");
        assert_eq!(max_ensures.status, Status::Open);
        assert_eq!(max_ensures.severity, Severity::Error);
        assert!(max_ensures.facts.iter().any(|f| f == "x: u8"));
        assert!(max_ensures.facts.iter().any(|f| f == "result: u8"));
        let nonneg = review
            .obligations
            .iter()
            .find(|o| o.function == "nonneg" && o.kind == "ensures")
            .expect("nonneg ensures");
        assert_eq!(nonneg.status, Status::Discharged, "{nonneg:?}");
        assert!(nonneg.detail.contains("unsigned"));
    }

    #[test]
    fn total_flags_unwrap_index_division_and_arithmetic() {
        let source = r#"
#[total]
fn bad(v: &[u32], i: usize) -> u32 {
    let x = v[i] / (i + 1);
    x + v.get(0).unwrap()
}
"#;
        let review = analyze_source(source, false);
        let total = review
            .obligations
            .iter()
            .find(|o| o.function == "bad" && o.kind == "total")
            .expect("total obligation");
        assert_eq!(total.status, Status::Open, "{total:?}");
        assert_eq!(total.severity, Severity::Error);
        for needle in ["index", "division", "arithmetic", "unwrap"] {
            assert!(
                total.detail.contains(needle),
                "missing {needle} in {}",
                total.detail
            );
        }
    }

    #[test]
    fn non_total_flags_warnings_but_stays_ok() {
        let source = "fn inc(x: u32) -> u32 { x + 1 }\n";
        let review = analyze_source(source, false);
        assert!(
            review
                .obligations
                .iter()
                .any(|o| o.kind == "panic_risk" && o.severity == Severity::Warning)
        );
        assert!(
            review
                .obligations
                .iter()
                .all(|o| o.severity != Severity::Error)
        );
    }

    #[test]
    fn strict_requires_contracts_on_public_functions() {
        let source = "pub fn plain() -> u32 { 1 }\nfn private() -> u32 { 1 }\n";
        let loose = analyze_source(source, false);
        assert!(
            loose
                .obligations
                .iter()
                .all(|o| o.kind != "missing_contract")
        );
        let strict = analyze_source(source, true);
        let missing: Vec<&Obligation> = strict
            .obligations
            .iter()
            .filter(|o| o.kind == "missing_contract")
            .collect();
        assert_eq!(missing.len(), 1);
        assert_eq!(missing[0].function, "plain");
        assert_eq!(missing[0].severity, Severity::Error);
    }

    #[test]
    fn invariant_variant_and_termination_obligations() {
        let source = r#"
#[total]
fn countdown(mut n: u32) -> u32
    ensures { result == 0 }
{
    //@ variant: n
    while n > 0 {
        //@ invariant: n <= 10
        n = n.saturating_sub(1);
    }
    0
}

#[total]
fn open_loop(mut n: u32) -> u32 {
    while n > 0 {
        //@ invariant: n < 5
        n = n.saturating_sub(1);
    }
    n
}
"#;
        let review = analyze_source(source, false);
        let countdown_inv = review
            .obligations
            .iter()
            .find(|o| o.function == "countdown" && o.kind == "invariant")
            .expect("countdown invariant");
        assert_eq!(countdown_inv.status, Status::Open);
        assert_eq!(countdown_inv.severity, Severity::Error);
        let countdown_term = review
            .obligations
            .iter()
            .find(|o| o.function == "countdown" && o.kind == "termination")
            .expect("countdown termination");
        assert_eq!(countdown_term.status, Status::Discharged);
        let countdown_ensures = review
            .obligations
            .iter()
            .find(|o| o.function == "countdown" && o.kind == "ensures")
            .expect("countdown ensures");
        assert_eq!(countdown_ensures.status, Status::Discharged);
        let open_term = review
            .obligations
            .iter()
            .find(|o| o.function == "open_loop" && o.kind == "termination")
            .expect("open loop termination");
        assert_eq!(open_term.status, Status::Open);
        assert_eq!(open_term.severity, Severity::Error);
    }

    #[test]
    fn unsafe_blocks_need_a_proof_and_signature_ignores_masked_code() {
        let source = r#"
fn raw(ptr: *const u8) -> u8 {
    // .unwrap() in a comment must be ignored
    let _s = "panic!() .unwrap() v[i]";
    unsafe { *ptr }
}

fn proven(ptr: *const u8) -> u8 {
    //@ proved: unsafe
    unsafe { *ptr }
}
"#;
        let review = analyze_source(source, false);
        let raw = review
            .obligations
            .iter()
            .find(|o| o.function == "raw" && o.kind == "memory_safety")
            .expect("raw unsafe obligation");
        assert_eq!(raw.status, Status::Open);
        assert_eq!(raw.severity, Severity::Error);
        let raw_panics: Vec<&Obligation> = review
            .obligations
            .iter()
            .filter(|o| o.function == "raw" && o.kind == "panic_risk")
            .collect();
        assert!(
            raw_panics.is_empty(),
            "masked code produced false positives: {raw_panics:?}"
        );
        let proven = review
            .obligations
            .iter()
            .find(|o| o.function == "proven" && o.kind == "memory_safety")
            .expect("proven unsafe obligation");
        assert_eq!(proven.status, Status::Discharged);
    }
}
