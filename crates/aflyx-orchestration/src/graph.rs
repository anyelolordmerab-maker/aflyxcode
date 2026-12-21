//! Grafo DAG 2.0 para workflows: tipos de nodo, puertos, reintentos, validación
//! acíclica (Kahn), subflujos/loops acotados y orden topológico determinista.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::expr;
use crate::spec::Action;

pub const MAX_NODES: usize = 128;
pub const MAX_EDGES: usize = 512;
pub const MAX_GRAPH_DEPTH: usize = 4;
pub const MAX_NODE_ID_LEN: usize = 64;
pub const MAX_CASES: usize = 32;
pub const MAX_ITERATIONS: u64 = 500;
pub const MAX_NODE_TIMEOUT_MS: u64 = 300_000;
pub const MAX_RETRY_ATTEMPTS: u32 = 10;
pub const MAX_BACKOFF_MS: u64 = 60_000;
pub const MAX_PARALLEL: usize = 16;

fn default_graph_version() -> u32 {
    2
}

fn default_max_parallel() -> usize {
    4
}

fn default_attempts() -> u32 {
    1
}

fn default_backoff() -> u64 {
    100
}

/// Política de reintentos por nodo (backoff exponencial acotado sin jitter).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RetryPolicy {
    #[serde(default = "default_attempts")]
    pub max_attempts: u32,
    #[serde(default = "default_backoff")]
    pub backoff_ms: u64,
    #[serde(default = "default_backoff")]
    pub max_backoff_ms: u64,
}

impl Default for RetryPolicy {
    fn default() -> Self {
        Self {
            max_attempts: default_attempts(),
            backoff_ms: default_backoff(),
            max_backoff_ms: 5_000,
        }
    }
}

impl RetryPolicy {
    pub fn validate(&self) -> Result<(), String> {
        if !(1..=MAX_RETRY_ATTEMPTS).contains(&self.max_attempts) {
            return Err(format!(
                "retry.maxAttempts must be 1..={MAX_RETRY_ATTEMPTS}"
            ));
        }
        if self.backoff_ms > MAX_BACKOFF_MS || self.max_backoff_ms > MAX_BACKOFF_MS {
            return Err(format!("retry backoff must be <= {MAX_BACKOFF_MS} ms"));
        }
        if self.max_backoff_ms < self.backoff_ms {
            return Err("retry.maxBackoffMs must be >= retry.backoffMs".into());
        }
        Ok(())
    }

    /// Espera antes del intento `attempt` (1-based; el primero no espera).
    pub fn delay_for_attempt(&self, attempt: u32) -> u64 {
        if attempt <= 1 {
            return 0;
        }
        let shift = (attempt - 2).min(20);
        self.backoff_ms
            .saturating_mul(1u64 << shift)
            .min(self.max_backoff_ms)
    }
}

/// Qué hacer si el nodo falla tras agotar reintentos.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ErrorPolicy {
    #[default]
    Fail,
    Continue,
}

/// Tipos de nodo del motor 2.0.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NodeKind {
    Action,
    Condition,
    Switch,
    Parallel,
    Join,
    ForEach,
    While,
    SubWorkflow,
    Approval,
}

impl NodeKind {
    pub fn as_str(self) -> &'static str {
        match self {
            NodeKind::Action => "action",
            NodeKind::Condition => "condition",
            NodeKind::Switch => "switch",
            NodeKind::Parallel => "parallel",
            NodeKind::Join => "join",
            NodeKind::ForEach => "for_each",
            NodeKind::While => "while",
            NodeKind::SubWorkflow => "sub_workflow",
            NodeKind::Approval => "approval",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GraphNode {
    pub id: String,
    #[serde(default)]
    pub name: String,
    pub kind: NodeKind,
    #[serde(default)]
    pub config: Value,
    #[serde(default)]
    pub retry: RetryPolicy,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timeout_ms: Option<u64>,
    #[serde(default)]
    pub on_error: ErrorPolicy,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GraphEdge {
    pub from: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from_port: Option<String>,
    pub to: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GraphSettings {
    #[serde(default = "default_max_parallel")]
    pub max_parallel: usize,
}

impl Default for GraphSettings {
    fn default() -> Self {
        Self {
            max_parallel: default_max_parallel(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkflowGraph {
    #[serde(default = "default_graph_version")]
    pub version: u32,
    #[serde(default)]
    pub nodes: Vec<GraphNode>,
    #[serde(default)]
    pub edges: Vec<GraphEdge>,
    #[serde(default)]
    pub settings: GraphSettings,
}

impl Default for WorkflowGraph {
    fn default() -> Self {
        Self {
            version: default_graph_version(),
            nodes: Vec::new(),
            edges: Vec::new(),
            settings: GraphSettings::default(),
        }
    }
}

/// Un caso de `switch`: expresión segura y puerto de salida.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SwitchCase {
    pub when: String,
    pub port: String,
}

fn valid_node_id(id: &str) -> bool {
    let mut chars = id.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !(first.is_ascii_alphanumeric() || first == '_') || id.len() > MAX_NODE_ID_LEN {
        return false;
    }
    chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
}

fn valid_port(port: &str) -> bool {
    !port.is_empty()
        && port.len() <= 64
        && port
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
}

fn config_string(config: &Value, key: &str) -> Result<String, String> {
    config
        .get(key)
        .and_then(Value::as_str)
        .map(str::to_string)
        .ok_or_else(|| format!("config.{key} must be a string"))
}

fn parse_switch_cases(config: &Value) -> Result<Vec<SwitchCase>, String> {
    let cases = config
        .get("cases")
        .cloned()
        .ok_or_else(|| "switch requires config.cases".to_string())?;
    serde_json::from_value::<Vec<SwitchCase>>(cases)
        .map_err(|e| format!("invalid switch cases: {e}"))
}

fn parse_default_port(config: &Value) -> Result<Option<String>, String> {
    match config.get("defaultPort") {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(port)) if valid_port(port) => Ok(Some(port.clone())),
        Some(_) => Err("switch.defaultPort must be a valid port string".into()),
    }
}

impl GraphNode {
    fn validate(&self, depth: usize, max_runtime_ms: u64) -> Result<(), String> {
        if !valid_node_id(&self.id) {
            return Err(format!("invalid node id {:?}", self.id));
        }
        if self.name.len() > 120 || self.name.chars().any(char::is_control) {
            return Err(format!("node {} has an invalid name", self.id));
        }
        if !self.config.is_object() && !self.config.is_null() {
            return Err(format!("node {} config must be an object", self.id));
        }
        self.retry.validate()?;
        if let Some(timeout) = self.timeout_ms {
            if timeout == 0 || timeout > MAX_NODE_TIMEOUT_MS || timeout > max_runtime_ms {
                return Err(format!(
                    "node {} timeoutMs must be 1..={} and within the workflow deadline",
                    self.id,
                    MAX_NODE_TIMEOUT_MS.min(max_runtime_ms.max(1))
                ));
            }
        }
        match self.kind {
            NodeKind::Action => {
                let action_value = self
                    .config
                    .get("action")
                    .cloned()
                    .ok_or_else(|| format!("action node {} requires config.action", self.id))?;
                let action: Action = serde_json::from_value(action_value)
                    .map_err(|e| format!("node {} has an invalid action: {e}", self.id))?;
                action
                    .validate(max_runtime_ms / 1000)
                    .map_err(|e| format!("node {}: {e}", self.id))?;
            }
            NodeKind::Condition => {
                let when = config_string(&self.config, "when")?;
                expr::validate(&when)
                    .map_err(|e| format!("node {} condition is invalid: {e}", self.id))?;
            }
            NodeKind::Switch => {
                let cases = parse_switch_cases(&self.config)?;
                if cases.is_empty() || cases.len() > MAX_CASES {
                    return Err(format!(
                        "switch node {} requires 1..={MAX_CASES} cases",
                        self.id
                    ));
                }
                let mut ports = BTreeSet::new();
                for case in &cases {
                    if !valid_port(&case.port) {
                        return Err(format!("switch node {} has an invalid port", self.id));
                    }
                    if !ports.insert(case.port.clone()) {
                        return Err(format!(
                            "switch node {} repeats port {:?}",
                            self.id, case.port
                        ));
                    }
                    expr::validate(&case.when)
                        .map_err(|e| format!("switch node {} case expression: {e}", self.id))?;
                }
                if let Some(default) = parse_default_port(&self.config)? {
                    if !valid_port(&default) || ports.contains(&default) {
                        return Err(format!(
                            "switch node {} has an invalid or duplicate default port",
                            self.id
                        ));
                    }
                }
            }
            NodeKind::Parallel => {
                if let Some(limit) = self.config.get("maxBranches") {
                    let limit = limit
                        .as_u64()
                        .ok_or_else(|| format!("parallel node {} maxBranches invalid", self.id))?;
                    if limit == 0 || limit as usize > MAX_PARALLEL {
                        return Err(format!(
                            "parallel node {} maxBranches must be 1..={MAX_PARALLEL}",
                            self.id
                        ));
                    }
                }
            }
            NodeKind::Join => {
                let mode = self
                    .config
                    .get("mode")
                    .and_then(Value::as_str)
                    .unwrap_or("all");
                if !matches!(mode, "all" | "any" | "n_of") {
                    return Err(format!(
                        "join node {} mode must be all, any or n_of",
                        self.id
                    ));
                }
                if mode == "n_of" {
                    let n = self
                        .config
                        .get("count")
                        .and_then(Value::as_u64)
                        .unwrap_or(0);
                    if n == 0 || n as usize > MAX_PARALLEL {
                        return Err(format!(
                            "join node {} n_of count must be 1..={MAX_PARALLEL}",
                            self.id
                        ));
                    }
                }
            }
            NodeKind::ForEach => {
                if depth >= MAX_GRAPH_DEPTH {
                    return Err("nested graphs exceed maximum depth".into());
                }
                let items = config_string(&self.config, "items")?;
                expr::validate(&items)
                    .map_err(|e| format!("for_each node {} items: {e}", self.id))?;
                let max_iterations = self
                    .config
                    .get("maxIterations")
                    .and_then(Value::as_u64)
                    .unwrap_or(50);
                if max_iterations == 0 || max_iterations > MAX_ITERATIONS {
                    return Err(format!(
                        "for_each node {} maxIterations must be 1..={MAX_ITERATIONS}",
                        self.id
                    ));
                }
                let body_value = self
                    .config
                    .get("body")
                    .cloned()
                    .ok_or_else(|| format!("for_each node {} requires config.body", self.id))?;
                let body: WorkflowGraph = serde_json::from_value(body_value)
                    .map_err(|e| format!("for_each node {} body: {e}", self.id))?;
                body.validate_at(depth + 1, max_runtime_ms)?;
            }
            NodeKind::While => {
                if depth >= MAX_GRAPH_DEPTH {
                    return Err("nested graphs exceed maximum depth".into());
                }
                let when = config_string(&self.config, "when")?;
                expr::validate(&when)
                    .map_err(|e| format!("while node {} condition: {e}", self.id))?;
                let max_iterations = self
                    .config
                    .get("maxIterations")
                    .and_then(Value::as_u64)
                    .unwrap_or(10);
                if max_iterations == 0 || max_iterations > MAX_ITERATIONS {
                    return Err(format!(
                        "while node {} maxIterations must be 1..={MAX_ITERATIONS}",
                        self.id
                    ));
                }
                let body_value = self
                    .config
                    .get("body")
                    .cloned()
                    .ok_or_else(|| format!("while node {} requires config.body", self.id))?;
                let body: WorkflowGraph = serde_json::from_value(body_value)
                    .map_err(|e| format!("while node {} body: {e}", self.id))?;
                body.validate_at(depth + 1, max_runtime_ms)?;
            }
            NodeKind::SubWorkflow => {
                let workflow_id = config_string(&self.config, "workflowId")?;
                if workflow_id.trim().is_empty()
                    || workflow_id.len() > 200
                    || workflow_id.chars().any(char::is_control)
                {
                    return Err(format!(
                        "sub_workflow node {} has an invalid workflowId",
                        self.id
                    ));
                }
                if depth >= MAX_GRAPH_DEPTH {
                    return Err("sub_workflow nesting exceeds maximum depth".into());
                }
            }
            NodeKind::Approval => {
                let message = config_string(&self.config, "message")?;
                if message.trim().is_empty()
                    || message.len() > 500
                    || message.chars().any(char::is_control)
                {
                    return Err(format!(
                        "approval node {} message must be 1..=500 printable bytes",
                        self.id
                    ));
                }
                if let Some(timeout) = self.config.get("timeoutMs") {
                    let timeout = timeout.as_u64().ok_or_else(|| {
                        format!("approval node {} timeoutMs must be an integer", self.id)
                    })?;
                    if timeout == 0 || timeout > MAX_NODE_TIMEOUT_MS {
                        return Err(format!(
                            "approval node {} timeoutMs must be 1..={MAX_NODE_TIMEOUT_MS}",
                            self.id
                        ));
                    }
                }
            }
        }
        Ok(())
    }
}

impl WorkflowGraph {
    pub fn validate(&self) -> Result<(), String> {
        self.validate_at(0, MAX_NODE_TIMEOUT_MS)
    }

    fn validate_at(&self, depth: usize, max_runtime_ms: u64) -> Result<(), String> {
        if self.version != 2 {
            return Err(format!(
                "unsupported graph version {} (expected 2)",
                self.version
            ));
        }
        if self.nodes.is_empty() || self.nodes.len() > MAX_NODES {
            return Err(format!("graph node count must be 1..={MAX_NODES}"));
        }
        if self.edges.len() > MAX_EDGES {
            return Err(format!("graph edge count must be 0..={MAX_EDGES}"));
        }
        if !(1..=MAX_PARALLEL).contains(&self.settings.max_parallel) {
            return Err(format!(
                "graph settings.maxParallel must be 1..={MAX_PARALLEL}"
            ));
        }
        let mut by_id: BTreeMap<&str, &GraphNode> = BTreeMap::new();
        for node in &self.nodes {
            node.validate(depth, max_runtime_ms)
                .map_err(|e| format!("graph depth {depth}: {e}"))?;
            if by_id.insert(node.id.as_str(), node).is_some() {
                return Err(format!("duplicate node id {:?}", node.id));
            }
        }

        let mut outgoing: BTreeMap<(&str, Option<&str>), Vec<&GraphEdge>> = BTreeMap::new();
        let mut incoming: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
        let mut seen_edges = BTreeSet::new();
        for edge in &self.edges {
            let Some(from) = by_id.get(edge.from.as_str()) else {
                return Err(format!(
                    "edge references unknown source node {:?}",
                    edge.from
                ));
            };
            if !by_id.contains_key(edge.to.as_str()) {
                return Err(format!("edge references unknown target node {:?}", edge.to));
            }
            if edge.from == edge.to {
                return Err(format!("self-loop on node {:?}", edge.from));
            }
            if let Some(port) = &edge.from_port {
                if !valid_port(port) {
                    return Err(format!("edge from {} has an invalid port", edge.from));
                }
            }
            if !seen_edges.insert((
                edge.from.as_str(),
                edge.from_port.as_deref(),
                edge.to.as_str(),
            )) {
                return Err(format!(
                    "duplicate edge {} -> {} (port {:?})",
                    edge.from, edge.to, edge.from_port
                ));
            }
            outgoing
                .entry((edge.from.as_str(), edge.from_port.as_deref()))
                .or_default()
                .push(edge);
            incoming
                .entry(edge.to.as_str())
                .or_default()
                .push(edge.from.as_str());
        }

        // Detección temprana de ciclos: un ciclo debe reportarse como tal aunque el grafo
        // tampoco tenga una entrada única válida.
        let mut indegree: BTreeMap<&str, usize> = by_id.keys().map(|id| (*id, 0usize)).collect();
        for edge in &self.edges {
            if let Some(count) = indegree.get_mut(edge.to.as_str()) {
                *count += 1;
            }
        }
        let mut queue: BTreeSet<&str> = indegree
            .iter()
            .filter(|(_, count)| **count == 0)
            .map(|(id, _)| *id)
            .collect();
        let mut processed = 0usize;
        while let Some(current) = queue.pop_first() {
            processed += 1;
            for edge in &self.edges {
                if edge.from == current && edge.from != edge.to {
                    if let Some(count) = indegree.get_mut(edge.to.as_str()) {
                        if *count > 0 {
                            *count -= 1;
                            if *count == 0 {
                                queue.insert(edge.to.as_str());
                            }
                        }
                    }
                }
            }
        }
        if processed != self.nodes.len() {
            return Err("workflow graph contains a cycle".to_string());
        }

        for node in &self.nodes {
            let default_edges = outgoing
                .get(&(node.id.as_str(), None))
                .map(Vec::len)
                .unwrap_or(0);
            let all_out: Vec<&GraphEdge> = self
                .edges
                .iter()
                .filter(|edge| edge.from == node.id)
                .collect();
            match node.kind {
                NodeKind::Action | NodeKind::Join | NodeKind::ForEach | NodeKind::While => {
                    if all_out.iter().any(|edge| edge.from_port.is_some()) {
                        return Err(format!(
                            "{} node {} only supports the default output port",
                            node.kind.as_str(),
                            node.id
                        ));
                    }
                    if default_edges > 1 {
                        return Err(format!(
                            "{} node {} has more than one default output edge",
                            node.kind.as_str(),
                            node.id
                        ));
                    }
                }
                NodeKind::Parallel => {
                    if all_out.iter().any(|edge| edge.from_port.is_some()) {
                        return Err(format!(
                            "{} node {} only supports the default output port",
                            node.kind.as_str(),
                            node.id
                        ));
                    }
                    if !(1..=MAX_PARALLEL).contains(&default_edges) {
                        return Err(format!(
                            "parallel node {} requires 1..={MAX_PARALLEL} outgoing edges",
                            node.id
                        ));
                    }
                }
                NodeKind::SubWorkflow | NodeKind::Approval => {
                    if default_edges > 1 || all_out.iter().any(|edge| edge.from_port.is_some()) {
                        return Err(format!(
                            "node {} supports at most one default output edge",
                            node.id
                        ));
                    }
                }
                NodeKind::Condition => {
                    if all_out.len() != 2 {
                        return Err(format!(
                            "condition node {} requires exactly two outgoing edges (true/false)",
                            node.id
                        ));
                    }
                    let true_edge = outgoing
                        .get(&(node.id.as_str(), Some("true")))
                        .map(Vec::len)
                        .unwrap_or(0);
                    let false_edge = outgoing
                        .get(&(node.id.as_str(), Some("false")))
                        .map(Vec::len)
                        .unwrap_or(0);
                    if true_edge != 1 || false_edge != 1 {
                        return Err(format!(
                            "condition node {} requires one true and one false edge",
                            node.id
                        ));
                    }
                }
                NodeKind::Switch => {
                    let cases = parse_switch_cases(&node.config)?;
                    let default_port = parse_default_port(&node.config)?;
                    let mut declared: BTreeSet<String> =
                        cases.iter().map(|case| case.port.clone()).collect();
                    if let Some(default) = &default_port {
                        declared.insert(default.clone());
                    }
                    for edge in &all_out {
                        let Some(port) = &edge.from_port else {
                            return Err(format!(
                                "switch node {} edges must use a named port",
                                node.id
                            ));
                        };
                        if !declared.contains(port) {
                            return Err(format!(
                                "switch node {} edge uses undeclared port {:?}",
                                node.id, port
                            ));
                        }
                        if outgoing
                            .get(&(node.id.as_str(), Some(port.as_str())))
                            .map(Vec::len)
                            .unwrap_or(0)
                            != 1
                        {
                            return Err(format!(
                                "switch node {} port {:?} must have exactly one edge",
                                node.id, port
                            ));
                        }
                    }
                    for port in &declared {
                        if outgoing
                            .get(&(node.id.as_str(), Some(port.as_str())))
                            .map(Vec::len)
                            .unwrap_or(0)
                            != 1
                        {
                            return Err(format!(
                                "switch node {} declared port {:?} has no edge",
                                node.id, port
                            ));
                        }
                    }
                }
            }
        }

        let roots: Vec<&str> = self
            .nodes
            .iter()
            .filter(|node| !incoming.contains_key(node.id.as_str()))
            .map(|node| node.id.as_str())
            .collect();
        if roots.len() != 1 {
            return Err(format!(
                "graph must have exactly one entry node, found {}",
                roots.len()
            ));
        }

        self.topological_order().map(|_| ())
    }

    /// Orden topológico determinista por id; falla si hay ciclos.
    pub fn topological_order(&self) -> Result<Vec<String>, String> {
        let mut indegree: BTreeMap<&str, usize> = self
            .nodes
            .iter()
            .map(|node| (node.id.as_str(), 0))
            .collect();
        let mut adjacency: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
        for edge in &self.edges {
            if let Some(count) = indegree.get_mut(edge.to.as_str()) {
                *count += 1;
            }
            adjacency
                .entry(edge.from.as_str())
                .or_default()
                .push(edge.to.as_str());
        }
        let mut ready: BTreeSet<&str> = indegree
            .iter()
            .filter(|(_, count)| **count == 0)
            .map(|(id, _)| *id)
            .collect();
        let mut order = Vec::with_capacity(self.nodes.len());
        while let Some(id) = ready.iter().next().copied() {
            ready.remove(id);
            order.push(id.to_string());
            if let Some(targets) = adjacency.get(id) {
                for target in targets {
                    if let Some(count) = indegree.get_mut(target) {
                        *count = count.saturating_sub(1);
                        if *count == 0 {
                            ready.insert(target);
                        }
                    }
                }
            }
        }
        if order.len() != self.nodes.len() {
            return Err("graph contains a cycle (DAG required)".into());
        }
        Ok(order)
    }

    pub fn node(&self, id: &str) -> Option<&GraphNode> {
        self.nodes.iter().find(|node| node.id == id)
    }

    pub fn entry(&self) -> Result<&GraphNode, String> {
        let incoming: BTreeSet<&str> = self.edges.iter().map(|edge| edge.to.as_str()).collect();
        let mut roots = self
            .nodes
            .iter()
            .filter(|node| !incoming.contains(node.id.as_str()));
        let root = roots
            .next()
            .ok_or_else(|| "graph has no entry node".to_string())?;
        if roots.next().is_some() {
            return Err("graph has multiple entry nodes".into());
        }
        Ok(root)
    }

    /// Destino(s) del puerto indicado (`None` es el puerto por defecto).
    pub fn targets(&self, node_id: &str, port: Option<&str>) -> Vec<&str> {
        self.edges
            .iter()
            .filter(|edge| edge.from == node_id && edge.from_port.as_deref() == port)
            .map(|edge| edge.to.as_str())
            .collect()
    }

    /// Recorrido de nodos alcanzables desde la entrada (en orden topológico).
    pub fn reachable_order(&self) -> Result<Vec<String>, String> {
        let order = self.topological_order()?;
        let entry = self.entry()?.id.as_str();
        let mut reachable = BTreeSet::new();
        let mut queue = VecDeque::from([entry]);
        while let Some(current) = queue.pop_front() {
            if !reachable.insert(current) {
                continue;
            }
            for edge in &self.edges {
                if edge.from == current && !reachable.contains(edge.to.as_str()) {
                    queue.push_back(edge.to.as_str());
                }
            }
        }
        Ok(order
            .into_iter()
            .filter(|id| reachable.contains(id.as_str()))
            .collect())
    }

    /// Atajo para construir un grafo de acciones lineales.
    pub fn from_actions(actions: &[Action]) -> Result<Self, String> {
        let mut graph = WorkflowGraph::default();
        for (index, action) in actions.iter().enumerate() {
            graph.nodes.push(GraphNode {
                id: format!("action-{}", index + 1),
                name: format!("Acción {}", index + 1),
                kind: NodeKind::Action,
                config: serde_json::json!({ "action": serde_json::to_value(action).map_err(|e| e.to_string())? }),
                retry: RetryPolicy::default(),
                timeout_ms: None,
                on_error: ErrorPolicy::Fail,
            });
            if index > 0 {
                graph.edges.push(GraphEdge {
                    from: format!("action-{index}"),
                    from_port: None,
                    to: format!("action-{}", index + 1),
                });
            }
        }
        graph.validate()?;
        Ok(graph)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn action(id: &str) -> Value {
        json!({
            "id": id,
            "kind": "action",
            "config": { "action": { "kind": "write_file", "path": format!("{id}.txt"), "content": "ok" } }
        })
    }

    fn graph(nodes: Vec<Value>, edges: Vec<Value>) -> WorkflowGraph {
        serde_json::from_value(json!({"version": 2, "nodes": nodes, "edges": edges})).unwrap()
    }

    #[test]
    fn validates_dag_and_topological_order() {
        let g = graph(
            vec![
                json!({"id": "start", "kind": "condition", "config": {"when": "$json.ok == true"}}),
                action("yes"),
                action("no"),
            ],
            vec![
                json!({"from": "start", "fromPort": "true", "to": "yes"}),
                json!({"from": "start", "fromPort": "false", "to": "no"}),
            ],
        );
        g.validate().unwrap();
        let order = g.topological_order().unwrap();
        assert_eq!(order[0], "start");
        assert_eq!(order.len(), 3);
        assert_eq!(g.targets("start", Some("true")), vec!["yes"]);
        assert_eq!(g.entry().unwrap().id, "start");
        assert_eq!(g.reachable_order().unwrap(), order);
    }

    #[test]
    fn parallel_forks_over_multiple_default_edges() {
        let g = graph(
            vec![
                json!({"id": "fork", "kind": "parallel", "config": {"maxBranches": 2}}),
                action("left"),
                action("right"),
            ],
            vec![
                json!({"from": "fork", "to": "left"}),
                json!({"from": "fork", "to": "right"}),
            ],
        );
        g.validate().unwrap();
    }

    #[test]
    fn rejects_cycles_duplicate_ids_bad_ports_and_multiple_entries() {
        let cycle = graph(
            vec![action("a"), action("b")],
            vec![
                json!({"from": "a", "to": "b"}),
                json!({"from": "b", "to": "a"}),
            ],
        );
        assert!(cycle.validate().unwrap_err().contains("cycle"));

        let duplicate = graph(vec![action("a"), action("a")], vec![]);
        assert!(duplicate.validate().unwrap_err().contains("duplicate node"));

        let two_entries = graph(vec![action("a"), action("b")], vec![]);
        assert!(two_entries.validate().unwrap_err().contains("entry"));

        let bad_condition = graph(
            vec![
                json!({"id": "c", "kind": "condition", "config": {"when": "$json.ok"}}),
                action("a"),
            ],
            vec![json!({"from": "c", "fromPort": "maybe", "to": "a"})],
        );
        assert!(bad_condition.validate().is_err());

        let unknown_edge = graph(vec![action("a")], vec![json!({"from": "a", "to": "ghost"})]);
        assert!(unknown_edge.validate().is_err());
    }

    #[test]
    fn switch_requires_declared_ports_and_targets() {
        let valid = graph(
            vec![
                json!({
                    "id": "route",
                    "kind": "switch",
                    "config": {
                        "cases": [{"when": "$json.kind == 'a'", "port": "a"}],
                        "defaultPort": "fallback"
                    }
                }),
                action("a"),
                action("fallback"),
            ],
            vec![
                json!({"from": "route", "fromPort": "a", "to": "a"}),
                json!({"from": "route", "fromPort": "fallback", "to": "fallback"}),
            ],
        );
        valid.validate().unwrap();

        let missing = graph(
            vec![
                json!({"id": "route", "kind": "switch", "config": {"cases": [{"when": "true", "port": "a"}]}}),
                action("a"),
            ],
            vec![],
        );
        assert!(missing.validate().is_err());
    }

    #[test]
    fn nested_loops_are_bounded_and_depth_limited() {
        let body = json!({"version": 2, "nodes": [action("it")], "edges": []});
        let node = json!({
            "id": "loop",
            "kind": "for_each",
            "config": {"items": "$json.items", "maxIterations": 3, "body": body}
        });
        let g = graph(vec![node], vec![]);
        g.validate().unwrap();

        let too_many = graph(
            vec![json!({
                "id": "loop",
                "kind": "for_each",
                "config": {"items": "$json.items", "maxIterations": 100000, "body": body}
            })],
            vec![],
        );
        assert!(too_many.validate().is_err());

        let harmless = graph(
            vec![json!({
                "id": "loop",
                "kind": "for_each",
                "config": {"items": "$json.items", "maxIterations": 3, "body": {
                    "version": 2, "nodes": [action("it")], "edges": []
                }}
            })],
            vec![],
        );
        harmless.validate().unwrap();
    }

    #[test]
    fn retry_backoff_is_capped() {
        let policy = RetryPolicy {
            max_attempts: 5,
            backoff_ms: 1000,
            max_backoff_ms: 5000,
        };
        assert_eq!(policy.delay_for_attempt(1), 0);
        assert_eq!(policy.delay_for_attempt(2), 1000);
        assert_eq!(policy.delay_for_attempt(3), 2000);
        assert_eq!(policy.delay_for_attempt(4), 4000);
        assert_eq!(policy.delay_for_attempt(5), 5000);
        let mut invalid = policy.clone();
        invalid.max_attempts = 100;
        assert!(invalid.validate().is_err());
    }

    #[test]
    fn legacy_linear_actions_convert_to_stable_graph() {
        let actions: Vec<Action> =
            serde_json::from_value(json!([{"kind": "delay", "milliseconds": 1}])).unwrap();
        let g = WorkflowGraph::from_actions(&actions).unwrap();
        g.validate().unwrap();
        assert_eq!(g.nodes.len(), 1);
        assert_eq!(g.nodes[0].id, "action-1");
    }
}
