# Tareas: parity-100

> Fuente de verdad del estado. Actualiza el checkbox al cerrar cada tarea con sus compuertas de calidad aprobadas.
> Regla operativa: CI en GitHub Actions; un push por tanda acumulada; seguimiento en background.

## M0 — Catálogo y despacho de las 250 acciones

- [ ] T1 (developer): crear `crates/aflyx/src/keymap.rs` con `ActionSpec`, `ACTIONS` (250 filas desde `/data/data/com.termux/files/usr/tmp/opencode/keybinds.txt` embebido en `crates/aflyx/src/keymap_table.rs`), `parse_key`, `default_binding`, `matches_binding`, `leader_char`. — archivos: `crates/aflyx/src/keymap.rs`, `crates/aflyx/src/keymap_table.rs`, `crates/aflyx/src/main.rs`/`aflyx_main.rs`. — aceptación: test `catalogo_tiene_las_250_acciones` y `cada_binding_por_defecto_parsea`.
- [ ] T2 (developer): hacer que `tui.rs` use `keymap::default_binding`/`matches_binding` y que `ListKind::Keybinds` enumere `ACTIONS` (250 filas) con su binding efectivo. — archivos: `crates/aflyx/src/tui.rs`. — aceptación: test del diálogo con 250 filas y `settings set` preparado.
- [ ] T3 (developer): `execute_action(app, name)` con cobertura de las 250 (las que ya tienen helper lo reutilizan; el resto error accionable). — archivos: `crates/aflyx/src/tui.rs`. — aceptación: test que itera `ACTIONS` y comprueba que cada nombre tiene rama (o error explícito).
- [ ] T4 (debugger): revisión `code-review` de T1–T3 — veredicto requerido: APROBADO.
- [ ] T5 (security-auditor): revisión `security-audit` de T1–T3 — veredicto requerido: APTO o APTO CON OBSERVACIONES.

## M1 — Acciones ausentes con efecto real

- [ ] T6 (developer): diff (`diff.open/first/expand/expand_all/collapse/switch_focus`).
- [ ] T7 (developer): tema (`theme.switch/switch_mode/mode.lock`) y `app.toggle.*`.
- [ ] T8 (developer): paneles y terminal (`pane.focus.*`, `terminal.close`, `terminal.title.toggle`, `session.toggle.scrollbar`).
- [ ] T9 (developer): sesión (`session.copy`, `copy.id`, `find`, `unshare`, `aside`, `cd`, `queued_prompts`, `tab.history.back`, `tab.close`, `quick_switch.*`, `tab.select.*`, `message.*`, `redo`, `toggle.thinking`, `toggle.exploration_grouping`, `verbosity.cycle`).
- [ ] T10 (developer): prompt/input (`prompt.queue/editor/editor_context.clear/stash.pop/stash.list`, `input.buffer.home/end`).
- [ ] T11 (developer): modelo/agente/variante/velocidad/uso/proveedor/plugins y `help/docs/status/debug/console/scrap/service.restart/location.reload/server.pair`.
- [ ] T12 (debugger): revisión `code-review` de T6–T11 — veredicto requerido: APROBADO.
- [ ] T13 (security-auditor): revisión `security-audit` de T6–T11 — veredicto requerido: APTO.

## M2 — Diferencial de API 195 operaciones

- [ ] T14 (backend): test diferencial que recorre las 195 operaciones contra el `serve` del rival y compara `(status_class, keys)`; omite con mensaje si falta el binario. — archivos: `tests/differential_api.rs`.
- [ ] T15 (backend): corregir discrepancias encontradas (forma de payload, códigos). — archivos: `crates/aflyx/src/server.rs`, `api_contract.rs`, `ext_compat.rs`.
- [ ] T16 (debugger + security-auditor): revisión de T14–T15.

## M3 — Multimodal y pairing

- [ ] T17 (developer): `qr.rs` con codificador propio + render en terminal; pairing muestra QR. — aceptación: test con vector conocido.
- [ ] T18 (developer): `voice.rs` dictado en vivo vía `termux-microphone-record` con degradación explícita; `/voice` lo usa.
- [ ] T19 (developer): `media.rs` apertura externa de vídeo (`termux-open`/`xdg-open`).
- [ ] T20 (backend): `pairing.rs` P2P TCP con handshake y sync de sesiones JSONL; documentar que no es wire-compatible con iroh.
- [ ] T21 (debugger + security-auditor): revisión de T17–T20.

## M4 — Convergencia

- [ ] T22 (developer): actualizar `.team/MASTER-PARITY.md`, `.team/TUI-CLI-REMAINING-GAP-MAP.md` y `.team/TUI-CLI-FULL-INVENTORY.md` con el estado real.
- [ ] T23 (orquestador): CI verde (`fmt`, `test`, `clippy`) en el commit final y reporte de PTY, tamaño de binario, tabla de paridad y mejoras.
