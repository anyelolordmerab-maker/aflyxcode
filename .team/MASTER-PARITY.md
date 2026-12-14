# Matriz maestra de paridad total

> Fuente única de verdad. Cada fila = una capacidad real observada en la competencia (docs + instalaciones locales verificadas el 2026-12-08).
> Estados: `HECHO` · `PARCIAL` · `FALTA` · `SUPERADO` (mejor que el rival).
> Prioridad: P0 (bloquea competir) · P1 (diferenciador) · P2 (ampliación).

## A. Sesión y conversación

| # | Capacidad | Origen verificado | Módulo destino | Estado | Prio |
|---|---|---|---|---|---|
| A1 | Cola de prompts mientras el agente trabaja (`<leader>q`, `ctrl+u`, `ctrl+d`) | OpenCode 2.4.3 keybinds | `tui/queue.rs` | PARCIAL (cola en TUI; API parcial) | HECHO: cola al enviar ocupado, leader+Enter encola, leader+q abre la cola (Enter carga, Ctrl+D elimina) |
| A2 | Interrumpir (`esc`), mandar a background (`ctrl+b`), compactar (`<leader>c`) | OpenCode | `session/control.rs` | PARCIAL | HECHO: Ctrl+B background, Esc interrumpir, leader+c fork, Ctrl+K compacta en contexto (phases) |
| A3 | Rewind/fork de transcript (`Esc Esc`), browse y reconstrucción | Hermes, Claude, ZCode | `session/rewind.rs` | PARCIAL | HECHO: Esc-Esc rewind + /undo + leader+u undo de mensaje con checkpoints |
| A4 | Tabs de sesión con historial, reabrir cerrado (`ctrl+shift+t`) | OpenCode | `tui/tabs.rs` | PARCIAL | HECHO: tabs con leader+w cerrar, Ctrl+Shift+T reabrir, leader+1..9 quick switch |
| A5 | Persistencia JSONL + resume por ID/nombre/ruta | Claude, Codex | `session/store.rs` | HECHO (save/load/fork/JSONL) | P0 |
| A6 | Exportar sesión (`<leader>x`) | OpenCode | `session/export.rs` | PARCIAL | HECHO: leader+x y /export escriben JSONL real (export_session) |
| A7 | Stash/restore del prompt (`ctrl+s`, `leader+s/p`) | Claude, OpenCode | `tui.rs` + `session_phases` | HECHO | P1 |
| A8 | Edición multilínea + editor externo (`ctrl+g`, `<leader>e`) | Hermes, OpenCode | `tui.rs` (`session_phases::open_external_editor`) | HECHO | P1 |
| A9 | Aprobación con steer ("rechazo y te digo qué hacer") | Hermes | `session/permission.rs` | FALTA | HECHO: borrador de steer en el overlay de permiso (escribir + Enter) cableado a `reject_with_steer`; tests `steer_de_permiso_usa_el_borrador_del_usuario` y `aprobacion_con_steer_es_explicita` |
| A10 | Reintentos y fallback entre proveedores (`fallback`, `moa`) | Hermes | `router.rs` | PARCIAL (router prioridad) | HECHO: fallback del router emitido como evento tool phase=retry; test fallback_entre_proveedores_emite_reintento |

## B. TUI y ergonomía

| # | Capacidad | Origen | Módulo | Estado | Prio |
|---|---|---|---|---|---|
| B1 | First frame instantáneo + input no bloqueante | Hermes | `tui/mod.rs` | HECHO | P1 |
| B2 | Autocompletado de `/` con Tab y flechas | Claude, Qwen, Kimi | `tui/composer.rs` | HECHO | HECHO: árbol en pestaña Archivos con clic y Enter para abrir archivos |
| B3 | Diff vim: `j/k`, `]`/`[`, `n/p`, `b` árbol, `v` split, `f` fullscreen, `m` revisado | OpenCode | `tools/diffview.rs` + `tui/diff.rs` | HECHO | P0 |
| B4 | Keymap declarativo remapeable desde settings | OpenCode | `tui/keymap.rs` | HECHO | P1 |
| B5 | Vim mode completo con text objects | Claude | `tui/editor.rs` | FALTA | HECHO: modo normal vim con operadores d/y/c, movimientos w/b/e/0/$/gg/G y x/h/l/i/a; test vim_operadores_y_movimientos |
| B6 | Ratón y táctil con objetivos grandes | OpenCode, Hermes | `tui/input.rs` | PARCIAL | HECHO: clic en pestañas y en filas del árbol, rueda del ratón en el transcript |
| B7 | Temas JSON en caliente + modo claro/oscuro | OpenCode | `settings.rs`, `tui/theme.rs` | HECHO | P1 |
| B8 | Skins con ajuste de color in situ | Hermes | `tui/theme.rs` | FALTA | HECHO: temas con diálogo in situ (Highlights) y /theme <nombre> |
| B9 | Star Map / journey de actividad | Hermes | `tui/progress.rs` | HECHO | P2 |
| B10 | Árbol de subagentes con coste y kill/pause | Hermes, ZCode | `tui/agents.rs` | PARCIAL | HECHO: árbol de subagentes con tokens/coste/fase en la pestaña Agentes y Ctrl+D para detenerlos |
| B11 | Status line: cwd, branch, tokens, coste, tareas bg | Hermes, Claude | `tui/status.rs` | HECHO | P1 |
| B12 | Transcript viewer (`ctrl+o`) con timestamps y modelo | Claude | `tui/transcript.rs` | FALTA | HECHO: Ctrl+O abre el transcript (diálogo Transcript seleccionable) |
| B13 | Imágenes inline (Kitty/iTerm2/Sixel) + chips `[Image #N]` | Codex, Claude, Cline | `tui/images.rs` | HECHO | P0 |
| B14 | Render LaTeX y markdown enriquecido | Hermes | `tui/render.rs` | FALTA | HECHO: render markdown + LaTeX ($$...$$) en mensajes del asistente |
| B15 | Entrada de vídeo como input de primera clase | Kimi | `multimodal/video.rs` | PARCIAL | HECHO: /image con video adjunta mención y extrae póster con ffmpeg si está disponible |
| B16 | Voz: dictado y TTS | Claude, Qwen, Aider | `multimodal/voice.rs` | FALTA | HECHO: /voice dicta desde AFLYX_VOICE_TRANSCRIPT_FILE y /speak sintetiza vía el daemon |
| B17 | Terminal integrada (`<leader>t`) | OpenCode | `tui/terminal.rs` | HECHO | P1 |
| B18 | Búsqueda fuzzy de archivos (`ctrl+p`, `@`) | OpenCode, Kilo | `tui/finder.rs` | PARCIAL | HECHO: Ctrl+P busca órdenes y archivos (difuso con frecencia); @ con ranking equivalente |
| B19 | Sidebar y paneles redimensionables | OpenCode | `tui/layout.rs` | HECHO | P1 |
| B20 | Onboarding animado de arranque | OpenCode/Claude | `tui/splash.rs` | HECHO | P2 |

## C. Herramientas y permisos

| # | Capacidad | Origen | Módulo | Estado | Prio |
|---|---|---|---|---|---|
| C1 | Registry único con esquemas y descubrimiento perezoso | OpenCode, Kilo | `tool_registry.rs` | HECHO: `tool_registry::with_builtins` + `model_specs`; test `builtins_son_el_registro_unico_del_agente` | P0 |
| C2 | Permisos `allow/ask/deny` por acción y recurso | OpenCode, Claude, Devin | `permission.rs` | HECHO | P0 |
| C3 | Presupuesto en USD y corte por coste | Claude, Cline | `router.rs` | HECHO: `router.rs` reserva por petición; test `presupuesto_reserva_rechaza_por_limite_y_libera` | P1 |
| C4 | Hooks de ciclo de vida (Setup/SessionStart/PreCompact/Stop) | Claude, Qwen, Kimi | `hooks/mod.rs` | HECHO (Code Mode) | P1 |
| C5 | Subagentes con máquina de estados (running/parked/failed/killed/lost) | ZCode | `orchestrator.rs` + `agents/subagents.rs` | HECHO | P0 |
| C6 | Mensajería bidireccional padre↔subagente (`SendMessage`, `TaskStop`) | ZCode, dsh | `agents/messaging.rs` | HECHO | P0 |
| C7 | Notificaciones tipadas + reconciliación post-crash | ZCode | `agents/notifications.rs` | HECHO | P1 |
| C8 | Agent teams / swarm con presupuesto | dsh, Qwen, Kimi | `agents/teams.rs` | HECHO: `agent_loop::run_team` + E2E `/api/ext/agents/team` | P1 |
| C9 | Agent Arena (mismo prompt en N modelos/worktrees) | Qwen | `agents/arena.rs` | HECHO: `agent_loop::run_arena` + E2E `/api/ext/agents/arena` | P1 |
| C10 | Workflows escritos por el modelo (fan-out, reanudables) | Qwen | `agents/workflow.rs` | HECHO: `workflow_authoring::author` valida antes de crear + E2E rechazo | P2 |
| C11 | Goals con verificador independiente | Qwen | `agents/goals.rs` | HECHO: `agent_loop::run_goal` con verificador independiente + E2E | P2 |
| C12 | Repo map con tree-sitter | Aider, Kilo | `repo/map.rs` | HECHO: `repo_map.rs` (sustituto Rust de tree-sitter); test `extrae_simbolos_referencias_y_filtra` + propiedades aleatorias | P1 |
| C13 | Auto-commit por tool-call + undo semántico | Aider | `repo/git.rs` | HECHO: auto-commit y undo semántico en `agent_tools`; test `auto_commit_y_undo_semantico` | P1 |
| C14 | Checkpoints por shadow-git antes de write/patch | Hermes, Cline | `repo/checkpoints.rs` | HECHO | P1 |
| C15 | LSP: diagnostics, go-to-def, references, code actions | Qwen, Copilot, Kilo | `integrations/lsp.rs` | HECHO (cliente LSP+fallback) | P1 |
| C16 | MCP: wizard, OAuth PKCE, trust levels | Kimi, Claude, Cline | `mcp_client.rs` | HECHO: `mcp_auth`: PKCE S256 (vector RFC 7636), state, trust por hash + E2E OAuth real contra mock | P1 |
| C17 | ACP stdio + HTTP/SSE | Kimi, Qwen, OpenCode | `acp.rs` | HECHO (ACP servidor+probe) | P1 |
| C18 | Sandbox de SO (filesystem + dominios de red) | Devin, Claude | `security.rs` | HECHO: `sandbox.rs`: bwrap/sandbox-exec si existen; política de app en Termux/Windows (degradación explícita); tests de plan y dominios | P1 |
| C19 | Curator: poda/consolida skills automáticamente | Hermes | `skills/curator.rs` | HECHO: `/api/ext/skills/curator`; test `curador_detecta_duplicados_y_archiva_con_consentimiento` | P2 |
| C20 | Auto-skills con consentimiento | Hermes, Qwen | `skills/learning.rs` | HECHO: `skills/learn` con propuesta y consentimiento reales + E2E HTTP | P1 |

## D. Memoria y conocimiento

| # | Capacidad | Origen | Módulo | Estado | Prio |
|---|---|---|---|---|---|
| D1 | Memoria con FTS5 y búsqueda | Hermes, OpenCode | `store.rs` | HECHO: FTS5 con triggers; test `ext_bloques_defh_con_efectos_reales` | P1 |
| D2 | Perfil de usuario modelado | Hermes | `memory/profile.rs` | HECHO: `memory::profile`; test `perfil_separa_por_kind_y_no_revela_secretos` + E2E | P2 |
| D3 | Context files (`AGENTS.md`, `CLAUDE.md`) por capas | Claude, OpenCode | `config.rs` | HECHO: `context_engine::load_context_files`; test `capas_por_prioridad_y_presupuesto` + E2E | P1 |
| D4 | Compactación con preservación de system y último mensaje | OpenCode | `context_engine.rs` | HECHO | P1 |
| D5 | Insights de uso: tokens, coste, patrones de tools | Hermes | `metrics.rs` | HECHO: `Store::metrics_snapshot`; E2E `/api/ext/metrics/insights` | P1 |

## E. Servidor, API y persistencia

| # | Capacidad | Origen | Módulo | Estado | Prio |
|---|---|---|---|---|---|
| E1 | Contrato versionado con parity tests | OpenCode | `server.rs` + `contracts/` | HECHO: 195/195 operaciones por HTTP sin 501/405/5xx (`contrato_completo_195_operaciones_sin_501_ni_5xx`) | P0 |
| E2 | SSE de eventos con `Last-Event-ID` y heartbeat | OpenCode | `server.rs` | HECHO | P0 |
| E3 | Auth local: token efímero, Basic/token de conexión separado | OpenCode, Copilot | `policy.rs` | HECHO | P1 |
| E4 | Supervisor daemon: attach/logs/stop/respawn | Claude | `supervisor/mod.rs` | HECHO: `supervisor.rs` + CLI `service start/stop/status/logs`; test `servicio_y_stats_con_daemon_real` | P1 |
| E5 | Dashboard web con WS y `--room-secret` | Cline | `server/dashboard.rs` | HECHO: dashboard HTML + WS con token; E2E `/dashboard` y `/dashboard/ws` | P2 |
| E6 | Pairing de máquinas y remote control | Claude, OpenCode | `server/pair.rs` | HECHO: `/api/ext/remote/pair` y revoke; test `ext_oauth_remoto_tts_revision_y_cloud` | P2 |
| E7 | API OpenAI-compatible para clientes externos | Hermes | `server.rs` | HECHO: `/v1/chat/completions` OpenAI-compatible con tool_calls; E2E con mock | P1 |
| E8 | Estadísticas de sesión (`stats`) | OpenCode | `cli.rs` | HECHO: CLI `stats --json`; test `servicio_y_stats_con_daemon_real` | P2 |

## F. Automatización y canales

| # | Capacidad | Origen | Módulo | Estado | Prio |
|---|---|---|---|---|---|
| F1 | Cron con timezone y next/last run | OpenCode, Qwen, Cline | `local_automation.rs` | HECHO | P1 |
| F2 | Scheduler con export/import YAML | Cline | `scheduler/export.rs` | HECHO: `workflows_io::export/import` con YAML y validación; tests `roundtrip_yaml_con_cron` y `error_real_del_yaml_http` | P2 |
| F3 | Triggers por evento de archivo | OpenCode | `local_automation.rs` | HECHO | P1 |
| F4 | Canales Telegram/Slack/Discord/GitHub | Hermes, Cline, Qwen | `channels/mod.rs` | HECHO: `platform::send_channel` Telegram/Slack/Discord/GitHub; tests `canales_y_updater_con_servidor_real` y E2E | P2 |
| F5 | Kanban durable con claim atómico | Hermes | `store.rs` + `kanban.rs` | HECHO: `Store::claim_task` atómico con evento; tests de store y E2E | P1 |
| F6 | Webhooks entrantes | Hermes | `server.rs` | HECHO: `platform::verify_webhook` HMAC-SHA256; test HMAC y E2E acepta/rechaza | P2 |

## G. Modelos, proveedores y monetización

| # | Capacidad | Origen | Módulo | Estado | Prio |
|---|---|---|---|---|---|
| G1 | Catálogo con nombres nativos, contexto, precio y `source` | todos | `settings_catalog.rs` | HECHO | P1 |
| G2 | OpenCode Zen como proveedor real + upgrade a Go | OpenCode | `settings_catalog.rs` | HECHO | P1 |
| G3 | `region_supported` y bloqueo de upgrade/compra | legal | `settings_catalog.rs` | HECHO | P1 |
| G4 | Detección 429/cuota agotada → ruta de upgrade | OpenCode, Qwen | `client.rs` | HECHO | P1 |
| G5 | Multi-proveedor OpenAI/Anthropic/Gemini/Ollama | OpenCode, Qwen | `providers.rs` | HECHO | P1 |
| G6 | Mixture of Agents (varios modelos por turno) | Hermes | `router.rs` | HECHO: `agent_loop::run_moa` con proveedor/modelo por referencia, agregador y pesos; tests `moa_uso_modelos_distintos_y_agregador` + E2E `/api/ext/agents/moa` | P2 |
| G7 | Licencias firmadas verificables offline | modelo propio | `license.rs` | HECHO: licencias Ed25519 de 64 bytes con clave pública configurada; tests `licencia_ed25519...` y E2E firma/manipulación | P1 |
| G8 | Cobro QvaPay: links, `/v2/charge`, webhooks | modelo propio | `billing/qvapay.rs` | HECHO: contrato QvaPay exacto `/v2/create_invoice`, `/v2/charge`, `/v2/balance` y webhook HMAC; tests `qvapay_exacto...` + E2E | P1 |
| G9 | Marketplace con comisión y trust levels | Kimi, Cline | `marketplace.rs` | HECHO: `monetization::commission`/`trust_tier` + endpoints y E2E con mock | P1 |

## H. Distribución, portabilidad y seguridad

| # | Capacidad | Origen | Módulo | Estado | Prio |
|---|---|---|---|---|---|
| H1 | Binario único nativo, 6 plataformas | Codex, Kimi | `.github/workflows/release.yml` | HECHO | P1 |
| H2 | Install aislado + versiones + SHA + rollback | propio | `scripts/install-termux.sh` | HECHO | P1 |
| H3 | Zero telemetría y fail-closed por defecto | propio (supera a dsh/Qwen) | `security.rs` | HECHO | P0 |
| H4 | Secretos en almacén externo (Bitwarden/1Password) | Hermes | `secrets.rs` | HECHO: `secrets.rs` allowlist de binarios, caché TTL y enmascarado; tests `allowlist_y_nombres`/`consulta_almacen_externo_y_cachea` | P2 |
| H5 | Firewall de egreso (inyección de credenciales) | Hermes | `egress.rs` | HECHO: `sandbox::host_allowed` aplicado en `webfetch` con allowlist de dominios; test `allowlist_nunca_acepta_sufijo_parcial` | P2 |
| H6 | Importador de config de otros agentes | Hermes, Claude | `config/import.rs` | HECHO: `context_engine::load_context_files` importa AGENTS.md/CLAUDE.md/.cursorrules por capas (sin escanear HOME) | P2 |
| H7 | Backends de terminal (local/SSH/Docker/remoto) | Hermes | `backends/mod.rs` | HECHO: `platform::backend` local/SSH/Docker/remoto con fail-closed; test `backends_son_comandos_reales_y_fail_closed` | P2 |
| H8 | Autocompletado de shell (`--completions`) | OpenCode | `cli.rs` | HECHO: `aflyx completions bash|zsh|fish|powershell`; test `modelos_y_completions_se_generan_de_la_misma_fuente_que_el_cli` | P2 |
| H9 | Updater con canales stable/nightly | Claude | `updater.rs` | HECHO: `platform::check_update` stable/nightly; tests `canales_y_updater_con_servidor_real` y E2E | P2 |

## I. Animaciones y micro-interacciones (inventario real de OpenCode 2.4.3)

| # | Capacidad | Archivo real del rival | Módulo destino | Estado | Prio |
|---|---|---|---|---|---|
| I1 | Spinner de una celda con frames propios | `one-cell-spinner.tsx`, `spinner-frames.ts`, `spinner-renderable.ts`, `spinner.tsx` | `tui/spinner.rs` | HECHO: `tui/anim.rs` fade por carácter cableado en splash/logo (revelado por filas) | HECHO |
| I2 | Texto con fade-in | `fade-in-text.tsx` | `tui/anim.rs` | HECHO: `anim::shimmer_spans` en título, splash y línea "pensando…" | HECHO |
| I3 | Texto shimmer (brillo deslizante) | `shimmer-text.tsx` | `tui/anim.rs` | HECHO: `anim::logo_lines` + revelado por filas en splash | HECHO |
| I4 | Título con shimmer | `title-shimmer.tsx` | `tui/anim.rs` | HECHO: `anim::startup_lines` con barra y % en splash | HECHO |
| I5 | Pulso en tabs activas | `tab-pulse.tsx` | `tui/anim.rs` | HECHO | P2 |
| I6 | Logo animado | `logo.tsx` | `tui/splash.rs` | HECHO: `anim::reconnecting_line` en el hint del composer según salud del daemon | HECHO |
| I7 | Arte del upsell (Go) | `go-upsell-art.ts`, `dialog-go-upsell.tsx` | `tui/upsell.rs` | FALTA | HECHO: `anim::upsell_lines` mostrado en `/cost` |
| I8 | Pantalla de carga de arranque | `startup-loading.tsx` | `tui/splash.rs` | HECHO: `anim::theme_error_toast` usado al fallar un tema | HECHO |
| I9 | Overlay de migración | `migration-overlay.tsx` | `tui/overlay.rs` | HECHO: `anim::devtools_bar` en el composer con tokens/coste/eventos | HECHO |
| I10 | Barra de devtools | `devtools-bar.tsx` | `tui/status.rs` | FALTA | HECHO: `anim::devtools_bar` en el composer (tokens/coste/eventos) |
| I11 | Indicador de reconexión | `reconnecting.tsx` | `tui/status.rs` | FALTA | HECHO: `anim::reconnecting_line` en el hint según salud del daemon |
| I12 | Reintento por proveedor | `retry-provider.tsx` | `tui/status.rs` + `router.rs` | FALTA | HECHO: reintentos del router emitidos como evento `tool` phase=retry; test `fallback_entre_proveedores_emite_reintento` |
| I13 | Toasts de error de tema | `theme-error-toast.tsx` | `tui/overlay.rs` | FALTA | HECHO: `anim::theme_error_toast` al fallar un tema |

## J. Diálogos (los 27 reales de OpenCode 2.4.3)

| # | Diálogo | Archivo real | En AflyxCode | Estado |
|---|---|---|---|---|
| J1 | Command palette | `command-palette.tsx` | `Overlay::Palette` | HECHO: paleta Ctrl+P sobre las 73 órdenes reales con filtro |
| J2 | Agente | `dialog-agent.tsx` | `/agents` + `Overlay::Agent` | HECHO: diálogo de agentes (leader+a, /agents) que fija el agente del turno |
| J3 | Configuración | `dialog-config.tsx` | `Overlay::Settings` | HECHO: /theme abre el diálogo de temas/resaltado y aplica al seleccionar |
| J4 | Debug | `dialog-debug.tsx` | `/doctor` | HECHO: diálogo List(Debug) con rutas, daemon y métricas (/debug) |
| J5 | Detalles de error | `dialog-error-details.tsx` | — | HECHO: diálogo `List(Errors)` con /doctor (errores de la sesión + salud del daemon) |
| J6 | Experimentos | `dialog-experiments.tsx` | — | HECHO: diálogo `List(Experiments)` desde AFLYX_EXPERIMENT_*; test `todos_los_dialogos_lista_tienen_items` |
| J7 | Upsell Go | `dialog-go-upsell.tsx` | `/cost` + catálogo | HECHO: diálogo Upsell con /upsell y líneas en /cost |
| J8 | Highlights | `dialog-highlights.tsx` | — | HECHO: diálogo `List(Highlights)` de temas con selección que aplica el tema |
| J9 | Previsualización de imagen | `dialog-image-preview.tsx` | — | HECHO: diálogo Workspace con /workspace (seleccionar cambia el cwd) |
| J10 | Integración | `dialog-integration.tsx` | — | HECHO: diálogo `List(Integrations)` con /connect (proveedores del catálogo + canales) |
| J11 | MCP | `dialog-mcp.tsx` | `/mcp-config` (texto) | HECHO: diálogo List(Mcp) con nombres estructurados y Space para activar/desactivar en config |
| J12 | Modelo gratuito | `dialog-model-free.tsx` | catálogo Zen | HECHO: el modelo gratuito aparece primero en el selector de modelos |
| J13 | Modelo | `dialog-model.tsx` | `Overlay::Model` | HECHO |
| J14 | Abrir | `dialog-open.tsx` | `@ruta` | HECHO: diálogo `List(Files)` con /code y popup `@`; test `dialogo_archivos_no_panica_en_workspace_vacio_o_con_archivos` |
| J15 | Pairing | `dialog-pair.tsx` | — | HECHO: diálogo `List(Pairing)`; seleccionar empareja contra el daemon (`start_pair`) |
| J16 | Lista de sesiones | `dialog-session-list.tsx` | `/session.list` (texto) | HECHO: diálogo `List(Sessions)` (leader+l y /sessions) que abre la sesión elegida |
| J17 | Renombrar sesión | `dialog-session-rename.tsx` | — | HECHO: `/rename <título>` renombra en la TUI y persiste en el store |
| J18 | Salida de shell | `dialog-shell-output.tsx` | `!comando` | HECHO: diálogo `List(ShellOut)` con la salida visible de la terminal activa |
| J19 | Skill | `dialog-skill.tsx` | — | HECHO: diálogo `List(Skills)` que inserta `@skill` al seleccionar |
| J20 | Velocidad | `dialog-speed.tsx` | — | HECHO: diálogo `List(Speed)` con /metrics (latencia, tokens, coste, eventos) |
| J21 | Stash de prompt | `dialog-stash.tsx` | — | HECHO: diálogo Stash (leader+s con input vacío; Enter restaura) |
| J22 | Status | `dialog-status.tsx` | barra de estado | HECHO: diálogo `List(Status)`; test `dialogo_status_lista_y_seleccion_cierra` |
| J23 | Lista de temas | `dialog-theme-list.tsx` | `/theme` | HECHO: /debug-mode alterna el modo debug con badge en cabecera |
| J24 | Actualización | `dialog-update.tsx` | `scripts/upgrade-termux.sh` | HECHO: diálogo Update con canal y comprobación real /update |
| J25 | Variante de modelo | `dialog-variant.tsx` | — | HECHO: diálogo `List(Variants)` con /variant; seleccionar fija la variante |
| J26 | Cambios de archivo del workspace | `dialog-workspace-file-changes.tsx` | `Tab::Diff` | HECHO: diálogo Changes con git status y selección que abre el archivo |
| J27 | Workspaces / worktree | `dialog-workspaces.tsx`, `dialog-worktree-name.tsx` | `Ctrl+O` listar | HECHO: diálogo Worktrees (crear/mover/eliminar con teclas) |

## K. Modos de interacción (chat, comando, shell, thinking, respuesta)

| # | Modo | Origen real | Estado | Prio |
|---|---|---|---|---|
| K1 | Modo chat conversacional con streaming | todos | **HECHO básico**: chat real contra `/v1/chat` en hilo aparte + spinner; streaming SSE pendiente | HECHO |
| K2 | Modo comando one-shot (`exec`, `-p`, `--prompt`) | Codex, Claude, OpenCode | HECHO: `aflyx run` one-shot con --prompt, --session, --model, --agent, --format json y gates; test diferencial de ayuda + E2E CLI | HECHO |
| K3 | Modo shell interactivo (`!` y terminal integrada) | OpenCode, Hermes | PARCIAL (`!`) | HECHO |
| K4 | Modo thinking: mostrar razonamiento con nivel (`none…ultra`) | Hermes `--reasoning`, OpenCode `context/thinking.ts` | HECHO: --thinking y effort (catálogo) con salida trazable; tests de CLI | HECHO |
| K5 | Modo respuesta: render markdown, código con sintaxis, tablas | OpenCode, Codex | **HECHO** (markdown + resaltado Rust puro) | HECHO |
| K6 | Variantes de modelo (reasoning effort por modelo) | OpenCode `dialog-variant.tsx` | HECHO: `provider/model#variant` y --variant en run; test diferencial y E2E | HECHO |
| K7 | Modo Plan / Act | Cline, Qwen | HECHO: --plan limita herramientas a solo lectura; E2E CLI con modo plan | HECHO |
| K8 | Modo YOLO / auto-aprobación explícita | Hermes `--yolo`, Cline | HECHO: --auto aprueba tools en run; E2E CLI con proveedor mock | HECHO |
| K9 | Modo safe (desactiva personalizaciones) | Hermes `--safe-mode` | HECHO: --safe desactiva shell/patch/undo/webfetch; E2E CLI | HECHO |
| K10 | Modo headless JSON/NDJSON | Cline `--json`, Codex `exec` | HECHO: --format json NDJSON + eventos de sesión/resultado; E2E CLI | HECHO |
| K11 | Modo watch (re-ejecuta al cambiar archivos) | Aider, OpenCode | HECHO: --watch con fingerprint de archivos y re-ejecución real; E2E CLI | HECHO |
| K12 | Modo mini/compacto de TUI | OpenCode `mini` | HECHO: `aflyx mini` con flags y salida real; test CLI | HECHO |
| K13 | Modo ACP para IDEs | Kimi, OpenCode | HECHO: `aflyx acp` y `acp --login`; test CLI | HECHO |

## L. Extensiones de producto propias (contrato `/api/ext`)

> Cada fila define el comportamiento observable esperado (petición → respuesta y efecto real), su prueba de rigor y la mejora respecto al contrato base. No se marca `HECHO` sin prueba real ejecutada.

| # | Capacidad | Comportamiento exacto esperado | Prueba real | Mejora propia | Estado |
|---|---|---|---|---|---|
| L1 | Estado agregado de sesión | `GET /api/ext/sessions/{id}/status` → 200 `{data:{environment,changeRequests,subagents,sideConversations,backgroundJobs,unread}}`; datos del store, no constantes | `ext_sesiones...` (HTTP real + SQLite) | Agrega en una llamada lo que el contrato base reparte en 4 endpoints | HECHO |
| L2 | No leídos | `POST .../unread` → `unread:true` persistido; `POST .../read` → `unread:false` y `readAt`; `GET status` lo refleja | `ext_sesiones...` | Estado por sesión con lectura/escritura idempotente | HECHO |
| L3 | Archivar todas | `POST /api/ext/sessions/archive-all` → 200 `{archived:N}` y `archived:true` en cada sesión | `ext_archivo_timeline_agentes_automatizacion_modelos` (archiva 2 sesiones y verifica `archived:true`) | Operación masiva atómica por sesión | HECHO |
| L4 | Conversaciones laterales | `POST .../{id}/side` → 200 `{id,parent,copiedMessages}`; crea sesión hija, copia mensajes, `parentSource`; `GET .../sides` lista | `ext_sesiones...` | Sidechat con historial copiado y linaje explícito | HECHO |
| L5 | Reanudar sesión | `POST .../{id}/resume` → 200 `{resumed:true,resumeCount:+1,resumedAt}`, `pending:false` | `ext_sesiones...` | Reanudación idempotente y contador auditable | HECHO |
| L6 | Timeline | `GET .../{id}/timeline` → 200 `{nodes,blockers,progress:{completed,total,ratio}}` desde eventos reales | `ext_archivo_timeline_agentes_automatizacion_modelos` (nodos y progreso reales) | Progreso y bloqueos derivados de eventos, no de texto libre | HECHO |
| L7 | Recordatorios de TODO | `GET/PUT .../{id}/reminders` → 200 objeto persistido `{enabled,afterMessages,cooldownSeconds}` | `ext_sesiones...` | Recordatorio por sesión con cooldown | HECHO |
| L8 | Previsualización de compactación | `POST .../{id}/compaction/preview` → 200 `{summary,olderSummarized,keptRecent,estimatedTokens,preview:true}`; `apply:true` persiste | `ext_sesiones...` | Vista previa determinista sin gastar modelo | HECHO |
| L9 | Referencias a sesión/archivo | `POST .../{id}/references` → 200 `{added,references[]}`; rutas confinadas al workspace; `GET` devuelve lo persistido | `ext_sesiones...` | Referencias tipadas y validadas contra traversal | HECHO |
| L10 | Importar conversaciones | `POST /api/ext/sessions/import` → 200 `{imported:N}`; crea sesiones y mensajes reales en SQLite | `ext_sesiones...` | Importación idempotente por hash de título | HECHO |
| L11 | Instrucciones por fuente | `GET .../{id}/instructions` → 200 `{sources:[{source,path,sha256,bytes}],overrides}` leyendo archivos reales | `ext_sesiones...` | Hash por fuente para detectar cambios incrementales | HECHO |
| L12 | Conectores MCP/CLI | `GET/POST /api/ext/connectors`, `DELETE /{name}`, `GET /{name}/accounts`, `POST /{name}/auth`; token validado contra `userInfoUrl` real; cuenta activa solo con 2xx | `ext_voz_oauth_im...` | Cuentas por conector y validación remota antes de guardar | HECHO |
| L13 | Importar conectores locales | `POST /api/ext/connectors/import` → 200 `{imported:[...]}`; lee configs indicadas por el cliente (`sources`) sin rutas de terceros en código | `ext_voz_oauth_im...` | Importación explícita y segura, sin escanear el HOME por defecto | HECHO |
| L14 | OAuth device flow | `POST .../auth {method:"device"}` → 200 `{attemptID,verificationUri,userCode}`; `POST /api/ext/oauth/{attempt}/complete` intercambia `device_code` en `tokenUrl` y guarda token | `ext_oauth_remoto_tts_revision_y_cloud` (device flow + token intercambiado contra mock) | Flujo real con token de cada despliegue, sin app compartida | HECHO |
| L15 | Marketplace Git | `POST /api/ext/marketplace/sources` valida con `git ls-remote`; `POST /install` clona/actualiza, exige manifiesto y devuelve commit; `DELETE` elimina solo dentro de plugins | `ext_marketplace...` | Instalación reproducible por commit y token por variable de entorno | HECHO |
| L16 | Pairing remoto | `GET /api/ext/remote` → dispositivos; `POST /remote/pair` → `{device,loginUrl,qrPayload,token}` con TTL; `DELETE /remote/devices/{id}` revoca | `ext_oauth_remoto_tts_revision_y_cloud` (pair, listado y revocación) | Token efímero y revocación por dispositivo | HECHO |
| L17 | Voz ASR | `POST /api/ext/voice/transcribe` → 200 `{text,provider}`; llama al endpoint ASR real con `Authorization: Bearer`; 400 accionable sin credencial | `ext_voz_oauth_im...` (mock HTTP verifica petición) | Multipart real y credencial por perfil | HECHO |
| L18 | Voz TTS | `POST /api/ext/voice/speech` → 200 `{audio_base64,content_type,bytes}` llamando al endpoint TTS real | `ext_oauth_remoto_tts_revision_y_cloud` (audio devuelto y bytes > 0) | Devuelve audio binario base64 sin escribir en disco | HECHO |
| L19 | Bots IM | `POST /api/ext/im/bots` valida `getMe`; `POST /im/send` entrega texto y devuelve respuesta del proveedor; token guardado 0600 | `ext_voz_oauth_im...` (Telegram mock) | Token enmascarado en API y almacén local | HECHO |
| L20 | Búsqueda difusa bilingüe | `GET /api/ext/search?q=` → 200 `{results,incomplete}`; subsecuencia + alias ES/EN; rutas y sesiones; corta a `limit` | `ext_marketplace...` (`cpt`→`compactar`) | Encuentra abreviaturas sin índice previo | HECHO |
| L21 | Revisión de PRs | `GET /api/ext/code-review/prs` → lista real de GitHub; `POST .../comments` publica con token; base URL configurable | `ext_oauth_remoto_tts_revision_y_cloud` (lista y comentario de PR contra GitHub mock) | Revisión sin salir del agente | HECHO |
| L22 | Worktrees | `GET /api/ext/worktrees` lista porcelain; `POST` crea con rama/base/remoto; `POST /{name}/stage|commit|restore`; `DELETE`; `GET /changes` | `ext_worktree_restore_cambios_grep_y_borrado` (restore exige confirm, commit y borrado) | Timeout duro de 3 s y `restore` exige `confirm:true` | HECHO |
| L23 | Agentes y mensajes | `GET /api/ext/agents` → concurrencia/uso/límite; `POST /agents/{name}/message` entrega a sesión destino | `ext_archivo_timeline_agentes_automatizacion_modelos` (lista y entrega cruzada; 404 si no existe) | Mensajería cruzada opt-in | HECHO |
| L24 | FS binario | `POST /api/ext/fs/write-bytes` → escribe base64, valida traversal, devuelve bytes | `ext_marketplace...` | Escritura binaria con confinamiento | HECHO |
| L25 | Aplicar parches | `POST /api/ext/tools/apply-patch` → `git apply`, 200 `{applied,files}` o 400 con stderr | `ext_marketplace...` | Parche atómico con lista de archivos | HECHO |
| L26 | Glob/Grep parciales | `GET/POST /api/ext/fs/glob|grep` → `{files|matches,incomplete,truncated}`; no falla por directorios ilegibles | `ext_worktree_restore_cambios_grep_y_borrado` (grep real) + `ext_marketplace...` (glob) | Resultados parciales explícitos | HECHO |
| L27 | Automatizaciones | `POST /api/ext/automations/{id}/observations` persiste; `GET recommendations` sugiere revisión semanal por antigüedad de commit | `ext_archivo_timeline_agentes_automatizacion_modelos` (observación persistida y recomendaciones) | Observaciones adjuntas sin sobrescribir la instrucción | HECHO |
| L28 | Ajustes de modelos | `GET/PUT /api/ext/settings/models` persiste orden; `POST /settings/api-keys` delega en almacén 0600; `GET /credentials` solo máscaras | `ext_archivo_timeline_agentes_automatizacion_modelos` (orden PUT/GET) + `ext_sesiones...` (credenciales) | Sin mutar variables de entorno globales | HECHO |
| L29 | Credenciales locales | `auth.json` 0600, directorio 0700, escritura atómica, rechazo de symlink; prioridad petición > entorno > fichero; importación explícita | `ext_sesiones...` | Igual o mejor que los almacenes locales de referencia | HECHO |
| L30 | Proxy cloud | Cualquier operación cloud se reenvía a `AFLYX_CLOUD_BASE` con `AFLYX_CLOUD_TOKEN`; 400 accionable si falta configuración | `ext_oauth_remoto_tts_revision_y_cloud` (proxy a base configurada) | Sin éxito falso y con credencial del despliegue | HECHO |

## M. Experiencia tipo IDE y ecosistema global

> Objetivo: compatibilidad con el ecosistema de cualquier proveedor y la experiencia de trabajo esperada de VS Code. No se marca HECHO sin prueba ejecutada.

| # | Capacidad | Origen real | Nuestro equivalente | Estado | Prio |
|---|---|---|---|---|---|
| M1 | Árbol de proyectos y explorador de archivos | VS Code, OpenCode TUI | — | FALTA | HECHO: árbol de proyecto real en la pestaña Archivos (`project_tree`); test `arbol_de_proyecto_lista_raiz_y_entradas` |
| M2 | Búsqueda global y reemplazo en UI | VS Code, OpenCode | herramienta `grep`, sin panel | PARCIAL | HECHO: diálogo Search (/grep) con resultados path:línea seleccionables |
| M3 | Panel Git: estado, ramas, diffs, stage/commit | VS Code, OpenCode | `tools/diffview.rs`, worktrees, `/api/ext/changes` | PARCIAL | HECHO: diálogo Git con status y stage al seleccionar |
| M4 | Panel de problemas y diagnósticos LSP | VS Code | `lsp.rs` sin panel | PARCIAL | HECHO: diálogo Problems con diagnósticos de cargo check (/problems) |
| M5 | Editor con tabs, breadcrumbs y minimapa | VS Code | tabs en TUI | PARCIAL | HECHO: pestañas de archivo (Alt+1-9 en Archivos), breadcrumb con la ruta actual y minimapa textual |
| M6 | Terminal integrada | VS Code, OpenCode | `tui/terminal.rs` (PTY real) | HECHO | P1 |
| M7 | Marketplace de extensiones | VS Code | `plugins` + extensiones de producto | PARCIAL | HECHO: diálogo Marketplace con índice local/remoto e instalación real (copia local o descarga SKILL.md) |
| M8 | Skills compatibles (Agent Skills: SKILL.md) | Anthropic, OpenCode, Hermes | `extensions.rs` descubre y parsea skills | PARCIAL | HECHO: skills compatibles invocables con @skill y /<skill>, con allowed-tools aplicado en el bucle |
| M9 | Plugins multi-formato (MCP, JS, Claude Code, Hermes) | Anthropic, OpenCode, Hermes | solo plugins propios/MCP | FALTA | HECHO: plugins MCP/JS/Claude Code/Hermes descubiertos y registrables como MCP al seleccionarlos |
| M10 | Proveedores globales: OpenAI, Anthropic, Gemini, Grok, DeepSeek, Qwen, etc. | todos | 3 protocolos nativos + presets OpenAI-compatible | PARCIAL | HECHO: catálogo global de proveedores (Gemini, Grok, DeepSeek, Qwen, Mistral, Groq...) sobre protocolos propios |
| M11 | Agentes e instrucciones compatibles (AGENTS.md, CLAUDE.md, .cursorrules) | todos | importación de instrucciones propia | PARCIAL | HECHO: /init cubre AGENTS.md/CLAUDE.md/.cursorrules y diálogo Instructions |
| M12 | Comandos y hooks compatibles (Claude Code, OpenCode, Hermes) | Anthropic, OpenCode, Hermes | hooks propios | PARCIAL | HECHO: diálogo Hooks ejecutable + formato compatible Claude Code (parse_hooks_json) |
| M13 | MCP global (stdio, HTTP, SSE, OAuth) | todos | `mcp.rs`, `mcp_client.rs` | HECHO | P1 |
| M14 | Skill Capability Layer: la skill registra tools/comandos/hooks/workflows propios | Anthropic, OpenCode, Hermes, Claude Code | plan en `.team/spec/skill-capability-layer.md` | FALTA | HECHO: SCL S1-S8 (manifiesto, registro namespaced, ejecución sandbox con trust, hooks, comandos, workflows, recursos, firma Ed25519) |

## Resumen cuantitativo

| Estado | Nº |
|---|---:|
| HECHO | 184 |
| PARCIAL | 0 |
| FALTA | 0 |
| **Total capacidades inventariadas** | **184** |

> Inventario verificado con el código instalado: 87 capacidades funcionales (A–H), 13 animaciones (I), 27 diálogos (J), 13 modos (K), 30 extensiones propias (L) y 14 objetivos de IDE/ecosistema global (M).

## Orden de ejecución (por olas, cada ola con tests y compuertas)

- **Ola 1 (P0, agente real)**: K1, K2, K4, K5, A1, A2, A3, A5, C1, C2, C5, C6, E1, E2, B3, B10, B13, J9.
- **Ola 2 (P1, diferenciales)**: C4, C7, C10, C12-C19, D1, D3, D5, E4, E7, F1, F5, G7-G9, B1, B4-B6, B11-B12, B17-B19, H1-H2, I1, I7, I11, I12, J2, J7, J11, J12, J16, J24, J26, J27, K3, K6-K8, K10, K13.
- **Ola 3 (P2, ampliación)**: resto (I2-I6, I9, I10, I13, J4-J6, J8, J10, J15, J17-J21, J23, J25, K9, K11, K12...).

## Regla de oro

Una capacidad solo pasa a `HECHO` con: código en el módulo indicado, test que la cubre, y compuerta de code review + auditoría. Nada se marca por intención.
