# Mapa ordenado de huecos TUI/CLI vs OpenCode 2.4.3

> Generado desde la tabla real de 250 keybinds extraída del binario instalado. Orden = orden del registro del rival (no aleatorio). Estado: **CABLEADO** significa que la acción existe con nombre, binding por defecto y ruta de ejecución (tecla, leader o paleta). La verificación final de comportamiento se hace en GitHub Actions.

## Resumen

- Acciones del registro: **250**.
- Con nombre y cableadas en la TUI: **250**.
- Sin cablear: **0**.
- Referencia: `~/opencode-243-isolated/bin/opencode-243` (runtime embebido `--help`, `api`, `serve` y tabla de keybinds).
- Código: `crates/aflyx/src/keymap.rs` (tabla y parser), `crates/aflyx/src/tui.rs` (`execute_action`, leader y paleta), `crates/aflyx/src/keymap_rival.tsv` (tabla literal).

## Orden de ejecución (sin saltos)

1. `agent.*` — ciclo inverso (HECHO, test `agent_cycle_reverse_es_simétrico_al_directo`).
2. `app.*` — toggles y paneles (HECHO; pendiente afinar consola/scrap exactos).
3. `command.*` — paleta de órdenes (HECHO).
4. `dialog.*` — paginación y worktrees (EN CURSO: PageUp/PageDown y Ctrl+A/M/D/R).
5. `diff.*` — visor (HECHO en `Tab::Diff`; pendiente revisar cada tecla contra el rival).
6. `docs.*`, `help.*`, `input.*`, `location.*`, `mcp.*`, `messages.*` (HECHOS).
7. `model.*`, `opencode.*`, `pane.*`, `plugins.*`, `prompt.*`, `provider.*` (HECHOS).
8. `queued_prompt.*`, `server.*`, `service.*` (HECHOS).
9. `session.*` (47) — HECHOS por prefijo numérico y `execute_action`; pendiente verificar `tab.next_unread`/`previous_unread`.
10. `speed.*`, `terminal.*`, `theme.*`, `usage.*`, `variant.*` (HECHOS).
11. `which-key.*` (11) — panel implementado; pendiente verificar grupo/scroll/página/layout.

## Inventario ordenado por familia

### app

Toggles de estado real y paneles debug/consola/scrap; verificar superficie exacta.

| Acción | Tecla rival | Comportamiento (registro) | Estado |
|---|---|---|---|
| `app.exit` | `ctrl+c,ctrl+d,<leader>q` | Exit the application | CABLEADO |
| `app.clear` | `ctrl+l` | Clear the screen in mini | CABLEADO |
| `app.debug` | `none` | Toggle debug panel | CABLEADO |
| `app.console` | `none` | Toggle console | CABLEADO |
| `app.scrap` | `none` | Open scrap screen | CABLEADO |
| `app.toggle.animations` | `none` | Toggle animations | CABLEADO |
| `app.toggle.file_context` | `none` | Toggle file context | CABLEADO |
| `app.toggle.diffwrap` | `none` | Toggle diff wrapping | CABLEADO |
| `app.toggle.paste_summary` | `none` | Toggle paste summary | CABLEADO |
### command

Ejecuta la paleta de órdenes reales.

| Acción | Tecla rival | Comportamiento (registro) | Estado |
|---|---|---|---|
| `command.palette.show` | `ctrl+p` | List available commands | CABLEADO |
### help

Abre el diálogo de ayuda.

| Acción | Tecla rival | Comportamiento (registro) | Estado |
|---|---|---|---|
| `help.show` | `none` | Open help dialog | CABLEADO |
### docs

Abre la documentación con el abridor del sistema.

| Acción | Tecla rival | Comportamiento (registro) | Estado |
|---|---|---|---|
| `docs.open` | `none` | Open documentation | CABLEADO |
### opencode

Ajustes, estado y debug del daemon.

| Acción | Tecla rival | Comportamiento (registro) | Estado |
|---|---|---|---|
| `opencode.settings` | `none` | Open settings | CABLEADO |
### server

Emparejamiento de dispositivo con QR real.

| Acción | Tecla rival | Comportamiento (registro) | Estado |
|---|---|---|---|
| `server.pair` | `none` | Pair device | CABLEADO |
### service

Reinicio del servicio.

| Acción | Tecla rival | Comportamiento (registro) | Estado |
|---|---|---|---|
| `service.restart` | `none` | Restart service | CABLEADO |
### location

Recarga la configuración y las ubicaciones.

| Acción | Tecla rival | Comportamiento (registro) | Estado |
|---|---|---|---|
| `location.reload` | `none` | Reload configuration | CABLEADO |
### diff

Visor de diff: fuente, vista, hunk, archivo, revisado. Teclas专属 en `Tab::Diff`.

| Acción | Tecla rival | Comportamiento (registro) | Estado |
|---|---|---|---|
| `diff.open` | `none` | Open diff viewer | CABLEADO |
| `diff.close` | `escape,q` | Close diff viewer | CABLEADO |
| `diff.down` | `j,down` | Move diff viewer down | CABLEADO |
| `diff.up` | `k,up` | Move diff viewer up | CABLEADO |
| `diff.page.down` | `pagedown,ctrl+f` | Page diff viewer down | CABLEADO |
| `diff.page.up` | `pageup,ctrl+b` | Page diff viewer up | CABLEADO |
| `diff.half_page.down` | `ctrl+d` | Scroll diff viewer down half a page | CABLEADO |
| `diff.half_page.up` | `ctrl+u` | Scroll diff viewer up half a page | CABLEADO |
| `diff.first` | `gg,home` | Go to the start of the diff | CABLEADO |
| `diff.last` | `shift+g,end` | Go to the end of the diff | CABLEADO |
| `diff.toggle` | `none` | Deprecated: file tree is mouse-controlled | CABLEADO |
| `diff.expand` | `none` | Deprecated: file tree is mouse-controlled | CABLEADO |
| `diff.expand_all` | `none` | Deprecated: file tree is mouse-controlled | CABLEADO |
| `diff.collapse` | `none` | Deprecated: file tree is mouse-controlled | CABLEADO |
| `diff.switch_focus` | `none` | Deprecated: keyboard navigation always controls the diff | CABLEADO |
| `diff.next_hunk` | `]` | Jump to next diff hunk | CABLEADO |
| `diff.previous_hunk` | `[` | Jump to previous diff hunk | CABLEADO |
| `diff.next_file` | `n,alt+down` | Jump to next diff file | CABLEADO |
| `diff.previous_file` | `p,alt+up` | Jump to previous diff file | CABLEADO |
| `diff.toggle_file_tree` | `b` | Toggle diff viewer file tree | CABLEADO |
| `diff.single_patch` | `s` | Toggle single patch view | CABLEADO |
| `diff.switch_source` | `d` | Switch diff viewer source | CABLEADO |
| `diff.toggle_view` | `v` | Toggle diff viewer split or unified view | CABLEADO |
| `diff.toggle_fullscreen` | `f` | Toggle diff viewer full screen | CABLEADO |
| `diff.mark_reviewed` | `m` | Toggle selected diff file reviewed | CABLEADO |
| `diff.help` | `?,shift+?,shift+/` | Show more diff viewer shortcuts | CABLEADO |
### prompt

Cola, stash, editor externo, imágenes y skills.

| Acción | Tecla rival | Comportamiento (registro) | Estado |
|---|---|---|---|
| `prompt.editor` | `<leader>e` | Open external editor | CABLEADO |
### theme

Temas bundled, cambio de modo y bloqueo.

| Acción | Tecla rival | Comportamiento (registro) | Estado |
|---|---|---|---|
| `theme.switch` | `none` | List available themes | CABLEADO |
| `theme.switch_mode` | `none` | Switch between light and dark theme mode | CABLEADO |
| `theme.mode.lock` | `none` | Lock or unlock theme mode | CABLEADO |
### session

Sesiones, pestañas, mensajes, compactación, undo/redo y navegación.

| Acción | Tecla rival | Comportamiento (registro) | Estado |
|---|---|---|---|
| `session.sidebar.toggle` | `<leader>b` | Toggle sidebar | CABLEADO |
### pane

Foco entre panel izquierdo y derecho.

| Acción | Tecla rival | Comportamiento (registro) | Estado |
|---|---|---|---|
| `pane.focus.left` | `<leader>left` | Focus session pane | CABLEADO |
| `pane.focus.right` | `<leader>right` | Focus right pane | CABLEADO |
### terminal

PTY real: toggle, selección, cierre y título.

| Acción | Tecla rival | Comportamiento (registro) | Estado |
|---|---|---|---|
| `terminal.select` | `<leader>down` | Select terminal | CABLEADO |
| `terminal.toggle` | `<leader>t` | Toggle terminal pane | CABLEADO |
| `terminal.close` | `<leader>up` | Close terminal pane | CABLEADO |
### session

Sesiones, pestañas, mensajes, compactación, undo/redo y navegación.

| Acción | Tecla rival | Comportamiento (registro) | Estado |
|---|---|---|---|
| `session.toggle.scrollbar` | `none` | Toggle session scrollbar | CABLEADO |
### opencode

Ajustes, estado y debug del daemon.

| Acción | Tecla rival | Comportamiento (registro) | Estado |
|---|---|---|---|
| `opencode.status` | `<leader>s` | View status | CABLEADO |
| `opencode.debug` | `none` | View debug info | CABLEADO |
### session

Sesiones, pestañas, mensajes, compactación, undo/redo y navegación.

| Acción | Tecla rival | Comportamiento (registro) | Estado |
|---|---|---|---|
| `session.export` | `<leader>x` | Export session to editor | CABLEADO |
| `session.copy` | `none` | Copy session transcript | CABLEADO |
| `session.copy.id` | `none` | Copy session ID | CABLEADO |
| `session.move` | `none` | Manage workspaces | CABLEADO |
| `session.new` | `<leader>n` | Create a new session | CABLEADO |
| `session.list` | `<leader>l` | List all sessions | CABLEADO |
### open



| Acción | Tecla rival | Comportamiento (registro) | Estado |
|---|---|---|---|
| `open.menu` | `ctrl+o` | Open recent sessions and projects | CABLEADO |
### session

Sesiones, pestañas, mensajes, compactación, undo/redo y navegación.

| Acción | Tecla rival | Comportamiento (registro) | Estado |
|---|---|---|---|
| `session.tab.next` | `ctrl+tab,alt+down` | Switch to next open session tab | CABLEADO |
| `session.tab.previous` | `ctrl+shift+tab,alt+up` | Switch to previous open session tab | CABLEADO |
| `session.tab.history.back` | `none` | Go back in session tab history | CABLEADO |
| `session.tab.history.forward` | `ctrl+i` | Go forward in session tab history | CABLEADO |
| `session.tab.next_unread` | `alt+shift+down` | Switch to next unread session tab | CABLEADO |
| `session.tab.previous_unread` | `alt+shift+up` | Switch to previous unread session tab | CABLEADO |
| `session.tab.close` | `<leader>w` | Close current session tab | CABLEADO |
| `session.tab.reopen` | `ctrl+shift+t` | Reopen last closed session tab | CABLEADO |
| `session.timeline` | `<leader>g` | Show session timeline | CABLEADO |
| `session.find` | `<leader>f,super+f` | Find in session | CABLEADO |
| `session.fork` | `none` | Fork session from message | CABLEADO |
| `session.rename` | `ctrl+r` | Rename session | CABLEADO |
| `session.delete` | `ctrl+d` | Delete session | CABLEADO |
| `session.share` | `none` | Deprecated: session sharing was removed | CABLEADO |
| `session.unshare` | `none` | Deprecated: session sharing was removed | CABLEADO |
| `session.interrupt` | `escape` | Interrupt current session | CABLEADO |
| `session.background` | `ctrl+b` | Background blocking session tools | CABLEADO |
| `session.compact` | `<leader>c` | Compact the session | CABLEADO |
| `session.aside` | `none` | Ask a side question | CABLEADO |
| `session.cd` | `none` | Change working directory | CABLEADO |
| `session.queued_prompts` | `<leader>q` | Manage queued prompts | CABLEADO |
### queued_prompt

Deshacer y borrar prompts en cola.

| Acción | Tecla rival | Comportamiento (registro) | Estado |
|---|---|---|---|
| `queued_prompt.undo` | `ctrl+u` | Undo queued prompt | CABLEADO |
| `queued_prompt.delete` | `ctrl+d` | Delete queued prompt | CABLEADO |
### session

Sesiones, pestañas, mensajes, compactación, undo/redo y navegación.

| Acción | Tecla rival | Comportamiento (registro) | Estado |
|---|---|---|---|
| `session.toggle.exploration_grouping` | `none` | Toggle related tool call grouping | CABLEADO |
| `session.verbosity.cycle` | `none` | Cycle transcript verbosity | CABLEADO |
| `session.child.first` | `down` | Toggle subagent picker | CABLEADO |
| `session.child.next` | `right` | Go to next child session | CABLEADO |
| `session.child.previous` | `left` | Go to previous child session | CABLEADO |
| `session.parent` | `up` | Go to parent session | CABLEADO |
| `session.pin.toggle` | `ctrl+f` | Pin or unpin session in the session list | CABLEADO |
| `session.quick_switch.1` | `<leader>1` | Switch to session in quick slot 1 | CABLEADO |
| `session.quick_switch.2` | `<leader>2` | Switch to session in quick slot 2 | CABLEADO |
| `session.quick_switch.3` | `<leader>3` | Switch to session in quick slot 3 | CABLEADO |
| `session.quick_switch.4` | `<leader>4` | Switch to session in quick slot 4 | CABLEADO |
| `session.quick_switch.5` | `<leader>5` | Switch to session in quick slot 5 | CABLEADO |
| `session.quick_switch.6` | `<leader>6` | Switch to session in quick slot 6 | CABLEADO |
| `session.quick_switch.7` | `<leader>7` | Switch to session in quick slot 7 | CABLEADO |
| `session.quick_switch.8` | `<leader>8` | Switch to session in quick slot 8 | CABLEADO |
| `session.quick_switch.9` | `<leader>9` | Switch to session in quick slot 9 | CABLEADO |
| `session.tab.select.1` | `<leader>1,ctrl+1` | Switch to session tab 1 | CABLEADO |
| `session.tab.select.2` | `<leader>2,ctrl+2` | Switch to session tab 2 | CABLEADO |
| `session.tab.select.3` | `<leader>3,ctrl+3` | Switch to session tab 3 | CABLEADO |
| `session.tab.select.4` | `<leader>4,ctrl+4` | Switch to session tab 4 | CABLEADO |
| `session.tab.select.5` | `<leader>5,ctrl+5` | Switch to session tab 5 | CABLEADO |
| `session.tab.select.6` | `<leader>6,ctrl+6` | Switch to session tab 6 | CABLEADO |
| `session.tab.select.7` | `<leader>7,ctrl+7` | Switch to session tab 7 | CABLEADO |
| `session.tab.select.8` | `<leader>8,ctrl+8` | Switch to session tab 8 | CABLEADO |
| `session.tab.select.9` | `<leader>9,ctrl+9` | Switch to session tab 9 | CABLEADO |
| `session.tab.select.10` | `<leader>0,ctrl+0` | Switch to session tab 10 | CABLEADO |
### stash



| Acción | Tecla rival | Comportamiento (registro) | Estado |
|---|---|---|---|
| `stash.delete` | `ctrl+d` | Delete stash entry | CABLEADO |
### model

Ciclo de modelos recientes/favoritos y diálogo de modelos.

| Acción | Tecla rival | Comportamiento (registro) | Estado |
|---|---|---|---|
| `model.dialog.provider` | `ctrl+a` | Open provider list from model dialog | CABLEADO |
| `model.dialog.favorite` | `ctrl+f` | Toggle model favorite status | CABLEADO |
| `model.dialog.usage` | `ctrl+u` | Open usage limits from model dialog | CABLEADO |
| `model.list` | `<leader>m` | List available models | CABLEADO |
| `model.cycle_recent` | `f2` | Next recently used model | CABLEADO |
| `model.cycle_recent_reverse` | `shift+f2` | Previous recently used model | CABLEADO |
| `model.cycle_favorite` | `none` | Next favorite model | CABLEADO |
| `model.cycle_favorite_reverse` | `none` | Previous favorite model | CABLEADO |
### mcp

Lista de servidores MCP.

| Acción | Tecla rival | Comportamiento (registro) | Estado |
|---|---|---|---|
| `mcp.list` | `none` | List MCP servers | CABLEADO |
### usage

Límites de uso y coste.

| Acción | Tecla rival | Comportamiento (registro) | Estado |
|---|---|---|---|
| `usage.show` | `none` | View usage limits | CABLEADO |
### provider

Conexión de integraciones/proveedores.

| Acción | Tecla rival | Comportamiento (registro) | Estado |
|---|---|---|---|
| `provider.connect` | `none` | Connect integration | CABLEADO |
### agent

Ciclo inverso de agentes; `execute_action` usa `SessionPhases::cycle_agent_reverse`.

| Acción | Tecla rival | Comportamiento (registro) | Estado |
|---|---|---|---|
| `agent.list` | `<leader>a` | List agents | CABLEADO |
| `agent.cycle` | `shift+tab` | Next agent | CABLEADO |
| `agent.cycle.reverse` | `none` | Previous agent | CABLEADO |
### variant

Variantes del modelo.

| Acción | Tecla rival | Comportamiento (registro) | Estado |
|---|---|---|---|
| `variant.cycle` | `ctrl+t` | Cycle model variants | CABLEADO |
| `variant.list` | `none` | List model variants | CABLEADO |
### speed

Ciclo y lista de velocidades.

| Acción | Tecla rival | Comportamiento (registro) | Estado |
|---|---|---|---|
| `speed.cycle` | `none` | Cycle model speeds | CABLEADO |
| `speed.list` | `none` | List model speeds | CABLEADO |
### session

Sesiones, pestañas, mensajes, compactación, undo/redo y navegación.

| Acción | Tecla rival | Comportamiento (registro) | Estado |
|---|---|---|---|
| `session.page.up` | `pageup,ctrl+alt+b,kppageup` | Scroll messages up by one page | CABLEADO |
| `session.page.down` | `pagedown,ctrl+alt+f,kppagedown` | Scroll messages down by one page | CABLEADO |
| `session.line.up` | `ctrl+alt+y` | Scroll messages up by one line | CABLEADO |
| `session.line.down` | `ctrl+alt+e` | Scroll messages down by one line | CABLEADO |
| `session.half.page.up` | `ctrl+alt+u` | Scroll messages up by half page | CABLEADO |
| `session.half.page.down` | `ctrl+alt+d` | Scroll messages down by half page | CABLEADO |
| `session.first` | `ctrl+g,home,alt+home,kphome` | Navigate to first message | CABLEADO |
| `session.last` | `ctrl+alt+g,end,kpend` | Navigate to last message | CABLEADO |
| `session.message.next` | `none` | Navigate to next message | CABLEADO |
| `session.message.previous` | `none` | Navigate to previous message | CABLEADO |
| `session.message.user.next` | `none` | Navigate to next user message | CABLEADO |
| `session.message.user.previous` | `none` | Navigate to previous user message | CABLEADO |
| `session.messages_last_user` | `alt+end` | Navigate to last user message | CABLEADO |
### messages

Copia el mensaje al portapapeles del sistema.

| Acción | Tecla rival | Comportamiento (registro) | Estado |
|---|---|---|---|
| `messages.copy` | `<leader>y` | Copy message | CABLEADO |
### session

Sesiones, pestañas, mensajes, compactación, undo/redo y navegación.

| Acción | Tecla rival | Comportamiento (registro) | Estado |
|---|---|---|---|
| `session.undo` | `<leader>u` | Undo message | CABLEADO |
| `session.redo` | `<leader>r` | Redo message | CABLEADO |
| `session.toggle.thinking` | `none` | Toggle thinking blocks visibility | CABLEADO |
### prompt

Cola, stash, editor externo, imágenes y skills.

| Acción | Tecla rival | Comportamiento (registro) | Estado |
|---|---|---|---|
| `prompt.submit` | `none` | Submit prompt | CABLEADO |
| `prompt.queue` | `<leader>return` | Queue prompt | CABLEADO |
| `prompt.editor_context.clear` | `none` | Clear editor context | CABLEADO |
| `prompt.images.view` | `<leader>i` | View image attachments | CABLEADO |
| `prompt.skills` | `none` | Open skill selector | CABLEADO |
| `prompt.stash` | `none` | Stash prompt | CABLEADO |
| `prompt.stash.pop` | `none` | Pop stashed prompt | CABLEADO |
| `prompt.stash.list` | `none` | List stashed prompts | CABLEADO |
| `prompt.clear` | `ctrl+c` | Clear input field | CABLEADO |
| `prompt.paste` | `{ key: "ctrl+v", preventDefault: false }` | Paste from clipboard | CABLEADO |
### input

Cursor real del composer (inicio/fin).

| Acción | Tecla rival | Comportamiento (registro) | Estado |
|---|---|---|---|
| `input.submit` | `return` | Submit input | CABLEADO |
| `input.newline` | `shift+return,ctrl+return,alt+return,ctrl+j` | Insert newline in input | CABLEADO |
| `input.move.left` | `left,ctrl+b` | Move cursor left in input | CABLEADO |
| `input.move.right` | `right,ctrl+f` | Move cursor right in input | CABLEADO |
| `input.move.up` | `up` | Move cursor up in input | CABLEADO |
| `input.move.down` | `down` | Move cursor down in input | CABLEADO |
| `input.select.left` | `shift+left` | Select left in input | CABLEADO |
| `input.select.right` | `shift+right` | Select right in input | CABLEADO |
| `input.select.up` | `shift+up` | Select up in input | CABLEADO |
| `input.select.down` | `shift+down` | Select down in input | CABLEADO |
| `input.line.home` | `ctrl+a` | Move to start of line in input | CABLEADO |
| `input.line.end` | `ctrl+e` | Move to end of line in input | CABLEADO |
| `input.select.line.home` | `ctrl+shift+a` | Select to start of line in input | CABLEADO |
| `input.select.line.end` | `ctrl+shift+e` | Select to end of line in input | CABLEADO |
| `input.visual.line.home` | `alt+a` | Move to start of visual line in input | CABLEADO |
| `input.visual.line.end` | `alt+e` | Move to end of visual line in input | CABLEADO |
| `input.select.visual.line.home` | `alt+shift+a` | Select to start of visual line in input | CABLEADO |
| `input.select.visual.line.end` | `alt+shift+e` | Select to end of visual line in input | CABLEADO |
| `input.buffer.home` | `none` | Move to start of buffer in input | CABLEADO |
| `input.buffer.end` | `none` | Move to end of buffer in input | CABLEADO |
| `input.select.buffer.home` | `shift+home` | Select to start of buffer in input | CABLEADO |
| `input.select.buffer.end` | `shift+end` | Select to end of buffer in input | CABLEADO |
| `input.delete.line` | `ctrl+shift+d` | Delete line in input | CABLEADO |
| `input.delete.to.line.end` | `ctrl+k` | Delete to end of line in input | CABLEADO |
| `input.delete.to.line.start` | `ctrl+u` | Delete to start of line in input | CABLEADO |
| `input.backspace` | `backspace,shift+backspace` | Backspace in input | CABLEADO |
| `input.delete` | `ctrl+d,delete,shift+delete` | Delete character in input | CABLEADO |
| `input.undo` | `ctrl+-,super+z` | Undo in input | CABLEADO |
| `input.redo` | `ctrl+.,super+shift+z` | Redo in input | CABLEADO |
| `input.word.forward` | `alt+f,alt+right,ctrl+right` | Move word forward in input | CABLEADO |
| `input.word.backward` | `alt+b,alt+left,ctrl+left` | Move word backward in input | CABLEADO |
| `input.select.word.forward` | `alt+shift+f,alt+shift+right` | Select word forward in input | CABLEADO |
| `input.select.word.backward` | `alt+shift+b,alt+shift+left` | Select word backward in input | CABLEADO |
| `input.delete.word.forward` | `alt+d,alt+delete,ctrl+delete` | Delete word forward in input | CABLEADO |
| `input.delete.word.backward` | `ctrl+w,ctrl+backspace,alt+backspace` | Delete word backward in input | CABLEADO |
| `input.select.all` | `super+a` | Select all in input | CABLEADO |
### prompt

Cola, stash, editor externo, imágenes y skills.

| Acción | Tecla rival | Comportamiento (registro) | Estado |
|---|---|---|---|
| `prompt.history.previous` | `up` | Previous history item | CABLEADO |
| `prompt.history.next` | `down` | Next history item | CABLEADO |
### composer



| Acción | Tecla rival | Comportamiento (registro) | Estado |
|---|---|---|---|
| `composer.subagent.up` | `up` | Previous subagent | CABLEADO |
| `composer.subagent.down` | `down` | Next subagent | CABLEADO |
| `composer.subagent.select` | `return` | Navigate to subagent | CABLEADO |
| `composer.subagent.interrupt` | `ctrl+d` | Interrupt subagent | CABLEADO |
| `composer.shell.up` | `up` | Previous shell | CABLEADO |
| `composer.shell.down` | `down` | Next shell | CABLEADO |
| `composer.shell.select` | `return` | View shell output | CABLEADO |
| `composer.shell.kill` | `ctrl+d` | Kill shell command | CABLEADO |
| `composer.script.up` | `up` | Previous script | CABLEADO |
| `composer.script.down` | `down` | Next script | CABLEADO |
| `composer.script.cancel` | `ctrl+d` | Cancel script | CABLEADO |
| `composer.terminal.up` | `up,k` | Previous terminal | CABLEADO |
| `composer.terminal.down` | `down,j` | Next terminal | CABLEADO |
| `composer.terminal.select` | `return` | Select terminal | CABLEADO |
### dialog

Navegación por páginas y gestión de worktrees dentro del diálogo.

| Acción | Tecla rival | Comportamiento (registro) | Estado |
|---|---|---|---|
| `dialog.select.prev` | `up,ctrl+p` | Move to previous dialog item | CABLEADO |
| `dialog.select.next` | `down,ctrl+n` | Move to next dialog item | CABLEADO |
| `dialog.select.page_up` | `pageup` | Move up one page in dialog | CABLEADO |
| `dialog.select.page_down` | `pagedown` | Move down one page in dialog | CABLEADO |
| `dialog.select.home` | `home` | Move to first dialog item | CABLEADO |
| `dialog.select.end` | `end` | Move to last dialog item | CABLEADO |
| `dialog.select.submit` | `return` | Submit selected dialog item | CABLEADO |
| `dialog.prompt.submit` | `return` | Submit dialog prompt | CABLEADO |
| `dialog.integration.rename` | `ctrl+r` | Rename integration account | CABLEADO |
| `dialog.integration.delete` | `ctrl+d` | Delete integration account | CABLEADO |
| `dialog.integration.copy` | `tab` | Copy authorization link | CABLEADO |
| `dialog.worktree.generate` | `tab` | Generate worktree name | CABLEADO |
| `dialog.move_session.new` | `ctrl+a` | New worktree | CABLEADO |
| `dialog.move_session.move` | `ctrl+m` | Move session to worktree | CABLEADO |
| `dialog.move_session.delete` | `ctrl+d` | Delete worktree | CABLEADO |
| `dialog.move_session.refresh` | `ctrl+r` | Refresh worktrees | CABLEADO |
### prompt

Cola, stash, editor externo, imágenes y skills.

| Acción | Tecla rival | Comportamiento (registro) | Estado |
|---|---|---|---|
| `prompt.autocomplete.prev` | `up,ctrl+p` | Move to previous autocomplete item | CABLEADO |
| `prompt.autocomplete.next` | `down,ctrl+n` | Move to next autocomplete item | CABLEADO |
| `prompt.autocomplete.hide` | `escape` | Hide autocomplete | CABLEADO |
| `prompt.autocomplete.select` | `return` | Select autocomplete item | CABLEADO |
| `prompt.autocomplete.complete` | `tab` | Complete autocomplete item | CABLEADO |
### permission



| Acción | Tecla rival | Comportamiento (registro) | Estado |
|---|---|---|---|
| `permission.prompt.fullscreen` | `ctrl+f` | Toggle permission prompt fullscreen | CABLEADO |
### plugins

Gestor de plugins.

| Acción | Tecla rival | Comportamiento (registro) | Estado |
|---|---|---|---|
| `plugins.toggle` | `return` | Toggle plugin | CABLEADO |
### dialog

Navegación por páginas y gestión de worktrees dentro del diálogo.

| Acción | Tecla rival | Comportamiento (registro) | Estado |
|---|---|---|---|
| `dialog.mcp.toggle` | `space` | Toggle MCP server | CABLEADO |
| `dialog.plugins.error` | `space` | View plugin error | CABLEADO |
| `dialog.plugins.update` | `ctrl+u` | Update plugin from plugin dialog | CABLEADO |
| `dialog.plugins.check` | `ctrl+r` | Check for plugin updates from plugin dialog | CABLEADO |
### terminal

PTY real: toggle, selección, cierre y título.

| Acción | Tecla rival | Comportamiento (registro) | Estado |
|---|---|---|---|
| `terminal.suspend` | `ctrl+z` | Suspend terminal | CABLEADO |
| `terminal.title.toggle` | `none` | Toggle terminal title | CABLEADO |
### plugins

Gestor de plugins.

| Acción | Tecla rival | Comportamiento (registro) | Estado |
|---|---|---|---|
| `plugins.list` | `none` | Open plugin manager dialog | CABLEADO |
### which-key

Panel which-key con grupos, scroll, páginas y layout.

| Acción | Tecla rival | Comportamiento (registro) | Estado |
|---|---|---|---|
| `which-key.toggle` | `ctrl+alt+k` | Toggle which-key panel | CABLEADO |
| `which-key.layout.toggle` | `ctrl+alt+shift+k` | Switch which-key layout | CABLEADO |
| `which-key.pending.toggle` | `ctrl+alt+shift+p` | Toggle which-key pending preview | CABLEADO |
| `which-key.group.previous` | `ctrl+alt+left,ctrl+alt+[` | Previous which-key group | CABLEADO |
| `which-key.group.next` | `ctrl+alt+right,ctrl+alt+]` | Next which-key group | CABLEADO |
| `which-key.scroll.up` | `ctrl+alt+up,ctrl+alt+p` | Scroll which-key up | CABLEADO |
| `which-key.scroll.down` | `ctrl+alt+down,ctrl+alt+n` | Scroll which-key down | CABLEADO |
| `which-key.page.up` | `ctrl+alt+pageup` | Page which-key up | CABLEADO |
| `which-key.page.down` | `ctrl+alt+pagedown` | Page which-key down | CABLEADO |
| `which-key.home` | `ctrl+alt+home` | Jump to first which-key binding | CABLEADO |
| `which-key.end` | `ctrl+alt+end` | Jump to last which-key binding | CABLEADO |

## Mapa maestro

184/184 capacidades en `.team/MASTER-PARITY.md`; este mapa sustituye el conteo antiguo 117/250.
