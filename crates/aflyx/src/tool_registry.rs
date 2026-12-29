//! Lazy tool catalog. Metadata is cheap; full schemas are loaded only after explicit discovery.
#![allow(dead_code)] // Lógica cubierta por tests; cableado al loop del agente pendiente (gap del README v0.11.0)
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};

pub const DEFAULT_MAX_SCHEMA_BYTES: usize = 64 * 1024;
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ToolDescriptor {
    pub server: String,
    pub name: String,
    pub description: String,
    pub schema_json: String,
    #[serde(default)]
    pub project_ids: Vec<String>,
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub side_effect: String,
}
#[derive(Clone, Debug, Serialize)]
pub struct ToolSummary {
    pub qualified_name: String,
    pub description: String,
    pub schema_bytes: usize,
    pub deferred: bool,
}
#[derive(Clone, Debug, Serialize)]
pub struct ToolDiscovery {
    pub tools: Vec<ToolDescriptor>,
    pub rejected: Vec<String>,
    pub total_schema_bytes: usize,
}
#[derive(Clone, Debug)]
pub struct ToolRegistry {
    tools: BTreeMap<String, ToolDescriptor>,
    max_schema_bytes: usize,
    denied: HashSet<String>,
}
impl ToolRegistry {
    pub fn new(max_schema_bytes: usize) -> Self {
        Self {
            tools: BTreeMap::new(),
            max_schema_bytes: max_schema_bytes.clamp(1024, 1024 * 1024),
            denied: HashSet::new(),
        }
    }
    /// Registro único de las tools nativas del agente.
    pub fn with_builtins(max_schema_bytes: usize) -> Self {
        let mut registry = Self::new(max_schema_bytes);
        for spec in crate::agent_tools::specs() {
            let side_effect = match spec.name.as_str() {
                "write" | "edit" | "shell" | "patch" => "write",
                _ => "read",
            };
            let _ = registry.register(ToolDescriptor {
                server: "aflyx".into(),
                name: spec.name,
                description: spec.description,
                schema_json: spec.parameters.to_string(),
                project_ids: Vec::new(),
                enabled: true,
                side_effect: side_effect.into(),
            });
        }
        registry
    }

    /// Esquemas listos para enviar al modelo (solo tools habilitadas y dentro del límite).
    pub fn model_specs(&self) -> Vec<crate::models::ToolSpec> {
        self.tools
            .values()
            .filter(|tool| tool.enabled && tool.schema_json.len() <= self.max_schema_bytes)
            .filter_map(|tool| {
                let parameters: serde_json::Value = serde_json::from_str(&tool.schema_json).ok()?;
                Some(crate::models::ToolSpec {
                    name: tool.name.clone(),
                    description: tool.description.clone(),
                    parameters,
                })
            })
            .collect()
    }

    pub fn register(&mut self, tool: ToolDescriptor) -> anyhow::Result<()> {
        if tool.server.trim().is_empty() || tool.name.trim().is_empty() {
            anyhow::bail!("tool server and name are required")
        }
        if tool.description.len() > 2_048 {
            anyhow::bail!("tool description exceeds 2 KiB")
        }
        let _: serde_json::Value = serde_json::from_str(&tool.schema_json)
            .map_err(|e| anyhow::anyhow!("invalid schema for {}: {e}", tool.name))?;
        let key = format!("{}__{}", tool.server, tool.name);
        if self.tools.contains_key(&key) {
            anyhow::bail!("duplicate tool: {key}")
        }
        self.tools.insert(key, tool);
        Ok(())
    }
    pub fn deny(&mut self, qualified_name: &str) {
        self.denied.insert(qualified_name.to_string());
    }
    pub fn summaries(&self, project_id: &str) -> Vec<ToolSummary> {
        self.tools
            .iter()
            .filter(|(k, t)| {
                t.enabled
                    && !self.denied.contains(*k)
                    && (t.project_ids.is_empty() || t.project_ids.iter().any(|p| p == project_id))
            })
            .map(|(k, t)| ToolSummary {
                qualified_name: k.clone(),
                description: t.description.chars().take(240).collect(),
                schema_bytes: t.schema_json.len(),
                deferred: true,
            })
            .collect()
    }
    pub fn discover(
        &self,
        project_id: &str,
        query: &str,
        exact: Option<&str>,
        max_results: usize,
    ) -> ToolDiscovery {
        let q = query.to_lowercase();
        let mut candidates: Vec<(i32, &String, &ToolDescriptor)> = self
            .tools
            .iter()
            .filter(|(k, t)| {
                t.enabled
                    && !self.denied.contains(*k)
                    && (t.project_ids.is_empty() || t.project_ids.iter().any(|p| p == project_id))
            })
            .filter_map(|(k, t)| {
                let score = if exact == Some(k.as_str()) {
                    1000
                } else {
                    let hay = format!("{} {} {}", k, t.name, t.description).to_lowercase();
                    q.split_whitespace()
                        .filter(|w| w.len() > 1 && hay.contains(*w))
                        .count() as i32
                };
                (score > 0).then_some((score, k, t))
            })
            .collect();
        candidates.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(b.1)));
        let mut tools = Vec::new();
        let mut rejected = Vec::new();
        let mut bytes = 0;
        for (_, key, t) in candidates.into_iter().take(max_results.clamp(1, 32)) {
            let size = t.schema_json.len();
            if size > self.max_schema_bytes {
                rejected.push(format!(
                    "{key}: schema {size} bytes exceeds {} byte limit",
                    self.max_schema_bytes
                ));
                continue;
            }
            bytes += size;
            tools.push(t.clone());
        }
        ToolDiscovery {
            tools,
            rejected,
            total_schema_bytes: bytes,
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn tool(name: &str, desc: &str, schema: &str) -> ToolDescriptor {
        ToolDescriptor {
            server: "local".into(),
            name: name.into(),
            description: desc.into(),
            schema_json: schema.into(),
            project_ids: vec![],
            enabled: true,
            side_effect: "read".into(),
        }
    }
    #[test]
    fn tools_are_deferred_until_relevant() {
        let mut r = ToolRegistry::new(1024);
        r.register(tool("grep", "search source text", r#"{"type":"object"}"#))
            .unwrap();
        assert!(r.summaries("p")[0].deferred);
        assert!(r.discover("p", "", None, 10).tools.is_empty());
    }
    #[test]
    fn no_irrelevant_padding_results() {
        let mut r = ToolRegistry::new(1024);
        r.register(tool("grep", "search source text", r#"{"type":"object"}"#))
            .unwrap();
        assert!(
            r.discover("p", "database migration", None, 10)
                .tools
                .is_empty()
        );
    }
    #[test]
    fn oversized_schema_is_rejected() {
        let mut r = ToolRegistry::new(1024);
        r.register(tool(
            "huge",
            "huge schema",
            &format!("{{\"data\":\"{}\"}}", "x".repeat(2000)),
        ))
        .unwrap();
        let d = r.discover("p", "huge", None, 10);
        assert!(d.tools.is_empty());
        assert_eq!(d.rejected.len(), 1);
    }
    #[test]
    fn deny_is_enforced_before_discovery() {
        let mut r = ToolRegistry::new(1024);
        r.register(tool("delete", "delete files", r#"{"type":"object"}"#))
            .unwrap();
        r.deny("local__delete");
        assert!(r.discover("p", "delete", None, 10).tools.is_empty());
    }
}
