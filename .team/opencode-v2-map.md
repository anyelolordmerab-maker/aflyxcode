# Mapa integral de OpenCode v2.4.3 → AflyxCode

> Generado por subagente `explore` (2026-12-08). Nota del orquestador: las secciones 0–7 están contrastadas con rutas reales del dispositivo. La sección 8 del informe original describía **otro checkout** (mencionaba `aflyxctl`, `tui/` y servidor stub) y contradice el mapa verificado de este repo (`crates/aflyx/src/server.rs`, 1.280 líneas, API Axum real); se conserva solo como referencia y NO se usa para decidir.

## 0. Ubicaciones reales

- `~/termux-native-repo` hoy solo tiene docs/scripts. Los árboles reales están en:
  - `~/opencode-rs-termux-clone/` → núcleo del mapeo (VERSION 2.4.3, `SOURCE-MANIFEST.json`, `CONTRACT.md`).
    - `reference/` → fuentes TS reales de v2.4.3 (`app`, `cli`, `core`, `data`, `opentui-native`, `opentui-rust`, `protocol`, `sdk`, `server`, `tui`, `ui`).
    - `contracts/` → `2.4.3.lock.json`/`.md`; `rust/` → intento de port; `reports/` → `MASTER-PORT-2.4.3.md`, `SOURCE-CODE-COVERAGE.md`, `RUST-RISKS.md`, etc.
  - `~/opencode-243-isolated/` → instalación ejecutable aislada de v2.4.3 (fuente de verdad para parity).
  - `~/community/eternal130/`, `~/community/opentui-rust-eternal/` → forks Rust comunitarios.
  - `~/.config/opencode/` (config; `opencode.json` v1 con credenciales en claro — NO copiar), `~/.local/share/opencode/` (DB/estado).
- Binario global: `opencode v2.0.31`; la 2.4.3 solo aislada. No usar `~/openapi.json` raíz como oráculo v2.4.3.
- No disponible en el snapshot: el workspace externo `@opencode/schema` (esquema completo de `opencode.json`).

## 1. Packages y arranque

| Paquete | Rol | Archivos clave |
|---|---|---|
| `core/` | Motor: sesiones, tools, permisos, agentes, bus, MCP, plugins, automatizaciones, modelos, DB, LSP | `src/config.ts`, `session.ts`, `tool.ts`, `permission.ts`, `bus.ts`, `agent.ts`, `mcp/`, `automation/`, `plugin/`, `codemode/`, `lsp/` |
| `server/` | HTTP Hono+Effect: `/api/*`, auth Basic, SSE, CORS, UI web | `src/routes.ts`, `src/api.ts` |
| `cli/` | Entrypoint Effect CLI, handlers, conexión al server, standalone, service, PTY | `bin/opencode.cjs`, `src/index.ts`, `src/commands/`, `src/services/`, `src/run/` |
| `tui/` | OpenTUI: pantallas, themes, keybinds, permisos | `src/theme/`, `src/config/keybind.ts`, `src/component/` |
| `app/`, `ui/` | Estado web y componentes React/Tailwind | `src/theme/themes/*.json` |
| `protocol/` | Contrato de red: `openapi.json` (195 ops) + `src/groups/*.ts` | `openapi.json` |
| `sdk/`, `data/` | Cliente tipado y catálogo estático | — |
| `opentui-native/`, `opentui-rust/` | bindings nativos; `opentui-sys 0.9.9` | `crates/opentui*` |

Arranque: `bin/opencode.cjs` → `cli/src/index.ts` (`main()`, Effect CLI, flags globales `--server/--print-logs/--log-level/--cwd`) → handler. Modo TUI: `Standalone.start()` lanza subproceso `serve --stdio --port 0` con `OPENCODE_PASSWORD` aleatorio (32 B); el hijo imprime `{"url":...}`; `ServerConnection` resuelve URL+credenciales; la TUI es cliente HTTP/SSE. `opencode serve` y `opencode api --standalone GET /api/...` usan el mismo núcleo.

**Patrón clave**: CLI delgado → servidor local con password efímera → TUI/API son vistas del mismo estado.

## 2. Configuración y temas

- Precedencia: `OPENCODE_CONFIG` → `OPENCODE_CONFIG_DIR` → `$XDG_CONFIG_HOME/opencode` → `~/.config/opencode`; proyecto: `opencode.json`/`.opencode/`, glob de `AGENTS.md` con ripgrep.
- `opencode.json`: `model`, `small_model`, `provider`, `agent`, `command`, `plugin`, `mcp`, `tools`, `permission`, `keybinds`, `theme`, `autoupdate`, `server`, `experimental`, `compaction`, `attribution`, `username`, `default_agent`, `enabled_providers`, `disabled_providers`, `instructions`. Normalización en `core/src/config/normalize.ts`.
- `cli.json`: `{$schema?, theme?: string, keybinds?: Record<string,string>}` (`cli/src/config/schema.ts`).
- Temas: bundled `assets/themes/*.json`, globales `$XDG_CONFIG_HOME/opencode/themes/*.json`, proyecto `.opencode/themes/*.json`; JSON con `defs` (hex/ansiname/ansi256) y `theme`; `Tui.customTheme()` aplica en caliente. Prioridad config/CLI > global > bundled.
- `auth.json`: `providerId → {type,key}` u OAuth; permisos restrictivos; credenciales del dispositivo NO reprodujadas.
- Agentes: `agents/*.md` con frontmatter `description`, `mode`, `color`, `permissions`. Comandos: `commands/*.md` con `$ARGUMENTS`. Skills: `skills/*/SKILL.md`. Plugins: paquetes npm/Bun que aportan `tool`, `auth`, `chat.params`, hooks y themes.

## 3. Herramientas y bucles

- `core/src/tool.ts`: `Tool = {id, init, execute, schema, description}`; registry combina built-ins + plugins + MCP + skills.
- Built-ins: `apply_patch`, `bash`, `edit`, `glob`, `grep`, `read`, `write`, `webfetch`, `websearch`, `task`, `todo`, `skill`, `shell`, `movie`, `imagegen`, `invalid`, `batch`, `session.write`, `question`.
- Ciclo: `LLM.streamText` → `SessionProcessor.process()` → resolver tool → **`permission.ask()`** → hooks before/after → ejecutar → `Schema.decodeUnknown` → `bus.publish(Event.Session.Idle)`.
- Permisos: `{action, resource, pattern?, effect: allow|deny|ask}` con precedencia deny > ask > allow; diálogo TUI; API `permission.saved.*`, `session.permission.*`.
- Code Mode: sandbox de ejecución de tools en código (**no copiar sin aislar host**, ver `reports/RUST-RISKS.md`).
- Subagentes: tool `task` (`description`, `prompt`, `subagent_type`, `model`); `session.fork`, `background`, `inbox.*`.
- LSP: `documentSymbol`, `hover`, `definition`, `references`, `diagnostics` (módulo grueso en `@opencode/lsp` externo).
- MCP: stdio + HTTP/SSE, OAuth PKCE, `mcp.add/list`, `experimental.mcp.*`, resource catalog.
- ACP: adaptador de integración, no núcleo.
- Hooks: `chat.params`, `chat.headers`, `tool.execute.before/after`, `event`, `auth`, `config`, `permission`, `command.execute`. Bus Effect PubSub + `/api/event` SSE con `Last-Event-ID`.

## 4. CLI y TUI

- Comandos: `run` (default: `--continue`, `--session`, `--fork`, `--model`, `--agent`, `--prompt`, `--worktree`, `--permission`, `--dangerously-bypass…`), `serve`, `api`, `auth`, `agent`, `session`, `mcp`, `plugin`, `models`, `debug`, `stats`, `upgrade`, `worktree`, `acp`, `mini`, `machine`, `websearch`.
- Auth servidor: HTTP Basic `opencode:<password>` efímero.
- Keybinds: leader `Ctrl+X`/`Ctrl+[`, exit `Ctrl+C/D`, new `Ctrl+N`, list `Ctrl+L`, interrupt `Esc`, switch model `Ctrl+M`, timeline `Ctrl+T`, prompt image `Ctrl+Alt+I`, permission `a/r/d`; configurables en `cli.json.keybinds`.
- TUI: OpenTUI (`@opentui/core`, `opentui-sys 0.9.9`); textarea con tree-sitter, DiffRenderer, markdown, lista virtual, diálogos, PTY, imágenes, mouse, temas JSON.

## 5. Servidor y API

- `reference/protocol/openapi.json`: **195 operaciones**. Tags: session 44, experimental 37, integration 12, persistentPty 11, mcp 8, permission 8, pty 7, generate 6, filesystem 6, vcs 6, credential 5, shell 5, plugin 4, worktree 4, server 3, debug 3, config 3, etc.
- Grupos: `config.get`; `session.{create,get,list,remove,update,view,prompt,command,message.*,context,compact,diff,stats,instructions,interrupt,switchAgent,switchModel,fork,move,background,shell,revert.*,form.*,inbox.*,permission.*}`; `experimental.{automation.*,artifacts.*,mcp.*,pty.*,generate.*,voice.*,usage.limits}`; `mcp.list/resource.catalog`; `fs.*`, `vcs.*`, `worktree.*`, `pty.*`, `provider.*`, `model.*`, `event.subscribe`, `rpc.call`, `skill.list`, `agent.*`.
- Auth `basicAuth`, CORS configurable, `/api/event` SSE con heartbeat y `Last-Event-ID`. Errores `ApiError` con `name/data/message` y códigos `NotFoundError`, `ForbiddenError`, etc.

## 6. Automatizaciones, worktrees, marketplace, proveedores, billing

- Cron/automatizaciones: `core/src/automation/{cron,scheduler,template}.ts`; API `experimental.automation.*`; campos `cron`, `timezone`, `prompt`, `agent`, `model`, `enabled`, `nextRun`, `lastRun`.
- Worktrees: `worktree.{create,list,refresh,remove}`, flag `run --worktree`, integrado con `vcs.*`.
- Plugins: `plugin.inventory/add/remove/check/update/gui`, paquetes npm/Bun escritos en `opencode.json.plugins`.
- Catálogo v2: `models-dev.ts`, `models.dev/api.json`, esquema con `limit:{context,input,output}`, `cost:{input,output,cache_read,cache_write}`, capacidades; snapshot `models-dev/snapshot.txt`. Incluye proveedor `zen`/`cloud-api.near.ai`: **no copiar como dependencia**.
- Billing: `core/src/usage-limits.ts` consulta `/zen/go/v1/usage`, `limits.upgrade`; CLI `upgrade` abre `/upgrade`; TUI muestra `Request limit reached`. **No replicar cloud lock-in ni telemetry**.

## 7. Copiar / NO copiar

**Copiar**: CLI delgado + servidor local + TUI cliente; protocol-first (grupos → OpenAPI → SDK/handlers/contratos); esquema en cada frontera; registry de tools con permisos declarativos; bus de eventos/SSE; configuración por capas (bundled < global < proyecto < flag < env) con Markdown+frontmatter; hooks antes/después; snapshots y oráculo de paridad.

**NO copiar**: vendor lock-in (`zen`, `cloud-api.near.ai`, `/zen/go/v1/usage`, `server.connect/pair`, `push.device.*`, `machine.*`, `space.sync`); dependencias pesadas (Electron, React, Effect completo, Drizzle+better-sqlite3, SDKs cloud, WebRTC); Code Mode sin sandbox; credenciales en claro; endpoints experimentales sin cuotas; parches de una sola revisión; `opentui-sys` cerrado a targets.

## 8. Gap analysis — descartada

El informe original incluía una sección 8 con presuntos gaps de AflyxCode que **no corresponden a este checkout**: afirmaba que `aflyxd` era un stub y que faltaban `server.rs`/API/tools, cuando en este repositorio `server.rs` tiene 1.280 líneas con API Axum completa, `store.rs` 933 líneas SQLite, `mcp_client.rs`, `orchestrator.rs`, `local_automation.rs`, etc. Esa sección se descarta; el gap real se mide con `.team/explore-map.md` y `.team/code-review.md` de este proyecto.
