//! Render markdown y resaltado de sintaxis en Rust puro, sin dependencias nuevas.
//!
//! Soporta: encabezados, listas, citas, negrita, código inline, bloques de
//! código con lenguaje (rust, toml, json, bash/sh) y tablas simples.

use ratatui::{
    style::{Color, Modifier, Style},
    text::{Line, Span},
};

#[derive(Debug, Clone, Copy)]
pub struct Palette {
    pub accent: Color,
    pub good: Color,
    pub bad: Color,
    pub muted: Color,
    pub code: Color,
}

fn keyword(language: &str, word: &str) -> bool {
    match language {
        "rust" | "rs" => matches!(
            word,
            "fn" | "let"
                | "mut"
                | "pub"
                | "struct"
                | "enum"
                | "impl"
                | "trait"
                | "match"
                | "if"
                | "else"
                | "for"
                | "while"
                | "loop"
                | "return"
                | "use"
                | "mod"
                | "async"
                | "await"
                | "move"
                | "true"
                | "false"
                | "self"
                | "Self"
                | "crate"
        ),
        "toml" => matches!(word, "true" | "false"),
        "json" => matches!(word, "true" | "false" | "null"),
        "bash" | "sh" | "shell" => matches!(
            word,
            "if" | "then" | "fi" | "for" | "in" | "do" | "done" | "export" | "echo"
        ),
        _ => false,
    }
}

/// Resalta una línea de código devolviendo spans con estilo.
pub fn highlight(line: &str, language: &str, p: Palette) -> Vec<Span<'static>> {
    let mut spans = Vec::new();
    let mut current = String::new();
    let mut kind = "plain";

    let flush = |spans: &mut Vec<Span<'static>>, text: String, kind: &str| {
        if text.is_empty() {
            return;
        }
        let style = match kind {
            "keyword" => Style::new().fg(p.accent).add_modifier(Modifier::BOLD),
            "string" => Style::new().fg(p.good),
            "number" => Style::new().fg(p.bad),
            "comment" => Style::new().fg(p.muted),
            _ => Style::new().fg(p.code),
        };
        spans.push(Span::styled(text, style));
    };

    let chars: Vec<char> = line.chars().collect();
    let mut index = 0;
    while index < chars.len() {
        let ch = chars[index];
        let is_comment = (ch == '#' && matches!(language, "toml" | "bash" | "sh"))
            || (language == "rust" && ch == '/' && chars.get(index + 1) == Some(&'/'));
        let next_kind = if ch == '"' {
            "string"
        } else if is_comment {
            "comment"
        } else if ch.is_ascii_digit() {
            "number"
        } else {
            "plain"
        };
        if next_kind != kind && !current.is_empty() {
            let word = current.clone();
            let resolved = if kind == "plain" && keyword(language, &word) {
                "keyword"
            } else {
                kind
            };
            flush(&mut spans, word, resolved);
            current.clear();
        }
        kind = if next_kind == "plain" && keyword(language, &ch.to_string()) {
            "keyword"
        } else {
            next_kind
        };
        current.push(ch);
        if kind == "string" && ch == '"' && current.len() > 1 {
            let word = current.clone();
            flush(&mut spans, word, "string");
            current.clear();
            kind = "plain";
        }
        if kind == "comment" {
            let word = current.clone();
            flush(&mut spans, word, "comment");
            current.clear();
            kind = "plain";
        }
        index += 1;
    }
    if !current.is_empty() {
        let resolved = if kind == "plain" && keyword(language, &current) {
            "keyword"
        } else {
            kind
        };
        flush(&mut spans, current, resolved);
    }
    spans
}

fn inline(text: &str, p: Palette) -> Vec<Span<'static>> {
    let mut spans = Vec::new();
    let mut rest = text;
    while let Some(pos) = rest.find('`') {
        let (before, after) = rest.split_at(pos);
        if !before.is_empty() {
            spans.push(Span::raw(before.to_string()));
        }
        let after = &after[1..];
        if let Some(end) = after.find('`') {
            let (code, tail) = after.split_at(end);
            spans.push(Span::styled(
                code.to_string(),
                Style::new().fg(p.good).add_modifier(Modifier::BOLD),
            ));
            rest = &tail[1..];
        } else {
            spans.push(Span::raw(format!("`{after}")));
            rest = "";
        }
    }
    if !rest.is_empty() {
        spans.push(Span::raw(rest.to_string()));
    }
    spans
}

/// Enlaces markdown `[texto](url)` con estilo propio.
fn inline_links(text: &str, p: Palette) -> Vec<Span<'static>> {
    let mut spans = Vec::new();
    let mut rest = text;
    while let Some(open) = rest.find('[') {
        let (before, after) = rest.split_at(open);
        if !before.is_empty() {
            spans.extend(inline(before, p));
        }
        let after = &after[1..];
        let Some(close) = after.find("](") else {
            spans.push(Span::raw(format!("[{after}")));
            rest = "";
            break;
        };
        let (label, tail) = after.split_at(close);
        let tail = &tail[2..];
        let Some(end) = tail.find(')') else {
            spans.push(Span::raw(format!("[{label}")));
            rest = &tail[0..];
            break;
        };
        let (url, remaining) = tail.split_at(end);
        spans.push(Span::styled(
            label.to_string(),
            Style::new().fg(p.good).add_modifier(Modifier::UNDERLINED),
        ));
        spans.push(Span::styled(format!(" ({url})"), Style::new().fg(p.muted)));
        rest = &remaining[1..];
    }
    if !rest.is_empty() {
        spans.extend(inline(rest, p));
    }
    spans
}

/// Tablas markdown simples: `| a | b |` con fila separadora opcional.
fn table_line(raw: &str, p: Palette) -> Option<Line<'static>> {
    if !raw.starts_with('|') || !raw.ends_with('|') {
        return None;
    }
    let cells: Vec<&str> = raw.trim_matches('|').split('|').map(str::trim).collect();
    if cells.iter().all(|cell| {
        cell.chars()
            .all(|ch| ch == '-' || ch == ':' || ch.is_whitespace())
    }) {
        return Some(Line::from(Span::styled(
            "  ".to_string() + &"─".repeat(raw.chars().count().min(72)),
            Style::new().fg(p.muted),
        )));
    }
    let mut spans = Vec::new();
    for cell in cells {
        spans.push(Span::styled(
            format!(" {cell:<18} │"),
            Style::new().fg(p.code),
        ));
    }
    Some(Line::from(spans))
}

/// Convierte markdown en líneas de Ratatui, con ancho máximo para párrafos.
pub fn markdown(text: &str, p: Palette, width: usize) -> Vec<Line<'static>> {
    let width = width.max(8);
    let mut lines = Vec::new();
    let mut in_code = false;
    let mut language = String::new();
    let mut in_math = false;

    for raw in text.lines() {
        if let Some(lang) = raw.strip_prefix("```") {
            if in_code {
                in_code = false;
                language.clear();
            } else {
                in_code = true;
                language = lang.trim().to_ascii_lowercase();
            }
            continue;
        }
        let trimmed = raw.trim();
        if trimmed.starts_with("$$") {
            in_math = !in_math;
            let body = trimmed.trim_start_matches('$').trim_end_matches('$').trim();
            if !body.is_empty() {
                lines.push(Line::from(Span::styled(
                    format!("∑ {body}"),
                    Style::new().fg(p.accent).add_modifier(Modifier::ITALIC),
                )));
            }
            continue;
        }
        if in_math {
            lines.push(Line::from(Span::styled(
                format!("∑ {raw}"),
                Style::new().fg(p.accent).add_modifier(Modifier::ITALIC),
            )));
            continue;
        }
        if in_code {
            if language == "diff" {
                let color = if raw.starts_with('+') {
                    p.good
                } else if raw.starts_with('-') {
                    p.bad
                } else if raw.starts_with("@@") {
                    p.accent
                } else {
                    p.code
                };
                lines.push(Line::from(Span::styled(
                    raw.to_string(),
                    Style::new().fg(color),
                )));
            } else {
                lines.push(Line::from(highlight(raw, &language, p)));
            }
            continue;
        }
        if let Some(heading) = raw.strip_prefix("### ") {
            lines.push(Line::from(Span::styled(
                heading.to_string(),
                Style::new().fg(p.accent).add_modifier(Modifier::BOLD),
            )));
        } else if let Some(heading) = raw.strip_prefix("## ") {
            lines.push(Line::from(Span::styled(
                heading.to_string(),
                Style::new().fg(p.accent).add_modifier(Modifier::BOLD),
            )));
        } else if let Some(heading) = raw.strip_prefix("# ") {
            lines.push(Line::from(Span::styled(
                heading.to_string(),
                Style::new()
                    .fg(p.accent)
                    .add_modifier(Modifier::BOLD | Modifier::UNDERLINED),
            )));
        } else if let Some(line) = table_line(raw, p) {
            lines.push(line);
        } else if let Some(quote) = raw.strip_prefix("> ") {
            lines.push(Line::from(Span::styled(
                format!("▌ {quote}"),
                Style::new().fg(p.muted),
            )));
        } else if raw.starts_with("- ") || raw.starts_with("* ") {
            lines.push(Line::from(Span::styled(
                format!("  • {}", &raw[2..]),
                Style::new().fg(p.code),
            )));
        } else if raw.trim().is_empty() {
            lines.push(Line::from(""));
        } else {
            let wrapped = crate::tui::wrap_text(raw, width);
            for part in wrapped {
                lines.push(Line::from(inline_links(&part, p)));
            }
        }
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    const P: Palette = Palette {
        accent: Color::Cyan,
        good: Color::Green,
        bad: Color::Red,
        muted: Color::Gray,
        code: Color::Reset,
    };

    #[test]
    fn renderiza_encabezados_y_listas() {
        let lines = markdown("# Título\n## Sección\n- uno\n- dos\n", P, 40);
        assert_eq!(lines.len(), 4);
    }

    #[test]
    fn renderiza_codigo_resaltado() {
        let lines = markdown("```rust\nlet x = 42;\n// nota\n```\n", P, 40);
        assert_eq!(lines.len(), 2);
        let rendered: String = lines[0]
            .spans
            .iter()
            .map(|span| span.content.as_ref())
            .collect();
        assert!(rendered.contains("let"));
    }

    #[test]
    fn resalta_palabras_clave_y_cadenas() {
        let spans = highlight("let nombre = \"aflyx\";", "rust", P);
        assert!(spans.len() >= 3);
    }

    #[test]
    fn inline_code_estilizado() {
        let spans = inline("usa `aflyx code` aquí", P);
        assert_eq!(spans.len(), 3);
    }

    #[test]
    fn renderiza_tabla_y_enlace() {
        let lines = markdown(
            "| a | b |\n|---|---|\n| 1 | 2 |\n\nver [docs](https://ejemplo)\n",
            P,
            60,
        );
        assert!(lines.len() >= 4);
        let text: String = lines
            .iter()
            .flat_map(|l| l.spans.iter())
            .map(|s| s.content.as_ref())
            .collect();
        assert!(text.contains("https://ejemplo"));
    }

    #[test]
    fn colorea_bloque_diff() {
        let lines = markdown("```diff\n+añadido\n-quitado\n@@ hunk @@\n```\n", P, 40);
        assert_eq!(lines.len(), 3);
    }
}
