# Investigación real: CLI/TUI/servidor/herramientas de la competencia

> Fecha: 2026-12-08 · Subagente `general` · Solo lectura · Fuentes: README/código oficial en GitHub raw, docs oficiales y manifiestos.

## Limitaciones verificadas

- `developers.openai.com/codex/cli/features` → 403 (se verificó vía manifiestos del repo).
- `cursor.com/docs/cli/*` → 403; `websearch` → 403. Cursor queda **NO VERIFICADO**.
- Hermes docs web → 403 (se usó `.mdx` del repo).
- Blog de eesel → 404.

## 1. Hermes Agent (NousResearch)

- **Motor**: Python (uv, Python 3.14) para el agente; TUI moderna como subproceso Node/TS (`ui-tui`, Node ≥20, `dist/entry.js`). Desktop y repo APT firmado para Android/Termux aarch64.
- **Superficies**: `hermes` (REPL clásico), `hermes --tui`, `hermes chat`, Desktop, `hermes dashboard`, `hermes gateway` (Telegram/Discord/Slack/WhatsApp/Signal/Email), API OpenAI-compatible `/v1/chat/completions`, WebSocket `/api/ws` (`hermes-gateway-v1`). Subcomandos `model`, `tools`, `config set/get`, `setup`, `update`, `doctor`, `plugins install`, `import-agent`.
- **Interfaz**: first frame instantáneo, input no bloqueante (encola prompts), overlays modales, panel vivo de tools/skills, selección con ratón sin SGR inverse, alternate-screen con updates diferenciales, paste en chips, attachments, render LaTeX, detección de terminal claro (OSC11/`COLORFGBG`), status con cwd+branch, tiempos por turno, compresiones, tareas bg, badge YOLO. `Ctrl+T` roster `/agents`, `Ctrl+R` dock, `Ctrl+X` sesiones vivas, `Esc Esc` browse/rewind/fork, `Ctrl+G`/`Ctrl+X Ctrl+E` editor, `/goal`, aprobación con "No, and tell Hermes what to do instead" (steer). `/usage` tokens/coste/contexto; `/agents` árbol de subagentes con kill/pause y costes.
- **Herramientas**: 40+ tools con toolset system, MCP, skills con ciclo cerrado (creación autónoma, automejora, agentskills.io, Skills Hub), cron multiplataforma, subagentes aislados, scripts Python vía RPC, command approval, DM pairing, contenedores, credential pools, context files, importador de OpenClaw/Claude/Codex/Cursor.
- **Persistencia**: `~/.hermes/state.db` SQLite; cola durable sobrevive reinicio; búsqueda FTS5 con resumen LLM; memoria Honcho; attach por ticket de un solo uso.
- **Debilidades**: superficie de dependencias enorme (Python+Node+npm+pnpm+ripgrep+FFmpeg+uv), falsos positivos antivirus, primera carga instala `node_modules`, TUI es subproceso, default sigue siendo REPL clásico, forks requieren OAuth propio, no modo genérico "apuntar TUI a cualquier gateway".
- **Único a superar**: ciclo de aprendizaje cerrado y 6 backends de terminal (local/Docker/SSH/Modal/Daytona/Vercel con hibernación serverless).

## 2. ZCode (Z.ai) v4.2.0

- **Motor**: TypeScript/Node 24.14 + pnpm 10.33.2, `@zcode/cli` con addons nativos `.node`; Desktop Electron+React 19, Web React+Vite, Server Express 5+ws. Requiere Node en runtime.
- **Superficies**: `zcode` sin args → TUI, `--web` → Web (:3030), demás args → Agent CLI; batch/eval HTTP, remoto SSH/WSL con SFTP, UI plugins, skill packages.
- **Interfaz**: UI compartida, pestaña lateral/cajón para sesiones hijas, tarjetas de agente con resumen de una línea (reporte completo en child session).
- **Herramientas**: tool `Agent` con 5 ejecuciones: fresh, fork (comparte historial/system prompt/tool pool para cache), background, worktree isolation, remote (no soportado). `SendMessage`, `TaskStop`, agent teams/swarm, notificaciones bg con backoff 15→30→60 min hasta 4 h, contrato tipado `originMeta.subagentResult`, reconciliación de crashes por runtime registry, checkpoint/rewind post-compactación.
- **Persistencia**: `.zcode/` bajo `ZCODE_DATA_BASE_DIR`, event store + `metadata.json` por subagente, session residency pool (16 sesiones, 10 min idle), fork de sesiones.
- **Debilidades**: monorepo gigante, versiones fijas, addon nativo+worker+libs, Web sin token por defecto en loopback, desktop sin firma, remote no implementado.
- **Único a superar**: ingeniería de ciclo de vida de subagentes más rigurosa (parked/stalled/lost/fork-aware, stop por executionId, notificaciones tipadas).

## 3. Qwen Code

- **Motor**: Node/TS ≥22, fork de Gemini CLI v0.8.2; instalador standalone, Homebrew; SDK TS/Python/Java; daemon HTTP+SSE (ACP); rama 1.0 Preview fusiona harness de Qoder.
- **Superficies**: `qwen`, Desktop, Web (`qwen serve --open`, :4170), VS Code/Zed/JetBrains, canales (Telegram, DingTalk, WeChat, WeCom, Feishu, QQ, Email, GitHub), headless `-p`, daemon, Computer Use MCP, Node REPL.
- **Interfaz**: Web Shell con speech-to-speech en tiempo real (Qwen Live) y screen sharing; voice input con ASR; `image_gen` PNG; Plan Mode y aprobaciones.
- **Herramientas**: SubAgents, Agent Teams, Agent Arena (mismo task en varios modelos en worktrees, comparación y merge), Dynamic Workflows JS (fan-out, verificación, reanudables), Goals `/goal` con verificador y presupuesto, `/loop`+cron, Auto-Memory, Skills/Auto-Skills (`/learn`,`/curator`), hooks, MCP, **LSP** (go-to-def, references, diagnostics, code actions), sandbox, worktrees, Auto Mode por clasificador, YOLO.
- **Persistencia**: `qwen serve` / `qwen daemon start|status|logs|stop`; HTTP+SSE ACP; multi-workspace; reconexión a sesiones activas; `/resume`, browse/rename/archive.
- **Debilidades**: daemon sin bearer token por defecto en loopback con API de ejecución de código (requiere `QWEN_SERVER_TOKEN` + `--require-auth`); features experimentales; dependencia Node salvo instalador standalone.
- **Único a superar**: Agent Arena + workflows escritos por el modelo + goals con verificador + multimodal voz en tiempo real con pantalla compartida.

## 4. Kimi Code

- **Motor**: binario único, arranque en ms; desarrollo Node ≥24.16 + pnpm 10.33; TUI sobre `pi-tui`; Windows usa Git Bash embebido (`KIMI_SHELL_PATH`).
- **Superficies**: `kimi`; `kimi acp` stdio para Zed/JetBrains; `/login`, `/mcp-config`, `/model`, `/theme`, `/permissions`, `/plugin`, `/agent` (Tower), worktrees, checkpoints, remote-control/environment, keybindings/vim/focus.
- **Interfaz**: TUI para sesiones largas; **video input** (arrastras grabación/demo y el agente la mira); marketplace con trust level visible; token counting, toolbar, modos de aprobación, checkpointing.
- **Herramientas**: skills, MCP y data sources desde marketplace/GitHub, subagentes `coder`/`explore`/`plan`, hooks, worktrees, ACP, colaboración Tower.
- **Debilidades**: development atado a Node 24/pnpm, Git Bash en Windows, sesgo Moonshot, confianza en marketplace mitigada con niveles, binario único probablemente grande.
- **Único a superar**: video como input de primera clase + `/mcp-config` conversacional + colaboración Tower (mejor con OCR local y sin subir datos).

## 5. Cline CLI

- **Motor**: binarios por plataforma vía optional dependencies de npm (sin Node en instalación), recursos embebidos en filesystem de Bun; TUI sobre OpenTUI+SolidJS con markdown, diffs resaltados, chat scrollable y ratón.
- **Superficies**: `cline` TUI, one-shot, `--json` NDJSON, yolo, **zen** (hub background), VS Code, JetBrains, SDK, dashboard HTTP/WS :8787, conectores Telegram/Slack/Google Chat/WhatsApp/Linear, `--acp`, `kanban`.
- **Interfaz**: toggle plan/act, slash commands, file mentions, aprobaciones en vivo, thinking budgets, `/undo` checkpoints, stats (tiempo/tokens/coste), desktop approval IPC.
- **Herramientas**: core compartido IDE, subagentes y agent teams, cron y schedules por eventos con `export/import` YAML y entrega a adaptadores, hooks, sandbox con `--data-dir` y `CLINE_TRUST_WORKSPACE`, wizard MCP stdio/HTTP/SSE, doctor, update.
- **Persistencia**: hub daemon + dashboard `:8787` con `--room-secret`; sesiones, teams, hooks y logs en `~/.cline/data`.
- **Debilidades**: auto-aprobación por defecto y yolo en one-shot; dashboard expuesto si no se protege; superficie enorme.
- **Único a superar**: mismo core en todas las superficies + zen fire-and-forget + schedules export/import + conectores, con permisos denegados por defecto.

## 6. Kilo Code

- **Motor**: `@kilocode/cli` 7.8.44, TS sobre Effect, runtime Bun (fallback Node), fork de opencode (`@opencode-ai/*`). TUI OpenTUI+SolidJS, diffs `@pierre/diffs`, LSP con tree-sitter-wasms, ~20 proveedores `@ai-sdk/*`.
- **Superficies**: `kilo`/`kilocode`, TUI, HTTP API, UI web, ACP, IDE, MCP.
- **Herramientas**: MCP SDK, LSP+tree-sitter, `kilo-sandbox`, `kilo-memory`, `kilo-indexing`, `kilo-telemetry`, `kilo-gateway`, plugins, codemode, secretlint, ripgrep, git, marketplace.
- **Debilidades**: grafo masivo, acoplamiento a internos de opencode, telemetría, dual runtime, secretlint delata riesgo de secretos.
- **Único a superar**: LSP+codemode+memoría/indexing como paquetes de primera clase sin arrastrar 20 SDKs.

## 7. Aider

- **Motor**: Python, `prompt_toolkit`+`rich`+`tree-sitter` repo map+GitPython; REPL de terminal, no fullscreen; sin servidor.
- **Interfaz**: edición multilínea, historial, imágenes/URLs, voz, resaltado, repo map; diffs se revisan con git fuera de la TUI.
- **Herramientas**: repo map tree-sitter, auto-commits, loop lint/test con auto-fix, voz, 100+ lenguajes, `.aider.conf.yml`.
- **Debilidades**: Python, sin MCP/subagentes/LSP/sandbox, sin permisos, requiere git.
- **Único a superar**: repo map + auto-commit por cambio + loop autocorrector + voz + puente copy/paste.

## 8. Codex CLI

- **Motor**: Rust nativo (`codex-rs`), TUI `ratatui`+`crossterm`+`two-face` (diffs inline), `image` (Kitty/iTerm2), `syntect`; app-server `axum`; MCP `rmcp`. Sin Node en runtime.
- **Superficies**: TUI `codex`, `codex exec`, IDE, app-server JSON-RPC, MCP, tareas cloud.
- **Interfaz**: fullscreen, paneles de diff, imágenes, diálogos plan/aprobación, métricas de tokens, `/model`, `/approvals`, `/permissions`, `/review`, `/compact`, `/undo`, `/diff`, `/status`; backtrack `Esc Esc`.
- **Persistencia**: `~/.codex/sessions` JSONL, `~/.codex/config.toml`, sincronización cloud.
- **Debilidades**: docs 403, binario pesado, complejidad de sandbox, sin cron/worktrees nativos verificados.
- **Único a superar**: TUI Rust con diff inline + imágenes + app-server, sin runtime externo.

## 9. Claude Code

- **Motor**: cerrado, wrapper npm con binarios nativos por plataforma; renderers fullscreen y clásico.
- **Superficies**: CLI, `-p` headless/Agent SDK, `claude agents` (vista de sesiones background), `attach/logs/stop/respawn/rm`, `claude daemon`, `remote-control`/`rc`, `gateway`, `self-hosted-runner`, Desktop, cloud/`--teleport`, IDE MCP, plugins, channels.
- **Interfaz**: `Ctrl+C/D/G`, `Ctrl+X Ctrl+E`, `Ctrl+L/O/R/B/T/S/Z`, `Ctrl+Enter` cola, `Shift+Tab` permisos, `Alt+P/T/O` modelo/thinking/fast, `Esc Esc` rewind, `Tab` autocomplete, vim mode con text objects, voice dictation, checkpoints, diffs en IDE. Quick commands `/`, `!`, `@`, `:`, `?`.
- **Herramientas**: MCP OAuth, hooks (Setup/SessionStart/PreCompact…), plugins marketplace, skills, subagents, agent teams (tmux/iTerm2), worktrees, auto-memory, `--allowedTools`, budgets USD, `/loop`, `/ultrareview`, importador, managed settings.
- **Persistencia**: transcripciones `.jsonl` por proyecto, resume por ID/nombre/ruta, `--fork-session`, supervisor daemon con sockets, SDK stream-json, structured outputs.
- **Debilidades**: cerrado, lock-in, ~100 feature flags, telemetría, requests extra por suggestions.
- **Único a superar**: agent view + supervisor daemon + remote control + ergonomía de teclado + marketplace.

## 10. Cursor / Windsurf (Devin Desktop) / Copilot CLI

- **Cursor**: NO VERIFICADO (docs 403).
- **Devin Desktop (antes Windsurf)**: Electron, Devin Local same harness as CLI descargado del servidor; Agent Command Center, flujos Cascade, MCP/Rules/Context Awareness, Restricted Mode; subagentes con `agents/<name>.md`, sandbox OS-level con filtrado de dominios, allow/ask/deny, worktrees con merge, `/share` con secretos redactados. Debilidad: dependencia de cuenta/servidor, extensiones incompatibles. Copiar redacción al compartir y sandbox de red.
- **Copilot CLI**: npm `@github/copilot` (Node), mismo harness que el coding agent; TUI, banner animado, aprobación previa, Autopilot experimental, `/lsp`; MCP GitHub + custom, LSP por repo, contenedor headless `127.0.0.1:4321`, `COPILOT_CONNECTION_TOKEN`. Debilidades: suscripción, premium requests, LSP no embebido. Copiar token de conexión separado del token del modelo.

## Cuadro final: 25 ideas priorizadas para AflyxCode

| # | Prio | Idea | Archivo destino |
|---|------|------|-----------------|
| 1 | P0 | TUI Rust fullscreen nativa, alternate-screen, updates diferenciales y mouse | `tui/mod.rs` |
| 2 | P0 | Keymap declarativo remapeable + vim mode + tabbed dialogs | `tui/keymap.rs` |
| 3 | P0 | Diff inline lado a lado + imágenes Kitty/iTerm2 + chips `[Image #N]` | `tui/diff_view.rs` |
| 4 | P0 | Composer con cola durable, stash/restore, steer, interrupt, `Ctrl+Enter` | `tui/composer.rs` + `session/queue.rs` |
| 5 | P0 | Rewind/fork de transcript con browse y reconstrucción | `session/rewind.rs` |
| 6 | P0 | Registry único de tools con esquemas + allow/ask/deny + budgets USD | `tools/registry.rs` + `tools/permissions.rs` |
| 7 | P0 | Subagentes con máquina de estados running/parked/completed/failed/killed/lost + watchdog | `agent/subagents.rs` |
| 8 | P0 | Notificaciones background tipadas + reconciliación post-crash | `agent/notifications.rs` |
| 9 | P0 | Worktree por sesión/subagente con branch desde PR, merge y cleanup | `agent/worktree.rs` |
| 10 | P0 | Persistencia JSONL + resume/fork por ID/nombre/ruta + índice FTS5 | `session/store.rs` |
| 11 | P0 | Servidor ACP stdio + HTTP/SSE con token de conexión separado | `server/acp.rs` + `server/mod.rs` |
| 12 | P0 | Supervisor de sesiones background: daemon, attach/logs/stop/respawn | `supervisor/mod.rs` |
| 13 | P1 | Dashboard web local con WS y `--room-secret`, fire-and-forget | `server/dashboard.rs` |
| 14 | P1 | Hooks de ciclo de vida con reload en caliente | `hooks/mod.rs` |
| 15 | P1 | MCP con wizard conversacional, OAuth y trust levels | `integrations/mcp.rs` |
| 16 | P1 | LSP dentro del loop: diagnostics, go-to-def, references | `integrations/lsp.rs` |
| 17 | P1 | Repo map tree-sitter + auto-commit por tool-call + undo semántico | `repo/map.rs` + `repo/git.rs` |
| 18 | P1 | Auto-memory FTS5 + perfil de usuario + skills auto-creados | `memory/mod.rs` + `skills/mod.rs` |
| 19 | P1 | Goals con verificador y presupuesto | `agent/goals.rs` |
| 20 | P1 | Agent Arena en varios modelos/worktrees con merge | `agent/arena.rs` |
| 21 | P1 | Workflows escritos por el modelo con fan-out y reanudación | `agent/workflow.rs` |
| 22 | P1 | Scheduler cron con export/import YAML y entrega a canales | `scheduler/cron.rs` |
| 23 | P1 | Canales + voz + vídeo con OCR local | `channels/mod.rs` + `multimodal/mod.rs` |
| 24 | P2 | Backends intercambiables + importador de configs | `backends/mod.rs` + `config/import.rs` |
| 25 | P2 | Marketplace con trust levels + métricas visibles | `plugins/mod.rs` + `metrics/mod.rs` |
