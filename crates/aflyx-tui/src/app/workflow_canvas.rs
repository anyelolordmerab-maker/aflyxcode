//! Canvas/editor interactivo de workflows DAG 2.0 (V2): navegación por nodos,
//! inspector, alta/edición de nodos y aristas, movimiento, deshacer/rehacer,
//! guardado con revisión, diff antes de aprobar y aprobación explícita.
//! Solo teclado y ASCII; funciona desde 40x12.

use super::{App, Toast};
use crate::ui::dialog::{Body, Dialog, PromptDialog, TextDialog};
use crate::ui::text::{SLine, bold, fg, seg};
use serde_json::{Value, json};

const HELP: &str = "n/m nodo | h/l/y/b mover | a + | c -> | d - | o arista | x borrar | f form | i inspector | u/r undo/redo | s guardar | v diff | p aprobar | q cerrar";

fn set_status(data: &mut Value, message: impl Into<String>) {
    data["status"] = json!(message.into());
}

fn selected_id(data: &Value) -> Option<String> {
    data.get("selected")
        .and_then(Value::as_str)
        .map(str::to_string)
}

fn set_selected(data: &mut Value, id: Option<String>) {
    data["selected"] = match id {
        Some(id) => json!(id),
        None => Value::Null,
    };
}

fn positions_mut(data: &mut Value) -> &mut serde_json::Map<String, Value> {
    if !data.get("positions").is_some_and(Value::is_object) {
        data["positions"] = json!({});
    }
    data["positions"]
        .as_object_mut()
        .expect("positions is an object")
}

fn position(data: &Value, id: &str) -> (i64, i64) {
    let pair = data
        .get("positions")
        .and_then(|positions| positions.get(id))
        .and_then(Value::as_array);
    match pair {
        Some(values) => (
            values.first().and_then(Value::as_i64).unwrap_or(0),
            values.get(1).and_then(Value::as_i64).unwrap_or(0),
        ),
        None => (0, 0),
    }
}

fn set_position(data: &mut Value, id: &str, x: i64, y: i64) {
    positions_mut(data).insert(id.to_string(), json!([x, y]));
}

fn ensure_positions(data: &mut Value) {
    let ids: Vec<String> = data
        .get("nodes")
        .and_then(Value::as_array)
        .map(|nodes| {
            nodes
                .iter()
                .filter_map(|node| node.get("id").and_then(Value::as_str).map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    let mut additions = Vec::new();
    for (index, id) in ids.iter().enumerate() {
        let present = data
            .get("positions")
            .and_then(|positions| positions.get(id))
            .is_some();
        if !present {
            additions.push((
                id.clone(),
                (4 + (index as i64 % 3) * 24, 2 + (index as i64 / 3) * 4),
            ));
        }
    }
    for (id, (x, y)) in additions {
        set_position(data, &id, x, y);
    }
}

fn snapshot(data: &Value) -> Value {
    json!({
        "nodes": data.get("nodes").cloned().unwrap_or_else(|| json!([])),
        "edges": data.get("edges").cloned().unwrap_or_else(|| json!([])),
        "positions": data.get("positions").cloned().unwrap_or_else(|| json!({})),
        "selected": data.get("selected").cloned().unwrap_or(Value::Null),
    })
}

fn push_undo(data: &mut Value) {
    let snap = snapshot(data);
    if !data.get("undo").is_some_and(Value::is_array) {
        data["undo"] = json!([]);
    }
    if let Some(undo) = data.get_mut("undo").and_then(Value::as_array_mut) {
        if undo.len() >= 50 {
            undo.remove(0);
        }
        undo.push(snap);
    }
    data["redo"] = json!([]);
    data["dirty"] = json!(true);
}

fn restore_snapshot(data: &mut Value, snap: &Value) {
    for key in ["nodes", "edges", "positions", "selected"] {
        if let Some(value) = snap.get(key) {
            data[key] = value.clone();
        }
    }
    data["selectedEdge"] = Value::Null;
    data["dirty"] = json!(true);
}

fn undo(data: &mut Value) {
    let snap = data
        .get_mut("undo")
        .and_then(Value::as_array_mut)
        .and_then(|undo| undo.pop());
    let Some(snap) = snap else {
        set_status(data, "nada que deshacer");
        return;
    };
    let current = snapshot(data);
    if !data.get("redo").is_some_and(Value::is_array) {
        data["redo"] = json!([]);
    }
    if let Some(redo) = data.get_mut("redo").and_then(Value::as_array_mut) {
        if redo.len() >= 50 {
            redo.remove(0);
        }
        redo.push(current);
    }
    restore_snapshot(data, &snap);
    set_status(data, "deshecho");
}

fn redo(data: &mut Value) {
    let snap = data
        .get_mut("redo")
        .and_then(Value::as_array_mut)
        .and_then(|redo| redo.pop());
    let Some(snap) = snap else {
        set_status(data, "nada que rehacer");
        return;
    };
    let current = snapshot(data);
    if !data.get("undo").is_some_and(Value::is_array) {
        data["undo"] = json!([]);
    }
    if let Some(undo) = data.get_mut("undo").and_then(Value::as_array_mut) {
        if undo.len() >= 50 {
            undo.remove(0);
        }
        undo.push(current);
    }
    restore_snapshot(data, &snap);
    set_status(data, "rehecho");
}

fn node_ids(data: &Value) -> Vec<String> {
    data.get("nodes")
        .and_then(Value::as_array)
        .map(|nodes| {
            nodes
                .iter()
                .filter_map(|node| node.get("id").and_then(Value::as_str).map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

fn node_index(data: &Value, id: &str) -> Option<usize> {
    data.get("nodes")
        .and_then(Value::as_array)
        .and_then(|nodes| {
            nodes
                .iter()
                .position(|node| node.get("id").and_then(Value::as_str) == Some(id))
        })
}

fn cycle_selection(data: &mut Value, step: isize) {
    let ids = node_ids(data);
    if ids.is_empty() {
        set_selected(data, None);
        return;
    }
    let current = selected_id(data).and_then(|id| ids.iter().position(|known| known == &id));
    let next = match (current, step) {
        (Some(index), step) if step >= 0 => (index + 1) % ids.len(),
        (Some(index), _) => (index + ids.len() - 1) % ids.len(),
        (None, step) if step >= 0 => 0,
        (None, _) => ids.len() - 1,
    };
    set_selected(data, Some(ids[next].clone()));
    set_status(data, format!("seleccionado {}", ids[next]));
}

fn default_node(id: &str, kind: &str) -> Result<Value, String> {
    let node = match kind {
        "action" => json!({
            "id": id,
            "kind": "action",
            "config": { "action": { "kind": "delay", "milliseconds": 1 } }
        }),
        "condition" => json!({
            "id": id,
            "kind": "condition",
            "config": { "when": "$json.ok == true" }
        }),
        "switch" => json!({
            "id": id,
            "kind": "switch",
            "config": {
                "cases": [{ "when": "$json.ok == true", "port": "true" }],
                "defaultPort": "default"
            }
        }),
        "parallel" => json!({ "id": id, "kind": "parallel", "config": { "mode": "all" } }),
        "join" => json!({ "id": id, "kind": "join", "config": { "mode": "all" } }),
        "for_each" => json!({
            "id": id,
            "kind": "for_each",
            "config": {
                "items": "$json.items",
                "maxIterations": 3,
                "body": {
                    "version": 2,
                    "nodes": [{
                        "id": "body",
                        "kind": "action",
                        "config": { "action": { "kind": "delay", "milliseconds": 1 } }
                    }],
                    "edges": []
                }
            }
        }),
        "while" => json!({
            "id": id,
            "kind": "while",
            "config": {
                "condition": "$json.continue == true",
                "maxIterations": 3,
                "body": {
                    "version": 2,
                    "nodes": [{
                        "id": "body",
                        "kind": "action",
                        "config": { "action": { "kind": "delay", "milliseconds": 1 } }
                    }],
                    "edges": []
                }
            }
        }),
        "sub_workflow" => json!({
            "id": id,
            "kind": "sub_workflow",
            "config": { "workflowId": "wf_demo" }
        }),
        "approval" => json!({
            "id": id,
            "kind": "approval",
            "config": { "message": "Aprobar paso", "risk": "normal" }
        }),
        other => {
            return Err(format!(
                "kind desconocido {other:?} (action|condition|switch|parallel|join|for_each|while|sub_workflow|approval)"
            ));
        }
    };
    Ok(node)
}

fn delete_node(data: &mut Value, id: &str) {
    if let Some(nodes) = data.get_mut("nodes").and_then(Value::as_array_mut) {
        nodes.retain(|node| node.get("id").and_then(Value::as_str) != Some(id));
    }
    if let Some(edges) = data.get_mut("edges").and_then(Value::as_array_mut) {
        edges.retain(|edge| {
            edge.get("from").and_then(Value::as_str) != Some(id)
                && edge.get("to").and_then(Value::as_str) != Some(id)
        });
    }
    if let Some(positions) = data.get_mut("positions").and_then(Value::as_object_mut) {
        positions.remove(id);
    }
    data["selectedEdge"] = Value::Null;
    if selected_id(data).as_deref() == Some(id) {
        set_selected(data, node_ids(data).first().cloned());
    }
}

fn selected_edge(data: &Value) -> Option<usize> {
    data.get("selectedEdge")
        .and_then(Value::as_u64)
        .map(|n| n as usize)
}

fn cycle_edge(data: &mut Value) {
    let count = data
        .get("edges")
        .and_then(Value::as_array)
        .map(Vec::len)
        .unwrap_or(0);
    if count == 0 {
        data["selectedEdge"] = Value::Null;
        set_status(data, "sin aristas");
        return;
    }
    let next = match selected_edge(data) {
        Some(index) if index + 1 < count => Some(index + 1),
        _ => None,
    };
    data["selectedEdge"] = match next {
        Some(index) => json!(index),
        None => Value::Null,
    };
}

fn disconnect(data: &mut Value) -> Result<(), String> {
    let edges_len = data
        .get("edges")
        .and_then(Value::as_array)
        .map(Vec::len)
        .unwrap_or(0);
    let index = if let Some(index) = selected_edge(data) {
        (index < edges_len).then_some(index)
    } else {
        let from = selected_id(data).ok_or_else(|| "selecciona un nodo".to_string())?;
        data.get("edges")
            .and_then(Value::as_array)
            .and_then(|edges| {
                edges
                    .iter()
                    .rposition(|edge| edge.get("from").and_then(Value::as_str) == Some(&from))
            })
    };
    let Some(index) = index else {
        return Err("no hay arista que desconectar".into());
    };
    push_undo(data);
    if let Some(edges) = data.get_mut("edges").and_then(Value::as_array_mut) {
        edges.remove(index);
    }
    data["selectedEdge"] = Value::Null;
    Ok(())
}

fn add_node(data: &mut Value, text: &str) -> Result<String, String> {
    let mut parts = text.splitn(3, char::is_whitespace);
    let id = parts.next().unwrap_or("").trim();
    let kind = parts.next().unwrap_or("action").trim();
    let extra = parts.next().unwrap_or("").trim();
    if id.is_empty()
        || id.len() > 64
        || !id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
    {
        return Err("id inválido (1..=64 letras, números, _ o -)".into());
    }
    if node_index(data, id).is_some() {
        return Err(format!("ya existe el nodo {id}"));
    }
    let kind = if kind.is_empty() { "action" } else { kind };
    let mut node = default_node(id, kind)?;
    if !extra.is_empty() {
        let config: Value =
            serde_json::from_str(extra).map_err(|e| format!("config JSON inválido: {e}"))?;
        if !config.is_object() {
            return Err("la config debe ser un objeto JSON".into());
        }
        node["config"] = config;
    }
    push_undo(data);
    if let Some(nodes) = data.get_mut("nodes").and_then(Value::as_array_mut) {
        let index = nodes.len() as i64;
        nodes.push(node);
        let x = 4 + (index % 3) * 24;
        let y = 2 + (index / 3) * 4;
        set_position(data, id, x, y);
    }
    set_selected(data, Some(id.to_string()));
    Ok(format!("nodo {id} añadido"))
}

fn connect(data: &mut Value, text: &str) -> Result<String, String> {
    let Some((left, right)) = text.split_once("->") else {
        return Err("formato: origen[:puerto] -> destino".into());
    };
    let left = left.trim();
    let to = right.trim();
    let (from, port) = match left.split_once(':') {
        Some((from, port)) => (from.trim(), Some(port.trim()).filter(|p| !p.is_empty())),
        None => (left, None),
    };
    if from.is_empty() || to.is_empty() {
        return Err("origen y destino son obligatorios".into());
    }
    if from == to {
        return Err("una arista no puede unir un nodo consigo mismo".into());
    }
    if node_index(data, from).is_none() || node_index(data, to).is_none() {
        return Err("origen o destino no existe".into());
    }
    let duplicate = data
        .get("edges")
        .and_then(Value::as_array)
        .is_some_and(|edges| {
            edges.iter().any(|edge| {
                edge.get("from").and_then(Value::as_str) == Some(from)
                    && edge.get("to").and_then(Value::as_str) == Some(to)
                    && edge.get("fromPort").and_then(Value::as_str) == port
            })
        });
    if duplicate {
        return Err("la arista ya existe".into());
    }
    push_undo(data);
    let mut edge = serde_json::Map::new();
    edge.insert("from".into(), json!(from));
    if let Some(port) = port {
        edge.insert("fromPort".into(), json!(port));
    }
    edge.insert("to".into(), json!(to));
    if let Some(edges) = data.get_mut("edges").and_then(Value::as_array_mut) {
        edges.push(Value::Object(edge));
        let index = edges.len() - 1;
        data["selectedEdge"] = json!(index);
    }
    Ok(format!("arista {from} -> {to} añadida"))
}

fn edit_node(data: &mut Value, id: &str, text: &str) -> Result<String, String> {
    let mut parts = text.splitn(4, '|');
    let kind = parts.next().unwrap_or("").trim().to_string();
    let attempts = parts.next().unwrap_or("").trim().to_string();
    let timeout = parts.next().unwrap_or("").trim().to_string();
    let config = parts.next().unwrap_or("").trim().to_string();
    let index = node_index(data, id).ok_or_else(|| "el nodo ya no existe".to_string())?;
    let mut node = data["nodes"][index].clone();
    if !kind.is_empty() {
        node["kind"] = json!(kind);
    }
    if !attempts.is_empty() {
        let attempts: u32 = attempts
            .parse()
            .map_err(|_| "maxAttempts debe ser un entero".to_string())?;
        if !(1..=10).contains(&attempts) {
            return Err("maxAttempts debe estar entre 1 y 10".into());
        }
        let backoff = node
            .get("retry")
            .and_then(|retry| retry.get("backoffMs"))
            .and_then(Value::as_u64)
            .unwrap_or(100);
        node["retry"] = json!({ "maxAttempts": attempts, "backoffMs": backoff });
    }
    if !timeout.is_empty() {
        let timeout: u64 = timeout
            .parse()
            .map_err(|_| "timeoutMs debe ser un entero >= 0".to_string())?;
        if timeout == 0 {
            if let Some(object) = node.as_object_mut() {
                object.remove("timeoutMs");
            }
        } else {
            node["timeoutMs"] = json!(timeout);
        }
    }
    if !config.is_empty() {
        let parsed: Value =
            serde_json::from_str(&config).map_err(|e| format!("config JSON inválido: {e}"))?;
        if !parsed.is_object() {
            return Err("la config debe ser un objeto JSON".into());
        }
        node["config"] = parsed;
    }
    if !node.get("kind").is_some_and(Value::is_string) {
        return Err("kind inválido".into());
    }
    push_undo(data);
    if let Some(nodes) = data.get_mut("nodes").and_then(Value::as_array_mut) {
        nodes[index] = node;
    }
    Ok(format!("nodo {id} actualizado"))
}

fn move_node(data: &mut Value, dx: i64, dy: i64) {
    let Some(id) = selected_id(data) else {
        return;
    };
    let (x, y) = position(data, &id);
    push_undo(data);
    set_position(data, &id, (x + dx).max(0), (y + dy).max(0));
}

fn canvas_title(data: &Value) -> String {
    let name = data
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or("workflow");
    let revision = data.get("revision").and_then(Value::as_i64).unwrap_or(0);
    let approval = if data
        .get("approved")
        .and_then(Value::as_bool)
        .unwrap_or(false)
    {
        "aprobado"
    } else {
        "pendiente aprobación"
    };
    let dirty = if data.get("dirty").and_then(Value::as_bool).unwrap_or(false) {
        " · cambios sin guardar"
    } else {
        ""
    };
    format!("Canvas DAG · {name} · rev {revision} · {approval}{dirty}")
}

fn clip(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        text.to_string()
    } else {
        let mut clipped: String = text.chars().take(max.saturating_sub(1)).collect();
        clipped.push('…');
        clipped
    }
}

fn text_width(text: &str) -> usize {
    text.chars().count()
}

fn pad_right(text: &str, width: usize) -> String {
    let clipped: String = text.chars().take(width).collect();
    let len = text_width(&clipped);
    format!("{clipped}{}", " ".repeat(width.saturating_sub(len)))
}

fn box_top(id: &str, width: usize) -> String {
    let left = format!("╭─ {id} ");
    let inner = width.saturating_sub(text_width(&left) + 1);
    format!("{left}{}╮", "─".repeat(inner))
}

fn box_bottom(width: usize) -> String {
    format!("╰{}╯", "─".repeat(width.saturating_sub(2)))
}

fn box_mid(inner: &str, width: usize) -> String {
    format!("│ {} │", pad_right(inner, width.saturating_sub(4)))
}

fn node_attempts(node: &Value) -> u64 {
    node.pointer("/retry/maxAttempts")
        .and_then(Value::as_u64)
        .unwrap_or(1)
}

fn node_timeout(node: &Value) -> String {
    node.get("timeoutMs")
        .and_then(Value::as_u64)
        .map(|ms| format!(" timeout={ms}ms"))
        .unwrap_or_default()
}

fn canvas_lines(data: &Value, app: &App) -> Vec<SLine> {
    let theme = app.theme();
    let base = fg(theme.text.base);
    let muted = fg(theme.text.muted);
    let warning = fg(theme.text.feedback.warning.base);
    let success = fg(theme.text.feedback.success.base);
    let mut lines: Vec<SLine> = Vec::new();
    let status = data
        .get("status")
        .and_then(Value::as_str)
        .unwrap_or("listo");
    lines.push(SLine::new(vec![
        seg("● ", success),
        seg(format!("Estado: {}", clip(status, 120)), base),
    ]));
    let nodes = data
        .get("nodes")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let edges = data
        .get("edges")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    lines.push(SLine::new(vec![seg(
        format!("Nodos ({}) · Aristas ({})", nodes.len(), edges.len()),
        muted,
    )]));
    let selected = selected_id(data);
    let (term_w, term_h) = app.size;
    let mut xs: Vec<i64> = nodes
        .iter()
        .map(|node| {
            position(
                data,
                node.get("id").and_then(Value::as_str).unwrap_or("?"),
            )
            .0
        })
        .collect();
    xs.sort();
    xs.dedup();
    let mut ys: Vec<i64> = nodes
        .iter()
        .map(|node| {
            position(
                data,
                node.get("id").and_then(Value::as_str).unwrap_or("?"),
            )
            .1
        })
        .collect();
    ys.sort();
    ys.dedup();
    const BOX_W: usize = 22;
    let grid_w = xs.len() * BOX_W + xs.len().saturating_sub(1) * 2;
    let wide = term_w >= 72
        && term_h >= 18
        && !nodes.is_empty()
        && grid_w <= (term_w as usize).saturating_sub(6);
    if wide {
        for y in &ys {
            for part in 0..3usize {
                let mut segs: Vec<crate::ui::text::Seg> = Vec::new();
                for (col, x) in xs.iter().enumerate() {
                    if col > 0 {
                        segs.push(seg("  ", base));
                    }
                    let found = nodes.iter().find(|node| {
                        position(
                            data,
                            node.get("id").and_then(Value::as_str).unwrap_or("?"),
                        ) == (*x, *y)
                    });
                    match found {
                        Some(node) => {
                            let id = node.get("id").and_then(Value::as_str).unwrap_or("?");
                            let kind =
                                node.get("kind").and_then(Value::as_str).unwrap_or("action");
                            let style = if selected.as_deref() == Some(id) {
                                bold(warning)
                            } else {
                                muted
                            };
                            let attempts = node_attempts(node);
                            let timeout = node_timeout(node);
                            let text = match part {
                                0 => box_top(id, BOX_W),
                                1 => box_mid(
                                    &format!("{kind} @({x},{y}) intentos={attempts}{timeout}"),
                                    BOX_W,
                                ),
                                _ => box_bottom(BOX_W),
                            };
                            segs.push(seg(text, style));
                        }
                        None => segs.push(seg(" ".repeat(BOX_W), base)),
                    }
                }
                lines.push(SLine::new(segs));
            }
        }
        if let Some(id) = selected.as_deref() {
            if let Some(index) = node_index(data, id) {
                let config = data["nodes"][index]
                    .get("config")
                    .cloned()
                    .unwrap_or(Value::Null);
                lines.push(SLine::new(vec![seg(
                    format!("    config: {}", clip(&config.to_string(), 140)),
                    muted,
                )]));
            }
        }
    } else {
        for node in &nodes {
            let id = node.get("id").and_then(Value::as_str).unwrap_or("?");
            let kind = node.get("kind").and_then(Value::as_str).unwrap_or("action");
            let (x, y) = position(data, id);
            let is_selected = selected.as_deref() == Some(id);
            let marker = if is_selected { ">" } else { " " };
            let id_style = if is_selected { bold(warning) } else { bold(base) };
            lines.push(SLine::new(vec![
                seg(format!("{marker} "), if is_selected { warning } else { base }),
                seg(id.to_string(), id_style),
                seg(format!(" [{kind}] "), muted),
                seg(format!("@({x},{y})"), base),
                seg(
                    format!(" intentos={}{}", node_attempts(node), node_timeout(node)),
                    muted,
                ),
            ]));
            let config = node.get("config").cloned().unwrap_or(Value::Null);
            lines.push(SLine::new(vec![seg(
                format!("    config: {}", clip(&config.to_string(), 140)),
                muted,
            )]));
        }
    }
    if data
        .get("showInspector")
        .and_then(Value::as_bool)
        .unwrap_or(false)
    {
        if let Some(id) = selected.as_deref() {
            if let Some(index) = node_index(data, id) {
                lines.push(SLine::new(vec![seg("Inspector (JSON)", muted)]));
                let pretty = serde_json::to_string_pretty(&data["nodes"][index])
                    .unwrap_or_else(|_| "{}".to_string());
                for line in pretty.lines().take(40) {
                    lines.push(SLine::new(vec![seg(line.to_string(), base)]));
                }
            }
        }
    }
    if !edges.is_empty() {
        lines.push(SLine::new(vec![seg("Aristas", muted)]));
    }
    let selected_edge = selected_edge(data);
    for (index, edge) in edges.iter().enumerate() {
        let from = edge.get("from").and_then(Value::as_str).unwrap_or("?");
        let to = edge.get("to").and_then(Value::as_str).unwrap_or("?");
        let port = edge
            .get("fromPort")
            .and_then(Value::as_str)
            .unwrap_or("default");
        let is_selected = selected_edge == Some(index);
        let from_style = if is_selected { bold(warning) } else { base };
        lines.push(SLine::new(vec![
            seg(if is_selected { "> " } else { "  " }, from_style),
            seg(from.to_string(), from_style),
            seg(" -> ", muted),
            seg(to.to_string(), if is_selected { bold(warning) } else { base }),
            seg(format!(" [{port}]"), muted),
        ]));
    }
    lines.push(SLine::new(vec![seg(format!("Teclas: {HELP}"), muted)]));
    let id = data
        .get("workflowId")
        .and_then(Value::as_str)
        .unwrap_or("?");
    lines.push(SLine::new(vec![seg(format!("Workflow: {id}"), muted)]));
    lines
}

fn paint(app: &mut App, index: usize, data: Value) {
    let title = canvas_title(&data);
    let lines = canvas_lines(&data, app);
    if let Some(dialog) = app.dialogs.get_mut(index) {
        if dialog.purpose == "workflow-canvas" {
            dialog.body = Body::Text(Box::new(TextDialog::new(title, lines)));
            dialog.data = data;
        }
    }
    app.dirty = true;
}

fn mutate_canvas(app: &mut App, action: impl FnOnce(&mut Value) -> Result<String, String>) {
    let Some(index) = app
        .dialogs
        .iter()
        .position(|dialog| dialog.purpose == "workflow-canvas")
    else {
        return;
    };
    let mut data = app.dialogs[index].data.clone();
    if data.is_null() {
        return;
    }
    match action(&mut data) {
        Ok(message) => {
            if !message.is_empty() {
                set_status(&mut data, message);
            }
        }
        Err(error) => app.toast(Toast::new("error", &error)),
    }
    paint(app, index, data);
}

fn prompt(app: &mut App, purpose: &str, title: &str, initial: String, data: Value) {
    let mut dialog = Dialog::new(
        purpose,
        Body::Prompt(PromptDialog::new(title, "Enter para confirmar", &initial)),
    );
    dialog.data = data;
    app.dialogs.push(dialog);
    app.dirty = true;
}

/// Abre el canvas de un workflow cargando su grafo desde el servidor.
pub(super) fn open(app: &mut App, id: &str) {
    let client = app.client.clone();
    let workflow_id = id.to_string();
    let ui_id = id.to_string();
    app.call(
        async move { client.workflow_canvas(&workflow_id).await },
        move |app, value| {
            let workflow = value.get("workflow").cloned().unwrap_or(Value::Null);
            let name = value
                .get("name")
                .and_then(Value::as_str)
                .or_else(|| workflow.get("name").and_then(Value::as_str))
                .unwrap_or("workflow")
                .to_string();
            let revision = workflow
                .get("revision")
                .and_then(Value::as_i64)
                .unwrap_or(0);
            let approved = workflow
                .get("approved")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let enabled = workflow
                .get("enabled")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let graph = value.get("graph").cloned().unwrap_or_else(|| json!({}));
            let nodes = graph
                .get("nodes")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            let edges = graph
                .get("edges")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            let version = graph.get("version").and_then(Value::as_u64).unwrap_or(2);
            let mut data = json!({
                "workflowId": ui_id,
                "name": name,
                "revision": revision,
                "approved": approved,
                "enabled": enabled,
                "version": version,
                "nodes": nodes,
                "edges": edges,
                "positions": {},
                "selected": Value::Null,
                "selectedEdge": Value::Null,
                "showInspector": false,
                "undo": [],
                "redo": [],
                "dirty": false,
                "status": "Listo: edita con teclado y guarda con s",
            });
            ensure_positions(&mut data);
            let first_node = node_ids(&data).first().cloned();
            set_selected(&mut data, first_node);
            let title = canvas_title(&data);
            let lines = canvas_lines(&data, app);
            let mut dialog = Dialog::text("workflow-canvas", TextDialog::new(title, lines));
            dialog.data = data;
            app.open_dialog(dialog);
        },
    );
}

/// Teclas del canvas (V2). Las teclas de texto como `j/k` las consume el scroll.
pub(super) fn key(app: &mut App, key: &str) {
    match key {
        "q" => {
            app.close_dialog();
        }
        "n" => mutate_canvas(app, |data| {
            cycle_selection(data, 1);
            Ok(String::new())
        }),
        "m" => mutate_canvas(app, |data| {
            cycle_selection(data, -1);
            Ok(String::new())
        }),
        "h" => mutate_canvas(app, |data| {
            move_node(data, -2, 0);
            Ok("nodo movido".to_string())
        }),
        "l" => mutate_canvas(app, |data| {
            move_node(data, 2, 0);
            Ok("nodo movido".to_string())
        }),
        "y" => mutate_canvas(app, |data| {
            move_node(data, 0, -1);
            Ok("nodo movido".to_string())
        }),
        "b" => mutate_canvas(app, |data| {
            move_node(data, 0, 1);
            Ok("nodo movido".to_string())
        }),
        "i" => mutate_canvas(app, |data| {
            let current = data
                .get("showInspector")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            data["showInspector"] = json!(!current);
            Ok(if current {
                "inspector oculto"
            } else {
                "inspector visible"
            }
            .to_string())
        }),
        "a" => prompt(
            app,
            "workflow-canvas-add",
            "Añadir nodo: id kind [config JSON]",
            "nuevo action".to_string(),
            json!({ "action": "add" }),
        ),
        "c" => prompt(
            app,
            "workflow-canvas-connect",
            "Conectar: origen[:puerto] -> destino",
            String::new(),
            json!({ "action": "connect" }),
        ),
        "d" => {
            mutate_canvas(app, |data| {
                disconnect(data)?;
                Ok("arista desconectada".to_string())
            });
        }
        "o" => mutate_canvas(app, |data| {
            cycle_edge(data);
            Ok("arista seleccionada".to_string())
        }),
        "x" => mutate_canvas(app, |data| {
            let Some(id) = selected_id(data) else {
                return Err("selecciona un nodo".to_string());
            };
            push_undo(data);
            delete_node(data, &id);
            Ok(format!("nodo {id} borrado (u para deshacer)"))
        }),
        "f" => {
            let Some(index) = app
                .dialogs
                .iter()
                .position(|dialog| dialog.purpose == "workflow-canvas")
            else {
                return;
            };
            let data = app.dialogs[index].data.clone();
            let Some(id) = selected_id(&data) else {
                app.toast(Toast::new("warning", "Selecciona un nodo con n/m"));
                return;
            };
            let Some(node_index) = node_index(&data, &id) else {
                return;
            };
            let node = data["nodes"][node_index].clone();
            let kind = node.get("kind").and_then(Value::as_str).unwrap_or("action");
            let attempts = node
                .pointer("/retry/maxAttempts")
                .and_then(Value::as_u64)
                .unwrap_or(1);
            let timeout = node.get("timeoutMs").and_then(Value::as_u64).unwrap_or(0);
            let config = node.get("config").cloned().unwrap_or_else(|| json!({}));
            let initial = format!("{kind} | {attempts} | {timeout} | {config}");
            prompt(
                app,
                "workflow-canvas-edit",
                "Editar nodo: kind | intentos | timeoutMs | config JSON",
                initial,
                json!({ "action": "edit", "nodeId": id }),
            );
        }
        "u" => mutate_canvas(app, |data| {
            undo(data);
            Ok(data
                .get("status")
                .and_then(Value::as_str)
                .unwrap_or("deshecho")
                .to_string())
        }),
        "r" => mutate_canvas(app, |data| {
            redo(data);
            Ok(data
                .get("status")
                .and_then(Value::as_str)
                .unwrap_or("rehecho")
                .to_string())
        }),
        "s" => save(app),
        "v" => show_diff(app),
        "p" => approve(app),
        _ => {}
    }
}

fn save(app: &mut App) {
    let Some(index) = app
        .dialogs
        .iter()
        .position(|dialog| dialog.purpose == "workflow-canvas")
    else {
        return;
    };
    let data = app.dialogs[index].data.clone();
    let Some(id) = data
        .get("workflowId")
        .and_then(Value::as_str)
        .map(str::to_string)
    else {
        return;
    };
    let graph = json!({
        "version": data.get("version").and_then(Value::as_u64).unwrap_or(2),
        "nodes": data.get("nodes").cloned().unwrap_or_else(|| json!([])),
        "edges": data.get("edges").cloned().unwrap_or_else(|| json!([])),
    });
    let client = app.client.clone();
    app.call(
        async move { client.workflow_graph_save(&id, graph).await },
        |app, value| {
            let revision = value.get("revision").and_then(Value::as_i64).unwrap_or(0);
            let approved = value
                .get("approved")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            if let Some(index) = app
                .dialogs
                .iter()
                .position(|dialog| dialog.purpose == "workflow-canvas")
            {
                let mut data = app.dialogs[index].data.clone();
                data["revision"] = json!(revision);
                data["approved"] = json!(approved);
                data["dirty"] = json!(false);
                set_status(
                    &mut data,
                    format!("Guardado rev {revision}; v = diff, p = aprobar"),
                );
                paint(app, index, data);
            }
            app.toast(Toast::new(
                "info",
                &format!("Grafo guardado en revisión {revision} (pendiente de aprobar)"),
            ));
        },
    );
}

fn show_diff(app: &mut App) {
    let Some(index) = app
        .dialogs
        .iter()
        .position(|dialog| dialog.purpose == "workflow-canvas")
    else {
        return;
    };
    let data = app.dialogs[index].data.clone();
    let Some(id) = data
        .get("workflowId")
        .and_then(Value::as_str)
        .map(str::to_string)
    else {
        return;
    };
    let revision = data.get("revision").and_then(Value::as_i64).unwrap_or(0);
    if revision <= 1 {
        app.toast(Toast::new(
            "info",
            "Aún no hay revisión anterior para comparar",
        ));
        return;
    }
    let client = app.client.clone();
    app.call(
        async move {
            client
                .workflow_version_diff(&id, revision - 1, revision)
                .await
        },
        |app, value| {
            let mut lines = Vec::new();
            if value.is_null() {
                lines.push("Sin diferencias registradas".to_string());
            } else if let Some(diff_lines) = value.get("lines").and_then(Value::as_array) {
                for line in diff_lines {
                    if let Some(line) = line.as_str() {
                        lines.push(line.to_string());
                    }
                }
            } else {
                lines.push(value.to_string());
            }
            if lines.is_empty() {
                lines.push("Sin diferencias".to_string());
            }
            lines.push("q cierra el diff (vuelves al canvas)".to_string());
            let rendered: Vec<SLine> = lines
                .into_iter()
                .map(|line| {
                    let style = if line.starts_with('+') {
                        fg(app.theme().text.feedback.success.base)
                    } else if line.starts_with('-') {
                        fg(app.theme().text.feedback.error.base)
                    } else {
                        fg(app.theme().text.base)
                    };
                    SLine::new(vec![seg(line, style)])
                })
                .collect();
            let dialog = Dialog::text(
                "workflow-canvas-diff",
                TextDialog::new("Diff antes de aprobar", rendered),
            );
            app.dialogs.push(dialog);
            app.dirty = true;
        },
    );
}

fn approve(app: &mut App) {
    let Some(index) = app
        .dialogs
        .iter()
        .position(|dialog| dialog.purpose == "workflow-canvas")
    else {
        return;
    };
    let data = app.dialogs[index].data.clone();
    if data.get("dirty").and_then(Value::as_bool).unwrap_or(false) {
        app.toast(Toast::new(
            "warning",
            "Hay cambios sin guardar: pulsa s antes de aprobar",
        ));
        return;
    }
    if data
        .get("approved")
        .and_then(Value::as_bool)
        .unwrap_or(false)
    {
        app.toast(Toast::new("info", "La revisión actual ya está aprobada"));
        return;
    }
    let Some(id) = data
        .get("workflowId")
        .and_then(Value::as_str)
        .map(str::to_string)
    else {
        return;
    };
    let client = app.client.clone();
    app.call(
        async move {
            client
                .workflow_update(&id, json!({ "approved": true, "enabled": true }))
                .await
        },
        |app, _value| {
            if let Some(index) = app
                .dialogs
                .iter()
                .position(|dialog| dialog.purpose == "workflow-canvas")
            {
                let mut data = app.dialogs[index].data.clone();
                data["approved"] = json!(true);
                data["enabled"] = json!(true);
                set_status(&mut data, "Revisión aprobada y habilitada");
                paint(app, index, data);
            }
            app.toast(Toast::new("success", "Revisión aprobada"));
        },
    );
}

/// Resultado de los prompts del canvas. El prompt ya fue cerrado por el caller.
pub(super) fn submit(app: &mut App, purpose: &str, text: &str, prompt_data: &Value) {
    let Some(index) = app
        .dialogs
        .iter()
        .position(|dialog| dialog.purpose == "workflow-canvas")
    else {
        return;
    };
    let mut data = app.dialogs[index].data.clone();
    if data.is_null() {
        return;
    }
    let result = match purpose {
        "workflow-canvas-add" => add_node(&mut data, text),
        "workflow-canvas-connect" => connect(&mut data, text),
        "workflow-canvas-edit" => {
            let node_id = prompt_data
                .get("nodeId")
                .and_then(Value::as_str)
                .unwrap_or("");
            edit_node(&mut data, node_id, text)
        }
        _ => return,
    };
    match result {
        Ok(message) => set_status(&mut data, message),
        Err(error) => app.toast(Toast::new("error", &error)),
    }
    paint(app, index, data);
}

/// Teclas del diálogo de diff: q cierra el diff y vuelve al canvas.
pub(super) fn diff_key(app: &mut App, key: &str) {
    if key == "q" {
        app.close_dialog();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::tests::{app, render};

    fn data() -> Value {
        json!({
            "workflowId": "wf_1",
            "name": "Demo",
            "revision": 3,
            "approved": false,
            "nodes": [],
            "edges": [],
            "positions": {},
            "undo": [],
            "redo": [],
            "selected": Value::Null,
            "selectedEdge": Value::Null,
            "dirty": false,
        })
    }

    fn add(data: &mut Value, spec: &str) -> String {
        add_node(data, spec).unwrap()
    }

    #[test]
    fn default_nodes_cover_every_kind_and_reject_unknown() {
        let kinds = [
            "action",
            "condition",
            "switch",
            "parallel",
            "join",
            "for_each",
            "while",
            "sub_workflow",
            "approval",
        ];
        for kind in kinds {
            let node = default_node("n1", kind).unwrap();
            assert_eq!(node["id"], "n1");
            assert_eq!(node["kind"], kind);
            assert!(node["config"].is_object(), "{kind}");
        }
        let error = default_node("n1", "wat").unwrap_err();
        assert!(error.contains("kind desconocido"), "{error}");
    }

    #[test]
    fn add_connect_edit_delete_and_disconnect() {
        let mut d = data();
        assert_eq!(add(&mut d, "a action"), "nodo a añadido");
        assert_eq!(selected_id(&d).as_deref(), Some("a"));
        assert_eq!(node_ids(&d), vec!["a".to_string()]);
        assert!(d["positions"].get("a").is_some());
        add(&mut d, "b switch");
        assert!(
            add_node(&mut d, "a action")
                .unwrap_err()
                .contains("ya existe")
        );
        assert!(
            add_node(&mut d, "a! action")
                .unwrap_err()
                .contains("id inválido")
        );
        add(&mut d, r#"c action {"echo":true}"#);
        assert_eq!(d["nodes"][2]["config"]["echo"], json!(true));
        assert!(
            add_node(&mut d, "d action []")
                .unwrap_err()
                .contains("objeto JSON")
        );

        assert_eq!(connect(&mut d, "a -> b").unwrap(), "arista a -> b añadida");
        assert_eq!(
            connect(&mut d, "a:true -> b").unwrap(),
            "arista a -> b añadida"
        );
        assert!(connect(&mut d, "a -> b").unwrap_err().contains("ya existe"));
        assert!(
            connect(&mut d, "a -> a")
                .unwrap_err()
                .contains("consigo mismo")
        );
        assert!(connect(&mut d, "z -> b").unwrap_err().contains("no existe"));
        assert!(connect(&mut d, "a").unwrap_err().contains("formato"));

        assert_eq!(
            edit_node(&mut d, "a", r#"condition|3|250|{"when":"true"}"#).unwrap(),
            "nodo a actualizado"
        );
        assert_eq!(d["nodes"][0]["kind"], "condition");
        assert_eq!(d["nodes"][0]["retry"]["maxAttempts"], 3);
        assert_eq!(d["nodes"][0]["timeoutMs"], 250);
        assert!(
            edit_node(&mut d, "a", "action|0")
                .unwrap_err()
                .contains("entre 1 y 10")
        );
        assert!(
            edit_node(&mut d, "a", "action|x")
                .unwrap_err()
                .contains("entero")
        );
        edit_node(&mut d, "a", "action||0").unwrap();
        assert!(d["nodes"][0].get("timeoutMs").is_none());
        assert!(
            edit_node(&mut d, "zzz", "action")
                .unwrap_err()
                .contains("no existe")
        );

        d["selectedEdge"] = json!(0);
        disconnect(&mut d).unwrap();
        assert_eq!(d["edges"].as_array().unwrap().len(), 1);

        delete_node(&mut d, "a");
        assert_eq!(node_ids(&d), vec!["b".to_string(), "c".to_string()]);
        assert!(d["edges"].as_array().unwrap().is_empty());
        assert!(d["positions"].get("a").is_none());
    }

    #[test]
    fn selection_cycles_and_undo_redo_restore_positions() {
        let mut d = data();
        add(&mut d, "a action");
        add(&mut d, "b action");
        add(&mut d, "c action");
        assert_eq!(selected_id(&d).as_deref(), Some("c"));
        cycle_selection(&mut d, 1);
        assert_eq!(selected_id(&d).as_deref(), Some("a"));
        cycle_selection(&mut d, -1);
        assert_eq!(selected_id(&d).as_deref(), Some("c"));
        cycle_selection(&mut d, -1);
        assert_eq!(selected_id(&d).as_deref(), Some("b"));

        connect(&mut d, "a -> b").unwrap();
        connect(&mut d, "b -> c").unwrap();
        d["selectedEdge"] = json!(0);
        cycle_edge(&mut d);
        assert_eq!(selected_edge(&d), Some(1));
        cycle_edge(&mut d);
        assert_eq!(selected_edge(&d), None);
        let mut empty = data();
        cycle_edge(&mut empty);
        assert_eq!(empty["status"], "sin aristas");

        set_selected(&mut d, Some("a".into()));
        let before = position(&d, "a");
        move_node(&mut d, 5, 3);
        assert_eq!(position(&d, "a"), (before.0 + 5, before.1 + 3));
        undo(&mut d);
        assert_eq!(position(&d, "a"), before);
        redo(&mut d);
        assert_eq!(position(&d, "a"), (before.0 + 5, before.1 + 3));

        d["undo"] = json!([]);
        d["redo"] = json!([]);
        undo(&mut d);
        assert_eq!(d["status"], "nada que deshacer");
        redo(&mut d);
        assert_eq!(d["status"], "nada que rehacer");
    }

    #[test]
    fn ensure_positions_fills_missing_grid_slots_and_keeps_existing() {
        let mut d = data();
        d["nodes"] = json!([{"id":"a"},{"id":"b"},{"id":"c"},{"id":"d"}]);
        d["positions"] = json!({"a":[9,9]});
        ensure_positions(&mut d);
        assert_eq!(position(&d, "a"), (9, 9));
        assert_eq!(position(&d, "b"), (28, 2));
        assert_eq!(position(&d, "c"), (52, 2));
        assert_eq!(position(&d, "d"), (4, 6));
    }

    #[test]
    fn canvas_title_reports_revision_approval_and_dirty_state() {
        let mut d = data();
        d["approved"] = json!(true);
        d["dirty"] = json!(true);
        assert_eq!(
            canvas_title(&d),
            "Canvas DAG · Demo · rev 3 · aprobado · cambios sin guardar"
        );
        assert_eq!(
            canvas_title(&json!({})),
            "Canvas DAG · workflow · rev 0 · pendiente aprobación"
        );
    }

    #[test]
    fn canvas_lines_render_nodes_edges_inspector_and_help() {
        let mut d = data();
        add(&mut d, "a action");
        add(&mut d, "b condition");
        connect(&mut d, "a:true -> b").unwrap();
        set_selected(&mut d, Some("a".into()));
        d["showInspector"] = json!(true);
        d["status"] = json!("guardado");
        let mut app = app();
        // Wide terminal: spatial boxes.
        let joined = canvas_lines(&d, &app)
            .iter()
            .map(SLine::text)
            .collect::<Vec<_>>()
            .join("\n");
        assert!(joined.contains("Estado: guardado"), "{joined}");
        assert!(joined.contains("Nodos (2) · Aristas (1)"), "{joined}");
        assert!(joined.contains("╭─ a"), "{joined}");
        assert!(joined.contains("action @(4,2) intentos=1"), "{joined}");
        assert!(joined.contains("╰"), "{joined}");
        assert!(joined.contains("config:"), "{joined}");
        assert!(joined.contains("Inspector (JSON)"), "{joined}");
        assert!(joined.contains("a -> b [true]"), "{joined}");
        assert!(joined.contains("Teclas:"), "{joined}");
        assert!(joined.contains("Workflow: wf_1"), "{joined}");

        // Compact terminal (minimum 40x12): single-line chips.
        app.size = (40, 12);
        let joined = canvas_lines(&d, &app)
            .iter()
            .map(SLine::text)
            .collect::<Vec<_>>()
            .join("\n");
        assert!(joined.contains("> a [action] @(4,2) intentos=1"), "{joined}");
    }

    #[test]
    fn paint_renders_canvas_dialog_at_40x12() {
        let mut app = app();
        let mut d = data();
        add(&mut d, "a action");
        add(&mut d, "b action");
        connect(&mut d, "a -> b").unwrap();
        app.dialogs.push(Dialog::new(
            "workflow-canvas",
            Body::Text(Box::new(TextDialog::new("Canvas", vec![]))),
        ));
        app.size = (40, 12);
        paint(&mut app, 0, d);
        assert_eq!(app.dialogs[0].purpose, "workflow-canvas");
        assert!(matches!(&app.dialogs[0].body, Body::Text(_)));
        let rendered = render(&mut app, 40, 12).join("\n");
        assert!(rendered.contains("Canvas DAG"), "{rendered}");
        assert!(rendered.contains("Nodos (2)"), "{rendered}");
        assert!(rendered.contains("> a [action]"), "{rendered}");
    }
}
