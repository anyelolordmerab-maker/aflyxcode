# Spec exacta: prompt "/" y "@" de OpenCode 2.4.3

> Fuente autorizada: binario OpenCode 2.4.3 instalado y su runtime embebido. No se usa ningún repo del clon Rust. Fecha: 2026-12-13. Estado: revisión completa hecha; implementación por fases pendiente.

## 1. Órdenes "/" exactas observadas

Lista del usuario (`48` órdenes únicas) extraída de su nota de la TUI real:

| # | Orden | Argumentos | Descripción real | Estado AflyxCode |
|---|---|---|---|---|
| 1 | `/agents` | — | Switch agent | HECHO |
| 2 | `/audit` | — | Auditoría de seguridad | ALIAS /doctor |
| 3 | `/btw` | — | One-shot answer from t | HECHO |
| 4 | `/cd` | — | Change working directo | ALIAS /doctor |
| 5 | `/clear` | — | Clear session | ALIAS /new |
| 6 | `/compact` | — | Compact session | HECHO |
| 7 | `/connect` | — | Connect an integration | HECHO |
| 8 | `/continue` | — | Switch session | HECHO |
| 9 | `/copy` | — | Copy session transcrip | ALIAS /share |
| 10 | `/debug` | — | View debug info | ALIAS /doctor |
| 11 | `/diff` | — | Open diff viewer | HECHO |
| 12 | `/editor` | — | Open editor | HECHO |
| 13 | `/effort` | — | Switch model variant | HECHO |
| 14 | `/exit` | — | Exit the app | ALIAS /quit |
| 15 | `/export` | — | Export session transcr | ALIAS /share |
| 16 | `/fork` | — | Fork session | ALIAS /new |
| 17 | `/help` | — | Help | HECHO |
| 18 | `/init` | — | guided AGENTS.md setup | ALIAS /new |
| 19 | `/models` | — | Switch model | HECHO |
| 20 | `/new` | — | New session | HECHO |
| 21 | `/ocr-health` | — | Check OpenCodeReview a | DINÁMICA (skill/plugin) |
| 22 | `/ocr-review` | — | Review code changes wi | DINÁMICA (skill/plugin) |
| 23 | `/open` | — | Open session or projec | HECHO |
| 24 | `/pair` | — | Pair device | HECHO |
| 25 | `/plugins` | — | Plugins | ALIAS /plugin |
| 26 | `/project` | — | Open session or projec | HECHO |
| 27 | `/q` | — | Exit the app | ALIAS /quit |
| 28 | `/quit` | — | Exit the app | HECHO |
| 29 | `/reload` | — | Reload configuration | ALIAS /settings |
| 30 | `/rename` | — | Rename session | ALIAS /session.save |
| 31 | `/resume` | — | Switch session | HECHO |
| 32 | `/review` | — | Revisión de calidad co | ALIAS /diff |
| 33 | `/rust-anything:port_unit` | — | Port one unit of a rep | DINÁMICA (skill/plugin) |
| 34 | `/rust-anything:port_whole_app` | — | Rewrite a whole app (C | DINÁMICA (skill/plugin) |
| 35 | `/settings` | — | Open settings | HECHO |
| 36 | `/skills` | — | Skills | ALIAS /skill |
| 37 | `/spec` | — | Inicia el flujo SDD pa | ALIAS /goal |
| 38 | `/stats` | — | Usage statistics | ALIAS /metrics |
| 39 | `/status` | — | View status | ALIAS /metrics |
| 40 | `/team` | — | Envía una misión al or | ALIAS /arena |
| 41 | `/terminal` | — | New terminal | HECHO |
| 42 | `/themes` | — | Switch theme | ALIAS /theme |
| 43 | `/timeline` | — | Jump to message | HECHO |
| 44 | `/undo` | — | Undo previous message | HECHO |
| 45 | `/update` | — | Update OpenCode | HECHO |
| 46 | `/variants` | — | Switch model variant | HECHO |
| 47 | `/web` | — | Pair device | HECHO |
| 48 | `/worktrees` | — | Manage workspaces | ALIAS /worktree |

## 2. Comportamiento "@" exacto

Evidencia del runtime 2.4.3 (cadenas extraídas del binario): `mentionTriggerIndex`, `slashTriggerIndex`, `No files found`, `file-mention`, `skill-mention`, `Prompt.FileAttachment`, `Prompt.AgentAttachment`, `Prompt.SkillAttachment`, `Local file references must be read with Media.file(path) before sending`.

Reglas:
1. El disparador es `@` en posición de token (inicio o tras espacio), no dentro de una palabra; `slashTriggerIndex` hace lo mismo para `/` al inicio.
2. El popup tiene tres modos: `reference` (archivos/directorios), `command` (`/`) y `directory` (navegación dentro de un directorio).
3. La búsqueda es difusa y ordenada por frecencia (archivos usados recientemente primero), no alfabética.
4. Los resultados pueden ser archivo, directorio, agente (`@agente`) o skill (`@skill`). Los agentes/skills ocultos no aparecen.
5. Un directorio seleccionado entra en él; no se inserta como mención de archivo.
6. Al seleccionar se inserta un chip virtual `@path ` (o `@agente ` / `@skill `) y se guarda la parte del prompt con `mention.start/end/text`; varias menciones conviven y se deduplican por URI.
7. Se admiten rutas con espacios, `@archivo:12-40` y rangos; el rango se separa con `parseFileLineRange` y se elimina del nombre con `stripFileLineRange`.
8. El contenido de un archivo mencionado no se envía como texto pegado: se adjunta y debe leerse con `Media.file(path)` antes de enviarse.
9. `Esc` cierra el popup; flechas/`Tab`/`Enter` navegan y confirman; si no hay resultados se muestra "No files found".
10. Si el archivo no existe o el rango es inválido: error accionable, nunca una mención silenciosa.

## 3. Arquitectura Rust propuesta

- `prompt_buffer.rs`: `PromptBuffer { text, cursor, chips: Vec<Chip> }` con inserción/borrado por celdas, undo/redo, selección y multilinea.
- `mention.rs`: `MentionMode`, `MentionOption`, `MentionPopup`, `fuzzy_rank(query, options, frecency)`, `parse_mention(token) -> Mention { path, range }`, `resolve_mention(root, mention) -> Attachment`.
- `command_registry.rs`: una entrada por orden `/` con nombre, alias, argumentos, descripción, disponibilidad, handler y diálogo; nada de `match` gigante.
- `prompt_submit.rs`: expande menciones de archivo a adjuntos, agentes/skills a partes del prompt y entrega al `agent_loop`.
- `tui.rs`: solo dibuja y traduce teclas a `PromptBuffer`/popups.

## 4. Fases de implementación y tests

| Fase | Entrega | Test real |
|---|---|---|
| P1 | `PromptBuffer` con cursor, inserción, borrado y chips | teclas → texto/chips exactos; property test con Unicode |
| P2 | Disparador `@` y búsqueda difusa de archivos/dirs | fixture de 20 archivos; ranking por frecencia; directorio navegable |
| P3 | Rangos `@archivo:12-40`, rutas con espacios y adjuntos | leer solo el rango; rango inválido → error |
| P4 | Agentes y skills mencionables, ocultos excluidos | `@agente`, `@skill`; invisible no aparece |
| P5 | `CommandRegistry` con las 52 órdenes y sus argumentos | cada orden con args válidos/ inválidos y efecto o mensaje exacto |
| P6 | Alias exactos y conflictos (`/exit`=`/quit`, `/themes`=`/theme`, etc.) | test que verifica que cada alias produce el mismo estado |
| P7 | Comandos dinámicos de skills/plugins instalados | instalar skill de prueba y ver el comando en el popup |
| P8 | Integración con el bucle y el servidor | enviar prompt con mención y ver el adjunto en el request |

## 5. Regla de no complacencia

Cada orden o mención se cierra solo si el test demuestra el efecto real (archivo leído, chip insertado, comando ejecutado, o error accionable). Un test que solo comprueba que el comando aparece en la lista no cuenta.


## 6. Evidencia exacta del binario 2.4.3 (runtime embebido, verificado 2026-12-13)

Extraído del JS del binario instalado (no de ningún repo clon):

- **Keybinds de autocomplete**: `prompt.autocomplete.prev` = `up,ctrl+p`; `next` = `down,ctrl+n`; `hide` = `escape` (solo oculta); `select` = `return`; `complete` = `tab`; `prompt.clear` = `ctrl+c` (en modo comando elimina el texto del disparador y oculta).
- **Disparadores**: `mentionTrigger` calcula el índice `@` válido y el texto hasta el cursor; si hay whitespace en la query o el cursor retrocede al inicio, el popup se oculta. `slashTrigger` solo al inicio del prompt. Nuestro `current_trigger` replica esto con el cursor al final (nuestro composer no tiene cursor intermedio: ver §7).
- **Modos del popup**: `reference` (archivos/agentes/refs), `command` (`/`) y `directory` (dentro de un directorio). Seleccionar un directorio con Tab entra en modo directorio (`@dir/`); con Return se inserta la mención completa.
- **Fuentes de opciones `@`**: `agents` = agentes **no ocultos y no primarios** (`mode!=="primary"`), `files` = búsqueda del servidor sobre la base indicada (con rango `#start-end` en la URI), `references` = referencias de contexto configuradas. Orden: agentes (difusos) → archivos (orden del buscador) → referencias (difusas).
- **Inserción**: al seleccionar una mención se inserta `@valor ` y un *chip* virtual con la parte (file/agent/skill); los archivos duplicados por URL se deduplican. Nosotros insertamos el texto `@valor ` y expandimos el contenido al enviar (equivalente funcional para el modelo).
- **Selección slash**: `Return` ejecuta la selección (`select`); las órdenes que ejecutan al instante se activan sin esperar un segundo Enter, las que llevan argumento dejan el cursor tras el nombre. `Tab` completa sin ejecutar.
- **Registros slash**: comandos propios + comandos de plugins (`plugin:<nombre>`) + comandos MCP (`<nombre>:mcp`), ordenados por nombre visible. Los dinámicos (`/ocr-*`, `/rust-anything:*`) llegan de skills/plugins instalados, nunca hardcodeados.

## 7. Brechas honestas tras este cableado

1. Nuestro composer no tiene cursor intermedio ni *chips* virtuales con extmarks; el disparador se calcula al final del texto. (Fase P1 del plan: `PromptBuffer` con cursor.)
2. La búsqueda de archivos es local (walk + difuso + frecencia por uso), no el buscador del servidor del rival.
3. `/team` y `/arena` en la TUI se ejecutan contra el daemon (`/api/ext/agents/team`) en un hilo; no hay streaming token a token del equipo (llega el contenido sintetizado completo).
4. El audit de secretos (`/audit`) es un escáner local de patrones, no el auditor de skills de SCL (M14, pendiente).
