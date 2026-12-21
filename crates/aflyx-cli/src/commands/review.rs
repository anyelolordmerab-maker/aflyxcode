//! `aflyx review`: Rattle-style contract review.

use std::path::Path;

use aflyx_review::{ReviewOptions, render_text, review_path};
use aflyx_util::Global;

use crate::cli::parse::Input;
use crate::commands::pretty;
use crate::term::{EOL, write_stdout};

pub async fn run(_global: &Global, input: &Input) -> anyhow::Result<i32> {
    let path = input
        .str("path")
        .filter(|p| !p.trim().is_empty())
        .unwrap_or_else(|| ".".to_string());
    let mut options = ReviewOptions {
        strict: input.flag("strict"),
        ..ReviewOptions::default()
    };
    if let Some(raw) = input.str("extensions") {
        let extensions: Vec<String> = raw
            .split(',')
            .map(|ext| ext.trim().trim_start_matches('.').to_ascii_lowercase())
            .filter(|ext| !ext.is_empty())
            .collect();
        if !extensions.is_empty() {
            options.extensions = extensions;
        }
    }
    let report = review_path(Path::new(&path), &options)?;
    if input.flag("json") {
        write_stdout(&format!("{}{EOL}", pretty(&serde_json::to_value(&report)?)));
    } else {
        write_stdout(&format!("{}{EOL}", render_text(&report)));
    }
    Ok(if report.ok { 0 } else { 1 })
}
