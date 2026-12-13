//! Workflows escritos por el modelo: el JSON que devuelve el LLM se valida
//! con la misma política que un workflow creado por un humano. Nunca se crea
//! un workflow sin pass de validación.

use crate::local_automation::{RuntimePolicy, WorkflowSpec};

#[derive(Debug, PartialEq, Eq)]
pub enum AuthoringError {
    Empty,
    InvalidJson(String),
    InvalidWorkflow(String),
}

impl std::fmt::Display for AuthoringError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Empty => write!(f, "el modelo no devolvió un workflow"),
            Self::InvalidJson(error) => write!(f, "JSON de workflow inválido: {error}"),
            Self::InvalidWorkflow(error) => write!(f, "workflow rechazado por política: {error}"),
        }
    }
}

/// Extrae un bloque JSON de una respuesta que puede venir con fences de Markdown.
pub fn extract_json(text: &str) -> &str {
    let text = text.trim();
    let text = text
        .strip_prefix("```json")
        .or_else(|| text.strip_prefix("```JSON"))
        .or_else(|| text.strip_prefix("```"))
        .unwrap_or(text)
        .trim();
    let text = text.strip_suffix("```").unwrap_or(text).trim();
    if let (Some(start), Some(end)) = (text.find('{'), text.rfind('}')) {
        if end > start {
            return &text[start..=end];
        }
    }
    text
}

pub fn author(text: &str, policy: &RuntimePolicy) -> Result<WorkflowSpec, AuthoringError> {
    let json = extract_json(text);
    if json.is_empty() {
        return Err(AuthoringError::Empty);
    }
    let spec: WorkflowSpec = serde_json::from_str(json)
        .map_err(|error| AuthoringError::InvalidJson(error.to_string()))?;
    spec.validate(policy)
        .map_err(|error| AuthoringError::InvalidWorkflow(error.to_string()))?;
    Ok(spec)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn policy() -> RuntimePolicy {
        RuntimePolicy {
            workspace_root: PathBuf::from("."),
            allowed_executables: vec!["echo".into()],
            allowed_termux_commands: Vec::new(),
            max_runtime_seconds: 120,
            max_actions: 4,
        }
    }

    #[test]
    fn extrae_json_con_y_sin_fences() {
        assert_eq!(extract_json("```json\n{\"a\":1}\n```"), "{\"a\":1}");
        assert_eq!(extract_json("  {\"a\":1}  "), "{\"a\":1}");
        assert_eq!(extract_json("texto {\"a\":1} texto"), "{\"a\":1}");
    }

    #[test]
    fn acepta_workflow_valido_del_modelo() {
        let text = r#"```json
{"name":"saludo","description":"Saluda","trigger":{"type":"manual"},"max_runtime_seconds":30,"actions":[{"kind":"process","program":"echo","args":["hola"],"cwd":"."}]}
```"#;
        let spec = author(text, &policy()).unwrap();
        assert_eq!(spec.name, "saludo");
        assert_eq!(spec.actions.len(), 1);
    }

    #[test]
    fn rechaza_json_roto_y_workflow_que_viola_politica() {
        assert!(matches!(
            author("no json", &policy()),
            Err(AuthoringError::InvalidJson(_))
        ));
        let too_long = r#"{"name":"x","description":"x","trigger":{"type":"manual"},"max_runtime_seconds":9999,"actions":[{"kind":"process","program":"echo","args":[],"cwd":"."}]}"#;
        assert!(matches!(
            author(too_long, &policy()),
            Err(AuthoringError::InvalidWorkflow(_))
        ));
        let no_actions = r#"{"name":"x","description":"x","trigger":{"type":"manual"},"max_runtime_seconds":30,"actions":[]}"#;
        assert!(matches!(
            author(no_actions, &policy()),
            Err(AuthoringError::InvalidWorkflow(_))
        ));
    }
}
