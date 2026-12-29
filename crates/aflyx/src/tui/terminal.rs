//! Terminal integrada y persistente (PTY):
//! toggle con leader+t, attach/detach, resize y cierre con leader+up.

use anyhow::{bail, Context, Result};
use portable_pty::{native_pty_system, CommandBuilder, PtySize};
use std::{
    io::{Read, Write},
    sync::mpsc,
    thread,
};

pub struct TerminalSession {
    writer: Box<dyn Write + Send>,
    reader: mpsc::Receiver<Vec<u8>>,
    child: Box<dyn portable_pty::Child + Send + Sync>,
    master: Box<dyn portable_pty::MasterPty + Send>,
    output: Vec<u8>,
    rows: u16,
    cols: u16,
    exited: bool,
}

/// Shell por defecto: `$SHELL`/`$COMSPEC` si existe; en Unix, el primer
/// `/bin/sh` o `$PREFIX/bin/sh` (Termux) que exista, y si no, `sh` por PATH.
fn default_shell() -> String {
    if cfg!(windows) {
        return std::env::var("COMSPEC").unwrap_or_else(|_| "cmd.exe".to_string());
    }
    if let Ok(shell) = std::env::var("SHELL") {
        if !shell.is_empty() && std::path::Path::new(&shell).exists() {
            return shell;
        }
    }
    let mut candidates = vec!["/bin/sh".to_string()];
    if let Ok(prefix) = std::env::var("PREFIX") {
        if !prefix.is_empty() {
            candidates.push(format!("{prefix}/bin/sh"));
        }
    }
    candidates.push("/usr/bin/sh".to_string());
    candidates
        .into_iter()
        .find(|candidate| std::path::Path::new(candidate).exists())
        .unwrap_or_else(|| "sh".to_string())
}

impl TerminalSession {
    pub fn new(rows: u16, cols: u16) -> Result<Self> {
        let size = PtySize {
            rows,
            cols,
            pixel_width: 0,
            pixel_height: 0,
        };
        let system = native_pty_system();
        let pair = system
            .openpty(size)
            .context("abriendo PTY (portable-pty)")?;
        let shell = default_shell();
        let child = pair
            .slave
            .spawn_command(CommandBuilder::new(&shell))
            .with_context(|| format!("lanzando shell {shell}"))?;
        let mut reader = pair.master.try_clone_reader()?;
        let writer = pair.master.take_writer()?;
        let (tx, rx) = mpsc::channel();
        thread::spawn(move || {
            let mut buffer = [0u8; 4096];
            loop {
                match reader.read(&mut buffer) {
                    Ok(0) => break,
                    Ok(count) => {
                        if tx.send(buffer[..count].to_vec()).is_err() {
                            break;
                        }
                    }
                    Err(error) => {
                        let _ = tx.send(format!("\r\n[pty: {error}]\r\n").into_bytes());
                        break;
                    }
                }
            }
        });
        Ok(Self {
            writer,
            reader: rx,
            child,
            master: pair.master,
            output: Vec::new(),
            rows,
            cols,
            exited: false,
        })
    }

    /// Suspende el proceso en primer plano (Ctrl+Z a la PTY: SIGTSTP).
    pub fn suspend(&mut self) -> Result<()> {
        self.writer.write_all(&[0x1a])?;
        self.writer.flush()?;
        Ok(())
    }

    /// Drena salida disponible sin bloquear el loop de la TUI.
    pub fn poll(&mut self) {
        loop {
            match self.reader.try_recv() {
                Ok(bytes) => {
                    self.output.extend_from_slice(&bytes);
                    if self.output.len() > 200_000 {
                        let split = self.output.len() - 100_000;
                        self.output.drain(..split);
                    }
                }
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => break,
            }
        }
        if let Ok(Some(status)) = self.child.try_wait() {
            self.exited = true;
            let message = format!("\r\n[proceso terminado: {status}]\r\n");
            self.output.extend_from_slice(message.as_bytes());
        }
    }

    pub fn send(&mut self, bytes: &[u8]) -> Result<()> {
        if self.exited {
            bail!("el shell terminó; abre otro con leader+t");
        }
        self.writer.write_all(bytes)?;
        self.writer.flush()?;
        Ok(())
    }

    pub fn resize(&mut self, rows: u16, cols: u16) -> Result<()> {
        if rows == self.rows && cols == self.cols {
            return Ok(());
        }
        self.rows = rows;
        self.cols = cols;
        self.master.resize(PtySize {
            rows,
            cols,
            pixel_width: 0,
            pixel_height: 0,
        })?;
        Ok(())
    }

    pub fn visible(&self, max_lines: usize) -> Vec<String> {
        let text = String::from_utf8_lossy(&self.output);
        text.lines()
            .rev()
            .take(max_lines.max(1))
            .map(str::to_string)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect()
    }

    /// Guarda el buffer de la PTY para inspección o compartir.
    pub fn export(&self, path: &str) -> Result<()> {
        std::fs::write(path, String::from_utf8_lossy(&self.output).as_bytes())
            .with_context(|| format!("exportando terminal a {path}"))
    }

    #[allow(dead_code)] // Estado expuesto para futura barra de estado del PTY.
    pub fn exited(&self) -> bool {
        self.exited
    }

    pub fn close(&mut self) {
        if !self.exited {
            let _ = self.child.kill();
        }
    }
}

impl Drop for TerminalSession {
    fn drop(&mut self) {
        self.close();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    #[cfg(unix)]
    fn abre_shell_y_recibe_salida() -> Result<()> {
        let mut terminal = TerminalSession::new(12, 40)?;
        terminal.send(b"echo hola-pty\r\n")?;
        for _ in 0..40 {
            terminal.poll();
            if terminal
                .visible(20)
                .iter()
                .any(|line| line.contains("hola-pty"))
            {
                return Ok(());
            }
            thread::sleep(Duration::from_millis(25));
        }
        bail!("no llegó la salida: {:?}", terminal.visible(20));
    }

    #[test]
    fn resize_actualiza_tamano() -> Result<()> {
        let mut terminal = TerminalSession::new(12, 40)?;
        terminal.resize(20, 80)?;
        assert_eq!((terminal.rows, terminal.cols), (20, 80));
        Ok(())
    }
}
