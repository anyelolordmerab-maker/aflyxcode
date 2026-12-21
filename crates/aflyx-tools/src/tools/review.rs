//! `review` tool: Rattle-style contract review (proof obligations and open goals).

use async_trait::async_trait;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::file_access;
use crate::tool::{
    DefinitionContext, Tool, ToolContext, ToolDefinition, ToolError, ToolOptions, ToolResult,
    decode, meta,
};

pub const DESCRIPTION: &str = "Run a Rattle-style contract review over a file or directory and return proof obligations. It reads contracts from `requires { .. }` / `ensures { .. }` clauses, `#[requires(..)]` / `#[ensures(..)]` / `#[total]` attributes and `//@ requires:`, `//@ ensures:`, `//@ total`, `//@ invariant:`, `//@ variant:`, `//@ proved:` directives. Goals that cannot be discharged become open goals with facts and a suggestion; `#[total]` functions are checked for panics and overflows.";

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Input {
    path: Option<String>,
    strict: Option<bool>,
    extensions: Option<Vec<String>>,
}

pub struct ReviewTool;

#[async_trait]
impl Tool for ReviewTool {
    fn name(&self) -> &str {
        "review"
    }

    fn options(&self) -> ToolOptions {
        ToolOptions::direct()
    }

    fn definition(&self, _ctx: &DefinitionContext) -> ToolDefinition {
        ToolDefinition::new(
            "review",
            DESCRIPTION,
            json!({
                "type": "object",
                "properties": {
                    "path": {
                        "type": "string",
                        "description": "File or directory inside the workspace (default: .)"
                    },
                    "strict": {
                        "type": "boolean",
                        "description": "Also require contracts on public functions (and on every function in .rt files)"
                    },
                    "extensions": {
                        "type": "array",
                        "items": {"type": "string"},
                        "description": "File extensions to review (default: [\"rs\", \"rt\"])"
                    }
                },
                "additionalProperties": false
            }),
        )
    }

    async fn execute(&self, input: Value, ctx: ToolContext) -> Result<ToolResult, ToolError> {
        let input: Input = decode(input)?;
        let shown = input
            .path
            .clone()
            .filter(|p| !p.trim().is_empty())
            .unwrap_or_else(|| ".".to_string());
        let leaf = format!("Review of {shown} failed");
        let target = file_access::resolve_at(&ctx, &shown, None, None)
            .await
            .map_err(|e| e.into_tool_error(leaf.clone()))?;
        if let Some(machine) = &target.machine {
            return Err(ToolError::new(format!(
                "Review is not available on {} yet.",
                machine.id
            )));
        }
        file_access::authorize_external(&ctx, &[&target], None)
            .await
            .map_err(super::perm(leaf.clone()))?;
        super::assert(
            &ctx,
            "read",
            vec![shown.clone()],
            Some(vec!["*".into()]),
            Some(meta(vec![("path", json!(shown))])),
        )
        .await
        .map_err(super::perm(leaf.clone()))?;

        let mut options = aflyx_review::ReviewOptions {
            strict: input.strict.unwrap_or(false),
            ..aflyx_review::ReviewOptions::default()
        };
        if let Some(extensions) = input.extensions {
            let extensions: Vec<String> = extensions
                .into_iter()
                .map(|ext| ext.trim().trim_start_matches('.').to_ascii_lowercase())
                .filter(|ext| !ext.is_empty())
                .collect();
            if !extensions.is_empty() {
                options.extensions = extensions;
            }
        }
        let absolute = target.absolute.clone();
        let report =
            tokio::task::spawn_blocking(move || aflyx_review::review_path(&absolute, &options))
                .await
                .map_err(|error| {
                    ToolError::caused_by(leaf.clone(), format!("review task failed: {error}"))
                })?
                .map_err(|error| ToolError::caused_by(leaf.clone(), error.to_string()))?;
        let text = aflyx_review::render_text(&report);
        let output = serde_json::to_value(&report).unwrap_or_else(|_| json!({ "ok": report.ok }));
        let summary = meta(vec![
            ("ok", json!(report.ok)),
            ("open", json!(report.summary.open)),
            ("errors", json!(report.summary.errors)),
            ("warnings", json!(report.summary.warnings)),
        ]);
        Ok(ToolResult::text(text)
            .with_output(output)
            .with_metadata(summary))
    }
}
