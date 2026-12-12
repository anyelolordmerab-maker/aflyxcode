#![allow(dead_code)] // Módulo compartido; se cablea al loop en el siguiente bloque.
//! Hooks de ciclo de vida (patrón Claude Code / Hermes / OpenCode).
//!
//! Orden real: SessionStart → PreToolUse → execute → PostToolUse → Stop.
//! Un hook `deny` en PreToolUse bloquea la herramienta y emite un evento.
//! Los hooks son datos: comandos argv-only, sin shell, con timeout y sandbox.

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::{path::PathBuf, process::Command, time::Duration};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HookPhase {
    SessionStart,
    PreToolUse,
    PostToolUse,
    Stop,
}

impl HookPhase {
    pub fn label(self) -> &'static str {
        match self {
            HookPhase::SessionStart => "session_start",
            HookPhase::PreToolUse => "pre_tool_use",
            HookPhase::PostToolUse => "post_tool_use",
            HookPhase::Stop => "stop",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Hook {
    pub phase: HookPhase,
    pub command: String,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default = "default_timeout")]
    pub timeout_ms: u64,
}

fn default_timeout() -> u64 {
    5_000
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HookResult {
    pub phase: HookPhase,
    pub command: String,
    pub allowed: bool,
    pub stdout: String,
    pub stderr: String,
    pub exit_code: i32,
}

/// Carga hooks desde `hooks.json` en el workspace y en la config global.
pub fn load(roots: &[PathBuf]) -> Result<Vec<Hook>> {
    let mut hooks = Vec::new();
    for root in roots {
        let path = root.join("hooks.json");
        if !path.exists() {
            continue;
        }
        let text = std::fs::read_to_string(&path)
            .with_context(|| format!("leyendo {}", path.display()))?;
        let mut parsed: Vec<Hook> = serde_json::from_str(&text)
            .with_context(|| format!("JSON inválido en {}", path.display()))?;
        for hook in &mut parsed {
            hook.validate()?;
        }
        hooks.extend(parsed);
    }
    Ok(hooks)
}

impl Hook {
    pub fn validate(&self) -> Result<()> {
        if self.command.trim().is_empty() {
            bail!("hook command vacío");
        }
        if self.command.contains('/') || self.command.contains('\\') {
            bail!("hook command debe ser un ejecutable de PATH, no una ruta");
        }
        if self.args.iter().any(|arg| arg.contains('\0')) {
            bail!("hook args contiene NUL");
        }
        Ok(())
    }

    pub fn run(&self, cwd: &std::path::Path) -> Result<HookResult> {
        self.validate()?;
        let mut command = Command::new(&self.command);
        command
            .args(&self.args)
            .current_dir(cwd)
            .env_clear()
            .env("PATH", std::env::var("PATH").unwrap_or_default())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped());
        let child = command
            .spawn()
            .with_context(|| format!("ejecutando hook {}", self.command))?;
        let output = wait_timeout(child, Duration::from_millis(self.timeout_ms))?;
        let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        let allowed = !(self.phase == HookPhase::PreToolUse && stdout == "deny");
        Ok(HookResult {
            phase: self.phase,
            command: self.command.clone(),
            allowed,
            stdout,
            stderr,
            exit_code: output.status.code().unwrap_or(-1),
        })
    }
}

fn wait_timeout(mut child: std::process::Child, timeout: Duration) -> Result<std::process::Output> {
    use std::thread;
    use std::time::Instant;
    let started = Instant::now();
    loop {
        match child.try_wait().context("try_wait")? {
            Some(_) => return child.wait_with_output().context("wait_with_output"),
            None if started.elapsed() >= timeout => {
                let _ = child.kill();
                let _ = child.wait();
                bail!("hook超时 {timeout:?}");
            }
            None => thread::sleep(Duration::from_millis(10)),
        }
    }
}

/// Ejecuta todos los hooks de una fase; devuelve si la acción puede continuar.
pub fn run_phase(
    hooks: &[Hook],
    phase: HookPhase,
    cwd: &std::path::Path,
) -> Result<(bool, Vec<HookResult>)> {
    let mut results = Vec::new();
    for hook in hooks.iter().filter(|hook| hook.phase == phase) {
        let result = hook.run(cwd)?;
        let allowed = result.allowed;
        results.push(result);
        if !allowed {
            return Ok((false, results));
        }
    }
    Ok((true, results))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hook(phase: HookPhase, command: &str, args: &[&str]) -> Hook {
        Hook {
            phase,
            command: command.to_string(),
            args: args.iter().map(|s| s.to_string()).collect(),
            timeout_ms: 2_000,
        }
    }

    #[test]
    fn orden_y_deny_real() {
        let cwd = std::env::temp_dir();
        let hooks = vec![
            hook(HookPhase::SessionStart, "echo", &["start"]),
            hook(HookPhase::PreToolUse, "echo", &["deny"]),
            hook(HookPhase::PostToolUse, "echo", &["post"]),
            hook(HookPhase::Stop, "echo", &["stop"]),
        ];
        let (allowed, start) = run_phase(&hooks, HookPhase::SessionStart, &cwd).expect("start");
        assert!(allowed);
        assert_eq!(start[0].stdout, "start");
        let (allowed, pre) = run_phase(&hooks, HookPhase::PreToolUse, &cwd).expect("pre");
        assert!(!allowed);
        assert!(!pre[0].allowed);
        let (allowed, post) = run_phase(&hooks, HookPhase::PostToolUse, &cwd).expect("post");
        assert!(allowed);
        assert_eq!(post[0].stdout, "post");
        let (allowed, stop) = run_phase(&hooks, HookPhase::Stop, &cwd).expect("stop");
        assert!(allowed);
        assert_eq!(stop[0].stdout, "stop");
    }

    #[test]
    fn rechaza_rutas_y_comandos_vacios() {
        assert!(hook(HookPhase::PreToolUse, "/bin/sh", &[])
            .validate()
            .is_err());
        assert!(hook(HookPhase::PreToolUse, "", &[]).validate().is_err());
    }

    #[test]
    fn timeout_acotado() {
        let mut h = hook(HookPhase::PreToolUse, "sleep", &["5"]);
        h.timeout_ms = 20;
        let cwd = std::env::temp_dir();
        assert!(h.run(&cwd).is_err());
    }

    #[test]
    fn carga_hooks_json_real() {
        let dir = std::env::temp_dir().join(format!("aflyx-hooks-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("dir");
        std::fs::write(
            dir.join("hooks.json"),
            r#"[{"phase":"session_start","command":"echo","args":["ok"]}]"#,
        )
        .expect("write");
        let hooks = load(std::slice::from_ref(&dir)).expect("load");
        assert_eq!(hooks.len(), 1);
        assert_eq!(hooks[0].phase, HookPhase::SessionStart);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
