# Auditoría completa TUI/CLI de OpenCode 2.4.3 vs AflyxCode

> Fuente única autorizada: binario `opencode-243` instalado en Termux (`--help` de raíz y de cada subcomando, más cadenas de su runtime embebido) y la nota del usuario en `/storage/emulated/0/Nota d opencode, faltan.txt`. No se usa ningún repo clon. Fecha: 2026-12-13.

## 1. CLI: subcomandos y flags (ayuda real)

| Subcomando | En AflyxCode |
|---|---|
| `opencode` | REVISAR |
| `directory` | REVISAR |
| `uninstall` | HECHO |
| `acp` | HECHO |
| `api` | HECHO |
| `debug` | HECHO |
| `auth` | HECHO |
| `mcp` | HECHO |
| `plugin` | HECHO |
| `models` | HECHO |
| `stats` | HECHO |
| `mini` | HECHO |
| `run` | HECHO |
| `session` | HECHO |
| `service` | HECHO |
| `reload` | HECHO |
| `machine` | HECHO |
| `pair` | HECHO |
| `serve` | HECHO |
| `target` | REVISAR |
| `operation` | REVISAR |
| `agents` | REVISAR |
| `config` | REVISAR |
| `heap-dump` | REVISAR |
| `paths` | REVISAR |
| `manage` | REVISAR |
| `list` | REVISAR |
| `login` | REVISAR |
| `logout` | REVISAR |
| `export` | REVISAR |
| `import` | REVISAR |
| `switch` | REVISAR |
| `add` | REVISAR |
| `check` | REVISAR |
| `update` | REVISAR |
| `remove` | REVISAR |
| `delete` | REVISAR |
| `start` | REVISAR |
| `restart` | REVISAR |
| `status` | REVISAR |
| `stop` | REVISAR |
| `get` | REVISAR |
| `set` | REVISAR |
| `unset` | REVISAR |

## 2. TUI: keybinds exactos del rival (250 acciones)

> Lista completa en `.team/OPENCODE-COMPLETE-INVENTORY.md` §Keybinds. Los que afectan a esta fase (`/`+`@`):

- `command.palette.show` = `"ctrl+p"` — List available commands
- `session.export` = `"<leader>x"` — Export session to editor
- `session.new` = `"<leader>n"` — Create a new session
- `session.list` = `"<leader>l"` — List all sessions
- `session.rename` = `"ctrl+r"` — Rename session
- `session.interrupt` = `"escape"` — Interrupt current session
- `session.background` = `"ctrl+b"` — Background blocking session tools
- `session.compact` = `"<leader>c"` — Compact the session
- `model.list` = `"<leader>m"` — List available models
- `agent.cycle` = `"shift+tab"` — Next agent
- `variant.cycle` = `"ctrl+t"` — Cycle model variants
- `messages.copy` = `"<leader>y"` — Copy message
- `prompt.submit` = `"none"` — Submit prompt
- `prompt.clear` = `"ctrl+c"` — Clear input field
- `prompt.autocomplete.prev` = `"up,ctrl+p"` — Move to previous autocomplete item
- `prompt.autocomplete.next` = `"down,ctrl+n"` — Move to next autocomplete item
- `prompt.autocomplete.hide` = `"escape"` — Hide autocomplete
- `prompt.autocomplete.select` = `"return"` — Select autocomplete item
- `prompt.autocomplete.complete` = `"tab"` — Complete autocomplete item

## 3. Superficies revisadas y estado

| Superficie | Rival 2.4.3 | AflyxCode hoy | Brecha |
|---|---|---|---|
| Render/chat | Streaming token a token, chips virtuales, extmarks | Streaming SSE, líneas planas | Cursor/chips (P1) |
| Menús deslizables | Popup `/` y `@` con 3 modos | Popup implementado (1 línea por opción, footer dinámico) | Fondo/anclas exactas |
| Diálogos | 27 `dialog-*` | 7 overlays (Palette/Help/Settings/Model/Provider/Permission) | Resto de diálogos (J) |
| Terminal | PTY persistente con replay/export | `terminal.rs` con new/next/replay/export cableados | — |
| Sidebar | Teclas de sesión (rename/pin/delete) | Snapshot + toggle | Acciones por fila |
| APIs | 195 ops + OpenAPI para `api` | 195 ops sin 5xx; `api` por operationId | Semántica fina por operación |
| Visualidad | Temas, animaciones (13) | Temas + spinner/shimmer parciales | Animaciones I |

## 4. Lo propio del producto (arreglar/cablear bien, no copiar)

- Extensiones `/api/ext/*` (sesiones, conectores, voz, IM, agentes, worktrees, credenciales): propias, deben seguir funcionando y con tests.
- Herramientas nativas del agente (`read/write/edit/shell/...`): propias en Rust; mantener confinamiento y auditoría.
- Supervisor local, dashboard WS y `service`: propios; mantener paridad de comandos sin depender de systemd/launchctl.
- Sandbox por SO con degradación explícita (Termux primero).


## 5. Plataformas (decisión 2026-12-13)

Solo Linux (+Termux por su pipeline) por ahora: son los más parecidos y fáciles. macOS y Windows quedan **aplazados, no fuera**; se reactivan al cerrar el resto de bloques. Los workflows ya no compilan para ellos.
