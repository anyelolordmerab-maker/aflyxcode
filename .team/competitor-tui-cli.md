# CLI/TUI de la competencia: qué hace bien cada una, qué es único y qué es débil

> Fecha: 2026-12-08. Fuentes: README/docs oficiales consultados (GitHub raw, docs.claude.com, opencode.ai, eesel para DeepSeek). Cursor/Windsurf/Copilot: docs con 403 → marcado como NO VERIFICADO.

## Resumen comparativo

| Producto | Motor CLI/TUI | Lo mejor / único | Debilidad real |
|---|---|---|---|
| Claude Code | CLI nativo + TUI propio; IDE/desktop/web | `CLAUDE.md`/auto-memory, skills, hooks, subagents, background agents, `/teleport`, Remote Control, tareas programadas | Cerrado, atado a Claude; superficies premium requieren suscripción; desktop pesado |
| OpenCode v2 | OpenTUI (TS) + servidor local | TUI con leader `Ctrl+X`, palette `Ctrl+P`, `@` archivos, `!` shell, `/btw`, tabs, undo/redo, worktrees; 195 ops API, contrato OpenAPI | Bun/TS y `.so` nativa; Android/Windows difíciles; lock-in Zen/Go |
| DeepSeek Harness | `dsh`, Cordis, Web UI/Desktop/headless/SDK/ACP | "Todo es plugin", Creator mode, trajectory view, subagents que llaman a Claude/Codex, agent teams | Developer preview con breaking changes; logs de sesión suben por defecto; lecturas/red sin sandbox; sin desktop Linux |
| Hermes Agent | TUI Python + gateway de mensajería | Learning loop (auto-skills), memoria FTS5, modelado de usuario, 6 backends (Docker/SSH/Modal/Daytona/Vercel), Telegram/Discord/etc. | Muy pesado (Python+Node+FFmpeg), antivirus en Windows, dependencia de Nous Portal |
| Qwen Code | CLI Node + OpenTUI + desktop/web/IDE | Multi-protocol, Auto-Memory, Agent Teams/Arena/Workflows, voz y Qwen Live, worktrees, LSP, daemon HTTP+SSE | Node 22+, daemon sin auth por defecto, muchas features experimentales |
| ZCode | `zcode` TUI/web/agent + Electron desktop | Un comando para TUI y Web, UI plugins, eval y trajectory en CLI | Requiere Node en runtime, Electron, remote-assets, docs chinas |
| Kimi Code | Binario único, TUI sobre `pi-tui` | Arranque en ms, entrada de vídeo, `/mcp-config` conversacional, marketplace con trust levels, ACP | Ligado a Kimi, dev Node 24, exige Git Bash en Windows, legacy CLI archivado |
| Codex CLI | Rust, binarios musl | Binario nativo, sin Node, ChatGPT/API key, open source Apache-2.0 | Atado a OpenAI; la doc consultada no detalla temas/keybinds |
| Aider | CLI Python | Git-native, repository map, leaderboards, voz/imágenes, ~20 proveedores | TUI anticuado, sin subagents/workflows, Python |
| Cline | CLI TUI + Tauri desktop + IDE | Checkpoints/diffs, Plan/Act, equipos multi-agente, agentes programados (`cron`), conectores chat | Node/Tauri/Bun/Next.js, aprobación frecuente, sin Rust |

## Detalle por producto (con fuentes)

### Claude Code — https://docs.claude.com/en/docs/claude-code/overview
- **Bueno**: CLI con instalación nativa y auto-actualización; mismas settings/MCP/CLAUDE.md en terminal, IDE, desktop y web; `CLAUDE.md` + auto-memory; skills y hooks antes/después de acciones; subagents, background agents y Agent SDK; Unix pipeline (`claude -p`); `/loop`, tareas programadas cloud/desktop; Remote Control y `--teleport` para continuar en móvil; integración GitHub Actions/GitLab CI.
- **Único**: continuidad de sesión entre terminal ↔ web ↔ móvil ↔ desktop y "Dispatch" desde móvil; GitHub Code Review integrado; `@Claude` en Slack (Team/Enterprise).
- **Débil**: código cerrado; muchas superficies exigen suscripción de pago; desktop app pesada; dependencia de modelos Claude (aunque CLI/IDE admiten terceros).

### OpenCode v2 — https://opencode.ai/docs/tui/ + mapa local `.team/opencode-v2-map.md`
- **Bueno**: TUI con leader `Ctrl+X`; `Ctrl+P` command palette; `@` búsqueda de archivos (con rangos `#20-45`); `!` modo shell; `/btw` pregunta lateral que no contamina la conversación; `/models`, `/agents`, tabs (`Ctrl+Tab`), `/undo`/`/redo`, `/editor`; worktrees desde `Ctrl+O`; keybinds en `cli.json`; temas JSON (`defs`/`theme`); servidor local standalone con password efímera; API con 195 operaciones y contrato OpenAPI; MCP, LSP y ACP.
- **Único**: protocol-first (contrato → SDK → handlers → parity Rust) y arquitectura de cliente delgado/servidor/vistas: TUI, web y API comparten estado.
- **Débil**: stack TypeScript/Bun + `opentui-sys` nativo (0.9.9) con parches para Android; Electron/React en superficies superiores; catálogo `zen`/`/zen/go/v1/usage` genera lock-in comercial; telemetría/cloud pairing.

### DeepSeek Harness — https://github.com/deepseek-ai/deepseek-harness + https://eesel.ai/blog/deepseek-harness
- **Bueno**: MIT, "no privileged core": modelo, tools, agent loop, session log y sandbox son plugins Cordis intercambiables; perfiles Desktop/Web/headless/SDK/ACP; Creator mode (el agente escribe e instala plugins, demo de 638 líneas en 5m24s); trajectory view (turnos, tool calls, payloads, tiempos); subagentes que pueden invocar Claude Code y Codex; agent teams (8→16 teammates); tareas programadas; skills de Office; web rechaza `--host 0.0.0.0` por defecto.
- **Único**: composición de patches por capas (bundle → perfil → `$DSH_HOME` → `--patch`), con `dsh --profile web --dump-config` mostrando la fuente de cada fila; comunicación bidireccional subagente↔padre.
- **Débil**: developer preview con cambios rompientes; issue tracker desactivado; en API oficial los logs de sesión se suben por defecto; lecturas y red sin sandbox; MCP desactivado por defecto; Desktop solo macOS/Windows; requiere Node/pnpm; un usuario citado en HN tiene ~25 commits downstream para ajustar plugins core.

### Hermes Agent — https://github.com/NousResearch/hermes-agent
- **Bueno**: TUI con edición multilínea, autocompletado de slash commands, historial, interrupt-and-redirect y streaming de herramientas; aprendizaje: crea skills tras tareas complejas, las mejora en uso, recuerda con FTS5 y modela al usuario (Honcho); 40+ herramientas; gateway para Telegram/Discord/Slack/WhatsApp/Signal/Email con continuidad; transcripción de notas de voz; cron con entrega en cualquier plataforma; subagentes aislados y scripts Python vía RPC; 6 backends de terminal (local, Docker, SSH, Modal, Daytona, Vercel Sandbox) con hibernación serverless; ACP e importación de configuración de OpenClaw/Claude/Codex/Cursor.
- **Único**: closed learning loop + "habla con tu agente desde el móvil mientras trabaja en una VM".
- **Débil**: stack Python 3.14 + Node/npm/pnpm + ripgrep + FFmpeg; instalación grande; en Windows los antivirus marcan `uv.exe` como falso positivo; Nous Portal empuja suscripción única; en Termux va por repo APT firmado (no un binario simple).

### Qwen Code — https://github.com/QwenLM/qwen-code
- **Bueno**: TUI, desktop, web (`qwen serve --open`), IDE (VS Code/Zed/JetBrains) y canales (Telegram, DingTalk, WeChat, Feishu, QQ, email, GitHub); multi-protocolo OpenAI/Anthropic/Gemini/Qwen/Ollama/vLLM; Auto-Memory, Skills y Auto-Skills (`/learn`, `/curator`), subagentes, Agent Teams, Agent Arena (mismo task en varios modelos/worktrees), Dynamic Workflows en JS, `/goal`, `/loop` y cron; entrada de voz, Qwen Live speech-to-speech, `image_gen`; hooks, MCP, LSP, sandbox, worktrees, plan/approval modes; daemon HTTP+SSE.
- **Único**: el harness y los modelos son open source y evolucionan juntos; ecosistema de SDK TS/Python/Java; Computer Use y Browser Use como MCP nativo.
- **Débil**: Node 22+, origen en Gemini CLI v0.8.2; daemon en loopback **sin bearer auth por defecto** (la propia doc avisa); muchas capacidades experimentales/opt-in; instalación por script remoto.

### ZCode — https://github.com/zai-org/ZCode
- **Bueno**: un `zcode` unificado: sin args → TUI, `--web` → servidor local con token opcional, resto → Agent CLI; Desktop Electron (macOS/Windows/Linux), Web, UI plugins; CLI con configuración de modelos, modo headless, evaluación batch y grabación de trayectorias; `ZCODE_DATA_BASE_DIR` para datos aislados.
- **Único**: TUI + Web + Agent comparten el mismo proceso y backend; plugins de UI con API de página.
- **Débil**: requiere Node 24.14 y pnpm 10.33 incluso para el paquete de línea de comandos; Electron en desktop; remote-assets/SFTP para trabajo remoto; docs principalmente chinas; servidor web local sin token por defecto (se genera solo con `--host 0.0.0.0`).

### Kimi Code CLI — https://github.com/MoonshotAI/kimi-code
- **Bueno**: binario único, arranque en milisegundos, TUI "purpose-built" sobre `pi-tui`; entrada de vídeo (grabaciones/pantalla); configuración MCP conversacional `/mcp-config`; marketplace de skills/MCP/fuentes de datos con trust level visible; subagentes `coder`/`explore`/`plan`; hooks de ciclo de vida; ACP para Zed/JetBrains; MIT.
- **Único**: TUI separado del modelo y distribuido como binario único sin Node; entrada de vídeo como ciudadano de primera clase.
- **Débil**: atado a Kimi/Moonshot (aunque acepta compatibles); desarrollo con Node 24 + pnpm; Windows necesita Git Bash (`KIMI_SHELL_PATH`); CLI Python anterior archivado y migración obligatoria.

### Codex CLI — https://github.com/openai/codex
- **Bueno**: escrito en Rust, binarios standalone musl para Linux x86_64/aarch64, macOS y Windows; Apache-2.0; login con ChatGPT (Plus/Pro/Business/Edu/Enterprise) o API key; IDE y app de escritorio (`codex app`) y Codex Web.
- **Único**: mismo agente en CLI local, IDE, app y nube con una sola cuenta.
- **Débil**: dependencia de OpenAI/ChatGPT; la documentación consultada no detalla tema/keybinds personalizables ni abre el código de la app; el instalador usa `chatgpt.com` con fallback a GitHub.

### Aider — https://aider.chat/docs/
- **Bueno**: integración Git profunda (commits por cambio), repository map para dar contexto al LLM, edit formats, modos `code/architect/ask/help`, voice-to-code, imágenes y páginas web, prompt caching, lint/test automáticos, analytics opt-in y leaderboards públicos de edición/refactor.
- **Único**: métricas comparativas públicas y flujo git-native con checks antes de mostrar cambios.
- **Débil**: TUI basado en texto simple, sin paneles ni temas; sin subagentes ni workflows; implementado en Python.

### Cline — https://github.com/cline/cline
- **Bueno**: CLI interactivo/headless con JSON, desktop Tauri+Bun+Next.js, extensiones VS Code y JetBrains; cada edición es un diff revisable y checkpoints deshacibles; Plan/Act; `.clinerules` y skills; plugins SDK y MCP; equipos multi-agente (`cline --team-name ...`); agentes programados con cron (`cline schedule create`); conectores Telegram/Slack/Discord/Google Chat/WhatsApp/Linear; control de aprobación humana; `cline mcp`.
- **Único**: el mismo core (SDK) alimenta CLI, desktop, IDE y JetBrains; estado de equipo persistente entre sesiones y agentes con cron independientes del terminal.
- **Débil**: Node/npm + Tauri/Bun/Next.js; aprobación frecuente puede fatigar; sin Rust.

## Lo que NO se pudo verificar

- Cursor CLI, Windsurf y GitHub Copilot CLI: las docs devolvieron 403 al automatizar. No afirmo detalles de sus TUI sin fuente.
- Hermes/Kimi: algunas cifras de mercado (estrellas, funding) quedan como "confirmar" por venir de resultados de búsqueda, no de docs oficiales.
