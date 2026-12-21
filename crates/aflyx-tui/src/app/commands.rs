//! Command registry (palette + slash, spec §5.10) and command execution.

use super::{App, Route, Toast};
use crate::api::types::*;
use crate::state::cycle_variant;
use crate::ui::dialog::{
    Action, Body, DIALOG_INSET, Dialog, Footer, FooterItem, Opt, PromptDialog, Select, Size,
    TextDialog,
};
use crate::util::locale::{self, titlecase};
use serde_json::{Value, json};

#[derive(Clone, Debug, Default)]
pub struct Cmd {
    pub id: String,
    pub title: String,
    pub group: &'static str,
    pub slash: Option<&'static str>,
    pub aliases: Vec<&'static str>,
    pub args: bool,
    pub palette: bool,
    pub suggested: bool,
    pub description: Option<String>,
}

fn cmd(id: &str, title: impl Into<String>, group: &'static str) -> Cmd {
    Cmd {
        id: id.into(),
        title: title.into(),
        group,
        palette: true,
        ..Default::default()
    }
}

impl Cmd {
    fn slash(mut self, s: &'static str) -> Cmd {
        self.slash = Some(s);
        self
    }
    fn aliases(mut self, a: &[&'static str]) -> Cmd {
        self.aliases = a.to_vec();
        self
    }
    fn args(mut self) -> Cmd {
        self.args = true;
        self
    }
    fn hidden(mut self) -> Cmd {
        self.palette = false;
        self
    }
    fn suggested(mut self, s: bool) -> Cmd {
        self.suggested = s;
        self
    }
}

/// Settings rows (`dialog-config.tsx`): (category, title, path, values, labels, default).
pub fn settings() -> Vec<(
    &'static str,
    &'static str,
    &'static str,
    Vec<Value>,
    Vec<&'static str>,
    Value,
)> {
    let onoff = || (vec![json!(false), json!(true)], vec!["off", "on"]);
    let mut v = Vec::new();
    v.push((
        "Appearance",
        "Theme",
        "theme.name",
        vec![],
        vec![],
        json!("opencode"),
    ));
    v.push((
        "Appearance",
        "Color mode",
        "theme.mode",
        vec![json!("system"), json!("dark"), json!("light")],
        vec![],
        json!("system"),
    ));
    let (a, b) = onoff();
    v.push(("Appearance", "Animations", "animations", a, b, json!(false)));
    v.push((
        "Session",
        "Sidebar",
        "session.sidebar",
        vec![json!("hide"), json!("auto")],
        vec![],
        json!("auto"),
    ));
    let (a, b) = onoff();
    v.push((
        "Session",
        "Scrollbar",
        "session.scrollbar",
        a,
        b,
        json!(false),
    ));
    // 2.2.7: whether sending a prompt jumps to the latest message.
    v.push((
        "Session",
        "Scroll on send",
        "session.submit_scroll",
        vec![json!("bottom"), json!("keep")],
        vec!["jump to latest", "keep position"],
        json!("bottom"),
    ));
    v.push((
        "Session",
        "Thinking",
        "session.thinking",
        vec![json!("hide"), json!("show")],
        vec![],
        json!("hide"),
    ));
    v.push((
        "Session",
        "Markdown",
        "session.markdown",
        vec![json!("source"), json!("rendered")],
        vec![],
        json!("rendered"),
    ));
    v.push((
        "Session",
        "Tool grouping",
        "session.grouping",
        vec![json!("none"), json!("auto")],
        vec![],
        json!("auto"),
    ));
    v.push((
        "Session",
        "Verbosity",
        "session.verbosity",
        vec![json!("low"), json!("medium"), json!("high")],
        vec![],
        json!("low"),
    ));
    let (a, b) = onoff();
    v.push((
        "Session",
        "Transcript images",
        "session.image_preview",
        a,
        b,
        json!(false),
    ));
    let (a, b) = onoff();
    v.push(("Session", "TPS", "session.tps", a, b, json!(true)));
    v.push((
        "Session",
        "New session location",
        "session.new_location",
        vec![json!("launch"), json!("inherit")],
        vec!["launch directory", "active session"],
        json!("launch"),
    ));
    v.push((
        "Session",
        "Permissions",
        "session.permissions",
        vec![json!("prompt"), json!("autoaccept")],
        vec!["prompt", "auto accept"],
        json!("prompt"),
    ));
    v.push((
        "Tabs",
        "Mode",
        "tabs.mode",
        vec![json!("off"), json!("on"), json!("auto")],
        vec![],
        json!("auto"),
    ));
    v.push((
        "Tabs",
        "Scope",
        "tabs.scope",
        vec![json!("cwd"), json!("global")],
        vec!["current directory", "global"],
        json!("cwd"),
    ));
    v.push((
        "Tabs",
        "Layout",
        "tabs.layout",
        vec![json!("horizontal"), json!("vertical")],
        vec![],
        json!("horizontal"),
    ));
    v.push((
        "Tabs",
        "Indicators",
        "tabs.indicators",
        vec![json!("status"), json!("numbers")],
        vec!["status icons", "always show numbers"],
        json!("status"),
    ));
    v.push((
        "Diffs",
        "Layout",
        "diffs.view",
        vec![json!("auto"), json!("split"), json!("unified")],
        vec![],
        json!("auto"),
    ));
    v.push((
        "Diffs",
        "Wrapping",
        "diffs.wrap",
        vec![json!("none"), json!("word")],
        vec![],
        json!("word"),
    ));
    let (a, b) = onoff();
    v.push(("Diffs", "File tree", "diffs.tree", a, b, json!(true)));
    let (a, b) = onoff();
    v.push(("Diffs", "Single patch", "diffs.single", a, b, json!(false)));
    v.push((
        "Input",
        "Scroll speed",
        "scroll.speed",
        vec![],
        vec![],
        json!(3),
    ));
    let (a, b) = onoff();
    v.push((
        "Input",
        "Acceleration",
        "scroll.acceleration",
        a,
        b,
        json!(false),
    ));
    let (a, b) = onoff();
    v.push(("Input", "Mouse", "mouse", a, b, json!(true)));
    let (a, b) = onoff();
    v.push((
        "Input",
        "Editor context",
        "prompt.editor",
        a,
        b,
        json!(true),
    ));
    v.push((
        "Input",
        "Large pastes",
        "prompt.paste",
        vec![json!("compact"), json!("full")],
        vec![],
        json!("compact"),
    ));
    let (a, b) = onoff();
    v.push((
        "Input",
        "Image previews",
        "prompt.image_preview",
        a,
        b,
        json!(false),
    ));
    let (a, b) = onoff();
    v.push(("Input", "Shortcut hints", "prompt.hints", a, b, json!(true)));
    v.push((
        "Input",
        "Leader timeout",
        "leader.timeout",
        vec![],
        vec![],
        json!(2000),
    ));
    let (a, b) = onoff();
    v.push((
        "Alerts",
        "Notifications",
        "attention.notifications",
        a,
        b,
        json!(false),
    ));
    let (a, b) = onoff();
    v.push(("Alerts", "Sounds", "attention.sound", a, b, json!(false)));
    v.push((
        "Alerts",
        "Volume",
        "attention.volume",
        vec![],
        vec![],
        json!(0.4),
    ));
    let (a, b) = onoff();
    v.push((
        "Alerts",
        "Release highlights",
        "highlights",
        a,
        b,
        json!(true),
    ));
    let (a, b) = onoff();
    v.push((
        "Terminal",
        "Window title",
        "terminal.title",
        a,
        b,
        json!(true),
    ));
    v.push((
        "Terminal",
        "Copy behavior",
        "terminal.copy",
        vec![json!("manual"), json!("select")],
        vec![],
        json!(if cfg!(windows) { "manual" } else { "select" }),
    ));
    let (a, b) = onoff();
    v.push((
        "Debug",
        "Developer tools",
        "debug.devtools",
        a,
        b,
        json!(false),
    ));
    v
}

/// A setting's description (`dialog-config.tsx`), shown below the list while it is selected under the new designs.
pub fn setting_description(path: &str) -> &'static str {
    match path {
        "theme.name" => "Color theme used across the interface",
        "theme.mode" => "Dark or light variant, or follow the system",
        "animations" => "Whether spinners and transitions animate",
        "session.sidebar" => "Whether the sidebar shows when there is room",
        "session.scrollbar" => "Whether a scrollbar is shown next to the chat",
        "session.submit_scroll" => "Whether sending a prompt jumps to the latest message",
        "session.thinking" => "Whether model thinking is shown in the chat",
        "session.markdown" => "Whether chat markdown is rendered or shown as source",
        "session.grouping" => "Whether consecutive reads and searches are grouped",
        "session.verbosity" => "How much tool activity is shown in the chat",
        "session.image_preview" => "Whether images are shown in the chat",
        "session.tps" => "Whether tokens per second are shown for responses",
        "session.new_location" => "Directory new sessions start in",
        "session.permissions" => "Whether permission requests ask you or auto accept",
        "tabs.mode" => "Whether sessions open in tabs",
        "tabs.scope" => "Whether tabs are per directory or shared everywhere",
        "tabs.layout" => "Whether tabs run along the top or down the side",
        "tabs.indicators" => "Whether tabs show status icons or always numbers",
        "diffs.view" => "Whether diffs are side by side or in one column",
        "diffs.wrap" => "Whether long lines in diffs wrap",
        "diffs.tree" => "Whether a file tree is shown next to diffs",
        "diffs.single" => "Whether diffs show one file at a time",
        "scroll.speed" => "How far each scroll step moves",
        "scroll.acceleration" => "Whether scrolling speeds up the faster you scroll",
        "mouse" => "Whether the interface responds to the mouse",
        "prompt.editor" => "Whether your editor's selection is added to prompts",
        "prompt.paste" => "Whether large pastes are summarized or shown in full",
        "prompt.image_preview" => "Whether attached images are previewed in the prompt",
        "prompt.hints" => "Whether agent and command shortcuts are shown under the prompt",
        "leader.timeout" => "How long the leader key waits for the next key",
        "attention.notifications" => "Whether to notify when a session needs attention",
        "attention.sound" => "Whether a sound plays when a session needs attention",
        "attention.volume" => "Volume of alert sounds",
        "highlights" => "Whether release highlights are shown after an update",
        "terminal.title" => "Whether the window title shows the current session",
        "terminal.copy" => "Whether selecting text copies it",
        "debug.devtools" => "Whether the developer tools bar is shown",
        _ => "",
    }
}

/// `ModelDetail` without the price: input modalities, context window and reasoning support, muted, the separators in
/// `hue.neutral.400`.
pub fn model_facts(m: &ModelInfo, t: &crate::theme::Theme) -> crate::ui::text::SLine {
    use crate::ui::text::{SLine, fg, seg};
    let modality = |v: &str| {
        if v == "pdf" {
            return "PDF".to_string();
        }
        let mut c = v.chars();
        c.next()
            .map(|f| f.to_uppercase().collect::<String>() + c.as_str())
            .unwrap_or_default()
    };
    let context = m.limit.context;
    let tokens = if context >= 1_000_000.0 {
        format!("{}M", ((context / 1_000_000.0) * 10.0).round() / 10.0)
    } else if context >= 1_000.0 {
        format!("{}K", (context / 1_000.0).round())
    } else {
        format!("{context}")
    };
    let mut facts = vec![
        m.capabilities
            .input
            .iter()
            .map(|v| modality(v))
            .collect::<Vec<_>>()
            .join(", "),
        tokens,
    ];
    if !m.variants.is_empty() {
        facts.push("Reasoning".into());
    }
    let mut segs = Vec::new();
    for (i, f) in facts.into_iter().filter(|f| !f.is_empty()).enumerate() {
        if i > 0 {
            segs.push(seg(" · ", fg(t.hue("neutral", 400))));
        }
        segs.push(seg(f, fg(t.text.muted)));
    }
    SLine::new(segs)
}

/// A setting's search keywords (`keywords`), matched by the Settings list and the palette.
pub fn setting_keywords(path: &str) -> &'static str {
    match path {
        "theme.name" => "color scheme colors",
        "theme.mode" => "dark mode light mode system theme",
        "animations" => "motion effects",
        "session.sidebar" => "side panel",
        "session.scrollbar" => "scroll bar",
        "session.submit_scroll" => "submit scroll position jump to latest follow",
        "session.thinking" => "reasoning chain of thought",
        "session.markdown" => "syntax concealment rendering",
        "session.grouping" => "transcript messages reads searches",
        "session.verbosity" => "detail activity summary transcript",
        "session.image_preview" => "attachments images tool output",
        "session.tps" => "tokens per second throughput",
        "session.new_location" => "directory cwd inherit",
        "session.permissions" => "approve accept permission requests",
        "tabs.mode" => "",
        "tabs.scope" => "",
        "tabs.layout" => "sidebar orientation left",
        "tabs.indicators" => "tab numbers number mode status icons",
        "diffs.view" => "diff layout split diff unified diff",
        "diffs.wrap" => "diff wrap word wrap line wrap",
        "diffs.tree" => "diff files",
        "diffs.single" => "one file selected file",
        "scroll.speed" => "scrolling",
        "scroll.acceleration" => "scroll acceleration",
        "mouse" => "mouse capture",
        "prompt.editor" => "file context prompt context editor selection",
        "prompt.paste" => "paste summary clipboard pasted content",
        "prompt.image_preview" => "attachments clipboard images prompt",
        "prompt.hints" => "footer hints keybind hints tab agents ctrl+p commands prompt",
        "leader.timeout" => "leader key shortcut timeout",
        "attention.notifications" => "system notifications desktop notifications alerts",
        "attention.sound" => "audio sound effects alerts",
        "attention.volume" => "sound volume audio volume",
        "highlights" => "what's new changelog release notes",
        "terminal.title" => "terminal title tab title",
        "terminal.copy" => "selection clipboard",
        "debug.devtools" => "debug bar developer tools",
        _ => "",
    }
}

/// Native visual LSP diagnostics event published on the core bus and consumed over SSE.
pub(super) const LSP_DIAGNOSTICS_EVENT: &str = "rpc.aflyx.lsp.diagnostics";

impl App {
    /// Reachable commands in palette order (session route, prompt, frame, app).
    pub fn commands(&self) -> Vec<Cmd> {
        let mut v: Vec<Cmd> = Vec::new();
        let in_session = self.session_id().is_some();
        let session = self.session();
        let has_revert = session.is_some_and(|s| s.revert.is_some());
        let tabs = self.config.tabs_enabled();
        // Registration order of the keymap layers: app, session route, prompt, session frame,
        // feature plugins. The palette groups by first appearance, keeping this order within groups.
        // App commands.
        v.push(cmd("command.palette.show", "Show command palette", "System").hidden());
        v.push(
            cmd("session.list", "Switch session", "Session")
                .slash("sessions")
                .aliases(&["resume", "continue"])
                .suggested(!self.store.sessions.is_empty()),
        );
        v.push(
            cmd("session.new", "New session", "Session")
                .slash("new")
                .suggested(in_session),
        );
        v.push(cmd("session.clear", "Clear session", "Session").slash("clear"));
        v.push(
            cmd("open.menu", "Open session or project", "Session")
                .slash("open")
                .aliases(&["projects", "project"]),
        );
        if tabs {
            v.push(cmd("session.tab.close", "Close tab", "Session"));
            v.push(cmd("session.tab.reopen", "Reopen closed tab", "Session"));
            v.push(cmd("session.tab.next", "Next tab", "Session").hidden());
            v.push(cmd("session.tab.previous", "Previous tab", "Session").hidden());
            for i in 1..=10 {
                v.push(
                    cmd(
                        &format!("session.tab.select.{i}"),
                        format!("Switch to tab {i}"),
                        "Session",
                    )
                    .hidden(),
                );
            }
        } else {
            for i in 1..=9 {
                v.push(
                    cmd(
                        &format!("session.quick_switch.{i}"),
                        format!("Switch to session in quick slot {i}"),
                        "Session",
                    )
                    .hidden(),
                );
            }
        }
        v.push(
            cmd("model.list", "Switch model", "Agent")
                .slash("models")
                .suggested(true),
        );
        v.push(cmd("model.cycle_recent", "Model cycle", "Agent").hidden());
        v.push(cmd("model.cycle_recent_reverse", "Model cycle reverse", "Agent").hidden());
        v.push(cmd("model.cycle_favorite", "Favorite cycle", "Agent").hidden());
        v.push(
            cmd(
                "model.cycle_favorite_reverse",
                "Favorite cycle reverse",
                "Agent",
            )
            .hidden(),
        );
        v.push(cmd("agent.list", "Switch agent", "Agent").slash("agents"));
        v.push(cmd("usage.show", "View usage", "Agent").slash("usage"));
        v.push(cmd("mcp.list", "MCP servers", "Agent").slash("mcps"));
        v.push(cmd("agent.cycle", "Agent cycle", "Agent").hidden());
        v.push(cmd("variant.cycle", "Variant cycle", "Agent"));
        let has_variants = self
            .current_model_info()
            .is_some_and(|m| !m.variants.is_empty());
        let mut variant = cmd("variant.list", "Switch model variant", "Agent")
            .slash("variants")
            .aliases(&["thinking", "effort"]);
        variant.palette = has_variants;
        v.push(variant);
        v.push(cmd("agent.cycle.reverse", "Agent cycle reverse", "Agent").hidden());
        let connected = self.has_connected_provider();
        v.push(
            cmd("provider.connect", "Connect an integration", "Integration")
                .slash("connect")
                .aliases(&["login", "auth"])
                .suggested(!connected),
        );
        v.push(
            cmd("aflyx.settings", "Open settings", "System")
                .slash("settings")
                .suggested(true),
        );
        v.push(cmd("aflyx.status", "View status", "System").slash("status"));
        v.push(cmd("aflyx.policy", "View sandbox security policy", "System").slash("policy"));
        v.push(
            cmd(
                "aflyx.policy_audit",
                "View sandbox policy audit trail",
                "System",
            )
            .slash("policy-audit"),
        );
        v.push(
            cmd(
                "aflyx.policy_edit",
                "Edit sandbox security policy visually",
                "System",
            )
            .slash("policy-edit"),
        );
        v.push(
            cmd(
                "aflyx.lsp",
                "View LSP servers or query an operation",
                "System",
            )
            .slash("lsp")
            .args(),
        );
        v.push(
            cmd("aflyx.problems", "View workspace LSP problems", "System")
                .slash("problems")
                .args(),
        );
        v.push(
            cmd(
                "aflyx.view",
                "Open a text file with a diagnostics gutter",
                "System",
            )
            .slash("view")
            .args(),
        );
        v.push(cmd("aflyx.workflows", "View workflows", "System").slash("workflows"));
        v.push(
            cmd("aflyx.workflow_run", "Run workflow by ID", "System")
                .slash("workflow-run")
                .args(),
        );
        v.push(
            cmd(
                "aflyx.workflow_graph",
                "Show workflow DAG nodes and edges",
                "System",
            )
            .slash("workflow-graph")
            .args(),
        );
        v.push(
            cmd(
                "aflyx.workflow_nodes",
                "Show node runs/logs for a workflow run",
                "System",
            )
            .slash("workflow-nodes")
            .args(),
        );
        v.push(
            cmd("aflyx.approvals", "Review pending approvals", "System")
                .slash("approvals")
                .aliases(&["aprobaciones"]),
        );
        v.push(
            cmd(
                "aflyx.approve",
                "Approve a pending approval (resumes its run)",
                "System",
            )
            .slash("approve")
            .aliases(&["aprobar"])
            .args(),
        );
        v.push(
            cmd("aflyx.deny", "Deny a pending approval", "System")
                .slash("deny")
                .aliases(&["denegar"])
                .args(),
        );
        v.push(
            cmd(
                "aflyx.memory_search",
                "Hybrid FTS5 + embeddings memory search",
                "System",
            )
            .slash("memory-search")
            .args(),
        );
        v.push(
            cmd(
                "aflyx.workflow_editor",
                "Open workflow graph editor (canvas V2)",
                "System",
            )
            .slash("workflow-editor")
            .args(),
        );
        v.push(
            cmd(
                "aflyx.workflow_cancel",
                "Cancel an in-flight workflow run",
                "System",
            )
            .slash("workflow-cancel")
            .args(),
        );
        v.push(
            cmd(
                "aflyx.workflow_retry",
                "Retry a failed/cancelled workflow run",
                "System",
            )
            .slash("workflow-retry")
            .args(),
        );
        v.push(
            cmd(
                "aflyx.approval_context",
                "Show approval context, node runs and revision diff",
                "System",
            )
            .slash("approval-context")
            .args(),
        );
        v.push(
            cmd(
                "aflyx.approval_request_change",
                "Request changes on a pending approval",
                "System",
            )
            .slash("request-change")
            .args(),
        );
        v.push(
            cmd(
                "aflyx.task_board",
                "Task board grouped by state with dependencies",
                "System",
            )
            .slash("task-board")
            .args(),
        );
        v.push(
            cmd(
                "aflyx.task_claim",
                "Claim the next available task",
                "System",
            )
            .slash("task-claim")
            .args(),
        );
        v.push(
            cmd("aflyx.task_complete", "Complete a claimed task", "System")
                .slash("task-complete")
                .args(),
        );
        v.push(
            cmd("aflyx.task_fail", "Fail a claimed task", "System")
                .slash("task-fail")
                .args(),
        );
        v.push(
            cmd(
                "aflyx.task_retry",
                "Retry a failed/cancelled task",
                "System",
            )
            .slash("task-retry")
            .args(),
        );
        v.push(
            cmd(
                "aflyx.memory_explore",
                "Explore hybrid memory hits with injection preview",
                "System",
            )
            .slash("memory-explore")
            .args(),
        );
        v.push(
            cmd("aflyx.memory_edit", "Edit a memory", "System")
                .slash("memory-edit")
                .args(),
        );
        v.push(
            cmd("aflyx.memory_forget", "Forget a memory", "System")
                .slash("memory-forget")
                .args(),
        );
        v.push(
            cmd(
                "aflyx.memory_replace",
                "Replace a memory with a corrected one",
                "System",
            )
            .slash("memory-replace")
            .args(),
        );
        v.push(cmd("aflyx.tasks", "View task queue", "System").slash("tasks"));
        v.push(cmd("aflyx.memories", "View project memories", "System").slash("memories"));
        v.push(
            cmd("aflyx.cron_next", "Compute next cron run", "System")
                .slash("cron")
                .args(),
        );
        if self.opts.updater.is_some() {
            v.push(cmd("aflyx.update", "Update AflyxCode", "System").slash("update"));
        }
        v.push(
            cmd("server.pair", "Pair device", "System")
                .slash("pair")
                .aliases(&["web"]),
        );
        if self.opts.service.is_some() {
            v.push(cmd("service.restart", "Restart service", "System").slash("restart"));
        }
        v.push(cmd("location.reload", "Reload configuration", "System").slash("reload"));
        v.push(cmd("aflyx.debug", "View debug info", "System").slash("debug"));
        v.push(cmd("theme.switch", "Switch theme", "System").slash("themes"));
        let mode = self.themes.effective_mode();
        v.push(
            cmd(
                "theme.switch_mode",
                if mode == crate::theme::Mode::Dark {
                    "Switch to light mode"
                } else {
                    "Switch to dark mode"
                },
                "System",
            )
            .hidden(),
        );
        v.push(
            cmd(
                "theme.mode.lock",
                if self.themes.lock.is_some() {
                    "Unlock theme mode"
                } else {
                    "Lock theme mode"
                },
                "System",
            )
            .hidden(),
        );
        v.push(cmd("help.show", "Help", "System").slash("help"));
        v.push(cmd("docs.open", "Open docs", "System"));
        v.push(
            cmd("app.exit", "Exit the app", "System")
                .slash("exit")
                .aliases(&["quit", "q"]),
        );
        v.push(cmd("app.console", "Toggle console", "System"));
        if !cfg!(windows) {
            v.push(cmd("terminal.suspend", "Suspend terminal", "System").hidden());
        }
        v.push(
            cmd(
                "terminal.title.toggle",
                if self.config.terminal_title() {
                    "Disable terminal title"
                } else {
                    "Enable terminal title"
                },
                "System",
            )
            .hidden(),
        );
        v.push(
            cmd(
                "app.toggle.animations",
                if self.config.animations() {
                    "Disable animations"
                } else {
                    "Enable animations"
                },
                "System",
            )
            .hidden(),
        );
        v.push(
            cmd(
                "app.toggle.file_context",
                if self.config.prompt_editor() {
                    "Disable file context"
                } else {
                    "Enable file context"
                },
                "System",
            )
            .hidden(),
        );
        v.push(
            cmd(
                "app.toggle.diffwrap",
                if self.config.diffs_wrap() != "none" {
                    "Disable diff wrapping"
                } else {
                    "Enable diff wrapping"
                },
                "System",
            )
            .hidden(),
        );
        v.push(
            cmd(
                "app.toggle.paste_summary",
                if self.config.prompt_paste() != "full" {
                    "Disable paste summary"
                } else {
                    "Enable paste summary"
                },
                "System",
            )
            .hidden(),
        );
        if in_session {
            v.push(
                cmd("session.rename", "Rename session", "Session")
                    .slash("rename")
                    .args(),
            );
            v.push(cmd("session.timeline", "Jump to message", "Session").slash("timeline"));
            if self.find_available() {
                v.push(cmd("session.find", "Find in session", "Session").slash("find"));
            }
            v.push(cmd("session.fork", "Fork session", "Session").slash("fork"));
            v.push(cmd("session.compact", "Compact session", "Session").slash("compact"));
            v.push(cmd("session.undo", "Undo previous message", "Session").slash("undo"));
            if has_revert {
                v.push(cmd("session.redo", "Redo", "Session").slash("redo"));
            }
            let thinking = if self.config.thinking() == "show" {
                "Collapse thinking"
            } else {
                "Expand thinking"
            };
            v.push(cmd("session.toggle.thinking", thinking, "Session").hidden());
            v.push(
                cmd(
                    "session.toggle.scrollbar",
                    "Toggle session scrollbar",
                    "Session",
                )
                .hidden(),
            );
            let grouping = if self.config.grouping() == "none" {
                "Group related tool calls"
            } else {
                "Show tool calls individually"
            };
            v.push(cmd("session.toggle.exploration_grouping", grouping, "Session").hidden());
            v.push(cmd(
                "session.verbosity.cycle",
                format!("Verbosity: {}", titlecase(self.config.verbosity())),
                "Session",
            ));
            v.push(
                cmd(
                    "session.messages_last_user",
                    "Jump to last user message",
                    "Session",
                )
                .hidden(),
            );
            v.push(cmd("session.message.next", "Next message", "Session").hidden());
            v.push(cmd("session.message.previous", "Previous message", "Session").hidden());
            v.push(cmd("session.message.user.next", "Next user message", "Session").hidden());
            v.push(
                cmd(
                    "session.message.user.previous",
                    "Previous user message",
                    "Session",
                )
                .hidden(),
            );
            v.push(cmd("messages.copy", "Copy last assistant message", "Session").slash("copy"));
            v.push(cmd("session.copy.id", "Copy session ID", "Session"));
            v.push(cmd("session.copy", "Copy session transcript", "Session"));
            v.push(cmd("session.export", "Export session transcript", "Session").slash("export"));
            v.push(cmd("session.background", "Background blocking tools", "Session").hidden());
            v.push(cmd(
                "session.child.first",
                "Toggle subagent picker",
                "Session",
            ));
            if self.queued_prompts().len() > 0 {
                v.push(cmd(
                    "session.queued_prompts",
                    "View queued prompts",
                    "Prompt",
                ));
            }
            if session.is_some_and(|s| s.parent_id.is_some()) {
                v.push(cmd("session.parent", "Go to parent session", "Session").hidden());
            }
            v.push(cmd("session.page.up", "Page up", "Session").hidden());
            v.push(cmd("session.page.down", "Page down", "Session").hidden());
            v.push(cmd("session.line.up", "Line up", "Session").hidden());
            v.push(cmd("session.line.down", "Line down", "Session").hidden());
            v.push(cmd("session.half.page.up", "Half page up", "Session").hidden());
            v.push(cmd("session.half.page.down", "Half page down", "Session").hidden());
            v.push(cmd("session.first", "First message", "Session").hidden());
            v.push(cmd("session.last", "Last message", "Session").hidden());
        }
        // Prompt commands.
        v.push(cmd("prompt.clear", "Clear prompt", "Prompt").hidden());
        v.push(cmd("prompt.submit", "Submit prompt", "Prompt").hidden());
        v.push(cmd("prompt.queue", "Queue prompt", "Prompt"));
        v.push(cmd("prompt.paste", "Paste", "Prompt").hidden());
        if self.running() {
            v.push(cmd("session.interrupt", "Interrupt session", "Session").hidden());
        }
        v.push(cmd("prompt.editor", "Open editor", "Session").slash("editor"));
        v.push(cmd("prompt.skills", "Skills", "Prompt").slash("skills"));
        v.push(cmd("session.move", "Manage workspaces", "Session").slash("worktrees"));
        if !self.editor.is_empty() {
            v.push(cmd("prompt.stash", "Stash prompt", "Prompt"));
        }
        if !self.stash.entries.is_empty() {
            v.push(cmd("prompt.stash.pop", "Stash pop", "Prompt"));
            v.push(cmd("prompt.stash.list", "Stash list", "Prompt"));
        }
        v.push(Cmd {
            id: "session.cd".into(),
            title: "Change working directory".into(),
            group: "",
            slash: Some("cd"),
            args: true,
            palette: false,
            ..Default::default()
        });
        // Session frame.
        if in_session {
            let open = self.sidebar_visible();
            v.push(cmd(
                "session.sidebar.toggle",
                if open { "Hide sidebar" } else { "Show sidebar" },
                "Session",
            ));
            let right = self.terminal_visible().is_some() && self.active_panel().is_none();
            if right || self.active_panel().is_some() {
                v.push(Cmd {
                    id: "pane.focus.left".into(),
                    title: "Focus session pane".into(),
                    ..Default::default()
                });
                v.push(Cmd {
                    id: "pane.focus.right".into(),
                    title: "Focus right pane".into(),
                    ..Default::default()
                });
            }
            if self.terminals_available {
                v.push(cmd(
                    "terminal.toggle",
                    if right {
                        "Hide terminal pane"
                    } else {
                        "Show terminal pane"
                    },
                    "Session",
                ));
                v.push(cmd("terminal.select", "Select terminal", "Session"));
                if right {
                    v.push(cmd("terminal.close", "Close terminal pane", "Session"));
                }
                v.push(cmd("session.terminal", "New terminal", "Session").slash("terminal"));
            }
        }
        // Plugins (built-in).
        if self.builtin_active("aflyx.btw") {
            v.push(Cmd {
                description: Some(
                    "One-shot answer from the session's context without adding to the conversation"
                        .into(),
                ),
                ..cmd("session.aside", "Ask a side question", "Session")
                    .slash("btw")
                    .args()
            });
        }
        v.push(cmd("plugins.list", "Plugins", "System").slash("plugins"));
        if self.builtin_active("aflyx.diffs") {
            v.push(cmd("diff.open", "Open diff viewer", "VCS").slash("diff"));
        }
        if self.builtin_active("aflyx.stats") {
            v.push(cmd("stats.open", "Usage statistics", "System").slash("stats"));
        }
        v
    }

    pub fn current_model_info(&self) -> Option<ModelInfo> {
        let m = self.current_model()?;
        self.model_list()
            .into_iter()
            .find(|x| x.provider_id == m.provider_id && x.id == m.id)
    }

    pub fn queued_prompts(&self) -> Vec<InboxItem> {
        self.session_id()
            .and_then(|s| self.store.pending.get(s))
            .map(|p| {
                p.iter()
                    .filter(|i| i.kind == "user" && i.delivery == "queue")
                    .cloned()
                    .collect()
            })
            .unwrap_or_default()
    }

    pub fn sidebar_visible(&self) -> bool {
        let Some(s) = self.session() else {
            return false;
        };
        if s.parent_id.is_some() {
            return false;
        }
        if let Some(open) = self.views.get(&s.id).and_then(|v| v.sidebar_open) {
            return open;
        }
        let rail = if self.vertical_tabs() {
            self.rail_width()
        } else {
            0
        };
        self.config.session_sidebar() == "auto" && self.size.0.saturating_sub(rail) > 120
    }

    pub fn open_dialog(&mut self, d: Dialog) {
        self.dialogs.clear();
        self.dialogs.push(d);
        self.autocomplete = None;
        self.dirty = true;
    }

    pub fn copy(&mut self, text: &str, toast: &str) {
        crate::clipboard::write(text);
        self.info(toast);
    }

    /// Run a command by id. Returns false when it did not handle the request.
    pub fn run_command(&mut self, id: &str, args: Option<String>) -> bool {
        let sid = self.session_id().map(|s| s.to_string());
        match id {
            "command.palette.show" => self.open_palette(),
            "session.list" => self.open_session_list(),
            "session.new" | "session.clear" => {
                if id == "session.clear"
                    && let Some(s) = &sid
                {
                    let root = self.store.root(s);
                    self.close_tab(&root);
                }
                self.dialogs.clear();
                self.navigate(Route::Home);
            }
            "open.menu" => self.open_open_dialog(),
            "model.list" => self.open_model_dialog(None),
            "agent.list" => {
                let current = self.current_agent().map(|a| a.id);
                let opts: Vec<Opt> = self
                    .agents()
                    .into_iter()
                    .map(|a| {
                        Opt::new(a.id.clone(), a.id.clone()).desc(a.description.unwrap_or_default())
                    })
                    .collect();
                let mut s = Select::new("Select agent", opts);
                s.current = current;
                s.search_in_title = true;
                s.title_placeholder = Some("Search agents".into());
                self.open_dialog(Dialog::select("agent", s, Size::Medium));
            }
            "agent.cycle" | "agent.cycle.reverse" => {
                let agents = self.agents();
                if agents.is_empty() {
                    return true;
                }
                let cur = self.current_agent().map(|a| a.id).unwrap_or_default();
                // A hidden current agent is not listed: moving starts from before the first (`findIndex` -1).
                let i = agents
                    .iter()
                    .position(|a| a.id == cur)
                    .map_or(-1, |p| p as isize);
                let d = if id == "agent.cycle" { 1 } else { -1 };
                let n = agents.len() as isize;
                let next = i + d;
                let next = agents[if next < 0 {
                    n - 1
                } else if next >= n {
                    0
                } else {
                    next
                } as usize]
                    .id
                    .clone();
                self.set_agent(&next);
            }
            "variant.cycle" => {
                let Some(info) = self.current_model_info() else {
                    return true;
                };
                let variants: Vec<String> = info.variants.iter().map(|v| v.id.clone()).collect();
                let next = cycle_variant(self.current_variant().as_deref(), &variants);
                if let Some(mut m) = self.current_model() {
                    self.models.set_variant(
                        &format!("{}/{}", m.provider_id, m.id),
                        Some(next.as_deref().unwrap_or("default")),
                    );
                    m.variant = next;
                    self.set_model(m, false);
                }
            }
            "variant.list" => {
                let Some(info) = self.current_model_info().filter(|m| !m.variants.is_empty())
                else {
                    self.toast(
                        Toast::new("info", "The current model does not support any variants.")
                            .title("No variants available"),
                    );
                    return true;
                };
                let mut opts = vec![Opt::new("Default", "default")];
                opts.extend(
                    info.variants
                        .iter()
                        .filter(|v| v.id != "default")
                        .map(|v| Opt::new(v.id.clone(), v.id.clone())),
                );
                let mut s = Select::new("Select variant", opts);
                s.flat = true;
                // The new designs leave out the search in this short list.
                s.render_filter = !self.new_designs();
                s.current = Some(self.current_variant().unwrap_or_else(|| "default".into()));
                self.open_dialog(Dialog::select("variant", s, Size::Medium));
            }
            "model.cycle_recent" | "model.cycle_recent_reverse" => {
                let list = self.model_list();
                let recent: Vec<ModelRef> = self
                    .models
                    .recent
                    .iter()
                    .filter(|r| {
                        list.iter()
                            .any(|m| m.provider_id == r.provider_id && m.id == r.model_id)
                    })
                    .map(|r| ModelRef {
                        provider_id: r.provider_id.clone(),
                        id: r.model_id.clone(),
                        variant: None,
                    })
                    .collect();
                self.cycle_models(recent, id.ends_with("reverse"));
            }
            "model.cycle_favorite" | "model.cycle_favorite_reverse" => {
                let fav: Vec<ModelRef> = self
                    .models
                    .favorite
                    .iter()
                    .map(|r| ModelRef {
                        provider_id: r.provider_id.clone(),
                        id: r.model_id.clone(),
                        variant: None,
                    })
                    .collect();
                if fav.is_empty() {
                    self.info("Add a favorite model to use this shortcut");
                    return true;
                }
                self.cycle_models(fav, id.ends_with("reverse"));
            }
            "mcp.list" => self.open_mcp_dialog(),
            "usage.show" => self.open_usage(),
            "provider.connect" => self.open_integrations(true, None, false),
            "aflyx.settings" => self.open_settings(None),
            "aflyx.status" => self.open_status(),
            "aflyx.policy" => self.open_policy(),
            "aflyx.policy_audit" => self.open_policy_audit(),
            "aflyx.policy_edit" => super::policy_editor::open(self),
            "aflyx.lsp" => self.open_lsp_command(args.as_deref()),
            "aflyx.problems" => self.open_problems(args.as_deref()),
            "aflyx.view" => self.open_view(args.as_deref()),
            "aflyx.workflows" => self.open_workflows(),
            "aflyx.workflow_run" => self.run_workflow_command(args.as_deref()),
            "aflyx.workflow_graph" => self.open_workflow_graph(args.as_deref()),
            "aflyx.workflow_nodes" => self.open_workflow_nodes(args.as_deref()),
            "aflyx.workflow_editor" => self.open_workflow_editor(args.as_deref()),
            "aflyx.workflow_cancel" => self.cancel_workflow_run_command(args.as_deref()),
            "aflyx.workflow_retry" => self.retry_workflow_run_command(args.as_deref()),
            "aflyx.approval_context" => self.approval_context_command(args.as_deref()),
            "aflyx.approval_request_change" => self.request_change_command(args.as_deref()),
            "aflyx.task_board" => self.open_task_board(),
            "aflyx.task_claim" => self.task_claim_command(args.as_deref()),
            "aflyx.task_complete" => self.task_complete_command(args.as_deref()),
            "aflyx.task_fail" => self.task_fail_command(args.as_deref()),
            "aflyx.task_retry" => self.task_retry_command(args.as_deref()),
            "aflyx.memory_explore" => self.explore_memory_command(args.as_deref()),
            "aflyx.memory_edit" => self.edit_memory_command(args.as_deref()),
            "aflyx.memory_forget" => self.forget_memory_command(args.as_deref()),
            "aflyx.memory_replace" => self.replace_memory_command(args.as_deref()),
            "aflyx.approvals" => self.open_approvals(),
            "aflyx.approve" => self.decide_approval_command(args.as_deref(), true),
            "aflyx.deny" => self.decide_approval_command(args.as_deref(), false),
            "aflyx.memory_search" => self.search_memory_hybrid(args.as_deref()),
            "aflyx.tasks" => self.open_tasks(),
            "aflyx.memories" => self.open_memories(),
            "aflyx.cron_next" => self.run_cron_next(args.as_deref()),
            "aflyx.update" => self.open_update(false),
            super::update::NOTIFICATION_CLICK => self.update_notification_click(),
            "aflyx.debug" => self.open_debug(),
            "server.pair" | "location.reload" if id == "location.reload" => {
                self.toast(Toast::new("info", "Reloading configuration…").duration(30000));
                let c = self.client.clone();
                self.call(async move { c.location_reload().await }, |app, _| {
                    app.toast(Toast::new("success", "Configuration reloaded"));
                });
            }
            "server.pair" => self.open_pair(),
            "service.restart" => {
                let Some(service) = self.opts.service.clone() else {
                    return false;
                };
                self.dialogs.clear();
                self.toast(Toast::new("info", "Restarting service…").duration(30000));
                // Resolves once the replacement service is healthy; the event stream
                // reattaches through the reconnect loop.
                let c = self.client.clone();
                self.call(
                    async move {
                        let endpoint = (service.restart)().await?;
                        c.set_endpoint(&endpoint);
                        Ok(())
                    },
                    |app, _| app.toast(Toast::new("success", "Service restarted")),
                );
            }
            "theme.switch" => self.open_theme_dialog(),
            "theme.switch_mode" => {
                let other = self.themes.effective_mode().other();
                if !self.themes.supports(other) {
                    return false;
                }
                self.themes.lock = Some(other);
                self.themes.set_mode(other);
                self.config.set("theme.mode", Some(json!(other.as_str())));
                self.reload_theme();
            }
            "theme.mode.lock" => {
                if self.themes.lock.is_some() {
                    self.themes.lock = None;
                    self.config.set("theme.mode", Some(json!("system")));
                } else {
                    let m = self.themes.effective_mode();
                    self.themes.lock = Some(m);
                    self.config.set("theme.mode", Some(json!(m.as_str())));
                }
            }
            "help.show" => self.open_dialog(Dialog::new("help", Body::Help)),
            "docs.open" => {
                open_url("https://aflyxcode.pages.dev/docs/");
                self.dialogs.clear();
            }
            "app.exit" => self.quit = true,
            "app.console" | "app.debug" => {}
            "terminal.suspend" => {
                #[cfg(unix)]
                {
                    self.suspend_requested = true;
                }
            }
            "terminal.title.toggle" => {
                let v = !self.config.terminal_title();
                self.config.set("terminal.title", Some(json!(v)));
            }
            "app.toggle.animations" => {
                let v = !self.config.animations();
                self.config.set("animations", Some(json!(v)));
            }
            "app.toggle.file_context" => {
                let v = !self.config.prompt_editor();
                self.config.set("prompt.editor", Some(json!(v)));
            }
            "app.toggle.diffwrap" => {
                let v = if self.config.diffs_wrap() == "none" {
                    "word"
                } else {
                    "none"
                };
                self.config.set("diffs.wrap", Some(json!(v)));
            }
            "app.toggle.paste_summary" => {
                let v = if self.config.prompt_paste() == "full" {
                    "compact"
                } else {
                    "full"
                };
                self.config.set("prompt.paste", Some(json!(v)));
            }
            "session.tab.close" => {
                if let Some(s) = sid {
                    let root = self.store.root(&s);
                    self.close_tab(&root);
                }
            }
            "session.tab.reopen" => {
                if let Some(t) = self.closed_tabs.pop() {
                    self.navigate(Route::Session(t));
                }
            }
            "session.tab.next" | "session.tab.previous" => {
                if self.tabs.is_empty() {
                    return false;
                }
                let cur = sid.map(|s| self.store.root(&s));
                let i = cur.and_then(|c| self.tabs.iter().position(|t| *t == c));
                let n = self.tabs.len() as isize;
                let next = match i {
                    Some(i) => {
                        (((i as isize) + if id.ends_with("next") { 1 } else { -1 }) % n + n) % n
                    }
                    None => 0,
                };
                let t = self.tabs[next as usize].clone();
                self.navigate(Route::Session(t));
            }
            _ if id.starts_with("session.tab.select.") => {
                let n: usize = id
                    .rsplit('.')
                    .next()
                    .and_then(|n| n.parse().ok())
                    .unwrap_or(1);
                match self.tabs.get(n - 1).cloned() {
                    Some(t) => self.navigate(Route::Session(t)),
                    None => return false,
                }
            }
            _ if id.starts_with("session.quick_switch.") => {
                let n: usize = id
                    .rsplit('.')
                    .next()
                    .and_then(|n| n.parse().ok())
                    .unwrap_or(1);
                let slots: Vec<String> = self
                    .pins
                    .pinned
                    .iter()
                    .filter(|p| {
                        self.store
                            .sessions
                            .get(*p)
                            .is_some_and(|s| s.parent_id.is_none())
                    })
                    .take(9)
                    .cloned()
                    .collect();
                match slots.get(n - 1).cloned() {
                    Some(t) => self.navigate(Route::Session(t)),
                    None => return false,
                }
            }
            "session.rename" => {
                let Some(s) = sid else { return false };
                match args.as_deref().map(|a| a.trim()) {
                    Some(t) if !t.is_empty() => self.rename(&s, t),
                    Some(_) => self.generate_title(&s),
                    None => {
                        let title = self
                            .session()
                            .map(|x| x.display_title())
                            .unwrap_or_default();
                        let mut d = Dialog::new(
                            "rename",
                            Body::Prompt(PromptDialog::new(
                                "Rename session",
                                "Session title",
                                &title,
                            )),
                        );
                        d.data = json!(s);
                        self.open_dialog(d);
                    }
                }
            }
            "session.timeline" => self.open_timeline(),
            "session.find" => {
                if !self.find_available() {
                    return false;
                }
                self.find_open();
            }
            "session.fork" => self.open_fork(None),
            "session.compact" => {
                let Some(s) = sid else { return false };
                let mid = crate::util::message_id();
                let c = self.client.clone();
                let model = self.current_model();
                self.call(
                    async move {
                        if let Some(m) = model {
                            c.switch_model(&s, &m).await?;
                        }
                        c.compact(&s, &mid).await
                    },
                    |app, item| {
                        app.store.admit_local(item);
                        app.dirty = true;
                    },
                );
            }
            "session.undo" => self.undo(),
            "session.redo" => {
                let Some(s) = sid else { return false };
                if self.session().is_none_or(|x| x.revert.is_none()) {
                    return false;
                }
                self.redo(s);
            }
            "session.toggle.thinking" => {
                let v = if self.config.thinking() == "show" {
                    "hide"
                } else {
                    "show"
                };
                self.config.set("session.thinking", Some(json!(v)));
            }
            "session.toggle.scrollbar" => {
                let v = !self.config.session_scrollbar();
                self.config.set("session.scrollbar", Some(json!(v)));
            }
            "session.toggle.exploration_grouping" => {
                let v = if self.config.grouping() == "none" {
                    "auto"
                } else {
                    "none"
                };
                self.config.set("session.grouping", Some(json!(v)));
            }
            "session.verbosity.cycle" => {
                let v = match self.config.verbosity() {
                    "low" => "medium",
                    "medium" => "high",
                    _ => "low",
                };
                self.config.set("session.verbosity", Some(json!(v)));
            }
            "messages.copy" => {
                let Some(s) = sid else { return false };
                self.dialogs.clear();
                match last_assistant_text(
                    self.store.messages(&s),
                    self.session()
                        .and_then(|x| x.revert.as_ref())
                        .map(|r| r.message_id.as_str()),
                ) {
                    None => self.toast(Toast::new("error", "No assistant messages found")),
                    Some(t) if t.is_empty() => self.toast(Toast::new(
                        "error",
                        "No text content found in last assistant message",
                    )),
                    Some(t) => {
                        crate::clipboard::write(&t);
                        self.toast(Toast::new("success", "Message copied to clipboard!"));
                    }
                }
            }
            "session.copy.id" => {
                let Some(s) = sid else { return false };
                self.dialogs.clear();
                crate::clipboard::write(&s);
                self.toast(Toast::new("success", "Session ID copied to clipboard!"));
            }
            "session.copy" => {
                let Some(s) = sid else { return false };
                let text = self.transcript_markdown(&s, true, true);
                crate::clipboard::write(&text);
                self.toast(Toast::new(
                    "success",
                    "Session transcript copied to clipboard!",
                ));
            }
            "session.export" => {
                if sid.is_none() {
                    return false;
                }
                if self.new_designs() {
                    self.export_list(crate::ui::dialog::ExportOptions::default(), "format");
                } else {
                    self.open_dialog(Dialog::new(
                        "export",
                        Body::Export(crate::ui::dialog::ExportOptions::default()),
                    ));
                }
            }
            "session.background" => {
                let Some(s) = sid else { return false };
                if !self.running() || self.autocomplete.is_some() {
                    return false;
                }
                let c = self.client.clone();
                self.call(async move { c.background(&s).await }, |_, _| {});
            }
            "session.child.first" => {
                if sid.is_none() {
                    return false;
                }
                match args.as_deref() {
                    Some(tab @ ("shell" | "subagents" | "scripts")) => self.open_composer_tab(tab),
                    _ => self.toggle_composer(),
                }
            }
            "session.queued_prompts" => self.open_queued(),
            "session.parent" => {
                let Some(p) = self.session().and_then(|s| s.parent_id.clone()) else {
                    return false;
                };
                self.navigate(Route::Session(p));
            }
            "session.page.up"
            | "session.page.down"
            | "session.half.page.up"
            | "session.half.page.down"
            | "session.line.up"
            | "session.line.down"
            | "session.first"
            | "session.last" => {
                if sid.is_none() {
                    return false;
                }
                let h = self.transcript_rect.height.max(1) as usize;
                let amount = match id {
                    "session.page.up" | "session.page.down" => h / 2,
                    "session.half.page.up" | "session.half.page.down" => h / 4,
                    "session.first" | "session.last" => usize::MAX / 4,
                    _ => 1,
                };
                if id == "session.first" {
                    if let Some(s) = sid.clone() {
                        self.fetch_older(&s);
                    }
                }
                let up = id.ends_with("up") || id == "session.first";
                self.scroll(up, amount.max(1));
            }
            "session.messages_last_user"
            | "session.message.next"
            | "session.message.previous"
            | "session.message.user.next"
            | "session.message.user.previous" => {
                if sid.is_none() {
                    return false;
                }
                self.navigate_message(id);
            }
            "session.interrupt" => return self.interrupt_key(),
            "pane.focus.left" | "pane.focus.right" => {
                let panel = self.active_panel().is_some();
                if (self.terminal_visible().is_none() && !panel) || !self.dialogs.is_empty() {
                    return false;
                }
                // A full-screen panel has no session pane beside it to focus.
                if id == "pane.focus.left" && self.panel_fullscreen() {
                    return false;
                }
                self.right_focus = id == "pane.focus.right";
                if panel {
                    self.dirty = true;
                    return true;
                }
                if self.right_focus
                    && let Some(p) = self.terminal_visible()
                    && let Some(st) = self.terminal_states.get_mut(&p)
                {
                    st.interact();
                }
            }
            "terminal.toggle" => {
                let Some(s) = sid else { return false };
                if self.active_panel().is_some() && self.terminal_visible().is_some() {
                    self.close_panel();
                }
                if self.terminal_visible().is_some() && self.active_panel().is_none() {
                    self.terminal_open = false;
                    self.right_focus = false;
                } else {
                    self.terminal_open = true;
                    let (list, selected) = self.session_terminals(&s);
                    match selected.or_else(|| {
                        list.first().and_then(|t| {
                            t.get("id").and_then(|x| x.as_str()).map(|x| x.to_string())
                        })
                    }) {
                        Some(p) => self.select_terminal(&s, Some(&p)),
                        None => self.new_terminal(&s),
                    }
                }
            }
            "terminal.close" => {
                let Some(s) = sid else { return false };
                if self.terminal_visible().is_none() {
                    return false;
                }
                self.select_terminal(&s, None);
            }
            "terminal.select" => {
                let Some(s) = sid else { return false };
                if self.panel_fullscreen() {
                    self.close_panel();
                }
                let (list, selected) = self.session_terminals(&s);
                let mut opts: Vec<Opt> = list
                    .iter()
                    .filter_map(|t| {
                        let id = t.get("id")?.as_str()?.to_string();
                        let title = t
                            .get("foregroundProcess")
                            .and_then(|x| x.as_str())
                            .or(t.get("title").and_then(|x| x.as_str()))
                            .unwrap_or("Terminal")
                            .to_string();
                        Some(Opt::new(title, id))
                    })
                    .collect();
                opts.push(Opt::new("+ New terminal", "new"));
                let mut sel = Select::new("Terminals", opts);
                sel.render_filter = false;
                sel.current = selected;
                self.open_dialog(Dialog::select("terminal", sel, Size::Medium));
            }
            "session.terminal" => {
                let Some(s) = sid else { return false };
                self.terminal_open = true;
                self.new_terminal(&s);
            }
            "session.sidebar.toggle" => {
                let Some(s) = sid else { return false };
                self.terminal_open = false;
                self.right_focus = false;
                let visible = self.sidebar_visible() && self.active_panel().is_none();
                if !visible && self.active_panel().is_some() {
                    self.close_panel();
                }
                self.view(&s).sidebar_open = Some(!visible);
                self.config.set(
                    "session.sidebar",
                    Some(json!(if visible { "hide" } else { "auto" })),
                );
            }
            "session.aside" => {
                let Some(s) = sid else {
                    self.toast(Toast::new("warning", "Open a session first"));
                    return true;
                };
                match args.filter(|a| !a.trim().is_empty()) {
                    Some(q) => self.side_question(&s, &q),
                    None => {
                        let mut d = Dialog::new(
                            "btw",
                            Body::Prompt(PromptDialog::new("/btw", "Ask anything", "")),
                        );
                        d.data = json!(s);
                        self.open_dialog(d);
                    }
                }
            }
            "session.cd" => self.change_directory(args.unwrap_or_default()),
            "plugins.list" => self.open_plugins(),
            "diff.open" => self.open_diff(),
            "stats.open" => self.open_stats(),
            "session.move" => self.open_worktrees_dialog(),
            "prompt.images.view" => return self.view_prompt_images(),
            "prompt.skills" => {
                let skills = self
                    .loc()
                    .and_then(|l| l.skills.clone())
                    .unwrap_or_default();
                let longest = skills.iter().map(|s| s.name.len()).max().unwrap_or(0);
                let opts: Vec<Opt> = skills
                    .iter()
                    .map(|s| {
                        Opt::new(format!("{:<longest$}", s.name), s.id.clone())
                            .desc(locale::collapse_ws(s.description.as_deref().unwrap_or("")))
                    })
                    .collect();
                let mut sel = Select::new("Skills", opts);
                sel.empty = Some("No skills available".into());
                sel.no_match = Some("No skills found".into());
                self.open_dialog(Dialog::select("skill", sel, Size::Large));
            }
            "prompt.stash" => {
                if self.editor.is_empty() {
                    return false;
                }
                // The entry keeps shell mode; the composer goes back to normal (2.4.3).
                self.stash.push(self.editor.info());
                self.history.reset();
                self.editor.clear();
                self.composer_reset();
                self.editor.shell = false;
            }
            "prompt.stash.pop" => match self.stash.pop() {
                Some(p) => {
                    self.history.reset();
                    self.editor.set(&p);
                }
                None => return false,
            },
            "prompt.stash.list" => self.open_stash(),
            "prompt.editor" => self.open_external_editor(),
            "prompt.clear" => {
                if self.editor.is_empty() {
                    return false;
                }
                let info = self.editor.info();
                if info.text.trim().chars().count() >= 20
                    || !info.pasted.is_empty()
                    || !info.files.is_empty()
                    || !info.agents.is_empty()
                {
                    self.history.append(info);
                }
                self.history.reset();
                self.editor.clear();
                self.composer_reset();
                self.autocomplete = None;
            }
            "prompt.submit" => {
                self.submit("steer");
                self.dialogs.clear();
            }
            "prompt.queue" => self.submit("queue"),
            "prompt.paste" => self.paste_clipboard(),
            _ => return false,
        }
        self.dirty = true;
        true
    }

    fn cycle_models(&mut self, list: Vec<ModelRef>, reverse: bool) {
        if list.is_empty() {
            return;
        }
        let cur = self.current_model();
        let i = cur.and_then(|c| {
            list.iter()
                .position(|m| m.provider_id == c.provider_id && m.id == c.id)
        });
        let n = list.len() as isize;
        let next = match i {
            Some(i) => (((i as isize) + if reverse { -1 } else { 1 }) % n + n) % n,
            None => 0,
        };
        let m = list[next as usize].clone();
        self.set_model(m, true);
    }

    pub fn rename(&mut self, sid: &str, title: &str) {
        let c = self.client.clone();
        let s = sid.to_string();
        let t = title.to_string();
        self.spawn(
            async move { c.session_update(&s, json!({ "title": t })).await },
            |app, r| {
                if let Err(e) = r {
                    app.toast(Toast::new(
                        "error",
                        format!(
                            "Failed to rename session: {}",
                            crate::api::error_message(&e)
                        ),
                    ));
                }
            },
        );
    }

    /// `data.session.title.generate` (`context/data.tsx`): `/rename` without a title asks the server for a new one.
    /// The session stays pending (its tab title shimmers) until the renamed session is synced here, since the
    /// HTTP answer can beat the rename event.
    pub fn generate_title(&mut self, sid: &str) {
        if !self.title_generating.insert(sid.to_string()) {
            return;
        }
        let c = self.client.clone();
        let s = sid.to_string();
        self.spawn(
            async move {
                c.session_update(&s, json!({ "title": "" })).await?;
                c.session_get(&s).await
            },
            {
                let sid = sid.to_string();
                move |app, r| {
                    app.title_generating.remove(&sid);
                    match r {
                        Ok(info) => app.store.remember(info),
                        Err(e) => app.toast_error(&e),
                    }
                    app.dirty = true;
                }
            },
        );
    }

    pub fn transcript_markdown(&self, sid: &str, thinking: bool, tools: bool) -> String {
        let Some(s) = self.store.session(sid) else {
            return String::new();
        };
        let mut body = Vec::new();
        for m in self.store.messages(sid) {
            match m.kind.as_str() {
                "user" => body.push(format!("## User\n\n{}", m.text_str())),
                "shell" => body.push(format!(
                    "## Shell\n\n```\n$ {}\n{}\n```",
                    m.command.as_deref().unwrap_or(""),
                    m.output.as_ref().map(|o| o.output.as_str()).unwrap_or("")
                )),
                "assistant" => {
                    let mut parts = Vec::new();
                    for c in &m.content {
                        match c {
                            Content::Text { text, .. } => parts.push(text.clone()),
                            Content::Reasoning { text, .. } if thinking => {
                                parts.push(format!("_Thinking:_\n\n{text}"))
                            }
                            Content::Tool(t) if tools => {
                                let input = match &t.state.input {
                                    Value::String(s) => s.clone(),
                                    v => serde_json::to_string_pretty(v).unwrap_or_default(),
                                };
                                let output = if t.state.status == "error" {
                                    t.state
                                        .error
                                        .as_ref()
                                        .map(|e| e.message.clone())
                                        .unwrap_or_default()
                                } else {
                                    crate::ui::transcript::tool_output(t).unwrap_or_default()
                                };
                                parts.push(format!(
                                    "**Tool: {}**\n\n**Input:**\n```json\n{input}\n```\n\n{output}",
                                    t.name
                                ));
                            }
                            _ => {}
                        }
                    }
                    if !parts.is_empty() {
                        body.push(format!("## Assistant\n\n{}", parts.join("\n\n")));
                    }
                }
                _ => {}
            }
        }
        let fmt = |ms: i64| {
            use chrono::{Local, TimeZone};
            Local
                .timestamp_millis_opt(ms)
                .single()
                .map(|d| d.format("%-m/%-d/%Y, %-I:%M:%S %p").to_string())
                .unwrap_or_default()
        };
        format!(
            "# {}\n\n**Session ID:** {}\n**Created:** {}\n**Updated:** {}\n\n---\n\n{}\n",
            s.display_title(),
            s.id,
            fmt(s.time.created),
            fmt(s.time.updated),
            body.join("\n\n---\n\n")
        )
    }

    /// Export flow (`DialogExportOptions` → copy or a file in the working directory → `DialogExportResult`).
    /// `DialogExportOptions` under the new designs: a list of values (↑/↓ moves, ←/→ or space changes), `copy c` and
    /// `save to file enter` in the footer. `focus` is the selected row.
    pub(super) fn export_list(&mut self, o: crate::ui::dialog::ExportOptions, focus: &str) {
        let include = |v: bool| (if v { "include" } else { "exclude" }).to_string();
        let row = |title: &str, value: &str, shown: String| {
            let mut opt = Opt::new(title, value);
            opt.choice = Some((shown, false));
            opt
        };
        let mut opts = vec![
            row(
                "Format",
                "format",
                (if o.json { "json" } else { "markdown" }).into(),
            ),
            row(
                "Location",
                "location",
                (if o.temp { "temp" } else { "project" }).into(),
            ),
        ];
        if o.json {
            opts.push(
                row(
                    "Sanitize",
                    "sanitize",
                    (if o.sanitize { "on" } else { "off" }).into(),
                )
                .cat("Options"),
            );
        } else {
            opts.push(row("Thinking", "thinking", include(o.thinking)).cat("Options"));
            opts.push(row("Tools", "tools", include(o.tools)).cat("Options"));
        }
        let mut s = Select::new("Export session", opts);
        s.render_filter = false;
        s.actions = vec![
            Action {
                id: "key:c".into(),
                title: "copy".into(),
                right: false,
                disabled: false,
                hidden: false,
                no_selection: true,
                primary: Some(true),
            },
            Action::key("left"),
            Action::key("right"),
            Action::key("space"),
        ];
        s.hints_right = vec![("save to file".into(), "enter".into())];
        s.hints_right_primary = true;
        if let Some(i) = s
            .visible()
            .iter()
            .position(|i| s.options[*i].value == focus)
        {
            s.selected = i;
        }
        let mut d = Dialog::select("export-list", s, Size::Medium);
        d.data = serde_json::to_value(&o).unwrap_or_default();
        if self
            .dialogs
            .last()
            .is_some_and(|d| d.purpose == "export-list")
        {
            self.dialogs.pop();
        }
        self.open_dialog(d);
    }

    /// Change the selected export option (`←`/`→`/space).
    pub(super) fn export_list_change(&mut self, row: &str) {
        let Some(d) = self.dialogs.last() else { return };
        let mut o: crate::ui::dialog::ExportOptions =
            serde_json::from_value(d.data.clone()).unwrap_or_default();
        match row {
            "format" => o.json = !o.json,
            "location" => o.temp = !o.temp,
            "thinking" => o.thinking = !o.thinking,
            "tools" => o.tools = !o.tools,
            "sanitize" => o.sanitize = !o.sanitize,
            _ => return,
        }
        self.export_list(o, row);
    }

    pub fn export_session(&mut self, opts: crate::ui::dialog::ExportOptions, copy: bool) {
        let Some(sid) = self.session_id().map(|s| s.to_string()) else {
            return;
        };
        self.dialogs.clear();
        let done = move |app: &mut App, text: String, ext: &str| {
            if copy {
                app.copy(&text, "Copied to clipboard");
                return;
            }
            // 2.2.7 (#62253): saved in the working directory, `session-<uuid>.<md|json>`; the new designs can pick
            // the temporary directory.
            let dir = if opts.temp {
                std::env::temp_dir()
            } else {
                std::env::current_dir().unwrap_or_else(|_| std::path::PathBuf::from("."))
            };
            let path = export_path(&dir, ext);
            let written = path
                .parent()
                .map(std::fs::create_dir_all)
                .unwrap_or(Ok(()))
                .and_then(|_| std::fs::write(&path, text));
            match written {
                Ok(_) => {
                    let path = path.to_string_lossy().to_string();
                    let mut d = Dialog::text("export-result", export_result(app, &path, false));
                    d.data = json!({ "path": path });
                    app.open_dialog(d);
                }
                Err(e) => app.toast(Toast::new("error", e.to_string())),
            }
        };
        if opts.json {
            let c = self.client.clone();
            let sanitize = opts.sanitize;
            self.call(
                async move { c.export(&sid, sanitize).await },
                move |app, v| {
                    let text = serde_json::to_string_pretty(&v).unwrap_or_default();
                    done(app, text, "json");
                },
            );
        } else {
            let text = self.transcript_markdown(&sid, opts.thinking, opts.tools);
            done(self, text, "md");
        }
    }

    fn side_question(&mut self, sid: &str, question: &str) {
        // session.generate exposes the session's tools but runs no tool loop, so a
        // tool call would surface as an empty answer.
        const INSTRUCTIONS: &str = "The user is asking a quick side question about the conversation so far. Answer directly and concisely in markdown from what you already know. Do not call any tools and do not take any actions.";
        let c = self.client.clone();
        let s = sid.to_string();
        let q = question.to_string();
        let prompt = format!("{INSTRUCTIONS}\n\n{q}");
        self.call(
            async move { c.generate(&s, &prompt).await },
            move |app, text| {
                let text = text.trim().to_string();
                let d = btw_answer(app, &q, &text, false);
                app.open_dialog(d);
            },
        );
    }

    fn change_directory(&mut self, input: String) {
        let input = input.trim().to_string();
        if input.is_empty() {
            self.toast(Toast::new("error", "Directory is required"));
            return;
        }
        let base = self.location_dir();
        let dir = if let Some(rest) = input.strip_prefix("~") {
            format!(
                "{}{}",
                aflyx_util::global::os_home().to_string_lossy(),
                rest
            )
        } else if input.starts_with('/') {
            input.clone()
        } else {
            format!("{}/{}", base.trim_end_matches('/'), input)
        };
        let dir = aflyx_util::fs::canonicalize(&dir)
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or(dir);
        let c = self.client.clone();
        match self.session_id().map(|s| s.to_string()) {
            Some(s) => {
                let d = dir.clone();
                self.spawn(async move { c.session_move(&s, &d).await }, |app, r| {
                    if let Err(e) = r {
                        app.toast(
                            Toast::new("error", crate::api::error_message(&e))
                                .title("Failed to change directory"),
                        );
                    }
                });
            }
            None => {
                let d = dir.clone();
                self.spawn(
                    async move { c.location_get(Some(&d)).await },
                    |app, r| match r {
                        Ok(info) => {
                            app.opts.directory = info.directory.clone();
                            app.client.directory = info.directory.clone();
                            app.store.directory = info.directory.clone();
                            let d = info.directory.clone();
                            app.store.location_mut(&d).info = Some(info);
                            app.sync_location();
                        }
                        Err(e) => app.toast(
                            Toast::new("error", crate::api::error_message(&e))
                                .title("Failed to change directory"),
                        ),
                    },
                );
            }
        }
    }

    fn open_external_editor(&mut self) {
        self.editor_requested = true;
    }

    fn paste_clipboard(&mut self) {
        if let Some(png) = crate::clipboard::read_png() {
            let label = self.editor.next_attachment_label("Image");
            self.editor.insert_chip(&label, crate::ui::prompt::ChipKind::Paste, json!({ "uri": format!("data:image/png;base64,{png}"), "name": "clipboard", "mime": "image/png" }), true);
            return;
        }
        match crate::clipboard::read_text_checked() {
            Ok(Some(text)) => self.paste(&text),
            Ok(None) => {}
            // 2.2.7: a clipboard that cannot be read says so instead of doing nothing.
            Err(message) => self.toast(Toast::new("error", message)),
        }
    }

    // ---- dialogs -----------------------------------------------------------

    pub fn open_palette(&mut self) {
        let kb = &self.keybinds;
        let cmds: Vec<Cmd> = self
            .commands()
            .into_iter()
            .filter(|c| c.palette && c.id != "command.palette.show")
            .collect();
        let mut opts: Vec<Opt> = Vec::new();
        for c in cmds.iter().filter(|c| c.suggested) {
            let mut o = Opt::new(c.title.clone(), format!("suggested:{}", c.id)).cat("Suggested");
            o.footer = Some(kb.shortcut_all(&c.id)).filter(|f| !f.is_empty());
            o.description = c.description.clone();
            opts.push(o);
        }
        for c in &cmds {
            let mut o = Opt::new(c.title.clone(), c.id.clone()).cat(c.group);
            let footer = kb.shortcut_all(&c.id);
            o.footer = Some(footer.clone()).filter(|f| !f.is_empty());
            o.description = c.description.clone();
            o.search_text = Some(format!(
                "{} {}",
                c.id,
                c.description.clone().unwrap_or_default()
            ));
            o.search_footer = Some(if footer.is_empty() {
                c.group.to_string()
            } else {
                format!("{} · {footer}", c.group)
            });
            opts.push(o);
        }
        for (cat, title, path, _, _, _) in settings() {
            let mut o = Opt::new(title, format!("setting:{path}")).cat(cat);
            o.search_footer = Some(format!("Settings · {cat}"));
            o.search_text = Some(setting_keywords(path).into());
            o.disabled = true;
            opts.push(o);
        }
        let mut s = Select::new("Commands", opts);
        s.flat = true;
        s.threshold = 0.7;
        s.search_in_title = true;
        s.title_placeholder = Some("Search commands".into());
        self.palette_session = Default::default();
        self.open_dialog(Dialog::select("palette", s, Size::Medium));
    }

    /// `useConnected`: `hasConnectedProvider` over the location's integrations, providers and models (each empty
    /// until loaded).
    pub fn has_connected_provider(&self) -> bool {
        let Some(l) = self.loc() else { return false };
        super::integration::has_connected_provider(
            l.integrations.as_deref().unwrap_or_default(),
            l.providers.as_deref().unwrap_or_default(),
            l.models.as_deref().unwrap_or_default(),
        )
    }

    /// Open the model picker (`DialogModel`). Since 2.2.7 it has no usage action and does not reload the limits.
    /// With `integration` (2.4.3, after connecting one) it lists only the models of that integration's providers,
    /// such as AflyxCode's workspace models and OpenCode Go, under the integration's name.
    pub fn open_model_dialog(&mut self, integration: Option<String>) {
        let priority: Vec<String> = self
            .models
            .favorite
            .iter()
            .map(|f| format!("{}/{}", f.provider_id, f.model_id))
            .collect();
        self.model_dialog(integration, priority);
    }

    /// The picker's models: not deprecated and, with an integration, of one of its providers.
    fn picker_models(&self, integration: Option<&str>) -> Vec<ModelInfo> {
        let providers = self.providers();
        self.model_list()
            .into_iter()
            .filter(|m| m.status != "deprecated")
            .filter(|m| {
                integration.is_none_or(|i| {
                    m.provider_id == i
                        || providers.iter().any(|p| {
                            p.id == m.provider_id && p.integration_id.as_deref() == Some(i)
                        })
                })
            })
            .collect()
    }

    /// The picker's title: the integration's name, else "Select model".
    fn picker_title(&self, integration: Option<&str>) -> String {
        let dir = self.location_dir();
        integration
            .and_then(|i| {
                let list = self
                    .store
                    .locations
                    .get(&dir)
                    .and_then(|l| l.integrations.clone())
                    .unwrap_or_default();
                list.iter()
                    .find(|x| x.get("id").and_then(Value::as_str) == Some(i))
                    .and_then(|x| x.get("name")?.as_str().map(str::to_string))
            })
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| "Select model".into())
    }

    /// `DialogModel` (legacy layout): Favorites and Recent sections while not searching, then every
    /// model in the server's order (grouped by provider when connected, free first). Without a connection the flat
    /// list puts the favorites of `priority` (the snapshot taken when the picker opened) first.
    pub(super) fn model_dialog(&mut self, provider: Option<String>, priority: Vec<String>) {
        if self.new_designs() {
            return self.model_dialog_nd(provider, priority);
        }
        let models: Vec<ModelInfo> = self.picker_models(provider.as_deref());
        let providers = self.providers();
        let pname = |id: &str| {
            providers
                .iter()
                .find(|p| p.id == id)
                .map(|p| p.name.clone())
                .filter(|n| !n.is_empty())
                .unwrap_or_else(|| id.to_string())
        };
        let connected = self.has_connected_provider();
        let show_extra = connected && provider.is_none();
        let key = |m: &ModelInfo| format!("{}/{}", m.provider_id, m.id);
        let mut opts: Vec<Opt> = Vec::new();
        let mut sectioned: Vec<String> = Vec::new();
        if show_extra {
            let favorites = self.models.favorite.clone();
            for f in &favorites {
                if let Some(m) = models
                    .iter()
                    .find(|m| m.provider_id == f.provider_id && m.id == f.model_id)
                {
                    let mut o = Opt::new(m.name.clone(), format!("section:{}", key(m)))
                        .cat("Favorites")
                        .desc(pname(&m.provider_id));
                    if m.free() {
                        o.footer = Some("Free".into());
                    }
                    opts.push(o);
                    sectioned.push(key(m));
                }
            }
            for r in &self.models.recent {
                if favorites
                    .iter()
                    .any(|f| f.provider_id == r.provider_id && f.model_id == r.model_id)
                {
                    continue;
                }
                if let Some(m) = models
                    .iter()
                    .find(|m| m.provider_id == r.provider_id && m.id == r.model_id)
                {
                    let mut o = Opt::new(m.name.clone(), format!("section:{}", key(m)))
                        .cat("Recent")
                        .desc(pname(&m.provider_id));
                    if m.free() {
                        o.footer = Some("Free".into());
                    }
                    opts.push(o);
                    sectioned.push(key(m));
                }
            }
        }
        // `sortModelOptions`: a stable sort keeping the server's order within each group.
        let mut rest: Vec<&ModelInfo> = models.iter().collect();
        rest.sort_by(|a, b| {
            let grouped = if connected {
                (b.provider_id == "opencode-go")
                    .cmp(&(a.provider_id == "opencode-go"))
                    .then((b.provider_id == "opencode").cmp(&(a.provider_id == "opencode")))
                    .then(locale::compare(
                        &pname(&a.provider_id),
                        &pname(&b.provider_id),
                    ))
            } else {
                std::cmp::Ordering::Equal
            };
            grouped.then(b.free().cmp(&a.free()))
        });
        if !connected {
            // `prioritizeFavorites`: a stable sort, favorites (as of opening) first.
            rest.sort_by_key(|m| !priority.contains(&key(m)));
        }
        for m in rest {
            let mut o = Opt::new(m.name.clone(), key(m));
            if connected {
                o.category = Some(pname(&m.provider_id));
            }
            if self.models.is_favorite(&m.provider_id, &m.id) {
                o.description = Some("(Favorite)".into());
            }
            if m.free() {
                o.footer = Some("Free".into());
            }
            // Shown in a section above; the full list holds it again only while searching.
            o.disabled = sectioned.contains(&key(m));
            opts.push(o);
        }
        let title = self.picker_title(provider.as_deref());
        let mut s = Select::new(title, opts);
        s.flat = true;
        s.current = self
            .current_model()
            .map(|m| format!("{}/{}", m.provider_id, m.id));
        s.actions = vec![
            Action::new(
                "model.dialog.provider",
                if connected {
                    "Connect an integration"
                } else {
                    "View all integrations"
                },
            )
            .dialog_level(),
            Action::new("model.dialog.favorite", "Favorite"),
        ];
        let mut d = Dialog::select("model", s, Size::Medium);
        d.data = json!({ "provider": provider, "priority": priority });
        self.open_dialog(d);
    }

    /// `DialogModel` under the new designs: `*` marks favorites (the price moves to the detail), the Favorites
    /// section keeps the favorites of `priority` (as of opening) so favoriting does not reorder the list, AflyxCode's
    /// free models get a "Free" group at the end, actions read in lowercase and the favorite action follows the
    /// selection. Without a connected provider (and no provider asked for) it is the "Free models" picker.
    fn model_dialog_nd(&mut self, provider: Option<String>, priority: Vec<String>) {
        let connected = self.has_connected_provider();
        if !connected && provider.is_none() {
            return self.free_models_dialog(priority);
        }
        let models: Vec<ModelInfo> = self.picker_models(provider.as_deref());
        let providers = self.providers();
        let pname = |id: &str| {
            providers
                .iter()
                .find(|p| p.id == id)
                .map(|p| p.name.clone())
                .filter(|n| !n.is_empty())
                .unwrap_or_else(|| id.to_string())
        };
        let show_extra = connected && provider.is_none();
        let key = |m: &ModelInfo| format!("{}/{}", m.provider_id, m.id);
        let t = self.theme().dialog().clone();
        let marker = |o: &mut Opt, favorite: bool| {
            if favorite {
                o.footer = Some("*".into());
                o.footer_color = Some(t.text.formfield.selected);
                o.footer_fixed = true;
            }
        };
        let mut opts: Vec<Opt> = Vec::new();
        let mut sectioned: Vec<String> = Vec::new();
        let mut names = serde_json::Map::new();
        if show_extra {
            for f in &priority {
                if let Some(m) = models.iter().find(|m| key(m) == *f) {
                    let mut o = Opt::new(m.name.clone(), format!("section:{}", key(m)))
                        .cat("Favorites")
                        .desc(pname(&m.provider_id));
                    marker(&mut o, self.models.is_favorite(&m.provider_id, &m.id));
                    opts.push(o);
                    sectioned.push(key(m));
                }
            }
            for r in &self.models.recent {
                let k = format!("{}/{}", r.provider_id, r.model_id);
                if priority.contains(&k) {
                    continue;
                }
                if let Some(m) = models.iter().find(|m| key(m) == k) {
                    let mut o = Opt::new(m.name.clone(), format!("section:{}", key(m)))
                        .cat("Recent")
                        .desc(pname(&m.provider_id));
                    marker(&mut o, self.models.is_favorite(&m.provider_id, &m.id));
                    opts.push(o);
                    sectioned.push(key(m));
                }
            }
        }
        let mut rest: Vec<&ModelInfo> = models.iter().collect();
        rest.sort_by(|a, b| {
            (b.provider_id == "opencode-go")
                .cmp(&(a.provider_id == "opencode-go"))
                .then((b.provider_id == "opencode").cmp(&(a.provider_id == "opencode")))
                .then(locale::compare(
                    &pname(&a.provider_id),
                    &pname(&b.provider_id),
                ))
                .then(b.free().cmp(&a.free()))
        });
        // AflyxCode's own free models get their own group at the end instead of joining "AflyxCode".
        let free_group =
            |m: &ModelInfo| provider.is_none() && m.provider_id == "opencode" && m.free();
        let (paid, free): (Vec<&ModelInfo>, Vec<&ModelInfo>) =
            rest.into_iter().partition(|m| !free_group(m));
        for m in paid.into_iter().chain(free) {
            let mut o = Opt::new(m.name.clone(), key(m));
            o.category = Some(if free_group(m) {
                "Free".into()
            } else {
                pname(&m.provider_id)
            });
            marker(&mut o, self.models.is_favorite(&m.provider_id, &m.id));
            o.disabled = sectioned.contains(&key(m));
            names.insert(key(m), json!(pname(&m.provider_id)));
            opts.push(o);
        }
        let title = self.picker_title(provider.as_deref());
        let mut s = Select::new(title, opts);
        s.flat = true;
        s.search_in_title = true;
        s.title_placeholder = Some("Search models".into());
        s.current = self
            .current_model()
            .map(|m| format!("{}/{}", m.provider_id, m.id));
        s.actions = vec![
            Action::new(
                "model.dialog.provider",
                if connected {
                    "connect integration"
                } else {
                    "view all integrations"
                },
            )
            .dialog_level(),
            Action::new("model.dialog.favorite", "favorite"),
        ];
        let mut d = Dialog::select("model", s, Size::Medium);
        d.data = json!({ "provider": provider, "priority": priority, "names": names });
        self.open_dialog(d);
        self.model_favorite_title();
    }

    /// `DialogFreeModels`: the free models (favorites as of opening first, then the most recently used, then the
    /// server's order), each with its input modalities, context window and reasoning support below the list.
    fn free_models_dialog(&mut self, priority: Vec<String>) {
        let t = self.theme().dialog().clone();
        let key = |m: &ModelInfo| format!("{}/{}", m.provider_id, m.id);
        let recent: Vec<String> = self
            .models
            .recent
            .iter()
            .map(|r| format!("{}/{}", r.provider_id, r.model_id))
            .collect();
        let mut models: Vec<ModelInfo> = self
            .model_list()
            .into_iter()
            .filter(|m| m.status != "deprecated" && m.free())
            .collect();
        models.sort_by_key(|m| {
            recent
                .iter()
                .position(|r| *r == key(m))
                .unwrap_or(usize::MAX)
        });
        models.sort_by_key(|m| !priority.contains(&key(m)));
        let opts = models
            .iter()
            .map(|m| {
                let mut o = Opt::new(m.name.clone(), key(m));
                if self.models.is_favorite(&m.provider_id, &m.id) {
                    o.footer = Some("*".into());
                    o.footer_color = Some(t.text.formfield.selected);
                    o.footer_fixed = true;
                }
                o.detail = Some(crate::ui::dialog::Detail::Lines(vec![model_facts(m, &t)]));
                o
            })
            .collect();
        let mut s = Select::new("Free models", opts);
        s.description = Some("Connect a provider for access to more models".into());
        s.flat = true;
        s.current = self
            .current_model()
            .map(|m| format!("{}/{}", m.provider_id, m.id));
        s.actions = vec![
            Action::new("model.dialog.provider", "connect provider").dialog_level(),
            Action::new("model.dialog.favorite", "favorite"),
        ];
        let mut d = Dialog::select("model", s, Size::Medium);
        d.data = json!({ "provider": null, "priority": priority, "free": true });
        self.open_dialog(d);
        self.model_favorite_title();
    }

    /// Under the new designs the favorite action names what it does to the selected model.
    pub(super) fn model_favorite_title(&mut self) {
        if !self.new_designs() {
            return;
        }
        let selected = self
            .dialogs
            .last_mut()
            .filter(|d| d.purpose == "model")
            .and_then(|d| d.sel())
            .and_then(|s| s.selected_value());
        let favorite = selected
            .as_deref()
            .map(|v| v.strip_prefix("section:").unwrap_or(v))
            .and_then(|v| v.split_once('/'))
            .is_some_and(|(p, m)| self.models.is_favorite(p, m));
        if let Some(sel) = self
            .dialogs
            .last_mut()
            .filter(|d| d.purpose == "model")
            .and_then(|d| d.sel())
            && let Some(a) = sel
                .actions
                .iter_mut()
                .find(|a| a.id == "model.dialog.favorite")
        {
            a.title = (if favorite { "unfavorite" } else { "favorite" }).into();
        }
    }

    pub fn open_theme_dialog(&mut self) {
        self.theme_dialog(false);
    }

    /// `DialogThemeList`; `from_settings` (the new designs' Settings opens it on enter): escape and a pick return
    /// to Settings instead of closing every dialog.
    pub(super) fn theme_dialog(&mut self, from_settings: bool) {
        let names = self.themes.names();
        let opts: Vec<Opt> = names
            .iter()
            .map(|n| Opt::new(n.clone(), n.clone()))
            .collect();
        let mut s = Select::new("Themes", opts);
        s.current = Some(self.themes.active.clone());
        s.search_in_title = true;
        s.title_placeholder = Some("Search themes".into());
        s.can_back = from_settings;
        self.theme_preview_initial = Some(self.themes.active.clone());
        let mut d = Dialog::select("theme", s, Size::Medium);
        if from_settings {
            d.data = json!({ "settings": true });
        }
        self.open_dialog(d);
    }

    pub fn open_settings(&mut self, focus: Option<&str>) {
        let nd = self.new_designs();
        let mut opts = Vec::new();
        for (cat, title, path, values, labels, default) in settings() {
            let value = self.config.get(path).cloned().unwrap_or(default);
            let footer = if path == "theme.name" {
                self.themes.active.clone()
            } else if path == "scroll.speed" {
                format!("{:.2}", value.as_f64().unwrap_or(3.0))
            } else if path == "leader.timeout" {
                format!("{} ms", value.as_f64().unwrap_or(2000.0) as i64)
            } else if path == "attention.volume" {
                format!(
                    "{}%",
                    (value.as_f64().unwrap_or(0.4) * 100.0).round() as i64
                )
            } else if let Some(i) = values.iter().position(|v| *v == value) {
                labels.get(i).map(|s| s.to_string()).unwrap_or_else(|| {
                    value
                        .as_str()
                        .map(|s| s.to_string())
                        .unwrap_or_else(|| value.to_string())
                })
            } else {
                value
                    .as_str()
                    .map(|s| s.to_string())
                    .unwrap_or_else(|| value.to_string())
            };
            let mut o = Opt::new(title, path).cat(cat);
            o.search_text = Some(setting_keywords(path).into());
            if nd {
                // `DialogSelectChoice`: Theme opens the theme list on enter, the others cycle.
                o.choice = Some((footer, path == "theme.name"));
                o.detail = Some(crate::ui::dialog::Detail::Text(
                    setting_description(path).into(),
                ));
            } else {
                o.footer = Some(footer);
            }
            opts.push(o);
        }
        let focus = focus.unwrap_or("theme.name").to_string();
        let mut s = Select::new("Settings", opts);
        s.threshold = 0.7;
        s.actions = vec![Action::key("left"), Action::key("right")];
        if nd {
            // The opening setting is focused without the current-item marker.
            s.search_in_title = true;
            s.title_placeholder = Some("Search settings".into());
            if let Some(i) = s
                .visible()
                .iter()
                .position(|i| s.options[*i].value == focus)
            {
                s.selected = i;
                s.center = true;
            }
        } else {
            s.current = Some(focus);
            s.hints = vec![("change".into(), "←/→".into())];
        }
        let mut d = Dialog::select("settings", s, Size::Medium);
        if let Some(sel) = d.sel() {
            sel.focus_current_option();
        }
        self.open_dialog(d);
    }

    /// Step a setting value (`left`/`right`).
    pub fn change_setting(&mut self, path: &str, dir: i64) {
        let Some((_, _, _, values, _, default)) = settings().into_iter().find(|s| s.2 == path)
        else {
            return;
        };
        let current = self.config.get(path).cloned().unwrap_or(default);
        let next = match path {
            "theme.name" => {
                let names = self.themes.names();
                let i = names
                    .iter()
                    .position(|n| *n == self.themes.active)
                    .unwrap_or(0) as i64;
                let n = names.len() as i64;
                let name = names[(((i + dir) % n + n) % n) as usize].clone();
                self.set_theme(&name, true);
                return;
            }
            "scroll.speed" => json!(
                ((current.as_f64().unwrap_or(3.0) + 0.25 * dir as f64).clamp(0.25, 10.0) * 100.0)
                    .round()
                    / 100.0
            ),
            "leader.timeout" => {
                json!((current.as_f64().unwrap_or(2000.0) as i64 + 250 * dir).clamp(250, 10000))
            }
            "attention.volume" => json!(
                ((current.as_f64().unwrap_or(0.4) + 0.1 * dir as f64).clamp(0.0, 1.0) * 10.0)
                    .round()
                    / 10.0
            ),
            _ => {
                let i = values.iter().position(|v| *v == current).unwrap_or(0) as i64;
                let n = values.len() as i64;
                values[(((i + dir) % n + n) % n) as usize].clone()
            }
        };
        self.config.set(path, Some(next.clone()));
        if path == "theme.mode" {
            let mode = next.as_str().unwrap_or("system");
            self.themes.lock = crate::theme::Mode::parse(mode);
            if let Some(m) = self.themes.lock {
                self.themes.set_mode(m);
            }
            self.reload_theme();
        }
        if path == "leader.timeout" {
            self.keybinds = self.config.keybinds();
        }
        if path == "session.permissions" {
            self.autoaccept = next == json!("autoaccept");
        }
        // Rebuild the settings dialog keeping the search and the selection (under the new designs the scroll too:
        // `preserveSelection`).
        let nd = self.new_designs();
        let kept = self
            .dialogs
            .last_mut()
            .and_then(|d| d.sel().map(|s| (s.filter.clone(), s.selected, s.scroll)));
        self.open_settings(Some(path));
        if let (Some(sel), Some((filter, i, scroll))) =
            (self.dialogs.last_mut().and_then(|d| d.sel()), kept)
        {
            sel.filter = filter;
            sel.selected = i;
            if nd {
                sel.scroll = scroll;
                sel.center = false;
            }
        }
    }

    fn open_timeline(&mut self) {
        let Some(sid) = self.session_id().map(|s| s.to_string()) else {
            return;
        };
        let opts: Vec<Opt> = self
            .store
            .messages(&sid)
            .iter()
            .rev()
            .filter(|m| m.kind == "user")
            .map(|m| {
                Opt::new(m.text_str().replace('\n', " "), m.id.clone())
                    .foot(locale::time(m.time.created))
            })
            .collect();
        let mut s = Select::new("Timeline", opts);
        s.search_in_title = true;
        s.title_placeholder = Some("Search timeline".into());
        self.open_dialog(Dialog::select("timeline", s, Size::Large));
    }

    pub fn open_fork(&mut self, message: Option<String>) {
        let Some(sid) = self.session_id().map(|s| s.to_string()) else {
            return;
        };
        if let Some(m) = message {
            self.fork(&sid, Some(m));
            return;
        }
        let mut opts = vec![Opt::new("Full session", "full")];
        opts.extend(
            self.store
                .messages(&sid)
                .iter()
                .rev()
                .filter(|m| m.kind == "user")
                .map(|m| {
                    Opt::new(m.text_str().replace('\n', " "), m.id.clone())
                        .foot(locale::time(m.time.created))
                }),
        );
        self.open_dialog(Dialog::select(
            "fork",
            Select::new("Fork session", opts),
            Size::Large,
        ));
    }

    pub fn fork(&mut self, sid: &str, before: Option<String>) {
        // The pending view (`DialogFork`): the "Fork session" header and a spinner at the list inset.
        let spin = if self.config.animations() {
            format!("{} Forking session…", crate::ui::text::SPINNER_GLYPH)
        } else {
            "⋯ Forking session…".to_string()
        };
        let muted = self.theme().text.muted;
        let mut td = TextDialog::new(
            "Fork session",
            vec![crate::ui::text::SLine::new(vec![crate::ui::text::seg(
                spin,
                crate::ui::text::fg(muted),
            )])],
        );
        td.inset = Some(crate::ui::dialog::DIALOG_LIST_INSET);
        let mut d = Dialog::text("fork-pending", td);
        d.size = Size::Large;
        self.dialogs.clear();
        self.open_dialog(d);
        let message = before.as_ref().and_then(|b| {
            self.store
                .messages(sid)
                .iter()
                .find(|m| &m.id == b && m.kind == "user")
                .cloned()
        });
        let sid = sid.to_string();
        match message {
            // `restorePrompt(message, { allowMissing: false })`: a fork without its prompt is not what was asked for.
            Some(message) => self.restore_prompt(&message, false, move |app, r| match r {
                Ok(prompt) => app.fork_with(&sid, before, Some(prompt)),
                Err(e) => {
                    app.toast(Toast::new("error", crate::api::error_message(&e)).duration(5000));
                    app.dialogs.clear();
                }
            }),
            None => self.fork_with(&sid, before, None),
        }
    }

    fn fork_with(
        &mut self,
        sid: &str,
        before: Option<String>,
        prompt: Option<crate::state::PromptInfo>,
    ) {
        let c = self.client.clone();
        let s = sid.to_string();
        self.spawn(
            async move { c.session_fork(&s, before.as_deref()).await },
            move |app, r| {
                let info = match r {
                    Ok(info) => info,
                    Err(e) => {
                        app.toast(
                            Toast::new("error", crate::api::error_message(&e)).duration(5000),
                        );
                        app.dialogs.clear();
                        return;
                    }
                };
                let id = info.id.clone();
                app.store.remember(info);
                app.navigate(Route::Session(id));
                if let Some(p) = prompt {
                    app.history.reset();
                    app.editor.set(&p);
                }
                app.dialogs.clear();
                app.toast(Toast::new("success", "Forked session").duration(4000));
            },
        );
    }

    fn open_queued(&mut self) {
        let opts: Vec<Opt> = self
            .queued_prompts()
            .iter()
            .map(|i| {
                Opt::new(
                    i.payload
                        .get("text")
                        .and_then(|t| t.as_str())
                        .unwrap_or("")
                        .replace('\n', " "),
                    i.id.clone(),
                )
            })
            .collect();
        let mut s = Select::new("Queued prompts", opts);
        s.search_in_title = true;
        s.title_placeholder = Some("Search queued prompts".into());
        // `footerHints: [{ title: "steer", label: "enter", group: "primary" }]` (on the left in the legacy layout).
        s.hints = vec![("steer".into(), "enter".into())];
        s.hints_primary = true;
        s.actions = vec![
            Action::new("queued_prompt.undo", "undo"),
            Action::new("queued_prompt.delete", "delete"),
        ];
        self.open_dialog(Dialog::select("queued", s, Size::Medium));
    }

    fn open_stash(&mut self) {
        let now = locale::now_ms();
        let opts: Vec<Opt> = self
            .stash
            .entries
            .iter()
            .enumerate()
            .rev()
            .map(|(i, e)| {
                let first = e
                    .prompt
                    .text
                    .lines()
                    .next()
                    .unwrap_or("")
                    .trim()
                    .to_string();
                let diff = (now - e.timestamp) / 1000;
                let when = if diff < 60 {
                    "just now".to_string()
                } else if diff < 3600 {
                    format!("{}m ago", diff / 60)
                } else if diff < 86400 {
                    format!("{}h ago", diff / 3600)
                } else if diff < 86400 * 7 {
                    format!("{}d ago", diff / 86400)
                } else {
                    locale::datetime(e.timestamp)
                };
                let lines = e.prompt.text.lines().count();
                let mut o = Opt::new(locale::truncate(&first, 50), i.to_string()).desc(when);
                if lines > 1 {
                    o.footer = Some(format!("~{lines} lines"));
                }
                o
            })
            .collect();
        let mut s = Select::new("Stash", opts);
        s.actions = vec![Action::new("stash.delete", "delete")];
        self.open_dialog(Dialog::select("stash", s, Size::Medium));
    }

    fn open_mcp_dialog(&mut self) {
        self.open_mcp_dialog_at(None);
    }

    /// `DialogMcp`, with `initialServer` focused (`focusTarget`).
    pub(crate) fn open_mcp_dialog_at(&mut self, focus: Option<&str>) {
        let mut servers = self.loc().and_then(|l| l.mcp.clone()).unwrap_or_default();
        servers.sort_by(|a, b| a.name.cmp(&b.name));
        let t = self.theme().clone();
        let opts: Vec<Opt> = servers
            .iter()
            .map(|s| {
                let (footer, color) = match s.status.status.as_str() {
                    "pending" | "loading" => ("Connecting …", t.text.muted),
                    "connected" => ("Connected ✓", t.text.feedback.success.base),
                    "failed" => ("Failed !", t.text.feedback.error.base),
                    "needs_auth" => ("Sign in required →", t.text.feedback.warning.base),
                    _ => ("Disabled ○", t.text.muted),
                };
                let mut o = Opt::new(s.name.clone(), s.name.clone()).foot(footer);
                o.footer_color = Some(color);
                o
            })
            .collect();
        let mut sel = Select::new("MCP servers", opts);
        sel.search_in_title = true;
        sel.title_placeholder = Some("Search MCP servers".into());
        sel.actions = vec![Action::new("dialog.mcp.toggle", "toggle")];
        if let Some(name) = focus
            && let Some(i) = sel
                .visible()
                .iter()
                .position(|i| sel.options[*i].value == name)
        {
            sel.selected = i;
            sel.center = true;
        }
        self.open_dialog(Dialog::select("mcp", sel, Size::Medium));
    }

    fn orchestration_text(&mut self, title: &str, lines: Vec<String>) {
        let t = self.theme().clone();
        use crate::ui::text::{SLine, fg, seg};
        let rendered = if lines.is_empty() {
            vec![SLine::new(vec![seg("Nothing to show", fg(t.text.muted))])]
        } else {
            lines
                .into_iter()
                .map(|line| SLine::new(vec![seg(line, fg(t.text.base))]))
                .collect()
        };
        self.open_dialog(Dialog::text("text", TextDialog::new(title, rendered)));
    }

    fn project_scope_id(&self) -> String {
        self.loc()
            .and_then(|l| l.info.as_ref())
            .map(|info| info.project.id.clone())
            .filter(|id| !id.is_empty())
            .unwrap_or_else(|| self.location_dir())
    }

    pub(crate) fn refresh_sandbox_status(&mut self) {
        let c = self.client.clone();
        self.spawn(async move { c.security_policy().await }, |app, result| {
            if let Ok(value) = result {
                app.sandbox_status = value
                    .pointer("/sandbox/profile")
                    .and_then(Value::as_str)
                    .map(|profile| format!("sandbox:{profile}"));
            }
        });
    }

    fn open_policy(&mut self) {
        let c = self.client.clone();
        self.call(async move { c.security_policy().await }, |app, value| {
            let mut lines = Vec::new();
            let sandbox = &value["sandbox"];
            let caps = &value["capabilities"];
            lines.push(format!(
                "profile: {}",
                sandbox
                    .get("profile")
                    .and_then(Value::as_str)
                    .unwrap_or("workspace")
            ));
            lines.push(format!(
                "effective isolation: {}",
                caps.get("effective")
                    .and_then(Value::as_str)
                    .unwrap_or("workspace-confined")
            ));
            lines.push(format!(
                "degraded: {}",
                caps.get("degraded")
                    .and_then(Value::as_bool)
                    .unwrap_or(true)
            ));
            lines.push(format!(
                "max runtime: {}s",
                sandbox
                    .get("maxRuntimeSeconds")
                    .and_then(Value::as_u64)
                    .unwrap_or(0)
            ));
            lines.push(format!(
                "integrity: {}",
                if value["signed"].as_bool().unwrap_or(false) {
                    format!(
                        "signed ({})",
                        value["integritySha256"].as_str().unwrap_or("")
                    )
                } else {
                    "unsigned".to_string()
                }
            ));
            if let Some(audit) = value["auditLatest"].as_array() {
                if !audit.is_empty() {
                    lines.push(format!("audit entries (latest {}):", audit.len()));
                    for entry in audit {
                        lines.push(format!(
                            "  #{} {} {} {} · {} cambio(s)",
                            entry["id"].as_i64().unwrap_or(0),
                            entry["createdAt"].as_i64().unwrap_or(0),
                            entry["actor"].as_str().unwrap_or(""),
                            entry["action"].as_str().unwrap_or(""),
                            entry["diff"].as_array().map(|d| d.len()).unwrap_or(0)
                        ));
                    }
                }
            }
            if let Some(abi) = caps.get("landlockAbi").and_then(Value::as_u64) {
                lines.push(format!("landlock ABI: {abi}"));
            }
            if let Some(bwrap) = caps.get("bwrapPath").and_then(Value::as_str) {
                lines.push(format!("bwrap: {bwrap}"));
            }
            if let Some(notes) = caps.get("notes").and_then(Value::as_array) {
                for note in notes.iter().filter_map(Value::as_str) {
                    lines.push(format!("note: {note}"));
                }
            }
            if let Some(statements) = value
                .get("vendorPolicy")
                .and_then(|v| v.get("statements"))
                .and_then(Value::as_array)
            {
                lines.push(format!(
                    "vendor permission statements: {}",
                    statements.len()
                ));
            }
            app.orchestration_text("Security policy", lines);
        });
    }

    fn open_policy_audit(&mut self) {
        let c = self.client.clone();
        let dir = self.opts.directory.clone();
        self.call(
            async move { c.security_policy_audit(&dir, 50).await },
            |app, value| {
                let mut lines = Vec::new();
                lines.push(format!("total: {}", value["total"].as_i64().unwrap_or(0)));
                if let Some(entries) = value["entries"].as_array() {
                    for entry in entries {
                        lines.push(format!(
                            "#{} {} actor={} action={} source={} cambios={}",
                            entry["id"].as_i64().unwrap_or(0),
                            entry["createdAt"].as_i64().unwrap_or(0),
                            entry["actor"].as_str().unwrap_or(""),
                            entry["action"].as_str().unwrap_or(""),
                            entry["source"].as_str().unwrap_or(""),
                            entry["diff"].as_array().map(|d| d.len()).unwrap_or(0)
                        ));
                        if let Some(diff) = entry["diff"].as_array() {
                            for change in diff {
                                lines.push(format!(
                                    "    {}: {} -> {}",
                                    change["path"].as_str().unwrap_or("/"),
                                    change["before"],
                                    change["after"]
                                ));
                            }
                        }
                    }
                }
                if lines.len() == 1 {
                    lines.push("(sin entradas de auditoría)".to_string());
                }
                app.orchestration_text("Policy audit", lines);
            },
        );
    }

    fn open_lsp(&mut self) {
        let c = self.client.clone();
        self.call(async move { c.lsp_status().await }, |app, value| {
            let mut lines = Vec::new();
            lines.push(format!(
                "enabled: {}",
                value
                    .get("enabled")
                    .and_then(Value::as_bool)
                    .unwrap_or(true)
            ));
            if let Some(workspace) = value.get("workspace").and_then(Value::as_str) {
                lines.push(format!("workspace: {workspace}"));
            }
            let servers = value
                .get("servers")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            if servers.is_empty() {
                lines.push("no LSP servers configured".to_string());
            } else {
                lines.push(format!("LSP servers: {}", servers.len()));
            }
            for server in servers {
                let badge = if server
                    .get("disabled")
                    .and_then(Value::as_bool)
                    .unwrap_or(false)
                {
                    "[OFF]"
                } else if server
                    .get("available")
                    .and_then(Value::as_bool)
                    .unwrap_or(false)
                {
                    "[OK]"
                } else {
                    "[MISS]"
                };
                let running = if server
                    .get("running")
                    .and_then(Value::as_bool)
                    .unwrap_or(false)
                {
                    " (running)"
                } else {
                    ""
                };
                let command = server
                    .get("command")
                    .and_then(Value::as_array)
                    .map(|parts| {
                        parts
                            .iter()
                            .filter_map(Value::as_str)
                            .collect::<Vec<_>>()
                            .join(" ")
                    })
                    .unwrap_or_default();
                let extensions = server
                    .get("extensions")
                    .and_then(Value::as_array)
                    .map(|items| {
                        items
                            .iter()
                            .filter_map(Value::as_str)
                            .collect::<Vec<_>>()
                            .join(",")
                    })
                    .unwrap_or_default();
                lines.push(format!(
                    "{badge} {} [{}]{running}  {}{}{}",
                    server.get("id").and_then(Value::as_str).unwrap_or("?"),
                    server.get("source").and_then(Value::as_str).unwrap_or("?"),
                    command,
                    if extensions.is_empty() { "" } else { "  ext=" },
                    extensions
                ));
            }
            app.orchestration_text("LSP servers", lines);
        });
    }

    fn open_lsp_command(&mut self, args: Option<&str>) {
        let Some(args) = args.map(str::trim).filter(|value| !value.is_empty()) else {
            return self.open_lsp();
        };
        let parts: Vec<&str> = args.split_whitespace().collect();
        if parts.len() < 2 {
            self.info("Usage: /lsp <operation> <path> [line] [character] [query]");
            return;
        }
        let operation = parts[0].to_string();
        let path = parts[1].to_string();
        let number = |index: usize| -> u32 {
            parts
                .get(index)
                .and_then(|value| value.parse::<u32>().ok())
                .unwrap_or(1)
                .max(1)
        };
        let (line, character, query) = if operation == "workspace_symbol" {
            let query = parts.get(2..).map(|rest| rest.join(" "));
            (1, 1, query)
        } else if operation == "rename" {
            let query = parts.get(4..).map(|rest| rest.join(" "));
            (number(2), number(3), query)
        } else {
            let query = parts.get(4..).map(|rest| rest.join(" "));
            (number(2), number(3), query)
        };
        let mut body = json!({
            "operation": operation,
            "path": path,
            "line": line,
            "character": character
        });
        if let Some(query) = query.filter(|query| !query.trim().is_empty()) {
            body["query"] = Value::String(query);
        }
        let c = self.client.clone();
        let title = format!("LSP {operation}");
        self.call(async move { c.lsp_query(body).await }, move |app, value| {
            let mut lines = Vec::new();
            let server = value.get("server").and_then(Value::as_str).unwrap_or("?");
            let source = value.get("source").and_then(Value::as_str).unwrap_or("?");
            let path = value.get("path").and_then(Value::as_str).unwrap_or("?");
            lines.push(format!("server: {server} ({source})  path: {path}"));
            let result = value.get("result").cloned().unwrap_or(Value::Null);
            if operation == "diagnostics" {
                let items = result.as_array().cloned().unwrap_or_default();
                if items.is_empty() {
                    lines.push("No diagnostics".to_string());
                }
                for item in items.iter().take(100) {
                    let line = item
                        .pointer("/range/start/line")
                        .and_then(Value::as_u64)
                        .map(|value| value + 1)
                        .unwrap_or(1);
                    let character = item
                        .pointer("/range/start/character")
                        .and_then(Value::as_u64)
                        .map(|value| value + 1)
                        .unwrap_or(1);
                    let severity = match item.get("severity").and_then(Value::as_u64) {
                        Some(1) => "error",
                        Some(2) => "warning",
                        Some(3) => "info",
                        Some(4) => "hint",
                        _ => "diagnostic",
                    };
                    let message = item.get("message").and_then(Value::as_str).unwrap_or("");
                    let source = item.get("source").and_then(Value::as_str).unwrap_or("");
                    lines.push(format!(
                        "  [{severity}] {path}:{line}:{character} {message} {source}"
                    ));
                }
            } else if operation == "hover" {
                let text = result
                    .pointer("/contents/value")
                    .and_then(Value::as_str)
                    .or_else(|| result.get("contents").and_then(Value::as_str))
                    .unwrap_or("");
                if text.is_empty() {
                    lines.push("No hover information".to_string());
                } else {
                    lines.extend(text.lines().map(str::to_string));
                }
            } else if matches!(operation.as_str(), "symbols" | "workspace_symbol") {
                fn flatten_symbols(
                    items: &[Value],
                    path: &str,
                    depth: usize,
                    lines: &mut Vec<String>,
                ) {
                    for item in items.iter().take(200) {
                        let name = item.get("name").and_then(Value::as_str).unwrap_or("?");
                        let kind = item.get("kind").and_then(Value::as_u64).unwrap_or(0);
                        let line = item
                            .pointer("/range/start/line")
                            .or_else(|| item.pointer("/location/range/start/line"))
                            .and_then(Value::as_u64)
                            .map(|value| value + 1)
                            .unwrap_or(1);
                        let symbol_path = item
                            .pointer("/location/uri")
                            .and_then(Value::as_str)
                            .or_else(|| item.get("uri").and_then(Value::as_str))
                            .unwrap_or(path);
                        lines.push(format!(
                            "{}{name}  kind={kind}  {symbol_path}:{line}",
                            "  ".repeat(depth)
                        ));
                        if let Some(children) = item.get("children").and_then(Value::as_array) {
                            flatten_symbols(children, path, depth + 1, lines);
                        }
                    }
                }
                let items = result.as_array().cloned().unwrap_or_default();
                if items.is_empty() {
                    lines.push("No symbols".to_string());
                } else {
                    flatten_symbols(&items, path, 0, &mut lines);
                }
            } else if let Some(items) = result.as_array() {
                if items.is_empty() {
                    lines.push("No results".to_string());
                }
                for item in items.iter().take(100) {
                    let target = item
                        .get("uri")
                        .or_else(|| item.pointer("/location/uri"))
                        .or_else(|| item.get("targetUri"))
                        .and_then(Value::as_str)
                        .unwrap_or("?");
                    let line = item
                        .pointer("/range/start/line")
                        .or_else(|| item.pointer("/location/range/start/line"))
                        .or_else(|| item.pointer("/targetSelectionRange/start/line"))
                        .and_then(Value::as_u64)
                        .map(|value| value + 1)
                        .unwrap_or(1);
                    let character = item
                        .pointer("/range/start/character")
                        .or_else(|| item.pointer("/location/range/start/character"))
                        .or_else(|| item.pointer("/targetSelectionRange/start/character"))
                        .and_then(Value::as_u64)
                        .map(|value| value + 1)
                        .unwrap_or(1);
                    lines.push(format!("  {target}:{line}:{character}"));
                }
            } else {
                let rendered = serde_json::to_string_pretty(&result).unwrap_or_default();
                lines.extend(rendered.lines().map(str::to_string));
            }
            app.orchestration_text(&title, lines);
        });
    }

    pub(super) fn lsp_diagnostics_event(&mut self, data: &Value) {
        let path = data.get("path").and_then(Value::as_str).unwrap_or("");
        let workspace = data.get("workspace").and_then(Value::as_str).unwrap_or("");
        let diagnostics = data
            .get("diagnostics")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let count = data
            .get("count")
            .and_then(Value::as_u64)
            .unwrap_or(diagnostics.len() as u64);
        let mut matched_editor = false;
        for dialog in self.dialogs.iter_mut().rev() {
            if let Body::Editor(editor) = &mut dialog.body {
                let editor_path = editor.path.clone();
                let request_path = editor.request_path.clone();
                let matches = !path.is_empty()
                    && (editor_path == path
                        || request_path == path
                        || request_path.ends_with(&format!("/{path}"))
                        || path.ends_with(&format!("/{editor_path}")));
                if matches {
                    let parsed =
                        crate::ui::editor::Diagnostic::from_values(&editor_path, &diagnostics);
                    editor.set_diagnostics(parsed, None);
                    matched_editor = true;
                    break;
                }
            }
        }
        if matched_editor {
            self.dirty = true;
        }
        let first = diagnostics.first();
        let severity = first
            .and_then(|item| item.get("severity"))
            .and_then(Value::as_u64)
            .unwrap_or(1);
        let toast_kind = if severity == 1 { "error" } else { "info" };
        let message = if let Some(first) = first {
            format!(
                "{}:{}:{} {}",
                if path.is_empty() { workspace } else { path },
                first.get("line").and_then(Value::as_u64).unwrap_or(1),
                first.get("character").and_then(Value::as_u64).unwrap_or(1),
                first
                    .get("message")
                    .and_then(Value::as_str)
                    .unwrap_or("diagnostic")
            )
        } else if !path.is_empty() {
            format!("{path}: no diagnostics")
        } else {
            "no diagnostics".to_string()
        };
        self.toast(Toast::new(toast_kind, message).title(format!("LSP diagnostics ({count})")));
    }

    fn open_view(&mut self, args: Option<&str>) {
        let Some(path) = args.map(str::trim).filter(|value| !value.is_empty()) else {
            self.info("Usage: /view <path>");
            return;
        };
        let path = path.to_string();
        self.dialogs.clear();
        self.load_editor(path.clone(), path, None);
    }

    /// Load a workspace file into a native editor dialog. `display_path` is what the server reports
    /// (workspace-relative); `request_path` is what the API should use (absolute for LSP navigation).
    fn load_editor(
        &mut self,
        display_path: String,
        request_path: String,
        cursor: Option<(u32, u32)>,
    ) {
        let c = self.client.clone();
        let query_path = request_path.clone();
        self.spawn(
            async move { c.lsp_view(&query_path).await },
            move |app, result| match result {
                Ok(value) => {
                    let mut editor = editor_from_view(&display_path, &request_path, &value);
                    if let Some((line, character)) = cursor {
                        editor.move_to_1based(line, character);
                    }
                    app.dialogs
                        .push(Dialog::new("editor", Body::Editor(Box::new(editor))));
                    app.dirty = true;
                }
                Err(error) => app.toast_error(&error),
            },
        );
    }

    fn push_editor_text(&mut self, purpose: &str, title: String, lines: Vec<String>, data: Value) {
        use crate::ui::text::{SLine, fg, seg};
        let t = self.theme().clone();
        let rendered: Vec<SLine> = lines
            .into_iter()
            .map(|line| SLine::new(vec![seg(line, fg(t.text.base))]))
            .collect();
        let mut dialog = Dialog::text(purpose, TextDialog::new(title, rendered));
        dialog.data = data;
        self.dialogs.push(dialog);
        self.dirty = true;
    }

    pub(super) fn editor_key(&mut self, key: &str, d: &Dialog) {
        let Body::Editor(editor) = &d.body else {
            return;
        };
        let path = editor.path.clone();
        let request_path = editor.request_path.clone();
        let content = editor.content();
        let dirty = editor.dirty();
        let (line, character) = editor.cursor_1based();
        match key {
            "close" => {
                if !dirty {
                    self.close_dialog();
                    return;
                }
                let mut confirm = Dialog::new(
                    "editor-discard",
                    Body::Confirm {
                        title: "Discard unsaved changes?".to_string(),
                        message: format!(
                            "{path} has unsaved changes. Save before closing to keep them."
                        ),
                        confirm: false,
                        label: Some("Discard".to_string()),
                    },
                );
                confirm.data = json!({ "displayPath": path, "requestPath": request_path });
                self.dialogs.push(confirm);
                self.dirty = true;
            }
            "save" => {
                if !dirty {
                    self.toast(Toast::new("info", "No changes to save"));
                    return;
                }
                let c = self.client.clone();
                let query_path = request_path.clone();
                let query_content = content.clone();
                self.spawn(
                    async move { c.lsp_save(&query_path, &query_content, false, None).await },
                    move |app, result| match result {
                        Err(error) => app.toast_error(&error),
                        Ok(value) => {
                            if !value.get("changed").and_then(Value::as_bool).unwrap_or(false) {
                                app.toast(Toast::new("info", "No changes to save"));
                                return;
                            }
                            let still_editor = app.dialogs.last().is_some_and(|dialog| {
                                matches!(&dialog.body, Body::Editor(editor) if editor.request_path == request_path)
                            });
                            if !still_editor {
                                return;
                            }
                            let token = value
                                .get("token")
                                .and_then(Value::as_str)
                                .unwrap_or("")
                                .to_string();
                            if token.is_empty() {
                                app.toast(Toast::new(
                                    "error",
                                    "Save preview returned no confirmation token",
                                ));
                                return;
                            }
                            let diff = value
                                .get("diff")
                                .and_then(Value::as_str)
                                .unwrap_or("")
                                .to_string();
                            let added = value
                                .pointer("/delta/added")
                                .and_then(Value::as_u64)
                                .unwrap_or(0);
                            let removed = value
                                .pointer("/delta/removed")
                                .and_then(Value::as_u64)
                                .unwrap_or(0);
                            let mut lines = vec![
                                format!(
                                    "Approve saving {path} (+{added} -{removed})   w/return: save   q/esc: cancel"
                                ),
                                String::new(),
                            ];
                            lines.extend(diff.lines().map(str::to_string));
                            if diff.is_empty() {
                                lines.push("(empty diff)".to_string());
                            }
                            app.push_editor_text(
                                "editor-diff",
                                format!("Review changes: {path}"),
                                lines,
                                json!({
                                    "requestPath": request_path,
                                    "displayPath": path,
                                    "content": content,
                                    "token": token,
                                }),
                            );
                        }
                    },
                );
            }
            "definition" | "references" | "hover" | "symbols" => {
                let operation = key.to_string();
                let query = json!({
                    "operation": operation,
                    "path": request_path,
                    "line": line,
                    "character": character,
                });
                let c = self.client.clone();
                let cb_path = path.clone();
                let cb_request = request_path.clone();
                let cb_operation = operation.clone();
                self.spawn(
                    async move { c.lsp_query(query).await },
                    move |app, result| match result {
                        Err(error) => app.toast_error(&error),
                        Ok(value) => {
                            let still_editor = app.dialogs.last().is_some_and(|dialog| {
                                matches!(&dialog.body, Body::Editor(editor) if editor.request_path == cb_request)
                            });
                            if !still_editor {
                                return;
                            }
                            if cb_operation == "hover" || cb_operation == "symbols" {
                                let lines = editor_result_lines(&value, &cb_operation);
                                app.push_editor_text(
                                    "editor-note",
                                    format!("{} {}", cb_operation, cb_path),
                                    lines,
                                    Value::Null,
                                );
                                return;
                            }
                            let result = value.get("result").unwrap_or(&value);
                            let locations = editor_locations(result);
                            if locations.is_empty() {
                                app.push_editor_text(
                                    "editor-note",
                                    format!("{} {}", cb_operation, cb_path),
                                    vec![format!(
                                        "No {} locations found at {}:{}:{}",
                                        cb_operation, cb_path, line, character
                                    )],
                                    Value::Null,
                                );
                                return;
                            }
                            if cb_operation == "definition" && locations.len() == 1 {
                                let location = &locations[0];
                                let target = location
                                    .get("path")
                                    .and_then(Value::as_str)
                                    .unwrap_or("")
                                    .to_string();
                                let target_line = location
                                    .get("line")
                                    .and_then(Value::as_u64)
                                    .unwrap_or(1) as u32;
                                let target_character = location
                                    .get("character")
                                    .and_then(Value::as_u64)
                                    .unwrap_or(1) as u32;
                                if !target.is_empty() {
                                    app.load_editor(
                                        target.clone(),
                                        target,
                                        Some((target_line, target_character)),
                                    );
                                }
                                return;
                            }
                            let mut lines = vec![
                                "Press 1-9 to open a location, q/esc to return to the editor"
                                    .to_string(),
                            ];
                            for (index, location) in locations.iter().take(9).enumerate() {
                                let label = location
                                    .get("label")
                                    .and_then(Value::as_str)
                                    .unwrap_or("?");
                                let line = location
                                    .get("line")
                                    .and_then(Value::as_u64)
                                    .unwrap_or(1);
                                let character = location
                                    .get("character")
                                    .and_then(Value::as_u64)
                                    .unwrap_or(1);
                                lines.push(format!(
                                    "{}. {}:{}:{}",
                                    index + 1,
                                    label,
                                    line,
                                    character
                                ));
                            }
                            app.push_editor_text(
                                "editor-results",
                                format!(
                                    "{} ({} locations): {}",
                                    cb_operation,
                                    locations.len(),
                                    cb_path
                                ),
                                lines,
                                json!({ "locations": locations }),
                            );
                        }
                    },
                );
            }
            "problems" => self.editor_problems(),
            _ => {}
        }
    }

    pub(super) fn editor_diff_key(&mut self, key: &str, d: &Dialog) {
        match key {
            "q" | "n" => self.close_dialog(),
            "w" | "y" | "return" => {
                let request_path = d
                    .data
                    .get("requestPath")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                let display = d
                    .data
                    .get("displayPath")
                    .and_then(Value::as_str)
                    .unwrap_or(&request_path)
                    .to_string();
                let content = d
                    .data
                    .get("content")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                let token = d
                    .data
                    .get("token")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                if request_path.is_empty() || token.is_empty() {
                    self.toast(Toast::new("error", "Save preview is incomplete"));
                    return;
                }
                let c = self.client.clone();
                let query_path = request_path.clone();
                let query_content = content.clone();
                self.spawn(
                    async move {
                        c.lsp_save(&query_path, &query_content, true, Some(&token))
                            .await
                    },
                    move |app, result| match result {
                        Ok(_) => {
                            if app
                                .dialogs
                                .last()
                                .is_some_and(|dialog| dialog.purpose == "editor-diff")
                            {
                                app.close_dialog();
                            }
                            let mut updated = false;
                            if let Some(editor) = app.dialogs.iter_mut().rev().find(|dialog| {
                                matches!(&dialog.body, Body::Editor(editor) if editor.request_path == request_path)
                            }) {
                                if let Body::Editor(editor) = &mut editor.body {
                                    editor.mark_saved(&content);
                                    updated = true;
                                }
                            }
                            if updated {
                                app.refresh_editor_diagnostics(request_path.clone());
                            }
                            app.toast(Toast::new("success", format!("Saved {display}")));
                        }
                        Err(error) => {
                            if app
                                .dialogs
                                .last()
                                .is_some_and(|dialog| dialog.purpose == "editor-diff")
                            {
                                app.close_dialog();
                            }
                            app.toast(
                                Toast::new("error", crate::api::error_message(&error))
                                    .title("Save failed"),
                            );
                        }
                    },
                );
            }
            _ => {}
        }
    }

    pub(super) fn editor_results_key(&mut self, key: &str, d: &Dialog) {
        if key == "q" {
            self.close_dialog();
            return;
        }
        let Some(index) = key
            .chars()
            .next()
            .filter(|ch| ('1'..='9').contains(ch))
            .map(|ch| (ch as u8 - b'1') as usize)
        else {
            return;
        };
        let Some(location) = d
            .data
            .get("locations")
            .and_then(Value::as_array)
            .and_then(|locations| locations.get(index))
            .cloned()
        else {
            return;
        };
        let target = location
            .get("path")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        if target.is_empty() {
            return;
        }
        let line = location.get("line").and_then(Value::as_u64).unwrap_or(1) as u32;
        let character = location
            .get("character")
            .and_then(Value::as_u64)
            .unwrap_or(1) as u32;
        self.close_dialog();
        self.load_editor(target.clone(), target, Some((line, character)));
    }

    pub(super) fn editor_discard_confirm(&mut self, yes: bool) {
        if !yes {
            self.close_dialog();
            return;
        }
        if self
            .dialogs
            .last()
            .is_some_and(|dialog| dialog.purpose == "editor-discard")
        {
            self.close_dialog();
        }
        if self
            .dialogs
            .last()
            .is_some_and(|dialog| dialog.purpose == "editor")
        {
            self.close_dialog();
        }
    }

    fn refresh_editor_diagnostics(&mut self, request_path: String) {
        let c = self.client.clone();
        let query_path = request_path.clone();
        self.spawn(
            async move { c.lsp_view(&query_path).await },
            move |app, result| {
                let Ok(value) = result else {
                    return;
                };
                let diagnostics = value
                    .get("diagnostics")
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default();
                let error = value
                    .get("diagnostics_error")
                    .and_then(Value::as_str)
                    .filter(|error| !error.is_empty())
                    .map(str::to_string);
                if let Some(dialog) = app.dialogs.iter_mut().rev().find(|dialog| {
                    matches!(&dialog.body, Body::Editor(editor) if editor.request_path == request_path)
                }) {
                    if let Body::Editor(editor) = &mut dialog.body {
                        let path = editor.path.clone();
                        let parsed = crate::ui::editor::Diagnostic::from_values(&path, &diagnostics);
                        editor.set_diagnostics(parsed, error);
                    }
                }
                app.dirty = true;
            },
        );
    }

    fn editor_problems(&mut self) {
        let c = self.client.clone();
        self.spawn(async move { c.lsp_problems(None).await }, |app, result| {
            let value = match result {
                Ok(value) => value,
                Err(error) => {
                    app.toast_error(&error);
                    return;
                }
            };
            let mut lines = Vec::new();
            let files = value.get("files").and_then(Value::as_u64).unwrap_or(0);
            let truncated = value
                .get("truncated")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            lines.push(format!(
                "Scanned {files} file(s){}   q/esc: back to editor",
                if truncated { " (truncated)" } else { "" }
            ));
            let entries = value
                .get("entries")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            if entries.is_empty() {
                lines.push("No problems reported".to_string());
            }
            for entry in entries.iter().take(200) {
                let path = entry.get("path").and_then(Value::as_str).unwrap_or("?");
                let line = entry.get("line").and_then(Value::as_u64).unwrap_or(1);
                let character = entry.get("character").and_then(Value::as_u64).unwrap_or(1);
                let severity = match entry.get("severity").and_then(Value::as_u64) {
                    Some(1) => "error",
                    Some(2) => "warning",
                    Some(3) => "info",
                    Some(4) => "hint",
                    _ => "diagnostic",
                };
                let message = entry.get("message").and_then(Value::as_str).unwrap_or("");
                let source = entry.get("source").and_then(Value::as_str).unwrap_or("");
                lines.push(format!(
                    "[{severity}] {path}:{line}:{character} {message} ({source})"
                ));
            }
            let errors = value
                .get("errors")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            for error in errors.iter().take(20) {
                let path = error.get("path").and_then(Value::as_str).unwrap_or("?");
                let message = error.get("error").and_then(Value::as_str).unwrap_or("?");
                lines.push(format!("error querying {path}: {message}"));
            }
            app.push_editor_text(
                "editor-problems",
                "Problems".to_string(),
                lines,
                Value::Null,
            );
        });
    }

    fn open_problems(&mut self, args: Option<&str>) {
        let path = args.map(str::trim).filter(|value| !value.is_empty());
        let path = path.map(str::to_string);
        let c = self.client.clone();
        self.call(
            async move { c.lsp_problems(path.as_deref()).await },
            |app, value| {
                let mut lines = Vec::new();
                let files = value.get("files").and_then(Value::as_u64).unwrap_or(0);
                let truncated = value
                    .get("truncated")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                lines.push(format!(
                    "Scanned {files} file(s){}",
                    if truncated { " (truncated)" } else { "" }
                ));
                let entries = value
                    .get("entries")
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default();
                if entries.is_empty() {
                    lines.push("No problems reported".to_string());
                }
                for entry in entries.iter().take(200) {
                    let path = entry.get("path").and_then(Value::as_str).unwrap_or("?");
                    let line = entry.get("line").and_then(Value::as_u64).unwrap_or(1);
                    let character = entry.get("character").and_then(Value::as_u64).unwrap_or(1);
                    let severity = match entry.get("severity").and_then(Value::as_u64) {
                        Some(1) => "error",
                        Some(2) => "warning",
                        Some(3) => "info",
                        Some(4) => "hint",
                        _ => "diagnostic",
                    };
                    let message = entry.get("message").and_then(Value::as_str).unwrap_or("");
                    let source = entry.get("source").and_then(Value::as_str).unwrap_or("");
                    let server = entry.get("server").and_then(Value::as_str).unwrap_or("");
                    lines.push(format!(
                        "[{severity}] {path}:{line}:{character} {message} ({source}/{server})"
                    ));
                }
                let errors = value
                    .get("errors")
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default();
                for error in errors.iter().take(20) {
                    let path = error.get("path").and_then(Value::as_str).unwrap_or("?");
                    let message = error.get("error").and_then(Value::as_str).unwrap_or("?");
                    lines.push(format!("error querying {path}: {message}"));
                }
                app.orchestration_text("Problems", lines);
            },
        );
    }

    fn open_workflows(&mut self) {
        let c = self.client.clone();
        self.call(async move { c.workflows_list().await }, |app, value| {
            let mut lines = Vec::new();
            if let Some(items) = value.as_array() {
                for workflow in items {
                    let id = workflow.get("id").and_then(Value::as_str).unwrap_or("?");
                    let name = workflow
                        .get("spec")
                        .and_then(Value::as_str)
                        .and_then(|spec| {
                            spec.lines()
                                .find(|line| line.trim_start().starts_with("name:"))
                                .map(|line| {
                                    line.trim().trim_start_matches("name:").trim().to_string()
                                })
                        })
                        .unwrap_or_default();
                    let approved = workflow
                        .get("approved")
                        .and_then(Value::as_bool)
                        .unwrap_or(false);
                    let enabled = workflow
                        .get("enabled")
                        .and_then(Value::as_bool)
                        .unwrap_or(false);
                    let next = workflow
                        .get("next_run_at")
                        .and_then(Value::as_i64)
                        .unwrap_or(0);
                    let next_text = if next > 0 {
                        locale::iso(next)
                    } else {
                        "—".to_string()
                    };
                    lines.push(format!(
                        "{id}  {name}  approved={approved} enabled={enabled} next={next_text}"
                    ));
                }
            }
            app.orchestration_text("Workflows", lines);
        });
    }

    fn run_workflow_command(&mut self, args: Option<&str>) {
        let Some(id) = args
            .and_then(|raw| raw.split_whitespace().next())
            .filter(|id| !id.is_empty())
            .map(str::to_string)
        else {
            self.toast(Toast::new("warning", "Usage: /workflow-run <workflow-id>"));
            return;
        };
        let c = self.client.clone();
        let directory = self.location_dir();
        self.call(
            async move { c.workflow_run(&id, &directory).await },
            |app, value| {
                let success = value
                    .get("success")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                let mut lines = vec![format!("success: {success}")];
                if let Some(status) = value.get("status").and_then(Value::as_str) {
                    lines.push(format!("status: {status}"));
                }
                if let Some(run_id) = value.get("id").and_then(Value::as_str) {
                    lines.push(format!("run: {run_id}"));
                }
                if let Some(approval) = value.get("approval") {
                    lines.push(format!(
                        "approval pending: {} {}",
                        approval.get("id").and_then(Value::as_str).unwrap_or("?"),
                        approval
                            .get("message")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                    ));
                    lines.push("use /approvals, /approve <id> or /deny <id>".to_string());
                }
                if let Some(actions) = value.get("actions").and_then(Value::as_array) {
                    for action in actions {
                        let index = action.get("index").and_then(Value::as_u64).unwrap_or(0);
                        let kind = action.get("kind").and_then(Value::as_str).unwrap_or("?");
                        let ok = action
                            .get("success")
                            .and_then(Value::as_bool)
                            .unwrap_or(false);
                        let error = action.get("error").and_then(Value::as_str).unwrap_or("");
                        lines.push(format!("#{index} {kind} success={ok} {error}"));
                    }
                }
                if let Some(error) = value.get("error").and_then(Value::as_str) {
                    lines.push(format!("error: {error}"));
                }
                app.orchestration_text("Workflow run", lines);
            },
        );
    }

    fn open_tasks(&mut self) {
        let project = self.project_scope_id();
        let c = self.client.clone();
        self.call(async move { c.tasks_list(&project).await }, |app, value| {
            let mut lines = Vec::new();
            if let Some(items) = value.as_array() {
                for task in items {
                    let id = task.get("id").and_then(Value::as_str).unwrap_or("?");
                    let title = task.get("title").and_then(Value::as_str).unwrap_or("");
                    let state = task.get("state").and_then(Value::as_str).unwrap_or("?");
                    let attempts = task.get("attempts").and_then(Value::as_i64).unwrap_or(0);
                    let max_attempts = task
                        .get("max_attempts")
                        .and_then(Value::as_i64)
                        .unwrap_or(0);
                    lines.push(format!(
                        "{id}  [{state}] {title}  attempts={attempts}/{max_attempts}"
                    ));
                }
            }
            app.orchestration_text("Task queue", lines);
        });
    }

    fn open_memories(&mut self) {
        let scope_id = self.project_scope_id();
        let c = self.client.clone();
        self.call(
            async move { c.memories_list("project", &scope_id).await },
            |app, value| {
                let mut lines = Vec::new();
                if let Some(items) = value.as_array() {
                    for memory in items {
                        let id = memory.get("id").and_then(Value::as_str).unwrap_or("?");
                        let kind = memory.get("kind").and_then(Value::as_str).unwrap_or("fact");
                        let content = memory.get("content").and_then(Value::as_str).unwrap_or("");
                        lines.push(format!("{id}  ({kind}) {content}"));
                    }
                }
                app.orchestration_text("Memories", lines);
            },
        );
    }

    fn first_arg(args: Option<&str>) -> Option<String> {
        args.and_then(|raw| raw.split_whitespace().next())
            .filter(|value| !value.is_empty())
            .map(str::to_string)
    }

    fn open_workflow_graph(&mut self, args: Option<&str>) {
        let Some(id) = Self::first_arg(args) else {
            self.toast(Toast::new(
                "warning",
                "Usage: /workflow-graph <workflow-id>",
            ));
            return;
        };
        let c = self.client.clone();
        self.call(async move { c.workflow_get(&id).await }, |app, value| {
            let mut lines = Vec::new();
            let raw = value
                .get("graph_json")
                .and_then(Value::as_str)
                .unwrap_or("");
            if raw.is_empty() {
                lines.push("DAG: linear fallback (actions wrapped as sequential nodes)".into());
                lines.push("No explicit graph_json stored in this workflow revision".into());
            } else {
                match serde_json::from_str::<Value>(raw) {
                    Ok(graph) => {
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
                        lines.push(format!(
                            "DAG v{}: {} nodes, {} edges",
                            graph.get("version").and_then(Value::as_u64).unwrap_or(2),
                            nodes.len(),
                            edges.len()
                        ));
                        for node in &nodes {
                            let id = node.get("id").and_then(Value::as_str).unwrap_or("?");
                            let kind = node.get("kind").and_then(Value::as_str).unwrap_or("?");
                            let retry = node
                                .get("retry")
                                .and_then(|r| r.get("maxAttempts"))
                                .and_then(Value::as_u64)
                                .unwrap_or(1);
                            lines.push(format!("node {id} [{kind}] retries={retry}"));
                        }
                        for edge in &edges {
                            let from = edge.get("from").and_then(Value::as_str).unwrap_or("?");
                            let to = edge.get("to").and_then(Value::as_str).unwrap_or("?");
                            let port = edge
                                .get("fromPort")
                                .or_else(|| edge.get("from_port"))
                                .and_then(Value::as_str)
                                .unwrap_or("default");
                            lines.push(format!("edge {from} -> {to} [{port}]"));
                        }
                    }
                    Err(error) => lines.push(format!("invalid graph_json: {error}")),
                }
            }
            app.orchestration_text("Workflow DAG", lines);
        });
    }

    fn open_workflow_nodes(&mut self, args: Option<&str>) {
        let Some(run_id) = Self::first_arg(args) else {
            self.toast(Toast::new("warning", "Usage: /workflow-nodes <run-id>"));
            return;
        };
        let c = self.client.clone();
        self.call(
            async move { c.workflow_run_nodes(&run_id).await },
            |app, value| {
                let mut lines = Vec::new();
                if let Some(nodes) = value.get("nodes").and_then(Value::as_array) {
                    for node in nodes {
                        let path = node
                            .get("nodePath")
                            .or_else(|| node.get("node_path"))
                            .and_then(Value::as_str)
                            .unwrap_or("?");
                        let status = node.get("status").and_then(Value::as_str).unwrap_or("?");
                        let attempt = node.get("attempt").and_then(Value::as_u64).unwrap_or(0);
                        let duration = node.get("duration_ms").and_then(Value::as_i64).unwrap_or(0);
                        let error = node.get("error").and_then(Value::as_str).unwrap_or("");
                        lines.push(format!(
                            "{path} [{status}] attempt={attempt} {duration}ms {error}"
                        ));
                    }
                }
                app.orchestration_text("Workflow node runs", lines);
            },
        );
    }

    fn open_approvals(&mut self) {
        let c = self.client.clone();
        self.call(async move { c.approvals_pending().await }, |app, value| {
            let mut lines = vec![
                "/approval-context <id> contexto+diff | /approve <id> [motivo] | /deny <id> [motivo] | /request-change <id> <motivo>"
                    .to_string(),
            ];
            if let Some(items) = value.as_array() {
                for approval in items {
                    let id = approval.get("id").and_then(Value::as_str).unwrap_or("?");
                    let revision = approval
                        .get("revision")
                        .and_then(Value::as_i64)
                        .unwrap_or(0);
                    let risk = approval
                        .get("risk")
                        .and_then(Value::as_str)
                        .unwrap_or("normal");
                    let node = approval
                        .get("nodeId")
                        .or_else(|| approval.get("node_id"))
                        .and_then(Value::as_str)
                        .unwrap_or("?");
                    let message = approval
                        .get("message")
                        .and_then(Value::as_str)
                        .unwrap_or("");
                    lines.push(format!(
                        "{id} [pending] rev={revision} risk={risk} node={node}"
                    ));
                    lines.push(format!("  {message}"));
                }
                if value.as_array().is_some_and(Vec::is_empty) {
                    lines.push("No pending approvals".into());
                }
            }
            app.orchestration_text("Approvals", lines);
        });
    }

    fn decide_approval_command(&mut self, args: Option<&str>, approve: bool) {
        let Some(id) = Self::first_arg(args) else {
            self.toast(Toast::new(
                "warning",
                if approve {
                    "Usage: /approve <approval-id> [motivo]"
                } else {
                    "Usage: /deny <approval-id> [motivo]"
                },
            ));
            return;
        };
        let reason = args
            .and_then(|raw| raw.split_once(char::is_whitespace))
            .map(|(_, rest)| rest.trim().to_string())
            .filter(|rest| !rest.is_empty());
        let c = self.client.clone();
        self.call(
            async move {
                c.approval_decide_with_reason(&id, approve, reason.as_deref())
                    .await
            },
            move |app, value| {
                let mut lines = Vec::new();
                if let Some(approval) = value.get("approval") {
                    lines.push(format!(
                        "{} {} reason={}",
                        approval.get("id").and_then(Value::as_str).unwrap_or("?"),
                        approval
                            .get("status")
                            .and_then(Value::as_str)
                            .unwrap_or(value.get("status").and_then(Value::as_str).unwrap_or("?")),
                        approval
                            .get("reason")
                            .and_then(Value::as_str)
                            .unwrap_or("-")
                    ));
                }
                if let Some(next) = value.get("nextApproval") {
                    lines.push(format!(
                        "next approval pending: {} - use /approvals",
                        next.get("id").and_then(Value::as_str).unwrap_or("?")
                    ));
                }
                if let Some(result) = value.get("result") {
                    let status = result.get("status").and_then(Value::as_str).unwrap_or("");
                    if !status.is_empty() {
                        lines.push(format!("run status: {status}"));
                    }
                    if let Some(error) = result.get("error").and_then(Value::as_str) {
                        lines.push(format!("error: {error}"));
                    }
                }
                if lines.is_empty() {
                    lines.push("approval decision recorded".into());
                }
                app.orchestration_text("Approval decision", lines);
            },
        );
    }

    fn open_workflow_editor(&mut self, args: Option<&str>) {
        let Some(id) = Self::first_arg(args) else {
            self.toast(Toast::new(
                "warning",
                "Usage: /workflow-editor <workflow-id>",
            ));
            return;
        };
        super::workflow_canvas::open(self, &id);
    }

    fn cancel_workflow_run_command(&mut self, args: Option<&str>) {
        let Some(id) = Self::first_arg(args) else {
            self.toast(Toast::new("warning", "Usage: /workflow-cancel <run-id>"));
            return;
        };
        let c = self.client.clone();
        self.call(
            async move { c.workflow_run_cancel(&id).await },
            |app, value| {
                let cancelled = value
                    .get("cancelled")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                let run_id = value.get("id").and_then(Value::as_str).unwrap_or("?");
                app.orchestration_text(
                    "Workflow cancel",
                    vec![format!(
                        "{run_id}: {}",
                        if cancelled {
                            "cancellation requested"
                        } else {
                            "no in-flight execution found; run marked cancelled in history"
                        }
                    )],
                );
            },
        );
    }

    fn retry_workflow_run_command(&mut self, args: Option<&str>) {
        let Some(id) = Self::first_arg(args) else {
            self.toast(Toast::new(
                "warning",
                "Usage: /workflow-retry <run-id> [directory]",
            ));
            return;
        };
        let directory = args
            .and_then(|raw| raw.split_once(char::is_whitespace))
            .map(|(_, rest)| rest.trim().to_string())
            .filter(|rest| !rest.is_empty());
        let c = self.client.clone();
        self.call(
            async move { c.workflow_run_retry(&id, directory.as_deref(), None).await },
            |app, value| {
                let mut lines = Vec::new();
                let run_id = value
                    .get("id")
                    .or_else(|| value.get("run_id"))
                    .and_then(Value::as_str)
                    .unwrap_or("?");
                let status = value
                    .get("status")
                    .and_then(Value::as_str)
                    .unwrap_or_else(|| {
                        if value
                            .get("success")
                            .and_then(Value::as_bool)
                            .unwrap_or(false)
                        {
                            "succeeded"
                        } else {
                            "finished"
                        }
                    });
                lines.push(format!("retried run {run_id}: {status}"));
                if let Some(approval) = value.get("approval") {
                    lines.push(format!(
                        "waiting approval {} - use /approvals",
                        approval.get("id").and_then(Value::as_str).unwrap_or("?")
                    ));
                }
                if let Some(error) = value.get("error").and_then(Value::as_str) {
                    lines.push(format!("error: {error}"));
                }
                app.orchestration_text("Workflow retry", lines);
            },
        );
    }

    fn approval_context_command(&mut self, args: Option<&str>) {
        let Some(id) = Self::first_arg(args) else {
            self.toast(Toast::new(
                "warning",
                "Usage: /approval-context <approval-id>",
            ));
            return;
        };
        let c = self.client.clone();
        self.call(
            async move { c.approval_context(&id).await },
            |app, value| {
                let mut lines = Vec::new();
                if let Some(approval) = value.get("approval") {
                    lines.push(format!(
                        "approval {} status={} run={} node={} rev={} risk={}",
                        approval.get("id").and_then(Value::as_str).unwrap_or("?"),
                        approval
                            .get("status")
                            .and_then(Value::as_str)
                            .unwrap_or("?"),
                        approval
                            .get("runId")
                            .or_else(|| approval.get("run_id"))
                            .and_then(Value::as_str)
                            .unwrap_or("?"),
                        approval
                            .get("nodeId")
                            .or_else(|| approval.get("node_id"))
                            .and_then(Value::as_str)
                            .unwrap_or("?"),
                        approval
                            .get("revision")
                            .and_then(Value::as_i64)
                            .unwrap_or(0),
                        approval
                            .get("risk")
                            .and_then(Value::as_str)
                            .unwrap_or("normal")
                    ));
                    if let Some(message) = approval.get("message").and_then(Value::as_str) {
                        lines.push(format!("message: {message}"));
                    }
                }
                if let Some(workflow) = value.get("workflow") {
                    lines.push(format!(
                        "workflow {} enabled={} approved={} rev={}",
                        workflow.get("id").and_then(Value::as_str).unwrap_or("?"),
                        workflow
                            .get("enabled")
                            .and_then(Value::as_bool)
                            .unwrap_or(false),
                        workflow
                            .get("approved")
                            .and_then(Value::as_bool)
                            .unwrap_or(false),
                        workflow
                            .get("revision")
                            .and_then(Value::as_i64)
                            .unwrap_or(0)
                    ));
                }
                if let Some(run) = value.get("run") {
                    lines.push(format!(
                        "run {} status={}",
                        run.get("id").and_then(Value::as_str).unwrap_or("?"),
                        run.get("status").and_then(Value::as_str).unwrap_or("?")
                    ));
                }
                if let Some(nodes) = value.get("nodeRuns").and_then(Value::as_array) {
                    lines.push(format!("node runs: {}", nodes.len()));
                    for node in nodes.iter().take(20) {
                        lines.push(format!(
                            "  {} [{}] attempt={}",
                            node.get("nodePath")
                                .or_else(|| node.get("node_path"))
                                .and_then(Value::as_str)
                                .unwrap_or("?"),
                            node.get("status").and_then(Value::as_str).unwrap_or("?"),
                            node.get("attempt").and_then(Value::as_u64).unwrap_or(0)
                        ));
                    }
                }
                if let Some(diff) = value.get("revisionDiff").filter(|d| !d.is_null()) {
                    let from = diff.get("from").and_then(Value::as_i64).unwrap_or(0);
                    let to = diff.get("to").and_then(Value::as_i64).unwrap_or(0);
                    let truncated = diff
                        .get("truncated")
                        .and_then(Value::as_bool)
                        .unwrap_or(false);
                    lines.push(format!(
                        "revision diff r{from} -> r{to}{}",
                        if truncated { " (truncated)" } else { "" }
                    ));
                    if let Some(diff_lines) = diff.get("lines").and_then(Value::as_array) {
                        for line in diff_lines.iter().take(24) {
                            if let Some(text) = line.as_str() {
                                lines.push(format!("  {text}"));
                            }
                        }
                    } else {
                        for key in ["removed", "added"] {
                            if let Some(items) = diff.get(key).and_then(Value::as_array) {
                                for line in items.iter().take(10) {
                                    if let Some(text) = line.as_str() {
                                        lines.push(format!("  {key}: {text}"));
                                    }
                                }
                            }
                        }
                    }
                }
                app.orchestration_text("Approval context", lines);
            },
        );
    }

    fn request_change_command(&mut self, args: Option<&str>) {
        let Some(id) = Self::first_arg(args) else {
            self.toast(Toast::new(
                "warning",
                "Usage: /request-change <approval-id> <motivo>",
            ));
            return;
        };
        let reason = args
            .and_then(|raw| raw.split_once(char::is_whitespace))
            .map(|(_, rest)| rest.trim().to_string())
            .filter(|rest| !rest.is_empty());
        let Some(reason) = reason else {
            self.toast(Toast::new(
                "warning",
                "Usage: /request-change <approval-id> <motivo>",
            ));
            return;
        };
        let c = self.client.clone();
        self.call(
            async move { c.approval_request_change(&id, &reason).await },
            |app, value| {
                let mut lines = Vec::new();
                if let Some(approval) = value.get("approval") {
                    lines.push(format!(
                        "{} [{}] reason={}",
                        approval.get("id").and_then(Value::as_str).unwrap_or("?"),
                        approval
                            .get("status")
                            .and_then(Value::as_str)
                            .unwrap_or("?"),
                        approval
                            .get("reason")
                            .and_then(Value::as_str)
                            .unwrap_or("-")
                    ));
                }
                if lines.is_empty() {
                    lines.push("changes requested; edit workflow and resubmit".into());
                }
                app.orchestration_text("Request approval changes", lines);
            },
        );
    }

    fn open_task_board(&mut self) {
        let project = self.project_scope_id();
        let c = self.client.clone();
        self.call(async move { c.task_board(&project).await }, |app, value| {
            let mut lines = Vec::new();
            if let Some(tasks) = value.get("tasks").and_then(Value::as_array) {
                let mut groups: std::collections::BTreeMap<String, Vec<&Value>> =
                    std::collections::BTreeMap::new();
                for task in tasks {
                    let state = task
                        .get("state")
                        .and_then(Value::as_str)
                        .unwrap_or("unknown");
                    groups.entry(state.to_string()).or_default().push(task);
                }
                for (state, items) in groups {
                    lines.push(format!("[{state}] {}", items.len()));
                    for task in items {
                        let id = task.get("id").and_then(Value::as_str).unwrap_or("?");
                        let title = task.get("title").and_then(Value::as_str).unwrap_or("");
                        let attempts = task.get("attempts").and_then(Value::as_i64).unwrap_or(0);
                        let max_attempts =
                            task.get("max_attempts").and_then(Value::as_i64).unwrap_or(0);
                        let deps: Vec<&str> = task
                            .get("dependencies")
                            .and_then(Value::as_array)
                            .map(|deps| {
                                deps.iter().filter_map(Value::as_str).collect::<Vec<_>>()
                            })
                            .unwrap_or_default();
                        let dep_text = if deps.is_empty() {
                            String::new()
                        } else {
                            format!("  deps=[{}]", deps.join(","))
                        };
                        lines.push(format!(
                            "  {id} {title} attempts={attempts}/{max_attempts}{dep_text}"
                        ));
                    }
                }
                if tasks.is_empty() {
                    lines.push("No tasks in board".into());
                }
            }
            lines.push(
                "/task-claim <worker> | /task-complete <id> [output] | /task-fail <id> <error> | /task-retry <id>"
                    .into(),
            );
            app.orchestration_text("Task board", lines);
        });
    }

    fn task_claim_command(&mut self, args: Option<&str>) {
        let worker = Self::first_arg(args).unwrap_or_else(|| "tui".to_string());
        let c = self.client.clone();
        self.call(async move { c.task_claim(&worker).await }, |app, value| {
            let mut lines = Vec::new();
            if let Some(id) = value.get("id").and_then(Value::as_str) {
                let title = value.get("title").and_then(Value::as_str).unwrap_or("");
                let state = value.get("state").and_then(Value::as_str).unwrap_or("?");
                lines.push(format!("claimed {id} [{state}] {title}"));
            } else if value.get("error").is_none() {
                lines.push("no pending tasks available".into());
            }
            app.orchestration_text("Task claim", lines);
        });
    }

    fn task_complete_command(&mut self, args: Option<&str>) {
        let raw = args.map(str::trim).unwrap_or("");
        let mut parts = raw.splitn(2, char::is_whitespace);
        let id = parts.next().unwrap_or("").trim();
        let output = parts
            .next()
            .map(str::trim)
            .filter(|o| !o.is_empty())
            .map(str::to_string);
        if id.is_empty() {
            self.toast(Toast::new(
                "warning",
                "Usage: /task-complete <task-id> [output]",
            ));
            return;
        }
        let id = id.to_string();
        let ui_id = id.clone();
        let c = self.client.clone();
        self.call(
            async move { c.task_complete(&id, "tui", output.as_deref()).await },
            move |app, value| {
                let updated = value
                    .get("updated")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                app.orchestration_text(
                    "Task complete",
                    vec![if updated {
                        format!("task {ui_id} completed")
                    } else {
                        "task not completed (not found or not owned)".to_string()
                    }],
                );
            },
        );
    }

    fn task_fail_command(&mut self, args: Option<&str>) {
        let raw = args.map(str::trim).unwrap_or("");
        let mut parts = raw.splitn(2, char::is_whitespace);
        let id = parts.next().unwrap_or("").trim();
        let error = parts.next().unwrap_or("").trim();
        if id.is_empty() || error.is_empty() {
            self.toast(Toast::new("warning", "Usage: /task-fail <task-id> <error>"));
            return;
        }
        let id = id.to_string();
        let error = error.to_string();
        let c = self.client.clone();
        self.call(
            async move { c.task_fail(&id, "tui", &error).await },
            |app, value| {
                let updated = value
                    .get("updated")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                app.orchestration_text(
                    "Task fail",
                    vec![if updated {
                        "task marked failed".to_string()
                    } else {
                        "task not failed (not found or not owned)".to_string()
                    }],
                );
            },
        );
    }

    fn task_retry_command(&mut self, args: Option<&str>) {
        let Some(id) = Self::first_arg(args) else {
            self.toast(Toast::new("warning", "Usage: /task-retry <task-id>"));
            return;
        };
        let ui_id = id.clone();
        let c = self.client.clone();
        self.call(async move { c.task_retry(&id).await }, move |app, value| {
            let retried = value
                .get("retried")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            app.orchestration_text(
                "Task retry",
                vec![if retried {
                    format!("task {ui_id} returned to pending")
                } else {
                    format!("task {ui_id} is not retryable (must be failed or cancelled)")
                }],
            );
        });
    }

    fn explore_memory_command(&mut self, args: Option<&str>) {
        let Some(query) = args
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_string)
        else {
            self.toast(Toast::new("warning", "Usage: /memory-explore <query>"));
            return;
        };
        let scope_id = self.project_scope_id();
        let location_key = self.location_dir();
        let c = self.client.clone();
        self.call(
            async move {
                let hybrid = c
                    .memory_hybrid_at(
                        &query,
                        Some("project"),
                        Some(&scope_id),
                        Some(&location_key),
                    )
                    .await?;
                let preview = c.memory_inject_preview(&query, &location_key, 3).await?;
                Ok(json!({ "hybrid": hybrid, "preview": preview }))
            },
            |app, value| {
                let hybrid = value.get("hybrid").cloned().unwrap_or(Value::Null);
                let preview = value.get("preview").cloned().unwrap_or(Value::Null);
                let mut lines = vec![format!(
                    "providerFallback={} weights={}",
                    hybrid
                        .get("providerFallback")
                        .and_then(Value::as_bool)
                        .unwrap_or(true),
                    hybrid.get("weights").cloned().unwrap_or(Value::Null)
                )];
                let injected: std::collections::BTreeSet<String> = hybrid
                    .get("injectedIds")
                    .and_then(Value::as_array)
                    .map(|ids| {
                        ids.iter()
                            .filter_map(Value::as_str)
                            .map(str::to_string)
                            .collect()
                    })
                    .unwrap_or_default();
                if let Some(hits) = hybrid.get("hits").and_then(Value::as_array) {
                    for hit in hits {
                        let id = hit
                            .get("id")
                            .or_else(|| hit.get("memoryId"))
                            .and_then(Value::as_str)
                            .unwrap_or("?");
                        let model = hit.get("model").and_then(Value::as_str).unwrap_or("?");
                        let fallback = hit.get("fallback").and_then(Value::as_bool).unwrap_or(true);
                        let score = hit.get("score").and_then(Value::as_f64).unwrap_or(0.0);
                        let lexical = hit.get("lexicalScore").and_then(Value::as_f64).unwrap_or(0.0);
                        let semantic = hit.get("semanticScore").and_then(Value::as_f64).unwrap_or(0.0);
                        let content = hit.get("content").and_then(Value::as_str).unwrap_or("");
                        let mark = if hit
                            .get("injected")
                            .and_then(Value::as_bool)
                            .unwrap_or(false)
                            || injected.contains(id)
                        {
                            "injected"
                        } else {
                            "not-injected"
                        };
                        lines.push(format!(
                            "{id} {score:.3} (lex={lexical:.2} sem={semantic:.2} {model} fallback={fallback}) [{mark}] {content}"
                        ));
                    }
                }
                if let Some(block) = preview.get("block").and_then(Value::as_str) {
                    if !block.trim().is_empty() {
                        lines.push("— injection preview —".into());
                        for line in block.lines().take(12) {
                            lines.push(line.to_string());
                        }
                    }
                }
                lines.push(
                    "/memory-edit <id> <content> | /memory-forget <id> | /memory-replace <old-id> <content>"
                        .into(),
                );
                app.orchestration_text("Memory explorer", lines);
            },
        );
    }

    fn edit_memory_command(&mut self, args: Option<&str>) {
        let raw = args.map(str::trim).unwrap_or("");
        let mut parts = raw.splitn(2, char::is_whitespace);
        let id = parts.next().unwrap_or("").trim();
        let content = parts.next().unwrap_or("").trim();
        if id.is_empty() || content.is_empty() {
            self.toast(Toast::new(
                "warning",
                "Usage: /memory-edit <memory-id> <content>",
            ));
            return;
        }
        let id = id.to_string();
        let content = content.to_string();
        let c = self.client.clone();
        self.call(
            async move { c.memory_update(&id, json!({ "content": content })).await },
            |app, value| {
                let mid = value.get("id").and_then(Value::as_str).unwrap_or("?");
                let kind = value.get("kind").and_then(Value::as_str).unwrap_or("fact");
                let text = value.get("content").and_then(Value::as_str).unwrap_or("");
                app.orchestration_text("Memory updated", vec![format!("{mid} ({kind}) {text}")]);
            },
        );
    }

    fn forget_memory_command(&mut self, args: Option<&str>) {
        let Some(id) = Self::first_arg(args) else {
            self.toast(Toast::new("warning", "Usage: /memory-forget <memory-id>"));
            return;
        };
        let ui_id = id.clone();
        let c = self.client.clone();
        self.call(
            async move { c.memory_forget(&id).await },
            move |app, value| {
                let forgotten = value
                    .get("forgotten")
                    .or_else(|| value.get("deleted"))
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                app.orchestration_text(
                    "Memory forget",
                    vec![if forgotten {
                        format!("memory {ui_id} forgotten")
                    } else {
                        format!("memory {ui_id} was not forgotten")
                    }],
                );
            },
        );
    }

    fn replace_memory_command(&mut self, args: Option<&str>) {
        let raw = args.map(str::trim).unwrap_or("");
        let mut parts = raw.splitn(2, char::is_whitespace);
        let old_id = parts.next().unwrap_or("").trim();
        let content = parts.next().unwrap_or("").trim();
        if old_id.is_empty() || content.is_empty() {
            self.toast(Toast::new(
                "warning",
                "Usage: /memory-replace <old-id> <new content>",
            ));
            return;
        }
        let old_id = old_id.to_string();
        let content = content.to_string();
        let c = self.client.clone();
        self.call(
            async move {
                let old = c.memory_get(&old_id).await?;
                let scope = old.get("scope").and_then(Value::as_str).unwrap_or("project");
                let scope_id = old.get("scope_id").and_then(Value::as_str).unwrap_or("");
                let kind = old.get("kind").and_then(Value::as_str).unwrap_or("fact");
                if scope_id.is_empty() {
                    anyhow::bail!("memory is missing scope_id");
                }
                let created = c
                    .memory_create(json!({
                        "scope": scope,
                        "scope_id": scope_id,
                        "kind": kind,
                        "content": content,
                        "source": "user",
                        "confidence": old.get("confidence").and_then(Value::as_f64).unwrap_or(1.0),
                    }))
                    .await?;
                let new_id = created
                    .get("id")
                    .and_then(Value::as_str)
                    .ok_or_else(|| anyhow::anyhow!("memory create response missing id"))?
                    .to_string();
                let superseded = c.memory_supersede(&old_id, &new_id).await?;
                Ok(json!({ "oldId": old_id, "newId": new_id, "created": created, "superseded": superseded }))
            },
            |app, value| {
                let old_id = value.get("oldId").and_then(Value::as_str).unwrap_or("?");
                let new_id = value.get("newId").and_then(Value::as_str).unwrap_or("?");
                let done = value
                    .get("superseded")
                    .and_then(|s| s.get("superseded"))
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                app.orchestration_text(
                    "Memory replace",
                    vec![format!(
                        "{old_id} superseded_by {new_id}: {}",
                        if done { "ok" } else { "pending" }
                    )],
                );
            },
        );
    }

    fn search_memory_hybrid(&mut self, args: Option<&str>) {
        let Some(query) = args
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_string)
        else {
            self.toast(Toast::new("warning", "Usage: /memory-search <query>"));
            return;
        };
        let scope_id = self.project_scope_id();
        let c = self.client.clone();
        self.call(
            async move { c.memory_hybrid(&query, Some("project"), Some(&scope_id)).await },
            |app, value| {
                let mut lines = vec![format!(
                    "providerFallback={} weights={}",
                    value.get("providerFallback").and_then(Value::as_bool).unwrap_or(true),
                    value.get("weights").cloned().unwrap_or(Value::Null)
                )];
                if let Some(hits) = value.get("hits").and_then(Value::as_array) {
                    for hit in hits {
                        let model = hit.get("model").and_then(Value::as_str).unwrap_or("?");
                        let fallback = hit.get("fallback").and_then(Value::as_bool).unwrap_or(true);
                        let score = hit.get("score").and_then(Value::as_f64).unwrap_or(0.0);
                        let lexical = hit.get("lexicalScore").and_then(Value::as_f64).unwrap_or(0.0);
                        let semantic = hit.get("semanticScore").and_then(Value::as_f64).unwrap_or(0.0);
                        let content = hit.get("content").and_then(Value::as_str).unwrap_or("");
                        lines.push(format!("{score:.3} (lex={lexical:.2} sem={semantic:.2} {model} fallback={fallback}) {content}"));
                    }
                }
                app.orchestration_text("Hybrid memory search", lines);
            },
        );
    }

    fn run_cron_next(&mut self, args: Option<&str>) {
        let Some(expression) = args.map(str::trim).filter(|expr| !expr.is_empty()) else {
            self.toast(Toast::new("warning", "Usage: /cron <5-field-expression>"));
            return;
        };
        let expression = expression.to_string();
        let c = self.client.clone();
        self.call(
            async move { c.cron_next(&expression, "UTC").await },
            |app, value| {
                let next = value
                    .get("next")
                    .and_then(Value::as_str)
                    .unwrap_or("unknown");
                let ms = value.get("next_ms").and_then(Value::as_i64).unwrap_or(0);
                app.orchestration_text("Cron next run", vec![format!("next: {next} ({ms} ms)")]);
            },
        );
    }

    fn open_status(&mut self) {
        let t = self.theme().clone();
        let servers = self.loc().and_then(|l| l.mcp.clone()).unwrap_or_default();
        let mut lines = Vec::new();
        use crate::ui::text::{SLine, Seg, bold, fg, seg};
        if servers.is_empty() {
            lines.push(SLine::new(vec![seg("No MCP servers", fg(t.text.base))]));
        } else {
            lines.push(SLine::new(vec![seg(
                format!(
                    "{} MCP server{}",
                    servers.len(),
                    if servers.len() == 1 { "" } else { "s" }
                ),
                fg(t.text.base),
            )]));
            for s in &servers {
                let (c, text) = match s.status.status.as_str() {
                    "connected" => (t.text.feedback.success.base, "Connected".to_string()),
                    "failed" => (
                        t.text.feedback.error.base,
                        s.status.error.clone().unwrap_or_default(),
                    ),
                    "disabled" => (t.text.muted, "Disabled in configuration".to_string()),
                    "needs_auth" => (
                        t.text.feedback.warning.base,
                        format!(
                            "Needs authentication: {}",
                            s.status.error.clone().unwrap_or_default()
                        ),
                    ),
                    other => (t.text.muted, other.to_string()),
                };
                lines.push(SLine::new(vec![
                    seg("• ", fg(c)),
                    Seg::new(s.name.clone(), bold(fg(t.text.base))),
                    seg(format!(" {text}"), fg(t.text.muted)),
                ]));
            }
        }
        self.open_dialog(Dialog::text("text", TextDialog::new("Status", lines)));
    }

    /// `DialogDebug` rows: (label, value).
    pub fn debug_entries(&self) -> Vec<(&'static str, String)> {
        let model = self
            .current_model()
            .map(|m| format!("{}/{}", m.provider_id, m.id));
        vec![
            (
                "Version",
                format!("{} ({})", self.opts.version, self.opts.channel),
            ),
            ("Date", locale::iso(locale::now_ms())),
            ("OS", crate::util::system::describe_os()),
            ("Terminal", crate::util::system::describe_terminal()),
            (
                "Session ID",
                self.session_id()
                    .map(|s| s.to_string())
                    .unwrap_or_else(|| "n/a".into()),
            ),
            ("Model", model.unwrap_or_else(|| "n/a".into())),
        ]
    }

    pub fn open_debug(&mut self) {
        let entries = self.debug_entries();
        let text: String = entries
            .iter()
            .map(|(k, v)| format!("{k}: {v}"))
            .collect::<Vec<_>>()
            .join("\n");
        let mut d = Dialog::text("debug", debug_dialog(self, &entries, false));
        d.size = Size::Large;
        d.data = json!({ "text": text, "entries": entries.iter().map(|(k, v)| json!([k, v])).collect::<Vec<_>>() });
        self.open_dialog(d);
    }
}

/// `DialogExportResult`: the saved path (`Saved to …`, underlined, and `copy path c` under the new designs; the path
/// and a `Close` button in the legacy layout).
pub fn export_result(app: &App, path: &str, copied: bool) -> TextDialog {
    use crate::ui::text::{SLine, fg, seg};
    let t = app.theme().dialog().clone();
    if !app.new_designs() {
        let mut td = TextDialog::new(
            "Session exported",
            vec![SLine::new(vec![seg(path.to_string(), fg(t.text.base))])],
        );
        td.button = Some("Close".into());
        return td;
    }
    let w = (Size::Medium.width() as usize)
        .min(app.size.0.saturating_sub(2) as usize)
        .saturating_sub(DIALOG_INSET * 2);
    let underline = fg(t.text.muted).add_modifier(ratatui::style::Modifier::UNDERLINED);
    let lines = crate::ui::text::wrap_word_ot(
        &[
            seg("Saved to ", fg(t.text.base)),
            seg(path.to_string(), underline),
        ],
        w.max(1),
    )
    .into_iter()
    .map(SLine::new)
    .collect();
    let copy = if copied {
        FooterItem::new("copied", "✓").color(t.text.feedback.success.base)
    } else {
        FooterItem::new("copy path", "c")
    };
    TextDialog::new("Session exported", lines).footer(Footer {
        primary: vec![copy],
        ..Default::default()
    })
}

/// `DialogDebug`: label column (10 + gap), word-wrapped values, the note and `copy enter` footer; under the new
/// designs the note is the header's description and `c` copies.
pub fn debug_dialog(app: &App, entries: &[(&str, String)], copied: bool) -> TextDialog {
    use crate::ui::text::{SLine, Wrap, fg, seg, wrap};
    let t = app.theme().dialog().clone();
    let w = (Size::Large.width() as usize)
        .min(app.size.0.saturating_sub(2) as usize)
        .saturating_sub(DIALOG_INSET * 2);
    let mut lines = Vec::new();
    for (k, v) in entries {
        let rows = wrap(
            &[seg(v.clone(), fg(t.text.base))],
            w.saturating_sub(11).max(1),
            Wrap::Word,
        );
        for (i, r) in rows.into_iter().enumerate() {
            let label = if i == 0 {
                format!("{k:<10} ")
            } else {
                " ".repeat(11)
            };
            lines.push(SLine::new(r).prefixed(&[seg(label, fg(t.text.muted))]));
        }
    }
    let nd = app.new_designs();
    let key = if nd { "c" } else { "enter" };
    let copy = if copied {
        FooterItem::new("✓ copied", key).color(t.text.feedback.success.base)
    } else {
        FooterItem::new("copy", key)
    };
    if nd {
        let mut td = TextDialog::new("Debug", lines).footer(Footer {
            primary: vec![copy],
            ..Default::default()
        });
        td.description = Some("Share this when reporting an issue".into());
        return td;
    }
    TextDialog::new("Debug", lines).footer(Footer {
        children: vec![seg("Share this when reporting an issue.", fg(t.text.muted))],
        secondary: vec![],
        primary: vec![copy],
    })
}

/// The `/btw` answer (`Answer` in `feature-plugins/prompt/btw.tsx`).
pub fn btw_answer(app: &App, question: &str, answer: &str, copied: bool) -> Dialog {
    let base = app.theme().clone();
    let t = base.dialog().clone();
    let width = (Size::Large.width() as usize)
        .min(app.size.0.saturating_sub(2) as usize)
        .saturating_sub(DIALOG_INSET * 2)
        .max(1);
    let st = crate::theme::SyntaxStyle::from_theme(&base);
    let label = |id: &str| app.session_link_label(id);
    let links = crate::ui::markdown::SessionLinks::new(&label);
    let o = crate::ui::markdown::MdOpts {
        theme: &base,
        syntax: &st,
        conceal: true,
        fg: base.markdown.text,
        streaming: false,
        links: Some(&links),
        blocks: crate::ui::markdown::Blocks::fences(
            app.builtin_active("aflyx.latex"),
            app.builtin_active("aflyx.merman"),
        )
        .on_screen(app.size.0 as usize),
    };
    let lines = crate::ui::markdown::render(answer, width, &o);
    let links = links.take();
    let question_line = question.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut td = TextDialog::new("/btw", lines);
    td.title_extra = Some((question_line, true));
    td.header_gap = 2;
    td.band = Some(base.background.raised.high);
    // The scrollbox holds at most max(8, 60% of the terminal) rows, including its padding rows.
    let max = ((app.size.1 as f64 * 0.6).floor() as usize)
        .max(8)
        .saturating_sub(2);
    td.height = Some(max).filter(|m| td.lines.len() > *m);
    td.footer = Some(if app.new_designs() {
        let copy = if copied {
            FooterItem::new("✓ copied", "").color(t.text.feedback.success.base)
        } else {
            FooterItem::new("copy response", "c")
        };
        Footer {
            primary: vec![copy],
            ..Default::default()
        }
    } else {
        let copy = if copied {
            FooterItem::new("✓ copied", "").color(t.text.feedback.success.base)
        } else {
            FooterItem::new("copy", "c")
        };
        Footer {
            secondary: vec![copy, FooterItem::new("scroll", "j/k ↑/↓")],
            ..Default::default()
        }
    });
    let mut d = Dialog::text("btw-answer", td);
    d.size = Size::Large;
    d.centered = true;
    // The labels its session links showed, so a change renders the answer again.
    d.data = json!({ "question": question, "answer": answer, "copied": copied, "links": links });
    d
}

/// `/copy`: the text of the latest assistant message or completed compaction with a summary
/// (whichever is later) before the revert point. `None` when there is none; empty text when the
/// assistant message has no text parts.
pub fn last_assistant_text(messages: &[Message], revert: Option<&str>) -> Option<String> {
    let m = messages
        .iter()
        .filter(|m| revert.is_none_or(|b| m.id.as_str() < b))
        .rev()
        .find(|m| {
            m.kind == "assistant"
                || (m.kind == "compaction"
                    && m.status.as_deref() == Some("completed")
                    && m.summary.as_deref().is_some_and(|s| !s.trim().is_empty()))
        })?;
    if m.kind == "compaction" {
        return Some(m.summary.as_deref().unwrap_or("").trim().to_string());
    }
    Some(
        m.content
            .iter()
            .filter_map(|c| {
                if let Content::Text { text, .. } = c {
                    Some(text.as_str())
                } else {
                    None
                }
            })
            .collect::<Vec<_>>()
            .join("\n")
            .trim()
            .to_string(),
    )
}

/// `path.join(cwd, "session-" + crypto.randomUUID() + ".<ext>")`.
pub(crate) fn export_path(cwd: &std::path::Path, ext: &str) -> std::path::PathBuf {
    cwd.join(format!("session-{}.{ext}", random_uuid()))
}

/// `crypto.randomUUID()`: a lowercase, hyphenated version 4 UUID.
pub(crate) fn random_uuid() -> String {
    let mut b: [u8; 16] = rand::random();
    b[6] = (b[6] & 0x0f) | 0x40;
    b[8] = (b[8] & 0x3f) | 0x80;
    let h: String = b.iter().map(|x| format!("{x:02x}")).collect();
    format!(
        "{}-{}-{}-{}-{}",
        &h[0..8],
        &h[8..12],
        &h[12..16],
        &h[16..20],
        &h[20..32]
    )
}

#[cfg(test)]
thread_local! {
    /// Tests never start a browser; the URLs `open_url` was given are recorded here.
    pub static TEST_OPENED: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
}

pub fn open_url(url: &str) {
    #[cfg(test)]
    {
        TEST_OPENED.with(|o| o.borrow_mut().push(url.to_string()));
        return;
    }
    #[cfg_attr(test, allow(unreachable_code))]
    let cmd = if cfg!(target_os = "macos") {
        "open"
    } else if cfg!(windows) {
        "explorer"
    } else {
        "xdg-open"
    };
    let _ = std::process::Command::new(cmd)
        .arg(url)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn();
}

fn editor_from_view(
    display_path: &str,
    request_path: &str,
    value: &Value,
) -> crate::ui::editor::EditorDialog {
    let path = value
        .get("path")
        .and_then(Value::as_str)
        .filter(|path| !path.is_empty())
        .unwrap_or(display_path);
    let content = value.get("content").and_then(Value::as_str).unwrap_or("");
    let diagnostics = value
        .get("diagnostics")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let diagnostics = crate::ui::editor::Diagnostic::from_values(path, &diagnostics);
    let diagnostics_error = value
        .get("diagnostics_error")
        .and_then(Value::as_str)
        .filter(|error| !error.is_empty())
        .map(str::to_string);
    crate::ui::editor::EditorDialog::new(
        path,
        request_path,
        content,
        diagnostics,
        diagnostics_error,
    )
}

fn editor_percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(high), Some(low)) = (
                (bytes[i + 1] as char).to_digit(16),
                (bytes[i + 2] as char).to_digit(16),
            ) {
                out.push((high * 16 + low) as u8);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn editor_uri_path(uri: &str) -> Option<String> {
    if let Some(rest) = uri.strip_prefix("file://") {
        let rest = rest.strip_prefix("localhost").unwrap_or(rest);
        let decoded = editor_percent_decode(rest);
        if decoded.starts_with('/') {
            return Some(decoded);
        }
        return None;
    }
    if uri.starts_with('/') {
        return Some(uri.to_string());
    }
    if !uri.contains(':') && !uri.is_empty() {
        return Some(uri.to_string());
    }
    None
}

fn editor_location(item: &Value) -> Option<Value> {
    let location = item.get("location").unwrap_or(item);
    let uri = item
        .get("uri")
        .or_else(|| item.get("targetUri"))
        .or_else(|| location.get("uri"))
        .or_else(|| location.get("targetUri"))
        .and_then(Value::as_str)?;
    let path = editor_uri_path(uri)?;
    let range = item
        .get("targetSelectionRange")
        .or_else(|| item.get("selectionRange"))
        .or_else(|| item.get("range"))
        .or_else(|| item.get("targetRange"))
        .or_else(|| location.get("range"))
        .or_else(|| location.get("targetSelectionRange"));
    let line = range
        .and_then(|range| range.pointer("/start/line"))
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let character = range
        .and_then(|range| range.pointer("/start/character"))
        .and_then(Value::as_u64)
        .unwrap_or(0);
    Some(json!({
        "path": path,
        "label": uri,
        "line": line + 1,
        "character": character + 1,
    }))
}

fn editor_collect_locations(item: &Value, out: &mut Vec<Value>) {
    match item {
        Value::Array(items) => {
            for item in items {
                editor_collect_locations(item, out);
            }
        }
        Value::Object(map) => {
            if let Some(location) = editor_location(item) {
                let duplicate = out.iter().any(|existing| {
                    existing.get("path") == location.get("path")
                        && existing.get("line") == location.get("line")
                        && existing.get("character") == location.get("character")
                });
                if !duplicate {
                    out.push(location);
                }
                return;
            }
            for key in ["locations", "location", "result"] {
                if let Some(nested) = map.get(key) {
                    editor_collect_locations(nested, out);
                }
            }
        }
        _ => {}
    }
}

fn editor_locations(result: &Value) -> Vec<Value> {
    let mut out = Vec::new();
    editor_collect_locations(result, &mut out);
    out
}

fn editor_hover_text(value: &Value) -> Option<String> {
    match value {
        Value::String(text) if !text.is_empty() => Some(text.clone()),
        Value::Array(items) => {
            let parts: Vec<String> = items.iter().filter_map(editor_hover_text).collect();
            if parts.is_empty() {
                None
            } else {
                Some(parts.join("\n"))
            }
        }
        Value::Object(map) => {
            if let Some(contents) = map.get("contents") {
                return editor_hover_text(contents);
            }
            if let Some(value) = map.get("value") {
                return editor_hover_text(value);
            }
            None
        }
        _ => None,
    }
}

fn editor_result_lines(value: &Value, operation: &str) -> Vec<String> {
    let result = value.get("result").unwrap_or(value);
    if operation == "hover" {
        if let Some(text) = editor_hover_text(result) {
            return text.lines().map(str::to_string).collect();
        }
    }
    let rendered = serde_json::to_string_pretty(result).unwrap_or_else(|_| "null".to_string());
    rendered.lines().map(str::to_string).collect()
}
