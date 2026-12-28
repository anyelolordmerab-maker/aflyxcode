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
- `skill_capabilities::tool_registrations` solo produce metadatos de herramientas; no implementa por sí solo `aflyx_tools::Tool`, no registra handlers en el Registry y no ejecuta código.
- El propio contrato PR reconoce que SCL aún no está conectado al Tool Registry/Runner.

Trabajo requerido:
- Definir un adaptador tipado desde `ToolRegistration` a una herramienta vendor real.
- Resolver handlers solo desde el paquete validado y abrirlos de forma segura.
- Convertir side-effect a acciones de Permission vendor; el manifiesto nunca puede concederse permisos a sí mismo.
- Ejecutar exclusivamente por Runner/ShellService/Sandbox vendor con timeout, cancelación, límites de salida y contexto de sesión/Location.
- Revalidar hash y trust inmediatamente antes de ejecutar.
- Portar registros community con migración de IDs/config y sin importar código ejecutable automáticamente.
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
4. **Migrar SCL al Registry/Runner**: adaptador real y handlers ejecutados solo bajo el sistema vendor.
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
