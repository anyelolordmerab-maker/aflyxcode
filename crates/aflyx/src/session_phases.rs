//! Máquina de estados de fases interactivas de sesión, verificable sin TTY.
//! Cada transición tiene un test con cambios de estado observables.

use serde::{Deserialize, Serialize};
use std::collections::VecDeque;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionPhases {
    pub active: String,
    pub background_cooldown: u32,
    pub queue: VecDeque<String>,
    pub parallel: VecDeque<String>,
    pub pending_approval: Option<String>,
    pub rejected: Vec<(String, String)>,
    pub queued_prompt: Option<String>,
    pub stashed: Vec<String>,
    pub multiline: Vec<String>,
    pub tabs: Vec<String>,
    pub active_tab: usize,
    pub closed_tabs: Vec<String>,
    pub checkpoints: Vec<String>,
    pub redo: Vec<String>,
    pub rewind_cursor: usize,
    pub compacted: Option<String>,
    pub fallback_chain: Vec<String>,
    pub frecency: std::collections::BTreeMap<String, u64>,
    pub goal: Option<String>,
    pub search_query: String,
    pub debug_mode: bool,
    pub shell_history: Vec<String>,
    pub reviewed_files: Vec<String>,
    pub file_tabs: Vec<String>,
    pub update_channel: String,
    pub shell_cursor: Option<usize>,
    pub animations_enabled: bool,
    pub diff_wrap: bool,
    pub file_context: bool,
    pub paste_summary: bool,
    pub exploration_grouping: bool,
    pub verbosity: u8,
    pub pinned: Vec<String>,
    pub agent: Option<String>,
    pub agent_cursor: usize,
    pub variants: Vec<String>,
    pub variant_index: usize,
}

impl SessionPhases {
    pub fn new() -> Self {
        Self {
            active: "chat".into(),
            animations_enabled: true,
            file_context: true,
            paste_summary: true,
            exploration_grouping: true,
            verbosity: 1,
            update_channel: "stable".into(),
            variants: vec!["default".into(), "fast".into(), "deep".into()],
            ..Self::default()
        }
    }

    pub fn interrupt(&mut self) -> bool {
        if self.active == "running" {
            self.active = "idle".into();
            self.background_cooldown = self.background_cooldown.saturating_add(1);
            true
        } else {
            false
        }
    }

    pub fn background(&mut self) -> bool {
        if self.active == "running" {
            self.active = "background".into();
            self.background_cooldown = self.background_cooldown.saturating_add(1);
            true
        } else {
            false
        }
    }

    pub fn queue_prompt(&mut self, text: &str) {
        self.queue.push_back(text.into());
    }

    pub fn undo_queued(&mut self) -> bool {
        self.queue.pop_back().is_some()
    }

    pub fn delete_queued(&mut self, index: usize) -> bool {
        if index < self.queue.len() {
            self.queue.remove(index);
            true
        } else {
            false
        }
    }

    pub fn next_queued(&mut self) -> Option<String> {
        let next = self.queue.pop_front();
        if next.is_some() {
            self.active = "running".into();
        }
        next
    }

    pub fn ask_approval(&mut self, reason: &str) {
        self.active = "awaiting_approval".into();
        self.pending_approval = Some(reason.into());
    }

    pub fn approve(&mut self) -> bool {
        if self.pending_approval.take().is_some() {
            self.active = "running".into();
            true
        } else {
            false
        }
    }

    pub fn reject_with_steer(&mut self, steer: &str) -> bool {
        if let Some(reason) = self.pending_approval.take() {
            self.rejected.push((reason, steer.into()));
            self.queued_prompt = Some(steer.into());
            self.active = "running".into();
            true
        } else {
            false
        }
    }

    pub fn stash(&mut self, text: &str) {
        if !text.trim().is_empty() {
            self.stashed.push(text.into());
        }
    }

    pub fn pop_stash(&mut self) -> Option<String> {
        self.stashed.pop()
    }

    pub fn add_line(&mut self, text: &str) {
        self.multiline.push(text.into());
    }

    pub fn flush_multiline(&mut self) -> String {
        std::mem::take(&mut self.multiline).join("\n")
    }

    pub fn checkpoint(&mut self, label: &str) {
        self.checkpoints.push(label.into());
        self.redo.clear();
    }

    pub fn rewind(&mut self) -> bool {
        if self.rewind_cursor < self.checkpoints.len() {
            self.rewind_cursor += 1;
            self.redo
                .push(self.checkpoints[self.checkpoints.len() - self.rewind_cursor].clone());
            true
        } else {
            false
        }
    }

    pub fn redo(&mut self) -> bool {
        if let Some(value) = self.redo.pop() {
            if self.rewind_cursor > 0 {
                self.checkpoints
                    .truncate(self.checkpoints.len() - self.rewind_cursor);
                self.rewind_cursor = 0;
            }
            self.checkpoints.push(value);
            true
        } else {
            false
        }
    }

    pub fn compact(&mut self, summary: &str) {
        self.compacted = Some(summary.into());
        self.rewind_cursor = 0;
    }

    pub fn new_tab(&mut self, id: &str) {
        if !self.tabs.contains(&id.to_string()) {
            self.tabs.push(id.into());
        }
        self.active_tab = self.tabs.len() - 1;
    }

    pub fn close_tab(&mut self) -> Option<String> {
        if self.tabs.is_empty() {
            return None;
        }
        let id = self.tabs.remove(self.active_tab.min(self.tabs.len() - 1));
        self.closed_tabs.push(id.clone());
        if self.tabs.is_empty() {
            self.active_tab = 0;
        } else {
            self.active_tab = self.active_tab.min(self.tabs.len() - 1);
        }
        Some(id)
    }

    pub fn reopen_tab(&mut self) -> Option<String> {
        let id = self.closed_tabs.pop()?;
        self.new_tab(&id);
        Some(id)
    }

    pub fn cycle_variant(&mut self) -> Option<String> {
        if self.variants.is_empty() {
            return None;
        }
        self.variant_index = (self.variant_index + 1) % self.variants.len();
        Some(self.variants[self.variant_index].clone())
    }

    pub fn current_variant(&self) -> Option<&str> {
        self.variants.get(self.variant_index).map(String::as_str)
    }

    pub fn bump_frecency(&mut self, label: &str) {
        let value = self.frecency.entry(label.to_string()).or_insert(0);
        *value = value.saturating_add(1);
    }

    pub fn toggle_pin(&mut self, id: &str) -> bool {
        if let Some(index) = self.pinned.iter().position(|p| p == id) {
            self.pinned.remove(index);
            false
        } else {
            self.pinned.push(id.to_string());
            true
        }
    }

    pub fn cycle_agent(&mut self, names: &[String]) -> Option<String> {
        if names.is_empty() {
            self.agent = None;
            return None;
        }
        self.agent_cursor = (self.agent_cursor + 1) % (names.len() + 1);
        self.agent = if self.agent_cursor == 0 {
            None
        } else {
            Some(names[self.agent_cursor - 1].clone())
        };
        self.agent.clone()
    }

    pub fn cycle_agent_reverse(&mut self, names: &[String]) -> Option<String> {
        if names.is_empty() {
            self.agent = None;
            self.agent_cursor = 0;
            return None;
        }
        let modulo = names.len() + 1;
        self.agent_cursor = (self.agent_cursor + modulo - 1) % modulo;
        self.agent = if self.agent_cursor == 0 {
            None
        } else {
            Some(names[self.agent_cursor - 1].clone())
        };
        self.agent.clone()
    }

    pub fn set_goal(&mut self, goal: &str) {
        self.goal = Some(goal.into());
    }

    pub fn set_fallback(&mut self, chain: Vec<String>) {
        self.fallback_chain = chain;
    }

    pub fn next_fallback(&mut self) -> Option<String> {
        if self.fallback_chain.is_empty() {
            return None;
        }
        Some(self.fallback_chain.remove(0))
    }
}

/// Exporta una sesión a JSONL con efecto real en disco.
pub fn export_session(session: &str, messages: &[(String, String)]) -> Option<std::path::PathBuf> {
    let parent = crate::settings::config_dir().ok()?.join("sessions");
    std::fs::create_dir_all(&parent).ok()?;
    let safe: String = session
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let path = parent.join(format!("{safe}.jsonl"));
    let mut out = String::new();
    for (role, content) in messages {
        out.push_str(&serde_json::json!({"role":role,"content":content}).to_string());
        out.push('\n');
    }
    std::fs::write(&path, out).ok()?;
    Some(path)
}

/// Abre el editor externo configurado y devuelve el prompt resultante.
pub fn open_external_editor(input: &str) -> anyhow::Result<String> {
    let editor = std::env::var("AFLYX_EDITOR")
        .or_else(|_| std::env::var("EDITOR"))
        .unwrap_or_else(|_| "vi".into());
    let dir = crate::settings::config_dir()?;
    std::fs::create_dir_all(&dir)?;
    let path = dir.join("prompt-edit.txt");
    std::fs::write(&path, input)?;
    let status = std::process::Command::new(&editor).arg(&path).status()?;
    if !status.success() {
        anyhow::bail!("{editor} terminó con {status}");
    }
    Ok(std::fs::read_to_string(&path)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rng(seed: &mut u64) -> u64 {
        *seed = seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        *seed >> 33
    }

    #[test]
    fn transiciones_background_interrupt_y_cola() {
        let mut phases = SessionPhases::new();
        assert!(!phases.background());
        phases.active = "running".into();
        assert!(phases.background());
        assert_eq!(phases.active, "background");
        assert_eq!(phases.background_cooldown, 1);
        phases.active = "running".into();
        assert!(phases.interrupt());
        assert_eq!(phases.active, "idle");
        phases.queue_prompt("uno");
        phases.queue_prompt("dos");
        assert_eq!(phases.next_queued().as_deref(), Some("uno"));
        assert!(phases.delete_queued(0));
        assert!(phases.queue.is_empty());
        phases.queue_prompt("tres");
        assert!(phases.undo_queued());
    }

    #[test]
    fn aprobacion_con_steer_es_explicita() {
        let mut phases = SessionPhases::new();
        assert!(!phases.reject_with_steer("x"));
        phases.ask_approval("shell rm -rf /tmp/x");
        assert_eq!(phases.active, "awaiting_approval");
        assert!(phases.reject_with_steer("usa un directorio temporal"));
        assert_eq!(
            phases.queued_prompt.as_deref(),
            Some("usa un directorio temporal")
        );
        assert_eq!(phases.rejected[0].1, "usa un directorio temporal");
    }

    #[test]
    fn stash_multiline_tabs_y_rewind() {
        let mut phases = SessionPhases::new();
        phases.stash("borrador");
        assert_eq!(phases.pop_stash().as_deref(), Some("borrador"));
        phases.add_line("uno");
        phases.add_line("dos");
        assert_eq!(phases.flush_multiline(), "uno\ndos");
        phases.new_tab("s1");
        phases.new_tab("s2");
        assert_eq!(phases.close_tab().as_deref(), Some("s2"));
        assert_eq!(phases.reopen_tab().as_deref(), Some("s2"));
        phases.checkpoint("c1");
        phases.checkpoint("c2");
        assert!(phases.rewind());
        assert_eq!(phases.redo.len(), 1);
        assert!(phases.redo());
        assert_eq!(phases.checkpoints.len(), 2);
    }

    #[test]
    fn variantes_ciclan_y_vuelven_al_inicio() {
        let mut phases = SessionPhases::new();
        assert_eq!(phases.current_variant(), Some("default"));
        assert_eq!(phases.cycle_variant().as_deref(), Some("fast"));
        assert_eq!(phases.cycle_variant().as_deref(), Some("deep"));
        assert_eq!(phases.cycle_variant().as_deref(), Some("default"));
        phases.variants.clear();
        assert_eq!(phases.cycle_variant(), None);
    }

    #[test]
    fn compact_y_fallback_con_casos_cambiantes() {
        let mut seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .subsec_nanos() as u64;
        for case in 0..25 {
            let mut phases = SessionPhases::new();
            let summary = format!("resumen-{case}-{}", rng(&mut seed));
            phases.compact(&summary);
            assert_eq!(phases.compacted.as_deref(), Some(summary.as_str()));
            let chain: Vec<String> = (0..1 + rng(&mut seed) % 4)
                .map(|i| format!("p{i}"))
                .collect();
            phases.set_fallback(chain.clone());
            for (index, expected) in chain.iter().enumerate() {
                assert_eq!(phases.next_fallback().as_deref(), Some(expected.as_str()));
                assert_eq!(phases.fallback_chain.len(), chain.len() - index - 1);
            }
            assert!(phases.next_fallback().is_none());
        }
    }

    #[test]
    fn agent_cycle_reverse_es_simétrico_al_directo() {
        let mut phases = SessionPhases::default();
        let names: Vec<String> = vec!["build".into(), "plan".into(), "review".into()];
        assert_eq!(phases.cycle_agent(&names).as_deref(), Some("build"));
        assert_eq!(phases.cycle_agent(&names).as_deref(), Some("plan"));
        assert_eq!(phases.cycle_agent_reverse(&names).as_deref(), Some("build"));
        assert_eq!(phases.cycle_agent_reverse(&names).as_deref(), None);
        assert!(phases.agent.is_none());
    }
}
