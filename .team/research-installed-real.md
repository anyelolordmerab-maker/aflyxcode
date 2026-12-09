# Investigación REAL en el dispositivo (OpenCode 2.4.3, DSH, Hermes)

> Fecha: 2026-12-08. Comandos ejecutados de solo lectura. Complementa `.team/research-competitors-web.md`.

## OpenCode v2.4.3 (binario aislado `~/opencode-243-isolated/bin/opencode-243`)

**Subcomandos reales**: `upgrade/update`, `uninstall`, `acp`, `api`, `debug`, `auth`, `mcp`, `plugin`, `models`, `stats`, `mini`, `run`, `session`, `service`, `reload`, `machine`, `pair`, `serve`.

**Flags**: `--standalone`, `--server`, `--auto` (auto-aprueba permisos no denegados), `--continue/-c`, `--session/-s`, `--prompt`, `--wizard`, `--completions` (bash/zsh/fish/powershell/sh/pwsh), `--log-level`, `--print-logs`.

`serve`: `--hostname`, `--port`, `--cors` (repetible), `--service`, `--stdio`.
`mini`: `--continue`, `--session`, `--fork`, `--replay`, `--replay-limit` (200).

**Keybinds reales** (de `reference/tui/src/config/keybind.ts`), no inventados:
- `leader = ctrl+x`; salida `ctrl+c, ctrl+d, <leader>q`; palette `ctrl+p`.
- Diff: `j/k` mover, `ctrl+d/ctrl+u` media página, `gg/G` inicio/fin, `]`/`[` hunk siguiente/anterior, `n/p` archivo siguiente/anterior, `b` árbol de archivos, `s` patch único, `d` fuente, `v` split/unificado, `f` pantalla completa, `m` marcar revisado, `?` ayuda, `esc/q` cerrar.
- Sesión: `<leader>n` nueva, `<leader>l` lista, `ctrl+o` menú recientes, `ctrl+tab`/`alt+down` siguiente tab, `ctrl+shift+tab` anterior, `ctrl+i` historial adelante, `alt+shift+down/up` siguiente/anterior sin leer, `<leader>w` cerrar tab, `ctrl+shift+t` reabrir, `<leader>g` timeline, `<leader>f` buscar, `ctrl+r` renombrar, `ctrl+d` borrar, `esc` interrumpir, `ctrl+b` mandar a background, `<leader>c` compactar, `<leader>q` prompts en cola, `ctrl+u` deshacer prompt en cola, `ctrl+d` borrar prompt en cola.
- Navegación de hijos: `down` picker de subagente, `right` siguiente hijo, `left` anterior, `up` padre.
- Paneles: `<leader>b` sidebar, `<leader>left/right` foco, `<leader>t` terminal, `<leader>up` cerrar terminal, `<leader>s` status, `<leader>x` exportar sesión.
- Temas: `theme.switch`, `theme.switch_mode` (claro/oscuro), `theme.mode.lock`.

**Lecciones aplicables**: leader `<leader>`, cola de prompts, tabs de sesión con historial, picker de subagentes, diff viewer con navegación vim completa, export de sesión, status, terminal integrada, reapertura de tab, prompts en cola.

## DSH (DeepSeek Harness, `~/.local/opt/dsh-native`)

**Comandos reales**: `dsh [--profile] <name>`, `dsh plugin --profile <name> <pnpm-args>`, `--from-default-profile`, `--patch <path>` (repetible), `--dump-config`, `--dump-config-schema`, `--dump-default-config`.

Perfiles: `dsh web`, `dsh headless "task"`, `dsh tui --resume <session>`, `dsh rescue`.

**Arquitectura Cordis real** (de `--dump-default-config`): cada capacidad es un plugin con `id` y `name` de paquete: `tool-plugin-manager`, `timer`, `hmr`, `llm`, `deepseek-llm-api-extensions`, `session`, `session-log-deepseek`, `typert-registry/loader/gateway`, `api-gateway`, `api-remote-access`, `session-title` (y `session-title-first-prompt-llm`), `user-questions`, `agent`, `plugin-package-inventory`, `agent-default-model`, `jobs-local`, `llm-retry`.

**Debilidad real detectada en su propio output**: `patch: entry "tool-ralph" not found` y `patch: entry "tool-subagent-list-agents" not found` → su composición por capas rompe cuando una entrada no existe. **Oportunidad**: en AflyxCode, un plugin faltante debe degradar con aviso, nunca romper el arranque.

**Lecciones**: plugins declarativos con `id`+paquete, overlays ordenados, `--dump-config` para auditar la composición, perfiles separados, `--resume`.

## Hermes Agent (`~/.hermes`, `~/hermes-agent`)

**Comandos reales** (58): `chat`, `model`, `moa`, `fallback`, `secrets`, `egress`, `migrate`, `gateway`, `proxy`, `lsp`, `setup`, `whatsapp`, `whatsapp-cloud`, `slack`, `send`, `login/logout/auth`, `status`, `cron`, `sync`, `webhook`, `portal`, `kanban`, `project`, `hooks`, `doctor`, `security`, `approvals`, `dump`, `debug`, `backup`, `checkpoints`, `import`, `import-agent`, `config`, `skin`, `console`, `pairing`, `skills`, `bundles`, `plugins`, `curator`, `pets`, `journey`, `learning`, `memory-graph`, `memory`, `tools`, `computer-use`, `mcp`, `sessions`, `insights`, `monitoring`, `claw`, `version`, `update`, `uninstall`, `acp`, `profile`, `completion`, `dashboard`, `serve`, `desktop`, `gui`, `logs`, `prompt-size`.

**Flags clave**: `--tui`, `--cli`, `--yolo`, `--worktree`, `--accept-hooks`, `--skills`, `--reasoning <none..ultra>`, `--safe-mode`, `--ignore-user-config`, `--ignore-rules`, `--pass-session-id`, `--usage-file`.

**Joyas únicas**:
- `journey` / `memory-graph`: **Star Map en terminal** — gráfico de barras temporal de skills y memorias aprendidas, con `--reveal 0..1 --play --fps --width --height --no-color --json`. Es una visualización animada del aprendizaje.
- `curator`: tarea de fondo con modelo auxiliar que **revisa, poda, consolida y archiva** skills creadas por el agente (`status/usage/run/pause/resume/pin/unpin/archive/prune/backup/rollback`).
- `checkpoints`: shadow git repo que **snapshotea el directorio de trabajo antes de write_file/patch/terminal**; permite ver espacio, podar y borrar la base.
- `insights`: analiza historial de sesiones → tokens, costes, patrones de tools y tendencias.
- `monitoring`: salud del gateway y diagnósticos **redactados**, OTLP, "content-free by construction" (sin prompts ni mensajes).
- `kanban`: tablero de tareas durable en SQLite, compartido entre perfiles, con claim atómico, dependencias, `swarm`, `dispatch`, `daemon`, `heartbeat`.
- `skins`: temas de UI con `list/use/set` (ajustar un color in situ).
- `moa`: Mixture of Agents (varios modelos en slots) y `fallback` de proveedores.
- `secrets`: Bitwarden/1Password; `egress`: firewall de inyección de credenciales (iron-proxy).
- `computer-use`, `lsp`, `pets`, `claw`, `pairing`, `import-agent`.

**Lecciones**: journey/star-map (visualización del aprendizaje), curator (mantenimiento automático de skills), checkpoints por shadow-git, insights de coste/tokens, monitoring content-free, kanban durable, skins, MoA/fallback, secretos externos y firewall de egreso.
