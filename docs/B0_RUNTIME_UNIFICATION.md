# B0 — Unificación del runtime, estado y contratos

Estado: **en implementación; no apto para retirar rutas legacy**.

Base de trabajo: integration3 (49df9c3ffb1da3779f35036d6b69eba9cc43a226).
Rama: work/b0-runtime-unification-2026-12-27.

## Objetivo

Asegurar que CLI, TUI, servidor, agentes, herramientas y dominios AflyxCode usen una sola composición de aplicación: una base de datos canónica, un App, un runner, un backend y una autoridad de seguridad. Las APIs antiguas se mantienen temporalmente como adaptadores compatibles, no como runtimes paralelos.

## Decisión de arquitectura

- aflyx-runtime es el composition root: construye aflyx_storage::Database, aflyx_core::App y aflyx_core::runner::Engine; conserva el único aflyx_backend::Engine en un OnceCell por Runtime; comparte esa misma instancia entre MCP y HTTP; coordina el apagado de plugins y transporte de modelos.
- aflyx-cli consume aflyx-runtime; no debe volver a construir App, abrir su propia base de datos ni implementar un ciclo de vida paralelo.
- aflyx-backend::Engine sigue siendo el adaptador de dominio para aflyx-server::Backend y NativeBackend.
- aflyx-server es propietario del transporte HTTP, auth de protocolo, CORS, SSE, PTY y UI. Los dominios AflyxCode se montan como extensiones sobre el mismo Engine.
- aflyx-storage::Database es la autoridad de persistencia vendor. Las extensiones AflyxCode usan sus transacciones; no abren una segunda SQLite para la misma entidad.
- Los módulos antiguos solo pueden sobrevivir como adaptadores temporales y deben delegar en las autoridades anteriores.

## Implementación incorporada en esta rama

1. Nuevo crate aflyx-runtime.
2. Construcción de Runtime { app, runner } movida desde aflyx-cli/src/runtime.rs al nuevo composition root.
3. Runtime conserva una única instancia backend Engine mediante tokio::sync::OnceCell; backend() y serve() reutilizan esa instancia.
4. aflyx_backend::serve_engine enlaza HTTP sobre el Engine ya inicializado sin reconstruirlo.
5. Inicio del servidor centralizado en aflyx_runtime::serve.
6. Apagado de plugins y transporte de modelos centralizado en aflyx_runtime::shutdown.
7. aflyx-cli delega build, serve y shutdown en aflyx-runtime.
8. aflyx-storage::legacy_import añade una importación atómica e idempotente que archiva las filas del SQLite antiguo en tablas aflyx_legacy_* y conserva el SQL de esquema de origen. El fichero de origen no se modifica ni se elimina.

## Importante: archivo histórico no equivale a migración semántica

El importador evita pérdida accidental y permite inspeccionar/recuperar datos, pero no convierte automáticamente las tablas antiguas en las entidades vendor. La migración de cada dominio debe mapear sesiones, mensajes, eventos, tareas, workflows, automatizaciones, memorias, secretos y artefactos a las tablas oficiales, preservar identificadores/relaciones/fechas y validar recuentos e integridad antes de cambiar consumidores.

No se permite que el arranque importe datos de forma silenciosa. La migración debe ser una operación explícita, con informe, precondiciones, destino identificado, transacción, idempotencia y plan de reversión.

## Trabajo B0 aún pendiente

### B0.1 — Un solo proceso de servidor

- Migrar la composición de crates/aflyx/src/server.rs al aflyx-server + aflyx-backend::Engine.
- Portar cada endpoint /v1/* que siga siendo una capacidad requerida como adaptador versionado sobre el mismo Engine; no mantener otro AppState.
- Mantener contratos legacy solo mientras haya consumidores; documentar equivalencias de request/response/error/auth/streaming.
- Hacer que aflyxd deje de crear su propio Store, ModelRouter, AutomationEngine, Workspace, Orchestrator, MCP manager y PTY pool.
- Conservar Doctor, MCP stdio y ACP como comandos del producto, moviéndolos al CLI/runtime modular antes de retirar el entrypoint antiguo.

### B0.2 — Una base de datos y migración de datos

- Resolver el path canónico de base de datos para que la CLI, servidor y extensiones abran el mismo archivo mediante aflyx_storage::Database.
- Inventariar las tablas legacy y sus consumidores; el snapshot aflyx_legacy_* es una salvaguarda, no el destino definitivo.
- Mapear entidades por dominio con transacciones y preservación de IDs, relaciones, estados, eventos, tiempos y blobs.
- Reconciliar eventos y sesiones legacy con el modelo vendor event-sourced; no fabricar equivalencias cuando la semántica no coincida.
- Verificar migración por conteos, claves foráneas, hashes/bytes de blobs, relaciones y muestras de lectura.
- Mantener rollback hacia la base anterior hasta aceptación explícita.

### B0.3 — Configuración única

- Convertir crates/aflyx/src/config.rs a un adaptador de importación hacia aflyx-config y aflyx-schema.
- Definir precedencia tipada global/proyecto/sesión/agente.
- Migrar bind, workspace, providers, MCP, límites, workflows y allowlists sin elevar permisos.
- Rechazar claves desconocidas o valores ambiguos; no ignorar silenciosamente la configuración antigua.
- Preservar el archivo original y reportar claves migradas, transformadas, incompatibles o pendientes.

### B0.4 — Seguridad única

- Unificar la política legacy bearer/scopes con aflyx-server::auth, aflyx-core permissions/policy y aflyx-sandbox.
- Definir identidad y permisos por usuario local, proyecto, sesión, agente, herramienta, plugin, workflow y recurso.
- La política debe fallar cerrada y no puede debilitarse por overrides de configuración.
- Preservar la protección loopback y deshabilitar acceso remoto por defecto.
- Excluir secretos de logs, memoria y trazas; auditoría de decisiones de autorización.

### B0.5 — Contratos y apagado

- Contratos versionados para CLI, server, TUI, storage y extensiones.
- Un único bus de eventos y una única fuente de verdad para sesiones, procesos, PTY, workflows y tareas.
- Cancelación cooperativa y apagado ordenado con deadline; no duplicar schedulers ni tareas de fondo.
- Errores tipados y traducción estable a HTTP/CLI/TUI.

## Criterios de aceptación para declarar B0 terminado

- Solo existe una construcción de App/runner por proceso de servidor.
- CLI, servicio y compatibilidad usan el mismo aflyx-runtime.
- Solo existe un RunningServer y un aflyx-backend::Engine por instancia.
- Ningún endpoint necesario depende del AppState legacy.
- Todas las operaciones legacy necesarias están migradas o tienen una equivalencia versionada y cubierta.
- Existe un solo archivo SQLite canónico para el estado operativo; las filas antiguas están migradas semánticamente, no solo archivadas.
- Configuración antigua migrada con informe y sin pérdida silenciosa.
- Autorización y sandbox tienen una única autoridad efectiva.
- No hay doble scheduler, doble event store, doble memoria ni doble PTY pool.
- Las referencias de código, tests, scripts y workflows a los módulos legacy están inventariadas.
- Solo entonces se propone retirar módulos/binarios legacy en un PR separado, con revisión y autorización.

## Límites de trabajo

- No ejecutar builds, tests, benchmarks, CI ni workflows durante esta implementación.
- No modificar master, integration, integration2, integration3, vendor-baseline, PR #1 ni PR #3.
- No borrar módulos ni binarios durante B0.
- No convertir Termux/wrappers/instaladores en el foco de esta fase.


## B0.1 — Reutilización de dominios vendor: mapa de rutas y primera migración

### Regla de precedencia aplicada

La auditoría de rutas compara primero el comportamiento legacy con el contrato vendor (assets/openapi.json, aflyx-server::generated::OPS, aflyx-backend::Engine y dominios aflyx-orchestration). Si el vendor ya ofrece la capacidad, no se crea un segundo servicio ni otra tabla. La ruta vieja, cuando deba conservarse, será un adaptador sobre el mismo dominio y la misma Database.

### Correspondencias confirmadas

| API antigua | Capacidad vendor que debe gobernar | Tratamiento |
|---|---|---|
| /v1/mcp/servers, /v1/mcp/{name}/tools, /v1/mcp/{name}/call | /api/mcp, /api/experimental/mcp/{server} y aflyx-mcp | Reutilizar el manager y credenciales vendor; no conservar McpManager legacy. |
| /v1/events, /v1/events/stream, /v1/event | /api/event, bus de App y SSE vendor | Adaptador de protocolo sobre el bus; retirar Store events paralelo. |
| /v1/status, /v1/capabilities | /api/info, config y estado del server | Respuesta de compatibilidad calculada desde App/Engine; no publicar inventario ficticio. |
| /v1/security/policy | /api/permission/*, aflyx-server::auth, security y aflyx-sandbox | Una sola política; el bearer/scopes legacy no es autoridad final. |
| /v1/chat, /v1/chat/stream, /v1/chat/completions | /api/session/{id}/prompt, /api/session/{id}/message, runner, bus y provider catalog | Adaptar mensajes/streaming al runner; no conservar ModelRouter ni agent_loop duplicados. |
| /v1/tools/code | Code Mode vendor y tool registry | Adaptador sobre la ejecución autorizada vendor; no habilitar shell/write por parámetros del cliente. |
| /v1/tools/diff, /v1/tools/new, /v1/tools/port, /v1/tools/reverse | /api/session/{id}/diff, /api/fs/*, /api/vcs/*, herramientas y plugins | Reutilizar capacidades existentes; gaps de port/reverse se implementan como tools del runtime, no como server paralelo. |
| /v1/lsp/query | aflyx-lsp, server LSP y rutas/commands nativos | Reutilizar manager; definir contrato de query equivalente. |
| /v1/context/plan | contexto vendor (/api/session/{id}/context, context/usage, context/raw) | La planificación de contexto se integra al runtime; no persistir un segundo contexto de sesión. |
| /v1/memory* | /api/memory*, aflyx-orchestration::memory, DB vendor | Migrar filas y adaptar wire format; no conservar soft-forget legacy como única protección de privacidad. |
| /v1/extensions/skills, /v1/extensions/plugins | /api/skill, /api/plugin, plugin host vendor | Listado/instalación/ejecución pasan por host, permisos y lifecycle vendor. |
| /v1/local/workflows* | /api/workflow*, scheduler y aflyx-orchestration | Migrar specs y runs; la sintaxis antigua se convierte solo si la equivalencia de acciones es demostrable. |
| /v1/automations* | /api/experimental/automation*, aflyx-core::automation | Usar scheduler y estado vendor; no mantener AutomationEngine adicional. |
| /v1/workspace/* | /api/fs/read/*, /api/fs/list, /api/fs/find, /api/experimental/fs/write, locations | Respetar location, permisos, path validation y límites vendor. |
| /v1/tasks* | /api/task*, aflyx-orchestration::tasks, aflyx_task | Primera migración implementada abajo: las rutas legacy de tareas escriben/leen exclusivamente tablas vendor. |

### Primera migración ejecutada: tareas

- Añadidos list_all_tasks, create_task_with_options y heartbeat_task en aflyx-orchestration::tasks.
- La creación acepta proyecto, prioridad, máximo de intentos, presupuesto y dependencias; valida y persiste tarea + dependencias en una sola transacción.
- El heartbeat extiende el lease únicamente si el worker indicado sigue siendo el propietario de la tarea.
- Añadidos adaptadores /v1/tasks, /v1/tasks/claim, /v1/tasks/{id}/heartbeat y /v1/tasks/{id}/complete en aflyx-server::orchestration.
- Añadido importador semántico para tareas históricas; conserva IDs y relaciones, convierte timestamps de segundos a milisegundos y es idempotente por ruta canónica de origen.
- Añadidos adaptadores /v1/local/workflows* para listado, creación, validación, exportación, importación, runs, aprobación, desactivación y ejecución; todos llaman aflyx-orchestration y usan aflyx_local_workflow.
- Añadido importador semántico de workflows y runs; valida todas las specs con el parser vendor, preserva IDs/estados/relaciones, convierte fechas y registra la revisión inicial en aflyx_workflow_version.
- La aprobación legacy ahora actualiza approved, enabled, approved_revision y schedule en una única transacción.
- Los adaptadores usan App.db, aflyx_task, el backend y el bus vendor; no acceden al Store antiguo.
- La respuesta legacy traduce pending a queued y done a succeeded solo en el límite HTTP; el estado persistido sigue siendo el del dominio vendor.
- Añadida prueba unitaria para la creación con dependencias/presupuesto, listado global, atomicidad ante dependencia inválida y ownership del heartbeat. Las pruebas están escritas, no ejecutadas.

### Gaps que no se deben ocultar

- /v1/local/workflows usaba local_automation::WorkflowSpec; los adaptadores actuales convierten el JSON legacy a la especificación vendor, validan con WorkflowSpec::parse y usan la misma tabla aflyx_local_workflow. El importador semántico preserva IDs, aprobaciones, estado de trigger, runs y crea la versión vendor inicial. Las acciones no aceptadas por el parser vendor bloquean la migración en vez de perderse.
- El antiguo Orchestrator guardaba tareas en tablas tasks/task_dependencies; ya existe un importador semántico hacia aflyx_task que preserva IDs, dependencias, presupuesto, leases, estados y fechas. La importación se detiene ante colisiones o estados desconocidos.
- La memoria legacy ya tiene importador semántico a aflyx_memory: preserva IDs, scopes, contenido, tipo, procedencia, confianza, expiración, supersession y tombstones forgotten; convierte timestamps de segundos a milisegundos, calcula content_hash y deja embeddings vacíos para no atribuir un modelo inexistente. La importación es transaccional e idempotente. Falta migrar consumidores /v1/memory y cerrar la equivalencia de privacidad/consentimiento.
- El journal global antiguo ya tiene importador a `event`/`event_sequence` vendor bajo un aggregate de archivo determinista. Conserva IDs, tipo, payload original, cursor rowid y timestamps; no se presenta como evento replayable de sesión/dominio. Falta adaptar `/v1/events` y SSE a este archivo sin mezclarlo con el event stream de sesiones.
- Las rutas de MCP, chat, LSP, plugins, skills y workspace no se deben implementar de nuevo: falta mover los consumidores legacy al servicio vendor y mantener adaptadores wire-format donde sea necesario.
- La matriz anterior es un mapa de destino, no una declaración de paridad funcional. Cada endpoint se cierra con trazado de inputs, outputs, errores, permisos, efectos y persistencia.



## B0.2 — Migración semántica de workflows

- La base antigua no usa tablas workflows/workflow_runs: su esquema real es local_workflows y local_workflow_runs. El importador refleja esos nombres y sus columnas reales.
- El importador vive en aflyx-orchestration, no en aflyx-storage, porque la validación de WorkflowSpec, las versiones y la persistencia pertenecen al dominio AflyxCode que se ejecuta sobre Database vendor.
- Cada spec se vuelve a validar contra el contrato actual antes de escribir. Una acción o trigger no soportado aborta la transacción completa; no se transforma silenciosamente.
- Se preservan IDs, estado de aprobación, enabled, trigger_state, next_run_at, spec original e historial de runs. Los timestamps legacy en segundos se convierten a milisegundos.
- Se crea la revisión 1 en aflyx_workflow_version mediante la función interna del dominio. No se inventan versiones anteriores que el sistema antiguo no almacenaba.
- La importación es transaccional e idempotente por ruta canónica de origen y dominio; el archivo origen permanece intacto.
- Se añadió una prueba de migración que comprueba IDs, fechas, versión, historial, idempotencia y conservación del origen. No se ha ejecutado.
- Esto migra definiciones e historial, no declara equivalencia de ejecución. La ejecución futura debe seguir el scheduler/backend vendor, con revisión y aprobación aplicadas por el runtime actual.



## B0.3 — Migración semántica de memoria (implementación inicial)

- Añadido `import_legacy_memories` en `aflyx-orchestration::legacy_import`; el destino es la tabla vendor `aflyx_memory` dentro de la misma `aflyx_storage::Database`.
- Se conservan IDs, scope/scope_id, kind, content, source, confidence, created_at, expires_at, superseded_by y forgotten_at. Los timestamps legacy expresados en segundos se convierten a milisegundos.
- Se calcula SHA-256 de `content` para poblar `content_hash`; no se fabrican embeddings. El vendor puede regenerar su embedding fallback o uno de modelo configurado posteriormente.
- Las memorias olvidadas se importan como tombstones con su contenido `[forgotten]` y `forgotten_at`; no se reactivan ni se reconstruye el contenido borrado.
- La operación usa una transacción inmediata, una clave idempotente por ruta canónica de origen/dominio y deja intacta la base antigua.
- La prueba añadida comprueba identidad, expiración, tombstone, hash, idempotencia y origen intacto. No se ha ejecutado.
- La importación no declara paridad de API: todavía hay que portar consumidores legacy, confirmar el flujo de consentimiento en todas las rutas de escritura y verificar que scopes antiguos no se convierten en scopes más amplios. Las filas históricas se preservan sin reinterpretar su autorización.


## B0.4 — Archivo semántico del journal legacy en el event store vendor

- Añadido `import_legacy_events` en `aflyx-orchestration::legacy_import`; destino `event` y `event_sequence` vendor, misma Database.
- Como el journal antiguo no tenía aggregate/domain identity, cada base de origen se representa mediante un aggregate determinista `legacy-runtime-<sha256>`. Esto es un contenedor de archivo, no una afirmación de que los eventos puedan reproducirse como eventos de sesión o de workflow.
- Se preservan event IDs, orden/cursor rowid, kind, payload textual y timestamp (convertido de segundos a milisegundos). El cursor y payload original quedan dentro de `event.data`.
- El aggregate se crea antes de insertar eventos para respetar la foreign key del esquema vendor; la secuencia se actualiza al terminar la inserción.
- La operación es transaccional e idempotente por ruta canónica de origen/dominio; los IDs en colisión hacen fallar la migración en vez de sobrescribir eventos vendor.
- La prueba añadida comprueba orden, ID, tipo, cursor, payload e idempotencia. No se ha ejecutado.
- No se conectó todavía el endpoint legacy ni SSE a este archivo; no se debe confundir este archivo histórico con el event bus vivo de `App`.



## B0.5 — Auditoría de sesiones y mensajes legacy (migración aún bloqueada por falta de ubicación)

### Modelo legacy observado

El store anterior define `sessions(id, created_at, updated_at)` y `messages(id, session_id, role, content, created_at)`. La entidad `Message` del runtime antiguo añade `tool_call_id`, `name` y `tool_calls` (id, name, arguments). El store también contiene estado separado por sesión en `session_meta`, `session_inbox`, `session_forms`, `session_permissions`, `session_instructions` y `session_environment`. Los mensajes se indexaban mediante FTS5.

### Autoridad vendor ya disponible

- `aflyx-core::session::Sessions` gobierna creación, lectura, prompt/inbox, rename, metadata, permisos, archive, fork y ciclo de vida.
- `aflyx-storage::session` proyecta y lee `session_v2`, `session_message`, `session_part`, inbox y estado relacionado.
- `aflyx-schema::Message` es un union tipado: user, assistant, tool y eventos de sesión; el contenido assistant usa parts tipadas y el tool tiene estados/tiempos.
- `aflyx-backend::sessions::Engine` expone creación, actualización, eliminación, fork, prompt, historial, contexto, inbox, instrucciones, entorno y permisos.
- El event bus y el proyector vendor son la autoridad para mutaciones durables; no se deben insertar filas proyectadas a mano ni fabricar eventos de ejecución.

### Gaps semánticos detectados

1. **Ubicación/proyecto:** una sesión legacy solo tiene ID y timestamps. Una sesión vendor requiere `project_id` y `LocationRef.directory` para `session.created`. No existe una ruta de trabajo por sesión en el esquema básico legacy. No se asignará silenciosamente el workspace actual ni una ruta inventada.
2. **Mensajes:** legacy guarda role/content plano y tool_calls parciales; vendor necesita tipos/parts y semántica de estado. No se convertirán tool calls sin resultado en herramientas completadas ni se inventarán IDs/tiempos/estados.
3. **Fechas e IDs:** pueden preservarse IDs y timestamps, pero la creación por `Sessions::create` emite eventos y proyecta tiempo actual; la migración debe preservar la cronología sin desincronizar evento y proyección.
4. **Inbox:** las filas legacy representan mensajes pendientes con estado/payload propios; vendor usa delivery `steer/queue`, locks, admisión y eventos durables. Se necesita una tabla de traducción explícita de estados y un gate para filas que no puedan representarse.
5. **Forms/permisos:** las tablas legacy guardan solicitudes JSON con estados; vendor ofrece `Forms` y `Permissions` como servicios de interacción y settlement. No basta copiar JSON a una tabla.
6. **Instructions/environment:** separar `session_instructions` (entradas explícitas key/value), `instruction_state` (epochs/eventos de instrucciones descubiertas) y `session_environment` (reemplazo JSON de variables por sesión). El vendor tiene entradas de instrucción persistentes y estado de instrucciones event-sourced; el cwd también es persistente en `session_v2.metadata`. En cambio, `App.environments` mantiene los overrides de variables de entorno solo en memoria. No confundir cwd con variables de entorno.
7. **Búsqueda:** el índice FTS5 legacy no se copiará como índice operativo. El vendor tiene búsqueda de sesiones por ubicación/configuración; la reconstrucción debe ejecutarse después de importar mensajes tipados.

### Gate de implementación

La migración semántica de sesiones/mensajes queda bloqueada hasta recibir o derivar de forma verificable un `LocationRef` para cada sesión legacy (o una política explícita para archivar sesiones sin ubicación). La implementación debe entonces:

- validar IDs duplicados y colisiones con `session_v2`;
- resolver/persistir el proyecto usando el mecanismo vendor;
- emitir/proyectar eventos durables coherentes con IDs y timestamps originales;
- convertir cada mensaje a un tipo vendor válido sin perder campos; tool calls incompletos quedan archivados como datos históricos, no como resultados ejecutados;
- migrar inbox, instructions, environment, forms y permission requests por sus servicios/eventos propios;
- verificar recuentos, orden, referencias, hashes y muestras de lectura;
- mantener la fuente antigua intacta hasta la aceptación final.

**No se ha añadido todavía un importador de sesiones ni se afirma paridad.** Esta auditoría evita una migración engañosa que asigne ubicaciones arbitrarias o transforme el historial plano en ejecuciones ficticias.



### B0.5 — Resultado de la segunda pasada de trazabilidad

La inspección de `crates/aflyx/src/api_contract.rs` confirma que el API legacy `POST /api/session` crea una sesión únicamente con un ID; no recibe ni persiste un directorio. El servidor legacy, por su parte, mantiene un único `workspace_root` de configuración para su `Workspace`, herramientas y ejecución. Por ello, el root configurado hoy no demuestra cuál era la ubicación histórica de una sesión si el usuario cambió de workspace entre ejecuciones.

La API vendor ya resuelve la ubicación por petición mediante `request_ref(query, headers, app.meta.cwd)`; `Sessions::create` exige una ubicación absoluta o un padre existente, resuelve el proyecto y emite `session.created`. Esto elimina la necesidad de crear un endpoint paralelo: la compatibilidad debe adaptarse a los contratos vendor y a la ubicación de la petición, no reproducir el store anterior.

La proyección vendor de mensajes exige modelos más ricos que el historial legacy:
- Vendor `Message::User` necesita ID, timestamp y texto; el historial legacy puede proporcionar esos datos.
- Vendor `Message::Assistant` requiere agente, modelo y tiempos; el store legacy solo conserva role/content/timestamp.
- Vendor no tiene un mensaje top-level `tool`: la herramienta vive como `AssistantContent::Tool` con estado, entrada, contenido y tiempos. Legacy `tool_call_id`, `name` y `tool_calls` no prueban ejecución ni resultado.
- `SessionEvent::MessageContentUpdated` solo actualiza contenido de un mensaje assistant ya existente; no es un importador general de mensajes.
- La proyección `session_message`/ `session_part` se mantiene mediante el bus y el proyector. Insertar filas SQL manualmente o llamar a `Sessions::prompt` para recrear mensajes históricos alteraría la semántica y podría iniciar ejecuciones.

Por tanto, el importador de sesiones tendrá que ser una operación de migración de snapshot explícita y transaccional, integrada con el mecanismo de proyección vendor, no una secuencia de prompts ni inserciones parciales. Los mensajes que carezcan de agente/modelo/estado de herramienta se conservarán en el archivo legacy y se expondrán como historial importado no ejecutable hasta que exista una representación vendor honesta. La creación de una sesión activa requiere una ubicación histórica verificada o una decisión explícita de asignación al workspace actual.

### Superficie de API ya existente

Las operaciones vendor ya cubren gran parte del contrato de sesión: crear, actualizar, eliminar, fork, prompt, mensajes, contexto, inbox, instrucciones, entorno y permisos. Las rutas legacy equivalentes de `api_contract.rs` no deben duplicarse como segundo servicio. La tarea de integración es mapear cada ruta antigua a su operación vendor, preservar solo el wire shape que clientes antiguos consumen y añadir adaptadores en el router de compatibilidad; las operaciones sin equivalencia exacta deben marcarse como no soportadas o archivadas, nunca simularse.


El código de preflight de esta pasada queda en `aflyx_storage::legacy_import::inspect_legacy_sessions`. Es estrictamente de solo lectura: cuenta sesiones, mensajes por rol, mensajes huérfanos, tablas auxiliares y sesiones con claves explícitas que podrían indicar una ubicación. No toma el workspace actual como sustituto, no crea filas vendor y no altera el origen. Su prueba cubre datos huérfanos, roles desconocidos y la preservación de ambas bases.



### B0.5.1 — Trazado de rutas y estado auxiliar de sesión

La segunda pasada comparó el despacho antiguo de `crates/aflyx/src/api_contract.rs` y el `Store` con las operaciones reales de `aflyx-backend::sessions::Engine`. Resultado: no se debe trasladar el antiguo `Store` como servicio; el backend vendor ya contiene operaciones de dominio que deben gobernar estas rutas.

| Estado/ruta legacy | Operación vendor comprobada | Decisión de integración |
|---|---|---|
| `GET /api/session`, `GET /api/session/{id}`, `POST /api/session`, `PATCH/DELETE /api/session/{id}` | `create_session`, `update_session`, `remove_session`, lectura de `SessionInfo` y proyección vendor | Usar el ciclo de vida vendor. La creación debe tomar ubicación de la petición; nunca copiar el comportamiento legacy que crea una sesión sin `LocationRef`. |
| `POST /api/session/{id}/prompt`, `/generate`, `/synthetic` | `Engine::prompt`, `Engine::synthetic`, runner, bus y proyección | No llamar al antiguo `agent_loop` ni guardar el resultado en `messages`. Los mensajes sintéticos deben conservar el contrato y las restricciones del backend. |
| `GET/POST/PATCH/DELETE /api/session/{id}/inbox` | `inbox_list`, `inbox_cancel`, `inbox_update`, `aflyx_core::inbox` y `SessionEvent` | Adaptar estados y payloads a `steer/queue`, locks y admisión vendor. No borrar una fila pendiente para simular cancelación si el backend requiere settlement/evento. |
| `GET/PUT/DELETE /api/session/{id}/instructions` | `instruction_list`, `instruction_put`, `instruction_remove` | Usar instruction entries vendor, incluidos límites de tamaño y tombstones de eliminación. No mantener `session_instructions` como autoridad. |
| `GET/PUT /api/session/{id}/environment` | `Engine::set_environment` y `App.environments` | **Gap:** el método comprobado actual escribe en el mapa de entorno en memoria. No equivale por sí solo a la tabla legacy durable `session_environment`. Antes de migrar hay que localizar el servicio vendor de persistencia/precedencia y demostrar recuperación tras reinicio; no copiar variables automáticamente al proceso. |
| `GET/POST/DELETE /api/session/{id}/form` | `App.forms` / `aflyx_core::form::Forms` | **No hay paridad durable:** Forms vendor mantiene formularios y respuestas pendientes en memoria (`IndexMap` + watch channel), valida campos/respuestas y publica eventos; el store legacy conserva id, status y payload en SQLite. El histórico se archiva. No reactivar automáticamente formularios pendientes tras reinicio ni convertir JSON arbitrario en formularios tipados. |
| `GET/POST/REPLY /api/session/{id}/permission` | `App.permissions` / `aflyx_core::permission::Permissions` + reglas persistentes por proyecto | **No hay paridad de solicitudes pendientes:** `Permissions` mantiene requests/resolvers en memoria y los rechaza al cerrar sesión/location. Las reglas `Always` se guardan durablemente por proyecto; el legacy guarda cada request y su respuesta en `session_permissions`. Archivar el historial y revalidar cualquier solicitud pendiente; jamás convertir un `allow` histórico en una regla `Always`. |
| `GET /api/session/{id}/instructions`, metadata/agent/model y rename | `instruction_list/put/remove`, `update_session`, `Sessions::rename/set_metadata/set_permissions` | Traducir solo campos conocidos y tipados. Las claves arbitrarias de `session_meta` se conservan en archivo hasta definir su semántica; no se convierten en metadata efectiva por defecto. |
| `GET /api/experimental/session/{id}/export`, `/import`, `/stats`, `/log` | Proyecciones de mensajes, event store, bus y operaciones de lectura vendor | Exportar desde las proyecciones vendor. Importar únicamente mediante snapshot/migración explícita. Los eventos legacy archivados no se exponen como stream replayable de sesión. |

#### Detalles que afectan la migración

- El cwd no es el gap: `aflyx_storage::Database::session_cwd/session_cwd_set` leen y actualizan la metadata durable de `session_v2`. El gap es el JSON de variables `session_environment`: `Engine::set_environment` actualiza `App.environments`, un mapa en memoria, y no demuestra persistencia tras reinicio.
- El inbox vendor tiene lifecycle y concurrencia (delivery, locks, cancelación, promoción y wake). La equivalencia no es un simple mapeo de `status` ni un `INSERT` a una tabla.
- Las APIs vendor de Forms y Permissions liquidan interacciones junto con el ciclo de vida de la sesión. Las filas legacy deben pasar por validación y settlement; estados históricos desconocidos quedan archivados.
- `session_meta` es un almacén genérico de pares clave/valor. Solo claves cuyo significado, tipo, límites y efecto estén demostrados pueden migrarse a campos vendor; el resto no se activa.
- El API legacy de sesión puede crear sesiones sin ubicación histórica. El API vendor exige resolver una ubicación por petición y controla el alcance de la operación. Las sesiones sin ubicación verificable siguen en archivo hasta que exista una política explícita.
- Esta pasada es auditoría estática de contratos y código; no se ejecutaron builds, tests ni workflows. No demuestra todavía paridad de cliente ni autoriza retirar el servidor antiguo.


#### Preflight ampliado de datos auxiliares

`inspect_legacy_sessions` ahora informa también, sin exponer payloads ni valores sensibles:

- filas huérfanas de inbox, forms, permission requests, instructions y environment cuyo `session_id` no existe;
- payloads JSON malformados en inbox/forms/permissions;
- valores JSON malformados en `session_environment`.

Estos contadores son diagnósticos, no una política de reparación. Las filas huérfanas o malformadas no se descartan ni se corrigen automáticamente: permanecen en la fuente y deben quedar en el archivo de recuperación o bloquear la migración semántica correspondiente. La prueba de inspección incorpora fixtures huérfanos y JSON inválido, además de verificar que el origen no cambia. Sigue sin ejecutarse hasta la validación consolidada autorizada.


### B0.5.2 — Ambigüedad de claves de metadata e instrucciones

El preflight de sesiones también cuenta las filas adicionales que repiten la misma pareja `(session_id, key)` en `session_meta` y `session_instructions`. Estas tablas legacy no garantizan por sí mismas que exista una única entrada efectiva por clave; seleccionar una fila arbitrariamente durante la migración podría cambiar el directorio histórico, las instrucciones o su precedencia.

- `duplicate_metadata_entries` cuenta las filas que exceden la primera dentro de cada pareja repetida.
- `duplicate_instruction_entries` aplica el mismo criterio a las instrucciones.
- El informe no devuelve valores, paths ni contenido sensible.
- Los duplicados no se resuelven por timestamp ni por orden de lectura: su semántica y precedencia deben determinarse antes de activar la migración.
- La prueba de inspección incorpora claves repetidas en ambos almacenes y verifica los contadores.

Esto es un diagnóstico de ambigüedad, no una política de reparación. El importador semántico de sesiones sigue bloqueado hasta resolver ubicación histórica, representación honesta de mensajes y persistencia de estado auxiliar mediante los contratos vendor.


### B0.5.3 — Corrección de equivalencias y semántica real del estado auxiliar

La lectura directa de \`aflyx-core\`, \`aflyx-storage\`, \`aflyx-backend\` y el store legacy obliga a corregir una conclusión preliminar: el vendor **sí persiste el cwd de cada sesión**. \`Database::session_cwd\` y \`session_cwd_set\` leen/escriben la clave cwd dentro de \`session_v2.metadata\`, preservando el resto de metadata. El cwd se gestiona además como \`Environment.Place\` (incluida la posibilidad de una máquina remota); no es un simple string intercambiable con cualquier path antiguo.

| Estado legacy | Evidencia del store antiguo | Equivalente vendor comprobado | Decisión de migración |
|---|---|---|---|
| \`session_meta\` | K/V arbitrario con upsert por \`(session_id,key)\`; la API antigua serializa los valores JSON | \`session_v2\` tipado: \`location\`, \`metadata\`, \`permissions\`, \`agent\`, \`model\`; mutaciones mediante \`Sessions\`/eventos | Solo mapear claves reconocidas y con tipo/semántica compatible. Mantener el resto en archivo legacy. No promover cwd metadata arbitraria sin resolver \`LocationRef\`, proyecto y máquina. |
| \`session_environment\` | JSON completo persistido por sesión; lectura defectuosa/inválida cae a \`{}\` | \`App.environments: HashMap<session, HashMap<String,String>>\`; \`Engine::set_environment\` hace reemplazo completo en memoria | Gap real de durabilidad. Diseñar persistencia vendor con validación y política de secretos antes de importar; no convertir valores JSON arbitrarios en variables de proceso sin revisión. |
| \`session_instructions\` | K/V persistente por sesión, upsert/remove por clave | \`aflyx-backend::sessions::instruction_list/put/remove\` y almacenamiento vendor; separado de \`instruction_state\` | Hay destino persistente. Adaptar el contrato y sus límites de tamaño; conservar claves/valores y borrados de forma explícita. |
| \`instruction_state\` vendor | No tiene equivalente directo en la tabla legacy | Epochs, \`SessionEvent::InstructionsUpdated\`, blobs por hash y proyección durable | Es estado interno vendor; no sobrescribirlo con \`session_instructions\`. Se reconstruye/actualiza desde fuentes reales del runtime. |
| \`session_inbox\` | ID, status libre, payload JSON; cancel/update mutan o borran filas directamente | Inbox durable con tipo, delivery (\`steer\`/\`queue\`), secuencia, locks, promoción, blobs y eventos de entrega/cancelación | Traducir solo estados conocidos y payloads válidos; no insertar filas a mano ni equiparar delete legacy con cancelación vendor. Los casos sin tipo/delivery verificable quedan archivados. |
| \`session_forms\` | ID, status, payload JSON y timestamp durables; reply/cancel mutan estado en SQLite | \`App.forms\` es un registro en memoria con validación tipada, watch channels, eventos y settlement | No existe restauración durable equivalente para forms pendientes. Archivar todo el historial; solo recrear una interacción si un flujo explícito la solicita de nuevo. |
| \`session_permissions\` | Solicitudes y decisiones se guardan como filas durables por sesión | Requests pending/resolvers en memoria; reglas guardadas \`Always\` en tabla vendor \`permission\` a nivel de proyecto | Archivar solicitudes/respuestas históricas. No convertir respuestas allow en grants. Una petición pendiente exige nueva evaluación de política y autorización. |

**Implicaciones de seguridad y consistencia:**
- Las variables de entorno pueden contener secretos. Un importador no debe mostrarlas en el reporte, logs, errores ni memoria, y no debe exponerlas como variables del proceso sin allowlist y decisión explícita.
- Los permisos antiguos mezclan la evidencia de una solicitud con su resultado. Una respuesta histórica no es una política vigente ni prueba de que el recurso siga autorizado.
- Los formularios y permisos pendientes vendor son interacciones vivas, no registros de auditoría durable. Reproducirlos después de reiniciar puede duplicar solicitudes o resolver una interacción sin propietario.
- Los eventos \`instruction_state\` son una línea temporal de instrucciones observadas por el runtime. Las entradas key/value legacy son otra función; fusionarlas causaría contaminación de contexto.
- El esquema legacy declara claves primarias en \`(session_id,key)\` para metadata/instructions; los contadores de duplicados añadidos al preflight detectan archivos degradados o esquemas históricos que no respeten esas restricciones, no duplicados normales del esquema actual.

Esta pasada corrige la documentación anterior y deja claro qué es paridad real, qué es un gap y qué debe permanecer como archivo de recuperación. Todavía no se implementa una migración activa de forms, permissions ni variables de entorno: no hay contratos de restauración seguros equivalentes para esos datos.

### B0.6 — Auditoría comparativa de automatizaciones y scheduling

Esta auditoría distingue tres sistemas que el código antiguo llamaba de forma parcialmente solapada. No deben migrarse a una única tabla sin conservar sus contratos:

1. **AutomationEngine antiguo** (crates/aflyx/src/automation.rs + Store::automations): ejecuta un único programa allowlisted con argv y working_dir, cada interval_seconds, first_run_at, disable_on_failure; requiere aprobación. Registra automation_runs con exit code/stdout/stderr, usa un único runtime_lock global y un timeout global. Es un scheduler de procesos periódicos, no un motor de agentes.
2. **local_workflows antiguo** (local_automation.rs + tablas local_workflows/local_workflow_runs): secuencia de acciones Process, WriteFile, CopyFile, TermuxApi, Delay y triggers manual/startup/interval/file-changed/cron. Tiene validación de workspace, allowlist de ejecutables/Termux API, límites de acciones, runtime, argv, payload, salida y proceso hijo. Mantiene trigger_state para fingerprints de archivos y un runtime lock. Su ejecución es una secuencia lineal, no DAG.
3. **Automation vendor** (aflyx_core::automation + aflyx_backend::automations): servicio AflyxCode portado, persistido en la DB vendor y ejecutado por un loop con lease por base de datos. Tiene scope de proyecto/directorio y sesión opcional; triggers de tiempo at/every/cron y watches de eventos MCP; acciones prompt/code/shell; estado de código entre ejecuciones, expiración, run count/failures/outcome/output, cursor de eventos, pausa/reanudación/run-now/borrado. Los prompts pasan por Session API como delivery steer, admission, hooks y wake. La creación pasa por permission::unattended; configuración automations:false se aplica por location y también a plugins.
4. **Workflow engine Aflyx propio** (aflyx-orchestration): es distinto de los tres anteriores. Modela workflows con nodos/edges, DAG, revisiones, runs/nodes, checkpoints, aprobaciones, webhooks y eventos. Ya está montado sobre App y DB vendor mediante aflyx-server::orchestration. No debe degradarse al formato de Automation vendor ni a una lista lineal de acciones.

#### Matriz de capacidades

| Capacidad | AutomationEngine antiguo | local_workflows antiguo | Automation vendor | Aflyx Workflow Engine |
|---|---|---|---|---|
| Disparo manual | run_by_id | Sí | run_now para timer activo; eventos no | Sí, run API |
| Intervalo / fecha / cron | Intervalo | Intervalo / cron | at / every / cron + timezone | Trigger validado por spec y scheduler propio |
| Inicio de proceso | Un ejecutable + argv | Acción Process | Acción shell | Nodos/acciones según registry |
| Prompt/agente | No | No | Acción prompt vía Session API | Nodos de agente/workflow |
| Código persistente | No | No | Acción code con state | Estado/checkpoint del workflow |
| Evento MCP | No | No | Watch event con cursor y posición | Eventos/webhooks propios |
| Cambio de archivo | No | Fingerprint + polling | No equivalente directo demostrado | No asumir equivalencia |
| Escritura/copia de archivos | No | Sí | No como acciones primitivas demostradas | Depende de nodos/herramientas |
| Termux API | No | Sí, allowlist específica | No; no es una abstracción portable del vendor | Puede integrarse como plugin/tool con permisos |
| Aprobación | Flag aprobado | Aprobación + enable | Permiso vendor y policy de location | Approval records/checkpoints persistentes |
| Historial | exit/stdout/stderr | JSON de resultados | Contadores, último outcome/output y eventos de sesión | Runs, node runs, checkpoints, approvals |
| Reintento / recuperación | Siguiente intervalo; desactivar opcionalmente | Estado de run y lock recovery | Scheduler retry/cursor/event position | Retry explícito, cancel, checkpoint/compensación según nodo |
| Concurrencia | Global lock único | Runtime lock global | Lease por DB y control por automation/location | Locks/checkpoints del motor Aflyx |

#### Contratos de persistencia y semántica

- automations antiguo guarda JSON de AutomationSpec y estado aprobado/activo/next_run_at; automation_runs guarda resultado de proceso. El scheduler antiguo solo toma un trabajo debido por consulta y bloquea todo el runtime mediante runtime_lock. No ofrece aislamiento por automation ni por proyecto.
- local_workflows guarda JSON de spec, aprobación, enable, next_run_at, trigger_state; local_workflow_runs conserva resultado JSON. La huella de archivo se calcula fuera de la transacción y el cambio se confirma bajo transacción inmediata. El runtime lock evita ejecuciones simultáneas globales; al reiniciar recupera owners y reprograma intervalos interrumpidos.
- Vendor Automation conserva definición y estado en tablas propias (automation, historial/relaciones de ejecución, estado de acción y posición de eventos). Su Row incluye project_id, session_id, directory, trigger, tz, action, status, next_due_at, expires_at, run_count, failures, last_run_at, last_message_id, last_outcome, last_output, retry_at, state, event_position y timestamps. Esto es más rico que automations antiguo, pero no representa directamente el workflow Aflyx de DAG.
- El motor Aflyx Workflow ya tiene persistencia separada para workflow, revisiones, runs, node runs, checkpoints, approvals, webhooks y eventos. Mantenerlo como dominio Aflyx integrado en runtime vendor, no como un segundo servidor ni una segunda base de datos.

#### Hallazgos de seguridad que impiden copiar acciones sin rediseño

1. **Shell vs argv:** el sistema antiguo de procesos usa Command::new(program).args(args) y prohíbe intérpretes shell explícitos; el vendor Automation shell tiene contrato propio y pasa por las políticas/capacidades vendor. No traducir automáticamente una acción Process a una cadena shell, ni concatenar argv en un comando.
2. **Entorno heredado:** el proceso antiguo hace env_clear() pero vuelve a inyectar una allowlist de variables (PATH, HOME, TMPDIR, PREFIX, locale y variables Android). Es una política explícita y limitada; no heredar el entorno completo ni importar session_environment sin un vault/allowlist y redacción de logs.
3. **Paths:** las acciones antiguas de archivo/ejecución verifican canonicalización dentro de workspace_root y rechazan escapes/symlinks en casos concretos. La nueva ruta debe usar el sandbox/capability FS del runtime y revalidar en ejecución para evitar TOCTOU; una validación de creación no basta.
4. **Termux API:** es una extensión específica de Android/Termux, no debe convertirse en requisito del motor universal ni fingirse disponible en Linux. Conservarla como integración opcional de plataforma con permisos explícitos.
5. **Autorización:** approved=1 legacy solo refleja una decisión histórica. No equivale a una concesión actual de permisos vendor ni autoriza acciones nuevas más amplias. Revalidar cada definición bajo la política actual.
6. **Reintentos y efectos:** reejecutar WriteFile, CopyFile, shell o llamadas externas puede no ser idempotente. No reintentar ciegamente; registrar idempotency key, checkpoint y clasificación reversible/compensable/irreversible cuando el contrato lo permita.
7. **Eventos:** el watch MCP vendor tiene cursor/posición y estado de suscripción. Un trigger file_changed legacy no puede convertirse en watch MCP; requiere adaptador de filesystem separado o conservarse como capacidad Aflyx.
8. **Salida e historial:** legacy guarda stdout/stderr completos con límites distintos por acción; vendor Automation conserva output/outcome y enlaza prompts con sesiones/eventos. Definir retención, redacción de secretos, límites de tamaño y blobs antes de importar historial.

#### Decisión de integración

- **Reutilizar Automation vendor** para timers, cron, prompts de agente, code/shell vendor, expiración, watches de eventos MCP, sesión, permisos, loop/lease y control por location.
- **Conservar Aflyx Workflow Engine** para DAG, nodos, dependencias, revisiones, checkpoints, aprobaciones, webhooks, compensaciones y orquestación de tareas. Puede invocar Automation vendor como una acción/adaptador, pero no delegar su autoridad de estado al scheduler de Automation.
- **Portar AutomationEngine antiguo** como adaptador de compatibilidad hacia Automation vendor cuando el contrato se pueda representar sin pérdida. Si el caller espera un proceso único con stdout/stderr/exit code, usar una acción shell solo después de comprobar el wire contract, las reglas de argv y el modelo de salida; si no, mantener endpoint adaptador que preserve la respuesta.
- **Portar local_workflows** parcialmente: manual/startup/interval/cron y acciones representables pueden mapearse a Automation o al Workflow Engine según su semántica; file-change polling y Termux API necesitan adaptadores Aflyx explícitos. Las acciones lineales con múltiples pasos no se deben aplanar a automatizaciones independientes porque se perderían orden, stop-on-failure y resultado compuesto.
- **Migrar definiciones inactivas/pendientes en estado deshabilitado** hasta validar su spec, permisos y trigger. No autoaprobar ni autoactivar durante importación.
- **Importar historial como archivo/audit** preservando IDs, tiempos, salida limitada y referencias; no fabricar ejecuciones vendor ni reinyectar prompts antiguos. Runs en curso al snapshot se archivan como interrupted/unknown salvo evidencia de lease/estado verificable.
- **No retirar todavía** AutomationEngine, local_automation, tablas antiguas ni rutas legacy. Primero se necesita un mapa de consumidores y wire contract de todos los endpoints/CLI, luego adaptadores con paridad y tests en la fase de validación autorizada.

#### Pendientes de investigación antes de implementación

- Trazar todos los call sites de AutomationEngine::{create,approve,run_by_id,run_due} y local_automation::{execute,WorkflowSpec}; identificar loops, rutas HTTP, CLI y configuración que los activan.
- Comparar el schema OpenAPI generado para Automation vendor con payloads legacy y documentar incompatibilidades de JSON, tiempo (segundos vs milisegundos), timezone, status y output.
- Leer el loop completo de Automation vendor (lease, polling, retries, expiry, cancellation, crash recovery) y el ciclo de ejecución/compensación del Workflow Engine.
- Verificar las políticas reales aplicadas a shell/code, no inferirlas del nombre del método; confirmar sandbox y capacidades en cada plataforma.
- Diseñar importadores de solo lectura y reportes de compatibilidad antes de activar cualquier migración.

### B0.6.1 — Call graph, lifecycle y riesgo de doble scheduling

La inspección de call sites confirma que los dos schedulers legacy no son módulos muertos ni simples wrappers:

- En crates/aflyx/src/server.rs, serve() crea AutomationEngine y arranca dos loops Tokio independientes: uno llama run_due_local_workflows() con tick_seconds.max(2), que hace polling de file_changed y claim_due_local_workflows; el otro llama AutomationEngine::run_due() con tick_seconds. Ambos comparten el Store legacy y su runtime_lock global, pero tienen rutas de ejecución y tablas distintas.
- Las rutas /v1/local/workflows permiten listar, crear, validar, consultar runs, aprobar, deshabilitar y ejecutar; el endpoint de ejecución manual usa workflow_slots y runtime_lock. Las rutas /v1/automations solo crean y aprueban procesos periódicos; run_by_id existe en el engine, pero no se encontró en ese router.
- AutomationEngine::run_due consulta trabajos debidos y ejecuta run_one; run_one valida otra vez, obtiene working_dir canónico, toma el runtime lock, ejecuta el proceso con env_clear + allowlist de entorno, limita runtime/stdout/stderr, termina el grupo de procesos al expirar y persiste exit/output/error/next_run.
- local_workflows scheduled polling procesa hasta una página limitada de triggers file_changed, reclama trabajos debidos en SQLite y ejecuta las acciones secuenciales. Las rutas manuales y programadas usan workflow_slots + runtime lock. Startup workflows se arman durante serve(); los runs interrumpidos se recuperan al iniciar.
- El runtime vendor, por separado, llama aflyx_backend::automations::start() al conectar el Engine; esto conecta Prompter y spawnea Automations::run(). Su loop elige un líder mediante KV automation:leader (TTL 60 s, heartbeat aproximado TTL/3), reclama liderazgo por ejecución, ejecuta timers y mantiene cursor de eventos MCP. No depende del scheduler legacy.

**Riesgo de arquitectura:** mientras la ruta legacy server siga iniciándose junto al runtime vendor, pueden existir tres loops de scheduling independientes (dos legacy + uno vendor) si ambos servidores/runtimes se levantan en el mismo producto. No deben coexistir como autoridades de ejecución cuando AflyxCode termine la unificación. Compartir SQLite no evita duplicidad: las tablas, locks y semánticas son distintas. El gate B0 debe comprobar qué entrypoint arranca cada loop y garantizar que el producto solo arranque los schedulers que corresponden al runtime único.

**Importante:** no se debe apagar simplemente los loops legacy antes de portar los triggers file_changed, startup y las acciones Termux/FS que no cubre Automation vendor. Tampoco se debe arrancar el loop vendor dos veces: el lease de DB limita líderes entre procesos, pero dentro del mismo proceso hay lifecycle, watches y tareas que deben tener un único owner.

#### Orden técnico recomendado

1. Crear un inventario de entrypoints y de todos los call sites de los dos engines legacy, incluyendo CLI, rutas y configuración.
2. Congelar el contrato wire legacy (request/response, estados, códigos HTTP, import/export YAML, historial y comportamiento de aprobación).
3. Clasificar cada definición: Automation vendor representable, Aflyx DAG workflow, trigger file watcher, acción Termux/platform, o definición inválida/archivable.
4. Implementar adaptadores sobre Engine/App/Database vendor; ejecutar procesos y tools mediante capacidades/policies vendor, nunca mediante un segundo server o un segundo runtime.
5. Persistir estado de triggers Aflyx específicos (file fingerprint, startup armed state) en almacenamiento vendor con transacciones y leases; hacer que file watcher solo encole eventos y no ejecute acciones por su cuenta.
6. Importar definiciones como disabled/unapproved y el historial como archivo. La activación requiere revalidación y autorización actuales.
7. Actualizar CLI/TUI/API y verificar que no queda ningún caller de Store legacy, RuntimeLock legacy, AutomationEngine legacy ni loop local antes de retirar esos módulos/tablas.

No se ha hecho aún la retirada, adaptación ni migración de estas rutas. Este apartado documenta el grafo observado y el riesgo, no afirma paridad funcional.

### B0.6.2 — Consumidores reales, contratos HTTP/CLI/MCP y brechas de compatibilidad

#### Call sites y rutas observadas

| Superficie | Implementación actual observada | Consecuencia |
|---|---|---|
| aflyx legacy HTTP /v1/local/workflows | server.rs local_workflow_* → Store legacy + local_automation::execute | Ejecuta el motor lineal antiguo directamente |
| aflyx legacy HTTP /v1/automations | create_automation / approve_automation → AutomationEngine | Proceso argv periódico; no usa Automation vendor |
| Compatibilidad AflyxCode /api/experimental/automation | GET y GET /list leen list_local_workflows; POST devuelve 400; POST /{id}/run llama AutomationEngine::run_by_id | Contrato internamente inconsistente: lista workflows, pero run busca jobs de AutomationEngine. No es paridad con Automation vendor |
| CLI legacy workflows/create/validate/approve/workflow-run/disable/runs | cli.rs usa ApiClient y rutas /v1/local/workflows/* | Los comandos dependen del wire contract legacy y hoy se dirigen al adaptador /v1 |
| Import/export YAML | workflows_io.rs serializa WorkflowSpec lineal antiguo | La importación debe validar cada acción y mantener importaciones pendientes/no aprobadas |
| MCP stdio | mcp::serve_stdio abre un Store::open(db) independiente; local_workflow_run ejecuta local_automation::execute directamente | Es un segundo entrypoint de ejecución que puede compartir archivo SQLite, pero no App, Engine, policy broker ni scheduler vendor |
| Skills | skill_layer::load_workflows lee YAML y parsea local_automation::WorkflowSpec | Las skills también son consumidor del formato antiguo; no basta con migrar HTTP/CLI |
| Runtime vendor | aflyx_backend::automations::start conecta el Prompter y arranca aflyx_core::automation::Automations::run | Es el scheduler vendor independiente y debe tener un único owner en el proceso |

El aflyx-server::orchestration ya expone adaptadores /v1/local/workflows sobre aflyx-orchestration::workflows, y convierte timestamps del dominio vendor (milisegundos) a segundos en la respuesta legacy. legacy_create_workflow parsea el body como aflyx_orchestration::spec::WorkflowSpec y crea el registro no aprobado. Esto es una migración de ruta y almacenamiento, no prueba de paridad de ejecución de todas las acciones ni migración de las definiciones de la DB antigua.

#### Diferencias del formato WorkflowSpec

El formato viejo aflyx::local_automation::WorkflowSpec y el formato aflyx-orchestration::spec::WorkflowSpec comparten los campos principales name, trigger, actions, max_runtime_seconds, enabled, y variantes de trigger/action con nombres compatibles. El formato nuevo amplía el contrato con graph, vars y secrets, y nuevas acciones (Tool, MoveFile, DeleteFile, Glob, Template, Git, HttpRequest, AgentPrompt, Lsp, Memory*, Task*, Transform, Notify, SubWorkflow y Codemode).

Pero la compatibilidad de serde no basta:
- El validador antiguo aplica allowed_executables y allowed_termux_commands de configuración; el validador de aflyx-orchestration::spec hace validaciones estructurales y de seguridad estática, pero no recibe esas allowlists. La ruta legacy_create_workflow observada llama al parser nuevo sin aplicar RuntimePolicy antiguo. Antes de activar ejecución, debe existir una política runtime del Engine que autorice cada acción; no aceptar el allowlist histórico como sustituto ni dar por segura la ausencia de esa comprobación.
- El nuevo Action::TermuxApi valida sintaxis y límites, pero el esquema por sí solo no demuestra que haya un executor de Termux ni una allowlist por comando. Mantenerlo bloqueado hasta verificar el dispatcher y permisos reales.
- Process conserva program, args, cwd y timeout en el formato, pero no debe ejecutarse directamente por el parser ni saltarse las capacidades de proceso del Engine.
- El Trigger::FileChanged nuevo tiene polling/fingerprint persistido en aflyx-orchestration::workflows; es una ruta de migración potencial, no el mismo algoritmo del antiguo Store hasta comparar baseline, symlinks, TOCTOU, cambios durante ejecución, límites de lectura y recuperación.
- Startup, interval y cron tienen representación nueva. La activación y el cálculo de next_run_at del dominio nuevo usan milisegundos; el wire legacy expone segundos. Convertir en el borde una sola vez, con pruebas de overflow y timezone, sin mezclar unidades en DB.
- El trigger event de Automation vendor es un evento push MCP con cursor de servidor; el Trigger::Event del Workflow Engine Aflyx es un topic del bus interno. No son equivalentes.
- El trigger FileChanged de Workflow Engine Aflyx no es un watch MCP. El trigger Webhook requiere su token y ruta autenticada. No colapsar estos tres mecanismos.

#### Riesgos y restricciones del executor

No convertir AutomationEngine antiguo a Automation vendor shell automáticamente. El código de aflyx-core::automation::shell documenta y aplica un contrato deliberadamente diferente:
- El comando se autoriza al crear la automatización con reglas once; los runs no vuelven a pedir permiso.
- ShellInvocation.timeout se fija explícitamente a 0 (sin timeout).
- El scheduler avanza al lanzar el proceso, no al finalizarlo; una ejecución lenta puede solaparse con el siguiente slot/evento.
- El entorno de ejecución se toma de App.environments si hay mapa para la sesión; si no, hace fallback a std::env::vars() completo, más variables de terminal. Esto no es equivalente a env_clear() + allowlist de nueve variables del proceso antiguo.
- La espera del resultado detiene el proceso si se cancela al destruir el guard, pero no establece un deadline normal de ejecución.

El Automation vendor code sí tiene otro contrato: escaneo estático de herramientas/capacidades al crear, aprobación puntual, ejecución Code Mode con timeout de 30 s y salida máxima de 32 KiB; las herramientas ejecutadas usan reglas unattended estrechas y ciertas herramientas están prohibidas. Es útil para programas de automatización, pero no equivale a proceso argv, ni a secuencia lineal de acciones.

La acción prompt vendor usa Session API, target session/subagent, admission, delivery steer y wake. Su intervalo mínimo es 1 minuto; code exige 15 segundos mínimo. La Automation antigua acepta intervalos desde 5 segundos. El formato every del vendor no puede representar sin pérdida todos los intervalos antiguos de 5–59 s.

#### Contrato de tiempos y salidas

- Legacy AutomationEngine y local workflows usan Unix seconds en columnas/JSON legacy (created_at, started_at, next_run_at, first_run_at).
- Aflyx Workflow Engine y vendor Automation usan epoch milliseconds internamente/para sus objetos info; el adaptador /v1/local/workflows convierte a seconds. Mantener explícita esta conversión en un solo límite.
- Legacy process Automation guarda exit_code, stdout y stderr separados. Legacy local workflow guarda resultados por acción (kind, success, exit_code, stdout, stderr, elapsed_ms) y stop-on-first-failure. Vendor Automation shell guarda un last_output acotado y last_outcome, y se solapa por diseño; vendor code guarda estado, output limitado y handoff a sesión. No convertir estas salidas en un único campo sin una capa de compatibilidad.
- El adaptador de Workflow Engine cambia timestamps a segundos en respuestas legacy; los IDs de workflow nuevos los genera el dominio Aflyx, por lo que la importación histórica debe mantener un mapa old_id→new_id y nunca fingir que un ID fue preservado si no lo fue.

#### Gaps funcionales que deben resolverse antes de retirar legacy

1. Unificar mcp::serve_stdio: convertirlo en transporte/adaptador del runtime compartido o limitarlo a un MCP read-only; nunca permitir que abra un Store independiente y ejecute workflows con el scheduler viejo.
2. Portar los comandos CLI de workflows al runtime vendor manteniendo sus formatos de salida y errores, o que llamen a la API local unificada. ApiClient no debe ser un camino de ejecución alternativo.
3. Reemplazar AutomationEngine de /v1/automations con un adaptador a Automation vendor cuando haya mapeo seguro. El contrato de create/approve/run/status debe conservar el sentido de aprobación explícita; run_by_id no debe seguir apuntando a otra tabla.
4. Corregir la superficie compat /api/experimental/automation: hoy GET lista local workflows, POST responde 400 y /{id}/run llama al AutomationEngine viejo. No declarar esta operación compatible hasta que cada método opere sobre el mismo dominio y objeto.
5. Conservar import/export YAML, skills y workflows como consumidores de un DTO de compatibilidad versionado, convertido a aflyx-orchestration::spec::WorkflowSpec con validación adicional por política.
6. Comprobar la ejecución real de cada Action del Workflow Engine. La existencia de una variante en el enum/validador no prueba que exista un executor seguro para ella. En especial TermuxApi y Process quedan bloqueados hasta demostrar dispatcher, allowlist, timeout, cancellation, process group, env y path revalidation.
7. Evitar doble/triple ejecución: scheduler de Workflow Engine Aflyx, scheduler de Automation vendor y cualquier trigger adapter deben tener ownership/lifecycle explícito; los watchers solo encolan eventos, y un único dispatcher/lease reclama cada ejecución durable.

### B0.7 — Persistencia segura de session_environment

#### Estado verificado

- Legacy session_environment guarda un JSON completo por sesión (session_id, value, updated_at) y Store::session_env / set_session_env leen y reemplazan el mapa completo.
- Vendor App.environments es un HashMap<session_id, HashMap<String,String>> protegido por Mutex en memoria. No hay tabla equivalente de persistencia identificada en el runtime actual.
- Automation shell consulta este mapa, pero si no existe la sesión en memoria hereda todo std::env::vars(). Persistir el mapa sin definir la semántica de fallback podría cambiar el comportamiento o ampliar exposición de secretos.
- El cwd sí tiene persistencia separada en session_v2.metadata ($aflyx_experimental_cwd); no introducir cwd dentro del nuevo contrato de variables de entorno.

#### Diseño requerido (no implementado todavía)

1. Modelo tipado por variable, no blob JSON sin clasificación: session_id, key, clasificación (public, sensitive, secret_ref), valor o referencia al vault, fuente, timestamp y versión. Reemplazo completo debe ser transaccional y atómico.
2. Secretos fuera de SQLite en claro. Las variables secretas se guardan en el vault cifrado del producto y la DB solo conserva referencias opacas; no exponer valores en logs, errores, exportaciones, memoria ni outputs. La migración de legacy debe clasificar conservadoramente y poner los valores no clasificables en cuarentena cifrada o requerir revisión, no adivinar que son inocuos.
3. Allowlist de claves y precedencia explícita. No heredar automáticamente todo el proceso host. Definir variables de runtime permitidas y precedencia entre defaults de plataforma, entorno de sesión, configuración de location, hooks y overrides temporales. Las variables de host deben pasar por allowlist por provider/tool y nunca entrar a la sesión sin selección explícita.
4. Semántica de ausencia diferenciada. Distinguir mapa no configurado, mapa configurado vacío y sesión sin mapa; el fallback actual unwrap_or_else(std::env::vars) no debe permanecer implícito.
5. API común del runtime. Leer/escribir environment mediante App/servicio vendor y eventos/auditoría, no desde un segundo Store legacy. La escritura debe comprobar que la sesión existe, el caller tiene permiso, el tamaño total/por valor es acotado y las claves no son reservadas.
6. Snapshots de ejecución. Cada ejecución recibe un snapshot inmutable de variables ya resueltas; los cambios concurrentes solo aplican al siguiente run. Registrar solo nombres, fuente y hash no reversible para diagnóstico, nunca valores sensibles.
7. Migración no destructiva. Importar primero a staging/tabla temporal versionada, generar informe por sesión con cantidad de variables, claves inválidas, colisiones y valores clasificados; no activar automáticamente secretos desconocidos. Conservar el JSON original como archivo de recuperación cifrado y con retención limitada.
8. Pruebas de aceptación futuras. Reinicio de proceso; sesiones concurrentes; mapa vacío vs ausente; precedence; secret redaction; export/import; plugin hooks; Android sin variables Unix no disponibles; no fuga de env entre sesiones; fallback de shell controlado.

No se ha añadido todavía un servicio de persistencia ni se han migrado variables. Este diseño es un gate de seguridad para la implementación; no afirma que el gap esté resuelto.

### B0.6.3 — Corrección tras inspeccionar el scheduler y executor vendor

La inspección de aflyx-backend corrige dos conclusiones provisionales de B0.6/B0.6.2: el runtime vendor ya incluye scheduler de workflows y polling de cambios de archivo. No hay que implementar un watcher paralelo para recuperar esas funciones.

#### Scheduler nativo Aflyx integrado en el backend vendor

- aflyx-backend::workflow_scheduler::start se inicia desde aflyx_backend::start cuando el servidor se construye con el runner.
- El scheduler arma triggers startup una vez por proceso y ejecuta tick con intervalo configurable (AFLYX_WORKFLOW_SCHEDULER_MS, mínimo 25 ms).
- aflyx-orchestration::workflows::claim_due_workflows reclama en transacción los workflows aprobados/habilitados y soporta interval, cron, startup, file_changed, git y drop_folder.
- Los triggers file_changed, git y drop_folder guardan trigger_state con fingerprints; file_changed mantiene baseline, detecta cambios y programa el siguiente polling. La reclamación se hace en SQLite antes de ejecutar.
- workflow_scheduler::execute_claimed usa Engine::execute_workflow_native, persiste el run y publica los resultados por el dominio Aflyx.
- aflyx-backend::file_watch::FileWatch es otro servicio vendor basado en Bus para archivos observados por locations; no debe confundirse con el polling durable de triggers de workflows.

Decisión corregida: reutilizar el scheduler Aflyx que ya está integrado en aflyx-backend; no crear otro watcher ni scheduler. El trabajo pendiente es asegurar que las rutas legacy dejen de iniciar sus loops y que los triggers/datos antiguos se importen al mismo dominio aflyx-orchestration.

#### Executor nativo y límites de seguridad comprobados

- Engine::execute_workflow_native vuelve a cargar el workflow desde la base vendor y exige approved=true y enabled=true en el momento de ejecución.
- Crea/resuelve la sesión mediante App.sessions, resuelve el workspace canónico y crea Sandbox::for_workspace.
- Acciones WriteFile, CopyFile, Process y TermuxApi se convierten en invocaciones estructuradas; Process y TermuxApi pasan por Sandbox::wrap_program, que aplica SandboxConfig::allows_program/allowCommands y confina cwd/argumentos. No se convierte directamente el argv en una cadena shell construida por el caller.
- Las invocaciones se ejecutan mediante runner.execute_workflow_tool, por lo que pasan por el runner y el contrato de herramientas/permisos del vendor; el executor aplica deadline global, timeout por acción cuando está definido, cancelación, limpieza y límites de salida.
- TermuxApi no tiene todavía un executor Android independiente ni una allowlist semántica de comandos Termux: actualmente es un nombre de acción cuyo command pasa por el allowlist de programas del sandbox. Por tanto, no afirmar paridad completa con el validador/allowlist Termux antiguo; necesita política explícita de plataforma y comprobación de disponibilidad antes de activarse en Android.
- El flujo de grafo añade ejecución por nodos, checkpoints, cancelación, aprobaciones suspendidas, secretos resueltos por referencias y herramientas del runner.

#### Dos schedulers nativos, dos dominios, un único lifecycle

El backend arranca tanto aflyx_backend::automations::start (Automation vendor: timers, prompts/code/shell y eventos MCP) como aflyx_backend::workflow_scheduler::start (Workflow Aflyx: DAG/acciones, cron/startup/file/git/drop-folder). Esto no es duplicación accidental: son dominios distintos y usan sus respectivos contratos. La regla es un único owner por proceso y una sola base/App/Engine, no forzar ambos dominios a una tabla o scheduler común.

Los loops de aflyxd antiguo siguen siendo una tercera autoridad separada si se arranca ese daemon. No se deben arrancar en el producto AflyxCode final; el daemon/servidor antiguo solo se conserva durante compatibilidad y migración.

### B0.8 — Primer corte de migración de CLI hacia el runtime vendor

Se migraron alias de CLI que tenían correspondencia semántica directa con comandos ya existentes en aflyx-cli::commands::orchestration:

| Alias anterior | Comando vendor nuevo | Estado |
|---|---|---|
| workflows | workflow list | Redirigido |
| workflow-create FILE | workflow create FILE | Redirigido |
| workflow-validate FILE | workflow validate FILE | Redirigido |
| workflow-run ID / run-workflow ID | workflow run ID | Redirigido |
| disable ID | workflow disable ID | Redirigido |
| runs ID | workflow runs ID | Redirigido |
| approve ID | Sin redirección todavía | Semántica legacy aprueba y habilita; el CLI vendor separa aprobación y habilitación |
| workflows-export/import | Sin redirección todavía | Legacy usa YAML; el CLI vendor exporta/importa JSON |
| events | Sin redirección todavía | El contrato antiguo es un journal de eventos, no el comando vendor workflow emit |

Los alias migrados se traducen en aflyx_main antes de llamar a aflyx_cli::main_with_argv. De ese modo la CLI usa el cliente, conexión, autenticación, /api/workflow y backend vendor; deja de entrar a crates/aflyx/src/cli.rs para esos comandos. Se añadieron pruebas unitarias de traducción y de preservación de --config, pendientes de la validación consolidada autorizada.

Este es un corte parcial y reversible: los comandos que no tienen equivalencia wire/semántica exacta permanecen temporalmente en legacy. No se ha eliminado ningún módulo, endpoint ni tabla.


### B0.9 — Auditoría MCP: cliente vendor frente a servidor legacy

#### Evidencia de arquitectura

- `crates/aflyx-mcp` es el cliente MCP del port Rust: expone configuración, conexiones, transporte, OAuth, manager, pool, lifecycle, protocolo y tipos para conectarse a servidores MCP externos.
- `aflyx-core::App` posee un `McpPool` compartido entre Locations. El backend monta `client_mcp` y la API vendor expone operaciones de gestión/conexión MCP. Esta ruta es MCP **saliente**: AflyxCode actúa como cliente de servidores externos.
- El servidor MCP entrante legacy está en `crates/aflyx/src/mcp.rs`, implementado con `rmcp` y transporte STDIO. Expone workspace_list, workspace_read, local_workflows_list, skills_list, skill_read, plugins_list y local_workflow_run.
- El entrypoint legacy `crates/aflyx/src/main.rs` ejecuta `mcp::serve_stdio`; esa función abre `Store::open(&db)`, ejecuta recuperación de workflows antiguos y construye `AflyxMcp` con `RuntimePolicy` propia.
- El tool `local_workflow_run` lee `local_workflows`, reclama el run mediante `begin_local_workflow_run` y ejecuta `local_automation::execute`. Por tanto, crea una ruta paralela al Workflow Engine integrado: no consulta `aflyx_local_workflow`, no usa `Engine::execute_workflow_native`, no pasa por la aprobación/revalidación del Engine vendor ni comparte el scheduler/lease del backend.
- El CLI vendor `aflyx mcp` configura y administra servidores MCP externos mediante la API. No equivale al servidor MCP STDIO entrante de la implementación legacy.
- No se encontró en `aflyx-mcp` un servidor MCP entrante equivalente al adaptador legacy. Reutilizar ese crate como si ofreciera un servidor sería una conclusión incorrecta.

#### Decisión de integración

1. Mantener `aflyx-mcp` como cliente MCP saliente del vendor; no duplicar su manager, pool, OAuth, lifecycle ni transporte.
2. El servidor MCP entrante debe convertirse en un adaptador de transporte sobre el runtime común. Su composición debe recibir el mismo `App` y el mismo backend `Engine` de la instancia que sirve la API; no debe abrir un segundo `Store`, `Database`, `App`, runner o scheduler.
3. `workspace_list` y `workspace_read` deben delegar en servicios/filesystem vendor con validación de Location, permisos y sandbox, no conservar una política de paths independiente como autoridad.
4. `local_workflows_list` debe consultar `aflyx_orchestration::workflows::list_workflows` y presentar el estado de aprobación/habilitación del dominio canónico.
5. `local_workflow_run` debe invocar el mismo dispatcher/lease y `Engine::execute_workflow_native` usado por el scheduler/API. Debe volver a verificar aprobación, habilitación, directorio y permisos en el momento de ejecutar. No se debe llamar a `local_automation::execute` ni crear un run legacy.
6. Skills y plugins deben usar discovery/host vendor y respetar los permisos y el lifecycle de plugins. La lectura de instrucciones debe marcar el contenido como no confiable y no permitir que altere la política.
7. El transporte STDIO debe tener cierre ordenado, límites de entrada/salida, cancelación, errores MCP tipados y logs sin secretos. Si se ofrece un transporte remoto en el futuro, debe permanecer deshabilitado por defecto y protegido por la autenticación/autorización del servidor.

#### Estado real y bloqueo de aceptación

La auditoría está completada, pero la migración del servidor MCP **no está implementada**. No se cambia el comando legacy ni se elimina el tool `local_workflow_run` todavía, porque hacerlo sin un adaptador sobre el mismo Engine perdería funcionalidad o mantendría una segunda autoridad. Tampoco se debe afirmar que B0 está terminado.

Para cerrar esta parte hace falta implementar y cablear el adaptador entrante en la composición de `aflyx-runtime`/`aflyx-backend`, exponer el ciclo de vida STDIO de forma compatible con la instancia runtime y migrar cada tool con su contrato y autorización. Después se podrán retirar `mcp.rs`, `local_automation::execute` y el acceso MCP a las tablas legacy cuando no tengan otros consumidores.

No se ejecutaron builds, tests, benchmarks, CI ni workflows durante esta auditoría.


### B0.10 — Auditoría de autoridad de seguridad

#### Hallazgos comprobados

- La política HTTP legacy de `crates/aflyx/src/policy.rs` se describe a sí misma como un bearer token local de usuario único; `AFLYX_API_SCOPES` es un gate grueso de capacidades, no RBAC multiusuario. Sus scopes por defecto incluyen `tools:run`, y el comodín `*` expande los scopes conocidos. No debe convertirse en la autoridad final de seguridad.
- El servidor vendor `aflyx-server::auth::Auth` autentica con Basic y tokens de sesión firmados, además de mecanismos separados de pairing/tickets. Es autenticación de acceso al servidor; por sí sola no concede permisos de herramienta ni representa Zero Trust completo.
- `aflyx-core::permission` evalúa reglas por acción/recurso, combina reglas del agente y sesión, aplica decisiones guardadas de proyecto y por defecto produce `Ask` cuando no hay regla aplicable. Las reglas explícitas de agente pueden permitir o denegar; un agente inexistente recibe deny-all.
- Las aprobaciones `Always` guardadas por el sistema vendor pertenecen al dominio de permisos por proyecto. No se deben importar decisiones históricas legacy como grants permanentes sin revisión y correspondencia exacta de acción/recurso.
- `aflyx-sandbox` proporciona confinamiento de workspace, scratch por ejecución, entorno mínimo y backends de aislamiento detectados. La disponibilidad real de bubblewrap/Landlock/seccomp varía por plataforma; el nombre del backend o una detección de capacidades no prueba que cada proceso esté aislado en todos los targets.
- `aflyx-server::security` expone política de sandbox, integridad, capacidades detectadas y auditoría; esto no sustituye la autorización efectiva que debe ocurrir en cada operación.

#### Decisión de autoridad

1. Autenticación de servidor: `aflyx-server::auth` y los mecanismos de pairing/tickets vendor.
2. Autorización de acciones: `aflyx-core::Permissions`, reglas de agente/sesión/proyecto y evaluación de políticas vendor.
3. Confinamiento: `aflyx-sandbox`, con detección de capacidades y fallo cerrado cuando una operación exige aislamiento no disponible.
4. Autorización de extensiones: host/lifecycle de plugins y revisión explícita de permisos; MCP, workflows y automatizaciones no pueden saltarse las capas anteriores.
5. Auditoría: decisiones, actor, recurso, resultado y procedencia sin registrar secretos ni contenido sensible innecesario.

Los scopes legacy pueden sobrevivir temporalmente como una capa de compatibilidad adicional, pero no pueden ampliar permisos vendor ni convertir un endpoint en una ejecución autorizada. Un token válido nunca equivale a permiso para cualquier herramienta, directorio o proceso.

#### Gaps que bloquean el cierre de B0

- Revisar endpoint por endpoint que la autenticación y autorización vendor se apliquen también a las rutas Aflyx añadidas al router, no solo a las rutas generadas por el vendor.
- Comprobar que los adaptadores MCP y workflow utilicen el mismo contexto de identidad, Location, permisos y sandbox que el backend.
- Unificar la política legacy bearer/scopes sin ampliar privilegios ni dejar rutas sin protección.
- Definir perfiles de aislamiento por capacidad real de Linux/Android; si una acción exige un backend ausente, denegarla en lugar de degradar silenciosamente.
- Añadir pruebas de autorización negativa, path traversal/symlinks, abuso de plugins/MCP, secretos en logs y operaciones concurrentes durante la validación consolidada autorizada.

Esta sección es auditoría de arquitectura y criterio de aceptación; no declara completada la integración Zero Trust ni reemplaza la revisión de cada handler.


### B0.11 — Contrato obligatorio de runtime único

El contrato normativo completo está en [B0_SINGLE_RUNTIME_ACCEPTANCE.md](B0_SINGLE_RUNTIME_ACCEPTANCE.md). Este documento fija el criterio de aceptación: `aflyx-runtime` es el único composition root; los frontends y protocolos son adaptadores o clientes, nunca runtimes alternativos. Los schedulers especializados pueden conservar dominios distintos, pero comparten App, Database, Engine, permisos, aprobaciones, ejecución y lifecycle. La migración MCP entrante debe recibir el Engine canónico o actuar como cliente autenticado del servidor local; no puede abrir Store ni ejecutar workflows legacy. El contrato también define las rutas prohibidas y el gate de retirada del código antiguo. Es una especificación de aceptación, no una declaración de implementación completada.


### B0.12 — Diseño de cableado MCP en la composición única

#### Seguimiento de entrypoints y composición

- El entrypoint `crates/aflyx/src/main.rs` define `Command::Mcp` y hoy llama a `mcp::serve_stdio(root, cfg.storage.database, cfg.automation)`. Ese camino pertenece al binario/daemon legacy `aflyxd`, no a la CLI vendor `aflyx`.
- El módulo `crates/aflyx/src/mcp.rs` importa explícitamente `crate::store::Store`, recibe un `Store` en `AflyxMcp` y abre otro con `Store::open(&db)` dentro de `serve_stdio`. También llama a `recover_interrupted_local_workflows`. Esto confirma que el problema es de composición, no solo del handler MCP.
- `aflyx-runtime::Runtime` contiene el `Arc<App>` y el runner canónico. `aflyx-runtime::serve` llama a `aflyx_backend::start` y devuelve el servidor HTTP y el `Arc<aflyx_backend::Engine>` construido sobre esa misma App/runner.
- `aflyx_backend::Engine` implementa `aflyx_server::NativeBackend`: expone la Database de `App`, ejecución de workflows mediante `execute_workflow_native`, reanudación, cancelación y publicación de eventos.
- El handler HTTP de ejecución ya define el flujo canónico: cargar workflow, comprobar aprobación y habilitación, resolver directorio/sesión, crear run en el dominio `aflyx-orchestration`, invocar `App.backend.execute_workflow`, persistir resultado y publicar eventos. MCP debe reutilizar ese servicio/dispatcher, no volver a implementar una secuencia diferente.

#### Criterio de integración vendor-first

El vendor es la implementación base y la autoridad final. El código Aflyx antiguo solo se conserva cuando:
- aporta una mejora demostrable a una capacidad vendor existente; esa mejora se integra dentro del subsistema vendor y reemplaza la ruta antigua;
- aporta una capacidad útil que el vendor no ofrece; se incorpora como extensión nativa, sin crear otra autoridad ni otra implementación paralela;
- no mejora, amplía ni aporta una capacidad necesaria; se elimina tras comprobar que no tiene consumidores que deban migrarse.

No se mantiene código por antigüedad, similitud o compatibilidad interna. No se conserva una implementación legacy como fallback permanente. La migración de datos y el wire-compat temporal solo existen mientras sean necesarios para una transición segura.

#### Migración MCP: implementación actual

- Añadido `aflyx-server::workflow_dispatch::dispatch_created_workflow_run`: servicio sin dependencia HTTP que centraliza eventos de inicio/fin, ejecución por `NativeBackend`, persistencia de terminales y handoff de aprobaciones pendientes.
- El handler HTTP de ejecución delega ahora en ese dispatcher; ya no mantiene una segunda secuencia de finalización.
- El servidor MCP STDIO entrante dejó de abrir `Store::open`, dejó de recuperar runs en las tablas legacy y dejó de llamar a `local_automation::execute`.
- MCP construye el mismo `Runtime` mediante `aflyx-runtime`, obtiene el backend a través del composition root y lista/ejecuta workflows sobre `aflyx-orchestration` y la base del runtime.
- El cierre del transporte MCP solicita el apagado del runtime propietario.

#### Gaps MCP aún abiertos

1. Workspace list/read todavía usan acceso directo al filesystem con confinamiento de ruta; deben migrarse a Location y permisos/servicios filesystem vendor antes de aceptar la migración como segura.
2. Skills y plugins MCP todavía usan descubrimiento filesystem legacy. Hay que contrastarlos con los catálogos/hosts vendor y conservar solo las mejoras que falten allí.
3. Falta revisar invocaciones concurrentes, cancelación, fallos al persistir resultados y la integración del ciclo de vida STDIO.
4. No se han ejecutado builds, tests, benchmarks, CI ni workflows. La validación consolidada sigue pendiente de completar B0 y recibir autorización expresa.

No declarar B0 ni MCP completos hasta cerrar esos gaps y la auditoría de todos los consumidores legacy.


## B0.12 — MCP sobre servicios de Location y catálogos vendor

La migración MCP de esta rama ya no abre el Store antiguo ni mantiene una segunda ejecución de workflows. El adaptador STDIO recibe el Engine canónico y ahora:

- Resuelve la raíz de trabajo mediante `Engine.locations.get`, por lo que usa el mismo ciclo de vida y la misma `Location` que el servidor.
- Lista directorios y lee archivos mediante `aflyx-backend::fs`; no ejecuta operaciones directas desde el adaptador MCP.
- `fs.list` aplica confinamiento léxico y canónico al igual que `fs.read`, rechazando traversal y symlinks que salgan de la raíz.
- Obtiene Skills del catálogo vendor `Engine::skills`, no del descubridor legacy de Skills.
- Expone operaciones de plugins calculadas por `aflyx_core::plugins::operations`; el adaptador no crea un catálogo paralelo de plugins.
- Valida la Location del workflow antes de crear el run y despacha por el servicio compartido con HTTP.

### Límites de seguridad todavía abiertos

El confinamiento de rutas no elimina por sí solo las carreras TOCTOU frente a procesos hostiles que cambien symlinks concurrentemente. Tampoco equivale a una decisión de permisos de sesión: MCP STDIO sigue siendo un adaptador local y necesita una auditoría explícita de su modelo de confianza/autorización antes de considerarse completo. No se debe presentar la lectura MCP como autorización granular por usuario.

### Gaps B0 que siguen pendientes

- Persistencia durable y protegida de `session_environment`; el mapa actual del vendor es en memoria. No persistir valores potencialmente secretos en claro como atajo.
- Migración semántica de sesiones/mensajes y estados auxiliares; el archivo SQLite conserva datos para recuperación, pero no sustituye la migración por dominio.
- Recuperar en el executor vendor las garantías de automatización legacy que aportan seguridad: entorno limpio/allowlist, límites de tiempo/salida, terminación de grupo de procesos, bloqueo durable y política de fallo. No conservar el executor legacy.
- Auditoría endpoint por endpoint de permisos, sandbox, credenciales, memoria, eventos, tareas, workflows y configuración.
- Inventario comparativo final de Skills/plugins y retirada de descubridores legacy que ya no aporten una capacidad diferenciada.

No se ejecutaron builds, tests, benchmarks ni workflows después de estos cambios.


## B0.13 — Persistencia y migración de session_environment

- `aflyx-backend::Engine::set_environment` persiste el mapa en el namespace `aflyx/session-environment/{session_id}` de la tabla KV vendor y actualiza la caché en memoria.
- `Engine::environment` recupera de SQLite cuando la caché aún no contiene la sesión; al eliminar una sesión se elimina también su entrada KV.
- La persistencia usa los permisos de archivo del Database vendor (archivo y sidecars restringidos al propietario). **No es cifrado criptográfico**: no se considera un vault cifrado ni satisface por sí sola el requisito final de secretos cifrados.
- `aflyx_runtime::import_legacy_data` es el punto explícito y no automático de migración, expuesto en CLI como `aflyx migrate legacy <database>`. Primero archiva el SQLite original sin modificarlo y luego ejecuta importadores idempotentes para tareas, workflows, memorias, journal de eventos y entornos de sesión. Los valores vendor existentes prevalecen; JSON inválido se informa y permanece recuperable en el origen/archivo.
- Las sesiones/mensajes y los estados auxiliares que no tienen equivalencia semántica demostrada siguen archivados; no se convierten artificialmente en mensajes ejecutables ni permisos permanentes.

El bloque de cifrado de secretos y la migración semántica restante de sesiones siguen siendo gates de aceptación.


## B0.14 — Endurecimiento de shell unattended vendor

Se integraron al executor vendor las garantías de seguridad verificables del executor legacy, sin conservar su ejecución paralela:

- Cuando una automatización shell no tiene un entorno explícito de sesión, hereda únicamente `PATH`, `HOME`, `TMPDIR`, `PREFIX`, `TERM`, `LANG`, `LC_ALL`, `ANDROID_ROOT`, `ANDROID_DATA` y `CI=1`; no hereda tokens, claves ni variables arbitrarias del proceso.
- Un entorno explícito de sesión sigue siendo una sustitución completa y se obtiene de la persistencia vendor.
- Cada ejecución shell unattended tiene un límite de 300 segundos. El ShellService vendor registra el timeout y termina el árbol de procesos.
- Se conserva el límite de salida vendor (configuración de líneas/bytes).
- Los comandos shell unattended se serializan dentro de una instancia de Automations. Tras esperar el lock, se vuelve a leer la fila y se omite la ejecución si fue pausada, eliminada, editada o ya avanzó.

Pendiente: un lock durable compartido por procesos para invocaciones manuales concurrentes. El scheduler vendor ya usa su lease de líder para las ejecuciones programadas; el lock nuevo serializa shell unattended dentro de una instancia, no es un lock global entre procesos.


## B0.15 — Auditoría exhaustiva de capacidades legacy

La matriz completa de módulos y decisiones vendor-first está en [B0_LEGACY_CAPABILITY_AUDIT.md](B0_LEGACY_CAPABILITY_AUDIT.md). Identifica explícitamente los gaps restantes: SCL runtime wiring, MCP OAuth/trust, hooks.json compatibility, external secret providers, agent pool/strategies, Rust Code Mode, API routes exclusivas, filesystem MCP TOCTOU y retirada de consumidores legacy. No se declara paridad por similitud de nombres.


## B0.16 — Secret providers externos

Se portaron Bitwarden CLI, 1Password CLI y secret-tool al resolver canónico `aflyx-orchestration::secrets`. Cada fuente usa argumentos fijos (sin shell), valida referencias, hereda solo variables necesarias, limita el proceso a 10 s y la salida a 64 KiB, no incluye stderr ni secretos en errores y mantiene caché en memoria de 30 s. La resolución se mueve a `spawn_blocking` para no bloquear workers async. No se persisten valores secretos; la redacción del workflow se aplica al resultado y a errores/salidas.


## B0.17 — Lectura MCP confinada sin carrera de symlink

`workspace_read` ahora usa `aflyx_backend::fs::read_confined_text`: resuelve dentro de la Location canónica, abre el archivo, comprueba que el handle y la ruta confinada siguen identificando el mismo objeto (dev/inode en Unix, volume/file index en Windows) y lee desde ese handle con límite de bytes. Se rechazan symlink escapes, traversal, NUL, archivos no regulares y contenido mayor al límite. La enumeración MCP también abre el directorio y enumera por descriptor estable en Unix; Windows comprueba identidad del handle antes y después. Queda pendiente autorización explícita por sesión/Location y verificación en dispositivo Android físico.


## B0.19 — Workflow YAML bundles en el dominio vendor

La importación/exportación YAML ya no usa el Store ni el executor legacy. `aflyx-orchestration::workflow_io` acepta bundles v1 lineales legacy y v2 con `WorkflowSpec` completo, valida todos los specs antes de crear registros, normaliza estado efectivo a disabled/unapproved, canoniza el workspace y deduplica por spec+directory. La exportación produce v2 con DAG, variables y referencias de secretos. Los endpoints `/api/workflow/export-yaml` e `/api/workflow/import-yaml` y los comandos `workflow export-yaml`/`import-yaml` usan el mismo dominio vendor; los aliases `workflows-export/import` mantienen la semántica YAML y el import por stdin.


## B0.20 — Auditoría interna profunda de seguridad y migración

La revisión de implementación de sesiones, credenciales, MCP, SCL y `ext_compat` se amplía en [B0_DEEP_INTERNAL_AUDIT.md](B0_DEEP_INTERNAL_AUDIT.md). Los hallazgos que requieren trabajo de código son: 

- `session_environment` y la tabla vendor de credenciales almacenan JSON sin cifrado de contenido; los permisos `0600` no son un vault.
- El MCP STDIO ejecutado como proceso independiente construye su propio Runtime; no comparte automáticamente el Engine del servidor HTTP. Debe ser in-process o cliente autenticado del servidor.
- Las herramientas MCP aún necesitan identidad/principal explícito y evaluación de Permission por herramienta, Location y sesión.
- La firma SCL con clave incluida en el propio paquete no acredita identidad del publicador; la confianza efectiva actual es el hash y los scopes aprobados por Location.
- El recorrido de hash SCL comprueba symlinks antes de volver a abrir rutas; debe migrarse a lectura desde handles con verificación de identidad para cerrar TOCTOU.
- `ext_compat` todavía valida bearer legacy y opera sobre `state.store`; requiere migración endpoint por endpoint a Engine/NativeBackend y permisos vendor.
- `tool_registrations` genera metadatos, pero aún no es una implementación de `Tool` conectada al Registry/Runner.
- La importación actual no migra semánticamente sesiones/mensajes, inbox, media, relaciones de fork ni estados auxiliares sin equivalencia demostrada.

Estos hallazgos no se resuelven con documentación ni con el archivo SQLite de recuperación. B0 permanece abierto; no se autoriza retirar legacy ni declarar paridad hasta completar las integraciones y sus pruebas de aceptación.
