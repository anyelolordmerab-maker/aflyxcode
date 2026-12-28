# B0 — Auditoría interna profunda de sesiones, confianza, MCP y compatibilidad

Fecha: 2026-12-28  
Rama: `work/b0-runtime-unification-2026-12-27`  
PR: #4 — borrador, abierto, sin fusionar.

## Propósito y límites

Esta revisión profundiza en las fronteras de autoridad que pueden quedar ocultas detrás de una migración nominal: quién compone el runtime, quién identifica al actor, quién autoriza una acción, dónde viven los secretos, cómo se demuestra la identidad de un paquete y qué código sigue leyendo o escribiendo el Store legacy.

Es una auditoría estática de los archivos indicados. No demuestra compilación, ejecución, compatibilidad física Android ni seguridad efectiva en producción. No se ejecutaron builds, tests, benchmarks, CI ni workflows.

## Hallazgos críticos

### 1. `session_environment` es persistente, pero no es un vault

Evidencia:

- `crates/aflyx-storage/src/session.rs`: `session_environment_get/set/remove` serializa el mapa completo a JSON y lo guarda en `kv` bajo `aflyx/session-environment/{session_id}`.
- `crates/aflyx-storage/src/db.rs`: el archivo SQLite y sidecars Unix se restringen a modo propietario `0600`; no hay cifrado de contenido.
- `crates/aflyx-backend/src/sessions.rs`: al borrar sesión se elimina la clave KV y la caché `app.environments`.
- `crates/aflyx-runtime/src/lib.rs`: el importador legacy migra `session_environment`, pero no convierte valores a un formato cifrado.

Conclusión: el aislamiento por permisos del sistema de archivos reduce exposición casual, pero no protege copias de seguridad, archivos SQLite exfiltrados, snapshots, WAL ni lectura offline. No debe describirse como vault.

Además, el vendor `aflyx-ai::credentials::CredentialStore` almacena `CredentialValue` en la tabla credential como JSON; el repositorio no muestra un vault cifrado común que pueda reutilizarse sin diseñarlo. No debe afirmarse que el vendor ya resuelve cifrado de credenciales por el mero hecho de tener Credentials/Integrations.

Decisión requerida antes de implementar:
1. Definir un contrato de proveedor de claves, separado del Database.
2. Priorizar almacenes seguros nativos cuando estén disponibles (Android Keystore en Android; almacén seguro del sistema en escritorios compatibles).
3. Definir un mecanismo explícito de desbloqueo/recuperación para targets sin almacén seguro; no derivar una clave de un identificador público ni guardar la clave junto al ciphertext.
4. Usar AEAD con versión de formato, nonce único, identificación de clave y datos asociados que vinculen el ciphertext al usuario/instancia, sesión y nombre de variable.
5. Fallar cerrado al escribir o leer secretos cuando la clave no esté disponible; nunca degradar silenciosamente a texto claro.
6. Migrar de forma transaccional e idempotente: conservar el archivo original, cifrar cada entrada, marcar versión por registro y no borrar plaintext hasta confirmar lectura del ciphertext. Proporcionar recuperación y rotación.
7. Definir redacción en logs, exportación, crash reports, telemetría y workflows.

No se debe implementar un cifrado casero ni añadir una dependencia criptográfica sin revisar soporte Android/Bionic, mantenimiento, formatos, rotación y recuperación.

### 2. El MCP STDIO es un runtime independiente cuando se lanza como proceso separado

Evidencia:

- `crates/aflyx/src/mcp.rs::serve_stdio` canonicaliza el workspace, llama a `Global::acquire()`, crea `Runtime::build(&global)` y obtiene `aflyx_runtime::backend(&runtime)`.
- Este camino no recibe un Engine del proceso HTTP ni actúa como cliente autenticado del servidor local.
- El adaptador sí dejó de abrir `Store::open` y dejó de llamar al executor `local_automation`; eso elimina la autoridad legacy dentro de ese proceso, pero no demuestra que comparta el Engine de un servidor AflyxCode que ya esté ejecutándose.

Conclusión: el adaptador usa la composición canónica, pero un comando MCP independiente crea otra composición en otro proceso. El contrato B0 permite como alternativa un cliente autenticado del servidor local; esa alternativa todavía no está demostrada por este entrypoint.

Trabajo requerido:
- Definir el modo de operación canónico: MCP in-process bajo el mismo servidor, o STDIO thin-client autenticado hacia el servidor local.
- Si se elige thin-client, reutilizar autenticación vendor, identidad, permisos, Location y lifecycle; no introducir un segundo token/scopes con privilegios más amplios.
- Garantizar que el servidor rechace solicitudes MCP no autenticadas y aplique autorización por herramienta/recurso.
- Documentar el caso de servidor ausente, arranque, reconexión, cancelación, cierre y concurrencia entre procesos.
- Mantener la opción STDIO local solo si tiene una frontera de confianza explícita y no se presenta como la misma instancia de Engine que HTTP.

### 3. La autorización MCP no está demostrada como autorización por sesión

Evidencia:

- `AflyxMcp` guarda `root` y `Arc<Engine>`, pero no recibe un principal/identidad de sesión.
- `workspace_list` y `workspace_read` resuelven Location y usan filesystem vendor/confined reads, pero el código visible no muestra una decisión de permisos por sesión para cada invocación.
- `local_workflow_run` exige workflow existente, aprobado y habilitado, resuelve su Location y usa el dispatcher compartido. La llamada al dispatcher pasa `None` para el actor/campo opcional de identidad.
- El confinamiento de paths y la aprobación del workflow son controles importantes, pero no equivalen a autorización granular del actor.

Trabajo requerido:
- Definir identidad del cliente MCP y su vinculación a Location/sesión.
- Para cada herramienta, declarar acción, recurso, efecto y datos sensibles.
- Evaluar Permission vendor en el momento de invocación, no solo al listar/registrar.
- Para herramientas sin contexto de sesión, exigir un principal de servicio local con permisos explícitos, revocables y de mínimo privilegio.
- Añadir pruebas negativas de acceso cruzado entre sesiones y Locations en la validación final autorizada.

### 4. La firma Ed25519 SCL no acredita por sí sola la identidad del publicador

Evidencia:

- `crates/aflyx-plugin/src/skill_capabilities.rs::verify_signature` lee `public_key` y `signature` desde el mismo frontmatter y verifica la firma con esa clave.
- No se observa en este módulo una cadena de confianza, pinning de clave de publicador, certificado ni registro externo de claves autorizadas.
- `trust/is_trusted` sí liga el SHA-256 exacto y los scopes concedidos a una Location, mediante PluginApi storage.

Conclusión: la firma demuestra consistencia criptográfica con la clave declarada en el paquete, no identidad de una organización o autor. La confianza explícita por hash/scope es el control decisivo actual; no describir la firma autofirmada como publisher verification.

Trabajo requerido:
- Separar `signature_valid` de `publisher_trusted`.
- Añadir una política de claves confiables/pinned por usuario o administrador, o mantener explícitamente la firma como prueba de integridad sin atribución.
- Mostrar y aprobar scopes exactos, hash, origen y cambio de contenido.
- Restringir wildcards: `trust()` acepta scopes con `*`; la concesión global debe requerir una decisión explícita de máximo nivel y quedar auditada.
- Definir expiración/rotación de claves, revocación y comportamiento offline.

### 5. El hash SCL tiene una posible carrera TOCTOU durante la lectura de archivos

Evidencia:

- `content_hash` enumera con `symlink_metadata` y rechaza symlinks, pero después vuelve a abrir cada ruta mediante `std::fs::read(path)`.
- Entre la comprobación y la lectura, un proceso con permisos de escritura sobre el paquete podría sustituir el archivo por un symlink u otro objeto.
- `confined_path` canonicaliza y devuelve una ruta; los consumidores posteriores deben evitar reabrirla sin verificar identidad.

Trabajo requerido:
- Leer cada archivo desde un handle abierto con flags que impidan seguir symlinks cuando el target lo permita.
- Comparar identidad del handle, raíz y entrada enumerada; en Linux/Android preferir APIs descriptor-relative (`openat`/equivalente seguro) y no confiar solo en canonicalización previa.
- Calcular el hash sobre los bytes del mismo handle que se validó.
- Rechazar archivos especiales, cambios de identidad, hardlinks fuera del árbol cuando el modelo de amenaza lo requiera y mutaciones detectadas durante el recorrido.
- Revalidar hash antes del registro y justo antes de ejecutar; no confiar en un hash calculado durante una fase anterior si el paquete puede cambiar.

### 6. `ext_compat` sigue siendo un router de autoridad legacy

Evidencia:

- `crates/aflyx/src/ext_compat.rs::register` registra `/api/ext`, `/api/ext/{*tail}`, `/v1/chat/completions` y dashboard legacy.
- `dispatch` valida un bearer token mediante `crate::server::authorized`, luego opera sobre `state.store` para sesiones, metadata, eventos, conversaciones laterales, unread/archive/resume y timeline.
- El router consulta y modifica el Store legacy; no demuestra que las operaciones pasen por `aflyx-backend::Engine`, sesiones vendor, bus de eventos ni permisos vendor.
- La autenticación bearer local no equivale a autorización por acción/recurso; el contrato de seguridad B0 ya establece que los scopes legacy no pueden ampliar permisos vendor.

Conclusión: esta ruta no se puede declarar migrada por estar protegida por bearer token ni por compartir nombres con endpoints vendor.

Trabajo requerido:
- Inventariar cada método+ruta, payload, respuesta, códigos de error, efectos laterales y datos leídos/escritos.
- Mapear cada operación a API vendor o a handler nativo sobre `NativeBackend` y Database canónica.
- Para capacidades exclusivas, migrar la semántica y conservar solo el wire contract necesario.
- Reemplazar el acceso directo a `state.store` por servicios del Engine; autenticar y autorizar con el contexto vendor.
- Añadir pruebas de compatibilidad y autorización por ruta.
- Retirar el router legacy solo después de trazar consumidores CLI/TUI/UI y comprobar que no quedan lecturas/escrituras al Store viejo.

### 7. El plugin bridge todavía es una traducción, no una integración completa

Evidencia:
- `crates/aflyx/src/plugin_bridge.rs` traduce registros community legacy a conceptos MCP/SCL.
- El vendor ya tiene `PluginHost`, `PluginApi`, `Tool Registry`, Permission y lifecycle.
- `aflyx-core::runner::register_skill_capability_tools` consume `tool_registrations()` durante la selección de sesión, construye `aflyx_tools::tools::skill_capability::SkillCapabilityTool` y la registra en el `Registry`.
- `SkillCapabilityTool::execute` revalida el paquete antes de pedir permiso y de nuevo justo antes del dispatch, consulta trust hash+scope, exige `Permission` y delega el handler al tool `shell` vendor; no tiene executor privado.
- La integración efectiva cubre Tools de skills locales (`origin.is_none()`), no todas las categorías SCL ni todos los orígenes community/plugin. Commands/Resources/Workflows/Hooks/Setup/Dependencies todavía no tienen lifecycle ejecutable integrado.

Trabajo requerido:
- Extender el lifecycle solo a categorías necesarias: Commands/Resources/Workflows/Hooks/Setup/Dependencies, con consentimiento explícito para setup y side effects; no ejecutar al descubrir una skill.
- Definir cómo se validan y registran skills community/plugin sin confiar en el manifiesto del paquete para acreditar publisher identity; usar claves fijadas/allowlist administrada o mantener la firma como prueba de integridad, no de autoría.
- Verificar actor, Location y scopes por operación; mantener Permission/Sandbox/ShellService vendor como únicas autoridades.
- Añadir pruebas de integración/negativas para paquete alterado, revocado, permiso denegado, cambio entre aprobación y dispatch, límites/cancelación y aislamiento por Location.
- Retirar bridge solo cuando CLI, TUI, API, PluginHost y los datos estén migrados.

## Hallazgos de migración de datos

### Sesiones y mensajes

La migración semántica actual cubre tareas, workflows, memorias, journal de eventos y `session_environment`. La revisión de `Runtime::import_legacy_data` no muestra un importador semántico de sesiones, mensajes, inbox, permisos, formularios, adjuntos/media, relaciones parent/fork ni estados de ejecución.

El archivo de recuperación preserva el SQLite original, pero eso no equivale a paridad funcional. Los registros no deben transformarse a mensajes vendor si no se puede reconstruir el orden, tipos, IDs, blobs/referencias, límites de fork, estado de ejecución y relaciones. Antes de migrar:
- inventariar todas las tablas legacy y sus claves/índices;
- construir un mapa de equivalencia campo por campo y clasificar cada columna como equivalente, derivable, obsoleta o sin destino;
- preservar IDs y relaciones cuando el dominio vendor lo permita;
- importar primero entidades padre, después mensajes/partes/adjuntos, después inbox y estados auxiliares;
- registrar filas inválidas/huérfanas y permitir reintentos idempotentes;
- nunca importar permisos legacy como grants permanentes sin revisión explícita;
- mantener archivo y rollback hasta verificar recuentos, integridad referencial y lecturas representativas.

### Consistencia entre datos y eventos

Los importadores deben documentar si escriben por SQL directo o por los servicios/event bus vendor. Evitar crear registros que no tengan proyecciones/eventos coherentes o publicar eventos duplicados al reintentar. El import debe ser transaccional por agregado o por lote con checkpoint, y cada decisión de conflicto debe ser determinista.

## Secuencia de cierre recomendada

1. **Cerrar el modelo de confianza y secretos**: especificación del vault/KeyProvider, identidad SCL y política de wildcards.
2. **Resolver la topología MCP**: misma instancia in-process o cliente autenticado; incorporar principal y Permission vendor por herramienta.
3. **Cerrar TOCTOU SCL**: lectura/hash desde handles y revalidación antes de ejecución.
4. **Completar SCL**: Tools locales ya están en Registry/Runner; integrar solo las categorías adicionales que el producto requiera y cerrar publisher trust, lifecycle y pruebas de seguridad.
5. **Migrar `ext_compat` endpoint por endpoint**: sin Store legacy ni autorización paralela.
6. **Migrar sesiones y mensajes semánticamente**: inventario completo, mapping, importador idempotente y recuperación.
7. **Migrar bridge y consumidores CLI/TUI**; retirar `aflyxd` solo tras demostrar paridad de entrypoints, API, datos y lifecycle.
8. **Validación consolidada única** al completar el bloque y recibir autorización expresa.

## Estado

B0 permanece abierto. Este documento añade hallazgos de código y criterios de implementación; no afirma que las tareas estén implementadas ni validadas. No se han ejecutado builds, tests, benchmarks, CI ni workflows.


## Actualización de implementación — lectura estable de archivos SCL

En `crates/aflyx-plugin/src/skill_capabilities.rs` se sustituyó la lectura por pathname durante el hash por `read_skill_file_stable`. La función valida que la ruta sea un archivo regular no symlink, abre el handle, compara identidad del objeto antes y después, confirma confinamiento canónico, limita bytes y lee desde el handle ya abierto. Se comprueba de nuevo identidad, tamaño y mtime al terminar. Se añadió una prueba unitaria de lectura regular y rechazo de symlink. Esta prueba no se ha ejecutado. La enumeración descriptor-relative de directorios y la revalidación inmediatamente antes de ejecutar el handler siguen pendientes.


## Actualización de investigación interna — 2026-12-28

### 1. SCL: el manifiesto también debe quedar ligado al hash

La primera corrección de TOCTOU hizo que los archivos del paquete se leyeran desde handles verificados, pero la revisión encontró que load() todavía leía SKILL.md mediante read_to_string(path) después de confined_path(). Eso permitía una discrepancia entre el manifiesto parseado y los bytes incluidos posteriormente en el hash.

En el HEAD a2e3851e2be42731494760a82a3c54fa4fcf8da3:
- load() lee el manifiesto con read_skill_file_stable().
- content_hash_checked() vuelve a leer el paquete y exige que los bytes del manifiesto coincidan exactamente con los bytes parseados.
- La carga falla si el manifiesto cambia entre ambas operaciones o no forma parte del árbol hasheado.
- La confianza SCL ahora acepta únicamente scopes exactos; * y los scopes con wildcard se rechazan. La comprobación de confianza ya no interpreta wildcards.
- Se añadieron pruebas unitarias para el desacuerdo manifiesto/hash y para el rechazo de scopes wildcard. No se ejecutaron.

Esto cierra la discrepancia durante la carga; no resuelve todavía la revalidación del hash inmediatamente antes de ejecutar un handler, ni el registro real en Tool Registry/Runner.

### 2. CLI: el alias plugins sigue siendo legacy deliberadamente

La inspección de crates/aflyx/src/aflyx_main.rs confirma que:
- use_local_cli() devuelve true para plugins.
- La prueba legacy_connect_alias_and_vendor_auth_use_canonical_cli afirma expresamente que plugins list sigue en el CLI local.
- map_core_args() no transforma plugins a plugin.
- El CLI vendor sí ofrece plugin list/add/check/update/remove, pero el bridge community legacy no se ha migrado al ciclo de vida PluginHost.

Por tanto, el alias plugins no está migrado. La decisión actual de mantenerlo temporalmente evita perder el importador/bridge community antes de portar los manifiestos y la configuración; no debe describirse como una redirección ya completada.

### 3. Topología MCP: precisar el ejecutable responsable

El Cargo.toml raíz declara dos binarios:
- aflyx → crates/aflyx/src/aflyx_main.rs, que delega el CLI normal a aflyx-cli.
- aflyxd → crates/aflyx/src/main.rs, que conserva Serve, Doctor, Mcp, Acp y AcpProbe legacy.

La ruta crates/aflyx/src/mcp.rs::serve_stdio corresponde al comando aflyxd mcp, no al comando aflyx mcp. Ese servidor STDIO construye Global, Runtime y backend Engine propios. El CLI vendor aflyx mcp administra MCP saliente; no reemplaza todavía el servidor MCP entrante STDIO.

La migración pendiente es mover el servidor entrante a una topología canónica (in-process o cliente STDIO autenticado del servidor local) y conservar el comando antiguo solo como adaptador durante la transición.

### 4. ext_compat: bearer local no equivale a autorización por operación

ext_compat::dispatch() valida crate::server::authorized() al principio, que comprueba Host loopback y bearer token. No hay una evaluación de policy::require() por ruta dentro de ese dispatcher. Después, muchas rutas consultan o mutan directamente state.store; otras lanzan procesos git, modifican archivos o llaman servicios externos.

El alcance incluye estado de sesión, importación de conversaciones, conectores/OAuth, marketplace Git, webhooks, canales, worktrees, filesystem, credenciales, agentes, automatizaciones y operaciones de memoria. No se puede montar este router sobre aflyx-server ni considerarlo compatible sin una matriz método+ruta que asigne identidad, permiso, recurso, efectos, límites, auditoría y servicio canónico.

La superficie legacy debe permanecer fuera del runtime final. Si se necesita compatibilidad temporal, cada operación debe pasar por NativeBackend/Engine y Permission vendor; el bearer loopback por sí solo no basta.

### 5. Alcance real de aflyxd

aflyxd continúa como binario compilable y su server::serve() abre Store::open, crea ModelRouter, AutomationEngine, Orchestrator, pools y estado propio, y registra tanto ext_compat como api_contract. Por ello, el runtime único no se puede afirmar a nivel de producto mientras ese entrypoint siga operativo como servidor paralelo.

No se retira aún: primero se deben migrar las rutas y consumidores exclusivos, el servidor MCP entrante, ACP/config/lifecycle y los datos. Después se podrá convertir aflyxd en un shim autenticado o eliminarlo.


### 6. SCL: el hash se vuelve a verificar en el límite de uso

En el HEAD a89700329fa3b5f1f25e432ff35dcd83dad9617a, SkillCapabilities expone verify_current(). Recalcula el hash completo del árbol y compara en tiempo constante contra el hash validado al cargar. La API permite que el futuro adaptador la ejecute antes de registrar y justo antes de ejecutar el handler; la integración todavía no está conectada, por lo que no se debe afirmar que los handlers estén protegidos en runtime.


### 7. Vault: el vendor tampoco cifra credenciales ni KV por defecto

La inspección de aflyx-storage/src/kv.rs y aflyx-storage/src/session.rs confirma que session_environment_set() serializa el HashMap como JSON y lo escribe en la tabla KV mediante kv_set(). La base de datos aplica permisos owner-only (0600) y WAL, pero no cifrado de valores.

La misma limitación existe en el almacén canónico de credenciales: aflyx-ai documenta la columna credential.value como JSON persistente y no se encontró una capa de cifrado en CredentialStore. El módulo aflyx-orchestration/src/secrets.rs resuelve referencias a fuentes externas allowlisted (env/file/Bitwarden/1Password/secret-tool); no cifra el KV ni las credenciales locales.

Conclusión: no basta con cifrar solo session_environment ni con cambiar permisos del archivo SQLite. B0 necesita una abstracción Vault compartida por credenciales y valores sensibles, con proveedor de claves seguro por plataforma, cifrado autenticado, rotación/versionado, migración transaccional y comportamiento fail-closed cuando no pueda desbloquearse. Android/Termux requiere una decisión explícita de proveedor de claves; no se debe fingir soporte de Android Keystore usando una clave guardada junto a la base de datos.


### 8. Workflows: el scheduler sí reclama atómicamente; el disparo manual no

La inspección comparativa evita duplicar una capacidad que ya existe:
- Automations vendor (aflyx-core/src/automation/mod.rs) elige un líder por base de datos con un lease en KV (TTL 60 s, heartbeat 20 s), renovado y liberado por el loop.
- Los triggers temporizados de DAG workflows usan claim_due_workflows() dentro de Database::immediate(), avanzan next_run_at y reclaman el slot de forma transaccional entre procesos.
- Los eventos tienen deduplicación transaccional por workflow + fingerprint/event_id en claim_event_workflows().

Pero el camino manual queda fuera de esa protección:
- workflows::start_run() solo comprueba que exista el workflow e inserta una fila de ejecución.
- orchestration.rs llama a start_run() para POST /api/workflow/{id}/run y /v1/local/workflows/{id}/run; también se usa en webhooks, retries y la ruta de disparo por evento.
- No hay una exclusión durable por workflow compartida entre esos caminos. Dos procesos pueden crear y ejecutar runs manuales concurrentes para el mismo workflow.
- Los runs suspendidos por aprobación permanecen sin finished_at; cualquier solución debe conservar el bloqueo mientras esperan aprobación y liberarlo en deny/cancel/finish. Los leases de ejecución activa deben renovarse y recuperarse después de un crash sin robar el run de otro proceso vivo.

La corrección debe añadirse al dominio canónico de workflows y compartirse por HTTP, MCP y scheduler. No añadir otro scheduler ni reutilizar el runtime_lock del Store legacy.


### 9. SCL: la firma cubría menos contenido del declarado

Se encontró que signature_payload() eliminaba cualquier línea que empezara por signature: o public_key: en todo el Markdown, no solo en el YAML frontmatter. Eso permitía que contenido del cuerpo con esas etiquetas quedara fuera de la firma. Ahora solo se excluyen las dos claves de nivel superior dentro del frontmatter; el delimitador de cierre y todo el cuerpo permanecen firmados. Se añadió una prueba de regresión; no se ejecutó.

La clave pública sigue siendo autocontenida en el propio manifiesto. Ed25519 prueba integridad respecto de esa clave, no identidad del publicador ni pertenencia a un editor de confianza. La decisión de confianza sigue dependiendo del hash exacto aprobado por el usuario y de scopes exactos.


## 10. Inventario endpoint por endpoint de ext_compat

La revisión estática del dispatcher encuentra 96 brazos de ruta en el match principal, además de rutas auxiliares registradas y un puente dinámico contract_extra(). Este inventario fija el alcance; no significa que cada ruta tenga paridad vendor.

### Rutas del dispatcher (método y patrón exactos)

- L78: (Method::GET, ["sessions", id, "status"]) => {
- L111: (Method::POST, ["sessions", id, "read"]) => {
- L118: (Method::POST, ["sessions", id, "unread"]) => {
- L125: (Method::POST, ["sessions", "archive-all"]) => {
- L141: (Method::POST, ["sessions", id, "side"]) => {
- L169: (Method::GET, ["sessions", id, "sides"]) => {
- L176: (Method::POST, ["sessions", id, "resume"]) => {
- L186: (Method::GET, ["sessions", id, "timeline"]) => {
- L223: (Method::GET, ["sessions", id, "reminders"]) => {
- L230: (Method::PUT, ["sessions", id, "reminders"]) => {
- L246: (Method::GET, ["sessions", id, "compaction"]) => {
- L251: (Method::POST, ["sessions", id, "compaction", "preview"]) => {
- L317: (Method::GET, ["sessions", id, "references"]) => {
- L322: (Method::POST, ["sessions", id, "references"]) => {
- L354: (Method::POST, ["sessions", "import"]) => {
- L397: (Method::GET, ["sessions", id, "instructions"]) => {
- L426: (Method::GET, ["connectors"]) => {
- L429: (Method::POST, ["connectors"]) => {
- L490: (Method::DELETE, ["connectors", name]) => {
- L495: (Method::GET, ["connectors", name, "accounts"]) => {
- L500: (Method::POST, ["connectors", name, "auth"]) => {
- L503: (Method::POST, ["oauth", attempt, "complete"]) => {
- L506: (Method::DELETE, ["oauth", attempt]) => {
- L510: (Method::POST, ["connectors", "import"]) => {
- L600: (Method::GET, ["connectors", name, "tools"]) => {
- L609: (Method::GET, ["marketplace", "plugins"]) => {
- L624: (Method::GET, ["marketplace", "sources"]) => {
- L627: (Method::POST, ["marketplace", "sources"]) => {
- L663: (Method::POST, ["marketplace", "install"]) => {
- L735: (Method::DELETE, ["marketplace", "plugins", name]) => {
- L753: (Method::POST, ["mcp", "oauth", "start"]) => {
- L806: (Method::POST, ["mcp", "oauth", "complete"]) => {
- L825: (Method::POST, ["webhooks", name]) => {
- L847: (Method::POST, ["channels", name, "send"]) => {
- L862: (Method::GET, ["backends", name]) => {
- L874: (Method::GET, ["updater", "check"]) => {
- L885: (Method::POST, ["licenses", "sign"]) => {
- L900: (Method::POST, ["licenses", "verify"]) => {
- L920: (Method::POST, ["billing", "invoice"]) => {
- L956: (Method::POST, ["billing", "qvapay", "charge"]) => {
- L991: (Method::GET, ["billing", "balance"]) => {
- L1005: (Method::POST, ["billing", "callback"]) => {
- L1014: (Method::POST, ["billing", "charge"]) => {
- L1034: (Method::GET, ["billing", "charge", id]) => {
- L1046: (Method::POST, ["marketplace", "commission"]) => {
- L1060: (Method::GET, ["marketplace", "trust"]) => {
- L1067: (Method::POST, ["secrets", "fetch"]) => {
- L1096: (Method::POST, ["telemetry", "flush"]) => {
- L1110: (Method::GET, ["memory", "profile"]) => {
- L1118: (Method::GET, ["context", "files"]) => {
- L1127: (Method::GET, ["metrics", "insights"]) => match state.store.metrics_snapshot() {
- L1131: (Method::GET, ["mcp", "trust", "check"]) => {
- L1143: (Method::DELETE, ["mcp", "trust", name]) => {
- L1160: (Method::GET, ["mcp", "trust"]) => {
- L1170: (Method::GET, ["remote"]) => {
- L1178: (Method::POST, ["remote", "pair"]) => {
- L1205: (Method::DELETE, ["remote", "devices", id]) => {
- L1210: (Method::GET, ["remote", "auth"]) => data(json!({
- L1218: (Method::POST, ["voice", "transcribe"]) => voice_transcribe(&state, &payload).await,
- L1219: (Method::POST, ["voice", "speech"]) => voice_speech(&state, &payload).await,
- L1222: (Method::GET, ["im", "bots"]) => data(Value::Array(global_prefix(&state, "ext:im:"))),
- L1223: (Method::POST, ["im", "bots"]) => {
- L1292: (Method::POST, ["im", "send"]) => im_send(&state, &payload).await,
- L1295: (Method::GET, ["search"]) => {
- L1305: (Method::GET, ["code-review", "prs"]) => code_review_list(&state, &query).await,
- L1306: (Method::POST, ["code-review", "prs", number, "comments"]) => {
- L1312: (Method::GET, ["worktrees"]) => match list_worktrees(&state) {
- L1316: (Method::POST, ["worktrees"]) => create_worktree(&state, &payload),
- L1317: (Method::DELETE, ["worktrees", name]) => remove_worktree(&state, &pct(name)),
- L1318: (Method::POST, ["worktrees", name, action]) => {
- L1321: (Method::GET, ["changes"]) => match changes(&state) {
- L1327: (Method::GET, ["agents"]) => {
- L1348: (Method::POST, ["v1", "chat", "completions"]) => {
- L1478: (Method::POST, ["agents", "moa"]) => {
- L1526: (Method::POST, ["agents", "team"]) => {
- L1580: (Method::POST, ["agents", "arena"]) => {
- L1632: (Method::POST, ["goals"]) => {
- L1673: (Method::POST, ["workflows", "author"]) => {
- L1693: (Method::POST, ["agents", name, "message"]) => {
- L1713: (Method::POST, ["fs", "write-bytes"]) => {
- L1732: (Method::POST, ["tools", "apply-patch"]) => apply_patch(&state, &payload),
- L1733: (Method::GET, ["fs", "glob"]) | (Method::POST, ["fs", "glob"]) => {
- L1742: (Method::GET, ["fs", "grep"]) | (Method::POST, ["fs", "grep"]) => {
- L1753: (Method::POST, ["automations", id, "observations"]) => {
- L1769: (Method::GET, ["automations", id, "observations"]) => {
- L1773: (Method::GET, ["automations", "recommendations"]) => data(recommendations(&state)),
- L1774: (Method::GET, ["settings", "models"]) => {
- L1780: (Method::PUT, ["settings", "models"]) => {
- L1790: (Method::POST, ["settings", "api-keys"]) => set_api_key(&state, &payload),
- L1791: (Method::GET, ["credentials"]) => data(crate::credentials::list_masked()),
- L1792: (Method::POST, ["credentials"]) => set_api_key(&state, &payload),
- L1793: (Method::POST, ["credentials", "import"]) => {
- L1800: (Method::DELETE, ["credentials", provider]) => {
- L1808: (Method::GET, ["skills", "curator"]) => data(curate_roots(&skill_roots(&state), false)),
- L1809: (Method::POST, ["skills", "curator"]) => {
- L1816: (Method::POST, ["skills", "learn"]) => {

### Rutas adicionales fuera del match principal

- GET /dashboard y GET /dashboard/ws: dashboard y metadatos websocket legacy.
- /api/integration/* y /api/experimental/integration/*: OAuth/well-known y conexión de integraciones por contract_extra().
- /api/experimental/push*, /api/experimental/space*, /api/experimental/machine* y /api/experimental/browser*: operaciones experimentales delegadas por contract_extra().
- POST /v1/chat/completions: completions legacy atendidas por el dispatcher de extensiones, no por el endpoint de sesión vendor.

### Clasificación de migración por dominio

| Dominio | Autoridad vendor que debe evaluarse | Disposición |
|---|---|---|
| Sesiones, unread/archive, sides, timeline, reminders, compaction, references, import e instructions | App.sessions, SessionEvent/Message, SessionSearch, Inbox, Instructions y APIs de sesión | Portar semántica y persistencia a servicios de sesión; no copiar metadatos a KV genérico si existe un dominio tipado. |
| Connectors, accounts, auth, OAuth y tools | Integrations, CredentialStore, MCP manager y OAuth de aflyx-mcp | Reutilizar credenciales y flujo OAuth vendor; eliminar el almacenamiento global ext:* y los callbacks OAuth legacy. |
| Marketplace sources/install/remove y plugins | aflyx-plugin npm/Bun, PluginHost, plugin.list/add/check/update/remove | Portar solo importación comunitaria y fuentes que no existan; instalación y lifecycle bajo PluginHost. Nunca ejecutar git/npm desde el router legacy sin aprobación. |
| MCP trust y tools | Permission vendor, identidad de servidor y hash de contrato | Reemplazar trust global legacy por permisos vendor ligados a sesión/Location y contrato. |
| Webhooks, workflow author/run y event triggers | aflyx-orchestration, workflow_dispatch y workflow scheduler | Unificar en el dispatcher canónico; agregar lock durable por workflow a manual/webhook/retry y preservar checkpoints de aprobación. |
| Agents, MOA/team/arena, agent message y goals | Agents, subagent Tool, Runner, Coordinator y Goals | Portar como orquestación sobre Engine; no conservar AgentPool/ModelRouter ni loops paralelos. |
| Filesystem, patch, glob/grep, worktrees y changes | aflyx-backend NativeBackend, ShellService, Sandbox y aflyx-git | Reutilizar Location, descriptor-safe FS, permisos y sandbox; no aceptar rutas o comandos directos desde ext_compat. |
| Automations observations/recommendations | aflyx-core::automation, AutomationStore y eventos vendor | Portar observaciones/recomendaciones a las tablas y eventos de Automations; el scheduler ya tiene lease de líder. |
| Models, API keys y credentials | Catalog/Models, CredentialStore e Integration APIs | Eliminar auth.json legacy; mover secretos al Vault cifrado compartido (hoy vendor credential.value también está en claro). |
| Memory profile, context files, search y metrics | HomeMemory, ProjectContext, SessionSearch y métricas vendor | Portar solo proyecciones útiles; no mantener perfiles ni índices paralelos. |
| Voice transcribe/speech, IM bots/send, remote pairing/devices | No se encontró equivalencia directa suficiente en los dominios inspeccionados | Candidatos a extensión nativa, sujetos a threat model, consentimiento, credenciales y decisión de producto. No copiar el pairing custom ni exponer tokens en KV. |
| Backends, updater, licenses, billing, commission y telemetry | No se encontró autoridad vendor equivalente en este dominio | No-port temporal: requieren decisión comercial/legal, política de privacidad, modelo de licencia y revisión de seguridad antes de diseñar una extensión. |
| Skills curator/learn | Skills vendor, skill discovery y SCL | Portar la curación como flujo de revisión explícita; aprendizaje debe crear artefactos en workspace, nunca ejecutar instrucciones no confiables automáticamente. |

### Orden de migración recomendado

1. Retirar o aislar inmediatamente la superficie ext_compat del servidor de producto; mientras exista, tratarla como API legacy local con riesgo elevado.
2. Migrar primero sesiones, connectors/credentials, MCP trust, filesystem y workflow dispatch porque afectan autoridad de datos, secretos y ejecución.
3. Migrar agentes, worktrees, automations, memory/context y skills mediante servicios vendor.
4. Decidir de forma explícita si voice, IM y remote-device tienen valor de producto y diseñar sus permisos desde cero; no portar implementaciones custom solo por paridad superficial.
5. Mantener billing/licensing/telemetry fuera de B0 hasta que exista una decisión comercial/legal documentada.
6. Cuando no queden consumidores de las rutas legacy, eliminar ext_compat, contract_extra, su Store y su servidor; no convertirlos en un segundo NativeBackend.

La matriz debe ampliarse con evidencia de cada handler y pruebas negativas por ruta antes de migrar una operación. La presencia de un endpoint vendor con nombre parecido no demuestra equivalencia semántica ni autorización correcta.


### 11. Revisión de módulos legacy de alto riesgo

La lectura de hooks.rs, skill_layer.rs, mcp_auth.rs, pairing.rs, agent_pool.rs, plugin_bridge.rs y local_automation.rs encontró diferencias adicionales:

- hooks.rs documentaba sandbox, pero Hook::run solo usa Command::new + argv, env_clear y timeout. No llama a aflyx-sandbox ni Permission; wait_timeout mata solo el hijo directo y wait_with_output acumula stdout/stderr sin límite. No portar este executor.
- skill_layer.rs verifica un hash de skill, pero el TrustStore legacy no liga autorización a cada tool/scope. El bloque side_effect != "read" está vacío. El handler se ejecuta con shell/python/node, hereda el entorno del proceso, captura la salida completa antes de truncarla y timeout mata solo el hijo directo. El hash por sí solo no hace seguro el executor; no restaurarlo.
- mcp_auth::TrustStore guarda scopes, pero is_trusted(server, hash) solo compara hash y no consulta scopes. No portar esa autoridad; usar Permission vendor y contrato/hash por herramienta.
- pairing.rs envía el token en el handshake TCP en texto claro y sincroniza JSONL sin TLS, integridad autenticada ni límite total de bytes. No portar el protocolo custom; usar el transporte seguro del vendor o diseñar un protocolo autenticado con threat model.
- AgentPool::stop() solo cambia el estado a Killed; no conserva un JoinHandle ni cancela el hilo/HTTP request. El subagente es un loop HTTP paralelo, no un Agent/Runner vendor. No portar el pool; usar agentes/subagents del Engine con CancellationToken y lifecycle del vendor.
- plugin_bridge tenía tres fallos: plugins check llamaba apply() y mutaba config; apply() escribía TOML por interpolación de strings y habilitaba el servidor inmediatamente; rm() editaba líneas y podía dejar tablas rotas. Ahora check es read-only y el importador escribe en la configuración JSONC canónica mediante aflyx_config::jsonc_edit. Add registra el MCP como local y disabled=true, con marcadores aflyxCommunityPlugin/aflyxCommunityPluginManifestHash aceptados por aflyx-config y aflyx-mcp; Update solo reemplaza entradas marcadas y las vuelve a deshabilitar; Rm elimina entradas exactas con marcador. El hash importado cubre nombre, versión declarada, servidor, command y args. El fingerprint de permiso vendor combina identidad no secreta del servidor (command/cwd/URL, nombres de variables/headers y hash del manifiesto) con el contrato de la herramienta, por lo que cambios en esos campos fuerzan nueva aprobación; los valores secretos no se incorporan al hash. Las skills importadas se ubican en las raíces que descubre el vendor y solo se eliminan si el marker coincide con el plugin de origen. El package code puede cambiar sin cambiar el manifiesto, command ni args; en ese caso el fingerprint actual no detecta el cambio. Antes de declarar completa la confianza de plugins, falta hash de contenido/release verificable del ejecutable/paquete y vincularlo a la identidad del servidor. Los manifiestos multi-MCP/multi-command se rechazan en vez de importar solo el primero. El comando plugins sigue siendo un adaptador CLI legacy, pero ya no escribe el TOML ni crea otra autoridad de configuración. Se añadieron pruebas; no se ejecutaron.
- local_automation legacy sí tenía allowlist de ejecutables (default cargo/git/node/npm/bun/python3), allowlist Termux vacía por defecto, argv directo, límite de acciones/runtime, escritura atómica y process-group termination en Unix. No se debe perder esa política. El WorkflowSpec vendor tiene acciones equivalentes y más capacidades, pero SandboxConfig ahora usa allowCommands=[] por defecto, por lo que Process/shell quedan denegados hasta allowlist explícita. Los policy.json existentes con "*" explícito siguen siendo permisivos; no se reescriben automáticamente.
- La política vendor ahora añade allowedTermuxCommands exacto y vacío por defecto; Action::TermuxApi falla si el comando no está listado. Esto recupera la barrera sensible de Termux sin copiar el executor legacy. Aún falta decidir cómo migrar allowed_executables a allowCommands sin romper la experiencia de shell interactiva.
- Sandbox::wrap_program puede devolver isolation=workspace-confined y degraded=true si no hay bwrap/Landlock. En ese fallback el proceso puede acceder a rutas del sistema fuera del workspace y la red no queda bloqueada. El adaptador de workflows usa WrappedShell.command y no adjunta sus notas por acción; sin embargo, el inicio del run ya emite `workflow.sandbox.degraded` con backend y notas globales cuando no hay aislamiento kernel. Sigue pendiente propagar el diagnóstico por acción o exigir Strict para contenido no confiable.

### 12. Cobertura de inventario y verificación

El inventario recursivo de crates/aflyx/src contiene 73 archivos Rust. La matriz B0_LEGACY_CAPABILITY_AUDIT.md ahora tiene 73 filas, sin archivos omitidos ni filas duplicadas (incluye aflyx_main.rs y tools/mod.rs). El dispatcher ext_compat tiene 96 brazos de ruta en el match principal; se añadieron además las rutas auxiliares de dashboard y contract_extra al inventario. La matriz clasifica destino vendor, extensión nativa o no-port, pero cada handler de las rutas aún requiere revisión de semántica y permisos antes de retirarlo.


### Actualización de implementación — leases durables de workflows (28-12-2026)

- Se añadió la migración `20261228000000_aflyx_workflow_run_lease`: una fila única por workflow, vinculada al run y con estados `created`, `running` y `waiting_approval`.
- `start_run()` crea run y lease en una transacción SQLite `BEGIN IMMEDIATE`; otro proceso no puede iniciar un segundo run del mismo workflow mientras el lease esté vigente.
- El dispatcher HTTP/MCP reclama el lease con una transición atómica; dos dispatches concurrentes del mismo run no pueden ejecutar a la vez. Mientras ejecuta, renueva heartbeat cada 20 segundos.
- La espera de aprobación cambia el lease a `waiting_approval`, que no expira automáticamente; al reanudar, el dispatcher vuelve a reclamarlo. `finish_run()` cierra run y libera lease en la misma transacción.
- Un lease `created/running` sin heartbeat durante 120 segundos se recupera al siguiente intento de inicio: el run abandonado queda registrado como fallido y se libera el lease. No se expiran aprobaciones pendientes.
- El scheduler ya delega la ejecución al dispatcher canónico, en vez de ejecutar por un camino separado sin heartbeat/approval handoff.
- Se añadieron pruebas unitarias para exclusión, persistencia durante aprobación y recuperación de lease abandonado. **No se han ejecutado**; requieren la validación consolidada final.

