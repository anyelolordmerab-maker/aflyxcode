# Tareas: competitive-platform

> Fuente de verdad del estado; marcar solo con gates aprobados.

## M0 — Multiplataforma
- [ ] T1 (backend): workflow `.github/workflows/release.yml` con matrix Linux x86_64/aarch64, macOS x86_64/aarch64, Windows x86_64 y job Android/Termux — aceptación: release de prueba con 6 artefactos + SHA.
- [ ] T2 (orquestador): verificar artefactos reales con `gh release view` y `gh api`.
- [ ] T3 (debugger): revisión del workflow (secretos, fail-closed, sin artefactos falsos).

## M1 — Plantillas
- [ ] T4 (general): `tools/templates.rs` + 5 plantillas embebidas + `aflyx new` — aceptación: `cargo test` del proyecto generado.
- [ ] T5 (security-auditor): revisar que las plantillas no incluyan secretos ni dependencias inseguras.

## M2 — Port y reverse
- [ ] T6 (backend): `tools/port.rs` envolviendo `rust-anything analyze/profile` con manejo de ausencia y `--json`.
- [ ] T7 (general): `tools/reverse.rs` con análisis nativo de cabeceras/símbolos sin crates nuevas.
- [ ] T8 (debugger): code review de M2.

## M3 — Visor de diffs
- [ ] T9 (frontend o general): `tools/diffview.rs` con colores, hunks y vista lado a lado.
- [ ] T10 (designer, modo degradado sin impeccable): validar legibilidad/contraste ANSI.
- [ ] T11 (debugger): code review de M3.

## Reglas
- Context7 antes de escribir código con librerías/CI Actions (versiones reales).
- `cargo fmt`, `cargo test --all-targets --offline`, `cargo clippy --all-targets --offline` en verde por tarea.
- Nada se descarga al teléfono sin permiso; builds van a GitHub.
