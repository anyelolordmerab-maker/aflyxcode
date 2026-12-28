//! Verified skill capabilities executed through the vendor shell tool.
//!
//! The SCL manifest never receives a private executor: every handler is nested through
//! ToolCalls::call("shell"), so the vendor permission and Sandbox path still applies.

use std::path::PathBuf;

use async_trait::async_trait;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::tool::{Tool, ToolContext, ToolDefinition, ToolError, ToolOptions, ToolResult};

const MAX_SKILL_INPUT_BYTES: usize = 1024 * 1024;

pub struct SkillCapabilityTool {
    pub name: String,
    pub tool_name: String,
    pub skill_id: String,
    pub root: PathBuf,
    pub content_hash: String,
    pub handler: String,
    pub runtime: String,
    pub timeout: u64,
    pub side_effect: String,
    pub description: String,
    pub input_schema: Value,
    pub scope: String,
}

impl SkillCapabilityTool {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        name: String,
        tool_name: String,
        skill_id: String,
        root: PathBuf,
        content_hash: String,
        handler: String,
        runtime: String,
        timeout: u64,
        side_effect: String,
        description: String,
        input_schema: Value,
    ) -> Self {
        let readable_scope = format!("skill.{}.tool.{}.{}", skill_id, tool_name, side_effect);
        let scope = if readable_scope.len() <= 128 {
            readable_scope
        } else {
            let identity = format!("{skill_id}:{tool_name}:{side_effect}");
            format!("skill.{}", hex::encode(Sha256::digest(identity.as_bytes())))
        };
        Self {
            name,
            tool_name,
            skill_id,
            root,
            content_hash,
            handler,
            runtime,
            timeout,
            side_effect,
            description,
            input_schema,
            scope,
        }
    }

    fn runtime_binary(&self) -> Result<&'static str, ToolError> {
        match self.runtime.as_str() {
            "shell" => Ok("sh"),
            "python" => Ok("python3"),
            "node" => Ok("node"),
            _ => Err(ToolError::new("unsupported skill capability runtime")),
        }
    }
}

fn quote_posix(value: &str) -> String {
    format!("'{}'", value.replace("'", "'\"'\"'"))
}

#[async_trait]
impl Tool for SkillCapabilityTool {
    fn name(&self) -> &str {
        &self.name
    }

    fn options(&self) -> ToolOptions {
        ToolOptions {
            permission: Some(self.scope.clone()),
            codemode: true,
            ..ToolOptions::default()
        }
    }

    fn definition(&self, _ctx: &crate::tool::DefinitionContext) -> ToolDefinition {
        ToolDefinition::new(
            self.name.clone(),
            format!(
                "{}\nVerified skill capability {}; side effect: {}. Execution requires vendor permission and Sandbox.",
                self.description, self.tool_name, self.side_effect
            ),
            self.input_schema.clone(),
        )
    }

    async fn execute(&self, input: Value, ctx: ToolContext) -> Result<ToolResult, ToolError> {
        let calls = ctx
            .calls
            .as_ref()
            .ok_or_else(|| ToolError::new("skill capability requires a nested vendor tool context"))?;

        // Re-hash before asking for permission. A modified package is never executed under its old grant.
        let _handler = match ctx
            .host
            .skill_capability_resolve(&self.root, &self.content_hash, &self.handler)
            .await
        {
            Ok(handler) => handler,
            Err(error) => {
                let _ = ctx
                    .host
                    .skill_capability_audit(
                        &self.skill_id,
                        &self.content_hash,
                        &self.scope,
                        "package_changed",
                    )
                    .await;
                return Err(ToolError::new(error));
            }
        };

        let resources = vec![
            self.skill_id.clone(),
            self.content_hash.clone(),
            self.handler.clone(),
            self.side_effect.clone(),
        ];
        let request = ctx.permission(&self.scope, resources.clone(), Some(resources), None);
        let trusted = ctx
            .host
            .skill_capability_is_trusted(&self.skill_id, &self.content_hash, &self.scope)
            .await
            .map_err(ToolError::new)?;
        if !ctx.host.permission_allows(request.clone()).await {
            if let Err(error) = ctx.host.ask_permission(request.clone()).await {
                let _ = ctx
                    .host
                    .skill_capability_audit(
                        &self.skill_id,
                        &self.content_hash,
                        &self.scope,
                        "denied",
                    )
                    .await;
                return Err(error.into_tool_error("skill capability permission"));
            }
        }

        // Persistent rules settle this check; a one-time approval does not become SCL trust.
        if !trusted && ctx.host.permission_allows(request).await {
            ctx.host
                .skill_capability_grant(&self.skill_id, &self.content_hash, &self.scope)
                .await
                .map_err(ToolError::new)?;
        }

        ctx.host
            .skill_capability_audit(
                &self.skill_id,
                &self.content_hash,
                &self.scope,
                "started",
            )
            .await
            .map_err(ToolError::new)?;

        // Resolve again immediately before dispatch to narrow the package replacement window.
        let handler = match ctx
            .host
            .skill_capability_resolve(&self.root, &self.content_hash, &self.handler)
            .await
        {
            Ok(handler) => handler,
            Err(error) => {
                let _ = ctx
                    .host
                    .skill_capability_audit(
                        &self.skill_id,
                        &self.content_hash,
                        &self.scope,
                        "package_changed",
                    )
                    .await;
                return Err(ToolError::new(error));
            }
        };
        let runtime = self.runtime_binary()?;
        let input_json =
            serde_json::to_string(&input).map_err(|error| ToolError::new(error.to_string()))?;
        if input_json.len() > MAX_SKILL_INPUT_BYTES {
            return Err(ToolError::new("skill capability input exceeds the 1 MiB limit"));
        }
        let command = format!(
            "printf '%s' {} | {} {}",
            quote_posix(&input_json),
            runtime,
            quote_posix(&handler.to_string_lossy()),
        );
        let timeout = self.timeout.saturating_mul(1_000).min(300_000);
        let shell_input = json!({
            "command": command,
            "workdir": self.root.to_string_lossy(),
            "timeout": timeout,
            "background": false,
        });

        match calls.call(&ctx, "shell", shell_input).await {
            Ok(result) => {
                if let Err(error) = ctx
                    .host
                    .skill_capability_audit(
                        &self.skill_id,
                        &self.content_hash,
                        &self.scope,
                        "completed",
                    )
                    .await
                {
                    tracing::warn!(skill_id = %self.skill_id, error = %error, "SCL completion audit failed");
                }
                Ok(result)
            }
            Err(error) => {
                let _ = ctx
                    .host
                    .skill_capability_audit(
                        &self.skill_id,
                        &self.content_hash,
                        &self.scope,
                        "failed",
                    )
                    .await;
                Err(error)
            }
        }
    }
}
