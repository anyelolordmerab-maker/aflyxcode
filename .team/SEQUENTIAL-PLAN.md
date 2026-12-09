# Plan secuencial: tener TODO lo de la competencia, explotar sus debilidades y superarlas

> Fecha: 2026-12-09 · Basado en investigación real de OpenCode 2.4.3/2.0.31, DSH y Hermes instalados, y docs oficiales del resto.
> Regla: cada capacidad se copia **con la misma estructura y acciones**, se reimplementa en Rust y se mejora de forma explícita. Nada se marca por intención: código + test + compuerta.

## FASE 1 — OpenCode v2.4.3/2.0.31 (la línea base)

Investigado: `--help`, `serve --help`, `mini --help`, keybinds reales (`tui/src/config/keybind.ts`), 27 diálogos, 43 componentes, animaciones.

### 1.1 CLI (copiar estructura real)
| Capacidad OpenCode | Acción en AflyxCode | Mejora |
|---|---|---|
| `upgrade/update`, `uninstall`, `acp`, `api`, `debug`, `auth`, `mcp`, `plugin`, `models`, `stats`, `mini`, `run`, `session`, `service`, `reload`, `machine`, `pair`, `serve` | Comandos equivalentes en `cli.rs` | Un solo binario sin Bun; `--completions` propio |
| `--standalone`, `--server`, `--auto`, `--continue/-c`, `--session/-s`, `--prompt`, `--wizard`, `--log-level`, `--print-logs` | Flags equivalentes | Config por capas con fuente visible |
| `serve --hostname --port --cors --service --stdio` | Ya en `aflyxd` | Token efímero + `region_supported` |
| `mini --continue --session --fork --replay --replay-limit` | `aflyx tui --mini` | Replay con límite y session fork |

### 1.2 TUI (copiar estructura real)
| Capacidad | Módulo | Mejora |
|---|---|---|
| Leader `Ctrl+X`, palette `Ctrl+P` | `tui/keymap.rs` | Keymap declarativo en settings por capas |
| Diff vim: `j/k`, `]`, `[`, `n/p`, `b`, `s`, `d`, `v`, `f`, `m`, `?` | `tui/diff.rs` | Diff con SHA y firma local |
| Cola de prompts `<leader>q`, `ctrl+u`, `ctrl+d` | `tui/queue.rs` | **HECHO** |
| Tabs de sesión, `<leader>w`, `ctrl+shift+t`, `<leader>l` | `tui/tabs.rs` | Métricas por tab |
| Picker de subagentes (`down`, `right`, `left`, `up`) | `tui/agents.rs` | Coste por rama |
| `<leader>t` terminal, `<leader>s` status, `<leader>x` export | `tui/terminal.rs`, `tui/status.rs` | Sin dependencias nativas |
| 27 diálogos (ver `.team/MASTER-PARITY.md` J1-J27) | `tui/overlays.rs` | Diálogos genéricos reutilizables |
| Animaciones: spinner, fade, shimmer, tab-pulse, logo, upsell-art | `tui/anim.rs` | **Parcial**: splash + shimmer hechos |
| `@archivo:rango`, `!shell`, `/btw`, `/models`, `/agents` | `tui/composer.rs` | **HECHO** |

### 1.3 Servidor/API
- 195 operaciones con contrato OpenAPI → crecer de 26 a 195 con parity tests por lote (config, session, pty, mcp, fs, vcs, worktree, event).
- SSE `/api/event` con `Last-Event-ID` y heartbeat.
- Auth Basic efímero, CORS, UI estática, errores tipados.
- **Mejora**: fail-closed, sin telemetría, SQLite 0600, `region_supported`.

### 1.4 Herramientas/codemode
- Registry con esquemas, permisos allow/ask/deny, hooks before/after.
- Code Mode con `execute`: **HECHO** en Rust puro (`aflyx code`) con bindings `read_file/list_dir/glob/grep/write_file/run_shell/search`, sandbox, presupuesto de salida y pasos.
- **Mejora**: sin JS, sin `Bun.write`, sin directorios nativos (`.opencode/tools/`, `node_modules/.bin`) que puedan ejecutar binarios arbitrarios.

## FASE 2 — DSH (lo que diferencia a DeepSeek Harness de OpenCode)

| Capacidad DSH | Acción en AflyxCode | Mejora |
|---|---|---|
| Cordis: todo es plugin, perfiles, `--patch`, `--dump-config` | Plugins TOML + Creator mode: **HECHO** (`aflyx plugins|skills new/list`) | Sin npm/pnpm; error de plugin faltante = aviso, no arranque roto |
| PTC runtime: el modelo escribe un programa con bindings tipados | Code Mode Rust: **HECHO** | Sandbox de workspace + presupuestos |
| Trajectory view: turnos, tools, payloads, tiempos | `tui/trajectory.rs` sobre `/v1/events` | Firma local y filtro por hunk |
| Creator mode: el agente crea plugins y los instala | `aflyx plugins new` + tool `plugin.create` | Validación estricta `plugin.toml` |
| Subagentes que invocan Claude/Codex y mensajería bidireccional | `agents/messaging.rs` | Sin logs de sesión upload; permits explícitos |
| Agent teams (8→16), tareas programadas | `agents/teams.rs` + `scheduler` | Memoria acotada y auditoría |
| 5 perfiles: Desktop/Web/headless/SDK/ACP | Perfiles en `settings.toml` | Un binario para todos |
| **Debilidad explotada**: logs de sesión suben por defecto | Cero telemetría | **HECHO** |
| **Debilidad explotada**: lecturas/red sin sandbox | Sandbox fail-closed | **HECHO** |
| **Debilidad explotada**: `--patch` con entries inexistentes rompe arranque | Degradación elegante | **HECHO parcial** |
| **Debilidad explotada**: developer preview con breaking changes | Contrato versionado + semver | Pendiente |

## FASE 3 — Hermes Agent (lo que lo diferencia de los anteriores)

| Capacidad Hermes | Acción en AflyxCode | Mejora |
|---|---|---|
| Learning loop: crea skills, las automejora | `skills/learning.rs` con consentimiento | Borrado real y auditoría |
| Memoria FTS5 + perfil de usuario (Honcho) | `memory/mod.rs` | Sin servicio externo |
| `journey` Star Map animado | `tui/progress.rs` | **HECHO** (barras simples) → mejorar con animación |
| `curator`: poda/consolida skills | `skills/curator.rs` | Revisión local programable |
| `checkpoints`: shadow-git antes de write/patch/shell | `repo/checkpoints.rs` | Undo semántico por tool-call |
| `insights`: tokens, coste, patrones | `metrics.rs` | **Parcial** (RAM/disco/tokens) |
| `monitoring`: salud redactada, OTLP, content-free | `monitoring.rs` | Nunca enviar prompts |
| `kanban` durable con claim atómico | `orchestrator.rs` + `store.rs` | **Parcial** |
| Gateway: Telegram/Discord/Slack/WhatsApp/Signal/Email | `channels/mod.rs` | Token de conexión separado |
| 6 backends de terminal (Docker/SSH/Modal/Daytona/Vercel) | `backends/mod.rs` | Solo bajo demanda |
| `moa` y `fallback` de proveedores | `router.rs` | **Parcial** |
| `secrets` Bitwarden/1Password y `egress` firewall | `secrets.rs`, `egress.rs` | Sin credenciales en config |
| **Debilidad explotada**: Python+Node+FFmpeg→pesado y antivirus | Binario Rust único | **HECHO** |
| **Debilidad explotada**: TUI es subproceso Node | TUI nativa Rust | **HECHO** |

## FASE 4 — Resto de competidores (lo que cada uno aporta)

| Competidor | Lo único | Acción | Mejora |
|---|---|---|---|
| ZCode | Ciclo de vida de subagentes (parked/stalled/lost, SendMessage/TaskStop) | `agents/subagents.rs` | Recuperación declarativa |
| Qwen Code | Agent Arena, workflows escritos por modelo, goals con verificador, voz+y vídeo | `arena.rs`, `workflow.rs`, `goals.rs`, `multimodal` | Sin daemon sin auth |
| Kimi Code | Video como input, `/mcp-config` conversacional, Tower | `multimodal/video.rs`, MCP wizard | OCR local, sin subir datos |
| Cline | Mismo core en todas las superficies, zen fire-and-forget, schedules export/import | `sdk`, `scheduler/export.rs` | Permisos denegados por defecto |
| Aider | Repo map, auto-commit por cambio, loop lint/test | `repo/map.rs`, `repo/git.rs` | Undo semántico |
| Codex CLI | Diff inline `two-face`, imágenes Kitty/iTerm2, `syntect`, app-server axum | `tui/diff.rs`, `tui/images.rs`, `server/` | Ya somos Rust; añadir lo que falta |
| Claude Code | Agent view, supervisor daemon, remote control, vim mode, marketplace | `supervisor/`, `remote/`, `tui/editor.rs` | Sin suscripción forzosa |
| Devin/Windsurf | Sandbox OS con filtro de dominios, sharing redactado | `security.rs` | Redacción de secretos al compartir |
| Copilot CLI | Token de conexión separado, LSP por repo | `server/auth.rs`, `lsp/` | Sin premium requests |

## FASE 5 — Explotación sistemática de debilidades (nuestra ventaja)

| Debilidad rival | Nuestra fortaleza | Estado |
|---|---|---|
| Logs de sesión upload (dsh) | Cero telemetría | HECHO |
| Daemon sin auth (Qwen/ZCode) | Token efímero + fail-closed | HECHO |
| Sandbox laxo / auto-aprobación (Cline/dsh) | allow/ask/deny por recurso | PARCIAL |
| Runtime Node/Bun/Python/Electron | Rust nativo, 7,5 MB | HECHO |
| Credenciales en claro (opencode.json, Hermes) | Solo entorno + secrets externos | PARCIAL |
| Vendor lock-in (Zen/Go, Claude, Kimi) | Catálogo neutral + BYOK + upgrade del proveedor | HECHO |
| Breaking changes (dsh preview) | Contrato versionado | PENDIENTE |
| Marketplace sin confianza | Trust levels + auditoría | PENDIENTE |
| Cobro solo con Stripe | QvaPay desde Cuba | PENDIENTE |

## Orden de ejecución (sin saltos)

1. **Cerrar CLI/TUI de OpenCode** (FASE 1): contrato, diálogos, keybinds, export, terminal, replay.
2. **Cerrar DSH** (FASE 2): trajectory, creator tool, mensajería, perfiles.
3. **Cerrar Hermes** (FASE 3): learning, curator, checkpoints, insights, canales.
4. **Cerrar único de cada rival** (FASE 4): arena, workflows, goals, video, vim, supervisor.
5. **Explotar debilidades** (FASE 5): telemetría, auth, sandbox, secretos, lock-in, versionado, cobro.
6. Gate final: matriz `.team/MASTER-PARITY.md` con 144 capacidades en verde + auditoría + diseño.

## Regla de oro

Una capacidad solo se marca HECHO cuando: (1) mismo comportamiento y estructura que el rival, (2) implementado en Rust, (3) mejora explícita documentada, (4) test que la cubre, (5) code review y auditoría aprobadas.
