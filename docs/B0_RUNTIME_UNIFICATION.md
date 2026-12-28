# B0 — Unificación del runtime, estado y contratos

Estado: **en implementación; no apto para retirar rutas legacy**.

Base de trabajo: integration3 (49df9c3ffb1da3779f35036d6b69eba9cc43a226).
Rama: work/b0-runtime-unification-2026-12-27.

## Objetivo

Asegurar que CLI, TUI, servidor, agentes, herramientas y dominios AflyxCode usen una sola composición de aplicación: una base de datos canónica, un App, un runner, un backend y una autoridad de seguridad. Las APIs antiguas se mantienen temporalmente como adaptadores compatibles, no como runtimes paralelos.

## Decisión de arquitectura

- aflyx-runtime es el composition root: construye aflyx_storage::Database, aflyx_core::App y aflyx_core::runner::Engine; arranca el servidor por aflyx_backend::start; coordina el apagado de plugins y transporte de modelos.
- aflyx-cli consume aflyx-runtime; no debe volver a construir App, abrir su propia base de datos ni implementar un ciclo de vida paralelo.
- aflyx-backend::Engine sigue siendo el adaptador de dominio para aflyx-server::Backend y NativeBackend.
- aflyx-server es propietario del transporte HTTP, auth de protocolo, CORS, SSE, PTY y UI. Los dominios AflyxCode se montan como extensiones sobre el mismo Engine.
- aflyx-storage::Database es la autoridad de persistencia vendor. Las extensiones AflyxCode usan sus transacciones; no abren una segunda SQLite para la misma entidad.
- Los módulos antiguos solo pueden sobrevivir como adaptadores temporales y deben delegar en las autoridades anteriores.

## Implementación incorporada en esta rama

1. Nuevo crate aflyx-runtime.
2. Construcción de Runtime { app, runner } movida desde aflyx-cli/src/runtime.rs al nuevo composition root.
3. Inicio del servidor centralizado en aflyx_runtime::serve.
4. Apagado de plugins y transporte de modelos centralizado en aflyx_runtime::shutdown.
5. aflyx-cli delega build, serve y shutdown en aflyx-runtime.
6. aflyx-storage::legacy_import añade una importación atómica e idempotente que archiva las filas del SQLite antiguo en tablas aflyx_legacy_* y conserva el SQL de esquema de origen. El fichero de origen no se modifica ni se elimina.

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
