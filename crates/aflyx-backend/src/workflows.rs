//! Ejecución real de workflows a través del runner, registro de herramientas y permisos
//! del vendor. No hay procesos locales ni bucle de agente paralelo.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use aflyx_core::runner::Engine as CoreEngine;
use aflyx_core::session::CreateInput;
use aflyx_core::step::ToolRun;
use aflyx_orchestration::spec::{Action, ActionResult, WorkflowResult, WorkflowSpec};
use aflyx_orchestration::workflows;
use aflyx_sandbox::Sandbox;
use aflyx_schema::types::{LocationRef, ToolContent};
use serde_json::{Value, json};
use tokio::time::timeout;
use tokio_util::sync::CancellationToken;

use crate::engine::Engine;

impl Engine {
    /// Ejecuta un workflow ya aprobado y habilitado usando el Engine real. Devuelve un
    /// resultado serializable aun cuando una acción falle; solo devuelve `Err` si falta
    /// el runner, la sesión/workspace no es válida o el workflow no está listo.
    pub async fn execute_workflow_native(
        &self,
        workflow_id: &str,
        run_id: &str,
        session_id: Option<&str>,
        directory: &str,
    ) -> Result<WorkflowResult, String> {
        let runner = self
            .runner
            .clone()
            .ok_or_else(|| "workflow execution requires the session runner".to_string())?;
        let workflow = workflows::get_workflow(&self.app.db, workflow_id)
            .map_err(|e| e.to_string())?
            .ok_or_else(|| "workflow not found".to_string())?;
        if !workflow.approved {
            return Err("workflow is not approved".to_string());
        }
        if !workflow.enabled {
            return Err("workflow is disabled".to_string());
        }
        let spec = WorkflowSpec::parse(&workflow.spec)?;
        let (session_id, root) = self
            .resolve_workflow_session(session_id, directory, &spec)
            .await?;
        let sandbox = Sandbox::for_workspace(&root).map_err(|e| e.to_string())?;
        let effective_runtime = spec
            .max_runtime_seconds
            .min(sandbox.config().max_runtime_seconds);
        let needs_graph = spec.graph.is_some()
            || spec.actions.iter().any(|action| {
                !matches!(
                    action,
                    Action::Process { .. }
                        | Action::WriteFile { .. }
                        | Action::CopyFile { .. }
                        | Action::TermuxApi { .. }
                        | Action::Delay { .. }
                        | Action::Tool { .. }
                )
            });
        if needs_graph {
            return self
                .execute_workflow_graph_native(
                    workflow_id,
                    run_id,
                    Some(&session_id),
                    directory,
                    None,
                )
                .await;
        }

        let mut result = WorkflowResult {
            run_id: run_id.to_string(),
            success: false,
            actions: Vec::new(),
            error: None,
            session_id: Some(session_id.clone()),
        };
        let deadline = Instant::now() + Duration::from_secs(effective_runtime);
        let actions = spec.actions.clone();
        let cancel = self.workflow_cancel_token(run_id);
        struct LegacyCancelGuard<'a> {
            engine: &'a Engine,
            run_id: &'a str,
        }
        impl Drop for LegacyCancelGuard<'_> {
            fn drop(&mut self) {
                self.engine.clear_workflow_cancel(self.run_id);
            }
        }
        let _cancel_guard = LegacyCancelGuard {
            engine: self,
            run_id,
        };
        if let Err(error) = run_actions(
            &runner,
            &session_id,
            run_id,
            &root,
            &sandbox,
            actions,
            &mut result,
            deadline,
            effective_runtime,
            &cancel,
        )
        .await
        {
            cancel.cancel();
            result.error = Some(error);
        }
        result.success = result.error.is_none()
            && !result.actions.is_empty()
            && result.actions.iter().all(|a| a.success);
        if result.error.is_none() && !result.success {
            result.error = Some("one or more workflow actions failed".to_string());
        }
        Ok(result)
    }

    pub(crate) async fn resolve_workflow_session(
        &self,
        session_id: Option<&str>,
        directory: &str,
        spec: &WorkflowSpec,
    ) -> Result<(String, PathBuf), String> {
        if let Some(id) = session_id.map(str::trim).filter(|id| !id.is_empty()) {
            let session = self.app.sessions.get(id).map_err(|e| e.to_string())?;
            let root = canonical_workspace(&session.location.directory)?;
            if !directory.trim().is_empty() {
                let requested = canonical_workspace(directory)?;
                if requested != root {
                    return Err("directory does not match the session workspace".to_string());
                }
            }
            return Ok((session.id, root));
        }
        let directory = directory.trim();
        if directory.is_empty() {
            return Err("directory is required to run a workflow".to_string());
        }
        let root = canonical_workspace(directory)?;
        let agent = {
            let agents = self.app.agents.read();
            agents.default_id().unwrap_or_else(|| "build".to_string())
        };
        let input = CreateInput {
            location: Some(LocationRef {
                directory: root.to_string_lossy().into_owned(),
                workspace_id: None,
            }),
            title: Some(format!("Workflow: {}", spec.name)),
            agent: Some(agent),
            ..Default::default()
        };
        let session = self
            .app
            .sessions
            .create(input)
            .await
            .map_err(|e| e.to_string())?;
        let root = canonical_workspace(&session.location.directory)?;
        Ok((session.id, root))
    }
}

fn canonical_workspace(directory: &str) -> Result<PathBuf, String> {
    let path = Path::new(directory);
    if !path.is_dir() {
        return Err(format!("directory does not exist: {directory}"));
    }
    aflyx_sandbox::canonical_workspace(path).map_err(|e| e.to_string())
}

pub(crate) fn truncate_text(text: &str, limit: usize) -> String {
    if text.len() <= limit {
        return text.to_string();
    }
    const MARKER: &str = "\n[truncated by maxOutputBytes]";
    let (mut end, marker) = if limit > MARKER.len() {
        (limit - MARKER.len(), MARKER)
    } else {
        (limit, "")
    };
    while end > 0 && !text.is_char_boundary(end) {
        end -= 1;
    }
    let mut truncated = text[..end].to_string();
    truncated.push_str(marker);
    truncated
}

fn cap_output(value: &mut Value, limit: usize) {
    if let Ok(serialized) = serde_json::to_string(value) {
        if serialized.len() > limit {
            *value = Value::String(truncate_text(&serialized, limit));
        }
    }
}

fn push_failure(
    result: &mut WorkflowResult,
    index: usize,
    kind: &str,
    tool: Option<&str>,
    error: String,
    elapsed: Duration,
) {
    result.actions.push(ActionResult {
        index,
        kind: kind.to_string(),
        tool: tool.map(str::to_string),
        success: false,
        exit_code: None,
        stdout: String::new(),
        stderr: String::new(),
        output: None,
        error: Some(error),
        elapsed_ms: elapsed.as_millis().min(u64::MAX as u128) as u64,
    });
}

#[allow(clippy::too_many_arguments)]
async fn run_actions(
    runner: &Arc<CoreEngine>,
    session_id: &str,
    run_id: &str,
    root: &Path,
    sandbox: &Sandbox,
    actions: Vec<Action>,
    result: &mut WorkflowResult,
    deadline: Instant,
    max_runtime_seconds: u64,
    cancel: &CancellationToken,
) -> Result<(), String> {
    let workflow_timeout = || format!("workflow exceeded {max_runtime_seconds} seconds");
    for (index, action) in actions.into_iter().enumerate() {
        let started = Instant::now();
        if cancel.is_cancelled() {
            let kind = action.kind().to_string();
            let error = "workflow cancelled".to_string();
            push_failure(result, index, &kind, None, error.clone(), started.elapsed());
            return Err(error);
        }
        let remaining = deadline.saturating_duration_since(started);
        if remaining.is_zero() {
            return Err(workflow_timeout());
        }
        let kind = action.kind().to_string();
        if let Action::Delay { milliseconds } = &action {
            let delay = Duration::from_millis(*milliseconds);
            if delay > remaining {
                tokio::time::sleep(remaining).await;
                let error = workflow_timeout();
                push_failure(result, index, &kind, None, error.clone(), started.elapsed());
                return Err(error);
            }
            tokio::select! {
                _ = tokio::time::sleep(delay) => {}
                _ = cancel.cancelled() => {
                    let error = "workflow cancelled".to_string();
                    push_failure(result, index, &kind, None, error.clone(), started.elapsed());
                    return Err(error);
                }
            }
            result.actions.push(ActionResult {
                index,
                kind,
                tool: None,
                success: true,
                exit_code: None,
                stdout: String::new(),
                stderr: String::new(),
                output: None,
                error: None,
                elapsed_ms: started.elapsed().as_millis().min(u64::MAX as u128) as u64,
            });
            continue;
        }

        let (tool, input, action_timeout, check_exit) =
            match build_invocation(&action, root, sandbox) {
                Ok(invocation) => invocation,
                Err(error) => {
                    let elapsed = started.elapsed();
                    push_failure(result, index, &kind, None, error.clone(), elapsed);
                    return Err(format!("actions[{index}] failed: {error}"));
                }
            };
        let effective_timeout = match action_timeout {
            Some(seconds) if Duration::from_secs(seconds) < remaining => (
                Duration::from_secs(seconds),
                format!("action timed out after {seconds} seconds"),
            ),
            _ => (remaining, workflow_timeout()),
        };
        let call_id = format!("{run_id}:{index}");
        let outcome = {
            let future = runner.execute_workflow_tool(
                session_id,
                run_id,
                &call_id,
                &tool,
                input,
                cancel.clone(),
            );
            tokio::pin!(future);
            let outcome = tokio::select! {
                outcome = future.as_mut() => Some(outcome),
                _ = tokio::time::sleep(effective_timeout.0) => None,
            };
            match outcome {
                Some(outcome) => outcome,
                None => {
                    let error = effective_timeout.1;
                    cancel.cancel();
                    // Deja que la herramienta observe la cancelación y termine su proceso antes de soltar el future.
                    let _ = timeout(Duration::from_secs(2), future.as_mut()).await;
                    push_failure(
                        result,
                        index,
                        &kind,
                        Some(&tool),
                        error.clone(),
                        started.elapsed(),
                    );
                    return Err(format!("actions[{index}] failed: {error}"));
                }
            }
        };
        let elapsed = started.elapsed();
        let (success, exit_code, stdout, stderr, output, error) = match outcome {
            Ok(run) => classify_tool_run(run, check_exit),
            Err(error) => (
                false,
                None,
                String::new(),
                String::new(),
                None,
                Some(format!("engine error: {error}")),
            ),
        };
        let limit = sandbox.config().max_output_bytes;
        let stdout = truncate_text(&stdout, limit);
        let stderr = truncate_text(&stderr, limit);
        let error = error.map(|message| truncate_text(&message, limit));
        let output = output.map(|mut value| {
            cap_output(&mut value, limit);
            value
        });
        let action_result = ActionResult {
            index,
            kind: kind.clone(),
            tool: Some(tool),
            success,
            exit_code,
            stdout,
            stderr,
            output,
            error: error.clone(),
            elapsed_ms: elapsed.as_millis().min(u64::MAX as u128) as u64,
        };
        result.actions.push(action_result);
        if !success {
            let message = error.unwrap_or_else(|| "action failed".to_string());
            return Err(format!("actions[{index}] failed: {message}"));
        }
    }
    Ok(())
}

pub(crate) fn build_invocation(
    action: &Action,
    root: &Path,
    sandbox: &Sandbox,
) -> Result<(String, Value, Option<u64>, bool), String> {
    match action {
        Action::WriteFile {
            path,
            content,
            create_parents,
        } => {
            let target = sandbox.resolve_write(path).map_err(|e| e.to_string())?;
            if !*create_parents {
                let parent_exists = target.parent().is_some_and(Path::exists);
                if !parent_exists {
                    return Err(format!(
                        "parent directory does not exist for {} (create_parents=false)",
                        path.display()
                    ));
                }
            }
            Ok((
                "write".to_string(),
                json!({
                    "path": target.to_string_lossy(),
                    "content": content,
                }),
                None,
                false,
            ))
        }
        Action::CopyFile { from, to } => {
            let source = sandbox.resolve(from).map_err(|e| e.to_string())?;
            let destination = sandbox.resolve_write(to).map_err(|e| e.to_string())?;
            let args = vec![
                "--".to_string(),
                source.to_string_lossy().into_owned(),
                destination.to_string_lossy().into_owned(),
            ];
            let wrapped = sandbox
                .wrap_program("cp", &args, Path::new("."))
                .map_err(|e| e.to_string())?;
            Ok((
                "shell".to_string(),
                json!({
                    "command": wrapped.command,
                    "workdir": root.to_string_lossy(),
                }),
                None,
                true,
            ))
        }
        Action::Process {
            program,
            args,
            cwd,
            timeout_seconds,
        } => {
            let wrapped = sandbox
                .wrap_program(program, args, cwd)
                .map_err(|e| match e {
                    aflyx_sandbox::SandboxError::Workspace(_) => {
                        format!("process cwd is not a directory: {}", cwd.display())
                    }
                    other => other.to_string(),
                })?;
            Ok((
                "shell".to_string(),
                json!({
                    "command": wrapped.command,
                    "workdir": root.to_string_lossy(),
                }),
                *timeout_seconds,
                true,
            ))
        }
        Action::TermuxApi { command, args } => {
            if !sandbox.config().allows_termux_command(command) {
                return Err(format!(
                    "Termux:API command {command:?} is not explicitly allowlisted in .aflyx/policy.json"
                ));
            }
            let wrapped = sandbox
                .wrap_program(command, args, Path::new("."))
                .map_err(|e| e.to_string())?;
            Ok((
                "shell".to_string(),
                json!({
                    "command": wrapped.command,
                    "workdir": root.to_string_lossy(),
                }),
                None,
                true,
            ))
        }
        Action::Tool { tool, input } => {
            let mut tool_input = if input.is_null() {
                json!({})
            } else {
                input.clone()
            };
            if tool == "shell" {
                // When the project has a `.aflyx/policy.json`, the shell tool itself wraps
                // the command with the fail-closed sandbox; avoid double wrapping.
                let policy_active =
                    std::fs::symlink_metadata(root.join(".aflyx").join("policy.json")).is_ok();
                if !policy_active {
                    if let Some(command) = tool_input.get("command").and_then(Value::as_str) {
                        let wrapped = sandbox.wrap_shell(command).map_err(|e| e.to_string())?;
                        tool_input["command"] = Value::String(wrapped.command);
                    }
                }
                if let Some(workdir) = tool_input.get("workdir").and_then(Value::as_str) {
                    let resolved = if Path::new(workdir).is_absolute() {
                        aflyx_sandbox::resolve_inside_root(root, Path::new(workdir), true)
                    } else {
                        sandbox.resolve(Path::new(workdir))
                    }
                    .map_err(|e| e.to_string())?;
                    tool_input["workdir"] = Value::String(resolved.to_string_lossy().into_owned());
                }
            } else if tool == "write" {
                if let Some(path) = tool_input.get("path").and_then(Value::as_str) {
                    let resolved = if Path::new(path).is_absolute() {
                        aflyx_sandbox::resolve_inside_root(root, Path::new(path), false)
                    } else {
                        sandbox.resolve_write(Path::new(path))
                    }
                    .map_err(|e| e.to_string())?;
                    tool_input["path"] = Value::String(resolved.to_string_lossy().into_owned());
                }
            }
            Ok((tool.clone(), tool_input, None, tool == "shell"))
        }
        Action::Delay { .. } => Err("delay is handled by the executor".to_string()),
        _ => Err(format!(
            "action kind {:?} is handled by the workflow graph engine",
            action.kind()
        )),
    }
}

impl Engine {
    /// Reanuda un run suspendido en una aprobación ya decidida, usando el checkpoint
    /// guardado y la misma revisión (la API valida la decisión antes de llamar aquí).
    pub(crate) async fn resume_workflow_checkpoint(
        &self,
        checkpoint: &aflyx_orchestration::runs::Checkpoint,
    ) -> Result<WorkflowResult, String> {
        self.execute_workflow_graph_native(
            &checkpoint.workflow_id,
            &checkpoint.run_id,
            checkpoint.session_id.as_deref(),
            &checkpoint.directory,
            Some(checkpoint),
        )
        .await
    }
}

pub(crate) fn classify_tool_run(
    run: ToolRun,
    check_exit: bool,
) -> (
    bool,
    Option<i32>,
    String,
    String,
    Option<Value>,
    Option<String>,
) {
    match run {
        ToolRun::Ok { content, metadata } => {
            let stdout = content
                .iter()
                .filter_map(|c| match c {
                    ToolContent::Text { text } => Some(text.as_str()),
                    _ => None,
                })
                .collect::<Vec<_>>()
                .join("\n");
            let exit_code = metadata
                .as_ref()
                .and_then(|m| m.get("exit"))
                .and_then(Value::as_i64)
                .and_then(|v| i32::try_from(v).ok());
            let output = serde_json::to_value(&content).ok().map(|content_json| {
                if let Some(metadata) = metadata {
                    json!({"content": content_json, "metadata": metadata})
                } else {
                    content_json
                }
            });
            let failed_exit = check_exit && exit_code.is_some_and(|code| code != 0);
            if failed_exit {
                let error = format!("command exited with status {}", exit_code.unwrap_or(-1));
                (false, exit_code, stdout, String::new(), output, Some(error))
            } else {
                (true, exit_code, stdout, String::new(), output, None)
            }
        }
        ToolRun::Failed { error, metadata } => {
            let metadata_json = metadata.and_then(|m| serde_json::to_value(m).ok());
            (
                false,
                None,
                String::new(),
                String::new(),
                metadata_json,
                Some(error.message),
            )
        }
        ToolRun::Declined { question } => (
            false,
            None,
            String::new(),
            String::new(),
            None,
            Some(question.unwrap_or_else(|| {
                "permission denied: workflow runs unattended and no allow rule matched".to_string()
            })),
        ),
        ToolRun::Interrupted => (
            false,
            None,
            String::new(),
            String::new(),
            None,
            Some("tool execution interrupted".to_string()),
        ),
        ToolRun::Defect(message) => (
            false,
            None,
            String::new(),
            String::new(),
            None,
            Some(format!("tool defect: {message}")),
        ),
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn termux_api_actions_require_an_exact_workspace_allowlist() {
        let directory = tempfile::tempdir().unwrap();
        let sandbox = Sandbox::for_workspace(directory.path()).unwrap();
        let action = Action::TermuxApi {
            command: "termux-toast".to_string(),
            args: vec!["hello".to_string()],
        };
        assert!(build_invocation(&action, directory.path(), &sandbox).is_err());
    }
}
