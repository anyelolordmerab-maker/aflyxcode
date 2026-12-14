//! Catálogo de acciones de teclado con paridad 1:1 con el registro del rival.
//!
//! La tabla vive en `keybinds_rival.tsv` (nombre, teclas por defecto,
//! descripción) y es la fuente de verdad para el binding por defecto, el
//! diálogo de keybinds y el despacho por nombre. Incluye las acciones que el
//! rival deja sin tecla (`none`): existen, son remapeables y tienen efecto.

use crossterm::event::{KeyCode, KeyModifiers};
use std::sync::LazyLock;

/// Una acción del registro: nombre canónico, teclas por defecto (lista
/// separada por comas tal cual la publica el rival) y descripción.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ActionSpec {
    pub name: &'static str,
    pub keys: &'static str,
    pub description: &'static str,
}

const TABLE: &str = include_str!("keybinds_rival.tsv");

/// Algunas entradas del registro vienen como objeto (`{ key: "ctrl+v", … }`);
/// extrae la tecla real para que el catálogo sea uniforme.
fn normalize_keys(keys: &'static str) -> &'static str {
    if let Some(start) = keys.find("key: \"") {
        let rest = &keys[start + 6..];
        if let Some(end) = rest.find('"') {
            return &rest[..end];
        }
    }
    keys
}

/// Las 250 acciones, en el orden del registro del rival.
pub static ACTIONS: LazyLock<Vec<ActionSpec>> = LazyLock::new(|| {
    TABLE
        .lines()
        .filter_map(|line| {
            let mut parts = line.splitn(3, '\t');
            let name = parts.next()?.trim();
            let keys = normalize_keys(parts.next()?.trim().trim_matches('"'));
            let description = parts.next().unwrap_or("").trim();
            if name.is_empty() {
                return None;
            }
            Some(ActionSpec {
                name,
                keys,
                description,
            })
        })
        .collect()
});

/// Devuelve la especificación de una acción por su nombre canónico.
pub fn spec(action: &str) -> Option<&'static ActionSpec> {
    ACTIONS.iter().find(|entry| entry.name == action)
}

/// Parsea una tecla como `ctrl+shift+k`, `alt+return`, `f2`, `space` o un
/// carácter suelto. Devuelve `None` para `none`, para `<leader>…` y para
/// secuencias multi-carácter tipo `gg` (esas las resuelve el contexto).
pub fn parse_key(token: &str) -> Option<(KeyCode, KeyModifiers)> {
    let token = token.trim();
    if token.is_empty() || token.eq_ignore_ascii_case("none") || token.starts_with("<leader>") {
        return None;
    }
    let mut modifiers = KeyModifiers::NONE;
    let mut rest = token;
    loop {
        let lower = rest.to_ascii_lowercase();
        if let Some(tail) = lower.strip_prefix("ctrl+") {
            modifiers |= KeyModifiers::CONTROL;
            rest = &rest[rest.len() - tail.len()..];
        } else if let Some(tail) = lower.strip_prefix("alt+") {
            modifiers |= KeyModifiers::ALT;
            rest = &rest[rest.len() - tail.len()..];
        } else if let Some(tail) = lower.strip_prefix("shift+") {
            modifiers |= KeyModifiers::SHIFT;
            rest = &rest[rest.len() - tail.len()..];
        } else if let Some(tail) = lower
            .strip_prefix("super+")
            .or_else(|| lower.strip_prefix("meta+"))
            .or_else(|| lower.strip_prefix("cmd+"))
        {
            modifiers |= KeyModifiers::SUPER;
            rest = &rest[rest.len() - tail.len()..];
        } else {
            break;
        }
    }
    let lower = rest.to_ascii_lowercase();
    let code = match lower.as_str() {
        "escape" | "esc" => KeyCode::Esc,
        "return" | "enter" => KeyCode::Enter,
        "tab" => KeyCode::Tab,
        "backspace" | "bs" => KeyCode::Backspace,
        "delete" | "del" => KeyCode::Delete,
        "insert" | "ins" => KeyCode::Insert,
        "space" => KeyCode::Char(' '),
        "up" => KeyCode::Up,
        "down" => KeyCode::Down,
        "left" => KeyCode::Left,
        "right" => KeyCode::Right,
        "home" => KeyCode::Home,
        "end" => KeyCode::End,
        "pageup" | "pgup" => KeyCode::PageUp,
        "pagedown" | "pgdn" => KeyCode::PageDown,
        _ => {
            if let Some(number) = lower
                .strip_prefix('f')
                .and_then(|number| number.parse::<u8>().ok())
                .filter(|number| (1..=24).contains(number))
            {
                return Some((KeyCode::F(number), modifiers));
            }
            let mut chars = rest.chars();
            let first = chars.next()?;
            if chars.next().is_some() {
                // Secuencias como `gg`: no son una tecla única.
                return None;
            }
            KeyCode::Char(first)
        }
    };
    Some((code, modifiers))
}

/// Binding por defecto de una acción, tal cual el registro del rival. Las
/// acciones con `<leader>` o `none` devuelven `None`: su tecla se resuelve en
/// el contexto (modo leader o remapeo del usuario).
pub fn default_binding(action: &str) -> Option<(KeyCode, KeyModifiers)> {
    let entry = spec(action)?;
    if entry.keys.eq_ignore_ascii_case("none") {
        return None;
    }
    entry
        .keys
        .split(',')
        .filter(|token| !token.trim().starts_with("<leader>"))
        .find_map(parse_key)
}

/// Tecla que sigue a `<leader>` para una acción (p. ej. `<leader>t` → `t`).
pub fn leader_binding(action: &str) -> Option<(KeyCode, KeyModifiers)> {
    let entry = spec(action)?;
    entry.keys.split(',').find_map(|token| {
        let token = token.trim();
        token.strip_prefix("<leader>").and_then(parse_key)
    })
}

/// Acción asociada a una tecla dentro del modo leader. Si dos acciones
/// comparten la misma tecla gana la última del registro (el mismo criterio de
/// resolución que aplica el rival al cargar el keymap).
pub fn action_for_leader(code: KeyCode, modifiers: KeyModifiers) -> Option<&'static str> {
    ACTIONS.iter().rev().find_map(|entry| {
        let (leader_code, leader_mods) = leader_binding(entry.name)?;
        if leader_code == code && leader_mods == modifiers {
            Some(entry.name)
        } else {
            None
        }
    })
}

/// Todas las teclas por defecto de una acción (para mostrarlas en el diálogo).
pub fn keys_for(action: &str) -> &'static str {
    spec(action).map(|entry| entry.keys).unwrap_or("none")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalogo_tiene_las_250_acciones() {
        assert_eq!(ACTIONS.len(), 250, "acciones: {}", ACTIONS.len());
        let unique: std::collections::BTreeSet<&str> =
            ACTIONS.iter().map(|entry| entry.name).collect();
        assert_eq!(unique.len(), ACTIONS.len(), "hay nombres duplicados");
    }

    #[test]
    fn cada_accion_tiene_descripcion_y_binding_valido() {
        for entry in ACTIONS.iter() {
            assert!(
                !entry.description.is_empty(),
                "{} sin descripción",
                entry.name
            );
            if entry.keys.eq_ignore_ascii_case("none") {
                continue;
            }
            let parseable = entry.keys.split(',').any(|token| {
                let token = token.trim();
                token.starts_with("<leader>") || parse_key(token).is_some()
            });
            assert!(
                parseable,
                "{} tiene teclas no parseables: {}",
                entry.name, entry.keys
            );
        }
    }

    #[test]
    fn binding_y_leader_por_nombre() {
        assert_eq!(
            default_binding("command.palette.show"),
            Some((KeyCode::Char('p'), KeyModifiers::CONTROL))
        );
        assert_eq!(default_binding("app.debug"), None);
        assert_eq!(
            leader_binding("terminal.toggle"),
            Some((KeyCode::Char('t'), KeyModifiers::NONE))
        );
        assert_eq!(
            leader_binding("prompt.queue"),
            Some((KeyCode::Enter, KeyModifiers::NONE))
        );
        assert_eq!(
            action_for_leader(KeyCode::Char('t'), KeyModifiers::NONE),
            Some("terminal.toggle")
        );
        assert_eq!(keys_for("diff.close"), "escape,q");
        assert_eq!(
            default_binding("prompt.paste"),
            Some((KeyCode::Char('v'), KeyModifiers::CONTROL))
        );
    }

    #[test]
    fn parsea_modificadores_y_teclas_especiales() {
        assert_eq!(
            parse_key("ctrl+shift+k"),
            Some((
                KeyCode::Char('k'),
                KeyModifiers::CONTROL | KeyModifiers::SHIFT
            ))
        );
        assert_eq!(
            parse_key("alt+return"),
            Some((KeyCode::Enter, KeyModifiers::ALT))
        );
        assert_eq!(
            parse_key("super+f"),
            Some((KeyCode::Char('f'), KeyModifiers::SUPER))
        );
        assert_eq!(
            parse_key("space"),
            Some((KeyCode::Char(' '), KeyModifiers::NONE))
        );
        assert_eq!(parse_key("f2"), Some((KeyCode::F(2), KeyModifiers::NONE)));
        assert_eq!(parse_key("gg"), None);
        assert_eq!(parse_key("none"), None);
        assert_eq!(parse_key("<leader>t"), None);
    }
}
