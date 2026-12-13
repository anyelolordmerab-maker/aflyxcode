//! Animaciones y micro-interacciones de la TUI (equivalentes Rust de los
//! componentes del rival): fade-in, shimmer, logo, carga, reconexión,
//! reintentos, toasts y barras de estado. Funciones puras y testeables.

use ratatui::{
    style::{Color, Modifier, Style},
    text::{Line, Span},
};

/// Brillo (0..=1) de un carácter en un fade-in: cada carácter retrasa 30 ms
/// y tarda 300 ms en aparecer por completo.
pub fn fade_brightness(elapsed_ms: u64, index: usize) -> f32 {
    let start = (index as u64) * 30;
    let x = elapsed_ms.saturating_sub(start) as f32 / 300.0;
    x.clamp(0.0, 1.0)
}

pub fn fade_spans(text: &str, elapsed_ms: u64, fg: Color) -> Vec<Span<'static>> {
    text.chars()
        .enumerate()
        .map(|(index, ch)| {
            let b = fade_brightness(elapsed_ms, index);
            let dim = |c: &str| Span::styled(c.to_string(), Style::new().fg(Color::DarkGray));
            if b < 0.34 {
                dim(&ch.to_string())
            } else if b < 0.7 {
                Span::styled(ch.to_string(), Style::new().fg(Color::Gray))
            } else {
                Span::styled(ch.to_string(), Style::new().fg(fg))
            }
        })
        .collect()
}

/// Índices iluminados por el brillo deslizante en un marco dado.
pub fn shimmer_window(len: usize, frame: u64) -> Vec<bool> {
    if len == 0 {
        return Vec::new();
    }
    let center = ((frame / 2) as usize) % len;
    (0..len).map(|index| index.abs_diff(center) <= 1).collect()
}

pub fn shimmer_spans(text: &str, frame: u64, accent: Color, base: Color) -> Vec<Span<'static>> {
    let flags = shimmer_window(text.chars().count(), frame);
    text.chars()
        .zip(flags)
        .map(|(ch, hot)| {
            Span::styled(
                ch.to_string(),
                if hot {
                    Style::new().fg(accent).add_modifier(Modifier::BOLD)
                } else {
                    Style::new().fg(base)
                },
            )
        })
        .collect()
}

pub fn shimmer_line(text: &str, frame: u64, accent: Color, base: Color) -> Line<'static> {
    Line::from(shimmer_spans(text, frame, accent, base))
}

const LOGO: &[&str] = &[
    " █████╗ ███████╗██╗  ██╗██╗   ██╗██╗  ██╗",
    "██╔══██╗██╔════╝╚██╗██╔╝╚██╗██╔╝",
    "███████║█████╗   ╚███╔╝  ╚███╔╝ ",
    "██╔══██║██╔══╝   ██╔██╗  ██╔██╗ ",
    "██║  ██║██║      ██╔╝ ██╗██╔╝ ██╗",
    "╚═╝  ╚═╝╚═╝      ╚═╝  ╚═╝╚═╝  ╚═╝",
];

/// Líneas del logo visibles en un marco (revelado por filas).
pub fn logo_lines(frame: u64) -> Vec<&'static str> {
    let rows = ((frame / 2) as usize).min(LOGO.len());
    LOGO.iter().take(rows).copied().collect()
}

/// Barra de progreso de arranque: ancha, monótona, con porcentaje.
pub fn startup_lines(frame: u64, done: usize, total: usize) -> Vec<String> {
    let total = total.max(1);
    let filled = (done * 24) / total;
    let bar: String = (0..24)
        .map(|i| {
            if i < filled {
                '█'
            } else if i == filled {
                '▓'
            } else {
                '░'
            }
        })
        .collect();
    let pulse = frame % 3;
    vec![
        format!("cargando AflyxCode {}", ".".repeat((pulse + 1) as usize)),
        format!("[{bar}] {}%", (done * 100) / total),
    ]
}

pub fn reconnecting_line(status: &str) -> Option<String> {
    if status.is_empty() || status == "ok" {
        None
    } else {
        Some(format!("reconectando con el daemon… ({status})"))
    }
}

pub fn retry_line(provider: &str, attempt: u32, max_attempts: u32, delay_ms: u64) -> String {
    format!("reintentando {provider} (intento {attempt}/{max_attempts}) en {delay_ms} ms")
}

pub fn theme_error_toast(error: &str) -> String {
    format!("no se pudo aplicar el tema: {error}")
}

pub fn devtools_bar(tokens: &str, cost: &str, events: usize) -> String {
    format!("tokens {tokens} · coste {cost} · eventos {events}")
}

pub fn migration_lines(from: &str, to: &str) -> Vec<String> {
    vec![
        format!("migrando datos de {from} a {to}…"),
        "se conservan sesiones y configuración".to_string(),
    ]
}

pub fn upsell_lines() -> Vec<String> {
    vec![
        "AflyxCode Pro".to_string(),
        "tools nativas en Rust, sandbox y auditoría de skills".to_string(),
        "sin telemetría · BYOK · offline cuando quieras".to_string(),
    ]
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
    fn fade_es_monotono_y_acotado() {
        let mut seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .subsec_nanos() as u64;
        for _ in 0..50 {
            let index = (rng(&mut seed) % 40) as usize;
            let mut prev = 0.0f32;
            for elapsed in (0..=1200u64).step_by(37) {
                let b = fade_brightness(elapsed, index);
                assert!((0.0..=1.0).contains(&b));
                assert!(b >= prev - f32::EPSILON, "seed caso: brillo decrece");
                prev = b;
            }
            assert_eq!(fade_brightness(0, 0), 0.0);
            assert_eq!(fade_brightness(10_000, index), 1.0);
        }
    }

    #[test]
    fn shimmer_mueve_la_ventana() {
        let a = shimmer_window(10, 0);
        let b = shimmer_window(10, 6);
        assert_ne!(a, b);
        assert_eq!(shimmer_window(0, 5).len(), 0);
        for frame in 0..40u64 {
            let flags = shimmer_window(7, frame);
            assert_eq!(flags.len(), 7);
            assert!(flags.iter().any(|f| *f));
        }
        let spans = shimmer_spans("hola", 3, Color::Cyan, Color::Gray);
        assert_eq!(spans.len(), 4);
    }

    #[test]
    fn logo_y_carga_revelan_con_el_tiempo() {
        assert!(logo_lines(0).is_empty());
        assert!(logo_lines(100).len() <= 6);
        assert!(logo_lines(100).len() > logo_lines(2).len());
        let start = startup_lines(0, 0, 4);
        let end = startup_lines(0, 4, 4);
        assert!(start[1].contains("0%"));
        assert!(end[1].contains("100%"));
        assert!(!start[1].contains("██"));
        assert!(end[1].contains("██"));
        let mid = startup_lines(1, 2, 4);
        assert!(mid[1].contains("50%"));
        assert!(startup_lines(0, 0, 0)[1].contains("0%"));
    }

    #[test]
    fn indicadores_de_estado_son_explicitos() {
        assert!(reconnecting_line("ok").is_none());
        assert!(reconnecting_line("").is_none());
        assert_eq!(
            reconnecting_line("timeout").as_deref(),
            Some("reconectando con el daemon… (timeout)")
        );
        let retry = retry_line("deepseek", 2, 5, 800);
        assert!(retry.contains("deepseek") && retry.contains("2/5") && retry.contains("800"));
        assert!(theme_error_toast("tema inexistente").contains("tema inexistente"));
        assert!(devtools_bar("1.2k", "0.01", 42).contains("42"));
        assert!(migration_lines("v1", "v2")[0].contains("v1"));
        assert!(upsell_lines().join(" ").contains("AflyxCode"));
    }
}
