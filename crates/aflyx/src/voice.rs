//! Dictado en vivo con el grabador del sistema (Termux:API).
//!
//! Graba unos segundos a un WAV temporal con
//! `termux-microphone-record -f <ruta> -l <segundos>` y lo deja listo para
//! enviar al endpoint de transcripción del daemon. Si el grabador no está,
//! devuelve un error accionable en vez de fingir una transcripción.

use std::{
    path::PathBuf,
    process::Command,
    time::{Duration, Instant},
};

/// Graba `seconds` de micrófono y devuelve la ruta del WAV resultante.
pub fn record_live(seconds: u32) -> Result<PathBuf, String> {
    let path = std::env::temp_dir().join(format!("aflyx-dictado-{}.wav", std::process::id()));
    let _ = std::fs::remove_file(&path);
    let path_arg = path
        .to_str()
        .ok_or_else(|| "ruta temporal no válida para el grabador".to_string())?
        .to_string();
    let status = Command::new("termux-microphone-record")
        .args(["-f", &path_arg, "-l", &seconds.to_string()])
        .status()
        .map_err(|error| {
            format!(
                "no se pudo iniciar la grabación ({error}); instala Termux:API (pkg install termux-api)"
            )
        })?;
    if !status.success() {
        return Err(format!(
            "termux-microphone-record terminó con {status}; revisa el permiso de micrófono de Termux:API"
        ));
    }
    // El comando puede volver antes de que la grabación se complete con el
    // límite dado: espera a que el tamaño del archivo se estabilice.
    let deadline = Instant::now() + Duration::from_secs(seconds as u64 + 15);
    let mut last_size: Option<u64> = None;
    let mut stable = 0;
    while Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(300));
        if let Ok(meta) = std::fs::metadata(&path) {
            let size = meta.len();
            if size > 44 && last_size == Some(size) {
                stable += 1;
                if stable >= 2 {
                    return Ok(path);
                }
            } else {
                stable = 0;
            }
            last_size = Some(size);
        }
    }
    match std::fs::metadata(&path) {
        Ok(meta) if meta.len() > 44 => Ok(path),
        _ => Err(
            "la grabación no produjo audio; revisa el permiso de micrófono de Termux:API"
                .to_string(),
        ),
    }
}

/// Codificación base64 estándar para enviar el audio al daemon.
pub fn base64_encode(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let first = chunk[0] as u32;
        let second = *chunk.get(1).unwrap_or(&0) as u32;
        let third = *chunk.get(2).unwrap_or(&0) as u32;
        let triple = (first << 16) | (second << 8) | third;
        out.push(ALPHABET[(triple >> 18) as usize & 63] as char);
        out.push(ALPHABET[(triple >> 12) as usize & 63] as char);
        out.push(if chunk.len() > 1 {
            ALPHABET[(triple >> 6) as usize & 63] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            ALPHABET[triple as usize & 63] as char
        } else {
            '='
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_sigue_los_vectores_conocidos() {
        assert_eq!(base64_encode(b""), "");
        assert_eq!(base64_encode(b"f"), "Zg==");
        assert_eq!(base64_encode(b"fo"), "Zm8=");
        assert_eq!(base64_encode(b"foo"), "Zm9v");
        assert_eq!(base64_encode(b"hello"), "aGVsbG8=");
    }
}
