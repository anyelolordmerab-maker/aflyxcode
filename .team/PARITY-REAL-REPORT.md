# Informe REAL de paridad: qué funciona ya en el binario, qué falta y qué mejoramos

> Fecha: 2026-12-09. Verificado ejecutando el binario real (`tests/cli_real.rs`) y con tests de render sobre el buffer de Ratatui. Binario: `target/release/aflyx`, 7.813.200 B.

## A. Igual y FUNCIONAL ya en el binario (evidencia: tests de integración reales)

| Capacidad | Rival de origen | Evidencia real |
|---|---|---|
| `--help` con comandos `settings/new/port/reverse/diff/plugins/skills/agent/checkpoint/code/tui` | OpenCode + DSH + Cline | `help_expone_la_cli_completa` |
| Settings por capas (bundled→global→proyecto→flag→env), `settings show/set/theme`, JSON y redacción | OpenCode `cli.json` | `settings_por_capas_y_persistencia_reales` |
| Temas JSON `defs`/`theme`, keybinds, `settings theme` | OpenCode | `settings themes`, `theme nord` persistido |
| Catálogo con nombres nativos, `region_supported`, upgrade Zen→Go | OpenCode/Zen | `catalogo_opencode_zen_y_upgrade_reales` |
| Error 429/cuota → ruta de upgrade del proveedor | OpenCode/Qwen | test `detects_plan_limit` + CLI `settings quota` |
| Code Mode: intérprete sandboxed, tools tipados, presupuestos, `aflyx code` | OpenCode `execute` + DSH PTC | `codemode_ejecuta_programa_real_con_sandbox` |
| Creator mode: `aflyx plugins new/list`, `skills new/list`, manifiestos validados | DSH Creator mode | `creator_mode_genera_plugin_y_skill_validos` |
| Plantillas `aflyx new` (5), smoke offline | propio | `plantillas_generan_proyecto_y_checkpoints_funcionan` |
| Checkpoints shadow-git: `status/list/snapshot/rollback/prune/clear`, auto antes de shell, `/undo` | Hermes/Cline | test real con archivo modificado y rollback verificado |
| Subagentes: estados, SendMessage/TaskStop, watchdog, persistencia SQLite, notificaciones | DSH/ZCode | tests de `agent_pool.rs` + `aflyx agent providers` |
| SSE `/v1/events/stream`: `Last-Event-ID`, `id/data`, heartbeat, alias `/v1/event`, filtro | OpenCode `/api/event` | test `sse_tests::last_event_id_reanuda_desde_cursor` |
| Chat en TUI: mensajes user/assistant, cola, spinner, `Esc` interrumpe, `/rewind`, JSONL | OpenCode/Claude | tests de render + chat en `tui.rs` |
| Markdown + resaltado (rust/toml/json/bash/diff), tablas y enlaces | OpenCode/Codex/Cline | tests `renderiza_tabla_y_enlace`, `colorea_bloque_diff` |
| Imágenes inline: Kitty/iTerm2/Sixel, fallback halfblocks, `/image`, `/images`, chips `[Image #N]`, Esc | Codex/Claude/Kimi | test de render real de imagen en TestBackend |
| Terminal PTY persistente: `Ctrl+X t`, múltiples PTY, selector, resize, detach, replay, export | OpenCode `<leader>t` | tests `abre_shell_y_recibe_salida`, `resize_actualiza_tamano` |
| Diff estilo GitHub con colores, hunks y navegación vim `j/k/g/G/]/[/n/p` | OpenCode | tests de diffview + render |
| TUI responsive real 40/50/70/95 columnas (Termux incluido) | propio (supera) | `render_termux_40x16_sin_desbordes` |
| Reverse de ELF/PE/Mach-O, port con rust-anything, attach de plugins/skills por entorno | propio | `agentes_y_reverse_reales` |
| Install aislado `~/.local/aflyxcode` con `current`, SHA-256 y rollback | propio | `scripts/install-termux.sh` verificado |

**113 tests** en verde: 67 unitarios CLI + 39 daemon + 7 de integración real. Clippy limpio. CI verde en Linux/macOS×2/Windows.

## B. Lo que FALTA para paridad exacta (no lo daré por hecho)

| Capacidad | Rival | Estado real |
|---|---|---|
| Sidebar/estado tipo OpenCode con proveedor, modelo, scopes, permisos, tokens, coste, branch, MCP, skills, subagentes, terminal, journal | OpenCode `status-bar.tsx` + `session-sidebar.tsx` | **FALTA** (tenemos barra inferior parcial) |
| Streaming de tokens en vivo desde SSE al chat | OpenCode/Claude/DSH | **FALTA** (chat espera respuesta completa) |
| Voz: dictado y TTS | Claude/Qwen/Aider | **FALTA** |
| Vídeo real en terminal (reproductor/frames) | Kimi/Qwen | **PARCIAL** (solo primer fotograma vía ffmpeg + OCR opcional) |
| LSP (hover, definition, references, diagnostics) | Qwen/Copilot/Kilo | **FALTA** |
| ACP stdio completo | Kimi/Qwen/OpenCode | **PARCIAL** (`acp-probe`) |
| Contrato 195 operaciones | OpenCode | **PARCIAL** (26 rutas) |
| Agent view con attach/logs/stop/respawn y pairing remoto | Claude/OpenCode | **FALTA** |
| Vim mode con text objects | Claude | **FALTA** |
| 27 diálogos completos y 13 animaciones | OpenCode | **PARCIAL** (~13 diálogos; splash/shimmer/spinner) |
| Auto-skills/curator y memory FTS5 | Hermes/Qwen | **FALTA** |
| Marketplace y cobro QvaPay implementados | Kimi/Cline + propio | **FALTA** (spec lista) |

## C. Donde YA mejoramos a la competencia (explicable sin marketing)

1. **Rust nativo, 7,5 MB** frente a 200–281 MB con Node/Bun/Python/Electron.
2. **Cero telemetría y fail-closed**: no hay upload de sesiones (dsh lo hace), daemon con token efímero (Qwen/ZCode lo dejan abierto), SQLite 0600.
3. **Un solo binario para 6 plataformas** con el mismo código y contrato.
4. **Toolchain exclusiva**: `new | port | reverse | diff | code` en un ejecutable.
5. **Cumplimiento desde Cuba**: catálogo neutral, BYOK, nombres del proveedor, upgrade lo paga el proveedor, modelo QvaPay sin Stripe.
6. **Instalación aislada con rollback** sin tocar otros agentes.
7. **Code Mode sin JS**: intérprete Rust con sandbox de workspace y presupuestos, frente al sandbox Node de OpenCode/DSH.

## D. Siguiente bloque acordado (después de cerrar C14)

**Sidebar/estado tipo OpenCode**, con los datos que hoy no se ven en el chat:

- Panel lateral con: proveedor/modelo y estado, scopes y modo de permisos, tokens/coste/contexto, RAM/disco, branch y ruta, MCP conectado, skills y plugins cargados, subagentes (árbol con estado y coste), cola de prompts, checkpoints, PTY abiertas, imágenes cargadas, último evento SSE y salud del daemon.
- Toggle con `<leader>b`, foco con `<leader>left/right`, redimensionable, y versión compacta para 40 columnas en Termux.
- Debe ser **idéntico en información y estructura** a OpenCode, añadiendo después mejoras propias (datos locales y sin telemetría) con propuesta y aprobación.

Después: streaming SSE→chat, voz y vídeo real, LSP, ACP completo y contrato crecido.
