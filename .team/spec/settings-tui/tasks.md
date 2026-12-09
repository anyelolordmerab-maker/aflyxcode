# Tareas: settings-tui

> Fuente de verdad del estado. Marcar checkbox solo con compuertas aprobadas.

## M0 — Settings y temas
- [ ] T1 (general): esquema `Settings` en `config.rs` + `settings.rs` con `show/set/theme`, escritura atómica y secretos redactados — archivos: `crates/aflyx/src/config.rs`, `settings.rs`, `aflyx_main.rs` — aceptación: comandos funcionan y tests cubren inválidos y redacción.
- [ ] T2 (general): 4 temas ANSI con contraste AA y render de tabla en la CLI — archivos: `theme.rs`, `settings.rs` — aceptación: `aflyx settings theme` cambia la salida y persiste; test de selección.
- [ ] T3 (debugger): code review de T1–T2 — veredicto: APROBADO.
- [ ] T4 (security-auditor): revisión de permisos de `settings.toml` y redacción de secretos — veredicto: APTO o APTO CON OBSERVACIONES.

## M1 — Catálogo de proveedores/modelos
- [ ] T5 (general): `catalog.rs` + `catalog.toml` con nombres reales de proveedor/modelo, contexto, precio, `source` — aceptación: `aflyx settings models` lista datos sin invención; tests.
- [ ] T6 (general): opcional `/v1/models` con caché y degradación sin red — aceptación: sin clave funciona la caché; test.
- [ ] T7 (debugger + security-auditor): compuertas de M1.

## M1b — Capas, temas JSON y Markdown (patrón OpenCode v2)
- [ ] T5b (general): resolvedor por capas (bundled/global/proyecto/flag/env) con `settings show --sources` — aceptación: tests de precedencia y fuente mostrada.
- [ ] T5c (general): temas JSON con `defs`/`theme`, descubrimiento global y de proyecto y aplicación en caliente — aceptación: test de validación y fallback.
- [ ] T5d (general): keybinds configurables y descubrimiento de `agents/*.md`/`commands/*.md` con frontmatter y `$ARGUMENTS` — aceptación: test de parser y precedencia.
- [ ] T5e (debugger + security-auditor): compuertas de M1b.

## M2 — Cuotas y upgrade de proveedor
- [ ] T8 (general): normalizar 429/plan agotado → `PlanLimit { provider, plan, upgrade_url }` con datos configurables y flag `region_supported` — aceptación: mensaje de upgrade y bloqueo en región no soportada; tests.
- [ ] T9 (debugger + security-auditor): compuertas de M2.
- [ ] T10 (orquestador): verificar criterios de aceptación de la spec contra código real y cerrar spec.

## Reglas
- Una tarea = un briefing acotado; dependencias en serie, independientes en paralelo.
- Ninguna tarea de código se cierra sin debugger + security-auditor en verde.
- Si la realidad contradice la spec, actualizar spec/plan primero.
