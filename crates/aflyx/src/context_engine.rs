//! Context budgeting that never silently destroys the source conversation.
//! Token counts are estimates unless supplied by a provider tokenizer.
use crate::models::{Message, Role};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ContextBudget {
    pub model_window_tokens: u64,
    pub reserved_output_tokens: u64,
    pub safety_margin_tokens: u64,
    pub target_utilization_percent: u8,
    pub compact_at_percent: u8,
}
impl Default for ContextBudget {
    fn default() -> Self {
        Self {
            model_window_tokens: 32_000,
            reserved_output_tokens: 4_000,
            safety_margin_tokens: 1_000,
            target_utilization_percent: 72,
            compact_at_percent: 82,
        }
    }
}
#[derive(Clone, Debug, Serialize)]
pub struct ContextItem {
    pub index: usize,
    pub role: String,
    pub estimated_tokens: u64,
    pub disposition: String,
}
#[derive(Clone, Debug, Serialize)]
pub struct ContextPlan {
    pub estimated_input_tokens: u64,
    pub usable_tokens: u64,
    pub utilization_percent: u8,
    pub should_compact: bool,
    pub blocked: bool,
    pub reason: String,
    pub items: Vec<ContextItem>,
    pub immutable_source_preserved: bool,
}

pub fn estimate_tokens(text: &str) -> u64 {
    // Conservative heuristic for mixed code/prose. Provider tokenizers override this when available.
    (text.len() as u64).div_ceil(3).max(1)
}

/// Upper bound for a model window; keeps the budget arithmetic sane even with
/// a hostile or mistaken configuration value.
const MAX_MODEL_WINDOW_TOKENS: u64 = 10_000_000;

pub fn plan(messages: &[Message], budget: &ContextBudget) -> ContextPlan {
    let window = budget.model_window_tokens.clamp(1, MAX_MODEL_WINDOW_TOKENS);
    let usable = window
        .saturating_sub(budget.reserved_output_tokens)
        .saturating_sub(budget.safety_margin_tokens)
        .max(1);
    let counts: Vec<u64> = messages
        .iter()
        .map(|m| estimate_tokens(&m.content) + 5)
        .collect();
    let total: u64 = counts.iter().fold(0u64, |acc, c| acc.saturating_add(*c));
    let utilization = ((total.saturating_mul(100) / usable).min(100)) as u8;
    let should_compact = utilization >= budget.compact_at_percent;
    let blocked = total > usable;
    let mut items = Vec::with_capacity(messages.len());
    let mut running = total;
    for (i, (m, count)) in messages.iter().zip(counts.iter()).enumerate() {
        let protected = matches!(m.role, Role::System | Role::User) || i + 1 == messages.len();
        let disposition = if protected {
            "retain"
        } else if should_compact
            && running > usable.saturating_mul(budget.target_utilization_percent as u64) / 100
        {
            "candidate_for_summary"
        } else {
            "retain"
        };
        if disposition == "candidate_for_summary" {
            running = running.saturating_sub(*count);
        }
        items.push(ContextItem {
            index: i,
            role: match m.role {
                Role::System => "system",
                Role::User => "user",
                Role::Assistant => "assistant",
                Role::Tool => "tool",
            }
            .into(),
            estimated_tokens: *count,
            disposition: disposition.into(),
        });
    }
    let reason = if blocked {
        "context exceeds safe input budget; reduce or summarize eligible history before sending"
    } else if should_compact {
        "approaching configured threshold; prepare a reversible summary proposal"
    } else {
        "within budget; do not compact"
    };
    ContextPlan {
        estimated_input_tokens: total,
        usable_tokens: usable,
        utilization_percent: utilization,
        should_compact,
        blocked,
        reason: reason.into(),
        items,
        immutable_source_preserved: true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn msg(role: Role, n: usize) -> Message {
        Message {
            role,
            content: "x".repeat(n),
            ..Default::default()
        }
    }
    #[test]
    fn no_compaction_below_threshold() {
        let b = ContextBudget {
            model_window_tokens: 1000,
            reserved_output_tokens: 100,
            safety_margin_tokens: 50,
            target_utilization_percent: 70,
            compact_at_percent: 80,
        };
        let p = plan(&[msg(Role::User, 100)], &b);
        assert!(!p.should_compact);
        assert!(p.items.iter().all(|i| i.disposition == "retain"));
    }
    #[test]
    fn preserve_system_and_latest_message() {
        let b = ContextBudget {
            model_window_tokens: 1000,
            reserved_output_tokens: 100,
            safety_margin_tokens: 50,
            target_utilization_percent: 30,
            compact_at_percent: 35,
        };
        let p = plan(
            &[
                msg(Role::System, 100),
                msg(Role::User, 500),
                msg(Role::Assistant, 500),
                msg(Role::User, 500),
            ],
            &b,
        );
        assert_eq!(p.items[0].disposition, "retain");
        assert_eq!(p.items[1].disposition, "retain");
        assert_eq!(p.items[3].disposition, "retain");
        assert!(p.immutable_source_preserved);
    }
    #[test]
    fn over_budget_is_explicit_not_a_fake_retry() {
        let b = ContextBudget {
            model_window_tokens: 100,
            reserved_output_tokens: 20,
            safety_margin_tokens: 10,
            target_utilization_percent: 70,
            compact_at_percent: 80,
        };
        let p = plan(&[msg(Role::User, 500)], &b);
        assert!(p.blocked);
        assert!(p.reason.contains("exceeds"));
    }
    #[test]
    fn hostile_window_and_utilization_values_do_not_overflow() {
        let b = ContextBudget {
            model_window_tokens: u64::MAX,
            reserved_output_tokens: 0,
            safety_margin_tokens: 0,
            target_utilization_percent: 255,
            compact_at_percent: 0,
        };
        let p = plan(&[msg(Role::User, 100), msg(Role::Assistant, 100)], &b);
        // The window is clamped instead of overflowing downstream arithmetic.
        assert_eq!(p.usable_tokens, MAX_MODEL_WINDOW_TOKENS);
        assert_eq!(p.utilization_percent, 0);
        assert!(p.items.iter().all(|i| i.disposition == "retain"));
    }
}

/// Archivos de contexto por capas con procedencia y presupuesto.
/// Orden de menor a mayor prioridad; una capa posterior gana en conflicto.
pub fn load_context_files(root: &std::path::Path, budget: usize) -> serde_json::Value {
    let files = [
        ("AGENTS.md", 0),
        ("CLAUDE.md", 1),
        (".cursorrules", 2),
        (".aflyx/context.md", 3),
    ];
    let mut layers = Vec::new();
    let mut used = 0usize;
    for (name, priority) in files {
        let path = root.join(name);
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        let remaining = budget.saturating_sub(used);
        if remaining == 0 {
            break;
        }
        let truncated = text.len() > remaining;
        let mut content = text;
        if truncated {
            content.truncate(remaining);
        }
        used += content.len();
        layers.push(serde_json::json!({
            "name": name,
            "priority": priority,
            "content": content,
            "truncated": truncated
        }));
    }
    let mut merged = String::new();
    for layer in &layers {
        merged.push_str(&format!("\n# {}\n{}\n", layer["name"], layer["content"]));
    }
    serde_json::json!({
        "layers": layers,
        "merged": merged,
        "bytes": used,
        "budget": budget
    })
}

#[cfg(test)]
mod context_files_tests {
    use super::*;

    #[test]
    fn capas_por_prioridad_y_presupuesto() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("AGENTS.md"), "base").unwrap();
        std::fs::write(dir.path().join("CLAUDE.md"), "extra").unwrap();
        std::fs::write(dir.path().join(".cursorrules"), "regla").unwrap();
        std::fs::create_dir_all(dir.path().join(".aflyx")).unwrap();
        std::fs::write(dir.path().join(".aflyx/context.md"), "propio").unwrap();
        let value = load_context_files(dir.path(), 10_000);
        assert_eq!(value["layers"].as_array().unwrap().len(), 4);
        assert_eq!(value["layers"][0]["priority"], 0);
        assert_eq!(value["layers"][3]["name"], ".aflyx/context.md");
        assert!(value["merged"].as_str().unwrap().contains("propio"));
        let small = load_context_files(dir.path(), 8);
        assert!(small["layers"].as_array().unwrap().len() < 4);
        assert!(
            small["layers"]
                .as_array()
                .unwrap()
                .iter()
                .any(|layer| layer["truncated"] == true)
        );
    }
}
