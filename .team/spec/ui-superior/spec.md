# Spec: Interfaz superior CLI/TUI/desktop/servidor (`ui-superior`)

> Estado: borrador · Dueño: usuario · Fecha: 2026-12-08

## Problema y objetivo
El usuario quiere una CLI, TUI, desktop y servidor que superen visual y funcionalmente a OpenCode, Kilo, Claude Code, Antigravity, DeepSeek Harness, Codex y VS Code, manteniendo **coste $0**, todo en Rust, portable a Linux/macOS/Windows/Termux, con soporte táctil, imágenes, voz, personalización masiva y observabilidad en vivo.

## Decisión técnica (registrada)
- **Motor**: `ratatui 0.30.2` + `crossterm` (MIT), 100 % Rust, multiplataforma. No Electron/React/Effect/OpenTUI nativo.
- **Imágenes**: `ratatui-image` (MIT) con protocolos Kitty/iTerm2/Sixel y fallback a arte ASCII cuando el terminal no los soporta; activable por feature `images`.
- **Voz**: `rodio` (MIT) como feature opcional `voice`, con entrada por `cpal`/`termux-api` y salida por dispositivo; sin servicio de pago (STT/TTS locales o del proveedor con clave del usuario).
- **Desktop**: frontend web ligero servido por el daemon/Cloudflare Pages, sin Electron; la misma API que consume la TUI.
- **Servidor**: `aflyxd` (axum + SQLite) ya existente es la fuente de verdad de estado; la TUI y el desktop son clientes.
- Licencias verificadas: MIT/Apache-2.0. Sin servicios de pago. Las crates nuevas requieren descarga única; se verifica en GitHub Actions (gratis), no en el teléfono sin autorización.

## Requisitos funcionales (EARS)
- CUANDO arranca la TUI, EL SISTEMA DEBERÁ entrar en pantalla alternativa, modo raw, capturar ratón y restaurar el terminal siempre (incluso en error/pánico controlado).
- CUANDO el usuario pulsa o toca, EL SISTEMA DEBERÁ tratar eventos táctiles como ratón con objetivos amplios (≥3 filas/≥8 columnas) y soportar scroll y gestos básicos.
- CUANDO cambia el tema, EL SISTEMA DEBERÁ aplicarlo en caliente a todos los paneles y persistirlo según la precedencia de `settings-tui`.
- CUANDO se muestra una sesión, EL SISTEMA DEBERÁ mostrar en vivo: mensajes, herramientas en ejecución, permisos pendientes, tokens/coste acumulados, subagentes y timeline navegable (`Ctrl+T`).
- CUANDO se abre un diff, EL SISTEMA DEBERÁ mostrar el visor estilo GitHub ya implementado, con vista lado a lado y navegación por hunks, dentro de un panel redimensionable.
- CUANDO el terminal soporta gráficos, EL SISTEMA DEBERÁ mostrar imágenes inline con `ratatui-image`; si no, DEBERÁ degradar a representación textual sin error.
- CUANDO se activa la voz, EL SISTEMA DEBERÁ grabar, transcribir con proveedor configurado por el usuario y reproducir respuestas, sin enviar audio a ningún servicio propio.
- CUANDO se usa la CLI, EL SISTEMA DEBERÁ compartir temas, keybinds y catálogo con la TUI; `--json` para integración con desktop y scripts.
- CUANDO corre el servidor, EL SISTEMA DEBERÁ exponer el mismo estado a TUI, web y extensiones, con autenticación local existente.

## Superficies a construir
1. CLI: comandos settings/new/port/reverse/diff + sesión/ask/workflows existentes, salida `--json`.
2. TUI: layout por paneles (sesión, código/diff, herramientas,métricas), command palette `Ctrl+P`, timeline `Ctrl+T`, permisos `a/r/d`, ratón/táctil, temas en caliente.
3. Desktop/web: UI ligera sobre la API (`aflyxd`), servida desde Cloudflare Pages; sin Electron.
4. Servidor: contrato de API, eventos SSE y licencias (ya parcialmente implementado).

## Fuera de alcance
- Llamadas de voz a proveedores sin clave del usuario; grabación sin consentimiento explícito.
- Reescribir el daemon; se reutiliza `server.rs`, `store.rs` y `providers.rs`.
- Copiar vendors lock-in de OpenCode (Zen como backend propio, `/zen/go/v1/usage`).

## Criterios de aceptación
- [ ] La TUI arranca y se cierra limpio en Linux x86_64/aarch64, macOS, Windows y Termux.
- [ ] Ratón/táctil, temas y keybinds configurables funcionan y tienen tests.
- [ ] Panel de sesión muestra métricas y timeline en vivo desde `/v1/events`.
- [ ] Diff integrado, imágenes con fallback y voz opcional funcionan.
- [ ] La misma sesión es visible desde CLI, TUI y desktop.
- [ ] Sin servicios de pago en el stack; licencias MIT/Apache documentadas.

## Riesgos
- `ratatui-image` puede arrastrar dependencias nativas (libpng/sixel): verificar en CI antes de activar la feature.
- `rodio`/`cpal` en Termux requiere OpenSLES/AAudio: feature opcional con fallback a `termux-api`.
- Ratatui no dibuja imágenes por sí solo: se usa `ratatui-image` y degradación.
