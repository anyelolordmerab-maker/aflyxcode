//! Sincronización P2P de sesiones sobre TCP (paridad funcional del
//! emparejamiento entre máquinas). No es wire-compatible con iroh: usa un
//! handshake de token y un framing JSONL simple, con límites acotados.

use anyhow::{bail, Context, Result};
use serde_json::Value;
use std::{
    io::{BufRead, BufReader, Write},
    net::{TcpListener, TcpStream},
    path::Path,
    time::Duration,
};

const MAX_LINE: usize = 8 * 1024 * 1024;

fn handshake(stream: &mut TcpStream, token: &str) -> Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(30)))?;
    stream.set_write_timeout(Some(Duration::from_secs(30)))?;
    stream.write_all(format!("AFLYX 1 {token}\n").as_bytes())?;
    stream.flush()?;
    let mut reader = BufReader::new(stream.try_clone()?);
    let mut answer = String::new();
    reader.read_line(&mut answer)?;
    let trimmed = answer.trim();
    if trimmed != "AFLYX-OK" {
        bail!("handshake P2P rechazado: {trimmed}");
    }
    Ok(())
}

/// Envía las sesiones guardadas como JSONL a un par.
pub fn push_sessions(address: &str, token: &str, sessions_dir: &Path) -> Result<usize> {
    let mut stream =
        TcpStream::connect(address).with_context(|| format!("no se pudo conectar a {address}"))?;
    handshake(&mut stream, token)?;
    let mut count = 0;
    for entry in std::fs::read_dir(sessions_dir)? {
        let entry = entry?;
        if entry.path().extension().and_then(|ext| ext.to_str()) != Some("jsonl") {
            continue;
        }
        let bytes = std::fs::read(&entry.path())?;
        if bytes.len() > MAX_LINE {
            continue;
        }
        let text = String::from_utf8_lossy(&bytes);
        for line in text.lines().filter(|line| !line.trim().is_empty()) {
            let value: Value = serde_json::from_str(line)?;
            stream.write_all(format!("{}\n", serde_json::to_string(&value)?).as_bytes())?;
            count += 1;
        }
    }
    stream.write_all(b"END\n")?;
    stream.flush()?;
    Ok(count)
}

/// Recibe sesiones de un par y las guarda en `sessions_dir`.
pub fn pull_sessions(bind: &str, token: &str, sessions_dir: &Path) -> Result<usize> {
    std::fs::create_dir_all(sessions_dir)?;
    let listener = TcpListener::bind(bind)?;
    let (mut stream, _) = listener.accept()?;
    handshake(&mut stream, token)?;
    let mut reader = BufReader::new(stream);
    let mut count = 0;
    loop {
        let mut line = String::new();
        let read = reader.read_line(&mut line)?;
        if read == 0 {
            break;
        }
        let trimmed = line.trim();
        if trimmed == "END" {
            break;
        }
        if trimmed.is_empty() || trimmed.len() > MAX_LINE {
            continue;
        }
        let value: Value = serde_json::from_str(trimmed)?;
        let id = value
            .get("id")
            .and_then(Value::as_str)
            .unwrap_or("importada");
        let safe: String = id
            .chars()
            .map(|ch| {
                if ch.is_ascii_alphanumeric() || "-_".contains(ch) {
                    ch
                } else {
                    '_'
                }
            })
            .collect();
        let mut file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(sessions_dir.join(format!("{safe}.jsonl")))?;
        writeln!(file, "{trimmed}")?;
        count += 1;
    }
    Ok(count)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn handshake_rechaza_token_incorrecto() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            stream.write_all(b"NO\n").unwrap();
        });
        let mut client = TcpStream::connect(address).unwrap();
        assert!(handshake(&mut client, "malo").is_err());
        server.join().unwrap();
    }

    #[test]
    fn sincroniza_sesiones_por_tcp() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap().to_string();
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            stream.write_all(b"AFLYX-OK\n").unwrap();
            loop {
                line.clear();
                if reader.read_line(&mut line).unwrap() == 0 || line.trim() == "END" {
                    break;
                }
            }
        });
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("s1.jsonl"),
            "{\"id\":\"s1\",\"role\":\"user\",\"content\":\"hola\"}\n",
        )
        .unwrap();
        assert_eq!(push_sessions(&address, "token", dir.path()).unwrap(), 1);
        server.join().unwrap();
    }
}
