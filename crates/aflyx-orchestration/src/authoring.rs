//! Model-assisted workflow authoring in the canonical Aflyx workflow domain.
//!
//! This ports the useful legacy workflow-authoring capability without depending
//! on the removed legacy executor or its RuntimePolicy. Every generated result is
//! parsed and validated by the same WorkflowSpec rules used for human-authored
//! workflows before it can be persisted or approved.

use crate::spec::WorkflowSpec;

/// Why model-generated workflow content was rejected.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AuthoringError {
    Empty,
    InvalidJson(String),
    InvalidWorkflow(String),
}

impl std::fmt::Display for AuthoringError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Empty => write!(formatter, "the model returned no workflow"),
            Self::InvalidJson(error) => write!(formatter, "invalid workflow JSON: {error}"),
            Self::InvalidWorkflow(error) => {
                write!(formatter, "workflow rejected by policy: {error}")
            }
        }
    }
}

impl std::error::Error for AuthoringError {}

/// Extracts one top-level JSON object from plain text or a Markdown code fence.
/// Braces inside JSON strings are not treated as object delimiters.
pub fn extract_json(text: &str) -> Result<&str, AuthoringError> {
    let text = text.trim();
    if text.is_empty() {
        return Err(AuthoringError::Empty);
    }
    let text = text
        .strip_prefix("```json")
        .or_else(|| text.strip_prefix("```JSON"))
        .or_else(|| text.strip_prefix("```"))
        .unwrap_or(text)
        .trim();
    let text = text.strip_suffix("```").unwrap_or(text).trim();
    let start = text
        .find('{')
        .ok_or_else(|| AuthoringError::InvalidJson("no JSON object found".into()))?;
    let bytes = text.as_bytes();
    let mut depth = 0usize;
    let mut in_string = false;
    let mut escaped = false;
    for (offset, byte) in bytes.iter().enumerate().skip(start) {
        if in_string {
            if escaped {
                escaped = false;
            } else if *byte == b'\\' {
                escaped = true;
            } else if *byte == b'"' {
                in_string = false;
            }
            continue;
        }
        match *byte {
            b'"' => in_string = true,
            b'{' => depth = depth.saturating_add(1),
            b'}' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return Ok(&text[start..=offset]);
                }
            }
            _ => {}
        }
    }
    Err(AuthoringError::InvalidJson(
        "JSON object is incomplete or has unbalanced braces".into(),
    ))
}

/// Parses and validates a model-authored workflow with the canonical domain validator.
pub fn author(text: &str) -> Result<WorkflowSpec, AuthoringError> {
    let json = extract_json(text)?;
    let spec = WorkflowSpec::parse(json)
        .map_err(|error| AuthoringError::InvalidJson(error.to_string()))?;
    spec.validate()
        .map_err(|error| AuthoringError::InvalidWorkflow(error.to_string()))?;
    Ok(spec)
}

#[cfg(test)]
mod tests {
    use super::*;

    const VALID: &str = r#"{
        "name":"generated-greeting",
        "description":"A safe generated workflow",
        "trigger":{"type":"manual"},
        "actions":[{"kind":"process","program":"echo","args":["hello"],"cwd":"."}],
        "max_runtime_seconds":30
    }"#;

    #[test]
    fn extracts_fenced_json_and_ignores_braces_inside_strings() {
        let wrapped = format!("Here is the workflow:\n```json\n{VALID}\n```\nDone.");
        assert_eq!(extract_json(&wrapped).unwrap(), VALID);
        assert!(extract_json(r#"{"name":"a } brace","value":{"ok":true}}"#).is_ok());
    }

    #[test]
    fn parses_and_validates_with_vendor_workflow_rules() {
        let workflow = author(VALID).unwrap();
        assert_eq!(workflow.name, "generated-greeting");
        assert_eq!(workflow.actions.len(), 1);
    }

    #[test]
    fn rejects_empty_invalid_and_incomplete_output() {
        assert_eq!(extract_json("  ").unwrap_err(), AuthoringError::Empty);
        assert!(matches!(
            author("the model returned nothing useful"),
            Err(AuthoringError::InvalidJson(_))
        ));
        assert!(matches!(
            extract_json(r#"{"name":"unfinished""#),
            Err(AuthoringError::InvalidJson(_))
        ));
    }
}
