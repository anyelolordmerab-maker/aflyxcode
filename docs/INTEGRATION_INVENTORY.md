# AflyxCode — Inventario inicial de integración y procedencia

> Corte inicial: rama `integration3`, commit `49df9c3ffb1da3779f35036d6b69eba9cc43a226`.  
> Fecha: 2026-12-27.  
> Estado: inventario preliminar; no es una auditoría exhaustiva de cada archivo.

## 1. Objetivo

Identificar la procedencia y el estado real de integración de los componentes del vendor y de los desarrollos propios anteriores. La similitud de nombres o responsabilidades no demuestra duplicación. No borrar, mover ni reemplazar componentes hasta conocer su origen, consumidores, divergencias y contratos.

## 2. Observaciones verificadas en la inspección documental

- La raíz contiene `Cargo.toml`, `Cargo.lock`, `README.md`, `SECURITY.md`, `THIRD_PARTY_NOTICES.md`, `LICENSE`, `contracts/`, `crates/`, `docs/`, `integrations/`, `platform/`, `scripts/`, `site/` y `tests/`.
- En la raíz no aparece un directorio `vendor/` en el listado consultado. Esto no demuestra que no existan componentes vendorizados o trasladados en otras rutas.
- `contracts/compat-2.4.3.json` existe como contrato de compatibilidad.
- `docs/` contiene inicialmente `TERMUX-INSTALL.md` y `deploy-cloudflare-pages.md`; no se encontraron todavía documentos maestros de arquitectura/roadmap en esa carpeta.
- El manifiesto raíz declara dos entradas binarias: `aflyx` y `aflyxd`. Esto no satisface todavía el objetivo aprobado de un único binario integrado.
- `THIRD_PARTY_NOTICES.md` atribuye la base MIT a `sphinxid/ocd` y menciona una base Rust 2.4.6. Se requiere completar la trazabilidad con repositorio, commit, tag, archivos derivados y obligaciones de licencia.
- `SECURITY.md` documenta brechas relevantes: sandbox de SO no implementado para automatización, ausencia de RBAC/ACL completas, TLS de servidor, protección CSRF, cifrado en reposo, redacción integral de secretos, límites de red y protección race-free de filesystem, entre otras. Esas declaraciones deben verificarse contra el código antes de cambiar su estado.

## 3. Workspace visible

Crates detectados bajo `crates/`:

- `aflyx-ai`
- `aflyx-backend`
- `aflyx-cli`
- `aflyx-codemode`
- `aflyx-config`
- `aflyx-core`
- `aflyx-git`
- `aflyx-latex`
- `aflyx-lsp`
- `aflyx-machine`
- `aflyx-mcp`
- `aflyx-merman`
- `aflyx-orchestration`
- `aflyx-persistent-pty`
- `aflyx-plugin`
- `aflyx-review`
- `aflyx-sandbox`
- `aflyx-schema`
- `aflyx-server`
- `aflyx-storage`
- `aflyx-tools`
- `aflyx-tui`
- `aflyx-tunnel`
- `aflyx-util`
- `aflyx` (paquete raíz)

El inventario de nombres no demuestra que cada crate esté completo, cableado, compilado o utilizado por la ruta principal.

## 4. Registro de procedencia por completar

| Componente/ruta | Origen | Consumidores | Divergencias | Estado |
|---|---|---|---|---|
| `crates/aflyx-ai` | Pendiente de mapear | Pendiente | Pendiente | Inventario requerido |
| `crates/aflyx-server` | Pendiente de mapear | Pendiente | Pendiente | Inventario requerido |
| `crates/aflyx-cli` | Pendiente de mapear | Pendiente | Pendiente | Inventario requerido |
| `crates/aflyx-tui` | Pendiente de mapear | Pendiente | Pendiente | Inventario requerido |
| `crates/aflyx-plugin` | Pendiente de mapear | Pendiente | Pendiente | Inventario requerido |
| `crates/aflyx-mcp` | Pendiente de mapear | Pendiente | Pendiente | Inventario requerido |
| `crates/aflyx-lsp` | Pendiente de mapear | Pendiente | Pendiente | Inventario requerido |
| `crates/aflyx-sandbox` | Pendiente de mapear | Pendiente | Pendiente | Inventario requerido |
| `crates/aflyx-orchestration` | Pendiente de mapear | Pendiente | Pendiente | Inventario requerido |
| Módulos del paquete raíz | Pendiente de mapear | Pendiente | Pendiente | Inventario requerido |
| `contracts/compat-2.4.3.json` | Pendiente de verificar origen/hash | Contratos/API | Pendiente | Inventario requerido |

## 5. Procedimiento obligatorio

Para cada crate, módulo o archivo crítico:

1. Identificar origen exacto: vendor, desarrollo propio, generado, tercero o desconocido.
2. Registrar repositorio/tag/commit/archivo original y licencia.
3. Identificar importadores, llamadas, rutas CLI/TUI/API y consumidores de runtime.
4. Comparar comportamiento, contratos y diferencias con el origen.
5. Determinar si está integrado, parcialmente integrado, solo copiado, obsoleto o sin uso demostrado.
6. Revisar pruebas existentes y evidencia; no ejecutar nuevas durante implementación sin autorización.
7. Elegir conservar, integrar, fusionar, sustituir o retirar; justificar y obtener revisión.
8. Mantener diffs y checkpoints recuperables.

## 6. Riesgos iniciales para revisión

- Dos binarios actuales frente al objetivo de uno.
- Estado de procedencia de la base Rust insuficientemente documentado.
- Diferencia entre versión del paquete y compatibilidad funcional con el contrato 2.4.3.
- Brechas de seguridad expresamente reconocidas en `SECURITY.md`.
- Instalación Termux usa rutas de checkout antiguas y presupone releases que no están acreditadas en el inventario.
- Compatibilidad Android debe verificarse en dispositivo Bionic real; QEMU/rootfs no basta.
- La descripción del README incluye afirmaciones de capacidad que deben clasificarse por estado de evidencia.

## 7. No objetivos de esta fase

- No borrar ni mover módulos por similitud.
- No reestructurar workspace sin mapa de dependencias.
- No declarar compatibilidad total por presencia de un JSON de contrato.
- No cambiar versión o identidad legal antes de auditar procedencia/licencias.
- No ejecutar builds, tests, benchmarks ni workflows durante la implementación.

## 8. Trazado estático adicional de rutas de ejecución

Inspección estática de archivos seleccionados en el mismo commit base (no se ejecutó el código):

- `crates/aflyx/src/main.rs` define la entrada del binario `aflyxd`, carga una configuración propia y enruta `Serve` a `crate::server::serve`. El árbol de módulos incluye `agent_loop`, `agent_tools`, `orchestrator`, `router`, `store`, `workspace`, `sandbox`, `mcp`, etc.
- `crates/aflyx/src/aflyx_main.rs` define la entrada `aflyx`; contiene su propio árbol de módulos y enruta buena parte de los comandos a `aflyx_cli::main_with_argv`, manteniendo una ruta local para determinados comandos y TUI.
- `crates/aflyx-cli/src/runtime.rs` construye `aflyx_core::App`, `aflyx_core::runner::Engine` y abre el backend mediante `aflyx_backend::start`.
- `crates/aflyx-cli/src/serve.rs` administra modos foreground/service/stdio y llama al runtime modular anterior.
- `crates/aflyx/src/server.rs` usa otro conjunto de tipos de la raíz (`Config`, `Store`, `ModelRouter`, `AutomationEngine`, `Workspace`, `Orchestrator`) y expone una ruta de servidor propia.
- `crates/aflyx/src/agent_loop.rs` contiene un bucle de agente con tool calls; `crates/aflyx-core/src/runner.rs` contiene el runner modular de sesiones. Esto constituye una posible doble ruta de ejecución que debe trazarse; no se declara duplicación incorrecta hasta determinar consumidores, paridad y procedencia.
- `crates/aflyx-server` declara su propio crate de servidor HTTP, API generada, router, auth, SSE, PTY y Web UI. `crates/aflyx-backend` conecta ese servidor con `aflyx_core::App` y su runner.
- `crates/aflyx-orchestration/src/lib.rs` se describe como dominio propio sobre almacenamiento/backend del vendor y declara compartir la base SQLite y migraciones; esa intención debe verificarse en las implementaciones y rutas de inicialización.
- `crates/aflyx-core/src/codemode_bun.rs` implementa un subconjunto de APIs del objeto Bun dentro del runtime Rust. La existencia de esta compatibilidad no demuestra por sí misma que el binario requiera un runtime externo Bun; se debe revisar el ciclo completo y sus dependencias antes de afirmar independencia.

### Interpretación y acción requerida

La base contiene una arquitectura modular extensa, pero también rutas de servidor, CLI y ejecución en el paquete raíz. Antes de consolidar el binario único, hay que construir una matriz de comandos → entrypoint → runtime → backend → base de datos → agente/tool loop → persistencia. No fusionar ni eliminar estas rutas hasta demostrar qué se usa, qué está heredado y qué aporta cada una.

## 9. Hallazgos de compatibilidad y versión

- El manifiesto raíz declara paquete `aflyx` versión `2.4.6` y dos binarios. La versión del paquete no acredita paridad con ninguna versión concreta del producto de referencia.
- `contracts/compat-2.4.3.json` contiene 159 paths y 195 operaciones HTTP según el análisis estructural del JSON. Su `info.title` es `opencode HttpApi`, `info.version` es `0.0.1` y la descripción dice que cubre una superficie experimental seleccionada. Por tanto, su nombre y conteo no bastan para afirmar cobertura completa de OpenCode 2.4.3.
- Existen pruebas con nombres de compatibilidad de distintas versiones, incluyendo 2.4.3, 2.4.5 y 2.4.6. Su presencia indica intención/cobertura declarada, no que se hayan ejecutado en esta auditoría.
- La autenticación del servidor modular contiene compatibilidad con el parámetro de consulta `auth_token` además de Authorization Basic y cookies de sesión. El uso de credenciales en query puede filtrarlas en logs, historiales, proxies o URLs; revisar la necesidad de compatibilidad, limitar su uso y preferir encabezados seguros sin romper contratos sin análisis.

## 10. Próximas acciones de auditoría

1. Construir mapa de entrypoints, comandos y rutas de ejecución para `aflyxd`, `aflyx` y la librería `aflyx-cli`.
2. Trazar las dos rutas de agente y las implementaciones de permisos antes de elegir una autoridad.
3. Revisar inicialización de bases de datos, migraciones y nombres/rutas de datos en cada entrypoint.
4. Comparar `assets/openapi.json`, `contracts/compat-2.4.3.json`, operaciones generadas y handlers reales.
5. Verificar procedencia exacta del código y del contrato, incluidos hashes upstream.
6. Inspeccionar dependencias de Code Mode y herramientas de ejecución para determinar si Bun/Node es opcional, emulado o requerido en algún camino.
7. Solo después, diseñar la integración del binario único y los cambios de código correspondientes.


## 11. Auditoría ampliada de procedencia y arquitectura (integration3)

> Alcance: inspección estática del árbol integration3 en 49df9c3ffb1da3779f35036d6b69eba9cc43a226. Se revisaron manifiestos, entrypoints, declaraciones de módulos, contratos de servidor y rutas de integración. No se ejecutó código, build, prueba ni workflow. Los estados de paridad funcional siguen pendientes de validación.

### 11.1 Hallazgo crítico: la línea base real no está acreditada como OpenCode 2.4.3

La evidencia del repositorio apunta a una base Rust identificada como OpenCode 2.4.6, no a una copia limpia de 2.4.3:

- El manifiesto raíz declara el paquete Aflyx versión 2.4.6.
- THIRD_PARTY_NOTICES.md declara expresamente: “Base MIT: sphinxid/ocd (OpenCode 2.4.6 Rust)”.
- aflyx-cli se describe como port de packages/cli.
- Los comentarios de aflyx-core citan archivos TypeScript upstream y cambios 2.4.6.
- El árbol contiene pruebas de compatibilidad 2.4.6 además de 2.4.3 y otras versiones.
- El contrato contracts/compat-2.4.3.json es una superficie HTTP experimental seleccionada; no demuestra que el código base sea exactamente 2.4.3 ni que exista paridad total.

**Decisión de auditoría:** tratar la procedencia Rust 2.4.6 como hipótesis fuertemente respaldada por los archivos del repositorio y verificar el commit/tag upstream exacto antes de modificar o atribuir código. Mantener compatibilidad con 2.4.3 como requisito separado: comparar los cambios entre 2.4.3, 2.4.6 y el commit real del fork. No degradar el vendor ni eliminar funcionalidades posteriores para fingir una base 2.4.3.

La investigación upstream debe considerar que OpenCode 2.4.3 ya incluye automatizaciones en Desktop; por tanto, “automatizaciones” no puede clasificarse globalmente como código propio de AflyxCode. Deben compararse por separado el modelo, scheduler, UI, permisos y extensiones AflyxCode. Referencia primaria: https://github.com/anomalyco/opencode/blob/v2.4.3/CHANGELOG.md

### 11.2 Clasificación inicial de crates

La clasificación indica procedencia probable o función arquitectónica, no paridad completa. Los archivos derivados deben conservar atribución y licencia.

| Crate | Clasificación | Evidencia y función | Decisión |
|---|---|---|---|
| aflyx-ai | Vendor port/adaptado | Protocolos, catálogo, credenciales, transporte y modalidades de IA. | Preservar; integrar adaptadores propios sin duplicar proveedores. |
| aflyx-cli | Vendor port + comandos AflyxCode | Se identifica como port de packages/cli; conecta core, server, backend, TUI y comandos especializados. | Convertirlo en única autoridad CLI; trasladar comandos legacy que falten. |
| aflyx-core | Vendor port/adaptado | App, runner, agentes, coordinador, permisos, automatizaciones, contexto, sesiones y servicios. | Runtime de agente y estado principal. |
| aflyx-config | Vendor port/adaptado | Configuración y normalización de opciones. | Autoridad de configuración tipada. |
| aflyx-schema | Vendor port/adaptado | Tipos y contratos compartidos. | Autoridad de tipos/contratos. |
| aflyx-storage | Vendor port/adaptado | SQLite, migraciones, sesiones, blobs y persistencia vendor. | Única base principal; no duplicar con Store legacy. |
| aflyx-server | Vendor port + extensiones | Servidor HTTP/API generado, auth, SSE, PTY y Web UI; orchestration.rs añade rutas AflyxCode. | Mantener transporte vendor y extensiones separadas. |
| aflyx-backend | Adaptador de integración AflyxCode | Implementa Backend sobre core; añade Engine, workflows, memoria, máquinas, PTY y servicios propios. | Capa de composición principal; evitar segundo backend legacy. |
| aflyx-orchestration | Desarrollo propio AflyxCode | Dominio de tareas, workflows, DAG, runs, memoria, secretos, cron y contexto sobre SQLite vendor. | Preservar como dominio propio y consolidar su uso. |
| aflyx-review | Desarrollo propio AflyxCode | Revisión Rattle-style de contratos, obligaciones y open goals; consumido por herramienta review. | Preservar como capacidad propia. |
| aflyx-sandbox | Desarrollo propio AflyxCode | Confinamiento fail-closed, workspace, scratch y backends de aislamiento. | Preservar; debe ser autoridad común de ejecución. |
| aflyx-machine | Port/adaptación de función vendor posterior | Su documentación lo atribuye a la función Machines 2.4.5; indica que iroh, peer links y worker pull mode no están portados. | Completar contra fuente upstream exacta; no clasificar como desarrollo original de AflyxCode. |
| aflyx-tunnel | Adaptador de tercero | Cliente wire-compatible con OpenTunnel; implementa pair --remote. | Mantener atribución OpenTunnel y permisos; no confundir con el vendor. |
| aflyx-persistent-pty | Port/adaptación vendor | Cliente de terminal persistente y daemon aflyx-pty, con protocolo y handoff. | Preservar; revisar ciclo de vida y dependencias externas. |
| aflyx-plugin | Vendor port/adaptado | Host, protocolo, proceso, almacenamiento y ciclo de vida de plugins. | Autoridad de plugins. |
| aflyx-mcp | Vendor port/adaptado | Protocolo, transportes, OAuth, lifecycle y pool MCP. | Autoridad MCP; retirar clientes legacy solo tras paridad. |
| aflyx-lsp | Vendor port/adaptado | Integración LSP compartida. | Autoridad LSP. |
| aflyx-tools | Vendor port + herramientas propias | Herramientas core y namespaces AflyxCode; incluye herramientas específicas como review. | Consolidar todas las herramientas aquí y en su registro común. |
| aflyx-codemode | Vendor port/adaptado | Code Mode en Rust. | Comparar contra tools/codemode legacy y conservar solo las diferencias útiles. |
| aflyx-git | Vendor port/adaptado | Git, snapshots, worktrees y VCS. | Autoridad Git/checkpoints. |
| aflyx-tui | Vendor port/adaptado | Se describe como port de packages/tui y consume /api y SSE vendor. | TUI principal; portar solo paneles propios que no existan. |
| aflyx-latex | Extensión propia | Renderizado LaTeX para terminal/UI. | Preservar como biblioteca opcional. |
| aflyx-merman | Extensión propia | Mermaid como celdas de terminal. | Preservar como biblioteca opcional. |
| aflyx-util | Vendor port/adaptado | Utilidades compartidas, rutas, logging y servicios base. | Reutilizar; no crear utilidades paralelas sin motivo. |

Los crates aflyx-review, aflyx-sandbox, aflyx-orchestration, aflyx-latex y aflyx-merman son las extensiones propias más claras en esta inspección. aflyx-backend y las extensiones de aflyx-server/aflyx-cli/aflyx-tools son capas de integración, no una segunda base vendor.

## 12. Dos ejecutables y rutas de ejecución actuales

### 12.1 Binario aflyxd — servidor legacy independiente

Origen: crates/aflyx/src/main.rs.

- Declara módulos propios de agente, herramientas, configuración, proveedores, router, almacenamiento, workspace, sandbox, automatización, MCP y servidor.
- Sus comandos son Serve, Doctor, Mcp, Acp y AcpProbe.
- Serve llama a crate::server::serve(cfg).
- El AppState de crates/aflyx/src/server.rs contiene Config, Store, ModelRouter, AutomationEngine, Workspace, Orchestrator, MCP manager y PTY pool propios.
- Su inicialización abre crate::store::Store, crea ModelRouter, AutomationEngine, Workspace y Orchestrator propios.
- Expone API legacy /v1, eventos/SSE y dashboard propio.

**Conclusión:** aflyxd no arranca el runtime modular vendor. Es una segunda implementación de servidor/agente con su propio estado y servicios. Sus capacidades deben migrarse al runtime vendor; no basta con cambiar el nombre del ejecutable.

### 12.2 Binario aflyx — CLI híbrida con bifurcación legacy/vendor

Origen: crates/aflyx/src/aflyx_main.rs.

- Declara todos los módulos legacy del paquete raíz, incluidos CLI, TUI, PTY, checkpoints, voice y agent_pool.
- use_local_cli() envía una lista de comandos a crate::cli::run().
- Entre los comandos legacy están new, port, reverse, diff, settings, checkpoint, lsp, agent, plugins, skills, status, capabilities, workflows, workflow-create, workflow-validate, workflows-export, workflows-import, approve, workflow-run, run-workflow, mcp-tools, mcp-call, disable, runs, events, providers, connect, pair, completions, acp-server, code, post y auth. models/stats con --json también usan la ruta local.
- Para otros comandos llama a aflyx_cli::main_with_argv(); el TUI normal se delega al CLI vendor, salvo AFLYX_LEGACY_TUI.
- La ruta local usa el cliente propio y endpoints /v1; la ruta modular usa runtime y endpoints /api.

**Conclusión:** aflyx no es aún un CLI unificado. Es un router entre dos CLIs y dos contratos de API. La lista use_local_cli() es una lista explícita de migración, no debe mantenerse como arquitectura definitiva.

### 12.3 Runtime vendor integrado

Ruta observada:

1. aflyx-cli::runtime::build() abre aflyx_storage::Database.
2. Construye aflyx_core::App.
3. Construye servicios default y aflyx_core::runner::Engine.
4. runtime::serve() llama a aflyx_backend::start().
5. aflyx-backend implementa el Backend de aflyx-server y expone las operaciones sobre el core y los dominios AflyxCode.

El crate raíz declara dependencia directa con aflyx-cli, pero no declara dependencias directas con aflyx-core, aflyx-backend, aflyx-server ni aflyx-storage. Esto confirma que el servidor raíz no está compuesto sobre el runtime modular.

### 12.4 Dos contratos HTTP

- Servidor legacy: rutas /v1/* definidas en crates/aflyx/src/server.rs y ampliadas por api_contract.rs/ext_compat.rs.
- Servidor modular: API /api/* definida por aflyx-server, operaciones generadas y Backend.
- Las extensiones de AflyxCode ya están montadas en el servidor modular: aflyx-server/src/orchestration.rs registra rutas /api/workflow, /api/task, /api/memory, /api/cron, /api/approval, webhooks y eventos de workflow.

La migración debe ser operación por operación: método, path, request, response, error, auth, permiso, streaming y persistencia. No mantener dos APIs activas como autoridades paralelas al final.

## 13. Inventario archivo por archivo de módulos legacy

Estados:
- **Destino vendor localizado:** existe un crate/servicio que debe ser autoridad; falta demostrar paridad completa con el módulo legacy.
- **Parcialmente integrado:** ya existe una extensión o ruta modular AflyxCode, pero faltan funciones del módulo antiguo o equivalencia demostrada.
- **Solo legacy:** la implementación inspeccionada sigue en el paquete raíz; debe migrarse, sustituirse o declararse obsoleta antes de retirarla.
- **Extensión propia:** no debe copiarse al vendor; debe integrarse como dominio/extensión AflyxCode.
- **No migrar literalmente:** el módulo contiene un comportamiento que contradice decisiones de producto o que requiere rediseño.

| Archivo legacy | Responsabilidad observada | Destino recomendado | Estado inicial |
|---|---|---|---|
| src/main.rs | Entry point aflyxd, config y comandos de daemon | aflyx-cli runtime + binario de producto | Solo legacy |
| src/aflyx_main.rs | Entry point aflyx y selector local/vendor | aflyx-cli | Solo legacy |
| src/acp.rs | Probe de proceso ACP externo | aflyx-cli/acp + aflyx-mcp/ACP según contrato | Destino vendor localizado |
| src/acp_server.rs | Servidor ACP v1 stdio y estado de sesión | ACP de aflyx-cli y runtime core | Parcial; comparar handshake/cancel/session |
| src/agent_loop.rs | Bucle LLM/tool-call, progreso y MOA | aflyx-core::runner, aflyx-core::coordinator y aflyx-tools | Solo legacy; MOA requiere port como extensión |
| src/agent_pool.rs | Pool de subagentes, estados, watchdog y mensajes | aflyx-core::agent/coordinator, tools::subagent y orchestration::tasks | Parcial; estados y mensajería requieren comparación |
| src/agent_tools.rs | Herramientas read/write/edit/shell/glob/grep/todo y permisos | aflyx-tools::tools + ToolContext + sandbox | Destino localizado; paridad pendiente |
| src/api_contract.rs | Contrato y registro de rutas legacy | aflyx-server::generated/router y extensiones API | Parcial; operación por operación |
| src/api_contract_generated.rs | Tabla generada de operaciones | aflyx-server::generated y assets/openapi.json | Destino localizado |
| src/automation.rs | Automatizaciones, aprobación y scheduler | aflyx-core::automation + aflyx-backend::automations | Parcial; comparar modelos y políticas |
| src/checkpoints.rs | Snapshots shadow-Git, rollback, prune y clear | aflyx-git::snapshot/worktree y checkpoints workflow | Parcial; verificar semántica y seguridad |
| src/cli.rs | CLI antigua, comandos propios y cliente de API | aflyx-cli::commands | Solo legacy; ruta de migración prioritaria |
| src/client.rs | HTTP client de API /v1 | aflyx-cli::client y aflyx-util HTTP | Solo legacy |
| src/config.rs | Configuración antigua del daemon y allowlists | aflyx-config + aflyx-schema | Solo legacy; migrar campos, no el parser a ciegas |
| src/context_engine.rs | Presupuesto de contexto y planificación de mensajes | aflyx-core::context_usage/compaction + server/context_plan + orchestration/context | Parcial |
| src/credentials.rs | Almacén local de perfiles y credenciales | aflyx-ai::credentials + vault/config | Solo legacy; revisar formato y migración segura |
| src/cron.rs | Parser cron y zonas horarias | aflyx-core::automation/time + aflyx-orchestration::cron | Destino localizado |
| src/dashboard.rs | Dashboard HTML y WebSocket de estado | aflyx-server::webui + aflyx-tui + eventos | Parcial |
| src/error.rs | Tipos de error del runtime legacy | aflyx-core::errors + aflyx-server::error | Solo legacy |
| src/ext_compat.rs | Rutas adicionales de compatibilidad y extensiones | aflyx-server::router/generated + handlers propios | Parcial; preservar solo rutas no cubiertas |
| src/extensions.rs | Descubrimiento de skills y manifiestos de plugin | aflyx-core::skills + aflyx-plugin + aflyx-mcp | Parcial |
| src/fuzzy.rs | Ranking difuso UTF-16 | aflyx-util/CLI/TUI donde corresponda | Pendiente de localizar equivalencia exacta |
| src/hooks.rs | Hooks de ciclo de vida con timeout | aflyx-core integrations/plugin lifecycle | Solo legacy; no se ha localizado paridad completa |
| src/keymap.rs | Catálogo de acciones y atajos | aflyx-tui::keymap/config | Destino vendor localizado |
| src/local_automation.rs | Workflow local, triggers, acciones y política | aflyx-orchestration::spec/workflows/graph + aflyx-backend scheduler | Parcialmente integrado |
| src/lsp.rs | Cliente LSP stdio y consultas | aflyx-lsp + aflyx-tools::tools::lsp | Destino localizado |
| src/mcp.rs | Servidor MCP workspace/workflows/skills | aflyx-mcp + core MCP + backend | Parcial |
| src/mcp_auth.rs | OAuth PKCE, trust y tokens MCP | aflyx-mcp::oauth | Destino localizado; comparar persistencia y trust |
| src/mcp_client.rs | Cliente MCP saliente, pool y conexiones | aflyx-mcp manager/pool/transport | Destino localizado |
| src/memory.rs | Memoria con consentimiento, tipos y detector de secretos | aflyx-orchestration::memory + core home_memory/session_search | Parcial; conservar consentimiento, scopes y filtros |
| src/models.rs | Tipos ChatRequest, Message, ToolSpec y Usage | aflyx-schema + aflyx-ai types/response | Solo legacy |
| src/monetization.rs | Licencias, facturación e integración de pagos | Dominio AflyxCode aislado; no hay equivalente vendor identificado | Extensión propia; comercialización abierta |
| src/orchestrator.rs | Cola de tareas, claim, heartbeat y finish | aflyx-orchestration::tasks + backend/server | Parcial; destino más completo ya existe |
| src/pairing.rs | Sincronización P2P de sesiones sobre TCP | aflyx-machine + aflyx-tunnel + almacenamiento de sesiones | Extensión/port pendiente; protocolo TCP propio no es OpenTunnel |
| src/platform.rs | Canales, webhooks, backend commands y updater | aflyx-cli upgrade, server webhooks y adaptadores propios | Parcial; dividir por dominio |
| src/plugin_bridge.rs | Compatibilidad de manifiestos de plugins comunitarios | aflyx-plugin + core plugins + SDK | Parcial |
| src/policy.rs | Bearer local, scopes y autorización API legacy | aflyx-core::permission/policy + aflyx-server auth + aflyx-sandbox | No migrar literalmente; unificar autoridad Zero Trust |
| src/prompt.rs | Triggers slash/@, ranking y referencias de archivos | aflyx-core::prompt/reference/project_context + CLI/TUI | Parcial |
| src/providers.rs | Cliente HTTP de proveedores, streaming y tool calls | aflyx-ai providers/protocols/client + core runner | Solo legacy; comparar adaptadores exclusivos |
| src/pty_pool.rs | Pool PTY propio | aflyx-persistent-pty + core pty + backend persistent | Parcial; no conservar dos pools |
| src/qr.rs | Generación QR de pairing | aflyx-cli pair/qr + aflyx-tunnel | Destino localizado |
| src/repo_map.rs | Símbolos, referencias y outline del repositorio | aflyx-core project/context + aflyx-tools search/LSP | Parcial; conservar análisis único si aporta |
| src/router.rs | Selección de proveedor/modelo y fallback | aflyx-ai catalog/route + aflyx-core runner | Solo legacy; comparar políticas manuales/fallback |
| src/sandbox.rs | Plan de aislamiento, allowlists y detección Termux | aflyx-sandbox | Parcial; la implementación nueva debe ser autoridad |
| src/secrets.rs | Adaptadores Bitwarden/1Password/secret-tool y caché | Vault/credentials + aflyx-orchestration::secrets | Parcial; mantener secretos fuera de memoria/logs |
| src/server.rs | Servidor /v1, AppState, handlers y scheduler | aflyx-server + aflyx-backend | Solo legacy como servidor; migrar handlers exclusivos |
| src/session_phases.rs | Máquina de estados de fases de sesión | aflyx-core::coordinator/session/inbox | Parcial |
| src/settings.rs | Configuración CLI, temas y opciones | aflyx-config + aflyx-cli + aflyx-tui::theme | Parcial |
| src/settings_catalog.rs | Catálogo local de proveedores/modelos y cuotas | aflyx-ai::catalog + aflyx-cli models | Destino localizado |
| src/skill_layer.rs | Skill Capability Layer: herramientas, hooks, setup, dependencias y runtime | aflyx-plugin + core skills + aflyx-tools; probablemente requiere extensión nueva | Extensión propia parcialmente sin integrar |
| src/store.rs | SQLite legacy: sesiones, tareas, workflows, memoria, eventos y jobs | aflyx-storage + aflyx-orchestration | Solo legacy como almacenamiento; migrar datos/semántica |
| src/supervisor.rs | PID, start/stop/status/logs del daemon | aflyx-cli service + aflyx-server service lifecycle | Destino vendor localizado |
| src/telemetry.rs | Exportación OpenTelemetry/OTLP y spans | aflyx-util tracing + observabilidad local | No migrar literalmente: exportación remota no puede activarse por defecto |
| src/tool_registry.rs | Catálogo lazy de herramientas y esquemas | aflyx-tools registry/ToolContext | Parcial |
| src/tools/api.rs | API interna para comandos de ingeniería | aflyx-cli commands + aflyx-tools | Solo legacy |
| src/tools/codemode.rs | Intérprete Code Mode Rust | aflyx-codemode + aflyx-core codemode | Duplicación potencial; comparar semántica y sandbox |
| src/tools/diffview.rs | Visor TUI de diffs Git | aflyx-review + aflyx-git + aflyx-tui | Parcial |
| src/tools/mod.rs | Módulo agregador de herramientas auxiliares | aflyx-tools/CLI | Solo legacy |
| src/tools/port.rs | Herramienta para planificar ports a Rust | aflyx-tools como herramienta de producto | Extensión propia |
| src/tools/reverse.rs | Análisis de binarios y extracción de datos | aflyx-tools como herramienta de producto | Extensión propia |
| src/tools/scaffold.rs | Creación de plugins y skills | aflyx-plugin + aflyx-cli plugin/skill | Parcial |
| src/tools/templates.rs | Plantillas de proyectos | aflyx-cli templates o crate de scaffolding | Solo legacy |
| src/tui.rs | TUI Ratatui antigua completa | aflyx-tui | Solo legacy; conservar únicamente vistas exclusivas |
| src/tui/anim.rs | Animaciones y microinteracciones | aflyx-tui graphics/theme | Extensión visual por portar si no existe |
| src/tui/images.rs | Imágenes y frames de vídeo en terminal | aflyx-tui graphics + aflyx-latex/merman cuando aplique | Parcial |
| src/tui/render.rs | Markdown y syntax highlighting | aflyx-tui rendering | Destino vendor localizado |
| src/tui/sidebar.rs | Sidebar, estado de daemon y agente | aflyx-tui app/state/attention | Parcial |
| src/tui/terminal.rs | Terminal persistente integrada | aflyx-tui terminal + aflyx-persistent-pty | Parcial |
| src/tui/trajectory.rs | Timeline de eventos /v1 | aflyx-tui event stream + aflyx-server SSE | Parcial |
| src/voice.rs | Captura Termux:API y base64 WAV | aflyx-ai media/transcription + adaptador de captura de plataforma | Extensión propia; dejar integración Termux para la fase de plataforma |
| src/workflow_authoring.rs | Autoría de workflows a partir de JSON del modelo | aflyx-orchestration::spec + core runner + revisión de política | Parcial |
| src/workflows_io.rs | Import/export YAML y validación | aflyx-orchestration::workflows/spec + server orchestration | Parcial |
| src/workspace.rs | List/read/write con límites y path resolution | aflyx-backend::fs + aflyx-sandbox::confinement + core project | Parcial |

Los paths anteriores son relativos a crates/aflyx/. El árbol contiene 73 archivos Rust en ese módulo, incluyendo submódulos tools y tui. La tabla identifica responsabilidad y destino; no sustituye el análisis de cada función, llamada y comportamiento límite.

## 14. Capacidades AflyxCode que ya están integradas en la base vendor

| Capacidad propia | Integración modular observada | Brecha que queda |
|---|---|---|
| Workflows durables | aflyx-orchestration + aflyx-server/orchestration.rs + aflyx-backend | Comparar triggers, autoría, import/export, aprobación y semántica de ejecución. |
| DAG visual y ejecución | aflyx-orchestration::graph + aflyx-backend::workflow_graph/workflows | Verificar todas las acciones, límites, cancelación, joins, loops y reanudación. |
| Tareas durables | aflyx-orchestration::tasks + rutas /api/task | Migrar consumidores y estados exclusivos del Orchestrator legacy. |
| Memoria FTS5/vectorial/híbrida | aflyx-orchestration::memory/vector + ruta /api/memory/hybrid | Integrar consentimiento, clasificación, scopes, expiración y políticas del legacy. |
| Contexto de proyecto | aflyx-orchestration::context + aflyx-server/context_plan | Conectar al flujo de agente sin crear un segundo planner. |
| Secretos de workflows | aflyx-orchestration::secrets y referencias de secretos en spec/graph | Integrar con vault y credenciales; nunca exponer valores en logs o prompts no autorizados. |
| Revisión de contratos | aflyx-review + aflyx-tools::tools::review + comandos CLI review | Extender resultados, evidencia y ejecución automatizada revisada. |
| Sandbox | aflyx-sandbox consumido por tools/server/backend | Auditar que toda ruta de ejecución use la misma política y falle cerrada. |
| Máquinas remotas | aflyx-machine + aflyx-backend + aflyx-tools | El crate declara ausentes iroh transport, peer links y worker pull mode. |
| Túneles remotos | aflyx-tunnel y comando pair --remote | Revisar autorización, identidad, exposición y resiliencia. |
| PTY persistente | aflyx-persistent-pty + backend Engine + endpoints vendor | Consolidar pty_pool legacy y dependencias del daemon externo. |
| MCP y plugins | aflyx-mcp + aflyx-plugin + core/plugins + tools | Integrar el bridge legacy y su catálogo de capacidades sin duplicar lifecycle. |

La presencia de una integración no significa que la capacidad esté terminada o verificada. El estado permanece “integrado parcialmente” hasta que los consumidores legacy se hayan migrado y los criterios se validen.

## 15. Brechas prioritarias y orden de migración

### B0 — Autoridad de runtime y estado

- Una sola instancia de App, runner, backend, base SQLite y autoridad de permisos.
- Retirar la dependencia de la ruta root Config/Store/ModelRouter/AppState como autoridad, después de migrar datos y handlers.
- Resolver el cruce entre API /v1 y /api; no duplicar sesiones ni eventos.
- Definir contratos internos versionados entre CLI, TUI, server y dominios AflyxCode.

### B1 — Ejecución de agentes y herramientas

- Migrar el bucle agent_loop al runner vendor.
- Portar MOA y características propias como estrategias/plugins del runner, no como un segundo bucle.
- Integrar AgentPool con coordinator, agentes, subagent tools y estados durables.
- Consolidar ToolContext, ToolRegistry, permisos, límites y sandbox.
- Mantener evidencias de ejecución, cancelación y revisión independiente.

### B2 — Datos, memoria y workflows

- Migrar Store y datos existentes a aflyx-storage/aflyx-orchestration sin pérdida ni doble escritura.
- Comparar memoria legacy con la implementación FTS5/vectorial; conservar consentimiento y filtros.
- Completar cron, automation, workflow_authoring, workflows_io, checkpoints y scheduler sobre un único motor.
- Asegurar approval, event sourcing, retry, compensación, rollback y reanudación.

### B3 — Seguridad y extensibilidad

- Unificar core permission/policy, aflyx-sandbox, autenticación del server y permisos de plugins/tools.
- Revisar hooks y Skill Capability Layer.
- Consolidar MCP/ACP, credenciales, secretos y plugins.
- No migrar el modelo de scopes legacy como autoridad paralela.

### B4 — Interfaces y experiencia

- Portar comandos únicos del cli legacy al aflyx-cli.
- Portar paneles, keybindings, imágenes, trajectory, terminal y animaciones que no existan en aflyx-tui.
- Integrar dashboard dentro del servidor/UI modular.
- Mantener tools port/reverse/templates como extensiones de producto cuando su utilidad sea aceptada.

### B5 — Capacidades propias adicionales

- Integrar canales, webhooks, updater y pairing mediante adaptadores explícitos.
- Completar capacidades de máquinas según el alcance elegido.
- Integrar voz con la capa multimodal y adaptadores de plataforma; no priorizar ahora wrappers Termux.
- Mantener monetización como dominio separado y sin decisiones comerciales implícitas.
- Preservar LaTeX/Mermaid como bibliotecas opcionales.

### B6 — Retirada de rutas antiguas

Solo después de la aceptación funcional:
- eliminar la bifurcación use_local_cli();
- retirar los módulos legacy ya reemplazados;
- retirar el servidor aflyxd y su API /v1 cuando todos sus consumidores tengan destino;
- retirar stores/config/providers duplicados;
- eliminar el segundo binario y cualquier servicio de compatibilidad solo cuando no rompa instalación, sesiones, migración de datos ni integraciones.

### Criterios obligatorios antes de retirar un módulo

1. Origen/licencia y destino documentados.
2. Todas las funciones públicas y consumidores identificados.
3. Paridad de comportamiento necesaria demostrada; diferencias no necesarias justificadas.
4. Una sola ruta de ejecución/estado/permisos.
5. Datos migrados con integridad, rollback y compatibilidad.
6. CLI/API/TUI/IDE actualizados.
7. Pruebas existentes revisadas y aceptación dinámica ejecutada solo en la fase autorizada.
8. No quedan referencias, importadores, rutas o scripts que dependan del módulo.
9. PR revisable y autorización del propietario para eliminar rutas antiguas.

## 16. Riesgos que no deben heredarse literalmente

- **Telemetría:** el módulo legacy describe exportación OTLP con opt-out. La decisión del producto es no tener telemetría por defecto. No migrar exportación automática; mantener observabilidad local y exportación manual/opt-in si se aprueba.
- **Permisos:** la política legacy es bearer + scopes de servidor de usuario único; no sustituye permisos por sesión, agente, herramienta, proyecto y recurso.
- **Sandbox:** un plan declarativo de aislamiento no demuestra aislamiento real. La ruta final debe consultar capacidades reales y detenerse si el nivel exigido no está disponible.
- **Memoria:** consentimiento y detector de secretos son útiles, pero el propio SECURITY.md advierte que no son DLP y que soft-forget no elimina WAL/snapshots/backups.
- **MCP:** configuración local y allowlists no equivalen a aislamiento de kernel. Los hijos heredan permisos del usuario salvo confinamiento adicional.
- **Pairing remoto:** el protocolo TCP propio, OpenTunnel y Machines no son intercambiables; conservar procedencia y límites de cada transporte.
- **Voz:** Termux:API es un adaptador de plataforma, no el sistema multimodal completo.
- **Monetización:** licencias/pagos están en el árbol, pero la comercialización sigue abierta; no activar ni diseñar planes/precios por inferencia.
- **Versiones:** el paquete 2.4.6 y contrato 2.4.3 deben tratarse como líneas distintas hasta reconstruir el commit de origen y comparar cambios.

## 17. Estado y límites de esta auditoría

- Base inspeccionada: integration3, SHA 49df9c3ffb1da3779f35036d6b69eba9cc43a226.
- Se identificaron los dos binarios, las rutas de entrada, la bifurcación CLI, los dos contratos HTTP, el runtime vendor y la extensión de orquestación.
- Se inspeccionaron los 73 archivos Rust del paquete raíz a nivel de módulo, responsabilidad y símbolos públicos principales.
- Se inspeccionaron manifiestos y puntos de integración de los crates principales.
- No se ha reconstruido todavía la procedencia archivo-por-archivo contra el commit upstream de sphinxid/ocd ni el tag oficial exacto de OpenCode.
- No se ha demostrado paridad funcional de cada método ni se han ejecutado pruebas.
- No se ha modificado código fuente, eliminado módulos, fusionado PRs, ni ejecutado builds/tests/CI/workflows.
- PR #1 permanece como PR de documentación; esta ampliación solo documenta hallazgos estáticos y no afirma que las brechas estén resueltas.

La auditoría de funciones internas continuará por los grupos B0–B6. Cada función se marcará con su firma, consumidores, efectos, permisos, persistencia, errores, comportamiento observable y destino. No se debe iniciar la retirada de código antes de completar esos registros.
