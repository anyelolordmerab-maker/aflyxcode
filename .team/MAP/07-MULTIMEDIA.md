# 07 · Multimedia (imágenes, voz, vídeo)

## Estructura del rival

- Codex: `ratatui` + `image` + Kitty/iTerm2 + `two-face`.
- Claude: `Ctrl+V` image chip, voice dictation, desktop/web.
- Qwen: Qwen Live speech-to-speech, screen sharing, ASR configurable, `image_gen`.
- Kimi: vídeo como input de primera clase, grabaciones/pantalla.
- Aider: voz e imágenes en chat.

## Nuestro código

- `tui/images.rs`: `ratatui-image` (Kitty/iTerm2/Sixel + halfblocks), `/image`, `/images`, chips `[Image #N]`, `Esc`, primer frame de vídeo vía `ffmpeg`, OCR opcional vía `tesseract`.
- Tests: `render_imagen_en_terminal_de_prueba`, `catalogo_opencode_zen_y_upgrade_reales` (no multimedia), `sanea_escapes_antes_de_renderizar`.

## Punto exacto

- **HECHO**: imágenes inline y primer frame de vídeo con OCR local.
- **FALTA**: reproductor de frames con controles, voz (dictado/TTS), pantalla compartida, generación de imágenes por proveedor.
- **Mejora**: protocolos gráficos degradados sin bloquear la consulta del terminal (ya se hace con halfblocks).

## Test de paridad requerido

Cargar un vídeo de prueba, extraer N frames, renderizar frame actual, avanzar/retroceder, transcribir audio y enviar al proveedor configurado sin servicio propio.
