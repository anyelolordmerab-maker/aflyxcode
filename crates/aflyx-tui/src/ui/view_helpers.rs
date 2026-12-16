//! Marca AflyxCode: wordmark con Delta como A, render estático y animación de apertura.

use super::text::{SLine, Seg};
use crate::theme::{Rgba, Theme, tint};
use ratatui::style::{Modifier, Style};

/// Si el primer carácter del logo es la A estilizada como Delta griega.
pub const BRAND_INTRO_MS: u64 = 1600;
pub const BRAND_COMPACT: &str = "ΔflyxCode";

const DELTA_WIDTH: usize = 7;

const WIDE: [&str; 4] = [
    "  ▄█▄   ▄▀▀▀ █    █  █ █  █ ▄▀▀▀ ▄▀▀▄    █ ▄▀▀▄",
    " ██ ██  █▀▀  █    █  █  ██  █    █  █ ▄▀▀█ █▀▀▀",
    "██   ██ █    █    ▀▀▀█  ██  █    █  █ █  █ █   ",
    "▀▀▀▀▀▀▀ ▀    ▀▀▀▀    ▀ █  █ ▀▀▀▀ ▀▀▀▀ ▀▀▀▀ ▀▀▀▀",
];
const STACK_TOP: [&str; 4] = [
    "  ▄█▄   ▄▀▀▀ █    █  █ █  █",
    " ██ ██  █▀▀  █    █  █  ██ ",
    "██   ██ █    █    ▀▀▀█  ██ ",
    "▀▀▀▀▀▀▀ ▀    ▀▀▀▀    ▀ █  █",
];
const STACK_BOTTOM: [&str; 4] = [
    "        ▄▀▀▀ ▄▀▀▄    █ ▄▀▀▄",
    "        █    █  █ ▄▀▀█ █▀▀▀",
    "        █    █  █ █  █ █   ",
    "        ▀▀▀▀ ▀▀▀▀ ▀▀▀▀ ▀▀▀▀",
];

// `go` de salida (animación del diálogo de salida) — se conserva como arte separado.
pub const GO_LEFT: [&str; 4] = ["    ", "█▀▀▀", "█_^█", "▀▀▀▀"];
pub const GO_RIGHT: [&str; 4] = ["    ", "█▀▀█", "█__█", "▀▀▀▀"];

pub fn logo_line(text: &str, t: &Theme, fg: Rgba, bold: bool) -> Vec<Seg> {
    let shadow = tint(t.background.base, fg, 0.25);
    let mut base = Style::default().fg(fg.tui());
    if bold {
        base = base.add_modifier(Modifier::BOLD);
    }
    text.chars()
        .map(|c| match c {
            '_' => Seg::new(" ", base.bg(shadow.tui())),
            '^' => Seg::new("▀", base.bg(shadow.tui())),
            '~' => Seg::new("▀", Style::default().fg(shadow.tui())),
            ',' => Seg::new("▄", Style::default().fg(shadow.tui())),
            other => Seg::new(other.to_string(), base),
        })
        .collect()
}

fn styled_row(
    line: &str,
    row: usize,
    delta_cols: usize,
    t: &Theme,
    age_ms: Option<u64>,
    group_delay: u64,
    total_width: usize,
) -> SLine {
    let accent = t.text.action.primary.base;
    let base_color = t.text.base;
    let background = t.background.base;
    let mut segs = Vec::with_capacity(line.chars().count());
    for (col, ch) in line.chars().enumerate() {
        if ch == ' ' {
            segs.push(Seg::new(" ", Style::default()));
            continue;
        }
        let is_delta = col < delta_cols;
        let final_color = if is_delta { accent } else { base_color };
        let style = match age_ms {
            None => {
                let mut style = Style::default().fg(final_color.tui());
                style = style.add_modifier(Modifier::BOLD);
                style
            }
            Some(age) => {
                let reveal_at = if group_delay == 0 && col < DELTA_WIDTH {
                    row as u64 * 18 + col as u64 * 6
                } else {
                    group_delay + 90 + row as u64 * 26 + col as u64 * 13
                };
                if age < reveal_at {
                    segs.push(Seg::new(" ", Style::default()));
                    continue;
                }
                let appear = (((age - reveal_at) as f32) / 360.0).clamp(0.0, 1.0);
                let mut color = tint(background, final_color, appear.max(0.16));
                if appear < 1.0 {
                    color = tint(color, accent, (1.0 - appear) * 0.5);
                }
                // Barrido de brillo azul tras la aparición de las letras.
                if age > 900 {
                    let phase = (age - 900) as f32 / 600.0;
                    let pos = phase * (total_width as f32 + 12.0) - 6.0;
                    let distance = (col as f32 - pos).abs();
                    if distance < 3.5 {
                        color = tint(color, accent, (1.0 - distance / 3.5) * 0.9);
                    }
                }
                let mut style = Style::default().fg(color.tui());
                style = style.add_modifier(Modifier::BOLD);
                style
            }
        };
        segs.push(Seg::new(ch.to_string(), style));
    }
    SLine::new(segs)
}

fn compact_segs(text: &str, t: &Theme, age_ms: Option<u64>) -> Vec<Seg> {
    let accent = t.text.action.primary.base;
    let base_color = t.text.base;
    let background = t.background.base;
    let mut segs = Vec::new();
    for (col, ch) in text.chars().enumerate() {
        let final_color = if col == 0 { accent } else { base_color };
        let style = match age_ms {
            None => Style::default()
                .fg(final_color.tui())
                .add_modifier(Modifier::BOLD),
            Some(age) => {
                let reveal_at = 60 + col as u64 * 55;
                if age < reveal_at {
                    segs.push(Seg::new(" ", Style::default()));
                    continue;
                }
                let appear = (((age - reveal_at) as f32) / 280.0).clamp(0.0, 1.0);
                let mut color = tint(background, final_color, appear.max(0.18));
                if appear < 1.0 {
                    color = tint(color, accent, (1.0 - appear) * 0.55);
                }
                if age > 700 {
                    let phase = (age - 700) as f32 / 500.0;
                    let pos = phase * (text.chars().count() as f32 + 4.0) - 2.0;
                    let distance = (col as f32 - pos).abs();
                    if distance < 1.6 {
                        color = tint(color, accent, (1.0 - distance / 1.6) * 0.85);
                    }
                }
                Style::default()
                    .fg(color.tui())
                    .add_modifier(Modifier::BOLD)
            }
        };
        segs.push(Seg::new(ch.to_string(), style));
    }
    segs
}

/// Logo estático de AflyxCode (`ΔflyxCode`).
pub fn logo(t: &Theme, w: u16, h: u16) -> Vec<SLine> {
    logo_at(t, w, h, None)
}

/// Logo de apertura: si `age_ms` está dentro de [`BRAND_INTRO_MS`] anima la Delta y el
/// wordmark; fuera de ese intervalo (o con `None`) devuelve el logo final estático.
pub fn logo_at(t: &Theme, w: u16, h: u16, age_ms: Option<u64>) -> Vec<SLine> {
    if h < 12 {
        return vec![];
    }
    let age = age_ms.filter(|ms| *ms < BRAND_INTRO_MS);
    if w < 30 {
        let text: String = if w >= BRAND_COMPACT.chars().count() as u16 {
            BRAND_COMPACT.to_string()
        } else {
            "Δflyx".to_string()
        };
        return vec![SLine::new(compact_segs(&text, t, age))];
    }
    if w < 53 {
        let mut out = Vec::with_capacity(8);
        for (i, line) in STACK_TOP.iter().enumerate() {
            out.push(styled_row(line, i, DELTA_WIDTH, t, age, 0, 27));
        }
        for (i, line) in STACK_BOTTOM.iter().enumerate() {
            out.push(styled_row(line, i, 0, t, age, 360, 27));
        }
        return out;
    }
    WIDE.iter()
        .enumerate()
        .map(|(i, line)| styled_row(line, i, DELTA_WIDTH, t, age, 0, 47))
        .collect()
}

fn ansi_brand_row(line: &str, row: usize) -> String {
    let reset = "\x1b[0m";
    let bold = "\x1b[1m";
    let accent = "\x1b[1m\x1b[36m";
    let mut out = String::new();
    for (col, ch) in line.chars().enumerate() {
        if ch == ' ' {
            out.push(' ');
        } else if row < 4 && col < DELTA_WIDTH {
            out.push_str(&format!("{accent}{ch}{reset}"));
        } else {
            out.push_str(&format!("{bold}{ch}{reset}"));
        }
    }
    out
}

/// `sessionEpilogue({title, sessionID})`.
pub fn session_epilogue(title: &str, session_id: &str) -> String {
    epilogue(Some((title, session_id)), None)
}

/// `epilogue({session, updatedVersion})`: el wordmark AflyxCode, "Run aflyx to use <version>" tras
/// una instalación y la sesión con cómo continuarla.
pub fn epilogue(session: Option<(&str, &str)>, updated_version: Option<&str>) -> String {
    let reset = "\x1b[0m";
    let bold = "\x1b[1m";
    let dim = "\x1b[90m";
    let mut lines = Vec::new();
    for (i, row) in WIDE.iter().enumerate() {
        lines.push(format!("  {}", ansi_brand_row(row, i)));
    }
    lines.push(String::new());
    if let Some(v) = updated_version {
        lines.push(format!(
            "  {dim}Run {reset}{bold}aflyx{reset}{dim} to use {reset}{bold}{v}{reset}"
        ));
        lines.push(String::new());
    }
    if let Some((title, session_id)) = session {
        lines.push(format!(
            "  {dim}{:<10}{reset}{bold}{title}{reset}",
            "Session"
        ));
        lines.push(format!(
            "  {dim}{:<10}{reset}{bold}aflyx -s {session_id}{reset}",
            "Continue"
        ));
        lines.push(String::new());
    }
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    #[test]
    fn epilogue_format() {
        let e = super::session_epilogue("Fix bug", "ses_1");
        assert!(e.contains("\x1b[90mSession   \x1b[0m\x1b[1mFix bug\x1b[0m"));
        assert!(e.contains("Continue  \x1b[0m\x1b[1maflyx -s ses_1"));
        assert_eq!(e.lines().count(), 7);
    }
}
