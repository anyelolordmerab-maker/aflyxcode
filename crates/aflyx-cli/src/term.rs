//! Terminal helpers: TTY detection and the `os.EOL` constant.

pub const EOL: &str = if cfg!(windows) { "\r\n" } else { "\n" };

#[cfg(unix)]
fn isatty(fd: i32) -> bool {
    unsafe { libc::isatty(fd) == 1 }
}

#[cfg(not(unix))]
fn isatty(_fd: i32) -> bool {
    false
}

pub fn stdin_is_tty() -> bool {
    isatty(0)
}

pub fn stdout_is_tty() -> bool {
    isatty(1)
}

/// Brief CLI intro that reveals the Aflyx wordmark itself, one glyph at a time.
/// The full TUI has its own longer welcome animation.
pub fn brand_intro() {
    if !stdout_is_tty()
        || std::env::var_os("NO_COLOR").is_some()
        || std::env::var_os("AFLYX_NO_ANIMATION").is_some()
        || std::env::var_os("CI").is_some()
        || std::env::var("TERM").is_ok_and(|term| term == "dumb")
    {
        return;
    }

    use std::io::Write;
    let glyphs: Vec<char> = "ΔFLYXCODE".chars().collect();
    let mut out = std::io::stdout().lock();
    for count in 1..=glyphs.len() {
        let tail: String = glyphs[1..count].iter().collect();
        let frame = format!("\r\x1b[1;36mΔ\x1b[1;37m{tail}\x1b[0m");
        let _ = out.write_all(frame.as_bytes());
        let _ = out.flush();
        std::thread::sleep(std::time::Duration::from_millis(32));
    }
    let _ = out.write_all(b"\n");
    let _ = out.flush();
}

/// `process.stdout.columns` (None when not a TTY).
pub fn columns() -> Option<usize> {
    #[cfg(unix)]
    unsafe {
        if !stdout_is_tty() {
            return None;
        }
        let mut ws: libc::winsize = std::mem::zeroed();
        if libc::ioctl(1, libc::TIOCGWINSZ, &mut ws) == 0 && ws.ws_col > 0 {
            return Some(ws.ws_col as usize);
        }
        None
    }
    #[cfg(not(unix))]
    None
}

/// `process.stdout.rows` (None when not a TTY).
pub fn rows() -> Option<usize> {
    #[cfg(unix)]
    unsafe {
        if !stdout_is_tty() {
            return None;
        }
        let mut ws: libc::winsize = std::mem::zeroed();
        if libc::ioctl(1, libc::TIOCGWINSZ, &mut ws) == 0 && ws.ws_row > 0 {
            return Some(ws.ws_row as usize);
        }
        None
    }
    #[cfg(not(unix))]
    None
}

pub fn write_stdout(s: &str) {
    use std::io::Write;
    let mut out = std::io::stdout().lock();
    let _ = out.write_all(s.as_bytes());
    let _ = out.flush();
}

pub fn write_stderr(s: &str) {
    use std::io::Write;
    let mut out = std::io::stderr().lock();
    let _ = out.write_all(s.as_bytes());
    let _ = out.flush();
}

/// JS `localeCompare` approximation (ICU root collation): case-insensitive first, then lowercase
/// before uppercase, then code points.
pub fn locale_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    let key = |s: &str| -> Vec<(u32, u8)> {
        s.chars()
            .map(|c| {
                let lower = c.to_lowercase().next().unwrap_or(c);
                (
                    collation_weight(lower),
                    if c.is_uppercase() { 1 } else { 0 },
                )
            })
            .collect()
    };
    let (ka, kb) = (key(a), key(b));
    let primary = ka.iter().map(|k| k.0).cmp(kb.iter().map(|k| k.0));
    if primary != std::cmp::Ordering::Equal {
        return primary;
    }
    let tertiary = ka.iter().map(|k| k.1).cmp(kb.iter().map(|k| k.1));
    if tertiary != std::cmp::Ordering::Equal {
        return tertiary;
    }
    a.cmp(b)
}

/// Punctuation and symbols sort before digits, digits before letters (ICU root order).
fn collation_weight(c: char) -> u32 {
    const PUNCT: &str = "\t\n\u{b}\u{c}\r _-,;:!?.'\"()[]{}@*/\\&#%`^+<=>|~$";
    let n = c as u32;
    if let Some(i) = PUNCT.find(c) {
        return 0x100 + i as u32;
    }
    if c.is_ascii_alphabetic() {
        0x20000 + n
    } else if c.is_ascii_digit() {
        0x10000 + n
    } else if c.is_alphanumeric() {
        0x30000 + n
    } else {
        n
    }
}

/// `new Date(ms).toLocaleString()` in the en-US default locale: `10/12/2026, 3:04:05 PM`.
pub fn locale_string(ms: i64) -> String {
    use chrono::{Local, TimeZone, Timelike};
    let Some(t) = Local.timestamp_millis_opt(ms).single() else {
        return "Invalid Date".into();
    };
    let (pm, h12) = t.hour12();
    format!(
        "{}, {}:{:02}:{:02} {}",
        t.format("%-m/%-d/%Y"),
        h12,
        t.minute(),
        t.second(),
        if pm { "PM" } else { "AM" }
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn locale_compare_orders_like_icu() {
        let mut v = vec!["b", "B", "a", "_x", "1", "A"];
        v.sort_by(|a, b| locale_cmp(a, b));
        assert_eq!(v, vec!["_x", "1", "a", "A", "b", "B"]);
    }
}
