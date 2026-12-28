//! Explicit local migration of the old AflyxCode SQLite database.
use aflyx_util::Global;
use crate::cli::parse::Input;
use crate::term::{EOL, write_stdout};


/// Explicit, local-only migration into the canonical vendor database.
pub fn legacy(global: &Global, input: &Input) -> anyhow::Result<i32> {
    let source = input
        .args
        .first()
        .and_then(|value| value.as_str())
        .filter(|value| !value.trim().is_empty())
        .ok_or_else(|| anyhow::anyhow!("legacy database path is required"))?;
    let runtime = aflyx_runtime::build(global)?;
    let report = aflyx_runtime::import_legacy_data(&runtime, std::path::Path::new(source))?;
    write_stdout(&format!("{report:#?}{EOL}"));
    Ok(0)
}
