//! Algunas funciones se usan solo en uno de los dos binarios.
#![allow(dead_code)]

//! Supervisor local del daemon: pidfile, logs, arranque/parada y estado.
//! No usa `systemd`/`launchctl`: funciona igual en Termux, Linux, macOS y Windows.

use serde_json::json;
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

fn dir() -> anyhow::Result<PathBuf> {
    let base = std::env::var("AFLYX_CONFIG_DIR")
        .map(PathBuf::from)
        .or_else(|_| crate::settings::config_dir())
        .unwrap_or_else(|_| PathBuf::from(".aflyx"));
    fs::create_dir_all(&base)?;
    Ok(base)
}

fn pid_path() -> anyhow::Result<PathBuf> {
    Ok(dir()?.join("service.pid"))
}

fn log_path() -> anyhow::Result<PathBuf> {
    Ok(dir()?.join("service.log"))
}

fn daemon_binary() -> anyhow::Result<PathBuf> {
    let exe = std::env::current_exe()?;
    let folder = exe
        .parent()
        .ok_or_else(|| anyhow::anyhow!("sin directorio de binario"))?;
    let name = if cfg!(windows) {
        "aflyxd.exe"
    } else {
        "aflyxd"
    };
    let candidate = folder.join(name);
    if candidate.is_file() {
        return Ok(candidate);
    }
    anyhow::bail!(
        "no se encontró {}: coloca aflyxd junto a aflyx",
        candidate.display()
    )
}

pub fn start(config: &Path) -> anyhow::Result<serde_json::Value> {
    if let Some(pid) = read_pid()? {
        if process_alive(pid) {
            return Ok(json!({"started": false, "pid": pid, "reason": "already running"}));
        }
    }
    let log = log_path()?;
    let out = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&log)?;
    let err = out.try_clone()?;
    let child = Command::new(daemon_binary()?)
        .arg("--config")
        .arg(config)
        .arg("serve")
        .stdin(Stdio::null())
        .stdout(out)
        .stderr(err)
        .spawn()?;
    let pid = child.id();
    fs::write(pid_path()?, pid.to_string())?;
    Ok(json!({"started": true, "pid": pid, "log": log.display().to_string()}))
}

pub fn read_pid() -> anyhow::Result<Option<u32>> {
    let path = pid_path()?;
    if !path.exists() {
        return Ok(None);
    }
    let text = fs::read_to_string(path)?;
    Ok(text.trim().parse().ok())
}

pub fn process_alive(pid: u32) -> bool {
    #[cfg(unix)]
    {
        unsafe { libc::kill(pid as i32, 0) == 0 }
    }
    #[cfg(windows)]
    {
        Command::new("tasklist")
            .args(["/FI", &format!("PID eq {pid}")])
            .output()
            .map(|out| String::from_utf8_lossy(&out.stdout).contains(&pid.to_string()))
            .unwrap_or(false)
    }
}

pub fn stop() -> anyhow::Result<serde_json::Value> {
    let Some(pid) = read_pid()? else {
        return Ok(json!({"stopped": false, "reason": "no pidfile"}));
    };
    if !process_alive(pid) {
        let _ = fs::remove_file(pid_path()?);
        return Ok(json!({"stopped": false, "pid": pid, "reason": "not running"}));
    }
    #[cfg(unix)]
    let sent = unsafe { libc::kill(pid as i32, libc::SIGTERM) == 0 };
    #[cfg(windows)]
    let sent = Command::new("taskkill")
        .args(["/PID", &pid.to_string(), "/F"])
        .status()
        .map(|status| status.success())
        .unwrap_or(false);
    let _ = fs::remove_file(pid_path()?);
    Ok(json!({"stopped": sent, "pid": pid}))
}

pub fn status() -> anyhow::Result<serde_json::Value> {
    let pid = read_pid()?;
    let alive = pid.map(process_alive).unwrap_or(false);
    let log = log_path()?;
    Ok(json!({
        "running": alive,
        "pid": pid,
        "log": log.display().to_string(),
        "logBytes": fs::metadata(&log).map(|m| m.len()).unwrap_or(0)
    }))
}

pub fn logs(lines: usize) -> anyhow::Result<String> {
    let path = log_path()?;
    if !path.exists() {
        return Ok(String::new());
    }
    let text = fs::read_to_string(path)?;
    Ok(text
        .lines()
        .rev()
        .take(lines)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect::<Vec<_>>()
        .join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pidfile_y_logs_son_reales_y_estado_es_honesto() {
        let dir = tempfile::tempdir().unwrap();
        std::env::set_var("AFLYX_CONFIG_DIR", dir.path());
        assert_eq!(status().unwrap()["running"], false);
        fs::write(log_path().unwrap(), "uno\ndos\ntres\n").unwrap();
        assert_eq!(logs(2).unwrap(), "dos\ntres");
        fs::write(pid_path().unwrap(), "99999999").unwrap();
        assert_eq!(status().unwrap()["running"], false);
        let stopped = stop().unwrap();
        assert_eq!(stopped["stopped"], false);
        assert!(!pid_path().unwrap().exists());
        std::env::remove_var("AFLYX_CONFIG_DIR");
    }
}
