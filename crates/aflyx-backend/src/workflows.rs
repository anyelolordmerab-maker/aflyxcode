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

        let mut result = WorkflowResult {
            run_id: run_id.to_string(),
            success: false,
            actions: Vec::new(),
            error: None,
            session_id: Some(session_id.clone()),
        };
        let deadline = Instant::now() + Duration::from_secs(spec.max_runtime_seconds);
        let actions = spec.actions.clone();
        let cancel = CancellationToken::new();
        if let Err(error) = run_actions(
            &runner,
            &session_id,
            run_id,
            &root,
            actions,
            &mut result,
            deadline,
            spec.max_runtime_seconds,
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

    async fn resolve_workflow_session(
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
    std::fs::canonicalize(path)
        .map_err(|e| format!("cannot canonicalize workspace {directory}: {e}"))
}

/// Resuelve una ruta relativa validada dentro del workspace recorriendo cada
/// componente y siguiendo enlaces simbólicos existentes. Rechaza enlaces rotos,
/// escapes y ancestros fuera del workspace; las hojas inexistentes se añaden
/// sobre el ancestro canónico más cercano.
fn workspace_path(root: &Path, relative: &Path) -> Result<PathBuf, String> {
    if relative.is_absolute()
        || relative.components().any(|c| {
            matches!(
                c,
                std::path::Component::ParentDir | std::path::Component::RootDir
            )
        })
    {
        return Err(format!("path escapes workspace: {}", relative.display()));
    }
    let root = std::fs::canonicalize(root)
        .map_err(|e| format!("cannot canonicalize workspace {}: {e}", root.display()))?;
    let mut resolved = root.clone();
    let components: Vec<_> = relative
        .components()
        .filter_map(|component| match component {
            std::path::Component::Normal(part) => Some(part.to_os_string()),
            std::path::Component::CurDir => None,
            _ => Some(std::ffi::OsString::new()),
        })
        .collect();
    for (index, name) in components.into_iter().enumerate() {
        if name.is_empty() {
            return Err(format!("path escapes workspace: {}", relative.display()));
        }
        let candidate = resolved.join(&name);
        match std::fs::symlink_metadata(&candidate) {
            Ok(metadata) => {
                if metadata.file_type().is_symlink() {
                    let canonical = std::fs::canonicalize(&candidate).map_err(|_| {
                        format!("path contains a broken symlink: {}", relative.display())
                    })?;
                    if !canonical.starts_with(&root) {
                        return Err(format!("path escapes workspace: {}", relative.display()));
                    }
                    resolved = canonical;
                } else {
                    resolved = candidate;
                }
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                // El resto de componentes tampoco existe: se construye bajo este ancestro.
                let mut rest = PathBuf::from(&name);
                for remaining in components_after(relative, index + 1) {
                    rest.push(remaining);
                }
                resolved.push(rest);
                break;
            }
            Err(error) => {
                return Err(format!(
                    "cannot inspect workspace path {}: {error}",
                    relative.display()
                ));
            }
        }
    }
    if !resolved.starts_with(&root) {
        return Err(format!("path escapes workspace: {}", relative.display()));
    }
    Ok(resolved)
}

fn components_after(relative: &Path, skip: usize) -> Vec<std::ffi::OsString> {
    relative
        .components()
        .filter_map(|component| match component {
            std::path::Component::Normal(part) => Some(part.to_os_string()),
            std::path::Component::CurDir => None,
            _ => Some(std::ffi::OsString::new()),
        })
        .skip(skip)
        .collect()
}

fn shell_quote(value: &str) -> String {
    if !value.is_empty()
        && value.bytes().all(|b| {
            b.is_ascii_alphanumeric()
                || matches!(
                    b,
                    b'_' | b'-' | b'.' | b'/' | b':' | b'@' | b'%' | b'+' | b'=' | b','
                )
        })
    {
        return value.to_string();
    }
    format!("'{}'", value.replace('\'', "'\\''"))
}

fn shell_command(program: &str, args: &[String]) -> String {
    let mut command = format!("exec {}", shell_quote(program));
    for arg in args {
        command.push(' ');
        command.push_str(&shell_quote(arg));
    }
    command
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
    actions: Vec<Action>,
    result: &mut WorkflowResult,
    deadline: Instant,
    max_runtime_seconds: u64,
    cancel: &CancellationToken,
) -> Result<(), String> {
    let workflow_timeout = || format!("workflow exceeded {max_runtime_seconds} seconds");
    for (index, action) in actions.into_iter().enumerate() {
        let started = Instant::now();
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
            tokio::time::sleep(delay).await;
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

        let (tool, input, action_timeout, check_exit) = match build_invocation(&action, root) {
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

fn build_invocation(
    action: &Action,
    root: &Path,
) -> Result<(String, Value, Option<u64>, bool), String> {
    match action {
        Action::WriteFile {
            path,
            content,
            create_parents,
        } => {
            let target = workspace_path(root, path)?;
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
            let source = workspace_path(root, from)?;
            let destination = workspace_path(root, to)?;
            let command = format!(
                "exec cp -- {} {}",
                shell_quote(&source.to_string_lossy()),
                shell_quote(&destination.to_string_lossy())
            );
            Ok((
                "shell".to_string(),
                json!({
                    "command": command,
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
            let workdir = workspace_path(root, cwd)?;
            if !workdir.is_dir() {
                return Err(format!("process cwd is not a directory: {}", cwd.display()));
            }
            Ok((
                "shell".to_string(),
                json!({
                    "command": shell_command(program, args),
                    "workdir": workdir.to_string_lossy(),
                }),
                *timeout_seconds,
                true,
            ))
        }
        Action::TermuxApi { command, args } => Ok((
            "shell".to_string(),
            json!({
                "command": shell_command(command, args),
                "workdir": root.to_string_lossy(),
            }),
            None,
            true,
        )),
        Action::Tool { tool, input } => Ok((
            tool.clone(),
            if input.is_null() {
                json!({})
            } else {
                input.clone()
            },
            None,
            tool == "shell",
        )),
        Action::Delay { .. } => Err("delay is handled by the executor".to_string()),
    }
}

fn classify_tool_run(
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
