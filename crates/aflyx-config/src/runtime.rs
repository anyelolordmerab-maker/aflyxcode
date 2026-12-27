//! Aflyx process-level settings embedded in the canonical vendor location config.
//!
//! The upstream Info schema remains intact; Aflyx-only runtime controls live under the reserved
//! top-level "aflyx" namespace so the config loader, merge rules and file permissions stay unified.

use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

use crate::decode::Decode;
use serde_json::Value;

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct AflyxRuntime {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub server: Option<ServerSettings>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub storage: Option<StorageSettings>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub workspace: Option<WorkspaceSettings>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub automation: Option<AutomationSettings>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub budgets: Option<BudgetSettings>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tools: Option<ToolsSettings>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mcp: Option<McpSettings>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub provider_priority: Option<IndexMap<String, i32>>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ServerSettings {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bind: Option<String>,
    /// Name of the environment variable containing the server bearer/password secret.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub api_token_env: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct StorageSettings {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub database: Option<PathBuf>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct WorkspaceSettings {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub root: Option<PathBuf>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct AutomationSettings {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tick_seconds: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub allowed_executables: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub allowed_termux_commands: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_runtime_seconds: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct BudgetSettings {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub daily_usd: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ToolsSettings {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_steps: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub allowed_domains: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub auto_commit: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct McpSettings {
    /// Legacy exact tool allowlists are retained until the vendor permission adapter enforces them.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub allowed_tools: Option<IndexMap<String, Vec<String>>>,
}

impl Decode for AflyxRuntime {
    fn decode(value: &Value) -> Option<Self> {
        serde_json::from_value(value.clone()).ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aflyx_runtime_extension_round_trips_without_losing_paths_or_policy() {
        let value = serde_json::json!({
            "server": { "bind": "127.0.0.1:8787", "api_token_env": "AFLYX_API_TOKEN" },
            "storage": { "database": "/var/lib/aflyx/aflyx.db" },
            "workspace": { "root": "/work/project" },
            "automation": {
                "tick_seconds": 5,
                "allowed_executables": ["cargo", "git"],
                "allowed_termux_commands": [],
                "max_runtime_seconds": 900
            },
            "budgets": { "daily_usd": 12.5 },
            "tools": { "max_steps": 16, "allowed_domains": ["example.com"], "auto_commit": false },
            "mcp": { "allowed_tools": { "filesystem": ["read_file"] } },
            "provider_priority": { "openai-compatible": 10 }
        });
        let decoded = AflyxRuntime::decode(&value).unwrap();
        let encoded = serde_json::to_value(decoded).unwrap();
        assert_eq!(encoded, value);
    }
}
