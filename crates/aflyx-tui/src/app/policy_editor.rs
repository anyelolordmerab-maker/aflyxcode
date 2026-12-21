//! Editor visual de la política del sandbox (V5): campos navegables con el
//! teclado, toggles, edición de valores, preview del diff y confirmación.
//! Sin ratón ni Ctrl/Alt obligatorios; usable desde 40x12.

use super::{App, Toast};
use crate::ui::dialog::{Body, Dialog, PromptDialog, TextDialog};
use crate::ui::text::{SLine, bold, fg, seg};
use serde_json::{Map, Value, json};

const FIELDS: &[(&str, &str)] = &[
    ("profile", "perfil"),
    ("allowNetwork", "red"),
    ("requireIsolation", "exigir aislamiento"),
    ("minimalEnvironment", "entorno mínimo"),
    ("protectPolicyFiles", "proteger policy.json"),
    ("maxRuntimeSeconds", "runtime máx (s)"),
    ("maxOutputBytes", "salida máx (bytes)"),
    ("limits.maxOpenFiles", "archivos abiertos"),
    ("limits.cpuSeconds", "CPU (s)"),
    ("limits.addressSpaceBytes", "memoria virtual"),
    ("limits.maxProcesses", "procesos máx"),
];

fn pointer_for(path: &str) -> String {
    format!("/{}", path.replace('.', "/"))
}

fn get_path<'a>(root: &'a Value, path: &str) -> Option<&'a Value> {
    root.pointer(&pointer_for(path))
}

fn set_path(root: &mut Value, path: &str, value: Value) {
    let parts: Vec<&str> = path.split('.').collect();
    fn set_into(current: &mut Value, parts: &[&str], value: Value) {
        if parts.len() == 1 {
            if let Some(object) = current.as_object_mut() {
                let key = parts[0].to_string();
                if value.is_null() {
                    object.remove(&key);
                } else {
                    object.insert(key, value);
                }
            }
            return;
        }
        if !current.is_object() {
            *current = json!({});
        }
        let key = parts[0].to_string();
        let next = current
            .as_object_mut()
            .expect("object just ensured")
            .entry(key)
            .or_insert_with(|| json!({}));
        set_into(next, &parts[1..], value);
    }
    set_into(root, &parts, value);
}

fn selected(data: &Value) -> usize {
    data.get("selected").and_then(Value::as_u64).unwrap_or(0) as usize
}

fn display_value(value: Option<&Value>) -> String {
    match value {
        Some(Value::Bool(true)) => "on".to_string(),
        Some(Value::Bool(false)) => "off".to_string(),
        Some(Value::Null) | None => "—".to_string(),
        Some(Value::Number(n)) => {
            let n = n.as_i64().unwrap_or(0);
            if (1_000_000_000..).contains(&n) {
                format!("{} GiB", n / 1_073_741_824)
            } else {
                n.to_string()
            }
        }
        Some(other) => other.to_string(),
    }
}

fn adjust(data: &mut Value, delta: i64) {
    let index = selected(data).min(FIELDS.len() - 1);
    let path = FIELDS[index].0;
    let config = data.get_mut("config").expect("editor config");
    let current = get_path(config, path).cloned().unwrap_or(Value::Null);
    let next: Value = match path {
        "profile" => {
            let is_strict = current.as_str() == Some("strict");
            json!(if is_strict { "workspace" } else { "strict" })
        }
        "allowNetwork" | "requireIsolation" | "minimalEnvironment" | "protectPolicyFiles" => {
            json!(!current.as_bool().unwrap_or(false))
        }
        "maxRuntimeSeconds" => {
            let v = current.as_i64().unwrap_or(300);
            json!((v + delta * 60).clamp(10, 86_400))
        }
        "maxOutputBytes" => {
            let v = current.as_i64().unwrap_or(8 * 1024 * 1024);
            json!((v + delta * 1024 * 1024).clamp(1024 * 1024, 64 * 1024 * 1024))
        }
        "limits.maxOpenFiles" => {
            let v = current.as_i64().unwrap_or(4096);
            json!((v + delta * 512).clamp(64, 65_536))
        }
        "limits.maxProcesses" => {
            let v = current.as_i64().unwrap_or(4096);
            json!((v + delta * 512).clamp(16, 65_536))
        }
        "limits.cpuSeconds" => {
            let options: [Option<i64>; 4] = [None, Some(30), Some(120), Some(600)];
            let at = options
                .iter()
                .position(|o| *o == current.as_i64())
                .unwrap_or(0);
            let next = (at as i64 + delta.signum()).clamp(0, 3) as usize;
            match options[next] {
                Some(v) => json!(v),
                None => Value::Null,
            }
        }
        "limits.addressSpaceBytes" => {
            let options: [Option<i64>; 4] = [None, Some(1 << 30), Some(4 << 30), Some(8 << 30)];
            let at = options
                .iter()
                .position(|o| *o == current.as_i64())
                .unwrap_or(0);
            let next = (at as i64 + delta.signum()).clamp(0, 3) as usize;
            match options[next] {
                Some(v) => json!(v),
                None => Value::Null,
            }
        }
        _ => current,
    };
    set_path(config, path, next);
    data["status"] = json!("sin guardar");
}

fn patch_from(before: &Value, after: &Value) -> Value {
    fn diff_into(before: &Value, after: &Value, out: &mut Map<String, Value>) {
        if let (Some(b), Some(a)) = (before.as_object(), after.as_object()) {
            let mut keys: Vec<&String> = b.keys().collect();
            keys.extend(a.keys().filter(|k| !b.contains_key(*k)));
            for key in keys {
                if key == "integritySha256" {
                    continue;
                }
                match (b.get(key), a.get(key)) {
                    (Some(Value::Object(_)), Some(Value::Object(_))) => {
                        let mut sub = Map::new();
                        diff_into(b.get(key).unwrap(), a.get(key).unwrap(), &mut sub);
                        if !sub.is_empty() {
                            out.insert(key.clone(), Value::Object(sub));
                        }
                    }
                    (_, Some(av)) if b.get(key) != Some(av) => {
                        out.insert(key.clone(), av.clone());
                    }
                    (Some(_), None) => {
                        out.insert(key.clone(), Value::Null);
                    }
                    _ => {}
                }
            }
        }
    }
    let mut patch = Map::new();
    diff_into(before, after, &mut patch);
    Value::Object(patch)
}

fn diff_lines(before: &Value, after: &Value) -> Vec<String> {
    fn walk(before: &Value, after: &Value, path: &str, out: &mut Vec<String>) {
        match (before, after) {
            (Value::Object(b), Value::Object(a)) => {
                let mut keys: Vec<&String> = b.keys().collect();
                keys.extend(a.keys().filter(|k| !b.contains_key(*k)));
                for key in keys {
                    if key == "integritySha256" {
                        continue;
                    }
                    let child = if path.is_empty() {
                        key.clone()
                    } else {
                        format!("{path}.{key}")
                    };
                    walk(
                        b.get(key).unwrap_or(&Value::Null),
                        a.get(key).unwrap_or(&Value::Null),
                        &child,
                        out,
                    );
                }
            }
            _ => {
                if before != after {
                    let clip = |v: &Value| -> String {
                        let text = v.to_string();
                        text.chars().take(80).collect()
                    };
                    out.push(format!("  {path}: {} -> {}", clip(before), clip(after)));
                }
            }
        }
    }
    let mut out = Vec::new();
    walk(before, after, "", &mut out);
    out
}

fn editor_title(data: &Value) -> String {
    let profile = data
        .pointer("/config/profile")
        .and_then(Value::as_str)
        .unwrap_or("workspace");
    let dirty = patch_from(
        data.get("original").unwrap_or(&Value::Null),
        data.get("config").unwrap_or(&Value::Null),
    );
    let dirty = !dirty.as_object().map(|o| o.is_empty()).unwrap_or(true);
    format!(
        "Política · {profile}{}",
        if dirty { " · sin guardar" } else { "" }
    )
}

fn editor_lines(app: &App, data: &Value) -> Vec<SLine> {
    let theme = app.theme();
    let base = fg(theme.text.base);
    let muted = fg(theme.text.muted);
    let warning = fg(theme.text.feedback.warning.base);
    let success = fg(theme.text.feedback.success.base);
    let config = data.get("config").cloned().unwrap_or_else(|| json!({}));
    let status = data
        .get("status")
        .and_then(Value::as_str)
        .unwrap_or("listo");
    let mut lines = vec![
        SLine::new(vec![seg("● ", success), seg(status.to_string(), base)]),
        SLine::new(vec![seg(
            format!(
                "directorio: {}",
                data.get("directory").and_then(Value::as_str).unwrap_or("")
            ),
            muted,
        )]),
        SLine::new(vec![seg(
            "CAMPOS · j/k mover · espacio/+/- ajustar · e valor · p diff · y confirmar · q cerrar",
            muted,
        )]),
    ];
    let at = selected(data);
    for (index, (path, label)) in FIELDS.iter().enumerate() {
        let marker = if index == at { ">" } else { " " };
        let style = if index == at { bold(warning) } else { base };
        lines.push(SLine::new(vec![
            seg(format!("{marker} "), style),
            seg((*label).to_string(), style),
            seg(" = ", muted),
            seg(display_value(get_path(&config, path)), style),
        ]));
    }
    lines
}

fn paint(app: &mut App, index: usize, data: Value) {
    let title = editor_title(&data);
    let lines = editor_lines(app, &data);
    if let Some(dialog) = app.dialogs.get_mut(index) {
        if dialog.purpose == "policy-editor" {
            dialog.body = Body::Text(Box::new(TextDialog::new(title, lines)));
            dialog.data = data;
        }
    }
    app.dirty = true;
}

fn mutate_editor(app: &mut App, action: impl FnOnce(&mut Value)) {
    let Some(index) = app
        .dialogs
        .iter()
        .position(|dialog| dialog.purpose == "policy-editor")
    else {
        return;
    };
    let mut data = app.dialogs[index].data.clone();
    action(&mut data);
    paint(app, index, data);
}

fn open_preview(app: &mut App) {
    let Some(index) = app
        .dialogs
        .iter()
        .position(|dialog| dialog.purpose == "policy-editor")
    else {
        return;
    };
    let data = app.dialogs[index].data.clone();
    let before = data.get("original").cloned().unwrap_or(Value::Null);
    let after = data.get("config").cloned().unwrap_or(Value::Null);
    let patch = patch_from(&before, &after);
    let mut lines: Vec<String> = Vec::new();
    if patch.as_object().map(|o| o.is_empty()).unwrap_or(true) {
        lines.push("  (sin cambios)".to_string());
    } else {
        lines.extend(diff_lines(&before, &after));
    }
    lines.push(String::new());
    lines.push("y aplicar · q volver".to_string());
    let mut preview_lines: Vec<SLine> = lines
        .iter()
        .map(|line| SLine::new(vec![seg(line.clone(), fg(app.theme().text.base))]))
        .collect();
    if preview_lines.is_empty() {
        preview_lines.push(SLine::new(vec![seg("preview", fg(app.theme().text.muted))]));
    }
    let mut dialog = Dialog::new(
        "policy-editor-preview",
        Body::Text(Box::new(TextDialog::new(
            "Policy diff · revisión",
            preview_lines,
        ))),
    );
    dialog.data = json!({
        "directory": data.get("directory").cloned().unwrap_or(Value::Null),
        "patch": patch,
        "config": after,
        "original": before,
    });
    app.dialogs.push(dialog);
    app.dirty = true;
}

fn apply_preview(app: &mut App) {
    let Some(preview) = app
        .dialogs
        .iter()
        .position(|dialog| dialog.purpose == "policy-editor-preview")
    else {
        return;
    };
    let data = app.dialogs[preview].data.clone();
    app.close_dialog();
    let directory = data
        .get("directory")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let patch = data.get("patch").cloned().unwrap_or_else(|| json!({}));
    let client = app.client.clone();
    app.call(
        async move { client.security_policy_update(&directory, patch).await },
        |app, value| {
            let sandbox = value.get("sandbox").cloned().unwrap_or_else(|| json!({}));
            let audit_id = value.get("auditId").cloned().unwrap_or(Value::Null);
            mutate_editor(app, |editor| {
                editor["original"] = sandbox.clone();
                editor["config"] = sandbox;
                editor["status"] = json!(format!("guardado · auditoría {audit_id}"));
            });
        },
    );
}

pub(super) fn open(app: &mut App) {
    let client = app.client.clone();
    app.call(
        async move { client.security_policy().await },
        |app, value| {
            let directory = value
                .get("directory")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let sandbox = value.get("sandbox").cloned().unwrap_or_else(|| json!({}));
            let data = json!({
                "directory": directory,
                "original": sandbox.clone(),
                "config": sandbox,
                "selected": 0,
                "status": "listo",
            });
            let mut dialog = Dialog::new(
                "policy-editor",
                Body::Text(Box::new(TextDialog::new(
                    editor_title(&data),
                    editor_lines(app, &data),
                ))),
            );
            dialog.data = data;
            app.dialogs.push(dialog);
            app.dirty = true;
        },
    );
}

pub(super) fn key(app: &mut App, key_name: &str) {
    match key_name {
        "q" => app.close_dialog(),
        "j" | "down" => mutate_editor(app, |data| {
            let count = FIELDS.len() as u64;
            let next = (selected(data) as u64 + 1) % count;
            data["selected"] = json!(next);
        }),
        "k" | "up" => mutate_editor(app, |data| {
            let count = FIELDS.len() as u64;
            let next = (selected(data) as u64 + count - 1) % count;
            data["selected"] = json!(next);
        }),
        " " | "+" => mutate_editor(app, |data| adjust(data, 1)),
        "-" => mutate_editor(app, |data| adjust(data, -1)),
        "e" => {
            let Some(index) = app
                .dialogs
                .iter()
                .position(|dialog| dialog.purpose == "policy-editor")
            else {
                return;
            };
            let data = app.dialogs[index].data.clone();
            let path = FIELDS[selected(&data).min(FIELDS.len() - 1)].0;
            let current = get_path(data.get("config").unwrap_or(&Value::Null), path)
                .cloned()
                .unwrap_or(Value::Null);
            let mut prompt_data = data.clone();
            prompt_data["editPath"] = json!(path);
            let mut dialog = Dialog::new(
                "policy-editor-edit",
                Body::Prompt(PromptDialog::new(
                    &format!("Valor para {path} (JSON o texto):"),
                    "",
                    &current.to_string(),
                )),
            );
            dialog.data = prompt_data;
            app.dialogs.push(dialog);
            app.dirty = true;
        }
        "p" | "y" => open_preview(app),
        _ => {}
    }
}

pub(super) fn preview_key(app: &mut App, key_name: &str) {
    match key_name {
        "y" => apply_preview(app),
        "q" => app.close_dialog(),
        _ => {}
    }
}

pub(super) fn submit_edit(app: &mut App, text: &str, prompt_data: &Value) {
    let path = prompt_data
        .get("editPath")
        .and_then(Value::as_str)
        .unwrap_or("profile")
        .to_string();
    let trimmed = text.trim();
    let value: Value = match trimmed {
        "on" | "true" | "sí" | "si" => json!(true),
        "off" | "false" | "no" => json!(false),
        _ => serde_json::from_str(trimmed).unwrap_or_else(|_| Value::String(trimmed.to_string())),
    };
    let valid = match (path.as_str(), &value) {
        ("profile", Value::String(s)) => s == "workspace" || s == "strict",
        (
            "allowNetwork" | "requireIsolation" | "minimalEnvironment" | "protectPolicyFiles",
            Value::Bool(_),
        ) => true,
        ("maxRuntimeSeconds" | "maxOutputBytes", Value::Number(_)) => true,
        (_, Value::Null) => true,
        _ => {
            matches!(
                path.as_str(),
                "limits.cpuSeconds" | "limits.addressSpaceBytes"
            )
        }
    };
    if !valid {
        app.toast(Toast::new("warning", format!("valor inválido para {path}")));
        return;
    }
    mutate_editor(app, |data| {
        let config = data.get_mut("config").expect("editor config");
        set_path(config, &path, value);
        data["status"] = json!("sin guardar");
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::tests::app;

    fn sample() -> Value {
        json!({
            "directory": "/tmp/ws",
            "original": {"profile": "workspace", "allowNetwork": false, "limits": {"maxOpenFiles": 4096}},
            "config": {"profile": "workspace", "allowNetwork": false, "limits": {"maxOpenFiles": 4096}},
            "selected": 0,
            "status": "listo",
        })
    }

    #[test]
    fn adjust_toggles_cycles_and_steps() {
        let mut data = sample();
        adjust(&mut data, 1);
        assert_eq!(data["config"]["profile"], "strict");
        data["selected"] = json!(1);
        adjust(&mut data, 1);
        assert_eq!(data["config"]["allowNetwork"], true);
        data["selected"] = json!(5);
        adjust(&mut data, 1);
        assert_eq!(data["config"]["maxRuntimeSeconds"], 360);
        data["selected"] = json!(7);
        adjust(&mut data, -1);
        assert_eq!(data["config"]["limits"]["maxOpenFiles"], 3584);
    }

    #[test]
    fn patch_and_diff_skip_integrity() {
        let before = json!({"profile": "workspace", "integritySha256": "abc"});
        let after = json!({"profile": "strict", "integritySha256": "def"});
        let patch = patch_from(&before, &after);
        assert_eq!(patch, json!({"profile": "strict"}));
        let lines = diff_lines(&before, &after);
        assert!(lines.iter().any(|l| l.contains("profile")), "{lines:?}");
        assert!(!lines.iter().any(|l| l.contains("integrity")), "{lines:?}");
    }

    #[test]
    fn editor_keys_navigate_toggle_and_preview() {
        let mut app = app();
        let data = sample();
        let mut dialog = Dialog::new(
            "policy-editor",
            Body::Text(Box::new(TextDialog::new(
                "t".to_string(),
                editor_lines(&app, &data),
            ))),
        );
        dialog.data = data;
        app.dialogs.push(dialog);
        key(&mut app, "j");
        assert_eq!(app.dialogs[0].data["selected"], 1);
        key(&mut app, " ");
        assert_eq!(app.dialogs[0].data["config"]["allowNetwork"], true);
        key(&mut app, "p");
        assert!(
            app.dialogs
                .iter()
                .any(|d| d.purpose == "policy-editor-preview")
        );
    }
}
