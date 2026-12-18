//! `lsp` tool: lets the agent query real language servers through `aflyx-lsp`.

use async_trait::async_trait;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::tool::{
    DefinitionContext, Tool, ToolContext, ToolDefinition, ToolError, ToolOptions, ToolResult,
    decode, meta,
};

pub const PLUGIN_ID: &str = "aflyx.tool.lsp";

pub const DESCRIPTION: &str = "Query configured language servers (LSP) for real code intelligence instead of guessing with text search. Supported operations: hover, definition, declaration, type_definition, implementation, references, symbols, workspace_symbol, diagnostics, code_action, rename, prepare_rename, formatting, completion. line and character are 1-based.";

#[derive(Deserialize)]
struct Input {
    operation: String,
    path: String,
    line: Option<u32>,
    character: Option<u32>,
    server: Option<String>,
    query: Option<String>,
}

pub struct LspTool {
    manager: std::sync::Arc<aflyx_lsp::Manager>,
}

impl LspTool {
    pub fn new(manager: std::sync::Arc<aflyx_lsp::Manager>) -> Self {
        Self { manager }
    }
}

#[async_trait]
impl Tool for LspTool {
    fn name(&self) -> &str {
        "lsp"
    }

    fn options(&self) -> ToolOptions {
        ToolOptions::direct()
    }

    fn definition(&self, _ctx: &DefinitionContext) -> ToolDefinition {
        ToolDefinition::new(
            "lsp",
            DESCRIPTION,
            json!({
                "type": "object",
                "properties": {
                    "operation": {
                        "type": "string",
                        "description": "LSP operation",
                        "enum": [
                            "hover", "definition", "declaration", "type_definition",
                            "implementation", "references", "symbols", "workspace_symbol",
                            "diagnostics", "code_action", "rename", "prepare_rename",
                            "formatting", "completion"
                        ]
                    },
                    "path": {
                        "type": "string",
                        "description": "Path to a file inside the workspace"
                    },
                    "line": {
                        "type": "integer",
                        "minimum": 1,
                        "description": "1-based line number"
                    },
                    "character": {
                        "type": "integer",
                        "minimum": 1,
                        "description": "1-based character offset"
                    },
                    "server": {
                        "type": "string",
                        "description": "Optional LSP server id"
                    },
                    "query": {
                        "type": "string",
                        "description": "Query string for workspace_symbol or new symbol name for rename"
                    }
                },
                "required": ["operation", "path"],
                "additionalProperties": false
            }),
        )
    }

    async fn execute(&self, input: Value, ctx: ToolContext) -> Result<ToolResult, ToolError> {
        let input: Input = decode(input)?;
        if input.operation.trim().is_empty() || input.path.trim().is_empty() {
            return Err(ToolError::new("operation and path are required"));
        }
        let leaf = format!("LSP {} failed for {}", input.operation, input.path);
        super::assert(
            &ctx,
            "read",
            vec![input.path.clone()],
            Some(vec!["*".into()]),
            Some(meta(vec![
                ("operation", json!(input.operation)),
                ("path", json!(input.path)),
            ])),
        )
        .await
        .map_err(super::perm(leaf.clone()))?;

        let manager = self.manager.clone();
        let workspace = ctx.worktree.clone();
        let query = aflyx_lsp::LspQuery {
            operation: input.operation.clone(),
            path: input.path.clone(),
            line: input.line,
            character: input.character,
            server: input.server.clone(),
            query: input.query.clone(),
        };
        let result = tokio::task::spawn_blocking(move || manager.query(&workspace, &query))
            .await
            .map_err(|error| {
                ToolError::caused_by(leaf.clone(), format!("LSP task failed: {error}"))
            })?
            .map_err(|error| ToolError::caused_by(leaf, error.to_string()))?;
        let text = serde_json::to_string_pretty(&result).unwrap_or_else(|_| result.to_string());
        Ok(ToolResult::text(format!("{text}\n")).with_output(result))
    }
}
