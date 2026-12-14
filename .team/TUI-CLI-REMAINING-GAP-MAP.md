# Mapa completo de lo que falta: TUI/CLI 100% igual a OpenCode 2.4.3

> Generado por cruce automático (2026-12-13) entre el binario instalado (`--help` de raíz y subcomandos, 250 keybinds, nota slash del usuario) y nuestro código (`tui.rs`, `settings.rs`, `cli.rs`, `prompt.rs`). Sin cargo local: la verificación es CI en GitHub.

## Números

- Keybinds del rival: **250**; mencionados/cableados en nuestra TUI: **8**; **sin cablear: 242**.
- Órdenes slash de la nota: **52**; en COMMANDS: **34**; reconocidas por el parser canónico: **47**.
- Subcomandos CLI: 18 en el rival (ver §2).

## 1. Keybinds SIN cablear en AflyxCode (acción = teclas — descripción)


### agent (2)

- `agent.cycle` = `"shift+tab"` — Next agent
- `agent.cycle.reverse` = `"none"` — Previous agent

### app (8)

- `app.clear` = `"ctrl+l"` — Clear the screen in mini
- `app.debug` = `"none"` — Toggle debug panel
- `app.console` = `"none"` — Toggle console
- `app.scrap` = `"none"` — Open scrap screen
- `app.toggle.animations` = `"none"` — Toggle animations
- `app.toggle.file_context` = `"none"` — Toggle file context
- `app.toggle.diffwrap` = `"none"` — Toggle diff wrapping
- `app.toggle.paste_summary` = `"none"` — Toggle paste summary

### command (1)

- `command.palette.show` = `"ctrl+p"` — List available commands

### composer (14)

- `composer.subagent.up` = `"up"` — Previous subagent
- `composer.subagent.down` = `"down"` — Next subagent
- `composer.subagent.select` = `"return"` — Navigate to subagent
- `composer.subagent.interrupt` = `"ctrl+d"` — Interrupt subagent
- `composer.shell.up` = `"up"` — Previous shell
- `composer.shell.down` = `"down"` — Next shell
- `composer.shell.select` = `"return"` — View shell output
- `composer.shell.kill` = `"ctrl+d"` — Kill shell command
- `composer.script.up` = `"up"` — Previous script
- `composer.script.down` = `"down"` — Next script
- `composer.script.cancel` = `"ctrl+d"` — Cancel script
- `composer.terminal.up` = `"up,k"` — Previous terminal
- `composer.terminal.down` = `"down,j"` — Next terminal
- `composer.terminal.select` = `"return"` — Select terminal

### dialog (20)

- `dialog.select.prev` = `"up,ctrl+p"` — Move to previous dialog item
- `dialog.select.next` = `"down,ctrl+n"` — Move to next dialog item
- `dialog.select.page_up` = `"pageup"` — Move up one page in dialog
- `dialog.select.page_down` = `"pagedown"` — Move down one page in dialog
- `dialog.select.home` = `"home"` — Move to first dialog item
- `dialog.select.end` = `"end"` — Move to last dialog item
- `dialog.select.submit` = `"return"` — Submit selected dialog item
- `dialog.prompt.submit` = `"return"` — Submit dialog prompt
- `dialog.integration.rename` = `"ctrl+r"` — Rename integration account
- `dialog.integration.delete` = `"ctrl+d"` — Delete integration account
- `dialog.integration.copy` = `"tab"` — Copy authorization link
- `dialog.worktree.generate` = `"tab"` — Generate worktree name
- `dialog.move_session.new` = `"ctrl+a"` — New worktree
- `dialog.move_session.move` = `"ctrl+m"` — Move session to worktree
- `dialog.move_session.delete` = `"ctrl+d"` — Delete worktree
- `dialog.move_session.refresh` = `"ctrl+r"` — Refresh worktrees
- `dialog.mcp.toggle` = `"space"` — Toggle MCP server
- `dialog.plugins.error` = `"space"` — View plugin error
- `dialog.plugins.update` = `"ctrl+u"` — Update plugin from plugin dialog
- `dialog.plugins.check` = `"ctrl+r"` — Check for plugin updates from plugin dialog

### diff (26)

- `diff.open` = `"none"` — Open diff viewer
- `diff.close` = `"escape,q"` — Close diff viewer
- `diff.down` = `"j,down"` — Move diff viewer down
- `diff.up` = `"k,up"` — Move diff viewer up
- `diff.page.down` = `"pagedown,ctrl+f"` — Page diff viewer down
- `diff.page.up` = `"pageup,ctrl+b"` — Page diff viewer up
- `diff.half_page.down` = `"ctrl+d"` — Scroll diff viewer down half a page
- `diff.half_page.up` = `"ctrl+u"` — Scroll diff viewer up half a page
- `diff.first` = `"gg,home"` — Go to the start of the diff
- `diff.last` = `"shift+g,end"` — Go to the end of the diff
- `diff.toggle` = `"none"` — Deprecated: file tree is mouse-controlled
- `diff.expand` = `"none"` — Deprecated: file tree is mouse-controlled
- `diff.expand_all` = `"none"` — Deprecated: file tree is mouse-controlled
- `diff.collapse` = `"none"` — Deprecated: file tree is mouse-controlled
- `diff.switch_focus` = `"none"` — Deprecated: keyboard navigation always controls the diff
- `diff.next_hunk` = `"]"` — Jump to next diff hunk
- `diff.previous_hunk` = `"["` — Jump to previous diff hunk
- `diff.next_file` = `"n,alt+down"` — Jump to next diff file
- `diff.previous_file` = `"p,alt+up"` — Jump to previous diff file
- `diff.toggle_file_tree` = `"b"` — Toggle diff viewer file tree
- `diff.single_patch` = `"s"` — Toggle single patch view
- `diff.switch_source` = `"d"` — Switch diff viewer source
- `diff.toggle_view` = `"v"` — Toggle diff viewer split or unified view
- `diff.toggle_fullscreen` = `"f"` — Toggle diff viewer full screen
- `diff.mark_reviewed` = `"m"` — Toggle selected diff file reviewed
- `diff.help` = `"?,shift+?,shift+/"` — Show more diff viewer shortcuts

### docs (1)

- `docs.open` = `"none"` — Open documentation

### help (1)

- `help.show` = `"none"` — Open help dialog

### input (36)

- `input.submit` = `"return"` — Submit input
- `input.newline` = `"shift+return,ctrl+return,alt+return,ctrl+j"` — Insert newline in input
- `input.move.left` = `"left,ctrl+b"` — Move cursor left in input
- `input.move.right` = `"right,ctrl+f"` — Move cursor right in input
- `input.move.up` = `"up"` — Move cursor up in input
- `input.move.down` = `"down"` — Move cursor down in input
- `input.select.left` = `"shift+left"` — Select left in input
- `input.select.right` = `"shift+right"` — Select right in input
- `input.select.up` = `"shift+up"` — Select up in input
- `input.select.down` = `"shift+down"` — Select down in input
- `input.line.home` = `"ctrl+a"` — Move to start of line in input
- `input.line.end` = `"ctrl+e"` — Move to end of line in input
- `input.select.line.home` = `"ctrl+shift+a"` — Select to start of line in input
- `input.select.line.end` = `"ctrl+shift+e"` — Select to end of line in input
- `input.visual.line.home` = `"alt+a"` — Move to start of visual line in input
- `input.visual.line.end` = `"alt+e"` — Move to end of visual line in input
- `input.select.visual.line.home` = `"alt+shift+a"` — Select to start of visual line in input
- `input.select.visual.line.end` = `"alt+shift+e"` — Select to end of visual line in input
- `input.buffer.home` = `"none"` — Move to start of buffer in input
- `input.buffer.end` = `"none"` — Move to end of buffer in input
- `input.select.buffer.home` = `"shift+home"` — Select to start of buffer in input
- `input.select.buffer.end` = `"shift+end"` — Select to end of buffer in input
- `input.delete.line` = `"ctrl+shift+d"` — Delete line in input
- `input.delete.to.line.end` = `"ctrl+k"` — Delete to end of line in input
- `input.delete.to.line.start` = `"ctrl+u"` — Delete to start of line in input
- `input.backspace` = `"backspace,shift+backspace"` — Backspace in input
- `input.delete` = `"ctrl+d,delete,shift+delete"` — Delete character in input
- `input.undo` = `"ctrl+-,super+z"` — Undo in input
- `input.redo` = `"ctrl+.,super+shift+z"` — Redo in input
- `input.word.forward` = `"alt+f,alt+right,ctrl+right"` — Move word forward in input
- `input.word.backward` = `"alt+b,alt+left,ctrl+left"` — Move word backward in input
- `input.select.word.forward` = `"alt+shift+f,alt+shift+right"` — Select word forward in input
- `input.select.word.backward` = `"alt+shift+b,alt+shift+left"` — Select word backward in input
- `input.delete.word.forward` = `"alt+d,alt+delete,ctrl+delete"` — Delete word forward in input
- `input.delete.word.backward` = `"ctrl+w,ctrl+backspace,alt+backspace"` — Delete word backward in input
- `input.select.all` = `"super+a"` — Select all in input

### location (1)

- `location.reload` = `"none"` — Reload configuration

### mcp (1)

- `mcp.list` = `"none"` — List MCP servers

### messages (1)

- `messages.copy` = `"<leader>y"` — Copy message

### model (7)

- `model.dialog.provider` = `"ctrl+a"` — Open provider list from model dialog
- `model.dialog.favorite` = `"ctrl+f"` — Toggle model favorite status
- `model.dialog.usage` = `"ctrl+u"` — Open usage limits from model dialog
- `model.cycle_recent` = `"f2"` — Next recently used model
- `model.cycle_recent_reverse` = `"shift+f2"` — Previous recently used model
- `model.cycle_favorite` = `"none"` — Next favorite model
- `model.cycle_favorite_reverse` = `"none"` — Previous favorite model

### open (1)

- `open.menu` = `"ctrl+o"` — Open recent sessions and projects

### opencode (3)

- `opencode.settings` = `"none"` — Open settings
- `opencode.status` = `"<leader>s"` — View status
- `opencode.debug` = `"none"` — View debug info

### pane (2)

- `pane.focus.left` = `"<leader>left"` — Focus session pane
- `pane.focus.right` = `"<leader>right"` — Focus right pane

### permission (1)

- `permission.prompt.fullscreen` = `"ctrl+f"` — Toggle permission prompt fullscreen

### plugins (2)

- `plugins.toggle` = `"return"` — Toggle plugin
- `plugins.list` = `"none"` — Open plugin manager dialog

### prompt (18)

- `prompt.editor` = `"<leader>e"` — Open external editor
- `prompt.submit` = `"none"` — Submit prompt
- `prompt.queue` = `"<leader>return"` — Queue prompt
- `prompt.editor_context.clear` = `"none"` — Clear editor context
- `prompt.images.view` = `"<leader>i"` — View image attachments
- `prompt.skills` = `"none"` — Open skill selector
- `prompt.stash` = `"none"` — Stash prompt
- `prompt.stash.pop` = `"none"` — Pop stashed prompt
- `prompt.stash.list` = `"none"` — List stashed prompts
- `prompt.clear` = `"ctrl+c"` — Clear input field
- `prompt.paste` = `{ key: "ctrl+v", preventDefault: false }` — Paste from clipboard
- `prompt.history.previous` = `"up"` — Previous history item
- `prompt.history.next` = `"down"` — Next history item
- `prompt.autocomplete.prev` = `"up,ctrl+p"` — Move to previous autocomplete item
- `prompt.autocomplete.next` = `"down,ctrl+n"` — Move to next autocomplete item
- `prompt.autocomplete.hide` = `"escape"` — Hide autocomplete
- `prompt.autocomplete.select` = `"return"` — Select autocomplete item
- `prompt.autocomplete.complete` = `"tab"` — Complete autocomplete item

### provider (1)

- `provider.connect` = `"none"` — Connect integration

### queued_prompt (2)

- `queued_prompt.undo` = `"ctrl+u"` — Undo queued prompt
- `queued_prompt.delete` = `"ctrl+d"` — Delete queued prompt

### server (1)

- `server.pair` = `"none"` — Pair device

### service (1)

- `service.restart` = `"none"` — Restart service

### session (66)

- `session.sidebar.toggle` = `"<leader>b"` — Toggle sidebar
- `session.toggle.scrollbar` = `"none"` — Toggle session scrollbar
- `session.export` = `"<leader>x"` — Export session to editor
- `session.copy` = `"none"` — Copy session transcript
- `session.copy.id` = `"none"` — Copy session ID
- `session.move` = `"none"` — Manage workspaces
- `session.tab.next` = `"ctrl+tab,alt+down"` — Switch to next open session tab
- `session.tab.previous` = `"ctrl+shift+tab,alt+up"` — Switch to previous open session tab
- `session.tab.history.back` = `"none"` — Go back in session tab history
- `session.tab.history.forward` = `"ctrl+i"` — Go forward in session tab history
- `session.tab.next_unread` = `"alt+shift+down"` — Switch to next unread session tab
- `session.tab.previous_unread` = `"alt+shift+up"` — Switch to previous unread session tab
- `session.tab.close` = `"<leader>w"` — Close current session tab
- `session.tab.reopen` = `"ctrl+shift+t"` — Reopen last closed session tab
- `session.find` = `"<leader>f,super+f"` — Find in session
- `session.fork` = `"none"` — Fork session from message
- `session.rename` = `"ctrl+r"` — Rename session
- `session.delete` = `"ctrl+d"` — Delete session
- `session.share` = `"none"` — Deprecated: session sharing was removed
- `session.unshare` = `"none"` — Deprecated: session sharing was removed
- `session.compact` = `"<leader>c"` — Compact the session
- `session.aside` = `"none"` — Ask a side question
- `session.cd` = `"none"` — Change working directory
- `session.queued_prompts` = `"<leader>q"` — Manage queued prompts
- `session.toggle.exploration_grouping` = `"none"` — Toggle related tool call grouping
- `session.verbosity.cycle` = `"none"` — Cycle transcript verbosity
- `session.child.first` = `"down"` — Toggle subagent picker
- `session.child.next` = `"right"` — Go to next child session
- `session.child.previous` = `"left"` — Go to previous child session
- `session.parent` = `"up"` — Go to parent session
- `session.pin.toggle` = `"ctrl+f"` — Pin or unpin session in the session list
- `session.quick_switch.1` = `"<leader>1"` — Switch to session in quick slot 1
- `session.quick_switch.2` = `"<leader>2"` — Switch to session in quick slot 2
- `session.quick_switch.3` = `"<leader>3"` — Switch to session in quick slot 3
- `session.quick_switch.4` = `"<leader>4"` — Switch to session in quick slot 4
- `session.quick_switch.5` = `"<leader>5"` — Switch to session in quick slot 5
- `session.quick_switch.6` = `"<leader>6"` — Switch to session in quick slot 6
- `session.quick_switch.7` = `"<leader>7"` — Switch to session in quick slot 7
- `session.quick_switch.8` = `"<leader>8"` — Switch to session in quick slot 8
- `session.quick_switch.9` = `"<leader>9"` — Switch to session in quick slot 9
- `session.tab.select.1` = `"<leader>1,ctrl+1"` — Switch to session tab 1
- `session.tab.select.2` = `"<leader>2,ctrl+2"` — Switch to session tab 2
- `session.tab.select.3` = `"<leader>3,ctrl+3"` — Switch to session tab 3
- `session.tab.select.4` = `"<leader>4,ctrl+4"` — Switch to session tab 4
- `session.tab.select.5` = `"<leader>5,ctrl+5"` — Switch to session tab 5
- `session.tab.select.6` = `"<leader>6,ctrl+6"` — Switch to session tab 6
- `session.tab.select.7` = `"<leader>7,ctrl+7"` — Switch to session tab 7
- `session.tab.select.8` = `"<leader>8,ctrl+8"` — Switch to session tab 8
- `session.tab.select.9` = `"<leader>9,ctrl+9"` — Switch to session tab 9
- `session.tab.select.10` = `"<leader>0,ctrl+0"` — Switch to session tab 10
- `session.page.up` = `"pageup,ctrl+alt+b,kppageup"` — Scroll messages up by one page
- `session.page.down` = `"pagedown,ctrl+alt+f,kppagedown"` — Scroll messages down by one page
- `session.line.up` = `"ctrl+alt+y"` — Scroll messages up by one line
- `session.line.down` = `"ctrl+alt+e"` — Scroll messages down by one line
- `session.half.page.up` = `"ctrl+alt+u"` — Scroll messages up by half page
- `session.half.page.down` = `"ctrl+alt+d"` — Scroll messages down by half page
- `session.first` = `"ctrl+g,home,alt+home,kphome"` — Navigate to first message
- `session.last` = `"ctrl+alt+g,end,kpend"` — Navigate to last message
- `session.message.next` = `"none"` — Navigate to next message
- `session.message.previous` = `"none"` — Navigate to previous message
- `session.message.user.next` = `"none"` — Navigate to next user message
- `session.message.user.previous` = `"none"` — Navigate to previous user message
- `session.messages_last_user` = `"alt+end"` — Navigate to last user message
- `session.undo` = `"<leader>u"` — Undo message
- `session.redo` = `"<leader>r"` — Redo message
- `session.toggle.thinking` = `"none"` — Toggle thinking blocks visibility

### speed (2)

- `speed.cycle` = `"none"` — Cycle model speeds
- `speed.list` = `"none"` — List model speeds

### stash (1)

- `stash.delete` = `"ctrl+d"` — Delete stash entry

### terminal (5)

- `terminal.select` = `"<leader>down"` — Select terminal
- `terminal.toggle` = `"<leader>t"` — Toggle terminal pane
- `terminal.close` = `"<leader>up"` — Close terminal pane
- `terminal.suspend` = `"ctrl+z"` — Suspend terminal
- `terminal.title.toggle` = `"none"` — Toggle terminal title

### theme (3)

- `theme.switch` = `"none"` — List available themes
- `theme.switch_mode` = `"none"` — Switch between light and dark theme mode
- `theme.mode.lock` = `"none"` — Lock or unlock theme mode

### usage (1)

- `usage.show` = `"none"` — View usage limits

### variant (2)

- `variant.cycle` = `"ctrl+t"` — Cycle model variants
- `variant.list` = `"none"` — List model variants

### which-key (11)

- `which-key.toggle` = `"ctrl+alt+k"` — Toggle which-key panel
- `which-key.layout.toggle` = `"ctrl+alt+shift+k"` — Switch which-key layout
- `which-key.pending.toggle` = `"ctrl+alt+shift+p"` — Toggle which-key pending preview
- `which-key.group.previous` = `"ctrl+alt+left,ctrl+alt+["` — Previous which-key group
- `which-key.group.next` = `"ctrl+alt+right,ctrl+alt+]"` — Next which-key group
- `which-key.scroll.up` = `"ctrl+alt+up,ctrl+alt+p"` — Scroll which-key up
- `which-key.scroll.down` = `"ctrl+alt+down,ctrl+alt+n"` — Scroll which-key down
- `which-key.page.up` = `"ctrl+alt+pageup"` — Page which-key up
- `which-key.page.down` = `"ctrl+alt+pagedown"` — Page which-key down
- `which-key.home` = `"ctrl+alt+home"` — Jump to first which-key binding
- `which-key.end` = `"ctrl+alt+end"` — Jump to last which-key binding

## 2. Keybinds ya mencionados/cableados


### agent (1)

- `agent.list` = `"<leader>a"` — List agents

### app (1)

- `app.exit` = `"ctrl+c,ctrl+d,<leader>q"` — Exit the application

### model (1)

- `model.list` = `"<leader>m"` — List available models

### session (5)

- `session.new` = `"<leader>n"` — Create a new session
- `session.list` = `"<leader>l"` — List all sessions
- `session.timeline` = `"<leader>g"` — Show session timeline
- `session.interrupt` = `"escape"` — Interrupt current session
- `session.background` = `"ctrl+b"` — Background blocking session tools

## 3. Slash: estado por orden

| Orden | En COMMANDS | Parser canónico |
|---|---|---|
| `/agents` | sí | sí |
| `/audit` | no | sí |
| `/btw` | sí | sí |
| `/cd` | no | sí |
| `/clear` | sí | sí |
| `/compact` | sí | sí |
| `/connect` | sí | sí |
| `/continue` | sí | sí |
| `/copy` | no | sí |
| `/debug` | no | sí |
| `/diff` | sí | sí |
| `/editor` | sí | sí |
| `/effort` | sí | sí |
| `/exit` | no | sí |
| `/export` | no | sí |
| `/fork` | sí | sí |
| `/help` | sí | sí |
| `/init` | sí | sí |
| `/mcps` | no | sí |
| `/models` | sí | sí |
| `/new` | sí | sí |
| `/ocr-health` | no | no |
| `/ocr-review` | no | no |
| `/open` | sí | sí |
| `/pair` | sí | sí |
| `/plugins` | no | sí |
| `/project` | sí | sí |
| `/projects` | sí | sí |
| `/q` | no | sí |
| `/quit` | sí | sí |
| `/reload` | sí | sí |
| `/rename` | sí | sí |
| `/resume` | sí | sí |
| `/review` | sí | sí |
| `/rust-anything:port_unit` | no | no |
| `/rust-anything:port_whole_app` | no | no |
| `/sessions` | sí | sí |
| `/settings` | sí | sí |
| `/skills` | no | sí |
| `/spec` | sí | sí |
| `/stats` | no | sí |
| `/status` | no | sí |
| `/team` | sí | sí |
| `/terminal` | sí | sí |
| `/themes` | no | sí |
| `/thinking` | sí | sí |
| `/timeline` | sí | no |
| `/undo` | sí | sí |
| `/update` | sí | sí |
| `/variants` | sí | sí |
| `/web` | sí | sí |
| `/worktrees` | no | sí |

## 4. Diálogos J (estado del mapa maestro)

- `J1` Command palette — HECHO
- `J2` Agente — PARCIAL: diálogo `List(Agents)` abre con /agents y al seleccionar inserta `@agen
- `J3` Configuración — HECHO
- `J4` Debug — PARCIAL: `/debug` abre diálogo `List(Debug)` con rutas, daemon y métricas
- `J5` Detalles de error — HECHO: diálogo `List(Errors)` con /doctor (errores de la sesión + salud del daem
- `J6` Experimentos — HECHO: diálogo `List(Experiments)` desde AFLYX_EXPERIMENT_*; test `todos_los_dia
- `J7` Upsell Go — PARCIAL
- `J8` Highlights — HECHO: diálogo `List(Highlights)` de temas con selección que aplica el tema
- `J9` Previsualización de imagen — HECHO
- `J10` Integración — HECHO: diálogo `List(Integrations)` con /connect (proveedores del catálogo + can
- `J11` MCP — PARCIAL: `/mcp-config` abre diálogo `List(Mcp)` con las líneas MCP de la config
- `J12` Modelo gratuito — PARCIAL
- `J13` Modelo — HECHO
- `J14` Abrir — HECHO: diálogo `List(Files)` con /code y popup `@`; test `dialogo_archivos_no_pa
- `J15` Pairing — HECHO: diálogo `List(Pairing)`; seleccionar empareja contra el daemon (`start_pa
- `J16` Lista de sesiones — HECHO: diálogo `List(Sessions)` (leader+l y /sessions) que abre la sesión elegid
- `J17` Renombrar sesión — HECHO: `/rename <título>` renombra en la TUI y persiste en el store
- `J18` Salida de shell — HECHO: diálogo `List(ShellOut)` con la salida visible de la terminal activa
- `J19` Skill — HECHO: diálogo `List(Skills)` que inserta `@skill` al seleccionar
- `J20` Velocidad — HECHO: diálogo `List(Speed)` con /metrics (latencia, tokens, coste, eventos)
- `J21` Stash de prompt — PARCIAL
- `J22` Status — HECHO: diálogo `List(Status)`; test `dialogo_status_lista_y_seleccion_cierra`
- `J23` Lista de temas — HECHO
- `J24` Actualización — PARCIAL
- `J25` Variante de modelo — HECHO: diálogo `List(Variants)` con /variant; seleccionar fija la variante
- `J26` Cambios de archivo del workspace — PARCIAL
- `J27` Workspaces / worktree — PARCIAL

## 5. Resto del mapa (A/B/I/M sin HECHO)

- `A1` [PARCIAL] Cola de prompts mientras el agente trabaja (`<leader>q`, `ctrl+u`, `ctrl+d`)
- `A2` [PARCIAL] Interrumpir (`esc`), mandar a background (`ctrl+b`), compactar (`<leader>c`)
- `A3` [PARCIAL] Rewind/fork de transcript (`Esc Esc`), browse y reconstrucción
- `A4` [PARCIAL] Tabs de sesión con historial, reabrir cerrado (`ctrl+shift+t`)
- `A6` [PARCIAL] Exportar sesión (`<leader>x`)
- `A10` [PARCIAL] Reintentos y fallback entre proveedores (`fallback`, `moa`)
- `B5` [FALTA] Vim mode completo con text objects
- `B6` [PARCIAL] Ratón y táctil con objetivos grandes
- `B8` [FALTA] Skins con ajuste de color in situ
- `B10` [PARCIAL] Árbol de subagentes con coste y kill/pause
- `B12` [FALTA] Transcript viewer (`ctrl+o`) con timestamps y modelo
- `B14` [FALTA] Render LaTeX y markdown enriquecido
- `B15` [PARCIAL] Entrada de vídeo como input de primera clase
- `B16` [FALTA] Voz: dictado y TTS
- `B18` [PARCIAL] Búsqueda fuzzy de archivos (`ctrl+p`, `@`)
- `J2` [PARCIAL] Agente
- `J4` [PARCIAL] Debug
- `J7` [PARCIAL] Upsell Go
- `J11` [PARCIAL] MCP
- `J12` [PARCIAL] Modelo gratuito
- `J21` [PARCIAL] Stash de prompt
- `J24` [PARCIAL] Actualización
- `J26` [PARCIAL] Cambios de archivo del workspace
- `J27` [PARCIAL] Workspaces / worktree
- `M2` [PARCIAL] Búsqueda global y reemplazo en UI
- `M3` [PARCIAL] Panel Git: estado, ramas, diffs, stage/commit
- `M4` [PARCIAL] Panel de problemas y diagnósticos LSP
- `M5` [PARCIAL] Editor con tabs, breadcrumbs y minimapa
- `M7` [PARCIAL] Marketplace de extensiones
- `M8` [PARCIAL] Skills compatibles (Agent Skills: SKILL.md)
- `M9` [FALTA] Plugins multi-formato (MCP, JS, Claude Code, Hermes)
- `M10` [PARCIAL] Proveedores globales: OpenAI, Anthropic, Gemini, Grok, DeepSeek, Qwen, etc.
- `M11` [PARCIAL] Agentes e instrucciones compatibles (AGENTS.md, CLAUDE.md, .cursorrules)
- `M12` [PARCIAL] Comandos y hooks compatibles (Claude Code, OpenCode, Hermes)
- `M14` [FALTA] Skill Capability Layer: la skill registra tools/comandos/hooks/workflows propios

## 6. Terceros (resumen; detalle en TUI-CLI-FULL-INVENTORY §9)

- Cableados: ratatui/crossterm (TUI), portable-pty (PTY), reqwest+protocolos propios (proveedores), axum (HTTP), rusqlite (datos), rmcp (MCP), ed25519-dalek+hmac+sha2 (firmas/PKCE), image+ratatui-image (imágenes).
- Pendientes de implementar: watcher de archivos (hoy descubrimiento al arrancar), iroh/P2P (hoy pairing HTTP), QR de pairing (hoy URL de texto), tree-sitter real (hoy repo map propio).
- Decisión propia: sin telemetría/sentry, sin runtime JS.

## 7. Orden de cierre recomendado

1. Keybinds sin cablear por grupo (empezando por prompt/session/messages).
2. Cursor real en composer (Left/Right/Home/End + disparador hasta el cursor).
3. Diálogos J que sigan PARCIAL/FALTA en el mapa.
4. Semántica fina del servidor (195 ops) y SCL S6–S8.
5. Watcher + QR si se aprueban dependencias nuevas.

