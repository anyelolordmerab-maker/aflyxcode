# Dossier de competidores: matriz elemento a elemento

> Documento vivo. Cada fila se completa solo con evidencia verificada. Estados: `VERIFICADO`, `PROBABLE`, `PENDIENTE`.
> La skill que gobierna este dossier es `.opencode/skills/aflyxcode-parity/SKILL.md`.
> `reference/` es OpenCode v2.4.3 congelado (`SOURCE-MANIFEST.json`, `cli/package.json` 2.4.3); `rust/` es el rewrite del clon, no la referencia.
> Última actualización: 2026-12-12.

## Resumen de fuentes locales

| Producto | Versión verificada | Fuente local | Estado de la evidencia |
|---|---|---|---|
| OpenCode | 2.4.3 | `~/opencode-rs-termux-clone/reference/` + `~/opencode-243-isolated/bin/opencode-243` | VERIFICADO (código y binario) |
| DSH | 0.2.2-rc.5 | `/data/data/com.termux/files/usr/bin/dsh` | VERIFICADO (binario); notas del proyecto citan 0.3.0-rc.1, contrastar |
| Hermes | repositorio local | `~/hermes-agent/` + `hermes` | VERIFICADO (fuente); versión exacta pendiente |
| Claude Code | binario local sin runtime nativo | `claude` | PARCIAL: requiere binario nativo |
| ZCode | zcode-app-cli 3.11.2-24 / runtime 0.16.5 | `zcode` | VERIFICADO (binario) |
| Codex | sin fuente local | investigar web | PENDIENTE |
| Kilo | sin fuente local | investigar web | PENDIENTE |
| QCode | sin fuente local | investigar web | PENDIENTE |
| Cline | sin fuente local | investigar web | PENDIENTE |
| Gemini CLI | sin fuente local | investigar web | PENDIENTE |

## OpenCode 2.4.3: inventario exacto

- Server: **195 operaciones** en `contracts/compat-2.4.3.json`.
- Tools nativas: **26** en `core/src/tool/plugin/`.
- Keybinds: **250** en `tui/src/config/keybind.ts`.
- Diálogos: **27** en `tui/src/component/dialog-*.tsx`.
- Comandos CLI: **21** (incluida la TUI por defecto).
- Manifiestos de dependencias: **9** `package.json`.

### Dependencias de terceros: manifiestos exactos

- `app/package.json`
- `cli/package.json`
- `core/package.json`
- `opentui-native/package.json`
- `protocol/package.json`
- `sdk/package.json`
- `server/package.json`
- `tui/package.json`
- `ui/package.json`

### Monetización y planes (OpenCode)

| id | Elemento | Fuente exacta | Comportamiento verificado | Estado |
|---|---|---|---|---|
| OC-MON-001 | Console / cuenta | `core/src/console-access.ts`, `https://opencode.ai/console` | Credencial con metadata `server`/`orgID`; `x-org-id` en cabeceras | VERIFICADO en código |
| OC-MON-002 | OpenCode Go | `cli/src/commands/handlers/auth/login.ts` (`opencode-go`) | Solo se ofrece si ya hay clave Go guardada; el login usa el catálogo de integraciones remoto | VERIFICADO en código |
| OC-MON-003 | OpenCode Zen | `cli/src/commands/handlers/auth/login.ts` (`opencode`/`zen`) | Integración `opencode`; métodos key/oauth según catálogo | VERIFICADO en código |
| OC-MON-004 | Límites Go | `tui/src/util/usage-limits.ts` | Ventanas rolling/weekly/monthly, `rate-limit` headers, reset y cobertura | VERIFICADO en código |
| OC-MON-005 | Extra Usage / upgrade | `tui/src/util/usage-limits.ts`, `dialog-go-upsell.tsx` | Enlace al console cuando se agota el plan; no hay pago embebido | VERIFICADO en código |
| OC-MON-006 | Suscripción / checkout | console oficial | Console + planes Go/Zen; pagos/KYC en servicio oficial, no en el binario | VERIFICADO parcial |

### Tools nativas (28)

| id | Tool | Archivo de referencia | Equivalente AflyxCode | Estado |
|---|---|---|---|---|
| OC-TOOL-001 | artifact | `core/src/tool/plugin/artifact.ts` | — | FALTA |
| OC-TOOL-002 | automation | `core/src/tool/plugin/automation.ts` | — | FALTA |
| OC-TOOL-003 | cd | `core/src/tool/plugin/cd.ts` | — | FALTA |
| OC-TOOL-004 | codemode-agents | `core/src/tool/plugin/codemode-agents.ts` | — | FALTA |
| OC-TOOL-005 | edit | `core/src/tool/plugin/edit.ts` | edit | PARCIAL |
| OC-TOOL-006 | file-diff | `core/src/tool/plugin/file-diff.ts` | — | FALTA |
| OC-TOOL-007 | glob | `core/src/tool/plugin/glob.ts` | glob | PARCIAL |
| OC-TOOL-008 | grep | `core/src/tool/plugin/grep.ts` | grep | PARCIAL |
| OC-TOOL-009 | image-generate | `core/src/tool/plugin/image-generate.ts` | — | FALTA |
| OC-TOOL-010 | machine | `core/src/tool/plugin/machine.ts` | — | FALTA |
| OC-TOOL-011 | mcp-events | `core/src/tool/plugin/mcp-events.ts` | — | FALTA |
| OC-TOOL-012 | mcp-resource | `core/src/tool/plugin/mcp-resource.ts` | — | FALTA |
| OC-TOOL-013 | opencode | `core/src/tool/plugin/opencode.ts` | — | FALTA |
| OC-TOOL-014 | patch | `core/src/tool/plugin/patch.ts` | patch | PARCIAL |
| OC-TOOL-015 | question | `core/src/tool/plugin/question.ts` | — | FALTA |
| OC-TOOL-016 | read | `core/src/tool/plugin/read.ts` | read | PARCIAL |
| OC-TOOL-017 | session-interrupt | `core/src/tool/plugin/session-interrupt.ts` | — | FALTA |
| OC-TOOL-018 | session-search | `core/src/tool/plugin/session-search.ts` | — | FALTA |
| OC-TOOL-019 | shell | `core/src/tool/plugin/shell.ts` | shell | PARCIAL |
| OC-TOOL-020 | skill | `core/src/tool/plugin/skill.ts` | skill | PARCIAL |
| OC-TOOL-021 | subagent | `core/src/tool/plugin/subagent.ts` | — | FALTA |
| OC-TOOL-022 | todo | `core/src/tool/plugin/todo.ts` | todo | PARCIAL |
| OC-TOOL-023 | video-generate | `core/src/tool/plugin/video-generate.ts` | — | FALTA |
| OC-TOOL-024 | webfetch | `core/src/tool/plugin/webfetch.ts` | webfetch | PARCIAL |
| OC-TOOL-025 | websearch | `core/src/tool/plugin/websearch.ts` | — | FALTA |
| OC-TOOL-026 | write | `core/src/tool/plugin/write.ts` | write | PARCIAL |

### Diálogos TUI (27)

| id | Diálogo | Archivo | Estado AflyxCode |
|---|---|---|---|
| OC-DLG-001 | agent | `tui/src/component/dialog-agent.tsx` | PENDIENTE |
| OC-DLG-002 | config | `tui/src/component/dialog-config.tsx` | PENDIENTE |
| OC-DLG-003 | debug | `tui/src/component/dialog-debug.tsx` | PENDIENTE |
| OC-DLG-004 | error-details | `tui/src/component/dialog-error-details.tsx` | PENDIENTE |
| OC-DLG-005 | experiments | `tui/src/component/dialog-experiments.tsx` | PENDIENTE |
| OC-DLG-006 | go-upsell | `tui/src/component/dialog-go-upsell.tsx` | PENDIENTE |
| OC-DLG-007 | highlights | `tui/src/component/dialog-highlights.tsx` | PENDIENTE |
| OC-DLG-008 | image-preview | `tui/src/component/dialog-image-preview.tsx` | PENDIENTE |
| OC-DLG-009 | integration | `tui/src/component/dialog-integration.tsx` | PENDIENTE |
| OC-DLG-010 | mcp | `tui/src/component/dialog-mcp.tsx` | PENDIENTE |
| OC-DLG-011 | model-free | `tui/src/component/dialog-model-free.tsx` | PENDIENTE |
| OC-DLG-012 | model | `tui/src/component/dialog-model.tsx` | PENDIENTE |
| OC-DLG-013 | open | `tui/src/component/dialog-open.tsx` | PENDIENTE |
| OC-DLG-014 | pair | `tui/src/component/dialog-pair.tsx` | PENDIENTE |
| OC-DLG-015 | session-list | `tui/src/component/dialog-session-list.tsx` | PENDIENTE |
| OC-DLG-016 | session-rename | `tui/src/component/dialog-session-rename.tsx` | PENDIENTE |
| OC-DLG-017 | shell-output | `tui/src/component/dialog-shell-output.tsx` | PENDIENTE |
| OC-DLG-018 | skill | `tui/src/component/dialog-skill.tsx` | PENDIENTE |
| OC-DLG-019 | speed | `tui/src/component/dialog-speed.tsx` | PENDIENTE |
| OC-DLG-020 | stash | `tui/src/component/dialog-stash.tsx` | PENDIENTE |
| OC-DLG-021 | status | `tui/src/component/dialog-status.tsx` | PENDIENTE |
| OC-DLG-022 | theme-list | `tui/src/component/dialog-theme-list.tsx` | PENDIENTE |
| OC-DLG-023 | update | `tui/src/component/dialog-update.tsx` | PENDIENTE |
| OC-DLG-024 | variant | `tui/src/component/dialog-variant.tsx` | PENDIENTE |
| OC-DLG-025 | workspace-file-changes | `tui/src/component/dialog-workspace-file-changes.tsx` | PENDIENTE |
| OC-DLG-026 | workspaces | `tui/src/component/dialog-workspaces.tsx` | PENDIENTE |
| OC-DLG-027 | worktree-name | `tui/src/component/dialog-worktree-name.tsx` | PENDIENTE |

### Comandos CLI (20)

| id | Comando | Estado AflyxCode |
|---|---|---|
| OC-CLI-001 | `(TUI por defecto)` | PENDIENTE |
| OC-CLI-002 | `acp` | PENDIENTE |
| OC-CLI-003 | `api` | PENDIENTE |
| OC-CLI-004 | `auth` | PENDIENTE |
| OC-CLI-005 | `debug` | PENDIENTE |
| OC-CLI-006 | `mcp` | PENDIENTE |
| OC-CLI-007 | `plugin` | PENDIENTE |
| OC-CLI-008 | `models` | PENDIENTE |
| OC-CLI-009 | `stats` | PENDIENTE |
| OC-CLI-010 | `mini` | PENDIENTE |
| OC-CLI-011 | `run` | PENDIENTE |
| OC-CLI-012 | `session` | PENDIENTE |
| OC-CLI-013 | `service` | PENDIENTE |
| OC-CLI-014 | `reload` | PENDIENTE |
| OC-CLI-015 | `machine` | PENDIENTE |
| OC-CLI-016 | `pair` | PENDIENTE |
| OC-CLI-017 | `serve` | PENDIENTE |
| OC-CLI-018 | `upgrade` | PENDIENTE |
| OC-CLI-019 | `uninstall` | PENDIENTE |
| OC-CLI-020 | `completions` | PENDIENTE |
| OC-CLI-021 | `wizard` | PENDIENTE |

### Keybinds (250)

| id | Acción | Teclas OpenCode | Descripción | Estado AflyxCode |
|---|---|---|---|---|
| OC-KEY-001 | `app.exit` | `"ctrl+c,ctrl+d,<leader>q"` | Exit the application | PENDIENTE |
| OC-KEY-002 | `app.clear` | `"ctrl+l"` | Clear the screen in mini | PENDIENTE |
| OC-KEY-003 | `app.debug` | `"none"` | Toggle debug panel | PENDIENTE |
| OC-KEY-004 | `app.console` | `"none"` | Toggle console | PENDIENTE |
| OC-KEY-005 | `app.scrap` | `"none"` | Open scrap screen | PENDIENTE |
| OC-KEY-006 | `app.toggle.animations` | `"none"` | Toggle animations | PENDIENTE |
| OC-KEY-007 | `app.toggle.file_context` | `"none"` | Toggle file context | PENDIENTE |
| OC-KEY-008 | `app.toggle.diffwrap` | `"none"` | Toggle diff wrapping | PENDIENTE |
| OC-KEY-009 | `app.toggle.paste_summary` | `"none"` | Toggle paste summary | PENDIENTE |
| OC-KEY-010 | `command.palette.show` | `"ctrl+p"` | List available commands | PENDIENTE |
| OC-KEY-011 | `help.show` | `"none"` | Open help dialog | PENDIENTE |
| OC-KEY-012 | `docs.open` | `"none"` | Open documentation | PENDIENTE |
| OC-KEY-013 | `opencode.settings` | `"none"` | Open settings | PENDIENTE |
| OC-KEY-014 | `server.pair` | `"none"` | Pair device | PENDIENTE |
| OC-KEY-015 | `service.restart` | `"none"` | Restart service | PENDIENTE |
| OC-KEY-016 | `location.reload` | `"none"` | Reload configuration | PENDIENTE |
| OC-KEY-017 | `diff.open` | `"none"` | Open diff viewer | PENDIENTE |
| OC-KEY-018 | `diff.close` | `"escape,q"` | Close diff viewer | PENDIENTE |
| OC-KEY-019 | `diff.down` | `"j,down"` | Move diff viewer down | PENDIENTE |
| OC-KEY-020 | `diff.up` | `"k,up"` | Move diff viewer up | PENDIENTE |
| OC-KEY-021 | `diff.page.down` | `"pagedown,ctrl+f"` | Page diff viewer down | PENDIENTE |
| OC-KEY-022 | `diff.page.up` | `"pageup,ctrl+b"` | Page diff viewer up | PENDIENTE |
| OC-KEY-023 | `diff.half_page.down` | `"ctrl+d"` | Scroll diff viewer down half a page | PENDIENTE |
| OC-KEY-024 | `diff.half_page.up` | `"ctrl+u"` | Scroll diff viewer up half a page | PENDIENTE |
| OC-KEY-025 | `diff.first` | `"gg,home"` | Go to the start of the diff | PENDIENTE |
| OC-KEY-026 | `diff.last` | `"shift+g,end"` | Go to the end of the diff | PENDIENTE |
| OC-KEY-027 | `diff.toggle` | `"none"` | Deprecated: file tree is mouse-controlled | PENDIENTE |
| OC-KEY-028 | `diff.expand` | `"none"` | Deprecated: file tree is mouse-controlled | PENDIENTE |
| OC-KEY-029 | `diff.expand_all` | `"none"` | Deprecated: file tree is mouse-controlled | PENDIENTE |
| OC-KEY-030 | `diff.collapse` | `"none"` | Deprecated: file tree is mouse-controlled | PENDIENTE |
| OC-KEY-031 | `diff.switch_focus` | `"none"` | Deprecated: keyboard navigation always controls the diff | PENDIENTE |
| OC-KEY-032 | `diff.next_hunk` | `"]"` | Jump to next diff hunk | PENDIENTE |
| OC-KEY-033 | `diff.previous_hunk` | `"["` | Jump to previous diff hunk | PENDIENTE |
| OC-KEY-034 | `diff.next_file` | `"n,alt+down"` | Jump to next diff file | PENDIENTE |
| OC-KEY-035 | `diff.previous_file` | `"p,alt+up"` | Jump to previous diff file | PENDIENTE |
| OC-KEY-036 | `diff.toggle_file_tree` | `"b"` | Toggle diff viewer file tree | PENDIENTE |
| OC-KEY-037 | `diff.single_patch` | `"s"` | Toggle single patch view | PENDIENTE |
| OC-KEY-038 | `diff.switch_source` | `"d"` | Switch diff viewer source | PENDIENTE |
| OC-KEY-039 | `diff.toggle_view` | `"v"` | Toggle diff viewer split or unified view | PENDIENTE |
| OC-KEY-040 | `diff.toggle_fullscreen` | `"f"` | Toggle diff viewer full screen | PENDIENTE |
| OC-KEY-041 | `diff.mark_reviewed` | `"m"` | Toggle selected diff file reviewed | PENDIENTE |
| OC-KEY-042 | `diff.help` | `"?,shift+?,shift+/"` | Show more diff viewer shortcuts | PENDIENTE |
| OC-KEY-043 | `prompt.editor` | `"<leader>e"` | Open external editor | PENDIENTE |
| OC-KEY-044 | `theme.switch` | `"none"` | List available themes | PENDIENTE |
| OC-KEY-045 | `theme.switch_mode` | `"none"` | Switch between light and dark theme mode | PENDIENTE |
| OC-KEY-046 | `theme.mode.lock` | `"none"` | Lock or unlock theme mode | PENDIENTE |
| OC-KEY-047 | `session.sidebar.toggle` | `"<leader>b"` | Toggle sidebar | PENDIENTE |
| OC-KEY-048 | `pane.focus.left` | `"<leader>left"` | Focus session pane | PENDIENTE |
| OC-KEY-049 | `pane.focus.right` | `"<leader>right"` | Focus right pane | PENDIENTE |
| OC-KEY-050 | `terminal.select` | `"<leader>down"` | Select terminal | PENDIENTE |
| OC-KEY-051 | `terminal.toggle` | `"<leader>t"` | Toggle terminal pane | PENDIENTE |
| OC-KEY-052 | `terminal.close` | `"<leader>up"` | Close terminal pane | PENDIENTE |
| OC-KEY-053 | `session.toggle.scrollbar` | `"none"` | Toggle session scrollbar | PENDIENTE |
| OC-KEY-054 | `opencode.status` | `"<leader>s"` | View status | PENDIENTE |
| OC-KEY-055 | `opencode.debug` | `"none"` | View debug info | PENDIENTE |
| OC-KEY-056 | `session.export` | `"<leader>x"` | Export session to editor | PENDIENTE |
| OC-KEY-057 | `session.copy` | `"none"` | Copy session transcript | PENDIENTE |
| OC-KEY-058 | `session.copy.id` | `"none"` | Copy session ID | PENDIENTE |
| OC-KEY-059 | `session.move` | `"none"` | Manage workspaces | PENDIENTE |
| OC-KEY-060 | `session.new` | `"<leader>n"` | Create a new session | PENDIENTE |
| OC-KEY-061 | `session.list` | `"<leader>l"` | List all sessions | PENDIENTE |
| OC-KEY-062 | `open.menu` | `"ctrl+o"` | Open recent sessions and projects | PENDIENTE |
| OC-KEY-063 | `session.tab.next` | `"ctrl+tab,alt+down"` | Switch to next open session tab | PENDIENTE |
| OC-KEY-064 | `session.tab.previous` | `"ctrl+shift+tab,alt+up"` | Switch to previous open session tab | PENDIENTE |
| OC-KEY-065 | `session.tab.history.back` | `"none"` | Go back in session tab history | PENDIENTE |
| OC-KEY-066 | `session.tab.history.forward` | `"ctrl+i"` | Go forward in session tab history | PENDIENTE |
| OC-KEY-067 | `session.tab.next_unread` | `"alt+shift+down"` | Switch to next unread session tab | PENDIENTE |
| OC-KEY-068 | `session.tab.previous_unread` | `"alt+shift+up"` | Switch to previous unread session tab | PENDIENTE |
| OC-KEY-069 | `session.tab.close` | `"<leader>w"` | Close current session tab | PENDIENTE |
| OC-KEY-070 | `session.tab.reopen` | `"ctrl+shift+t"` | Reopen last closed session tab | PENDIENTE |
| OC-KEY-071 | `session.timeline` | `"<leader>g"` | Show session timeline | PENDIENTE |
| OC-KEY-072 | `session.find` | `"<leader>f,super+f"` | Find in session | PENDIENTE |
| OC-KEY-073 | `session.fork` | `"none"` | Fork session from message | PENDIENTE |
| OC-KEY-074 | `session.rename` | `"ctrl+r"` | Rename session | PENDIENTE |
| OC-KEY-075 | `session.delete` | `"ctrl+d"` | Delete session | PENDIENTE |
| OC-KEY-076 | `session.share` | `"none"` | Deprecated: session sharing was removed | PENDIENTE |
| OC-KEY-077 | `session.unshare` | `"none"` | Deprecated: session sharing was removed | PENDIENTE |
| OC-KEY-078 | `session.interrupt` | `"escape"` | Interrupt current session | PENDIENTE |
| OC-KEY-079 | `session.background` | `"ctrl+b"` | Background blocking session tools | PENDIENTE |
| OC-KEY-080 | `session.compact` | `"<leader>c"` | Compact the session | PENDIENTE |
| OC-KEY-081 | `session.aside` | `"none"` | Ask a side question | PENDIENTE |
| OC-KEY-082 | `session.cd` | `"none"` | Change working directory | PENDIENTE |
| OC-KEY-083 | `session.queued_prompts` | `"<leader>q"` | Manage queued prompts | PENDIENTE |
| OC-KEY-084 | `queued_prompt.undo` | `"ctrl+u"` | Undo queued prompt | PENDIENTE |
| OC-KEY-085 | `queued_prompt.delete` | `"ctrl+d"` | Delete queued prompt | PENDIENTE |
| OC-KEY-086 | `session.toggle.exploration_grouping` | `"none"` | Toggle related tool call grouping | PENDIENTE |
| OC-KEY-087 | `session.verbosity.cycle` | `"none"` | Cycle transcript verbosity | PENDIENTE |
| OC-KEY-088 | `session.child.first` | `"down"` | Toggle subagent picker | PENDIENTE |
| OC-KEY-089 | `session.child.next` | `"right"` | Go to next child session | PENDIENTE |
| OC-KEY-090 | `session.child.previous` | `"left"` | Go to previous child session | PENDIENTE |
| OC-KEY-091 | `session.parent` | `"up"` | Go to parent session | PENDIENTE |
| OC-KEY-092 | `session.pin.toggle` | `"ctrl+f"` | Pin or unpin session in the session list | PENDIENTE |
| OC-KEY-093 | `session.quick_switch.1` | `"<leader>1"` | Switch to session in quick slot 1 | PENDIENTE |
| OC-KEY-094 | `session.quick_switch.2` | `"<leader>2"` | Switch to session in quick slot 2 | PENDIENTE |
| OC-KEY-095 | `session.quick_switch.3` | `"<leader>3"` | Switch to session in quick slot 3 | PENDIENTE |
| OC-KEY-096 | `session.quick_switch.4` | `"<leader>4"` | Switch to session in quick slot 4 | PENDIENTE |
| OC-KEY-097 | `session.quick_switch.5` | `"<leader>5"` | Switch to session in quick slot 5 | PENDIENTE |
| OC-KEY-098 | `session.quick_switch.6` | `"<leader>6"` | Switch to session in quick slot 6 | PENDIENTE |
| OC-KEY-099 | `session.quick_switch.7` | `"<leader>7"` | Switch to session in quick slot 7 | PENDIENTE |
| OC-KEY-100 | `session.quick_switch.8` | `"<leader>8"` | Switch to session in quick slot 8 | PENDIENTE |
| OC-KEY-101 | `session.quick_switch.9` | `"<leader>9"` | Switch to session in quick slot 9 | PENDIENTE |
| OC-KEY-102 | `session.tab.select.1` | `"<leader>1,ctrl+1"` | Switch to session tab 1 | PENDIENTE |
| OC-KEY-103 | `session.tab.select.2` | `"<leader>2,ctrl+2"` | Switch to session tab 2 | PENDIENTE |
| OC-KEY-104 | `session.tab.select.3` | `"<leader>3,ctrl+3"` | Switch to session tab 3 | PENDIENTE |
| OC-KEY-105 | `session.tab.select.4` | `"<leader>4,ctrl+4"` | Switch to session tab 4 | PENDIENTE |
| OC-KEY-106 | `session.tab.select.5` | `"<leader>5,ctrl+5"` | Switch to session tab 5 | PENDIENTE |
| OC-KEY-107 | `session.tab.select.6` | `"<leader>6,ctrl+6"` | Switch to session tab 6 | PENDIENTE |
| OC-KEY-108 | `session.tab.select.7` | `"<leader>7,ctrl+7"` | Switch to session tab 7 | PENDIENTE |
| OC-KEY-109 | `session.tab.select.8` | `"<leader>8,ctrl+8"` | Switch to session tab 8 | PENDIENTE |
| OC-KEY-110 | `session.tab.select.9` | `"<leader>9,ctrl+9"` | Switch to session tab 9 | PENDIENTE |
| OC-KEY-111 | `session.tab.select.10` | `"<leader>0,ctrl+0"` | Switch to session tab 10 | PENDIENTE |
| OC-KEY-112 | `stash.delete` | `"ctrl+d"` | Delete stash entry | PENDIENTE |
| OC-KEY-113 | `model.dialog.provider` | `"ctrl+a"` | Open provider list from model dialog | PENDIENTE |
| OC-KEY-114 | `model.dialog.favorite` | `"ctrl+f"` | Toggle model favorite status | PENDIENTE |
| OC-KEY-115 | `model.dialog.usage` | `"ctrl+u"` | Open usage limits from model dialog | PENDIENTE |
| OC-KEY-116 | `model.list` | `"<leader>m"` | List available models | PENDIENTE |
| OC-KEY-117 | `model.cycle_recent` | `"f2"` | Next recently used model | PENDIENTE |
| OC-KEY-118 | `model.cycle_recent_reverse` | `"shift+f2"` | Previous recently used model | PENDIENTE |
| OC-KEY-119 | `model.cycle_favorite` | `"none"` | Next favorite model | PENDIENTE |
| OC-KEY-120 | `model.cycle_favorite_reverse` | `"none"` | Previous favorite model | PENDIENTE |
| OC-KEY-121 | `mcp.list` | `"none"` | List MCP servers | PENDIENTE |
| OC-KEY-122 | `usage.show` | `"none"` | View usage limits | PENDIENTE |
| OC-KEY-123 | `provider.connect` | `"none"` | Connect integration | PENDIENTE |
| OC-KEY-124 | `agent.list` | `"<leader>a"` | List agents | PENDIENTE |
| OC-KEY-125 | `agent.cycle` | `"shift+tab"` | Next agent | PENDIENTE |
| OC-KEY-126 | `agent.cycle.reverse` | `"none"` | Previous agent | PENDIENTE |
| OC-KEY-127 | `variant.cycle` | `"ctrl+t"` | Cycle model variants | PENDIENTE |
| OC-KEY-128 | `variant.list` | `"none"` | List model variants | PENDIENTE |
| OC-KEY-129 | `speed.cycle` | `"none"` | Cycle model speeds | PENDIENTE |
| OC-KEY-130 | `speed.list` | `"none"` | List model speeds | PENDIENTE |
| OC-KEY-131 | `session.page.up` | `"pageup,ctrl+alt+b,kppageup"` | Scroll messages up by one page | PENDIENTE |
| OC-KEY-132 | `session.page.down` | `"pagedown,ctrl+alt+f,kppagedown"` | Scroll messages down by one page | PENDIENTE |
| OC-KEY-133 | `session.line.up` | `"ctrl+alt+y"` | Scroll messages up by one line | PENDIENTE |
| OC-KEY-134 | `session.line.down` | `"ctrl+alt+e"` | Scroll messages down by one line | PENDIENTE |
| OC-KEY-135 | `session.half.page.up` | `"ctrl+alt+u"` | Scroll messages up by half page | PENDIENTE |
| OC-KEY-136 | `session.half.page.down` | `"ctrl+alt+d"` | Scroll messages down by half page | PENDIENTE |
| OC-KEY-137 | `session.first` | `"ctrl+g,home,alt+home,kphome"` | Navigate to first message | PENDIENTE |
| OC-KEY-138 | `session.last` | `"ctrl+alt+g,end,kpend"` | Navigate to last message | PENDIENTE |
| OC-KEY-139 | `session.message.next` | `"none"` | Navigate to next message | PENDIENTE |
| OC-KEY-140 | `session.message.previous` | `"none"` | Navigate to previous message | PENDIENTE |
| OC-KEY-141 | `session.message.user.next` | `"none"` | Navigate to next user message | PENDIENTE |
| OC-KEY-142 | `session.message.user.previous` | `"none"` | Navigate to previous user message | PENDIENTE |
| OC-KEY-143 | `session.messages_last_user` | `"alt+end"` | Navigate to last user message | PENDIENTE |
| OC-KEY-144 | `messages.copy` | `"<leader>y"` | Copy message | PENDIENTE |
| OC-KEY-145 | `session.undo` | `"<leader>u"` | Undo message | PENDIENTE |
| OC-KEY-146 | `session.redo` | `"<leader>r"` | Redo message | PENDIENTE |
| OC-KEY-147 | `session.toggle.thinking` | `"none"` | Toggle thinking blocks visibility | PENDIENTE |
| OC-KEY-148 | `prompt.submit` | `"none"` | Submit prompt | PENDIENTE |
| OC-KEY-149 | `prompt.queue` | `"<leader>return"` | Queue prompt | PENDIENTE |
| OC-KEY-150 | `prompt.editor_context.clear` | `"none"` | Clear editor context | PENDIENTE |
| OC-KEY-151 | `prompt.images.view` | `"<leader>i"` | View image attachments | PENDIENTE |
| OC-KEY-152 | `prompt.skills` | `"none"` | Open skill selector | PENDIENTE |
| OC-KEY-153 | `prompt.stash` | `"none"` | Stash prompt | PENDIENTE |
| OC-KEY-154 | `prompt.stash.pop` | `"none"` | Pop stashed prompt | PENDIENTE |
| OC-KEY-155 | `prompt.stash.list` | `"none"` | List stashed prompts | PENDIENTE |
| OC-KEY-156 | `prompt.clear` | `"ctrl+c"` | Clear input field | PENDIENTE |
| OC-KEY-157 | `prompt.paste` | `{ key: "ctrl+v", preventDefault: false }` | Paste from clipboard | PENDIENTE |
| OC-KEY-158 | `input.submit` | `"return"` | Submit input | PENDIENTE |
| OC-KEY-159 | `input.newline` | `"shift+return,ctrl+return,alt+return,ctrl+j"` | Insert newline in input | PENDIENTE |
| OC-KEY-160 | `input.move.left` | `"left,ctrl+b"` | Move cursor left in input | PENDIENTE |
| OC-KEY-161 | `input.move.right` | `"right,ctrl+f"` | Move cursor right in input | PENDIENTE |
| OC-KEY-162 | `input.move.up` | `"up"` | Move cursor up in input | PENDIENTE |
| OC-KEY-163 | `input.move.down` | `"down"` | Move cursor down in input | PENDIENTE |
| OC-KEY-164 | `input.select.left` | `"shift+left"` | Select left in input | PENDIENTE |
| OC-KEY-165 | `input.select.right` | `"shift+right"` | Select right in input | PENDIENTE |
| OC-KEY-166 | `input.select.up` | `"shift+up"` | Select up in input | PENDIENTE |
| OC-KEY-167 | `input.select.down` | `"shift+down"` | Select down in input | PENDIENTE |
| OC-KEY-168 | `input.line.home` | `"ctrl+a"` | Move to start of line in input | PENDIENTE |
| OC-KEY-169 | `input.line.end` | `"ctrl+e"` | Move to end of line in input | PENDIENTE |
| OC-KEY-170 | `input.select.line.home` | `"ctrl+shift+a"` | Select to start of line in input | PENDIENTE |
| OC-KEY-171 | `input.select.line.end` | `"ctrl+shift+e"` | Select to end of line in input | PENDIENTE |
| OC-KEY-172 | `input.visual.line.home` | `"alt+a"` | Move to start of visual line in input | PENDIENTE |
| OC-KEY-173 | `input.visual.line.end` | `"alt+e"` | Move to end of visual line in input | PENDIENTE |
| OC-KEY-174 | `input.select.visual.line.home` | `"alt+shift+a"` | Select to start of visual line in input | PENDIENTE |
| OC-KEY-175 | `input.select.visual.line.end` | `"alt+shift+e"` | Select to end of visual line in input | PENDIENTE |
| OC-KEY-176 | `input.buffer.home` | `"none"` | Move to start of buffer in input | PENDIENTE |
| OC-KEY-177 | `input.buffer.end` | `"none"` | Move to end of buffer in input | PENDIENTE |
| OC-KEY-178 | `input.select.buffer.home` | `"shift+home"` | Select to start of buffer in input | PENDIENTE |
| OC-KEY-179 | `input.select.buffer.end` | `"shift+end"` | Select to end of buffer in input | PENDIENTE |
| OC-KEY-180 | `input.delete.line` | `"ctrl+shift+d"` | Delete line in input | PENDIENTE |
| OC-KEY-181 | `input.delete.to.line.end` | `"ctrl+k"` | Delete to end of line in input | PENDIENTE |
| OC-KEY-182 | `input.delete.to.line.start` | `"ctrl+u"` | Delete to start of line in input | PENDIENTE |
| OC-KEY-183 | `input.backspace` | `"backspace,shift+backspace"` | Backspace in input | PENDIENTE |
| OC-KEY-184 | `input.delete` | `"ctrl+d,delete,shift+delete"` | Delete character in input | PENDIENTE |
| OC-KEY-185 | `input.undo` | `"ctrl+-,super+z"` | Undo in input | PENDIENTE |
| OC-KEY-186 | `input.redo` | `"ctrl+.,super+shift+z"` | Redo in input | PENDIENTE |
| OC-KEY-187 | `input.word.forward` | `"alt+f,alt+right,ctrl+right"` | Move word forward in input | PENDIENTE |
| OC-KEY-188 | `input.word.backward` | `"alt+b,alt+left,ctrl+left"` | Move word backward in input | PENDIENTE |
| OC-KEY-189 | `input.select.word.forward` | `"alt+shift+f,alt+shift+right"` | Select word forward in input | PENDIENTE |
| OC-KEY-190 | `input.select.word.backward` | `"alt+shift+b,alt+shift+left"` | Select word backward in input | PENDIENTE |
| OC-KEY-191 | `input.delete.word.forward` | `"alt+d,alt+delete,ctrl+delete"` | Delete word forward in input | PENDIENTE |
| OC-KEY-192 | `input.delete.word.backward` | `"ctrl+w,ctrl+backspace,alt+backspace"` | Delete word backward in input | PENDIENTE |
| OC-KEY-193 | `input.select.all` | `"super+a"` | Select all in input | PENDIENTE |
| OC-KEY-194 | `prompt.history.previous` | `"up"` | Previous history item | PENDIENTE |
| OC-KEY-195 | `prompt.history.next` | `"down"` | Next history item | PENDIENTE |
| OC-KEY-196 | `composer.subagent.up` | `"up"` | Previous subagent | PENDIENTE |
| OC-KEY-197 | `composer.subagent.down` | `"down"` | Next subagent | PENDIENTE |
| OC-KEY-198 | `composer.subagent.select` | `"return"` | Navigate to subagent | PENDIENTE |
| OC-KEY-199 | `composer.subagent.interrupt` | `"ctrl+d"` | Interrupt subagent | PENDIENTE |
| OC-KEY-200 | `composer.shell.up` | `"up"` | Previous shell | PENDIENTE |
| OC-KEY-201 | `composer.shell.down` | `"down"` | Next shell | PENDIENTE |
| OC-KEY-202 | `composer.shell.select` | `"return"` | View shell output | PENDIENTE |
| OC-KEY-203 | `composer.shell.kill` | `"ctrl+d"` | Kill shell command | PENDIENTE |
| OC-KEY-204 | `composer.script.up` | `"up"` | Previous script | PENDIENTE |
| OC-KEY-205 | `composer.script.down` | `"down"` | Next script | PENDIENTE |
| OC-KEY-206 | `composer.script.cancel` | `"ctrl+d"` | Cancel script | PENDIENTE |
| OC-KEY-207 | `composer.terminal.up` | `"up,k"` | Previous terminal | PENDIENTE |
| OC-KEY-208 | `composer.terminal.down` | `"down,j"` | Next terminal | PENDIENTE |
| OC-KEY-209 | `composer.terminal.select` | `"return"` | Select terminal | PENDIENTE |
| OC-KEY-210 | `dialog.select.prev` | `"up,ctrl+p"` | Move to previous dialog item | PENDIENTE |
| OC-KEY-211 | `dialog.select.next` | `"down,ctrl+n"` | Move to next dialog item | PENDIENTE |
| OC-KEY-212 | `dialog.select.page_up` | `"pageup"` | Move up one page in dialog | PENDIENTE |
| OC-KEY-213 | `dialog.select.page_down` | `"pagedown"` | Move down one page in dialog | PENDIENTE |
| OC-KEY-214 | `dialog.select.home` | `"home"` | Move to first dialog item | PENDIENTE |
| OC-KEY-215 | `dialog.select.end` | `"end"` | Move to last dialog item | PENDIENTE |
| OC-KEY-216 | `dialog.select.submit` | `"return"` | Submit selected dialog item | PENDIENTE |
| OC-KEY-217 | `dialog.prompt.submit` | `"return"` | Submit dialog prompt | PENDIENTE |
| OC-KEY-218 | `dialog.integration.rename` | `"ctrl+r"` | Rename integration account | PENDIENTE |
| OC-KEY-219 | `dialog.integration.delete` | `"ctrl+d"` | Delete integration account | PENDIENTE |
| OC-KEY-220 | `dialog.integration.copy` | `"tab"` | Copy authorization link | PENDIENTE |
| OC-KEY-221 | `dialog.worktree.generate` | `"tab"` | Generate worktree name | PENDIENTE |
| OC-KEY-222 | `dialog.move_session.new` | `"ctrl+a"` | New worktree | PENDIENTE |
| OC-KEY-223 | `dialog.move_session.move` | `"ctrl+m"` | Move session to worktree | PENDIENTE |
| OC-KEY-224 | `dialog.move_session.delete` | `"ctrl+d"` | Delete worktree | PENDIENTE |
| OC-KEY-225 | `dialog.move_session.refresh` | `"ctrl+r"` | Refresh worktrees | PENDIENTE |
| OC-KEY-226 | `prompt.autocomplete.prev` | `"up,ctrl+p"` | Move to previous autocomplete item | PENDIENTE |
| OC-KEY-227 | `prompt.autocomplete.next` | `"down,ctrl+n"` | Move to next autocomplete item | PENDIENTE |
| OC-KEY-228 | `prompt.autocomplete.hide` | `"escape"` | Hide autocomplete | PENDIENTE |
| OC-KEY-229 | `prompt.autocomplete.select` | `"return"` | Select autocomplete item | PENDIENTE |
| OC-KEY-230 | `prompt.autocomplete.complete` | `"tab"` | Complete autocomplete item | PENDIENTE |
| OC-KEY-231 | `permission.prompt.fullscreen` | `"ctrl+f"` | Toggle permission prompt fullscreen | PENDIENTE |
| OC-KEY-232 | `plugins.toggle` | `"return"` | Toggle plugin | PENDIENTE |
| OC-KEY-233 | `dialog.mcp.toggle` | `"space"` | Toggle MCP server | PENDIENTE |
| OC-KEY-234 | `dialog.plugins.error` | `"space"` | View plugin error | PENDIENTE |
| OC-KEY-235 | `dialog.plugins.update` | `"ctrl+u"` | Update plugin from plugin dialog | PENDIENTE |
| OC-KEY-236 | `dialog.plugins.check` | `"ctrl+r"` | Check for plugin updates from plugin dialog | PENDIENTE |
| OC-KEY-237 | `terminal.suspend` | `"ctrl+z"` | Suspend terminal | PENDIENTE |
| OC-KEY-238 | `terminal.title.toggle` | `"none"` | Toggle terminal title | PENDIENTE |
| OC-KEY-239 | `plugins.list` | `"none"` | Open plugin manager dialog | PENDIENTE |
| OC-KEY-240 | `which-key.toggle` | `"ctrl+alt+k"` | Toggle which-key panel | PENDIENTE |
| OC-KEY-241 | `which-key.layout.toggle` | `"ctrl+alt+shift+k"` | Switch which-key layout | PENDIENTE |
| OC-KEY-242 | `which-key.pending.toggle` | `"ctrl+alt+shift+p"` | Toggle which-key pending preview | PENDIENTE |
| OC-KEY-243 | `which-key.group.previous` | `"ctrl+alt+left,ctrl+alt+["` | Previous which-key group | PENDIENTE |
| OC-KEY-244 | `which-key.group.next` | `"ctrl+alt+right,ctrl+alt+]"` | Next which-key group | PENDIENTE |
| OC-KEY-245 | `which-key.scroll.up` | `"ctrl+alt+up,ctrl+alt+p"` | Scroll which-key up | PENDIENTE |
| OC-KEY-246 | `which-key.scroll.down` | `"ctrl+alt+down,ctrl+alt+n"` | Scroll which-key down | PENDIENTE |
| OC-KEY-247 | `which-key.page.up` | `"ctrl+alt+pageup"` | Page which-key up | PENDIENTE |
| OC-KEY-248 | `which-key.page.down` | `"ctrl+alt+pagedown"` | Page which-key down | PENDIENTE |
| OC-KEY-249 | `which-key.home` | `"ctrl+alt+home"` | Jump to first which-key binding | PENDIENTE |
| OC-KEY-250 | `which-key.end` | `"ctrl+alt+end"` | Jump to last which-key binding | PENDIENTE |

### Operaciones del servidor (195)

> Todas responden por HTTP real sin 501/405/5xx (`contrato_completo_195_operaciones_sin_501_ni_5xx`). La paridad semántica de cada operación sigue PENDIENTE de test diferencial.

| id | Método | Ruta | operationId | Estado |
|---|---|---|---|---|
| OC-SRV-001 | GET | `/api/info` | `server.info` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-002 | POST | `/api/pair` | `server.pair` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-003 | GET | `/auth/connect/{code}` | `server.connect` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-004 | GET | `/api/location` | `location.get` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-005 | POST | `/api/location/reload` | `location.reload` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-006 | GET | `/api/agent` | `agent.list` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-007 | GET | `/api/agent/{agentID}` | `agent.get` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-008 | GET | `/api/plugin` | `plugin.list` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-009 | GET | `/api/plugin/gui` | `plugin.gui` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-010 | POST | `/api/plugin/check` | `plugin.check` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-011 | POST | `/api/plugin/update` | `plugin.update` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-012 | GET | `/api/session` | `session.list` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-013 | POST | `/api/session` | `session.create` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-014 | GET | `/api/experimental/session/stats` | `experimental.session.stats` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-015 | POST | `/api/experimental/session/import` | `experimental.session.import` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-016 | GET | `/api/experimental/session/{sessionID}/export` | `experimental.session.export` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-017 | GET | `/api/session/active` | `session.active` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-018 | GET | `/api/session/{sessionID}` | `session.get` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-019 | DELETE | `/api/session/{sessionID}` | `session.remove` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-020 | PATCH | `/api/session/{sessionID}` | `session.update` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-021 | POST | `/api/session/{sessionID}/fork` | `session.fork` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-022 | POST | `/api/session/{sessionID}/agent` | `session.switchAgent` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-023 | POST | `/api/session/{sessionID}/model` | `session.switchModel` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-024 | POST | `/api/session/{sessionID}/move` | `session.move` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-025 | POST | `/api/session/{sessionID}/prompt` | `session.prompt` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-026 | POST | `/api/session/{sessionID}/command` | `session.command` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-027 | POST | `/api/experimental/session/{sessionID}/skill` | `experimental.session.skill` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-028 | POST | `/api/session/{sessionID}/synthetic` | `session.synthetic` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-029 | POST | `/api/session/{sessionID}/shell` | `session.shell` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-030 | POST | `/api/session/{sessionID}/compact` | `session.compact` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-031 | POST | `/api/experimental/session/{sessionID}/wait` | `experimental.session.wait` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-032 | POST | `/api/session/{sessionID}/revert/stage` | `session.revert.stage` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-033 | DELETE | `/api/session/{sessionID}/revert` | `session.revert.clear` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-034 | POST | `/api/session/{sessionID}/revert/commit` | `session.revert.commit` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-035 | GET | `/api/session/{sessionID}/context` | `session.context` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-036 | GET | `/api/session/{sessionID}/diff` | `session.diff` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-037 | GET | `/api/session/{sessionID}/inbox` | `session.inbox.list` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-038 | DELETE | `/api/session/{sessionID}/inbox/{inboxID}` | `session.inbox.cancel` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-039 | PATCH | `/api/session/{sessionID}/inbox/{inboxID}` | `session.inbox.update` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-040 | GET | `/api/experimental/session/{sessionID}/instructions/entries` | `experimental.session.instructions.entry.list` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-041 | PUT | `/api/experimental/session/{sessionID}/instructions/entries/{key}` | `experimental.session.instructions.entry.put` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-042 | DELETE | `/api/experimental/session/{sessionID}/instructions/entries/{key}` | `experimental.session.instructions.entry.remove` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-043 | POST | `/api/session/{sessionID}/generate` | `session.generate` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-044 | GET | `/api/experimental/session/{sessionID}/log` | `experimental.session.log` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-045 | POST | `/api/session/{sessionID}/interrupt` | `session.interrupt` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-046 | POST | `/api/session/{sessionID}/background` | `session.background` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-047 | GET | `/api/session/{sessionID}/message/{messageID}` | `session.message.get` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-048 | GET | `/api/session/{sessionID}/form` | `session.form.list` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-049 | POST | `/api/session/{sessionID}/form` | `session.form.create` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-050 | GET | `/api/session/{sessionID}/form/{formID}` | `session.form.get` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-051 | DELETE | `/api/session/{sessionID}/form/{formID}` | `session.form.cancel` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-052 | POST | `/api/session/{sessionID}/form/{formID}/reply` | `session.form.reply` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-053 | PUT | `/api/session/{sessionID}/environment` | `session.environment` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-054 | POST | `/api/session/{sessionID}/view` | `session.view` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-055 | GET | `/api/session/{sessionID}/message` | `session.message.list` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-056 | GET | `/api/model` | `model.list` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-057 | GET | `/api/model/default` | `model.default` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-058 | POST | `/api/experimental/generate/text` | `experimental.generate.text` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-059 | POST | `/api/experimental/generate` | `experimental.generate.textLegacy` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-060 | POST | `/api/experimental/generate/image` | `experimental.generate.image` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-061 | POST | `/api/experimental/generate/video` | `experimental.generate.video.create` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-062 | GET | `/api/experimental/generate/video/{id}` | `experimental.generate.video.get` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-063 | POST | `/api/experimental/generate/decisions` | `experimental.generate.decisions` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-064 | GET | `/api/experimental/voice/models` | `experimental.voice.models` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-065 | POST | `/api/experimental/voice/session` | `experimental.voice.session` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-066 | GET | `/api/provider` | `provider.list` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-067 | GET | `/api/provider/{providerID}` | `provider.get` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-068 | GET | `/api/integration` | `integration.list` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-069 | GET | `/api/integration/{integrationID}` | `integration.get` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-070 | POST | `/api/experimental/integration/wellknown` | `experimental.integration.wellknown.add` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-071 | POST | `/api/integration/{integrationID}/connect/key` | `integration.connect.key` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-072 | POST | `/api/integration/{integrationID}/connect/external` | `integration.connect.external` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-073 | POST | `/api/integration/{integrationID}/connect/oauth` | `integration.oauth.connect` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-074 | GET | `/api/integration/{integrationID}/connect/oauth/{attemptID}` | `integration.oauth.status` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-075 | DELETE | `/api/integration/{integrationID}/connect/oauth/{attemptID}` | `integration.oauth.cancel` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-076 | POST | `/api/integration/{integrationID}/connect/oauth/{attemptID}/complete` | `integration.oauth.complete` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-077 | POST | `/api/integration/{integrationID}/connect/command` | `integration.command.connect` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-078 | GET | `/api/integration/{integrationID}/connect/command/{attemptID}` | `integration.command.status` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-079 | DELETE | `/api/integration/{integrationID}/connect/command/{attemptID}` | `integration.command.cancel` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-080 | GET | `/api/mcp` | `mcp.list` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-081 | PUT | `/api/experimental/mcp/{server}` | `experimental.mcp.add` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-082 | DELETE | `/api/experimental/mcp/{server}` | `experimental.mcp.remove` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-083 | POST | `/api/experimental/mcp/{server}/connect` | `experimental.mcp.connect` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-084 | POST | `/api/experimental/mcp/{server}/disconnect` | `experimental.mcp.disconnect` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-085 | GET | `/api/mcp/resource` | `mcp.resource.catalog` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-086 | POST | `/api/experimental/client-mcp/token` | `experimental.mcp.client.token` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-087 | GET | `/api/experimental/client-mcp` | `experimental.mcp.client` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-088 | GET | `/api/credential` | `credential.list` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-089 | POST | `/api/credential` | `credential.create` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-090 | PATCH | `/api/credential/{credentialID}` | `credential.update` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-091 | DELETE | `/api/credential/{credentialID}` | `credential.remove` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-092 | POST | `/api/credential/{credentialID}/activate` | `credential.activate` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-093 | GET | `/api/project` | `project.list` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-094 | PATCH | `/api/project/{projectID}` | `project.update` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-095 | GET | `/api/form` | `form.list` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-096 | GET | `/api/permission/request` | `permission.request.list` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-097 | GET | `/api/permission/saved` | `permission.saved.list` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-098 | PATCH | `/api/permission/saved/{id}` | `permission.saved.update` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-099 | DELETE | `/api/permission/saved/{id}` | `permission.saved.remove` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-100 | POST | `/api/session/{sessionID}/permission` | `session.permission.create` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-101 | GET | `/api/session/{sessionID}/permission` | `session.permission.list` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-102 | GET | `/api/session/{sessionID}/permission/{requestID}` | `session.permission.get` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-103 | POST | `/api/session/{sessionID}/permission/{requestID}/reply` | `session.permission.reply` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-104 | GET | `/api/fs/read/*` | `fs.read` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-105 | GET | `/api/fs/list` | `fs.list` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-106 | GET | `/api/fs/find` | `fs.find` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-107 | POST | `/api/experimental/fs/write` | `experimental.fs.write` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-108 | POST | `/api/experimental/fs/watch` | `experimental.fs.watch` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-109 | DELETE | `/api/experimental/fs/watch` | `experimental.fs.unwatch` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-110 | GET | `/api/command` | `command.list` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-111 | GET | `/api/skill` | `skill.list` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-112 | GET | `/api/experimental/skill/{skillID}/file/*` | `experimental.skill.file` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-113 | POST | `/api/rpc/{rpcID}/{method}` | `rpc.call` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-114 | GET | `/api/event` | `event.subscribe` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-115 | GET | `/api/pty` | `pty.list` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-116 | POST | `/api/pty` | `pty.create` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-117 | GET | `/api/pty/{ptyID}` | `pty.get` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-118 | PUT | `/api/pty/{ptyID}` | `pty.update` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-119 | DELETE | `/api/pty/{ptyID}` | `pty.remove` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-120 | POST | `/api/pty/{ptyID}/connect-token` | `pty.connect.token` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-121 | GET | `/api/pty/{ptyID}/connect` | `pty.connect` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-122 | GET | `/api/experimental/session/{sessionID}/terminal/read` | `experimental.persistentPty.read` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-123 | GET | `/api/experimental/session/{sessionID}/terminal` | `experimental.persistentPty.list` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-124 | POST | `/api/experimental/session/{sessionID}/terminal` | `experimental.persistentPty.create` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-125 | POST | `/api/experimental/persistent-pty/shutdown` | `experimental.persistentPty.shutdown` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-126 | POST | `/api/experimental/persistent-pty/handoff` | `experimental.persistentPty.handoff` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-127 | GET | `/api/experimental/persistent-pty/{ptyID}` | `experimental.persistentPty.get` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-128 | PUT | `/api/experimental/persistent-pty/{ptyID}` | `experimental.persistentPty.update` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-129 | DELETE | `/api/experimental/persistent-pty/{ptyID}` | `experimental.persistentPty.remove` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-130 | GET | `/api/experimental/persistent-pty/{ptyID}/snapshot` | `experimental.persistentPty.snapshot` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-131 | POST | `/api/experimental/persistent-pty/{ptyID}/connect-token` | `experimental.persistentPty.connectToken` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-132 | GET | `/api/experimental/persistent-pty/{ptyID}/connect` | `experimental.persistentPty.connect` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-133 | GET | `/api/experimental/media/{hash}` | `experimental.media.get` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-134 | GET | `/api/experimental/blob/{id}` | `experimental.blob.get` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-135 | GET | `/api/experimental/browser/tunnel` | `experimental.browser.tunnel` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-136 | POST | `/api/experimental/automation` | `experimental.automation.create` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-137 | GET | `/api/experimental/automation` | `experimental.automation.list` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-138 | GET | `/api/experimental/automation/{automationID}` | `experimental.automation.get` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-139 | DELETE | `/api/experimental/automation/{automationID}` | `experimental.automation.delete` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-140 | POST | `/api/experimental/automation/{automationID}/pause` | `experimental.automation.pause` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-141 | POST | `/api/experimental/automation/{automationID}/resume` | `experimental.automation.resume` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-142 | GET | `/api/experimental/artifacts/providers` | `experimental.artifacts.providers` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-143 | GET | `/api/experimental/artifacts` | `experimental.artifacts.list` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-144 | POST | `/api/experimental/artifacts` | `experimental.artifacts.create` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-145 | GET | `/api/experimental/artifacts/{artifactID}` | `experimental.artifacts.get` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-146 | PATCH | `/api/experimental/artifacts/{artifactID}` | `experimental.artifacts.update` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-147 | DELETE | `/api/experimental/artifacts/{artifactID}` | `experimental.artifacts.delete` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-148 | GET | `/api/experimental/artifacts/{artifactID}/view/*` | `experimental.artifacts.view` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-149 | GET | `/api/experimental/job` | `experimental.job.list` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-150 | POST | `/api/experimental/job/{id}/cancel` | `experimental.job.cancel` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-151 | GET | `/api/experimental/machine/link` | `experimental.machine.link` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-152 | GET | `/api/experimental/machine` | `experimental.machine.list` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-153 | POST | `/api/experimental/machine` | `experimental.machine.add` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-154 | DELETE | `/api/experimental/machine/{name}` | `experimental.machine.remove` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-155 | GET | `/api/experimental/push` | `experimental.push.get` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-156 | PUT | `/api/experimental/push/device/{deviceID}` | `experimental.push.device.register` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-157 | DELETE | `/api/experimental/push/device/{deviceID}` | `experimental.push.device.remove` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-158 | PATCH | `/api/experimental/push/device/{deviceID}` | `experimental.push.device.update` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-159 | PUT | `/api/experimental/push/device/{deviceID}/session/{sessionID}` | `experimental.push.device.session.set` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-160 | DELETE | `/api/experimental/push/device/{deviceID}/session/{sessionID}` | `experimental.push.device.session.remove` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-161 | PUT | `/api/experimental/push/session/{sessionID}` | `experimental.push.session.set` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-162 | DELETE | `/api/experimental/push/session/{sessionID}` | `experimental.push.session.remove` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-163 | PUT | `/api/experimental/push/settings` | `experimental.push.settings.set` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-164 | POST | `/api/experimental/space/write` | `experimental.space.write` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-165 | POST | `/api/experimental/space/sync` | `experimental.space.sync` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-166 | POST | `/api/experimental/space/subscribe` | `experimental.space.subscribe` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-167 | POST | `/api/experimental/space/unsubscribe` | `experimental.space.unsubscribe` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-168 | POST | `/api/experimental/space/reset` | `experimental.space.reset` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-169 | GET | `/api/shell` | `shell.list` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-170 | POST | `/api/shell` | `shell.create` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-171 | GET | `/api/shell/{id}` | `shell.get` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-172 | DELETE | `/api/shell/{id}` | `shell.remove` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-173 | GET | `/api/shell/{id}/output` | `shell.output` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-174 | GET | `/api/reference` | `reference.list` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-175 | GET | `/api/worktree` | `worktree.list` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-176 | POST | `/api/worktree` | `worktree.create` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-177 | DELETE | `/api/worktree` | `worktree.remove` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-178 | POST | `/api/worktree/refresh` | `worktree.refresh` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-179 | POST | `/api/vcs/init` | `vcs.init` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-180 | GET | `/api/vcs` | `vcs.get` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-181 | GET | `/api/vcs/base` | `vcs.base` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-182 | GET | `/api/vcs/status` | `vcs.status` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-183 | GET | `/api/vcs/branch` | `vcs.branch.list` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-184 | GET | `/api/vcs/diff` | `vcs.diff` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-185 | POST | `/api/debug/heap-dump` | `debug.heapDump` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-186 | GET | `/api/debug/location` | `debug.location.list` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-187 | DELETE | `/api/debug/location` | `debug.location.evict` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-188 | GET | `/api/experimental/migration/v1` | `experimental.migration.v1.status` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-189 | GET | `/api/websearch/provider` | `websearch.providers` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-190 | POST | `/api/websearch` | `websearch.query` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-191 | GET | `/api/experimental/usage/limits` | `experimental.usage.limits` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-192 | GET | `/api/experimental/flag` | `experimental.flag.get` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-193 | GET | `/api/config` | `config.get` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-194 | GET | `/api/config/shell` | `config.shells` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |
| OC-SRV-195 | PATCH | `/api/experimental/config` | `experimental.config.update` | PARCIAL: responde sin 501/5xx; semántica PENDIENTE |

## Superficie CLI completa de OpenCode 2.4.3 (salida real de `opencode-243 --help`)

FLAGS:
`--standalone`, `--server <string>`, `--auto`, `--continue/-c`, `--session/-s <string>`, `--prompt <string>`.

GLOBAL FLAGS:
`--help/-h`, `--version/-v`, `--wizard`, `--completions <bash|zsh|fish|powershell|sh|pwsh>`, `--log-level <all|trace|debug|info|warn|warning|error|fatal|none>`, `--print-logs`.

SUBCOMMANDS (21):
`upgrade/update`, `uninstall`, `acp`, `api`, `debug`, `auth`, `mcp`, `plugin`, `models`, `stats`, `mini`, `run`, `session`, `service`, `reload`, `machine`, `pair`, `serve`.

FLAGS REALES DE `run`:
`--continue/-c`, `--session/-s`, `--fork`, `--worktree/-w [=name]`, `--model/-m` (`provider/model#variant`), `--agent`, `--format` (`default|json`), `--file/-f`, `--title`, `--archived`, `--thinking`, `--auto`.

### Elementos que faltaban en el inventario y su estado real

| # | Elemento | Estado en AflyxCode | Acción |
|---|---|---|---|
| OC-CLI-021 | `upgrade/update` | FALTA | Comandoown + canal stable/nightly (ya hay updater interno) |
| OC-CLI-022 | `uninstall` | FALTA | Comando con conservación de sesiones/config |
| OC-CLI-023 | `api` | FALTA | Cliente de peticiones al servidor (hay `post`) |
| OC-CLI-024 | `debug` | FALTA | Agrupar heap-dump/locations/pty |
| OC-CLI-025 | `reload` | FALTA | Recargar configuración |
| OC-CLI-026 | `machine` | FALTA | Listar/agregar/quitar máquinas (hay backend/ssh) |
| OC-CLI-027 | `pair` | FALTA | Emitir enlaces de emparejamiento (hay backend HTTP) |
| OC-CLI-028 | `--version/-v` | HECHO | Ya existe |
| OC-CLI-029 | `--wizard` | FALTA en producto (bandera ya añadida) | Implementar flujo guiado |
| OC-CLI-030 | `--completions sh/pwsh` | PARCIAL | Faltan alias `sh`/`pwsh` |

### Sobre effort/providers/connect

- `effort`: **no aparece en el `--help` real de OpenCode 2.4.3**; pertenece a la semántica de razonamiento de proveedores (Claude/Codex/Gemini). Nuestro `--thinking` y el campo `effort` del catálogo cubren la capacidad, pero no es un flag CLI del rival en esta versión. No debe inventarse como bandera del rival.
- `providers`: no es subcomando en 2.4.3; los proveedores se gestionan con `auth`, `models` y `mcp`. Nosotros tenemos `settings models`, `models`, `auth` y `mcp`; falta el alias `providers`.
- `connect`: tampoco es subcomando en 2.4.3; la conexión remota es `pair` + `machine` + `--server`. Nuestro equivalente es `--server`, `remote/pair` y backends; falta el nombre `connect` como alias.

Regla corregida: todo elemento del dossier debe salir de la salida real del binario (`--help`, `subcommand --help`) o de archivo fuente con ruta/línea; nunca de memoria ni de una lista previa incompleta.

## DSH

- Fuente: binario `dsh` 0.2.2-rc.5 instalado. Superficies a inventariar: CLI, TUI, server/API, tools, providers, plugins, skills, modos, monetización.
- Estado: PENDIENTE de inventario elemento a elemento. Se hará en el bloque DSH después de cerrar OpenCode primario.

## Hermes Agent

- Fuente: `~/hermes-agent/` (repo local) + binario `hermes`.
- Estado: PENDIENTE de inventario.

## Claude Code

- Fuente: binario `claude` (sin runtime nativo en este entorno) y documentación oficial por web.
- Estado: PENDIENTE; usar websearch/webfetch y registrar URLs.

## ZCode

- Fuente: `zcode` (zcode-app-cli 3.11.2-24, runtime 0.16.5).
- Estado: PENDIENTE de inventario.

## Codex, Kilo, QCode, Cline, Gemini CLI

- Sin fuente local verificada. Se investigan en la web oficial y se registran con URL, fecha y versión.
- Estado: PENDIENTE.

## Cola de llenado

1. Terminar OpenCode: tools interactive `question`, permisos, modos, fases de sesión (ver `INTERACTIVE-PHASES-PLAN.md`).
2. DSH: CLI/TUI/server/tools/providers/monetización.
3. Hermes: CLI/TUI/tools/plugins/skills.
4. Claude Code: CLI/TUI/hooks/skills/plugins/planes.
5. ZCode, Codex, Kilo, QCode, Cline, Gemini CLI por web oficial.
6. Mejoras propias por elemento, sin romper compatibilidad.

## Pruebas de la competencia (investigadas)

| Producto | Fuente exacta | Cómo prueban | Qué copiamos |
|---|---|---|---|
| OpenCode 2.4.3 | `app/package.json`, `cli/package.json`, `core/package.json`, `tui/package.json`, `app/e2e/` | `bun test --only-failures --isolate`; Playwright componentes y regresión; `test:stability` con `oracle`/`fixture`; `tsc`/`bun check` | unitario + E2E HTTP real + TUI por teclas + propiedades aleatorias + clippy; mínimo 3 tests por elemento |
| Hermes Agent | `pyproject.toml`, `tests/acp/` | `pytest`, `pytest-asyncio`, tests ACP de permisos/MCP/sesión | tests de permisos, sesión y herramientas reales con effects |

## QvaPay (flujo real verificado)

- Fuente: `https://www.qvapay.com/docs/merchants/create-invoice`, `/charge`, `/balance`, `/authorize-payments`.
- Cobro con factura: `POST /v2/create_invoice` (`app-id`, `app-secret`, `amount`, `description`, `callback_url`, `remote_id`) devuelve URL de pago pública; webhook HTTPS confirma.
- Cobro directo: usuario autoriza (`/v2/authorize_payments`), luego `POST /v2/charge` con `auth_secret`, `remote_id`, `order_id`, `idempotency_key`.
- Saldo: `POST /v2/balance`. Webhook: `data` base64 + `token` HMAC-SHA256 hexadecimal.
- Comisión: 0.5% pagada por el usuario en cobros directos; KYC y cuenta de retiro son del merchant, nunca del repo.
- En AflyxCode: configuración por entorno del despliegue; tests con mock; sin credenciales ⇒ 400 accionable.
