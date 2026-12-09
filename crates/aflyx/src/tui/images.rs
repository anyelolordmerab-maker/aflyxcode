//! Imágenes inline en la TUI: Kitty/iTerm2/Sixel con fallback halfblocks.

use anyhow::{bail, Context, Result};
use ratatui::{layout::Rect, Frame};
use ratatui_image::{picker::Picker, protocol::StatefulProtocol, StatefulImage};

pub struct ImageViewer {
    picker: Picker,
    images: Vec<(String, StatefulProtocol)>,
}

impl ImageViewer {
    /// Detecta la capability del terminal; si no responde, usa halfblocks.
    pub fn new() -> Self {
        let picker = Picker::from_query_stdio().unwrap_or_else(|_| Picker::halfblocks());
        Self {
            picker,
            images: Vec::new(),
        }
    }

    pub fn protocol(&self) -> String {
        format!("{:?}", self.picker.protocol_type())
    }

    #[allow(dead_code)] // Expuesto para la barra de estado de imágenes.
    pub fn count(&self) -> usize {
        self.images.len()
    }

    pub fn chip(index: usize) -> String {
        format!("[Image #{index}]")
    }

    pub fn load(&mut self, path: &str) -> Result<usize> {
        if path.is_empty() {
            bail!("ruta de imagen vacía");
        }
        let decoded = image::ImageReader::open(path)
            .with_context(|| format!("abriendo {path}"))?
            .decode()
            .with_context(|| format!("decodificando {path}"))?;
        let protocol = self.picker.new_resize_protocol(decoded);
        self.images.push((path.to_string(), protocol));
        Ok(self.images.len() - 1)
    }

    pub fn render(&mut self, frame: &mut Frame, index: usize, area: Rect) -> Result<()> {
        let (path, protocol) = self
            .images
            .get_mut(index)
            .ok_or_else(|| anyhow::anyhow!("imagen #{index} no encontrada"))?;
        let _ = path;
        frame.render_stateful_widget(StatefulImage::new(), area, protocol);
        if let Some(error) = protocol.last_encoding_result() {
            bail!("codificando imagen: {error:?}");
        }
        Ok(())
    }
}
