# B0 — Unificación del runtime, estado y contratos

Estado: **en implementación; no apto para retirar rutas legacy**.

Base de trabajo: integration3 (49df9c3ffb1da3779f35036d6b69eba9cc43a226).
Rama de continuación: work/b0-runtime-unification-cont-2026-12-27. La rama PR original se conserva sin nuevas escrituras para evitar disparadores CI automáticos.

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
6. aflyx-storage::legacy_import conserva un snapshot atómico e idempotente de las tablas antiguas en aflyx_legacy_* y el SQL de esquema; el fichero de origen no se modifica.
7. aflyx-orchestration::legacy_import migra semánticamente tareas/dependencias, workflows/runs, memorias y eventos hacia los dominios vendor; el crate aflyx-storage conserva solo el snapshot bruto, sin apropiarse de reglas de dominio. Las importaciones son transaccionales e idempotentes por origen/dominio.
8. La memoria conserva IDs, scopes, contenido, fuente, confianza, expiración, supersesión, olvido y fechas (segundos → milisegundos); se reconstruyen embeddings fallback para memorias activas. La validación antigua exigía consentimiento explícito al escribir; el esquema viejo no guardaba una columna de consentimiento independiente.
9. El historial global de eventos se importa al aggregate vendor aflyx:global-events preservando ID, cursor/seq, tipo, payload bruto y timestamp original. No se decodifica como SessionEvent ni se proyecta en sesiones.
10. aflyx-runtime ofrece import_legacy_domains y la CLI expone aflyx migrate legacy <source>; la operación es explícita, offline y no se ejecuta al arrancar. La CLI informa los dominios pendientes.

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
- Mapear entidades por dominio con transacciones y preservación de IDs, relaciones, estados, eventos, tiempos y blobs. Tareas, workflows/runs, memorias y el journal global de eventos ya tienen importadores semánticos; automatizaciones, credenciales, configuración, seguridad, chat/sesiones y blobs siguen pendientes.
- Reconciliar eventos y sesiones legacy con el modelo vendor event-sourced; el journal global ya se conserva bajo aflyx:global-events, separado de los aggregates de sesión. Falta el adaptador de lectura/SSE y la emisión de eventos operativos actuales sobre el bus vendor; no se fabrican SessionEvent.
- Verificar migración por conteos, claves foráneas, hashes/bytes de blobs, relaciones y muestras de lectura.
- Mantener rollback hacia la base anterior hasta aceptación explícita.

### B0.3 — Configuración única

- Convertir crates/aflyx/src/config.rs a un adaptador de importación hacia aflyx-config y aflyx-schema.
- Definir precedencia tipada global/proyecto/sesión/agente.
- Migrar bind, workspace, providers, MCP, límites, workflows y allowlists sin elevar permisos.
- Rechazar claves desconocidas o valores ambiguos; no ignorar silenciosamente la configuración antigua.
- Preservar el archivo original y reportar claves migradas, transformadas, incompatibles o pendientes.

### B0.4 — Seguridad única

- Caveat actual de eventos: los adaptadores /v1/events usan la autenticación de proceso del servidor vendor y ya no consultan bearer/scopes del Store antiguo. La equivalencia granular de events:read todavía no está cerrada; no se declara paridad de scopes hasta integrar la política por identidad/recurso en B0.4.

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
| /v1/events, /v1/events/stream, /v1/event | /api/event, bus de App y SSE vendor | Histórico importado al aggregate global vendor; /v1/events y SSE ya leen ese journal, y publish_event persiste los eventos operativos antes de difundirlos por el bus. No son SessionEvent. |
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
- El antiguo /v1/memory ya tiene importador semántico hacia aflyx-orchestration::memory. Se preservan IDs, scope, fuente, confianza, expiración, supersesión, olvido y fechas; las filas fuera de los límites vendor abortan sin truncarse. El consentimiento antiguo era una validación de escritura, no un campo persistido; no se inventa una marca histórica.
- El journal global antiguo ya se importa a event/event_sequence bajo el aggregate aflyx:global-events, con cursor=rowid, ID, tipo, payload bruto y timestamp preservados. El journal global, el adaptador de lectura/replay/SSE y la persistencia de publish_event ya comparten event/event_sequence; queda cerrar la matriz de permisos de lectura/publicación y comprobar el comportamiento de reconexión. No se mezclan con eventos de sesión ni con sus proyecciones.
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



## B0.2 — Migración semántica de memoria y journal de eventos

- El importador semántico de tareas se movió desde aflyx-storage::legacy_import a aflyx-orchestration::legacy_import: la capa storage solo archiva el origen y orchestration gobierna estados, dependencias y reglas de dominio.
- Añadido import_legacy_memories en aflyx-orchestration::legacy_import. Valida todo el conjunto antes de insertar, rechaza límites incompatibles sin truncar y escribe en aflyx_memory/aflyx_memory_hash dentro de una transacción.
- Preserva IDs, scope/scope_id, kind, contenido, source, confidence, created_at, expires_at, superseded_by y forgotten_at. Convierte segundos a milisegundos y reconstruye embeddings hash-v1 solo para memorias activas.
- La tabla legacy no persistía user_consented; la API antigua exigía consentimiento explícito antes de save_memory. Se conserva source sin inventar una columna o evidencia que no existía.
- Añadido import_legacy_events: importa events a event/event_sequence con aggregate_id aflyx:global-events. El cursor legacy rowid se conserva como seq; id, kind, payload bruto y timestamp seconds/ms quedan preservados.
- Los eventos globales no se convierten en SessionEvent ni activan proyecciones de sesión. El backend persiste publish_event en el mismo event/event_sequence y lo difunde por App.bus; /v1/events y SSE son adaptadores con cursor global. Esto evita corromper el modelo event-sourced de sesiones.
- Añadido aflyx-runtime::import_legacy_domains y el comando explícito offline aflyx migrate legacy <source>. Primero archiva el origen y luego importa tareas, workflows, memorias y eventos; cada dominio tiene registro idempotente y transacción propia. Si una fase falla, se puede reintentar sin duplicar dominios ya confirmados.
- La operación no se ejecuta al construir Runtime ni al iniciar el servidor; el archivo origen permanece intacto.
- Pruebas unitarias de memoria y eventos escritas, no ejecutadas. No se han ejecutado builds, tests, CI ni workflows.
- Pendiente: automatizaciones, credenciales, configuración, seguridad, chat/sesiones, blobs, adaptadores /v1 y publicación/replay/SSE de eventos operativos en el bus vendor.


## B0.3 — Configuración global y migración del TOML antiguo

- Se añadió el namespace tipado aflyx dentro del Info vendor. No se crea un segundo parser de configuración en runtime: el mismo loader/normalizador de aflyx-config conserva tanto los campos vendor como la extensión Aflyx.
- La migración convierte providers a providers nativos (package/env/settings/models/cost), MCP a servidores local/remote nativos y allow_write/allow_shell a reglas vendor allow/ask. allowed_domains se traduce a reglas webfetch deny-by-default con excepciones exactas por host. La selección por prioridad conserva la semántica legacy: prioridad mayor gana; el proveedor seleccionado se convierte en model por defecto.
- La extensión conserva los ajustes de proceso que el esquema vendor no representa directamente: bind, api_token_env, database, workspace root, scheduler tick/allowlists/max runtime, daily budget, max_steps, allowed_domains, auto_commit y MCP allowed_tools.
- aflyx-runtime carga solo la extensión global; los archivos de proyecto no pueden cambiar bind, base de datos ni cwd del proceso. Los campos vendor nativos siguen el loader/prelación vendor por documento; los controles de proceso Aflyx son globales. Database path, loopback bind, password desde el nombre de variable de entorno y workspace cwd se aplican al construir/servir Runtime.
- El token antiguo se mantiene como variable de entorno, nunca se copia su valor al JSON. El servidor vendor acepta Bearer como compatibilidad junto a Basic/auth_token/session. El bind migrado sigue limitado a loopback.
- Añadido aflyx migrate legacy-config <source>. El parser rechaza claves desconocidas; valida rutas, token, precios, providers, MCP, dominios y allowlists; crea aflyx.jsonc con escritura atómica y permisos 0600; no sobrescribe aflyx.json/aflyx.jsonc existentes y no modifica el TOML original. El informe separa campos migrados, transformados y pendientes.
- La migración de configuración es explícita y separada de la migración de SQLite.
- Integración ya conectada: automation tick/max_runtime y allowlists de ejecutables (incluido shell dentro de Code Mode), tools.max_steps como límite global duro y allowed_domains en las reglas webfetch. Pendiente: enforcement de daily budget, auto_commit y MCP per-tool allowed_tools. Se preservan ya, pero la migración no afirma paridad hasta conectar esos controles.
- Pruebas de conversión, round-trip y carga global añadidas; no ejecutadas. No se han ejecutado builds, tests, CI ni workflows.


## Control de CI durante B0

- `.github/workflows/preflight.yml`: solo `workflow_dispatch`; sin trigger por push.
- `.github/workflows/verify.yml`: solo `workflow_dispatch` y `workflow_call`; es la única validación consolidada. Ejecuta formato/preflight, Clippy, matriz de tests, release build + CLI smoke y Termux ARM64/Bionic como workflow reutilizable.
- `.github/workflows/build.yml`: alias manual/reutilizable que delega en `verify.yml`; sin push ni pull_request.
- `.github/workflows/termux-tests.yml`: reusable/manual; sin schedule ni workflow_run. No cancela una ejecución QEMU en curso.
- `release.yml` conserva el trigger de tags `v*`; no participa en los cambios ordinarios.
- No se ejecutó ningún workflow, build ni test al editar estos archivos.
- Límite pendiente: el `master` protegido todavía conserva el build automático y el schedule diario de Termux. No se modificó `master` ni ninguna rama protegida. Esos triggers solo desaparecerán cuando la política manual llegue al default branch o se cambie la configuración de Actions con autorización.
- Las modificaciones están en la rama de continuación; no se adelantó todavía la cabeza del PR #4 para evitar provocar una ejecución automática durante B0.
