//! Generación de códigos QR para el URL de emparejamiento, usando el mismo
//! estándar ISO/IEC 18004 que los clientes móviles pueden escanear.

/// Renderiza `payload` como un QR en texto, listo para imprimir en la TUI.
pub fn render(payload: &str) -> Result<String, String> {
    let code = qrcode::QrCode::new(payload.as_bytes())
        .map_err(|error| format!("no se pudo codificar el QR: {error}"))?;
    Ok(code
        .render::<char>()
        .quiet_zone(false)
        .module_dimensions(2, 1)
        .build())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn qr_de_url_es_real_y_cambia_con_el_contenido() {
        let first = render("http://127.0.0.1:8787/pair?code=abc123").unwrap();
        let second = render("http://127.0.0.1:8787/pair?code=xyz789").unwrap();
        assert!(first.lines().count() >= 10, "{}", first.lines().count());
        assert!(!first.trim().is_empty());
        assert_ne!(first, second);
    }
}
