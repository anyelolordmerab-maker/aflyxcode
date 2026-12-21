//! Rattle-style contract review for AflyxCode.
//!
//! Anthropic's Rattle (https://github.com/anthropics/rattle) is a Rust-like
//! dependently-typed language whose compiler turns every function with
//! `requires`/`ensures` contracts and `#[total]` markers into proof
//! obligations: routine ones are discharged automatically and the rest stay
//! as *open goals* with their available facts.
//!
//! This crate brings that review loop to any Rust/Rattle-like code base
//! without a full proof assistant:
//! - contracts are read from Rattle clauses (`requires { .. }`,
//!   `ensures { .. }`), attributes (`#[requires("..")]`, `#[ensures("..")]`,
//!   `#[total]`, `#[never_panics]`) and comment directives (`//@ ...`);
//! - obligations are generated for `requires`, `ensures`, loop invariants,
//!   termination variants, `#[total]` panic/overflow freedom and `unsafe`;
//! - a small set of heuristics discharges the routine goals and leaves the
//!   rest as open goals with facts and a suggestion, mirroring the Rattle
//!   "open goal + facts + tactic" report;
//! - handwritten proofs are declared with `//@ proved: <expr>`.

mod analyze;
mod mask;
mod parse;

use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::mask::{LineMap, mask_chars};

pub const VERSION: u32 = 1;
pub const DEFAULT_MAX_FILE_BYTES: usize = 1024 * 1024;
pub const DEFAULT_MAX_FILES: usize = 2000;

const SKIP_DIRS: &[&str] = &[
    ".git",
    "target",
    "node_modules",
    ".aflyx",
    "dist",
    "build",
    ".next",
    ".venv",
];

/// Review configuration. Defaults target `.rs` and `.rt` files up to 1 MiB.
#[derive(Clone, Debug)]
pub struct ReviewOptions {
    /// Also require contracts on every public function (and on every function
    /// inside `.rt` files).
    pub strict: bool,
    pub max_file_bytes: usize,
    pub extensions: Vec<String>,
    pub max_files: usize,
}

impl Default for ReviewOptions {
    fn default() -> Self {
        Self {
            strict: false,
            max_file_bytes: DEFAULT_MAX_FILE_BYTES,
            extensions: vec!["rs".to_string(), "rt".to_string()],
            max_files: DEFAULT_MAX_FILES,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContractCounts {
    pub requires: usize,
    pub ensures: usize,
    pub total: usize,
    pub invariants: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Discharged,
    Open,
    Assumed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Error,
    Warning,
    Info,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Obligation {
    pub id: String,
    pub file: String,
    pub line: usize,
    pub column: usize,
    pub function: String,
    pub kind: String,
    pub goal: String,
    pub status: Status,
    pub severity: Severity,
    pub detail: String,
    pub facts: Vec<String>,
    pub suggestion: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Summary {
    pub discharged: usize,
    pub open: usize,
    pub assumed: usize,
    pub errors: usize,
    pub warnings: usize,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SkippedFile {
    pub path: String,
    pub reason: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReviewReport {
    pub version: u32,
    pub root: String,
    pub files: usize,
    pub functions: usize,
    pub contracts: ContractCounts,
    pub obligations: Vec<Obligation>,
    pub skipped: Vec<SkippedFile>,
    pub summary: Summary,
    pub ok: bool,
}

#[derive(Clone, Debug)]
pub struct FileReview {
    pub functions: usize,
    pub contracts: ContractCounts,
    pub obligations: Vec<Obligation>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReviewError(pub String);

impl fmt::Display for ReviewError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for ReviewError {}

/// Review a single file or every matching file under a directory.
pub fn review_path(path: &Path, options: &ReviewOptions) -> Result<ReviewReport, ReviewError> {
    let meta = fs::metadata(path).map_err(|e| ReviewError(format!("{}: {e}", path.display())))?;
    let root_display = path.display().to_string();
    let mut targets: Vec<(String, PathBuf)> = Vec::new();
    let mut skipped: Vec<SkippedFile> = Vec::new();
    if meta.is_dir() {
        let mut budget = options.max_files.max(1);
        let mut reported = false;
        collect_files(
            path,
            path,
            options,
            &mut targets,
            &mut skipped,
            &mut budget,
            &mut reported,
        )?;
    } else if meta.is_file() {
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| root_display.clone());
        if meta.len() as usize > options.max_file_bytes {
            skipped.push(SkippedFile {
                path: name,
                reason: format!("file exceeds {} bytes", options.max_file_bytes),
            });
        } else {
            targets.push((name, path.to_path_buf()));
        }
    } else {
        return Err(ReviewError(format!(
            "{}: not a file or directory",
            path.display()
        )));
    }

    let mut report = ReviewReport {
        version: VERSION,
        root: root_display,
        files: 0,
        functions: 0,
        contracts: ContractCounts::default(),
        obligations: Vec::new(),
        skipped,
        summary: Summary::default(),
        ok: true,
    };
    for (rel, target) in targets {
        let bytes = match fs::read(&target) {
            Ok(bytes) => bytes,
            Err(error) => {
                report.skipped.push(SkippedFile {
                    path: rel,
                    reason: error.to_string(),
                });
                continue;
            }
        };
        let text = match String::from_utf8(bytes) {
            Ok(text) => text,
            Err(_) => {
                report.skipped.push(SkippedFile {
                    path: rel,
                    reason: "not valid UTF-8".to_string(),
                });
                continue;
            }
        };
        let file_review = review_source(&rel, &text, options.strict);
        report.files += 1;
        report.functions += file_review.functions;
        report.contracts.requires += file_review.contracts.requires;
        report.contracts.ensures += file_review.contracts.ensures;
        report.contracts.total += file_review.contracts.total;
        report.contracts.invariants += file_review.contracts.invariants;
        report.obligations.extend(file_review.obligations);
    }
    report.obligations.sort_by(|a, b| {
        a.file
            .cmp(&b.file)
            .then(a.line.cmp(&b.line))
            .then(a.column.cmp(&b.column))
            .then(a.kind.cmp(&b.kind))
            .then(a.id.cmp(&b.id))
    });
    report.summary = summarize(&report.obligations);
    report.ok = report.summary.errors == 0;
    Ok(report)
}

/// Review one source buffer. `file` is used for reporting (and to detect
/// `.rt` files in strict mode).
pub fn review_source(file: &str, source: &str, strict: bool) -> FileReview {
    let chars: Vec<char> = source.chars().collect();
    let masked = mask_chars(&chars);
    let lines = LineMap::new(&chars);
    let functions = parse::find_functions(&chars, &masked, &lines);
    analyze::analyze(&functions, file, &chars, &masked, &lines, strict)
}

fn summarize(obligations: &[Obligation]) -> Summary {
    let mut summary = Summary::default();
    for obligation in obligations {
        match obligation.status {
            Status::Discharged => summary.discharged += 1,
            Status::Assumed => summary.assumed += 1,
            Status::Open => {
                summary.open += 1;
                match obligation.severity {
                    Severity::Error => summary.errors += 1,
                    Severity::Warning => summary.warnings += 1,
                    Severity::Info => {}
                }
            }
        }
    }
    summary
}

fn has_extension(path: &Path, extensions: &[String]) -> bool {
    let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
        return false;
    };
    extensions
        .iter()
        .any(|allowed| allowed.eq_ignore_ascii_case(ext))
}

fn relative_name(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}

#[allow(clippy::too_many_arguments)]
fn collect_files(
    dir: &Path,
    root: &Path,
    options: &ReviewOptions,
    out: &mut Vec<(String, PathBuf)>,
    skipped: &mut Vec<SkippedFile>,
    budget: &mut usize,
    reported: &mut bool,
) -> Result<(), ReviewError> {
    let mut entries: Vec<fs::DirEntry> = fs::read_dir(dir)
        .map_err(|e| ReviewError(format!("{}: {e}", dir.display())))?
        .filter_map(Result::ok)
        .collect();
    entries.sort_by_key(|entry| entry.file_name());
    for entry in entries {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        let meta = match fs::symlink_metadata(&path) {
            Ok(meta) => meta,
            Err(_) => continue,
        };
        if meta.file_type().is_symlink() {
            continue;
        }
        if meta.is_dir() {
            if SKIP_DIRS.contains(&name.as_str()) {
                continue;
            }
            collect_files(&path, root, options, out, skipped, budget, reported)?;
            continue;
        }
        if !meta.is_file() || !has_extension(&path, &options.extensions) {
            continue;
        }
        if *budget == 0 {
            if !*reported {
                skipped.push(SkippedFile {
                    path: relative_name(root, &path),
                    reason: format!("file budget of {} files reached", options.max_files),
                });
                *reported = true;
            }
            continue;
        }
        if meta.len() as usize > options.max_file_bytes {
            skipped.push(SkippedFile {
                path: relative_name(root, &path),
                reason: format!("file exceeds {} bytes", options.max_file_bytes),
            });
            continue;
        }
        *budget -= 1;
        out.push((relative_name(root, &path), path));
    }
    Ok(())
}

/// Human-readable report, similar to the Rattle compiler goals output.
pub fn render_text(report: &ReviewReport) -> String {
    let mut out = String::new();
    out.push_str(&format!(
        "Rattle-style review · {} · {} file(s) · {} function(s)\n",
        report.root, report.files, report.functions
    ));
    out.push_str(&format!(
        "Contracts: requires={} ensures={} total={} invariants={}\n",
        report.contracts.requires,
        report.contracts.ensures,
        report.contracts.total,
        report.contracts.invariants
    ));
    if report.obligations.is_empty() {
        out.push_str("No proof obligations found.\n");
    }
    for obligation in &report.obligations {
        let status = match obligation.status {
            Status::Discharged => "DISCHARGED",
            Status::Open => "OPEN",
            Status::Assumed => "ASSUMED",
        };
        let severity = match obligation.severity {
            Severity::Error => "error",
            Severity::Warning => "warning",
            Severity::Info => "info",
        };
        out.push_str(&format!(
            "[{status}:{severity}] {}:{}:{} {} · {}\n",
            obligation.file,
            obligation.line,
            obligation.column,
            obligation.function,
            obligation.kind
        ));
        out.push_str(&format!("  goal: {}\n", obligation.goal));
        if !obligation.detail.is_empty() {
            out.push_str(&format!("  detail: {}\n", obligation.detail));
        }
        if !obligation.facts.is_empty() {
            out.push_str(&format!("  facts: {}\n", obligation.facts.join(", ")));
        }
        if !obligation.suggestion.is_empty() {
            out.push_str(&format!("  suggestion: {}\n", obligation.suggestion));
        }
    }
    if !report.skipped.is_empty() {
        out.push_str(&format!("Skipped files ({}):\n", report.skipped.len()));
        for skipped in &report.skipped {
            out.push_str(&format!("  {}: {}\n", skipped.path, skipped.reason));
        }
    }
    out.push_str(&format!(
        "Summary: {} discharged · {} open ({} errors, {} warnings) · {} assumed · {}\n",
        report.summary.discharged,
        report.summary.open,
        report.summary.errors,
        report.summary.warnings,
        report.summary.assumed,
        if report.ok { "OK" } else { "FAIL" }
    ));
    out
}
