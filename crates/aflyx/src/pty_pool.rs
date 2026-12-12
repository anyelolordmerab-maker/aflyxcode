#![allow(dead_code)] // Pool PTY compartido; se cablea al contrato HTTP en este bloque.
//! Pool de PTY persistente para el daemon: sesiones reales de terminal.

use anyhow::{bail, Context, Result};
use portable_pty::{native_pty_system, CommandBuilder, PtySize};
use serde_json::Value;
use std::{
    collections::HashMap,
    io::Read,
    sync::{Arc, Mutex},
};

pub struct PtySession {
    pub id: String,
    pub command: String,
    pub cols: u16,
    pub rows: u16,
    writer: Box<dyn std::io::Write + Send>,
    output: Arc<Mutex<Vec<u8>>>,
    child: Box<dyn portable_pty::Child + Send + Sync>,
}

impl PtySession {
    fn spawn(
        id: String,
        command: &str,
        cols: u16,
        rows: u16,
        cwd: &std::path::Path,
    ) -> Result<Self> {
        let system = native_pty_system();
        let pair = system
            .openpty(PtySize {
                rows,
                cols,
                pixel_width: 0,
                pixel_height: 0,
            })
            .context("abriendo PTY")?;
        let mut builder = CommandBuilder::new(command);
        builder.cwd(cwd);
        let child = pair
            .slave
            .spawn_command(builder)
            .with_context(|| format!("lanzando {command}"))?;
        let mut reader = pair.master.try_clone_reader()?;
        let writer = pair.master.take_writer()?;
        let output = Arc::new(Mutex::new(Vec::new()));
        let reader_output = Arc::clone(&output);
        std::thread::spawn(move || {
            let mut buffer = [0u8; 4096];
            loop {
                match reader.read(&mut buffer) {
                    Ok(0) => break,
                    Ok(count) => {
                        if let Ok(mut out) = reader_output.lock() {
                            out.extend_from_slice(&buffer[..count]);
                            if out.len() > 200_000 {
                                let split = out.len() - 100_000;
                                out.drain(..split);
                            }
                        }
                    }
                    Err(_) => break,
                }
            }
        });
        Ok(Self {
            id,
            command: command.to_string(),
            cols,
            rows,
            writer,
            output,
            child,
        })
    }

    fn write(&mut self, bytes: &[u8]) -> Result<()> {
        self.writer.write_all(bytes)?;
        self.writer.flush()?;
        Ok(())
    }

    fn read(&mut self, limit: usize) -> Result<String> {
        let mut out = self.output.lock().expect("mutex output PTY");
        let count = out.len().min(limit.min(64 * 1024));
        let bytes: Vec<u8> = out.drain(..count).collect();
        Ok(String::from_utf8_lossy(&bytes).to_string())
    }

    fn json(&mut self) -> Value {
        serde_json::json!({
            "id":self.id,
            "command":self.command,
            "cols":self.cols,
            "rows":self.rows,
            "alive":self.child.try_wait().ok().flatten().is_none(),
        })
    }
}

#[derive(Clone, Default)]
pub struct PtyPool {
    inner: Arc<Mutex<HashMap<String, PtySession>>>,
}

impl PtyPool {
    pub fn create(
        &self,
        id: &str,
        command: &str,
        cols: u16,
        rows: u16,
        cwd: &std::path::Path,
    ) -> Result<Value> {
        let mut sessions = self.inner.lock().expect("mutex PTY");
        if sessions.contains_key(id) {
            bail!("pty {id} ya existe");
        }
        let mut session = PtySession::spawn(id.to_string(), command, cols, rows, cwd)?;
        let value = session.json();
        sessions.insert(id.to_string(), session);
        Ok(value)
    }

    pub fn get(&self, id: &str) -> Result<Value> {
        let mut sessions = self.inner.lock().expect("mutex PTY");
        sessions
            .get_mut(id)
            .map(PtySession::json)
            .ok_or_else(|| anyhow::anyhow!("pty {id} no existe"))
    }

    pub fn list(&self) -> Vec<Value> {
        let mut sessions = self.inner.lock().expect("mutex PTY");
        sessions.values_mut().map(PtySession::json).collect()
    }

    pub fn read(&self, id: &str, limit: usize) -> Result<String> {
        let mut sessions = self.inner.lock().expect("mutex PTY");
        sessions
            .get_mut(id)
            .ok_or_else(|| anyhow::anyhow!("pty {id} no existe"))?
            .read(limit)
    }

    pub fn write(&self, id: &str, bytes: &[u8]) -> Result<()> {
        let mut sessions = self.inner.lock().expect("mutex PTY");
        sessions
            .get_mut(id)
            .ok_or_else(|| anyhow::anyhow!("pty {id} no existe"))?
            .write(bytes)
    }

    pub fn snapshot(&self, id: &str) -> Result<String> {
        let sessions = self.inner.lock().expect("mutex PTY");
        let session = sessions
            .get(id)
            .ok_or_else(|| anyhow::anyhow!("pty {id} no existe"))?;
        let out = session.output.lock().expect("mutex output PTY");
        Ok(String::from_utf8_lossy(&out).to_string())
    }

    pub fn remove(&self, id: &str) -> bool {
        let mut sessions = self.inner.lock().expect("mutex PTY");
        if let Some(mut session) = sessions.remove(id) {
            let _ = session.child.kill();
            let _ = session.child.wait();
            true
        } else {
            false
        }
    }

    pub fn shutdown(&self) -> usize {
        let mut sessions = self.inner.lock().expect("mutex PTY");
        let count = sessions.len();
        for (_, mut session) in sessions.drain() {
            let _ = session.child.kill();
            let _ = session.child.wait();
        }
        count
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pty_real_comando_salida_y_cierre() {
        let pool = PtyPool::default();
        let id = format!("test-{}", std::process::id());
        let shell = if cfg!(windows) { "cmd.exe" } else { "sh" };
        let created = pool
            .create(&id, shell, 40, 12, &std::env::temp_dir())
            .expect("crear pty");
        assert_eq!(created["id"], id);
        pool.write(&id, b"echo hola-pty\n").expect("escribir");
        let mut output = String::new();
        for _ in 0..50 {
            output.push_str(&pool.read(&id, 4096).expect("leer"));
            if output.contains("hola-pty") {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        assert!(output.contains("hola-pty"), "salida: {output}");
        assert_eq!(pool.list().len(), 1);
        assert!(pool.snapshot(&id).is_ok());
        assert!(pool.remove(&id));
        assert!(pool.get(&id).is_err());
    }
}
