# Análisis de brechas frente a OpenCode 2.4.3 y competidores

Fecha: 2026-12-12. Fuente: `.team/MASTER-PARITY.md` (170 filas A–L) + ayuda real de los binarios instalados.

## Titular

- **Contrato HTTP: 195/195 operaciones** responden por HTTP real sin 501/405/5xx (prueba `contrato_completo_195_operaciones_sin_501_ni_5xx`).
- **Extensiones propias L: 30/30 HECHO** con 6 pruebas de integración reales.
- **Producto completo: 74 HECHO / 46 PARCIAL / 50 FALTA** de 170 capacidades inventariadas.
- La suite local pasa: **229 tests**; clippy limpio.

El contrato no es el producto: OpenCode y los competidores se diferencian en la entrada interactiva, los diálogos, los modos de ejecución y el ecosistema (auth, sesiones, servicio, MCP, plugins, máquinas remotas).

## Brecha de superficie del binario (verificada con `--help` real)

OpenCode 2.4.3 expone: TUI por defecto, `upgrade/update`, `uninstall`, `acp`, `api`, `debug`, `auth`, `mcp`, `plugin`, `models`, `stats`, `mini`, `run`, `session`, `service`, `reload`, `machine`, `pair`, `serve`, `--standalone`, `--server`, `--auto`, `--continue`, `--session`, `--prompt`, `--wizard`, `--completions`, `--log-level`, `--print-logs` y argumento de directorio.

Nuestro `aflyx` expone: `new`, `port`, `reverse`, `diff`, `settings`, `checkpoint`, `lsp`, `agent`, `plugins`, `skills`, `status`, `capabilities`, `policy`, `workflows*`, `approve`, `run <ID>`, `disable`, `runs`, `events`, `mcp-*`, `tui`, `code`, `post`.

Faltan o difieren:

1. **Entrada por defecto**: `aflyx` sin subcomando muestra ayuda; OpenCode abre la TUI. La TUI existe (`aflyx tui`) pero su ayuda dice “command-driven terminal console (no shell execution)”, lo que ya no describe lo que hace (chat, sidebar, trayectoria y terminal PTY).
2. **Prompt one-shot**: nuestro `run` recibe un ID de workflow, no un mensaje; no hay `--prompt`/`--continue`/`--session`.
3. **Gestión**: no hay `auth`, `models`, `session`, `service`, `reload`, `machine`, `pair`, `stats`, `mini`, `api`, `debug`, `acp`, `completions`, `upgrade/uninstall`, `--wizard`, `--auto`.
4. **Distribución**: sin autocompletado de shell, sin updater y sin `--standalone`.

## Prioridad P0 (6 brechas)

- `A1` **Cola de prompts mientras el agente trabaja (`<leader>q`, `ctrl+u`, `ctrl+d`)** _(P0)_
- `A2` **Interrumpir (`esc`), mandar a background (`ctrl+b`), compactar (`<leader>c`)** _(P0)_
- `A3` **Rewind/fork de transcript (`Esc Esc`), browse y reconstrucción** _(P0)_
- `B10` **Árbol de subagentes con coste y kill/pause** _(P0)_
- `C1` **Registry único con esquemas y descubrimiento perezoso** _(P0)_
- `E1` **Contrato versionado con parity tests** _(P0)_


## Prioridad P1 (30 brechas)

- `A4` **Tabs de sesión con historial, reabrir cerrado (`ctrl+shift+t`)** _(P1)_
- `A8` **Edición multilínea + editor externo (`ctrl+g`, `<leader>e`)** _(P1)_
- `A10` **Reintentos y fallback entre proveedores (`fallback`, `moa`)** _(P1)_
- `B6` **Ratón y táctil con objetivos grandes** _(P1)_
- `B18` **Búsqueda fuzzy de archivos (`ctrl+p`, `@`)** _(P1)_
- `C3` **Presupuesto en USD y corte por coste** _(P1)_
- `C13` **Auto-commit por tool-call + undo semántico** _(P1)_
- `C16` **MCP: wizard, OAuth PKCE, trust levels** _(P1)_
- `C18` **Sandbox de SO (filesystem + dominios de red)** _(P1)_
- `D1` **Memoria con FTS5 y búsqueda** _(P1)_
- `D3` **Context files (`AGENTS.md`, `CLAUDE.md`) por capas** _(P1)_
- `D5` **Insights de uso: tokens, coste, patrones de tools** _(P1)_
- `F5` **Kanban durable con claim atómico** _(P1)_
- `A7` **Stash/restore del prompt (`ctrl+s`)** _(P1)_
- `A9` **Aprobación con steer ("rechazo y te digo qué hacer")** _(P1)_
- `B12` **Transcript viewer (`ctrl+o`) con timestamps y modelo** _(P1)_
- `B16` **Voz: dictado y TTS** _(P1)_
- `C8` **Agent teams / swarm con presupuesto** _(P1)_
- `C9` **Agent Arena (mismo prompt en N modelos/worktrees)** _(P1)_
- `C12` **Repo map con tree-sitter** _(P1)_
- `C20` **Auto-skills con consentimiento** _(P1)_
- `E4` **Supervisor daemon: attach/logs/stop/respawn** _(P1)_
- `E7` **API OpenAI-compatible para clientes externos** _(P1)_
- `G7` **Licencias firmadas verificables offline** _(P1)_
- `G8` **Cobro QvaPay: links, `/v2/charge`, webhooks** _(P1)_
- `G9` **Marketplace con comisión y trust levels** _(P1)_
- `I7` **Arte del upsell (Go)** _(P1)_
- `I8` **Pantalla de carga de arranque** _(P1)_
- `I11` **Indicador de reconexión** _(P1)_
- `I12` **Reintento por proveedor** _(P1)_

## Prioridad P2 (29 brechas)

- `A6` **Exportar sesión (`<leader>x`)** _(P2)_
- `B15` **Entrada de vídeo como input de primera clase** _(P2)_
- `E8` **Estadísticas de sesión (`stats`)** _(P2)_
- `F2` **Scheduler con export/import YAML** _(P2)_
- `H9` **Updater con canales stable/nightly** _(P2)_
- `I2` **Texto con fade-in** _(P2)_
- `I3` **Texto shimmer (brillo deslizante)** _(P2)_
- `I4` **Título con shimmer** _(P2)_
- `I6` **Logo animado** _(P2)_
- `B5` **Vim mode completo con text objects** _(P2)_
- `B8` **Skins con ajuste de color in situ** _(P2)_
- `B14` **Render LaTeX y markdown enriquecido** _(P2)_
- `C10` **Workflows escritos por el modelo (fan-out, reanudables)** _(P2)_
- `C11` **Goals con verificador independiente** _(P2)_
- `C19` **Curator: poda/consolida skills automáticamente** _(P2)_
- `D2` **Perfil de usuario modelado** _(P2)_
- `E5` **Dashboard web con WS y `--room-secret`** _(P2)_
- `E6` **Pairing de máquinas y remote control** _(P2)_
- `F4` **Canales Telegram/Slack/Discord/GitHub** _(P2)_
- `F6` **Webhooks entrantes** _(P2)_
- `G6` **Mixture of Agents (varios modelos por turno)** _(P2)_
- `H4` **Secretos en almacén externo (Bitwarden/1Password)** _(P2)_
- `H5` **Firewall de egreso (inyección de credenciales)** _(P2)_
- `H6` **Importador de config de otros agentes** _(P2)_
- `H7` **Backends de terminal (local/SSH/Docker/remoto)** _(P2)_
- `H8` **Autocompletado de shell (`--completions`)** _(P2)_
- `I9` **Overlay de migración** _(P2)_
- `I10` **Barra de devtools** _(P2)_
- `I13` **Toasts de error de tema** _(P2)_

## TUI: diálogos, modos y animaciones (J/K, 31 brechas)

- `J2` **Agente**
- `J4` **Debug**
- `J7` **Upsell Go**
- `J11` **MCP**
- `J12` **Modelo gratuito**
- `J14` **Abrir**
- `J16` **Lista de sesiones**
- `J17` **Renombrar sesión**
- `J21` **Stash de prompt**
- `J24` **Actualización**
- `J26` **Cambios de archivo del workspace**
- `J27` **Workspaces / worktree**
- `K2` **Modo comando one-shot (`exec`, `-p`, `--prompt`)**
- `K4` **Modo thinking: mostrar razonamiento con nivel (`none…ultra`)**
- `K6` **Variantes de modelo (reasoning effort por modelo)**
- `K8` **Modo YOLO / auto-aprobación explícita**
- `K10` **Modo headless JSON/NDJSON**
- `K11` **Modo watch (re-ejecuta al cambiar archivos)**
- `J5` **Detalles de error**
- `J6` **Experimentos**
- `J8` **Highlights**
- `J10` **Integración**
- `J15` **Pairing**
- `J18` **Salida de shell**
- `J19` **Skill**
- `J20` **Velocidad**
- `J22` **Status**
- `J25` **Variante de modelo**
- `K7` **Modo Plan / Act**
- `K9` **Modo safe (desactiva personalizaciones)**
- `K12` **Modo mini/compacto de TUI**

## Qué hace falta para un binario “como OpenCode y los otros”

1. **Entrada y ciclo de vida**: TUI por defecto, prompt one-shot, continuar sesión, auth, modelos, servicio daemon (attach/logs/stop/respawn), reload, pair/machine, completions, updater.
2. **TUI de producto**: los 27 diálogos (agente, debug, MCP, sesiones, modelo, workspace, status, update…), los 13 modos (plan/act, YOLO, safe, headless JSON, watch, mini, thinking levels) y las animaciones que faltan.
3. **Núcleo del agente**: cola de prompts, interrupción/background/compactación, rewind/fork, tabs de sesión, stash, editor multilínea, aprobación con steer, fallback entre proveedores, equipos/swarm, arena, repo map, sandbox, MCP wizard/OAuth, memoria FTS5, context files, métricas de coste.
4. **Ecosistema**: API OpenAI-compatible, dashboard web, canales (Telegram/Slack/Discord/GitHub), webhooks, plugins/MCP de terceros, marketplace y licencias.
5. **Portabilidad y entrega**: Windows/macOS verificados en CI, binarios release medidos, updater con canales.

## Orden recomendado

1. Cerrar las 6 P0 y la entrada TUI por defecto (impacto inmediato de producto).
2. Superficie CLI de gestión: `auth`, `models`, `session`, `service`, `reload`, `pair`, `machine`, `completions`.
3. Modos K (plan/act, YOLO, safe, headless, watch, mini, thinking/variantes).
4. Diálogos J restantes y animaciones I.
5. Núcleo C/D y ecosistema E/F/G/H.
