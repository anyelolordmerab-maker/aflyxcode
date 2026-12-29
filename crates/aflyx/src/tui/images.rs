//! Imágenes inline en la TUI: Kitty/iTerm2/Sixel con fallback halfblocks.

use anyhow::{bail, Context, Result};
use ratatui::{layout::Rect, Frame};
use ratatui_image::{picker::Picker, protocol::StatefulProtocol, StatefulImage};

pub struct ImageViewer {
    picker: Picker,
    images: Vec<(String, StatefulProtocol)>,
}

impl ImageViewer {
    /// Vacía las imágenes adjuntas (contexto del editor).
    pub fn clear(&mut self) {
        self.images.clear();
    }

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

    pub fn list(&self) -> Vec<String> {
        self.images
            .iter()
            .enumerate()
            .map(|(index, (path, _))| format!("#{index} {path}"))
            .collect()
    }

    pub fn load(&mut self, path: &str) -> Result<usize> {
        if path.is_empty() {
            bail!("ruta de imagen vacía");
        }
        if path.to_ascii_lowercase().ends_with(".mp4")
            || path.to_ascii_lowercase().ends_with(".webm")
            || path.to_ascii_lowercase().ends_with(".mov")
        {
            return self.load_video_frame(path);
        }
        let decoded = image::ImageReader::open(path)
            .with_context(|| format!("abriendo {path}"))?
            .decode()
            .with_context(|| format!("decodificando {path}"))?;
        let protocol = self.picker.new_resize_protocol(decoded);
        self.images.push((path.to_string(), protocol));
        Ok(self.images.len() - 1)
    }

    /// Extrae el primer fotograma de un vídeo con ffmpeg (si está disponible)
    /// y aplica OCR local opcional con tesseract. Sin servicios externos.
    pub fn load_video_frame(&mut self, path: &str) -> Result<usize> {
        let png = std::env::temp_dir().join(format!("aflyx-frame-{}.png", std::process::id()));
        let _ = std::fs::remove_file(&png);
        let status = std::process::Command::new("ffmpeg")
            .args(["-y", "-loglevel", "error", "-i", path, "-frames:v", "1"])
            .arg(&png)
            .status();
        match status {
            Ok(status) if status.success() => {}
            Ok(_) => bail!("ffmpeg no pudo extraer el primer fotograma de {path}"),
            Err(error) => bail!("ffmpeg no está disponible ({error}); instálalo para vídeo"),
        }
        let decoded = image::ImageReader::open(&png)
            .with_context(|| format!("abriendo fotograma de {path}"))?
            .decode()
            .with_context(|| format!("decodificando fotograma de {path}"))?;
        let protocol = self.picker.new_resize_protocol(decoded);
        self.images
            .push((format!("{path} (fotograma 0)"), protocol));
        Ok(self.images.len() - 1)
    }

    /// OCR local opcional sobre la imagen indicada.
    pub fn ocr(&self, index: usize) -> Option<String> {
        let (path, _) = self.images.get(index)?;
        let output = std::process::Command::new("tesseract")
            .arg(path)
            .arg("stdout")
            .output()
            .ok()?;
        if !output.status.success() {
            return None;
        }
        let text = String::from_utf8_lossy(&output.stdout).trim().to_string();
        (!text.is_empty()).then_some(text)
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
