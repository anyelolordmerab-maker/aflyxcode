//! Motor de ejecución 2.0: DAG tipado, puertos, parallel/join, condition/switch,
//! loops acotados, subflujos, reintentos/backoff, timeouts, aprobaciones con
//! checkpoint reanudable, acciones reales, secretos por referencia y redacción.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use aflyx_core::runner::Engine as CoreEngine;
use aflyx_orchestration::expr;
use aflyx_orchestration::graph::{ErrorPolicy, GraphNode, NodeKind, WorkflowGraph};
use aflyx_orchestration::runs::{self, Approval};
use aflyx_orchestration::secrets::{self, SecretRef};
use aflyx_orchestration::spec::{Action, ActionResult, WorkflowResult, WorkflowSpec};
use aflyx_orchestration::{memory, tasks, vector, workflows};
use aflyx_sandbox::Sandbox;
use serde_json::{Map, Value, json};
use tokio::time::timeout;
use tokio_util::sync::CancellationToken;

use crate::embeddings;
use crate::engine::Engine;

use super::workflows::{build_invocation, classify_tool_run, truncate_text};

#[derive(Debug)]
enum GErr {
    Failed(String),
    Suspended(Approval),
}

type GResult<T> = Result<T, GErr>;

struct GraphState {
    json: Value,
    nodes: BTreeMap<String, Value>,
}

struct NodeOutput {
    output: Value,
    ports: Vec<Option<String>>,
}

struct Finished {
    output: Value,
    actions: Vec<ActionResult>,
    output_nodes: Vec<(String, Value)>,
}

fn gerr(message: impl Into<String>) -> GErr {
    GErr::Failed(message.into())
}

fn redact(text: &str, secret_values: &BTreeMap<String, Value>) -> String {
    secrets::redact_secrets(&secrets::redact_patterns(text), secret_values)
}

/// Redact every string in a structured tool result (outputs can carry the
/// command text in nested fields, not only in `stdout`/`stderr`).
fn redact_value(value: &mut Value, secret_values: &BTreeMap<String, Value>) {
    match value {
        Value::String(text) => *text = redact(text, secret_values),
        Value::Array(items) => {
            for item in items {
                redact_value(item, secret_values);
            }
        }
        Value::Object(map) => {
            for item in map.values_mut() {
                redact_value(item, secret_values);
            }
        }
        Value::Null | Value::Bool(_) | Value::Number(_) => {}
    }
}

fn truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(value) => *value,
        Value::Number(number) => number.as_f64().is_some_and(|n| n != 0.0),
        Value::String(value) => !value.is_empty(),
        Value::Array(items) => !items.is_empty(),
        Value::Object(map) => !map.is_empty(),
    }
}

/// Limpia el registro de cancelación al salir del run, incluso con errores.
struct WorkflowCancelGuard<'a> {
    engine: &'a Engine,
    run_id: String,
}

impl Drop for WorkflowCancelGuard<'_> {
    fn drop(&mut self) {
        self.engine.clear_workflow_cancel(&self.run_id);
    }
}

impl Engine {
    /// Token de cancelación de un run, registrado para que la API lo pueda señalar.
    pub(crate) fn workflow_cancel_token(&self, run_id: &str) -> CancellationToken {
        self.app
            .workflow_cancels
            .lock()
            .entry(run_id.to_string())
            .or_default()
            .clone()
    }

    /// Libera el registro de cancelación de un run terminado.
    pub(crate) fn clear_workflow_cancel(&self, run_id: &str) {
        self.app.workflow_cancels.lock().remove(run_id);
    }

    /// Punto de entrada del motor 2.0 (grafo explícito o acciones lineales nuevas).
    #[allow(clippy::too_many_arguments)]
    pub(crate) async fn execute_workflow_graph_native(
        &self,
        workflow_id: &str,
        run_id: &str,
        session_id: Option<&str>,
        directory: &str,
        resume: Option<&runs::Checkpoint>,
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
        let spec = WorkflowSpec::parse(&workflow.spec).map_err(|e| e.to_string())?;
        let (session_id, root) = self
            .resolve_workflow_session(session_id, directory, &spec)
            .await?;
        let sandbox = Sandbox::for_workspace(&root).map_err(|e| e.to_string())?;
        if sandbox.capabilities().degraded {
            self.app.bus.publish(
                "workflow.sandbox.degraded",
                json!({
                    "workflowId": workflow_id,
                    "runId": run_id,
                    "effective": sandbox.capabilities().effective.clone(),
                    "notes": sandbox.capabilities().notes.clone(),
                }),
                None,
            );
        }
        let effective_runtime = spec
            .max_runtime_seconds
            .min(sandbox.config().max_runtime_seconds);
        let secret_refs = spec.secrets.clone();
        let secret_root = root.clone();
        let secret_values = tokio::task::spawn_blocking(move || {
            secrets::resolve_secrets(&secret_refs, &secret_root)
        })
        .await
        .map_err(|error| error.to_string())??;
        let graph = match &spec.graph {
            Some(graph) => graph.clone(),
            None => WorkflowGraph::from_actions(&spec.actions)?,
        };
        let cancel = self.workflow_cancel_token(run_id);
        let _cancel_guard = WorkflowCancelGuard {
            engine: self,
            run_id: run_id.to_string(),
        };
        let runtime = GraphRuntime {
            engine: self,
            runner: &runner,
            session_id: &session_id,
            run_id,
            workflow_id,
            revision: workflow.revision,
            root: &root,
            sandbox: &sandbox,
            deadline: Instant::now() + Duration::from_secs(effective_runtime),
            max_runtime: effective_runtime,
            cancel: &cancel,
        };
        let mut state = GraphState {
            json: Value::Null,
            nodes: BTreeMap::new(),
        };
        let mut resume_after: Option<(String, BTreeMap<String, Vec<Value>>)> = None;
        if let Some(checkpoint) = resume {
            if checkpoint.workflow_id != workflow_id || checkpoint.revision != workflow.revision {
                return Err("checkpoint revision no longer matches workflow".into());
            }
            let saved = &checkpoint.context;
            state.json = saved.get("json").cloned().unwrap_or(Value::Null);
            state.nodes = saved
                .get("nodes")
                .and_then(Value::as_object)
                .map(|map| {
                    map.iter()
                        .map(|(k, v)| (k.clone(), v.clone()))
                        .collect::<BTreeMap<_, _>>()
                })
                .unwrap_or_default();
            let mut delivered: BTreeMap<String, Vec<Value>> = BTreeMap::new();
            if let Some(map) = saved.get("delivered").and_then(Value::as_object) {
                for (target, values) in map {
                    if let Some(items) = values.as_array() {
                        delivered.insert(target.clone(), items.clone());
                    }
                }
            }
            resume_after = Some((checkpoint.node_id.clone(), delivered));
        }
        let outcome = runtime
            .run_graph(
                &graph,
                state,
                String::new(),
                0,
                BTreeSet::from([workflow_id.to_string()]),
                &spec.vars,
                &secret_values,
                resume_after,
            )
            .await;
        match outcome {
            Ok(finished) => {
                let success = finished.actions.iter().all(|a| a.success);
                Ok(WorkflowResult {
                    run_id: run_id.to_string(),
                    success,
                    actions: finished.actions,
                    error: if success {
                        None
                    } else {
                        Some("one or more workflow nodes failed".into())
                    },
                    session_id: Some(session_id),
                })
            }
            Err(GErr::Suspended(_approval)) => Ok(WorkflowResult {
                run_id: run_id.to_string(),
                success: false,
                actions: Vec::new(),
                error: Some("waiting for approval".into()),
                session_id: Some(session_id),
            }),
            Err(GErr::Failed(error)) => Err(redact(&error, &secret_values)),
        }
    }
}

struct GraphRuntime<'a> {
    engine: &'a Engine,
    runner: &'a Arc<CoreEngine>,
    session_id: &'a str,
    run_id: &'a str,
    workflow_id: &'a str,
    revision: i64,
    root: &'a Path,
    sandbox: &'a Sandbox,
    deadline: Instant,
    max_runtime: u64,
    cancel: &'a CancellationToken,
}

impl GraphRuntime<'_> {
    fn emit(&self, kind: &str, data: Value) {
        self.engine.app.bus.publish(kind, data, None);
    }

    fn remaining(&self) -> Result<Duration, GErr> {
        if self.cancel.is_cancelled() {
            return Err(gerr("workflow cancelled"));
        }
        let remaining = self.deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Err(gerr(format!(
                "workflow exceeded {} seconds",
                self.max_runtime
            )));
        }
        Ok(remaining)
    }

    fn expr_ctx(
        &self,
        json: &Value,
        nodes: &BTreeMap<String, Value>,
        vars: &BTreeMap<String, Value>,
        secret_values: &BTreeMap<String, Value>,
    ) -> Value {
        let nodes_value: Map<String, Value> = nodes
            .iter()
            .map(|(id, output)| (id.clone(), json!({ "json": output, "output": output })))
            .collect();
        json!({
            "json": json,
            "nodes": nodes_value,
            "vars": vars,
            "secrets": secret_values,
            "workflow": {
                "id": self.workflow_id,
                "revision": self.revision,
                "runId": self.run_id,
                "directory": self.root.to_string_lossy(),
            },
            "env": {
                "workflowId": self.workflow_id,
                "runId": self.run_id,
                "revision": self.revision,
                "directory": self.root.to_string_lossy(),
            },
        })
    }

    #[allow(clippy::too_many_arguments)]
    async fn run_graph(
        &self,
        graph: &WorkflowGraph,
        mut state: GraphState,
        prefix: String,
        depth: usize,
        stack: BTreeSet<String>,
        vars: &BTreeMap<String, Value>,
        secret_values: &BTreeMap<String, Value>,
        resume: Option<(String, BTreeMap<String, Vec<Value>>)>,
    ) -> GResult<Finished> {
        let order = graph.topological_order().map_err(|e| gerr(e.to_string()))?;
        let mut delivered: BTreeMap<String, Vec<Value>> = BTreeMap::new();
        let mut start_index = 0usize;
        let resumed = resume.is_some();
        if let Some((after_node, delivered_saved)) = resume {
            let Some(position) = order.iter().position(|id| *id == after_node) else {
                return Err(gerr("checkpoint node is not in workflow graph"));
            };
            delivered = delivered_saved;
            start_index = position + 1;
            // El nodo de aprobación ya fue autorizado: su salida es el input guardado y
            // se propaga por el puerto por defecto antes de reanudar los nodos posteriores.
            let output = state.json.clone();
            if let Some(node) = graph.node(&after_node) {
                for target in graph.targets(&node.id, None) {
                    delivered
                        .entry(target.to_string())
                        .or_default()
                        .push(output.clone());
                }
            }
            let _ = runs::finish_node_run(
                &self.engine.app.db,
                self.run_id,
                &after_node,
                "succeeded",
                Some(&output),
                None,
            );
        }
        let mut actions = Vec::new();
        let mut had_error = false;
        let mut last_output = state.json.clone();
        for (index, node_id) in order.iter().enumerate() {
            if index < start_index {
                continue;
            }
            self.remaining()?;
            let node = graph
                .node(node_id)
                .ok_or_else(|| gerr("graph node missing"))?;
            let incoming_count = graph.edges.iter().filter(|edge| edge.to == node.id).count();
            let incoming = delivered.remove(&node.id).unwrap_or_default();
            let active = if index == 0 && !resumed {
                true
            } else if node.kind == NodeKind::Join {
                let mode = node
                    .config
                    .get("mode")
                    .and_then(Value::as_str)
                    .unwrap_or("all");
                match mode {
                    "any" => !incoming.is_empty(),
                    "n_of" => {
                        let count = node
                            .config
                            .get("count")
                            .and_then(Value::as_u64)
                            .unwrap_or(1) as usize;
                        incoming.len() >= count
                    }
                    _ => !incoming.is_empty() && incoming.len() >= incoming_count,
                }
            } else {
                !incoming.is_empty()
            };
            let node_path = if prefix.is_empty() {
                node.id.clone()
            } else {
                format!("{prefix}/{}", node.id)
            };
            let input = match incoming.len() {
                0 => state.json.clone(),
                1 => incoming[0].clone(),
                _ => Value::Array(incoming),
            };
            if !active {
                let id = runs::begin_node_run(
                    &self.engine.app.db,
                    self.run_id,
                    self.workflow_id,
                    &node.id,
                    &node_path,
                    node.kind.as_str(),
                    1,
                    None,
                )
                .map_err(|e| gerr(e.to_string()))?;
                let _ = id;
                runs::finish_node_run(
                    &self.engine.app.db,
                    self.run_id,
                    &node_path,
                    "skipped",
                    None,
                    None,
                )
                .map_err(|e| gerr(e.to_string()))?;
                self.emit(
                    "workflow.node.skipped",
                    json!({
                        "runId": self.run_id,
                        "workflowId": self.workflow_id,
                        "nodeId": node.id,
                        "nodePath": node_path,
                        "status": "skipped",
                    }),
                );
                continue;
            }
            state.json = input.clone();
            let mut attempt = 1u32;
            let mut attempt_error = String::new();
            let mut final_output: Option<NodeOutput> = None;
            while attempt <= node.retry.max_attempts {
                self.remaining()?;
                let delay_ms = node.retry.delay_for_attempt(attempt);
                if delay_ms > 0 {
                    let delay = Duration::from_millis(delay_ms);
                    if delay > self.remaining()? {
                        return Err(gerr("retry backoff exceeds workflow deadline"));
                    }
                    tokio::time::sleep(delay).await;
                }
                runs::begin_node_run(
                    &self.engine.app.db,
                    self.run_id,
                    self.workflow_id,
                    &node.id,
                    &node_path,
                    node.kind.as_str(),
                    attempt,
                    Some(&input),
                )
                .map_err(|e| gerr(e.to_string()))?;
                self.emit(
                    "workflow.node.started",
                    json!({
                        "runId": self.run_id,
                        "workflowId": self.workflow_id,
                        "nodeId": node.id,
                        "nodePath": node_path,
                        "nodeKind": node.kind.as_str(),
                        "attempt": attempt,
                        "status": "running",
                    }),
                );
                let timeout_ms = node.timeout_ms.map(|ms| ms.min(self.max_runtime * 1000));
                let future = Box::pin(self.execute_node(
                    node,
                    input.clone(),
                    &state.nodes,
                    &node_path,
                    depth,
                    &stack,
                    vars,
                    secret_values,
                ));
                let outcome = match timeout_ms {
                    Some(ms) => match timeout(Duration::from_millis(ms), future).await {
                        Ok(result) => result,
                        Err(_) => Err(gerr(format!("node {} timed out after {ms} ms", node.id))),
                    },
                    None => future.await,
                };
                match outcome {
                    Ok(NodeOutput { output, ports }) => {
                        runs::finish_node_run(
                            &self.engine.app.db,
                            self.run_id,
                            &node_path,
                            "succeeded",
                            Some(&output),
                            None,
                        )
                        .map_err(|e| gerr(e.to_string()))?;
                        self.emit(
                            "workflow.node.succeeded",
                            json!({
                                "runId": self.run_id,
                                "workflowId": self.workflow_id,
                                "nodeId": node.id,
                                "nodePath": node_path,
                                "attempt": attempt,
                                "status": "succeeded",
                            }),
                        );
                        final_output = Some(NodeOutput { output, ports });
                        break;
                    }
                    Err(GErr::Suspended(approval)) => {
                        runs::finish_node_run(
                            &self.engine.app.db,
                            self.run_id,
                            &node_path,
                            "waiting_approval",
                            None,
                            None,
                        )
                        .map_err(|e| gerr(e.to_string()))?;
                        let delivered_value: Map<String, Value> = delivered
                            .iter()
                            .map(|(k, v)| (k.clone(), Value::Array(v.clone())))
                            .collect();
                        let nodes_value: Map<String, Value> =
                            state.nodes.clone().into_iter().collect();
                        let checkpoint = runs::Checkpoint {
                            run_id: self.run_id.to_string(),
                            workflow_id: self.workflow_id.to_string(),
                            revision: self.revision,
                            node_id: node.id.clone(),
                            node_path: node_path.clone(),
                            context: json!({
                                "json": state.json,
                                "nodes": nodes_value,
                                "delivered": delivered_value,
                            }),
                            session_id: Some(self.session_id.to_string()),
                            directory: self.root.to_string_lossy().into_owned(),
                            created_at: 0,
                            updated_at: 0,
                        };
                        runs::save_checkpoint(&self.engine.app.db, &checkpoint)
                            .map_err(|e| gerr(e.to_string()))?;
                        self.emit(
                            "workflow.node.waiting_approval",
                            json!({
                                "runId": self.run_id,
                                "workflowId": self.workflow_id,
                                "nodeId": node.id,
                                "nodePath": node_path,
                                "attempt": attempt,
                                "status": "waiting_approval",
                                "approvalId": approval.id,
                            }),
                        );
                        return Err(GErr::Suspended(approval));
                    }
                    Err(GErr::Failed(error)) => {
                        attempt_error = redact(&error, secret_values);
                        runs::finish_node_run(
                            &self.engine.app.db,
                            self.run_id,
                            &node_path,
                            "failed",
                            None,
                            Some(&attempt_error),
                        )
                        .map_err(|e| gerr(e.to_string()))?;
                        self.emit(
                            "workflow.node.failed",
                            json!({
                                "runId": self.run_id,
                                "workflowId": self.workflow_id,
                                "nodeId": node.id,
                                "nodePath": node_path,
                                "attempt": attempt,
                                "maxAttempts": node.retry.max_attempts,
                                "status": "failed",
                                "error": attempt_error,
                            }),
                        );
                        attempt += 1;
                    }
                }
            }
            let node_output = match final_output {
                Some(output) => output,
                None if node.on_error == ErrorPolicy::Continue => {
                    had_error = true;
                    actions.push(ActionResult {
                        index: actions.len(),
                        kind: format!("node:{}", node.kind.as_str()),
                        tool: None,
                        success: false,
                        exit_code: None,
                        stdout: String::new(),
                        stderr: String::new(),
                        output: Some(json!({ "error": attempt_error })),
                        error: Some(attempt_error.clone()),
                        elapsed_ms: 0,
                    });
                    NodeOutput {
                        output: json!({ "error": attempt_error }),
                        ports: vec![None],
                    }
                }
                None => {
                    return Err(gerr(format!(
                        "node {} failed after {} attempt(s): {}",
                        node.id, node.retry.max_attempts, attempt_error
                    )));
                }
            };
            last_output = node_output.output.clone();
            state.json = node_output.output.clone();
            state
                .nodes
                .insert(node.id.clone(), node_output.output.clone());
            for port in &node_output.ports {
                for target in graph.targets(&node.id, port.as_deref()) {
                    delivered
                        .entry(target.to_string())
                        .or_default()
                        .push(node_output.output.clone());
                }
            }
            if node.kind == NodeKind::Action {
                actions.push(ActionResult {
                    index: actions.len(),
                    kind: "action".into(),
                    tool: None,
                    success: true,
                    exit_code: None,
                    stdout: String::new(),
                    stderr: String::new(),
                    output: Some(node_output.output),
                    error: None,
                    elapsed_ms: 0,
                });
            }
        }
        let _ = had_error;
        let _ = (graph, vars);
        for (index, action) in actions.iter_mut().enumerate() {
            action.index = index;
        }
        Ok(Finished {
            output: last_output,
            actions,
            output_nodes: state.nodes.into_iter().collect(),
        })
    }

    #[allow(clippy::too_many_arguments)]
    async fn execute_node(
        &self,
        node: &GraphNode,
        input: Value,
        nodes: &BTreeMap<String, Value>,
        node_path: &str,
        depth: usize,
        stack: &BTreeSet<String>,
        vars: &BTreeMap<String, Value>,
        secret_values: &BTreeMap<String, Value>,
    ) -> GResult<NodeOutput> {
        let expr_ctx = self.expr_ctx(&input, nodes, vars, secret_values);
        let default_port = vec![None];
        match node.kind {
            NodeKind::Action => {
                let action_value = node
                    .config
                    .get("action")
                    .cloned()
                    .ok_or_else(|| gerr("action node lacks config.action"))?;
                let action: Action =
                    serde_json::from_value(action_value).map_err(|e| gerr(e.to_string()))?;
                let output = self
                    .execute_action(&action, &expr_ctx, vars, secret_values)
                    .await?;
                Ok(NodeOutput {
                    output,
                    ports: default_port,
                })
            }
            NodeKind::Condition => {
                let when = node
                    .config
                    .get("when")
                    .and_then(Value::as_str)
                    .ok_or_else(|| gerr("condition node lacks config.when"))?;
                let value = expr::evaluate(when, &expr_ctx).map_err(|e| gerr(e.to_string()))?;
                let result = truthy(&value);
                Ok(NodeOutput {
                    output: json!(result),
                    ports: vec![Some(if result { "true" } else { "false" }.to_string())],
                })
            }
            NodeKind::Switch => {
                let cases = node
                    .config
                    .get("cases")
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default();
                let mut chosen: Option<String> = None;
                for case in cases {
                    let when = case.get("when").and_then(Value::as_str).unwrap_or("");
                    let port = case.get("port").and_then(Value::as_str).unwrap_or("");
                    let value = expr::evaluate(when, &expr_ctx).map_err(|e| gerr(e.to_string()))?;
                    if truthy(&value) {
                        chosen = Some(port.to_string());
                        break;
                    }
                }
                if chosen.is_none() {
                    chosen = node
                        .config
                        .get("defaultPort")
                        .and_then(Value::as_str)
                        .map(str::to_string);
                }
                Ok(NodeOutput {
                    output: input,
                    ports: chosen.map(|port| vec![Some(port)]).unwrap_or_default(),
                })
            }
            NodeKind::Parallel => Ok(NodeOutput {
                output: input,
                ports: vec![None],
            }),
            NodeKind::Join => Ok(NodeOutput {
                output: input,
                ports: vec![None],
            }),
            NodeKind::ForEach => {
                let items_expr = node
                    .config
                    .get("items")
                    .and_then(Value::as_str)
                    .ok_or_else(|| gerr("for_each lacks config.items"))?;
                let max_iterations = node
                    .config
                    .get("maxIterations")
                    .and_then(Value::as_u64)
                    .unwrap_or(50);
                let items =
                    expr::evaluate(items_expr, &expr_ctx).map_err(|e| gerr(e.to_string()))?;
                let items = items
                    .as_array()
                    .cloned()
                    .ok_or_else(|| gerr("for_each items expression must return an array"))?;
                if items.len() as u64 > max_iterations {
                    return Err(gerr(format!(
                        "for_each node {} has {} items, above maxIterations {}",
                        node.id,
                        items.len(),
                        max_iterations
                    )));
                }
                let body_value = node
                    .config
                    .get("body")
                    .cloned()
                    .ok_or_else(|| gerr("for_each lacks config.body"))?;
                let body: WorkflowGraph =
                    serde_json::from_value(body_value).map_err(|e| gerr(e.to_string()))?;
                if depth >= aflyx_orchestration::graph::MAX_GRAPH_DEPTH {
                    return Err(gerr("nested graphs exceed maximum depth"));
                }
                let mut outputs = Vec::new();
                let mut loop_nodes = nodes.clone();
                for (iteration, item) in items.into_iter().enumerate() {
                    let mut item_ctx = expr_ctx.clone();
                    item_ctx["item"] = item.clone();
                    item_ctx["json"] = item.clone();
                    let child = GraphState {
                        json: item,
                        nodes: loop_nodes.clone(),
                    };
                    let child_prefix = format!("{node_path}[{iteration}]");
                    let finished = Box::pin(self.run_graph(
                        &body,
                        child,
                        child_prefix,
                        depth + 1,
                        stack.clone(),
                        vars,
                        secret_values,
                        None,
                    ))
                    .await?;
                    for (id, value) in finished.output_nodes {
                        loop_nodes.insert(id, value);
                    }
                    outputs.push(finished.output);
                }
                Ok(NodeOutput {
                    output: Value::Array(outputs),
                    ports: default_port,
                })
            }
            NodeKind::While => {
                let when = node
                    .config
                    .get("when")
                    .and_then(Value::as_str)
                    .ok_or_else(|| gerr("while lacks config.when"))?;
                let max_iterations = node
                    .config
                    .get("maxIterations")
                    .and_then(Value::as_u64)
                    .unwrap_or(10);
                let body_value = node
                    .config
                    .get("body")
                    .cloned()
                    .ok_or_else(|| gerr("while lacks config.body"))?;
                let body: WorkflowGraph =
                    serde_json::from_value(body_value).map_err(|e| gerr(e.to_string()))?;
                if depth >= aflyx_orchestration::graph::MAX_GRAPH_DEPTH {
                    return Err(gerr("nested graphs exceed maximum depth"));
                }
                let mut loop_nodes = nodes.clone();
                let mut iterations = 0u64;
                let mut current = input;
                loop {
                    let loop_ctx = self.expr_ctx(&current, &loop_nodes, vars, secret_values);
                    let condition =
                        expr::evaluate(when, &loop_ctx).map_err(|e| gerr(e.to_string()))?;
                    if !truthy(&condition) {
                        break;
                    }
                    if iterations >= max_iterations {
                        return Err(gerr(format!(
                            "while node {} exceeded maxIterations {}",
                            node.id, max_iterations
                        )));
                    }
                    let child = GraphState {
                        json: current.clone(),
                        nodes: loop_nodes.clone(),
                    };
                    let child_prefix = format!("{node_path}[{iterations}]");
                    let finished = Box::pin(self.run_graph(
                        &body,
                        child,
                        child_prefix,
                        depth + 1,
                        stack.clone(),
                        vars,
                        secret_values,
                        None,
                    ))
                    .await?;
                    for (id, value) in finished.output_nodes {
                        loop_nodes.insert(id, value);
                    }
                    current = finished.output;
                    iterations += 1;
                }
                Ok(NodeOutput {
                    output: current,
                    ports: default_port,
                })
            }
            NodeKind::SubWorkflow => {
                let target_id = node
                    .config
                    .get("workflowId")
                    .and_then(Value::as_str)
                    .ok_or_else(|| gerr("sub_workflow lacks workflowId"))?;
                if target_id == self.workflow_id || stack.contains(target_id) {
                    return Err(gerr("sub_workflow cycle detected"));
                }
                if depth >= aflyx_orchestration::graph::MAX_GRAPH_DEPTH {
                    return Err(gerr("sub_workflow exceeds maximum depth"));
                }
                let target = workflows::get_workflow(&self.engine.app.db, target_id)
                    .map_err(|e| gerr(e.to_string()))?
                    .ok_or_else(|| gerr(format!("sub_workflow {target_id} not found")))?;
                if !target.approved || !target.enabled {
                    return Err(gerr(format!(
                        "sub_workflow {target_id} must be approved and enabled"
                    )));
                }
                let spec = WorkflowSpec::parse(&target.spec).map_err(|e| gerr(e.to_string()))?;
                let secret_refs = spec.secrets.clone();
                let secret_root = self.root.to_path_buf();
                let child_secrets = tokio::task::spawn_blocking(move || {
                    secrets::resolve_secrets(&secret_refs, &secret_root)
                })
                .await
                .map_err(|error| gerr(error.to_string()))?
                .map_err(gerr)?;
                let child_graph = match &spec.graph {
                    Some(graph) => graph.clone(),
                    None => WorkflowGraph::from_actions(&spec.actions)
                        .map_err(|e| gerr(e.to_string()))?,
                };
                let child_input = node
                    .config
                    .get("input")
                    .and_then(Value::as_str)
                    .map(|source| expr::evaluate(source, &expr_ctx))
                    .transpose()
                    .map_err(|e| gerr(e.to_string()))?
                    .unwrap_or(input);
                let mut child_stack = stack.clone();
                child_stack.insert(target_id.to_string());
                let finished = Box::pin(self.run_graph(
                    &child_graph,
                    GraphState {
                        json: child_input,
                        nodes: BTreeMap::new(),
                    },
                    node_path.to_string(),
                    depth + 1,
                    child_stack,
                    &spec.vars,
                    &child_secrets,
                    None,
                ))
                .await?;
                Ok(NodeOutput {
                    output: finished.output,
                    ports: default_port,
                })
            }
            NodeKind::Approval => {
                if depth > 0 || node_path != node.id {
                    return Err(gerr("approval node is only supported at top level"));
                }
                let message = node
                    .config
                    .get("message")
                    .and_then(Value::as_str)
                    .ok_or_else(|| gerr("approval lacks message"))?;
                let rendered =
                    expr::render_template(message, &expr_ctx).map_err(|e| gerr(e.to_string()))?;
                let risk = node
                    .config
                    .get("risk")
                    .and_then(Value::as_str)
                    .unwrap_or("normal");
                let approval = runs::request_approval(
                    &self.engine.app.db,
                    self.workflow_id,
                    self.run_id,
                    self.revision,
                    &node.id,
                    node_path,
                    &rendered,
                    risk,
                )
                .map_err(|e| gerr(e.to_string()))?;
                self.emit(
                    "workflow.approval.requested",
                    json!({
                        "runId": self.run_id,
                        "workflowId": self.workflow_id,
                        "nodeId": node.id,
                        "nodePath": node_path,
                        "approval": approval,
                    }),
                );
                Err(GErr::Suspended(approval))
            }
        }
    }

    async fn invoke_tool(
        &self,
        tool: &str,
        input: Value,
        timeout_seconds: Option<u64>,
        check_exit: bool,
        secret_values: &BTreeMap<String, Value>,
    ) -> GResult<(Value, Option<i32>, String, String)> {
        let remaining = self.remaining()?;
        let effective = match timeout_seconds {
            Some(seconds) if Duration::from_secs(seconds) < remaining => {
                Duration::from_secs(seconds)
            }
            _ => remaining,
        };
        let call_id = format!("{}:{}", self.run_id, aflyx_schema::id::ascending("call"));
        let future = self.runner.execute_workflow_tool(
            self.session_id,
            self.run_id,
            &call_id,
            tool,
            input,
            self.cancel.clone(),
        );
        let outcome = timeout(effective, future)
            .await
            .map_err(|_| {
                gerr(format!(
                    "action timed out after {} ms",
                    effective.as_millis()
                ))
            })?
            .map_err(|e| gerr(format!("engine error: {e}")))?;
        let (success, exit_code, stdout, stderr, output, error) =
            classify_tool_run(outcome, check_exit);
        let limit = self.sandbox.config().max_output_bytes;
        let stdout = truncate_text(&stdout, limit);
        let stderr = truncate_text(&stderr, limit);
        if !success {
            return Err(gerr(redact(
                error.as_deref().unwrap_or("tool reported failure"),
                secret_values,
            )));
        }
        let stdout = redact(&stdout, secret_values);
        let stderr = redact(&stderr, secret_values);
        let mut value = output.unwrap_or_else(|| json!({ "stdout": stdout, "stderr": stderr }));
        redact_value(&mut value, secret_values);
        Ok((value, exit_code, stdout, stderr))
    }

    async fn execute_action(
        &self,
        action: &Action,
        expr_ctx: &Value,
        vars: &BTreeMap<String, Value>,
        secret_values: &BTreeMap<String, Value>,
    ) -> GResult<Value> {
        let _ = vars;
        match action {
            Action::Delay { milliseconds } => {
                let delay = Duration::from_millis(*milliseconds);
                if delay > self.remaining()? {
                    return Err(gerr("delay exceeds workflow deadline"));
                }
                tokio::time::sleep(delay).await;
                Ok(Value::Null)
            }
            Action::MoveFile {
                from,
                to,
                overwrite,
            } => {
                let source = self
                    .sandbox
                    .resolve(from)
                    .map_err(|e| gerr(e.to_string()))?;
                let destination = self
                    .sandbox
                    .resolve_write(to)
                    .map_err(|e| gerr(e.to_string()))?;
                let meta = std::fs::symlink_metadata(&source).map_err(|e| gerr(e.to_string()))?;
                if meta.file_type().is_symlink() || !meta.is_file() {
                    return Err(gerr("move_file source must be a real file"));
                }
                if destination.exists() && !*overwrite {
                    return Err(gerr("move_file destination already exists"));
                }
                if let Some(parent) = destination.parent() {
                    std::fs::create_dir_all(parent).map_err(|e| gerr(e.to_string()))?;
                }
                std::fs::rename(&source, &destination).map_err(|e| gerr(e.to_string()))?;
                Ok(json!({ "from": from.to_string_lossy(), "to": to.to_string_lossy() }))
            }
            Action::DeleteFile { path, recursive } => {
                let target = self
                    .sandbox
                    .resolve(path)
                    .map_err(|e| gerr(e.to_string()))?;
                if aflyx_sandbox::is_protected_policy_path(&target) {
                    return Err(gerr("delete_file cannot remove protected policy paths"));
                }
                let meta = std::fs::symlink_metadata(&target).map_err(|e| gerr(e.to_string()))?;
                if meta.file_type().is_symlink() || meta.is_file() {
                    std::fs::remove_file(&target).map_err(|e| gerr(e.to_string()))?;
                } else if meta.is_dir() {
                    if *recursive {
                        std::fs::remove_dir_all(&target).map_err(|e| gerr(e.to_string()))?;
                    } else {
                        std::fs::remove_dir(&target).map_err(|e| gerr(e.to_string()))?;
                    }
                } else {
                    return Err(gerr("delete_file target type is unsupported"));
                }
                Ok(json!({ "deleted": path.to_string_lossy() }))
            }
            Action::Glob { pattern, limit } => {
                let limit = limit.unwrap_or(200).clamp(1, 1000) as usize;
                let mut matches = Vec::new();
                collect_glob(self.root, self.root, pattern, &mut matches, limit)?;
                matches.sort();
                Ok(Value::Array(
                    matches.into_iter().map(Value::String).collect(),
                ))
            }
            Action::Template { path, content } => {
                let rendered =
                    expr::render_template(content, expr_ctx).map_err(|e| gerr(e.to_string()))?;
                if rendered.len() > aflyx_orchestration::spec::MAX_WRITE_BYTES {
                    return Err(gerr("rendered template exceeds write limit"));
                }
                let rendered_path = expr::render_template(&path.to_string_lossy(), expr_ctx)
                    .map_err(|e| gerr(e.to_string()))?;
                let target = self
                    .sandbox
                    .resolve_write(std::path::Path::new(rendered_path.as_str()))
                    .map_err(|e| gerr(e.to_string()))?;
                if let Some(parent) = target.parent() {
                    std::fs::create_dir_all(parent).map_err(|e| gerr(e.to_string()))?;
                }
                std::fs::write(&target, &rendered).map_err(|e| gerr(e.to_string()))?;
                Ok(json!({ "path": path.to_string_lossy(), "bytes": rendered.len() }))
            }
            Action::Git { operation } => {
                use aflyx_orchestration::spec::GitOperation;
                let mut args: Vec<String> = Vec::new();
                match operation {
                    GitOperation::Status => args.push("status".into()),
                    GitOperation::Diff { path, staged } => {
                        args.push("diff".into());
                        if *staged {
                            args.push("--staged".into());
                        }
                        if let Some(path) = path {
                            args.push("--".into());
                            args.push(path.to_string_lossy().into_owned());
                        }
                    }
                    GitOperation::Commit {
                        message,
                        add_paths,
                        allow_empty,
                    } => {
                        for path in add_paths {
                            let wrapped = self
                                .sandbox
                                .wrap_program(
                                    "git",
                                    &[
                                        "add".into(),
                                        "--".into(),
                                        path.to_string_lossy().into_owned(),
                                    ],
                                    Path::new("."),
                                )
                                .map_err(|e| gerr(e.to_string()))?;
                            let (_, _, out, err) = self
                                .invoke_tool(
                                    "shell",
                                    json!({ "command": wrapped.command, "workdir": self.root.to_string_lossy() }),
                                    Some(self.max_runtime),
                                    true,
                                    secret_values,
                                )
                                .await?;
                            let _ = (out, err);
                        }
                        args.push("commit".into());
                        args.push("-m".into());
                        args.push(message.clone());
                        if *allow_empty {
                            args.push("--allow-empty".into());
                        }
                    }
                    GitOperation::Branch { name } => {
                        args.push("branch".into());
                        args.push(name.clone());
                    }
                    GitOperation::Checkout { branch, create } => {
                        args.push("checkout".into());
                        if *create {
                            args.push("-b".into());
                        }
                        args.push(branch.clone());
                    }
                    GitOperation::Log { limit } => {
                        args.push("log".into());
                        args.push("--oneline".into());
                        args.push("-n".into());
                        args.push(limit.to_string());
                    }
                }
                let wrapped = self
                    .sandbox
                    .wrap_program("git", &args, Path::new("."))
                    .map_err(|e| gerr(e.to_string()))?;
                let (output, _, _, _) = self
                    .invoke_tool(
                        "shell",
                        json!({ "command": wrapped.command, "workdir": self.root.to_string_lossy() }),
                        Some(self.max_runtime),
                        true,
                        secret_values,
                    )
                    .await?;
                Ok(output)
            }
            Action::HttpRequest {
                method,
                url,
                headers,
                body,
                credential,
                timeout_seconds,
            } => {
                let rendered = render_value_templates(
                    &json!({ "url": url, "headers": headers, "body": body }),
                    expr_ctx,
                )
                .map_err(|e| gerr(e.to_string()))?;
                let url = rendered["url"].as_str().unwrap_or("").to_string();
                let method = reqwest::Method::from_bytes(method.as_bytes())
                    .map_err(|e| gerr(e.to_string()))?;
                let client_timeout = Duration::from_secs(timeout_seconds.unwrap_or(20));
                let remaining_secs = self.remaining()?.as_secs().max(1);
                let client = reqwest::Client::builder()
                    .timeout(client_timeout.min(Duration::from_secs(remaining_secs)))
                    .build()
                    .map_err(|e| gerr(e.to_string()))?;
                let mut request = client.request(method, &url);
                if let Some(map) = rendered["headers"].as_object() {
                    for (name, value) in map {
                        if let Some(value) = value.as_str() {
                            request = request.header(name, value);
                        }
                    }
                }
                if let Some(name) = credential {
                    let token =
                        secret_values
                            .get(name)
                            .and_then(Value::as_str)
                            .ok_or_else(|| {
                                gerr(format!("credential {name} is not declared/resolved"))
                            })?;
                    request = request.bearer_auth(token);
                }
                if let Some(body) = rendered.get("body").filter(|value| !value.is_null()) {
                    request = request.json(body);
                }
                let response = request.send().await.map_err(|e| gerr(e.to_string()))?;
                let status = response.status().as_u16();
                if response.content_length().unwrap_or(0) > 2 * 1024 * 1024 {
                    return Err(gerr("http_request response exceeds 2 MiB"));
                }
                let text = response.text().await.map_err(|e| gerr(e.to_string()))?;
                let text = truncate_text(&redact(&text, secret_values), 1024 * 1024);
                let parsed =
                    serde_json::from_str::<Value>(&text).unwrap_or(Value::String(text.clone()));
                if !(200..300).contains(&status) {
                    return Err(gerr(format!("http_request returned HTTP {status}")));
                }
                Ok(json!({ "status": status, "body": parsed, "text": text }))
            }
            Action::AgentPrompt {
                prompt,
                session_id,
                mode,
            } => {
                let rendered =
                    expr::render_template(prompt, expr_ctx).map_err(|e| gerr(e.to_string()))?;
                let target = session_id.as_deref().unwrap_or(self.session_id);
                let delivery = if mode == "queue" {
                    aflyx_server::generated::SessionInboxDelivery::Queue
                } else {
                    aflyx_server::generated::SessionInboxDelivery::Steer
                };
                let body = aflyx_server::generated::SessionPromptBody {
                    id: None,
                    text: rendered,
                    files: None,
                    agents: None,
                    skills: None,
                    metadata: None,
                    delivery: Some(delivery),
                    resume: None,
                };
                let result = timeout(self.remaining()?, self.engine.prompt(target, body))
                    .await
                    .map_err(|_| gerr("agent_prompt timed out"))?
                    .map_err(|e| gerr(format!("agent_prompt failed: {e}")))?;
                Ok(json!({ "sessionId": target, "messageId": result.id, "delivery": mode }))
            }
            Action::Lsp { input } => {
                let rendered =
                    render_value_templates(input, expr_ctx).map_err(|e| gerr(e.to_string()))?;
                let (output, _, _, _) = self
                    .invoke_tool(
                        "lsp",
                        rendered,
                        Some(self.max_runtime),
                        false,
                        secret_values,
                    )
                    .await?;
                Ok(output)
            }
            Action::MemoryRemember {
                content,
                memory_kind,
                scope,
                scope_id,
                tags,
            } => {
                let rendered =
                    expr::render_template(content, expr_ctx).map_err(|e| gerr(e.to_string()))?;
                let scope = scope.as_deref().unwrap_or("workflow");
                let default_scope_id = self.root.to_string_lossy().into_owned();
                let scope_id = scope_id.as_deref().unwrap_or(default_scope_id.as_str());
                let memory = memory::remember(
                    &self.engine.app.db,
                    scope,
                    scope_id,
                    memory_kind,
                    &rendered,
                    "workflow",
                    1.0,
                    None,
                )
                .map_err(|e| gerr(e.to_string()))?;
                let mut model = vector::FALLBACK_MODEL.to_string();
                let mut fallback = true;
                if let Ok(Some((provider_model, embedding))) = embeddings::embed(&rendered).await {
                    if memory::store_embedding(
                        &self.engine.app.db,
                        &memory.id,
                        &provider_model,
                        &embedding,
                    )
                    .is_ok()
                    {
                        model = provider_model;
                        fallback = false;
                    }
                }
                Ok(
                    json!({ "memory": memory, "embeddingModel": model, "embeddingFallback": fallback, "tags": tags }),
                )
            }
            Action::MemorySearch {
                query,
                limit,
                scope,
                scope_id,
            } => {
                let rendered =
                    expr::render_template(query, expr_ctx).map_err(|e| gerr(e.to_string()))?;
                let scope = scope.as_deref().unwrap_or("workflow");
                let default_scope_id = self.root.to_string_lossy().into_owned();
                let scope_id = scope_id.as_deref().unwrap_or(default_scope_id.as_str());
                let limit = limit.unwrap_or(10);
                let weights = vector::HybridWeights::default();
                let mut hits = None;
                let mut fallback = true;
                if let Ok(Some((model, embedding))) = embeddings::embed(&rendered).await {
                    if let Ok(found) = memory::search_memories_hybrid(
                        &self.engine.app.db,
                        &rendered,
                        Some(scope),
                        Some(scope_id),
                        limit,
                        Some((model.as_str(), embedding.as_slice())),
                        weights,
                    ) {
                        hits = Some(found);
                        fallback = false;
                    }
                }
                let hits = match hits {
                    Some(hits) => hits,
                    None => memory::search_memories_hybrid(
                        &self.engine.app.db,
                        &rendered,
                        Some(scope),
                        Some(scope_id),
                        limit,
                        None,
                        weights,
                    )
                    .map_err(|e| gerr(e.to_string()))?,
                };
                Ok(json!({
                    "query": rendered,
                    "fallback": fallback,
                    "weights": weights,
                    "hits": hits.into_iter().map(|hit| json!({
                        "id": hit.memory.id,
                        "content": hit.memory.content,
                        "score": hit.score,
                        "lexicalScore": hit.lexical_score,
                        "semanticScore": hit.semantic_score,
                        "model": hit.model,
                        "fallback": hit.fallback,
                    })).collect::<Vec<_>>(),
                }))
            }
            Action::TaskCreate {
                title,
                description,
                priority,
                max_attempts,
            } => {
                let title =
                    expr::render_template(title, expr_ctx).map_err(|e| gerr(e.to_string()))?;
                let description = expr::render_template(description, expr_ctx)
                    .map_err(|e| gerr(e.to_string()))?;
                let project = self.root.to_string_lossy();
                let project_id = if project.len() <= 200 {
                    project.as_ref()
                } else {
                    self.workflow_id
                };
                let task = tasks::create_task(
                    &self.engine.app.db,
                    project_id,
                    &title,
                    &description,
                    *priority,
                    *max_attempts,
                )
                .map_err(|e| gerr(e.to_string()))?;
                Ok(json!({ "task": task }))
            }
            Action::TaskComplete { id, output } => {
                let rendered_id =
                    expr::render_template(id, expr_ctx).map_err(|e| gerr(e.to_string()))?;
                let rendered_output = output
                    .as_deref()
                    .map(|text| expr::render_template(text, expr_ctx))
                    .transpose()
                    .map_err(|e| gerr(e.to_string()))?;
                let changed = tasks::complete_task(
                    &self.engine.app.db,
                    &rendered_id,
                    rendered_output.as_deref(),
                )
                .map_err(|e| gerr(e.to_string()))?;
                if !changed {
                    return Err(gerr(format!("task {rendered_id} could not be completed")));
                }
                Ok(json!({ "id": rendered_id, "completed": true }))
            }
            Action::Transform {
                mode,
                template,
                path,
                value,
            } => {
                let source = if value.is_null() {
                    expr_ctx["json"].clone()
                } else {
                    value.clone()
                };
                let mut ctx = expr_ctx.clone();
                ctx["value"] = source.clone();
                ctx["json"] = source.clone();
                match mode.as_str() {
                    "template" => {
                        let rendered =
                            expr::render_template(template.as_deref().unwrap_or(""), &ctx)
                                .map_err(|e| gerr(e.to_string()))?;
                        Ok(Value::String(rendered))
                    }
                    "json" => expr::evaluate(path.as_deref().unwrap_or("$json"), &ctx)
                        .map_err(|e| gerr(e.to_string())),
                    "text" => Ok(Value::String(match &source {
                        Value::String(text) => text.clone(),
                        other => serde_json::to_string(other).unwrap_or_default(),
                    })),
                    _ => Err(gerr("unsupported transform mode")),
                }
            }
            Action::Notify { message, level } => {
                let rendered =
                    expr::render_template(message, expr_ctx).map_err(|e| gerr(e.to_string()))?;
                self.engine.app.bus.publish(
                    "workflow.notify",
                    json!({
                        "workflowId": self.workflow_id,
                        "runId": self.run_id,
                        "message": rendered,
                        "level": level,
                    }),
                    None,
                );
                Ok(json!({ "notified": true }))
            }
            Action::SubWorkflow { workflow_id, input } => {
                let rendered =
                    render_value_templates(input, expr_ctx).map_err(|e| gerr(e.to_string()))?;
                let child_input =
                    if rendered.is_null() || rendered.as_object().is_some_and(Map::is_empty) {
                        expr_ctx["json"].clone()
                    } else {
                        rendered
                    };
                let target = workflows::get_workflow(&self.engine.app.db, workflow_id)
                    .map_err(|e| gerr(e.to_string()))?
                    .ok_or_else(|| gerr(format!("sub_workflow {workflow_id} not found")))?;
                if !target.approved || !target.enabled || target.id == self.workflow_id {
                    return Err(gerr(
                        "sub_workflow target must be approved, enabled and not self",
                    ));
                }
                let spec = WorkflowSpec::parse(&target.spec).map_err(|e| gerr(e.to_string()))?;
                let secret_refs = spec.secrets.clone();
                let secret_root = self.root.to_path_buf();
                let child_secrets = tokio::task::spawn_blocking(move || {
                    secrets::resolve_secrets(&secret_refs, &secret_root)
                })
                .await
                .map_err(|error| gerr(error.to_string()))?
                .map_err(gerr)?;
                let child_graph = match &spec.graph {
                    Some(graph) => graph.clone(),
                    None => WorkflowGraph::from_actions(&spec.actions)
                        .map_err(|e| gerr(e.to_string()))?,
                };
                let mut child_stack = BTreeSet::new();
                child_stack.insert(self.workflow_id.to_string());
                child_stack.insert(workflow_id.to_string());
                let finished = Box::pin(self.run_graph(
                    &child_graph,
                    GraphState {
                        json: child_input,
                        nodes: BTreeMap::new(),
                    },
                    format!("sub:{workflow_id}"),
                    1,
                    child_stack,
                    &spec.vars,
                    &child_secrets,
                    None,
                ))
                .await?;
                Ok(finished.output)
            }
            Action::Codemode { code } => {
                let rendered =
                    expr::render_template(code, expr_ctx).map_err(|e| gerr(e.to_string()))?;
                let (output, _, _, _) = self
                    .invoke_tool(
                        "execute",
                        json!({ "code": rendered }),
                        Some(self.max_runtime),
                        false,
                        secret_values,
                    )
                    .await?;
                Ok(output)
            }
            legacy => {
                let rendered =
                    render_action_templates(legacy, expr_ctx).map_err(|e| gerr(e.to_string()))?;
                let (tool, input, action_timeout, check_exit) =
                    build_invocation(&rendered, self.root, self.sandbox)
                        .map_err(|e| gerr(e.to_string()))?;
                let (output, _, _, _) = self
                    .invoke_tool(
                        &tool,
                        input,
                        action_timeout.or(Some(self.max_runtime)),
                        check_exit,
                        secret_values,
                    )
                    .await?;
                Ok(output)
            }
        }
    }
}

fn render_value_templates(value: &Value, ctx: &Value) -> Result<Value, String> {
    match value {
        Value::String(text) => {
            if text.contains("{{") {
                expr::render_template(text, ctx).map(Value::String)
            } else {
                Ok(value.clone())
            }
        }
        Value::Array(items) => items
            .iter()
            .map(|item| render_value_templates(item, ctx))
            .collect::<Result<Vec<_>, _>>()
            .map(Value::Array),
        Value::Object(map) => map
            .iter()
            .map(|(key, item)| {
                render_value_templates(item, ctx).map(|rendered| (key.clone(), rendered))
            })
            .collect::<Result<Map<_, _>, _>>()
            .map(Value::Object),
        other => Ok(other.clone()),
    }
}

fn render_action_templates(action: &Action, ctx: &Value) -> Result<Action, String> {
    let value = serde_json::to_value(action).map_err(|e| e.to_string())?;
    let rendered = render_value_templates(&value, ctx)?;
    serde_json::from_value(rendered).map_err(|e| e.to_string())
}

fn collect_glob(
    root: &Path,
    dir: &Path,
    pattern: &str,
    matches: &mut Vec<String>,
    limit: usize,
) -> GResult<()> {
    if matches.len() >= limit {
        return Ok(());
    }
    let entries = std::fs::read_dir(dir).map_err(|e| gerr(format!("glob read: {e}")))?;
    for entry in entries.flatten() {
        if matches.len() >= limit {
            break;
        }
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        if name_str == ".git" || name_str == ".aflyx" {
            continue;
        }
        let path = entry.path();
        let metadata = match std::fs::symlink_metadata(&path) {
            Ok(metadata) if !metadata.file_type().is_symlink() => metadata,
            _ => continue,
        };
        let relative = match path.strip_prefix(root) {
            Ok(relative) => relative.to_string_lossy().replace('\\', "/"),
            Err(_) => continue,
        };
        if metadata.is_file() && glob_match(pattern, &relative) {
            matches.push(relative);
        } else if metadata.is_dir() && relative.matches('/').count() < 12 {
            collect_glob(root, &path, pattern, matches, limit)?;
        }
    }
    Ok(())
}

/// Glob acotado con `*`, `?` y `**` (sin dependencias externas).
fn glob_match(pattern: &str, text: &str) -> bool {
    let pattern = pattern.as_bytes();
    let text = text.as_bytes();
    let mut memo = std::collections::HashMap::new();
    fn inner(
        pattern: &[u8],
        text: &[u8],
        pi: usize,
        ti: usize,
        memo: &mut std::collections::HashMap<(usize, usize), bool>,
    ) -> bool {
        if let Some(cached) = memo.get(&(pi, ti)) {
            return *cached;
        }
        let result = if pi == pattern.len() {
            ti == text.len()
        } else if pattern[pi] == b'*' {
            if pi + 1 < pattern.len() && pattern[pi + 1] == b'*' {
                let next = if pi + 2 < pattern.len() && pattern[pi + 2] == b'/' {
                    pi + 3
                } else {
                    pi + 2
                };
                inner(pattern, text, next, ti, memo)
                    || (ti < text.len() && inner(pattern, text, pi, ti + 1, memo))
            } else {
                inner(pattern, text, pi + 1, ti, memo)
                    || (ti < text.len()
                        && text[ti] != b'/'
                        && inner(pattern, text, pi, ti + 1, memo))
            }
        } else if ti < text.len()
            && (pattern[pi] == b'?' && text[ti] != b'/' || pattern[pi] == text[ti])
        {
            inner(pattern, text, pi + 1, ti + 1, memo)
        } else {
            false
        };
        memo.insert((pi, ti), result);
        result
    }
    inner(pattern, text, 0, 0, &mut memo)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glob_matches_recursive_and_question_patterns() {
        assert!(glob_match("**/*.rs", "src/main.rs"));
        assert!(glob_match("**/*.rs", "main.rs"));
        assert!(glob_match("src/?.rs", "src/a.rs"));
        assert!(!glob_match("src/?.rs", "src/ab.rs"));
        assert!(!glob_match("src/*.rs", "src/nested/a.rs"));
        assert!(glob_match("docs/**", "docs/a/b.md"));
    }

    #[test]
    fn redaction_and_truthiness_are_explicit() {
        let secret = "super-secret-value";
        let mut resolved = BTreeMap::new();
        resolved.insert("API".to_string(), json!(secret));
        let message = redact(&format!("fallo {secret} token ghp_abcdef123456"), &resolved);
        assert!(!message.contains(secret));
        assert!(!message.contains("ghp_abcdef"));
        assert!(truthy(&json!([1])));
        assert!(!truthy(&json!([])));
        assert!(!truthy(&json!(0)));
        assert!(!truthy(&json!("")));
    }

    #[test]
    fn redacts_nested_tool_outputs() {
        let secret = "super-secret-value";
        let mut resolved = BTreeMap::new();
        resolved.insert("API".to_string(), json!(secret));
        let mut value = json!({
            "content": [{"type": "text", "text": format!("{secret}\n")}],
            "metadata": {"stdout": "ok", "nested": [secret]}
        });
        redact_value(&mut value, &resolved);
        let text = value.to_string();
        assert!(!text.contains(secret), "{text}");
        assert!(text.contains("[REDACTED]"), "{text}");
    }
}

impl Engine {
    /// Búsqueda híbrida real para la API nativa: proveedor `/embeddings` si está
    /// configurado y fallback determinista explícito si no lo está o falla.
    pub async fn search_memory_hybrid_native(
        &self,
        query: &str,
        scope: Option<&str>,
        scope_id: Option<&str>,
        limit: u32,
        weights: vector::HybridWeights,
    ) -> Result<serde_json::Value, String> {
        let mut provider_fallback = true;
        let mut hits = None;
        if let Ok(Some((model, embedding))) = embeddings::embed(query).await {
            if let Ok(found) = memory::search_memories_hybrid(
                &self.app.db,
                query,
                scope,
                scope_id,
                limit,
                Some((model.as_str(), embedding.as_slice())),
                weights,
            ) {
                hits = Some(found);
                provider_fallback = false;
            }
        }
        let hits = match hits {
            Some(hits) => hits,
            None => memory::search_memories_hybrid(
                &self.app.db,
                query,
                scope,
                scope_id,
                limit,
                None,
                weights,
            )
            .map_err(|e| e.to_string())?,
        };
        Ok(json!({
            "query": query,
            "providerFallback": provider_fallback,
            "weights": weights,
            "hits": hits.into_iter().map(|hit| json!({
                "id": hit.memory.id,
                "content": hit.memory.content,
                "scope": hit.memory.scope,
                "scopeId": hit.memory.scope_id,
                "kind": hit.memory.kind,
                "score": hit.score,
                "lexicalScore": hit.lexical_score,
                "semanticScore": hit.semantic_score,
                "model": hit.model,
                "fallback": hit.fallback,
            })).collect::<Vec<_>>(),
        }))
    }
}
