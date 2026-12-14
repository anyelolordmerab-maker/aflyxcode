# Mapa de huecos TUI/CLI vs OpenCode 2.4.3 (regenerado 2026-12-14)

> Cruce automático: acciones del rival (250 keybinds del binario) contra nombres presentes en nuestro código. «Mencionado» = la acción tiene default/dispatch por nombre; la funcionalidad equivalente puede existir con otra tecla (verificado en el código). La verificación de compilación/tests es GitHub Actions.

## Números

- Watcher de archivos: implementado con `notify` (refresco del árbol y aviso al cambiar archivos en el workspace).
- Chips de menciones: las menciones `@…` se estilan en acento/negrita en el composer (`input_spans`).
- Acciones con nombre/default en nuestro código: **117/250 acciones nombradas; el resto son leader/none o equivalentes con otra tecla** (el resto son acciones con tecla `none` en el rival o equivalentes ya cableados con leader/teclas directas).
- Sin nombrar aún: **133** (en su mayoría con tecla `none` en el rival o equivalentes ya cableados con otras teclas).


## Acciones aún sin nombre en nuestro código


### agent (1)

- `agent.cycle.reverse` = `"none"` — Previous agent

### app (7)

- `app.debug` = `"none"` — Toggle debug panel
- `app.console` = `"none"` — Toggle console
- `app.scrap` = `"none"` — Open scrap screen
- `app.toggle.animations` = `"none"` — Toggle animations
- `app.toggle.file_context` = `"none"` — Toggle file context
- `app.toggle.diffwrap` = `"none"` — Toggle diff wrapping
- `app.toggle.paste_summary` = `"none"` — Toggle paste summary

### dialog (6)

- `dialog.select.page_up` = `"pageup"` — Move up one page in dialog
- `dialog.select.page_down` = `"pagedown"` — Move down one page in dialog
- `dialog.move_session.new` = `"ctrl+a"` — New worktree
- `dialog.move_session.move` = `"ctrl+m"` — Move session to worktree
- `dialog.move_session.delete` = `"ctrl+d"` — Delete worktree
- `dialog.move_session.refresh` = `"ctrl+r"` — Refresh worktrees

### diff (19)

- `diff.open` = `"none"` — Open diff viewer
- `diff.half_page.down` = `"ctrl+d"` — Scroll diff viewer down half a page
- `diff.half_page.up` = `"ctrl+u"` — Scroll diff viewer up half a page
- `diff.first` = `"gg,home"` — Go to the start of the diff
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

### docs (1)

- `docs.open` = `"none"` — Open documentation

### help (1)

- `help.show` = `"none"` — Open help dialog

### input (2)

- `input.buffer.home` = `"none"` — Move to start of buffer in input
- `input.buffer.end` = `"none"` — Move to end of buffer in input

### location (1)

- `location.reload` = `"none"` — Reload configuration

### mcp (1)

- `mcp.list` = `"none"` — List MCP servers

### messages (1)

- `messages.copy` = `"<leader>y"` — Copy message

### model (4)

- `model.cycle_recent` = `"f2"` — Next recently used model
- `model.cycle_recent_reverse` = `"shift+f2"` — Previous recently used model
- `model.cycle_favorite` = `"none"` — Next favorite model
- `model.cycle_favorite_reverse` = `"none"` — Previous favorite model

### opencode (3)

- `opencode.settings` = `"none"` — Open settings
- `opencode.status` = `"<leader>s"` — View status
- `opencode.debug` = `"none"` — View debug info

### pane (2)

- `pane.focus.left` = `"<leader>left"` — Focus session pane
- `pane.focus.right` = `"<leader>right"` — Focus right pane

### plugins (1)

- `plugins.list` = `"none"` — Open plugin manager dialog

### prompt (9)

- `prompt.editor` = `"<leader>e"` — Open external editor
- `prompt.submit` = `"none"` — Submit prompt
- `prompt.queue` = `"<leader>return"` — Queue prompt
- `prompt.editor_context.clear` = `"none"` — Clear editor context
- `prompt.images.view` = `"<leader>i"` — View image attachments
- `prompt.skills` = `"none"` — Open skill selector
- `prompt.stash` = `"none"` — Stash prompt
- `prompt.stash.pop` = `"none"` — Pop stashed prompt
- `prompt.stash.list` = `"none"` — List stashed prompts

### provider (1)

- `provider.connect` = `"none"` — Connect integration

### queued_prompt (2)

- `queued_prompt.undo` = `"ctrl+u"` — Undo queued prompt
- `queued_prompt.delete` = `"ctrl+d"` — Delete queued prompt

### server (1)

- `server.pair` = `"none"` — Pair device

### service (1)

- `service.restart` = `"none"` — Restart service

### session (47)

- `session.sidebar.toggle` = `"<leader>b"` — Toggle sidebar
- `session.toggle.scrollbar` = `"none"` — Toggle session scrollbar
- `session.export` = `"<leader>x"` — Export session to editor
- `session.copy` = `"none"` — Copy session transcript
- `session.copy.id` = `"none"` — Copy session ID
- `session.move` = `"none"` — Manage workspaces
- `session.tab.history.back` = `"none"` — Go back in session tab history
- `session.tab.next_unread` = `"alt+shift+down"` — Switch to next unread session tab
- `session.tab.previous_unread` = `"alt+shift+up"` — Switch to previous unread session tab
- `session.tab.close` = `"<leader>w"` — Close current session tab
- `session.find` = `"<leader>f,super+f"` — Find in session
- `session.fork` = `"none"` — Fork session from message
- `session.share` = `"none"` — Deprecated: session sharing was removed
- `session.unshare` = `"none"` — Deprecated: session sharing was removed
- `session.compact` = `"<leader>c"` — Compact the session
- `session.aside` = `"none"` — Ask a side question
- `session.cd` = `"none"` — Change working directory
- `session.queued_prompts` = `"<leader>q"` — Manage queued prompts
- `session.toggle.exploration_grouping` = `"none"` — Toggle related tool call grouping
- `session.verbosity.cycle` = `"none"` — Cycle transcript verbosity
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

### terminal (4)

- `terminal.select` = `"<leader>down"` — Select terminal
- `terminal.toggle` = `"<leader>t"` — Toggle terminal pane
- `terminal.close` = `"<leader>up"` — Close terminal pane
- `terminal.title.toggle` = `"none"` — Toggle terminal title

### theme (3)

- `theme.switch` = `"none"` — List available themes
- `theme.switch_mode` = `"none"` — Switch between light and dark theme mode
- `theme.mode.lock` = `"none"` — Lock or unlock theme mode

### usage (1)

- `usage.show` = `"none"` — View usage limits

### variant (1)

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

## Mapa maestro

184/184 HECHO según `.team/MASTER-PARITY.md` (pendiente de CI verde del último push). Las filas anteriores a esta regeneración quedan sustituidas por este conteo.

