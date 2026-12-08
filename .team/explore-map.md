# Mapa técnico AflyxCode v0.11 (`aflyx-v4`)

> Generado por el subagente `explore` (2026-12-08). Proyecto: ~/aflyxcode-v4/aflyx-v4.

## Resumen

1. Un solo crate `aflyx` v0.11.0 (edition 2021), sin `lib.rs`: dos bins, `aflyxd` (`main.rs`) y `aflyx` (`aflyx_main.rs`); 23 archivos `.rs`, 6.115 líneas.
2. El centro es `server.rs` (1.280 líneas: API Axum, auth/scopes, scheduler, shutdown); le siguen `store.rs` (933, SQLite WAL) y `local_automation.rs` (805, workflows sandbox).
3. Módulos medianos: `cli` 372, `config` 333, `mcp_client` 276, `extensions` 228, `providers` 224, `mcp` 202, `tool_registry` 186, `workspace` 180, `context_engine` 168, `router` 150.
4. Pequeños: `memory` 126, `client` 120, `main` 88, `policy` 84, `orchestrator` 80, `models` 56, `acp` 24, `error` 23, `aflyx_main` 6.
5. Tests: 28 unitarios inline; más cobertura en `local_automation` (7) y `tool_registry` (4); cero en `server`, `router`, `providers`, `orchestrator`, `automation`, `mcp` y `config`.
6. No hay tests de integración ni directorio `tests/`.
7. Integraciones fuera del build Cargo: extensión VS Code (TS), boot de Termux/Android y Worker de Cloudflare.
8. Marcadores: 0 TODO, 0 FIXME, 0 `unimplemented!`, 0 `todo!`, 0 `panic!`; 0 `.unwrap()` en producción (59 en tests).
9. Riesgo principal: `server.rs` sin tests y monolítico; `store.rs` con un solo `Mutex<Connection>` y SQLite síncrono dentro de handlers async.
10. Otros riesgos: único `unsafe { libc::kill }` en `local_automation.rs:502`; `tool_registry` con `#![allow(dead_code)]` pendiente de cablear; drift del README sobre `file_changed`.
11. Prioridad de validación: API HTTP/auth/scopes, store, scheduler, router/proveedores y pool MCP.
12. Configuración ya validada en carga: bind loopback, token ≥32, workspace absoluto existente, HTTPS para MCP/proveedores, presupuesto y pricing.

## 1. Crate y binarios

- Crate único `aflyx` v0.11.0, edition 2021 (`Cargo.toml`).
- `[[bin]] aflyxd` → `crates/aflyx/src/main.rs` (88 líneas): entrypoint del daemon; subcomandos `serve`, `doctor`, `mcp`, `acp-probe`.
- `[[bin]] aflyx` → `crates/aflyx/src/aflyx_main.rs` (6 líneas): CLI cliente; declara `mod cli` y `mod client`, delega en `cli::run()`.
- Sin target `lib`; los 19 módulos del daemon se declaran en `main.rs`.

## 2. Módulos de `crates/aflyx/src`

| Módulo | Líneas | Responsabilidad | Dependencias internas |
|---|---:|---|---|
| `acp.rs` | 24 | Sondea un agente ACP externo con el SDK oficial v1. | — |
| `aflyx_main.rs` | 6 | Entry del bin `aflyx`: delega en la CLI cliente. | `cli`, `client` |
| `automation.rs` | 171 | Scheduler que ejecuta automatizaciones/workflows vencidos y registra runs. | `config`, `store`, `local_automation` |
| `cli.rs` | 372 | Subcomandos del cliente (status, ask, memory, tasks, workflows, mcp, workspace) contra la API. | `client` |
| `client.rs` | 120 | Cliente HTTP con bearer token y validación de URL (HTTPS salvo loopback). | — |
| `config.rs` | 333 | Structs TOML y validación de server/storage/workspace/automation/budgets/providers/MCP. | — |
| `context_engine.rs` | 168 | Plan de contexto y compactación por presupuesto preservando system y último mensaje. | `models` |
| `error.rs` | 23 | Error HTTP común `AflyxError` (status, código, mensaje). | — |
| `extensions.rs` | 228 | Descubrimiento/validación de Agent Skills (`SKILL.md`) y manifiestos de plugins. | — |
| `local_automation.rs` | 805 | Valida/ejecuta workflows locales: argv-only, sandbox de paths, file triggers, límites de salida, kill de árbol. | — |
| `main.rs` | 88 | Entry de `aflyxd`: declara módulos y despacha serve/doctor/mcp/acp-probe. | `config`, `server`, `mcp`, `acp` |
| `mcp.rs` | 202 | Servidor MCP stdio (rmcp): workspace list/read, workflows locales, skills y plugins. | `config`, `extensions`, `local_automation`, `store` |
| `mcp_client.rs` | 276 | Cliente MCP saliente stdio/HTTP con pool perezoso por servidor y reape de 5 min. | `config` |
| `memory.rs` | 126 | Valida memorias de proyecto: consentimiento, detección de secretos y tipos. | — |
| `models.rs` | 56 | Tipos de dominio compartidos (mensajes, chat, usage, respuesta de proveedor). | — |
| `orchestrator.rs` | 80 | DAG de tareas con claim/heartbeat/complete y leases de workers. | `store` |
| `policy.rs` | 84 | Scopes/capacidades del token bearer (`AFLYX_API_SCOPES`) y comparación constant-time. | — |
| `providers.rs` | 224 | Adaptadores HTTP OpenAI-compatible, Anthropic Messages y Gemini generateContent. | `config`, `error`, `models` |
| `router.rs` | 150 | Router por prioridad con fallback solo ante errores reintentables, presupuesto y uso. | `config`, `error`, `models`, `providers`, `store` |
| `server.rs` | 1280 | API Axum: auth bearer + Host loopback, scopes, rutas `/v1/*`, scheduler y graceful shutdown. | `automation`, `config`, `context_engine`, `error`, `extensions`, `local_automation`, `mcp_client`, `memory`, `models`, `orchestrator`, `policy`, `router`, `store`, `workspace` |
| `store.rs` | 933 | Persistencia SQLite WAL con migraciones inline: eventos, mensajes, uso, memoria, automatizaciones, workflows/runs y tareas. | `automation`, `models`, `orchestrator` (+ `memory`, `local_automation` inline) |
| `tool_registry.rs` | 186 | Catálogo perezoso de tools MCP: summaries, descubrimiento por relevancia, límite de schema y deny-list. | — |
| `workspace.rs` | 180 | Sandbox de paths del workspace: canonicalización, anti-traversal y aprobación de escritura. | — |

Rutas HTTP principales en `server.rs`: `/health`, `/v1/status`, `/v1/chat`, `/v1/context/plan`, `/v1/memory`, `/v1/extensions`, `/v1/automations`, `/v1/workspace/files` (list/read/write/mkdir), `/v1/tasks` (claim/heartbeat/complete), `/v1/workflows`, `/v1/mcp/tools`, `/v1/events`, `/v1/capabilities`.

## 3. Tests

28 tests unitarios inline (`#[cfg(test)]`), sin tests de integración:

- `cli.rs` (2): `cursor_query_is_percent_encoded`, `resource_ids_are_path_safe`.
- `client.rs` (2): `cleartext_is_loopback_only`, `rejects_query_and_fragment_in_base_url`.
- `context_engine.rs` (3): umbral de compactación, preservación de system/último mensaje, over-budget explícito.
- `extensions.rs` (2): manifiesto de plugin como dato y duplicados de capability; nombres de skill estrictos.
- `local_automation.rs` (7): rechazo de shell/Termux no aprobado, escritura atómica y `create_parents` dentro del workspace, file trigger acotado con poll de 10 s, path fuera del workspace, fingerprint contenido→missing→created, interval que no gira.
- `mcp_client.rs` (1): lookup de servidor exige nombre exacto y enabled.
- `memory.rs` (3): consentimiento requerido, secreto rechazado, decisión de proyecto aceptada.
- `policy.rs` (1): comparación de token rechaza esquema y valor incorrectos.
- `store.rs` (2): cursor de eventos monotónico/paginado; baseline de file trigger y encolado solo tras cambio.
- `tool_registry.rs` (4): tools diferidas, sin padding irrelevante, schema sobredimensionado rechazado, deny-list aplicada.
- `workspace.rs` (1): rechaza `..` y exige aprobación.

Sin tests: `server.rs`, `router.rs`, `providers.rs`, `orchestrator.rs`, `automation.rs`, `mcp.rs`, `config.rs`, `main.rs`, `acp.rs`.

## 4. Integraciones y plataforma

- `integrations/vscode`: extensión VS Code en TS (222 líneas, `aflyxcode-vscode` v0.11.0) con comandos `aflyx.ask`, `serverStatus`, `capabilities`, `workflows`, `validateWorkflow`, `mcpTools`, `mcpCall`; token desde SecretStorage y cliente HTTP al daemon.
- `platform/android/termux`: script `boot/aflyxd` + README para correr `aflyxd` nativo en Termux/Boot, sin proot, sin wake-lock automático y con allowlist de Termux:API.
- `cloudflare`: Worker de borde (`worker.ts`, 38 líneas) que enruta `/v1/*` al origen `aflyxd` inyectando token de borde y sirve estáticos; no ejecuta automatización ni guarda estado durable.

## 5. Riesgos visibles

Conteo de marcadores en `crates/aflyx/src`:

- `TODO` 0, `FIXME` 0, `unimplemented!` 0, `todo!` 0, `panic!` 0.
- `.unwrap()`: 0 en código de producción; 59 en tests → `store.rs` 22, `local_automation.rs` 19, `extensions.rs` 7, `tool_registry.rs` 4, `workspace.rs` 3, `policy.rs` 2, `cli.rs` 1, `mcp_client.rs` 1.

Peores archivos por tamaño y falta de cobertura:

1. `server.rs` (1.280 líneas, 0 tests): concentra auth, scopes, rutas, scheduler, semáforos y shutdown; mayor riesgo de regresión.
2. `store.rs` (933 líneas, 2 tests): un único `Arc<Mutex<Connection>>` y rusqlite síncrono dentro de handlers async, sin `spawn_blocking` → contención y bloqueo del runtime.
3. `local_automation.rs` (805 líneas, 7 tests): único `unsafe` del crate en `local_automation.rs:502` (`libc::kill` del árbol de procesos).
4. `mcp_client.rs` (276, 1 test): pool global estático (`OnceLock<Mutex<...>>`), cache de tools de 30 s y timeouts de 15 s/60 s; ciclo de vida de procesos hijo poco cubierto.
5. `tool_registry.rs`: `#![allow(dead_code)]` con cableado al loop del agente pendiente (gap del README v0.11.0).
6. Drift de documentación: el README raíz declara soporte de `file_changed`, mientras `platform/android/termux/README.md` dice que no está soportado todavía; el código sí lo implementa con polling.
7. Sin tests de API HTTP, auth/scopes, router de modelos, proveedores HTTP, scheduler ni validación de `config`.
