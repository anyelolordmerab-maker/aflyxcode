//! Source masking and small lexical helpers shared by the review engine.
//!
//! The engine never compiles code: it scans the source text, so comments and
//! literals must be masked (keeping character offsets) before matching braces,
//! keywords or operators.

/// Replace comments and string/char literals with spaces, preserving every
/// other character (including newlines) at the same char index.
pub fn mask_chars(chars: &[char]) -> Vec<char> {
    let n = chars.len();
    let mut out = chars.to_vec();
    let mut i = 0;
    while i < n {
        let c = chars[i];
        if c == '/' && i + 1 < n && chars[i + 1] == '/' {
            while i < n && chars[i] != '\n' {
                out[i] = ' ';
                i += 1;
            }
            continue;
        }
        if c == '/' && i + 1 < n && chars[i + 1] == '*' {
            out[i] = ' ';
            out[i + 1] = ' ';
            i += 2;
            let mut depth = 1usize;
            while i < n && depth > 0 {
                if chars[i] == '/' && i + 1 < n && chars[i + 1] == '*' {
                    out[i] = ' ';
                    out[i + 1] = ' ';
                    depth += 1;
                    i += 2;
                } else if chars[i] == '*' && i + 1 < n && chars[i + 1] == '/' {
                    out[i] = ' ';
                    out[i + 1] = ' ';
                    depth -= 1;
                    i += 2;
                } else {
                    if chars[i] != '\n' {
                        out[i] = ' ';
                    }
                    i += 1;
                }
            }
            continue;
        }
        if let Some((quote, hashes)) = raw_string_start(chars, i) {
            let start = i;
            let mut j = quote + 1;
            let mut end = n;
            while j < n {
                if chars[j] == '"' {
                    let mut k = j + 1;
                    let mut matched = 0usize;
                    while matched < hashes && k < n && chars[k] == '#' {
                        matched += 1;
                        k += 1;
                    }
                    if matched == hashes {
                        end = k;
                        break;
                    }
                }
                j += 1;
            }
            for idx in start..end {
                if chars[idx] != '\n' {
                    out[idx] = ' ';
                }
            }
            i = end;
            continue;
        }
        if c == '"' {
            out[i] = ' ';
            i += 1;
            while i < n {
                if chars[i] == '\\' {
                    if chars[i] != '\n' {
                        out[i] = ' ';
                    }
                    i += 1;
                    if i < n {
                        if chars[i] != '\n' {
                            out[i] = ' ';
                        }
                        i += 1;
                    }
                    continue;
                }
                if chars[i] == '"' {
                    out[i] = ' ';
                    i += 1;
                    break;
                }
                if chars[i] != '\n' {
                    out[i] = ' ';
                }
                i += 1;
            }
            continue;
        }
        if c == '\'' {
            if i + 2 < n && chars[i + 1] != '\\' && chars[i + 2] == '\'' {
                out[i] = ' ';
                out[i + 1] = ' ';
                out[i + 2] = ' ';
                i += 3;
                continue;
            }
            if i + 1 < n && chars[i + 1] == '\\' {
                // Skip the escaped character itself (`'\''`, `'\\'`, `'\n'`, `'\u{..}'`).
                let mut j = i + 3;
                let limit = (i + 12).min(n);
                let mut close = None;
                while j < limit {
                    if chars[j] == '\\' {
                        j += 2;
                        continue;
                    }
                    if chars[j] == '\'' {
                        close = Some(j);
                        break;
                    }
                    if chars[j] == '\n' {
                        break;
                    }
                    j += 1;
                }
                if let Some(end) = close {
                    for idx in i..=end {
                        out[idx] = ' ';
                    }
                    i = end + 1;
                    continue;
                }
            }
        }
        i += 1;
    }
    out
}

/// Detect a Rust raw string (`r"..."`, `r#"..."#`, `br"..."`, `cr"..."`) at
/// `i`. Returns the index of the opening quote and the number of `#` hashes.
fn raw_string_start(chars: &[char], i: usize) -> Option<(usize, usize)> {
    let prev = if i == 0 { None } else { Some(chars[i - 1]) };
    if prev.is_some_and(is_ident_continue) {
        return None;
    }
    let mut j = i;
    if matches!(chars[j], 'b' | 'c') {
        j += 1;
    }
    if j >= chars.len() || chars[j] != 'r' {
        return None;
    }
    j += 1;
    let mut hashes = 0usize;
    while j < chars.len() && chars[j] == '#' {
        hashes += 1;
        j += 1;
    }
    if j < chars.len() && chars[j] == '"' {
        Some((j, hashes))
    } else {
        None
    }
}

pub fn is_ident_start(c: char) -> bool {
    c == '_' || c.is_alphabetic()
}

pub fn is_ident_continue(c: char) -> bool {
    c == '_' || c.is_alphanumeric()
}

/// Read an identifier starting at `i`. Returns the identifier and the index
/// just after it.
pub fn read_ident(chars: &[char], i: usize) -> Option<(String, usize)> {
    if i >= chars.len() || !is_ident_start(chars[i]) {
        return None;
    }
    let mut j = i + 1;
    while j < chars.len() && is_ident_continue(chars[j]) {
        j += 1;
    }
    Some((chars[i..j].iter().collect(), j))
}

/// Whether `chars` contains `word` at `i` with identifier boundaries.
pub fn word_at(chars: &[char], i: usize, word: &str) -> bool {
    let target: Vec<char> = word.chars().collect();
    if i + target.len() > chars.len() {
        return false;
    }
    if i > 0 && is_ident_continue(chars[i - 1]) {
        return false;
    }
    if chars[i..i + target.len()] != target[..] {
        return false;
    }
    let after = i + target.len();
    if after < chars.len() && is_ident_continue(chars[after]) {
        return false;
    }
    true
}

/// Find every occurrence of `word` in `chars[start..end]` with boundaries.
pub fn find_word(chars: &[char], start: usize, end: usize, word: &str) -> Vec<usize> {
    let mut found = Vec::new();
    let end = end.min(chars.len());
    let mut i = start;
    while i < end {
        if is_ident_start(chars[i]) {
            if word_at(chars, i, word) {
                found.push(i);
                i += word.chars().count();
                continue;
            }
            while i < end && is_ident_continue(chars[i]) {
                i += 1;
            }
            continue;
        }
        i += 1;
    }
    found
}

/// Find the matching closing delimiter for the one at `open`.
pub fn find_matching(chars: &[char], open: usize, open_ch: char, close_ch: char) -> Option<usize> {
    if open >= chars.len() || chars[open] != open_ch {
        return None;
    }
    let mut depth = 0usize;
    let mut i = open;
    while i < chars.len() {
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

/// Slice a char buffer into a `String`.
pub fn slice_string(chars: &[char], start: usize, end: usize) -> String {
    let end = end.min(chars.len());
    let start = start.min(end);
    chars[start..end].iter().collect()
}

/// Slice `chars[start..end]` trimming whitespace according to `masked` (which
/// ignores comments and literals that were blanked out).
pub fn trimmed_slice(chars: &[char], masked: &[char], start: usize, end: usize) -> String {
    let end = end.min(chars.len());
    let start = start.min(end);
    let mut first = start;
    while first < end && masked[first].is_whitespace() {
        first += 1;
    }
    let mut last = end;
    while last > first && masked[last - 1].is_whitespace() {
        last -= 1;
    }
    if first >= last {
        return String::new();
    }
    slice_string(chars, first, last)
}

/// Remove every whitespace character (used for heuristic expression matching).
pub fn squash(s: &str) -> String {
    s.chars().filter(|c| !c.is_whitespace()).collect()
}

/// Map from char offsets to 1-based line/column and back to line spans.
pub struct LineMap {
    starts: Vec<usize>,
}

impl LineMap {
    pub fn new(chars: &[char]) -> Self {
        let mut starts = vec![0usize];
        for (i, c) in chars.iter().enumerate() {
            if *c == '\n' {
                starts.push(i + 1);
            }
        }
        Self { starts }
    }

    pub fn line_count(&self) -> usize {
        self.starts.len()
    }

    /// 1-based line and column for a char offset.
    pub fn line_col(&self, pos: usize) -> (usize, usize) {
        let idx = self.starts.partition_point(|&start| start <= pos);
        if idx == 0 {
            return (1, 1);
        }
        let line = idx;
        let column = pos.saturating_sub(self.starts[idx - 1]) + 1;
        (line, column)
    }

    /// Char span `[start, end)` of a 1-based line (without the newline).
    pub fn line_span(&self, chars_len: usize, line: usize) -> (usize, usize) {
        if line == 0 || line > self.starts.len() {
            return (chars_len, chars_len);
        }
        let start = self.starts[line - 1];
        let mut end = if line < self.starts.len() {
            self.starts[line] - 1
        } else {
            chars_len
        };
        if end > start && end <= chars_len {
            // Line starts are computed on the full buffer; `end` points at '\n'.
            end = end.min(chars_len);
        }
        (start, end)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn masks_comments_strings_and_char_literals_keeping_offsets() {
        let source = r##"fn a() { // .unwrap()
    let s = "fn fake() { } .unwrap()";
    /* nested /* comment */ fn no() {} */
    let r = r#"raw " } "#;
    let c = 'x';
    let q = '\'';
    x.unwrap()
}"##;
        let chars: Vec<char> = source.chars().collect();
        let masked = mask_chars(&chars);
        assert_eq!(chars.len(), masked.len());
        let joined: String = masked.iter().collect();
        assert!(!joined.contains("fn fake"));
        assert_eq!(joined.matches("unwrap()").count(), 1, "{joined}");
        assert!(joined.contains("x.unwrap()"));
        assert!(joined.contains("let c ="));
        let lines = LineMap::new(&chars);
        assert_eq!(lines.line_col(0), (1, 1));
        let fn_pos = joined.find("fn a").unwrap();
        assert_eq!(lines.line_col(fn_pos), (1, 1));
    }

    #[test]
    fn raw_identifier_is_not_a_raw_string() {
        let source = "let r#type = 1; let x = r#\"a } b\"#;";
        let chars: Vec<char> = source.chars().collect();
        let masked: String = mask_chars(&chars).into_iter().collect();
        assert!(masked.contains("r#type"));
        assert!(!masked.contains("a } b"));
        assert!(masked.contains("let x ="));
    }
}
