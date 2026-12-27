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
