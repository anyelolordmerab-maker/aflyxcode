//! Native text editor dialog (`/edit`, `/view`): multiline insertion/deletion, undo/redo, diagnostics
//! gutter, LSP navigation actions and approval-gated saving.

use serde_json::Value;

use super::text::{SLine, Seg, fg, fg_bg};
use crate::keymap::Stroke;
use crate::theme::Theme;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Normal,
    Insert,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EditorOutcome {
    Handled,
    Ignore,
    Close,
    Save,
    Definition,
    Hover,
    References,
    Symbols,
    Problems,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Diagnostic {
    pub line: usize,
    pub character: usize,
    pub severity: u64,
    pub message: String,
    pub source: String,
    pub server: String,
    pub path: String,
}

impl Diagnostic {
    pub fn from_values(path: &str, values: &[Value]) -> Vec<Diagnostic> {
        values
            .iter()
            .filter_map(|value| {
                Some(Diagnostic {
                    line: value.get("line").and_then(Value::as_u64).unwrap_or(1) as usize,
                    character: value.get("character").and_then(Value::as_u64).unwrap_or(1) as usize,
                    severity: value.get("severity").and_then(Value::as_u64).unwrap_or(1),
                    message: value
                        .get("message")
                        .and_then(Value::as_str)
                        .unwrap_or("diagnostic")
                        .to_string(),
                    source: value
                        .get("source")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string(),
                    server: value
                        .get("server")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string(),
                    path: value
                        .get("path")
                        .and_then(Value::as_str)
                        .unwrap_or(path)
                        .to_string(),
                })
            })
            .collect()
    }
}

#[derive(Clone, Debug)]
struct Snapshot {
    lines: Vec<Vec<char>>,
    row: usize,
    col: usize,
}

#[derive(Clone, Debug)]
pub struct EditorDialog {
    pub path: String,
    /// Path argument sent back to the API (may be absolute for LSP navigation targets).
    pub request_path: String,
    pub lines: Vec<Vec<char>>,
    pub base: String,
    pub row: usize,
    pub col: usize,
    pub goal_col: Option<usize>,
    pub mode: Mode,
    pub top: usize,
    pub left: usize,
    pub diagnostics: Vec<Diagnostic>,
    pub diagnostics_error: Option<String>,
    undo: Vec<Snapshot>,
    redo: Vec<Snapshot>,
}

impl EditorDialog {
    pub fn new(
        path: &str,
        request_path: &str,
        content: &str,
        diagnostics: Vec<Diagnostic>,
        diagnostics_error: Option<String>,
    ) -> Self {
        let lines: Vec<Vec<char>> = if content.is_empty() {
            vec![Vec::new()]
        } else {
            content
                .split('\n')
                .map(|line| line.chars().collect())
                .collect()
        };
        Self {
            path: path.to_string(),
            request_path: request_path.to_string(),
            lines,
            base: content.to_string(),
            row: 0,
            col: 0,
            goal_col: None,
            mode: Mode::Normal,
            top: 0,
            left: 0,
            diagnostics,
            diagnostics_error,
            undo: Vec::new(),
            redo: Vec::new(),
        }
    }

    pub fn content(&self) -> String {
        self.lines
            .iter()
            .map(|line| line.iter().collect::<String>())
            .collect::<Vec<_>>()
            .join("\n")
    }

    pub fn dirty(&self) -> bool {
        self.content() != self.base
    }

    pub fn cursor_1based(&self) -> (u32, u32) {
        (self.row as u32 + 1, self.col as u32 + 1)
    }

    pub fn header(&self) -> String {
        let mode = match self.mode {
            Mode::Normal => "NORMAL",
            Mode::Insert => "INSERT",
        };
        format!(
            "Edit {} [{}{}] {}:{}",
            self.path,
            mode,
            if self.dirty() { "*" } else { "" },
            self.row + 1,
            self.col + 1
        )
    }

    pub fn mark_saved(&mut self, content: &str) {
        self.base = content.to_string();
    }

    pub fn set_diagnostics(&mut self, diagnostics: Vec<Diagnostic>, error: Option<String>) {
        self.diagnostics = diagnostics;
        self.diagnostics_error = error;
    }

    pub fn move_to_1based(&mut self, line: u32, character: u32) {
        self.row = (line.saturating_sub(1) as usize).min(self.lines.len().saturating_sub(1));
        let length = self.lines.get(self.row).map(Vec::len).unwrap_or(0);
        self.col = (character.saturating_sub(1) as usize).min(length);
        self.goal_col = None;
    }

    fn checkpoint(&mut self) {
        self.undo.push(Snapshot {
            lines: self.lines.clone(),
            row: self.row,
            col: self.col,
        });
        if self.undo.len() > 100 {
            self.undo.remove(0);
        }
        self.redo.clear();
    }

    fn restore(&mut self, snapshot: Snapshot) {
        self.lines = snapshot.lines;
        self.row = snapshot.row.min(self.lines.len().saturating_sub(1));
        self.col = snapshot
            .col
            .min(self.lines.get(self.row).map(Vec::len).unwrap_or(0));
        self.goal_col = None;
    }

    fn undo(&mut self) {
        if let Some(snapshot) = self.undo.pop() {
            self.redo.push(Snapshot {
                lines: std::mem::take(&mut self.lines),
                row: self.row,
                col: self.col,
            });
            self.restore(snapshot);
        }
    }

    fn redo(&mut self) {
        if let Some(snapshot) = self.redo.pop() {
            self.undo.push(Snapshot {
                lines: std::mem::take(&mut self.lines),
                row: self.row,
                col: self.col,
            });
            self.restore(snapshot);
        }
    }

    fn insert_char(&mut self, ch: char) {
        self.checkpoint();
        let row = self.row.min(self.lines.len().saturating_sub(1));
        let col = self.col.min(self.lines[row].len());
        self.lines[row].insert(col, ch);
        self.col = col + 1;
        self.goal_col = None;
    }

    fn insert_newline(&mut self) {
        self.checkpoint();
        let row = self.row.min(self.lines.len().saturating_sub(1));
        let col = self.col.min(self.lines[row].len());
        let tail: Vec<char> = self.lines[row].split_off(col);
        self.lines.insert(row + 1, tail);
        self.row = row + 1;
        self.col = 0;
        self.goal_col = None;
    }

    fn insert_tab(&mut self) {
        self.checkpoint();
        let row = self.row.min(self.lines.len().saturating_sub(1));
        let col = self.col.min(self.lines[row].len());
        for (offset, ch) in [' ', ' '].into_iter().enumerate() {
            self.lines[row].insert(col + offset, ch);
        }
        self.col = col + 2;
        self.goal_col = None;
    }

    fn backspace(&mut self) {
        if self.row >= self.lines.len() {
            return;
        }
        if self.col > 0 && self.col <= self.lines[self.row].len() {
            self.checkpoint();
            self.col -= 1;
            self.lines[self.row].remove(self.col);
            self.goal_col = None;
        } else if self.col == 0 && self.row > 0 {
            self.checkpoint();
            let previous_row = self.row - 1;
            let previous_len = self.lines[previous_row].len();
            let current = self.lines.remove(self.row);
            self.lines[previous_row].extend(current);
            self.row = previous_row;
            self.col = previous_len;
            self.goal_col = None;
        }
    }

    fn delete_forward(&mut self) {
        if self.row >= self.lines.len() {
            return;
        }
        if self.col < self.lines[self.row].len() {
            self.checkpoint();
            self.lines[self.row].remove(self.col);
            self.goal_col = None;
        } else if self.row + 1 < self.lines.len() {
            self.checkpoint();
            let next = self.lines.remove(self.row + 1);
            self.lines[self.row].extend(next);
            self.goal_col = None;
        }
    }

    pub fn paste(&mut self, text: &str) {
        if text.is_empty() {
            return;
        }
        self.checkpoint();
        let normalized = text.replace("\r\n", "\n").replace('\r', "\n");
        for ch in normalized.chars() {
            if ch == '\n' {
                let row = self.row.min(self.lines.len().saturating_sub(1));
                let col = self.col.min(self.lines[row].len());
                let tail = self.lines[row].split_off(col);
                self.lines.insert(row + 1, tail);
                self.row = row + 1;
                self.col = 0;
            } else {
                let row = self.row.min(self.lines.len().saturating_sub(1));
                let col = self.col.min(self.lines[row].len());
                self.lines[row].insert(col, ch);
                self.col = col + 1;
            }
        }
        self.goal_col = None;
    }

    fn move_left(&mut self) {
        if self.col > 0 {
            self.col -= 1;
        } else if self.row > 0 {
            self.row -= 1;
            self.col = self.lines[self.row].len();
        }
        self.goal_col = None;
    }

    fn move_right(&mut self) {
        let length = self.lines.get(self.row).map(Vec::len).unwrap_or(0);
        if self.col < length {
            self.col += 1;
        } else if self.row + 1 < self.lines.len() {
            self.row += 1;
            self.col = 0;
        }
        self.goal_col = None;
    }

    fn move_vertical(&mut self, down: bool) {
        let goal = self.goal_col.unwrap_or(self.col);
        if down {
            if self.row + 1 < self.lines.len() {
                self.row += 1;
                self.col = goal.min(self.lines[self.row].len());
            }
        } else if self.row > 0 {
            self.row -= 1;
            self.col = goal.min(self.lines[self.row].len());
        }
        self.goal_col = Some(goal);
    }

    fn home(&mut self) {
        self.col = 0;
        self.goal_col = None;
    }

    fn end(&mut self) {
        self.col = self.lines.get(self.row).map(Vec::len).unwrap_or(0);
        self.goal_col = None;
    }

    fn move_line(&mut self, down: bool, step: usize) {
        let delta = step.max(1);
        if down {
            self.row = (self.row + delta).min(self.lines.len().saturating_sub(1));
        } else {
            self.row = self.row.saturating_sub(delta);
        }
        self.col = self
            .goal_col
            .unwrap_or(self.col)
            .min(self.lines.get(self.row).map(Vec::len).unwrap_or(0));
    }

    pub fn handle_key(&mut self, s: &Stroke) -> EditorOutcome {
        let name = s.name.as_str();
        if s.ctrl {
            match name {
                "s" => return EditorOutcome::Save,
                "z" => {
                    self.undo();
                    return EditorOutcome::Handled;
                }
                "y" => {
                    self.redo();
                    return EditorOutcome::Handled;
                }
                "c" => return EditorOutcome::Close,
                _ => return EditorOutcome::Ignore,
            }
        }
        match self.mode {
            Mode::Insert => self.handle_insert_key(s),
            Mode::Normal => self.handle_normal_key(s),
        }
    }

    fn handle_insert_key(&mut self, s: &Stroke) -> EditorOutcome {
        let name = s.name.as_str();
        match name {
            "escape" => {
                self.mode = Mode::Normal;
                self.goal_col = None;
                EditorOutcome::Handled
            }
            "return" | "enter" | "linefeed" => {
                self.insert_newline();
                EditorOutcome::Handled
            }
            "backspace" => {
                self.backspace();
                EditorOutcome::Handled
            }
            "delete" => {
                self.delete_forward();
                EditorOutcome::Handled
            }
            "left" => {
                self.move_left();
                EditorOutcome::Handled
            }
            "right" => {
                self.move_right();
                EditorOutcome::Handled
            }
            "up" => {
                self.move_vertical(false);
                EditorOutcome::Handled
            }
            "down" => {
                self.move_vertical(true);
                EditorOutcome::Handled
            }
            "home" => {
                self.home();
                EditorOutcome::Handled
            }
            "end" => {
                self.end();
                EditorOutcome::Handled
            }
            "pageup" => {
                self.move_line(false, 10);
                EditorOutcome::Handled
            }
            "pagedown" => {
                self.move_line(true, 10);
                EditorOutcome::Handled
            }
            "tab" => {
                self.insert_tab();
                EditorOutcome::Handled
            }
            _ => {
                if s.meta || s.super_ || s.hyper || s.leader {
                    return EditorOutcome::Ignore;
                }
                if let Some(ch) = s.is_char() {
                    self.insert_char(ch);
                    EditorOutcome::Handled
                } else {
                    EditorOutcome::Ignore
                }
            }
        }
    }

    fn handle_normal_key(&mut self, s: &Stroke) -> EditorOutcome {
        let name = s.name.as_str();
        match name {
            "escape" => return EditorOutcome::Close,
            "left" => {
                self.move_left();
                return EditorOutcome::Handled;
            }
            "right" => {
                self.move_right();
                return EditorOutcome::Handled;
            }
            "up" => {
                self.move_vertical(false);
                return EditorOutcome::Handled;
            }
            "down" => {
                self.move_vertical(true);
                return EditorOutcome::Handled;
            }
            "home" => {
                self.home();
                return EditorOutcome::Handled;
            }
            "end" => {
                self.end();
                return EditorOutcome::Handled;
            }
            "pageup" => {
                self.move_line(false, 10);
                return EditorOutcome::Handled;
            }
            "pagedown" => {
                self.move_line(true, 10);
                return EditorOutcome::Handled;
            }
            "delete" => {
                self.delete_forward();
                return EditorOutcome::Handled;
            }
            _ => {}
        }
        if s.meta || s.super_ || s.hyper || s.leader {
            return EditorOutcome::Ignore;
        }
        let Some(ch) = s.is_char() else {
            return EditorOutcome::Ignore;
        };
        match ch {
            'i' => {
                self.mode = Mode::Insert;
                EditorOutcome::Handled
            }
            'a' => {
                self.move_right();
                self.mode = Mode::Insert;
                EditorOutcome::Handled
            }
            'o' => {
                self.checkpoint();
                let row = self.row.min(self.lines.len().saturating_sub(1));
                self.lines.insert(row + 1, Vec::new());
                self.row = row + 1;
                self.col = 0;
                self.mode = Mode::Insert;
                EditorOutcome::Handled
            }
            'x' => {
                self.delete_forward();
                EditorOutcome::Handled
            }
            'u' => {
                self.undo();
                EditorOutcome::Handled
            }
            'U' => {
                self.redo();
                EditorOutcome::Handled
            }
            'w' => EditorOutcome::Save,
            'd' => EditorOutcome::Definition,
            'h' => EditorOutcome::Hover,
            'r' => EditorOutcome::References,
            's' => EditorOutcome::Symbols,
            'p' => EditorOutcome::Problems,
            'q' => EditorOutcome::Close,
            '0' => {
                self.home();
                EditorOutcome::Handled
            }
            '$' => {
                self.end();
                EditorOutcome::Handled
            }
            'j' => {
                self.move_vertical(true);
                EditorOutcome::Handled
            }
            'k' => {
                self.move_vertical(false);
                EditorOutcome::Handled
            }
            _ => EditorOutcome::Ignore,
        }
    }

    fn marker_for(&self, line_number: usize) -> Option<&Diagnostic> {
        self.diagnostics
            .iter()
            .filter(|diagnostic| diagnostic.line == line_number)
            .min_by_key(|diagnostic| diagnostic.severity)
    }
}

fn code_rows(area_height: usize) -> usize {
    let y = ((area_height as f64) / 4.0).round() as usize;
    let max_lines = area_height.saturating_sub(y).saturating_sub(1).max(3);
    max_lines.saturating_sub(4).max(2)
}

/// Render only the code rows (with gutter and cursor), prefixed by `inset`. Cursor coordinates are
/// relative to the dialog's inner rectangle: line 0 is the header, line 1 is the blank separator and
/// line 2 is the first code row.
pub fn render_rows(
    e: &mut EditorDialog,
    inner_width: usize,
    area_height: usize,
    inset: usize,
    t: &Theme,
    cursor: &mut Option<(u16, u16)>,
) -> Vec<SLine> {
    let rows = code_rows(area_height);
    let line_count = e.lines.len().max(1);
    let number_width = line_count.to_string().len().max(3);
    let gutter_width = number_width + 3;
    let code_width = inner_width.saturating_sub(gutter_width).max(1);
    if e.row >= line_count {
        e.row = line_count - 1;
    }
    if e.col > e.lines[e.row].len() {
        e.col = e.lines[e.row].len();
    }
    if e.row < e.top {
        e.top = e.row;
    } else if e.row >= e.top + rows {
        e.top = e.row + 1 - rows;
    }
    e.top = e.top.min(line_count.saturating_sub(rows));
    if e.col < e.left {
        e.left = e.col;
    } else if e.col >= e.left + code_width {
        e.left = e.col + 1 - code_width;
    }
    let cursor_style = fg_bg(
        t.text.action.primary.focused,
        t.background.action.primary.focused,
    );
    let mut out = Vec::with_capacity(rows);
    for offset in 0..rows {
        let index = e.top + offset;
        if index >= e.lines.len() {
            out.push(SLine::blank());
            continue;
        }
        let line_number = index + 1;
        let marker_diag = e.marker_for(line_number);
        let (marker, marker_style) = match marker_diag {
            Some(diagnostic) => match diagnostic.severity {
                1 => ('!', fg(t.text.feedback.error.base)),
                2 => ('~', fg(t.text.feedback.warning.base)),
                3 => ('i', fg(t.text.feedback.info.base)),
                _ => ('.', fg(t.text.muted)),
            },
            None => (' ', fg(t.text.muted)),
        };
        let mut segs = vec![
            Seg::new(" ".repeat(inset), fg(t.text.base)),
            Seg::new(format!("{line_number:>number_width$} "), fg(t.text.muted)),
            Seg::new(format!("{marker} "), marker_style),
        ];
        let line = &e.lines[index];
        let start = e.left.min(line.len());
        let end = (start + code_width).min(line.len());
        if line.is_empty() {
            if index == e.row && e.col == 0 {
                segs.push(Seg::new(" ", cursor_style));
            }
        } else {
            let mut before = String::new();
            for (position, &ch) in line.iter().enumerate().take(end).skip(start) {
                let absolute = position;
                if index == e.row && absolute == e.col {
                    if !before.is_empty() {
                        segs.push(Seg::new(std::mem::take(&mut before), fg(t.text.base)));
                    }
                    segs.push(Seg::new(ch.to_string(), cursor_style));
                } else {
                    before.push(ch);
                }
            }
            if !before.is_empty() {
                segs.push(Seg::new(before, fg(t.text.base)));
            }
        }
        if index == e.row && e.col >= start && e.col <= end {
            let x = inset + gutter_width + (e.col.saturating_sub(start));
            *cursor = Some((x as u16, (2 + offset) as u16));
            if e.col == line.len() && e.col >= start && e.col < start + code_width {
                // Cursor at end of line (already highlighted for empty lines above).
                if e.col < end || !line.is_empty() {
                    segs.push(Seg::new(" ", cursor_style));
                }
            }
        }
        let mut rendered = SLine::new(segs);
        rendered.click = None;
        out.push(rendered);
    }
    // Fill remaining rows when the file has fewer lines.
    while out.len() < rows {
        out.push(SLine::blank());
    }
    if let Some(error) = &e.diagnostics_error {
        let _ = error;
    }
    out
}
