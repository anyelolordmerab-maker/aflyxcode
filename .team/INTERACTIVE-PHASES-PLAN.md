# Plan exacto de fases interactivas (TUI) y tools interactivas

Fecha: 2026-12-12. Fuente de verdad del rival: `~/opencode-rs-termux-clone/reference/tui/src/config/keybind.ts` (keymap completo, 290+ líneas), componentes `tui/src/component/*` y `core/src/tool/plugin/question.ts`.
Regla: una fase solo se marca HECHO cuando su prueba real (teclas → estado → efecto) pasa. Nada de stubs que respondan "hecho".

## 0. Correcciones de nomenclatura verificadas

- **Ctrl+B** en OpenCode es `session.background` ("Background blocking session tools"), no Ctrl+P.
- **Ctrl+P** en OpenCode es `command.palette.show`; en AflyxCode también abre la paleta.
- **Ctrl+T** en OpenCode es `variant.cycle` (ciclar variantes del modelo); en AflyxCode hoy abre el timeline. El timeline del rival es `<leader>g`.
- **Ctrl+X** es el `leader` en ambos.

## 1. Inventario real de AflyxCode (revisado en código, sin compilar)

### 1.1 Fases que existen de verdad

| Fase | Estado real | Evidencia |
|---|---|---|
| Paleta de comandos | HECHO | `Ctrl+P`, `Overlay::Palette`, lista de comandos |
| Pestañas de sesión | HECHO | `Ctrl+Tab`, `session.tab.next` |
| Terminal PTY integrada | HECHO | `tui/terminal.rs`, `Ctrl+X t`, suspender/reanudar |
| Sidebar | HECHO | `Ctrl+X b` |
| Timeline | HECHO (atajo incorrecto) | `Ctrl+T`, debería ser `<leader>g` como el rival |
| Worktrees | HECHO | `Ctrl+O` |
| Overlay de permiso | PARCIAL | teclas `a/r/d`; faltan "siempre", rechazo con motivo, fullscreen `Ctrl+F` |
| Cola de prompts | PARCIAL | `/queue` y `next_queued()` existen; faltan los atajos `leader+q`, undo/delete de la cola |
| Interrupción | PARCIAL | `interrupt()` existe; falta mapear `Esc` como el rival y probar cancelación real del stream/tool |
| Undo/redo de mensajes | PARCIAL | `/undo` es checkpoint de workspace, no undo de mensaje del transcript |
| Subagentes | PARCIAL | pool y comandos `/agent.*`; falta el picker `down/right/left/up` del rival |
| Edición del prompt | PARCIAL | composer básico; faltan stash, historial, selección, word motions, paste de imágenes |
| Sesiones | PARCIAL | `session.new` y `session.list` son stubs que solo escriben un texto |
| Compactar | STUB | `/compact` responde "contexto compactado" sin compactar |
| Compartir/exportar | STUB | `/share` responde "exportada" sin exportar |

### 1.2 Fases que NO existen

- **Background de sesión (`Ctrl+B`)**: no hay acción que mueva tools bloqueantes a segundo plano.
- **Tool `question`**: no está en `agent_tools::specs()` ni hay diálogo de pregunta.
- **Diálogo de pregunta**: opciones, multi-selección, respuesta libre, cancelar.
- **Picker de subagente** y navegación padre/hijo.
- **Stash de prompt** (`prompt.stash`, `pop`, `list`).
- **Ciclo de agente** (`Shift+Tab`) y ciclo de variante (`Ctrl+T`).
- **Lista de modelos** (`<leader>m`), proveedores y usage limits.
- **Renombrar/eliminar/pin de sesión** (`Ctrl+R`, `Ctrl+D`, `Ctrl+F`).
- **Nueva sesión / lista de sesiones** (`<leader>n`, `<leader>l`).
- **Copiar mensaje / sesión** (`<leader>y`).
- **Editor externo** (`<leader>e`), export (`<leader>x`), find (`<leader>f`).
- **Cerrar/reabrir pestaña** (`<leader>w`, `Ctrl+Shift+T`).
- **Background shell** en la TUI (el tool `shell` sí soporta `background` vía API).
- **Modos de agente** (`build`, `plan`, `review`) como los del rival.

## 2. Fases objetivo y orden de cierre

### Fase A. Ciclo de sesión (P0)
Comportamiento exacto del rival:
1. `Esc` interrumpe la sesión activa (`session.interrupt`).
2. `Ctrl+B` mueve las tools bloqueantes a segundo plano (`session.background`).
3. `leader+q` administra prompts en cola; `Ctrl+U` deshace, `Ctrl+D` borra.
4. `leader+c` compacta de verdad (resumen + recorte del contexto).
5. `leader+u` / `leader+r` deshacen/rehacen mensaje.

Implementación:
- Estado por sesión: `running: bool`, `background: Vec<JoinHandle>`, `queue: VecDeque<Prompt>`.
- Interrupción cooperativa: token de cancelación en el loop del agente; el provider corta el stream; la tool en curso recibe cancel.
- Background: mover el `Future` de la tool a una tarea y devolver un `tool_call_id` con estado `background`.
- Compactación real: llamar al modelo con el prompt de resumen del rival, guardar resumen y recortar mensajes viejos.

Pruebas reales:
- Mock provider que entrega chunks lentos: `Esc` corta y el estado pasa a idle.
- Tool `shell` con `sleep`: `Ctrl+B` devuelve control y al terminar llega el resultado.
- Cola: dos prompts, undo del segundo, ejecución del primero.
- Compactar: contexto de 10 mensajes queda con system + resumen + últimos 2; el siguiente request lo verifica.
- Undo/redo: el transcript y el request siguiente contienen/omiten el mensaje correcto.

### Fase B. Tool `question` y permisos (P0)
Comportamiento exacto del rival (`core/src/tool/plugin/question.ts` + diálogo):
- Args: `questions[]` con `question`, `header`, `options[{label, description}]`, `multiple?`.
- El tool devuelve las respuestas seleccionadas; cancelar devuelve un resultado explícito, no un éxito falso.
- Permiso: allow once / always / reject; `Ctrl+F` fullscreen; motivo de rechazo.

Implementación:
- `agent_tools`: `question` recibe un `QuestionSink` en `ToolContext` (trait async) y espera la respuesta.
- TUI: `Overlay::Question` con navegación, espacio para multi-selección, Enter confirma, Esc cancela, texto libre.
- API: si no hay UI, devolver un evento `question` y un id pendiente; la respuesta llega por `POST /api/ext/questions/{id}`. Sin UI y sin endpoint: error explícito.

Pruebas:
- Unit: tool con sink falso devuelve las opciones elegidas; cancelar devuelve cancelado.
- HTTP: pregunta pendiente en `/api/ext/questions`, respuesta por POST, el loop continúa con el resultado.
- TUI: teclas → selección → Enter → transcript muestra la respuesta.

### Fase C. Navegación y diálogos (P1)
- `Shift+Tab` ciclo de agente; `Ctrl+T` variante (mover timeline a `leader+g`).
- `<leader>m` modelos, `<leader>a` agentes, `<leader>s` status, `<leader>l` sesiones, `<leader>n` nueva.
- `Ctrl+R` renombrar, `Ctrl+D` borrar, `Ctrl+F` pin.
- Picker de subagente (`down/right/left/up`) y tabs (`Alt+Up/Down`, `Ctrl+1..0`).

Pruebas:
- Cada atajo cambia el estado esperado y se refleja en el render (snapshot de texto del frame).
- Conflictos de teclas: test que verifica que `Ctrl+T` ya no abre timeline.

### Fase D. Prompt editor (P1)
- Multilínea `Shift+Enter`/`Ctrl+J`, historial, stash/pop/list, selección, undo/redo, word motions, paste de imágenes, `@archivo:rango`, `!shell`.
- Pruebas de teclas con un buffer de texto real.

### Fase E. Paneles IDE (P1/P2)
- Árbol de proyectos, quick open, panel Git, diagnósticos LSP, tabs de editor, breadcrumbs.
- Pruebas: crear archivos reales, abrir desde el árbol, editar, ver diff y estado Git.

## 3. Matriz de atajos: rival vs AflyxCode

| Acción rival | Rival | AflyxCode hoy | Decisión |
|---|---|---|---|
| `session.background` | `Ctrl+B` | FALTA | Implementar en Fase A |
| `session.interrupt` | `Esc` | PARCIAL | Mapear y probar en Fase A |
| `session.compact` | `leader+c` | STUB | Implementar real |
| `session.queued_prompts` | `leader+q` | PARCIAL | Completar |
| `variant.cycle` | `Ctrl+T` | Conflicto: timeline | Mover timeline a `leader+g` |
| `agent.cycle` | `Shift+Tab` | FALTA | Fase C |
| `model.list` | `leader+m` | FALTA | Fase C |
| `session.new` | `leader+n` | STUB | Fase C |
| `session.list` | `leader+l` | STUB | Fase C |
| `session.rename` | `Ctrl+R` | FALTA | Fase C |
| `session.delete` | `Ctrl+D` | FALTA | Fase C |
| `session.pin.toggle` | `Ctrl+F` | FALTA | Fase C |
| `messages.copy` | `leader+y` | FALTA | Fase D |
| `prompt.stash` | sin atajo | FALTA | Fase D |
| `question` (tool) | diálogo | FALTA | Fase B |
| `permission` | overlay | PARCIAL | Fase B |
| `diff.open` | sin atajo | PARCIAL | Fase E |
| `terminal.toggle` | `leader+t` | HECHO | Mantener |
| `session.sidebar.toggle` | `leader+b` | HECHO | Mantener |

## 4. Regla de trabajo

Antes de tocar código de una fase:
1. Leer el componente y el handler exactos del rival (ruta y línea).
2. Escribir en este archivo el comportamiento esperado y el test.
3. Implementar.
4. Una sola compilación/verificación por bloque.
5. Si el test no pasa, corregir y repetir; no marcar HECHO.

## 6. Órdenes slash reales de OpenCode 2.4.3 (Nota del usuario) vs AflyxCode

Fuente: `/storage/emulated/0/Nota d opencode, faltan.txt` (52 órdenes únicas). Nuestras órdenes actuales: 52.

| Orden | Estado AflyxCode |
|---|---|
| `/agents` | HECHO |
| `/audit` | ALIAS de /doctor |
| `/btw` | HECHO |
| `/cd` | ALIAS de /doctor |
| `/clear` | ALIAS de /new |
| `/compact` | HECHO |
| `/connect` | FALTA |
| `/continue` | FALTA |
| `/copy` | ALIAS de /share |
| `/debug` | ALIAS de /doctor |
| `/diff` | HECHO |
| `/editor` | HECHO |
| `/effort` | FALTA |
| `/exit` | ALIAS de /quit |
| `/export` | ALIAS de /share |
| `/fork` | ALIAS de /new |
| `/help` | HECHO |
| `/init` | ALIAS de /new |
| `/mcps` | ALIAS de /mcp-config |
| `/models` | HECHO |
| `/new` | HECHO |
| `/ocr-health` | SKILL/PLUGIN instalado (dinámico) |
| `/ocr-review` | SKILL/PLUGIN instalado (dinámico) |
| `/open` | FALTA |
| `/pair` | FALTA |
| `/plugins` | ALIAS de /plugin |
| `/project` | FALTA |
| `/projects` | FALTA |
| `/q` | ALIAS de /quit |
| `/quit` | HECHO |
| `/reload` | ALIAS de /settings |
| `/rename` | ALIAS de /session.save |
| `/resume` | FALTA |
| `/review` | ALIAS de /diff |
| `/rust-anything:port_unit` | SKILL/PLUGIN instalado (dinámico) |
| `/rust-anything:port_whole_app` | SKILL/PLUGIN instalado (dinámico) |
| `/sessions` | FALTA |
| `/settings` | HECHO |
| `/skills` | ALIAS de /skill |
| `/spec` | ALIAS de /goal |
| `/stats` | ALIAS de /metrics |
| `/status` | ALIAS de /metrics |
| `/team` | ALIAS de /arena |
| `/terminal` | HECHO |
| `/themes` | ALIAS de /theme |
| `/thinking` | HECHO |
| `/timeline` | HECHO |
| `/undo` | HECHO |
| `/update` | FALTA |
| `/variants` | FALTA |
| `/web` | FALTA |
| `/worktrees` | ALIAS de /worktree |

Regla: cada `FALTA` se implementa con su acción real o alias exacto; cada `ALIAS` se valida con un test de teclas; las dinámicas se descubren de skills/plugins instalados y nunca se hardcodean.
