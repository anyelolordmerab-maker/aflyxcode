# Plan técnico: parity-100

> Basado en: `.team/spec/parity-100/spec.md` (aprobada 2026-12-14)

## Enfoque

Cerrar la brecha con una **tabla única de acciones** (nombre, teclas por defecto, descripción) generada desde la tabla real de 250 keybinds del rival y empaquetada en el binario; `default_binding`, el diálogo de keybinds y la paleta leen de esa tabla. Sobre ella se añade un despachador `execute_action(name)` que reutiliza los helpers existentes (`start_pair`, `open`, `phases.*`, `terminals`, `diff*`) y añade los que faltan. Después se amplía el diferencial de API a las 195 operaciones y se implementan las piezas multimodales con degradación explícita. Se descarta mover toda la TUI a módulos nuevos en esta iteración: el riesgo de un refactor masivo sin compilación local supera el beneficio; se hace crecer `tui.rs` con secciones y tests.

## Stack y versiones

- Rust 2021 (toolchain del repo), ratatui/crossterm actuales del `Cargo.lock`.
- `notify 8` (ya en caché), `reqwest`, `serde`, `tokio`, `rusqlite` — sin dependencias nuevas salvo las imprescindibles.
- QR: implementación propia (matriz + Reed-Solomon) en `crates/aflyx/src/qr.rs`, sin crate externa.
- Audio: `termux-microphone-record` si existe; si no, error accionable con el comando exacto a instalar.

## Arquitectura

- `crates/aflyx/src/keymap.rs` (nuevo): `ActionSpec { name, keys, description }`, `ACTIONS` (250, generadas y verificadas por test), `parse_key`, `default_binding`, `matches_binding`, `leader_char`. `tui.rs` reexporta/usa.
- `crates/aflyx/src/tui.rs`: `execute_action(&mut App, &str)` con un `match` por familia; el loop de teclado llama primero a `matches_binding` de las acciones con tecla y luego a la lógica existente. El diálogo `ListKind::Keybinds` enumera `ACTIONS`.
- `crates/aflyx/src/qr.rs` (nuevo): codificador QR byte-mode versión 1–10, corrección M, render ANSI/bloques para terminal; test con vector conocido (p. ej. «HELLO WORLD»).
- `crates/aflyx/src/voice.rs`: captura con `termux-microphone-record -f … -l …`, espera, transcribe con el backend ASR ya existente.
- `crates/aflyx/src/media.rs`: `open_external(path)` con `termux-open`/`xdg-open`; usado por la mención de vídeo.
- `crates/aflyx/src/pairing.rs`: servidor TCP de sincronización (handshake con token de pairing, framing JSONL de sesiones) además del HTTP actual.
- `tests/differential_api.rs` (nuevo o ampliación de `differential_real.rs`): recorre las 195 operaciones contra ambos servidores cuando el rival está disponible.

## Modelo de datos

- Sin migraciones nuevas: keybinds ya viven en `aflyx.toml`; la tabla de acciones es estática.
- Datos de pairing P2P: token efímero en memoria + archivo de sesión JSONL (formato existente).

## Contratos de API

- Sin cambios incompatibles. Se añade `POST /api/ext/telemetry/flush` (ya implementado) y se documenta en `.team/`.
- Diferencial: para cada operación del contrato, `(status_class, top_level_keys, item_keys)` debe coincidir con el rival o registrarse como «sin equivalente».

## Hitos

1. **M0 — Catálogo y despacho de las 250 acciones.** `keymap.rs`, tabla generada, `default_binding` desde tabla, diálogo con 250 filas, test de cobertura. Sin tocar aún las superficies nuevas.
2. **M1 — Acciones ausentes con efecto real.** Las 80 acciones: diff/theme/pane/messages/session/prompt/terminal/model/usage/provider/plugins/speed/variant/agent/help/docs/status/debug/console/scrap/toggles.
3. **M2 — Diferencial de API 195 operaciones.** Script/test que compara estado y forma contra el `serve` del rival; corrección de discrepancias.
4. **M3 — Multimodal y pairing.** QR propio, dictado en vivo, apertura de vídeo, P2P TCP.
5. **M4 — Convergencia.** Compuertas debugger + security-auditor, mapa maestro actualizado, CI verde.

## Riesgos y mitigaciones

- `tui.rs` es enorme y un `match` mal insertado rompe el arranque → cambios por familias, `rustfmt` local y tests unitarios de cada helper; CI es la compilación real.
- 250 acciones con bindings multi-tecla (`gg`, `ctrl+x …`) → parser que acepta listas separadas por coma y la primera tecla válida; test de parseo de la tabla completa.
- QR propio con bugs → vectores de prueba conocidos y comparación con una implementación de referencia en Python durante el desarrollo (sólo como oráculo, no en runtime).
- P2P sin iroh → protocolo propio documentado; se declara paridad funcional, no wire-level.
- CI lento por una tanda grande → un push por hito acumulado, seguimiento en background.

## Impacto en la constitución

Ninguno. Se respeta BYOK, sin telemetría de producto, sin secretos en logs y con errores tipados. La paridad P2P se declara funcional para no afirmar compatibilidad wire-level inexistente.
