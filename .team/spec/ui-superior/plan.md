# Plan técnico: ui-superior

> Basado en `.team/spec/ui-superior/spec.md` y `.team/spec/settings-tui/plan.md`.

## Enfoque por fases (cada fase con gates)

### F0 — Settings y temas (bloque actual)
Reutilizar `config.rs`; `settings.toml` por capas; temas JSON `defs`/`theme`; keybinds; agentes/comandos Markdown. Sin librerías nuevas. Ver spec `settings-tui`.

### F1 — Fundamento TUI (Ratatui)
- Añadir `ratatui = 0.30.2` y `crossterm` (Context7 verificado 2026-12-08). Ambas MIT, ~40 crates transitivas; **descarga única** a verificar en GitHub Actions, no en el teléfono sin permiso.
- Módulo `tui/mod.rs` con patrón MVC: `App` (estado), `render` (widgets), `input` (eventos), `theme` (paleta), `keymap` (acciones), `panels` (layout).
- Ciclo: `enable_raw_mode` → `EnterAlternateScreen` → `EnableMouseCapture` → `terminal.draw` → `event::poll(Duration)` → despacho; restaurar en `Drop` (incluso en error).
- Layout: barra superior (modelo/proveedor/coste), panel de sesión, panel de código/diff, panel de herramientas, barra de estado; `Constraint` redimensionables y mínimos.
- Tests: render con `TestBackend` (golden ANSI), parser de keybinds, precedencia de temas, restauración del terminal.

### F2 — Observabilidad y código
- Conectar `/v1/events` y `/v1/status` del daemon a la TUI; timeline con `Ctrl+T`; métricas de tokens/coste del store; diálogo de permisos `a/r/d`.
- Integrar `tools/diffview.rs` en el panel de código; resaltado de sintaxis propio para Rust/TOML/JSON/Markdown (sin tree-sitter completo).
- Explorador de archivos con `glob`/`grep` existentes.

### F3 — Multimedia (features opcionales)
- `images`: `ratatui-image` (Kitty/iTerm2/Sixel, fallback ASCII). Feature flag por si el terminal no soporta protocolos.
- `voice`: `rodio` + captura; STT/TTS del proveedor configurado por el usuario (BYOK), nunca servicio propio. En Android fallback `termux-api` vía comando.
- Táctil: mapear eventos `MouseEvent` a acciones con áreas grandes; scroll por rueda; trabajo específico en Termux.

### F4 — Desktop y servidor
- Web UI ligera (HTML/CSS/JS propio, CSP endurecida) servida por `aflyxd`/Cloudflare Pages; consume la misma API con token local.
- Extensión VS Code existente comparte settings y catálogo.

## Matriz de plataformas
| Plataforma | Motor | Verificación |
|---|---|---|
| Linux x86_64/aarch64 | Ratatui + crossterm | GitHub Actions + `cargo test` |
| macOS x86_64/aarch64 | Ratatui + crossterm | GitHub Actions (`macos-15-intel`/`macos-15`) |
| Windows x86_64 | Ratatui + crossterm (con PTY/conpty si se necesita) | GitHub Actions `windows-latest` |
| Termux aarch64 | Ratatui + crossterm sin dependencias nativas nuevas | Colab + qemu bionic, artefacto `.tar.zst` |

## Reglas
- Nada de Electron, React, Effect, OpenTUI nativo ni servicios de pago.
- Features multimedia detrás de flags: la build base sigue siendo un binario pequeño y portable.
- Antes de añadir cualquier crate: Context7 + licencia MIT/Apache + anunciar descarga al usuario.
- Compuertas: debugger + security-auditor + designer (modo degradado) por fase.
