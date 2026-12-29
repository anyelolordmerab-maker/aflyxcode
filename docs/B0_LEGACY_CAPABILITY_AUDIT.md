# B0 — Auditoría exhaustiva de capacidades legacy frente al vendor

> **Registro histórico de la línea base anterior al corte vendor-only.** El código inspeccionado bajo `crates/aflyx/src` se archivó en `archive/legacy/crates-aflyx` en el commit `0ce787d237fcca6f7b08726eea3e9c83cf881062`; las rutas y estados descritos abajo son procedencia histórica, no código activo ni evidencia de ejecución actual. Los gaps funcionales que siguen abiertos continúan bloqueando la aceptación B0.

Fecha de auditoría estática: 2026-12-28. Rama de trabajo: `work/b0-runtime-unification-2026-12-27`. El inventario recursivo actual contiene **74 archivos** bajo `crates/aflyx/src`: 73 fuentes Rust y el archivo auxiliar `keybinds_rival.tsv`. Se incluyen ambos entrypoints (`main.rs` y `aflyx_main.rs`); ninguno debe confundirse con el runtime vendor.

## Alcance y criterio

Se inspeccionó el inventario de módulos Rust bajo `crates/aflyx/src` y se contrastaron los subsistemas relevantes con el runtime Rust vendor (`aflyx-core`, `aflyx-tools`, `aflyx-plugin`, `aflyx-mcp`, `aflyx-lsp`, `aflyx-git`, `aflyx-storage`, `aflyx-server`) y las extensiones Aflyx que ya usan ese runtime (`aflyx-orchestration`, `aflyx-backend`, `aflyx-runtime`).

Decisiones permitidas:

1. **Portar mejora:** el comportamiento legacy es mejor y el vendor carece de él; se integra dentro del subsistema vendor.
2. **Extensión nativa:** el vendor no ofrece esa capacidad y tiene valor de producto; se implementa dentro del runtime canónico, usando su App/Database/Engine/permisos/lifecycle.
3. **Paridad vendor:** no se mantiene una segunda implementación.
4. **No portar:** la función no mejora el producto, contradice una decisión de seguridad/producto o es una implementación inferior.
5. **Pendiente de evidencia:** no se elimina ni se declara paridad hasta completar comparación funcional y pruebas.

La auditoría es estática; no demuestra que las rutas estén activas en runtime ni que el código compile. No se ejecutaron builds, tests, clippy, benchmarks ni workflows.

## Cambios de portabilidad incorporados durante esta auditoría

| Capacidad | Integración actual |
|---|---|
| Cron con zonas IANA y UTC±HH:MM | `aflyx-orchestration::cron` normaliza la API de dominio y reutiliza `aflyx-core::automation::time`; no conserva un parser cron paralelo. |
| Workflows escritos por IA | Nuevo `aflyx-orchestration::authoring`: extrae JSON respetando cadenas/fences, usa `WorkflowSpec::parse` y exige `WorkflowSpec::validate` antes de devolver una spec. No persiste ni aprueba automáticamente. |
| Skill Capability Layer (SCL) | `aflyx-plugin::skill_capabilities` valida manifiestos, confinamiento, límites, hash SHA-256, firma Ed25519 opcional, trust por hash/scopes exactos y auditoría. `aflyx-core::runner::register_skill_capability_tools` descubre skills locales, crea `SkillCapabilityTool` y las añade al Registry; `aflyx-tools::tools::skill_capability` revalida el paquete y delega la ejecución al tool `shell` vendor, sujeto a Permission/Sandbox. La integración actual cubre **Tools locales**, no el lifecycle completo de Commands/Resources/Workflows/Hooks/Setup/Dependencies ni todos los orígenes community/plugin.
| ACP | El alias legacy `acp-server` se redirige al adaptador ACP real del CLI vendor. El antiguo `acp_server.rs` solo devolvía el prompt recibido y no ejecutaba un agente; no se porta. |
| Entornos de sesión | Persistencia vendor KV, recuperación y limpieza en eliminación; importador semántico idempotente para `session_environment`. |
| Automatización shell | Allowlist de entorno host, timeout, terminación del árbol, serialización por runtime, revalidación de estado y pausa tras fallo dentro del executor vendor. |
| MCP/workflows | Un dispatcher común para HTTP y MCP; cada Runtime mantiene un solo Engine. |
| Importación legacy | Archivo de recuperación no destructivo e importadores semánticos para tareas, workflows, memorias, eventos y entornos de sesión. |

## Matriz de todos los módulos legacy inspeccionados

| Módulo legacy | Capacidad encontrada | Contraste / decisión B0 |
|---|---|---|
| `acp.rs` | Cliente ACP de diagnóstico para iniciar un agente externo. | Mantener solo como adaptador/probe si el CLI vendor no ofrece la misma utilidad; no crear runtime ACP propio. El vendor ya incluye ACP v1 completo. |
| `acp_server.rs` | Servidor JSON-RPC mínimo con sesiones en memoria; `session/prompt` devuelve el texto, no llama al modelo. | **No portar**; no es un agente funcional. Alias `acp-server` ahora dirige al ACP vendor real. |
| `agent_loop.rs` | Loop de tool calls, progreso, MoA, arena, equipos y ejecución por objetivo. | Loop, llamadas, eventos y coordinación existen en Runner/Coordinator/Subagent/Inbox. El loop legacy depende de ModelRouter y ToolRegistry propios; no portarlo. MoA/arena/team son estrategias heurísticas adicionales, pero no hay evidencia comparativa de que superen la delegación vendor; no bloquean B0 y solo se reconsideran como estrategias del Coordinator tras benchmark reproducible. |
| `agent_pool.rs` | Máquina de estados de subagentes, mensajes, parked/resume, notificaciones y persistencia JSON. | Vendor ya tiene subagent tools, child Sessions, durable Inbox, Coordinator y Jobs. El pool legacy ejecuta llamadas HTTP `/v1/chat` en threads propios y persiste snapshots JSON, sin compartir Runner/permissions/Database. `stop()` solo marca Killed; no cancela el hilo ni el request HTTP. **No portar**; migrar cualquier estado útil a sesiones/inbox vendor y retirar. |
| `agent_tools.rs` | Herramientas read/write/edit/shell/glob/grep/patch/webfetch/todo/skill y allowlists. | Vendor Registry/Tools/Permission/Location ya son autoridad. Portar únicamente una semántica específica que no tenga equivalente; eliminar dispatcher legacy después de migrar consumidores. |
| `api_contract.rs` | Endpoints de compatibilidad OpenCode 2.4.3. | Vendor deriva de OpenCode 2.4.6 y tiene su propio API. Mantener compatibilidad documentada en el servidor vendor, no un router legacy. Verificar desviaciones 2.4.3/2.4.6 antes de retirar contratos públicos. |
| `api_contract_generated.rs` | Esquemas generados de API legacy. | Regenerar desde el contrato canónico del servidor si hay consumidores; no mantener una segunda fuente de verdad. |
| `aflyx_main.rs` | Entry point del binario `aflyx`; decide entre CLI legacy y `aflyx-cli` vendor mediante `use_local_cli`, y traduce un subconjunto de aliases en `map_core_args`. | La delegación vendor es parcial. Siguen en CLI local `new`, `port`, `reverse`, `diff`, `settings`, `checkpoint`, `agent`, `plugins`, `skills`, `status`, `capabilities`, `mcp-tools`, `mcp-call`, `events`, `providers`, `pair`, `completions`, `code` y `post`; `models/stats --json` y root help también permanecen legacy. `tui` usa vendor salvo override AFLYX_LEGACY_TUI. `plugins` sigue como adaptador de importación en CLI local, pero ahora escribe MCP/skills en raíces de configuración vendor; no es un runtime ni un catálogo PluginHost. |
| `automation.rs` | Scheduler legacy basado en Store y ejecución de procesos. | Reemplazado por vendor Automations y Workflow Scheduler Aflyx. Las garantías shell útiles se portaron al executor vendor. |
| `checkpoints.rs` | Snapshots shadow-Git del workspace con rollback. | Vendor `aflyx-git::Snapshots`, worktrees y VCS cubren la responsabilidad. No crear un segundo repositorio Git oculto. Verificar diferencias de UX/retención antes de eliminar el consumidor legacy. |
| `cli.rs` | Comandos y aliases de producto antiguos. | CLI vendor ya incluye workflow/task/memory/cron/MCP/ACP/plugin/session/security. Aliases de workflow CRUD/bundle import-export, `acp-server`, `connect`→`auth login`, `approve`→`workflow approve` ya redirigen al CLI vendor; `auth` también usa el CLI vendor directamente. Los pending approvals se distinguen como `workflow approval-approve/approval-deny`. `plugins` sigue temporalmente en el CLI local como importador de compatibilidad: escribe `mcp.servers` en JSONC vendor con `disabled=true` y marcador de procedencia; no se integra aún en PluginHost ni se ejecuta. `lsp` usa el cliente LSP nativo vendor. |
| `client.rs` | Cliente HTTP local con bearer token. | El CLI vendor tiene cliente/connection y el producto comparte Runtime; solo conservar un cliente de protocolo si un frontend externo lo necesita. |
| `config.rs` | Config TOML legacy: servidor, DB, workspace, providers, budgets, automatización, MCP. | `aflyx-config` es autoridad. Migrar valores y precedencia; no cargar ambos sistemas en paralelo. |
| `context_engine.rs` | Estimación de tokens, presupuesto, selección y conservación de mensajes/context files. | Vendor ContextUsage/Compaction/Runner es más profundo y conectado al provider. La preservación de fuente es requisito, pero no justifica duplicar el planner; comparar edge cases antes de descartar. |
| `credentials.rs` | Perfiles de credenciales en archivo 0600, máscaras, import/export y prioridad de fuentes. | Vendor Integrations/Credentials/Vault es autoridad. Migrar perfiles y referencias; revisar que export/import y permisos de archivos tengan paridad. |
| `cron.rs` | Cron 5 campos con IANA, UTC offsets y DST. | Ya reutiliza `aflyx-core::automation::time` desde `aflyx-orchestration::cron`; parser legacy no se conserva. |
| `dashboard.rs` | Dashboard HTML y WebSocket de eventos del daemon. | Vendor Server + Web UI son base; confirmar si hay panel/stream de estado local que no esté cubierto. Si aporta UX, integrarlo como frontend del mismo backend, nunca otro servidor/estado. |
| `error.rs` | Tipos de error HTTP legacy. | Usar errores del servidor vendor y errores tipados de cada dominio. Traducir solo en la frontera de compatibilidad. |
| `ext_compat.rs` | Endpoints de producto Aflyx adicionales: sesiones, timeline, artifacts, conectores, webhooks y estado extendido. | No asumir paridad por compartir nombres. Cada ruta debe mapearse a endpoint/servicio vendor; las operaciones exclusivas se portan como handlers de `aflyx-server` usando NativeBackend/App. Este es uno de los gaps principales aún abiertos. |
| `extensions.rs` | Descubrimiento de skills y manifiestos declarativos de plugins. | Vendor Skill discovery y PluginHost son autoridades. SCL Tools locales ya se registran en Runner; el resto de capacidades declarativas requiere lifecycle seguro. No mantener otro catálogo ni loader legacy. |
| `fuzzy.rs` | Ranking fuzzy UTF-16 y normalización Unicode. | Vendor TUI/search/utilidades tienen búsqueda propia. Portar solo si pruebas comparativas demuestran mejor ranking/compatibilidad UTF-16; pendiente de benchmark, no justifica un módulo paralelo. |
| `hooks.rs` | `hooks.json` con fases SessionStart/PreToolUse/PostToolUse/Stop, argv-only, timeout y deny por stdout. | Vendor Plugins ya dispone de lifecycle hooks con eventos y contexto. El executor legacy ejecuta comandos externos sin autorización explícita por sesión ni sandbox; no se porta. Si se requiere compatibilidad, traducir la configuración a PluginHost/ShellService y exigir Permission/Sandbox vendor antes de ejecutar. |
| `keymap.rs` | Keybindings TUI legacy. | Vendor TUI/CLI owns input; migrar solo keybindings no representados por config vendor. |
| `local_automation.rs` | DAG/acciones argv, deadlines, triggers, file fingerprint, límites de salida, allowlist de ejecutables/Termux y kill de procesos. | El DAG y las acciones se integraron en `aflyx-orchestration`/Backend vendor; no conservar `local_automation::execute`. Se recuperó el allowlist exacto Termux con `allowedTermuxCommands` (vacío por defecto). Sigue pendiente la paridad de `allowed_executables`: SandboxConfig vendor ahora usa `allowCommands=[]` por defecto y deniega Process/shell hasta allowlist explícita. Los policy.json existentes con `*` siguen siendo permisivos; el adapter todavía no expone el fallback `degraded`/`notes`, por lo que no declarar paridad de seguridad completa. |
| `lsp.rs` | Cliente JSON-RPC LSP y fallback textual simple. | Vendor `aflyx-lsp` tiene Manager/clients persistentes y herramienta LSP. El fallback antiguo no es mejor; retirar después de migrar comandos. |
| `main.rs` | Binario `aflyxd` con subcomandos Serve, Doctor, Mcp, Acp y AcpProbe. | `aflyxd serve` sigue abriendo el Store/servidor legacy y registrando `ext_compat`/`api_contract`; `aflyxd mcp` usa un Runtime/Engine propio de ese proceso, no el del servidor HTTP; `aflyxd acp` usa el servidor ACP legacy que solo devuelve prompts. Migrar rutas/transportes y convertir el binario en cliente autenticado o shim; retirar solo tras paridad. No borrar el binario `aflyx`. |
| `mcp.rs` | Servidor MCP entrante con workspace/workflow tools. | Usa `aflyx-runtime` y el Engine canónico dentro de su propio proceso; no abre Store legacy. Pero `aflyxd mcp` es un proceso separado del servidor HTTP y crea su propio Runtime, por lo que todavía incumple la regla de cliente autenticado del servidor canónico. Además faltan principal explícito y autorización por sesión/Location. |
| `mcp_auth.rs` | OAuth 2.1 PKCE, state CSRF, trust por servidor+hash de manifiesto y scopes. | OAuth discovery RFC 9728/8414/OIDC, callback, PKCE y refresh ya son vendor. El TrustStore legacy guarda scopes pero `is_trusted()` solo compara servidor+hash y no los aplica; no portar. El trust vendor usa Permission por herramienta y fingerprint que combina contrato + identidad no secreta del servidor (command/URL, nombres de env/headers y hash del manifiesto importado); cambios de esos campos exigen nueva aprobación. El hash no cubre todavía todos los archivos del paquete, por lo que un cambio de código con manifiesto/config idénticos sigue pendiente. No existe TrustStore paralelo. |
| `mcp_client.rs` | MCP saliente lazy, conexiones reutilizadas, idle reap y herramientas paginadas. | Vendor `aflyx-mcp::McpManager/McpPool` es autoridad. Comparar límites/idle cleanup y migrar solo diferencias útiles. |
| `memory.rs` | Tipos de memoria explícitos, drafts validados y perfil de memoria. | Migradores Aflyx usan memoria vendor y su storage. Revisar validación de draft/consentimiento como política del dominio, no como Store nuevo. |
| `models.rs` | Tipos de chat/modelo propios. | Vendor `aflyx-ai` y schema son fuentes canónicas; no duplicar DTOs internos. |
| `monetization.rs` | Licencias Ed25519, pagos QvaPay/facturación y comisiones marketplace. | No es requisito del runtime B0 y la comercialización sigue abierta. No portar ni añadir pagos/telemetría comercial sin decisión de producto explícita. |
| `orchestrator.rs` | Cola de tareas, claims, heartbeat, budget y estados. | Migrado a tareas vendor `aflyx-orchestration`/Database; verificar consumidores y eliminar Store viejo al final. |
| `pairing.rs` | Sync P2P TCP propio con token y JSONL; handshake envía token en texto claro y no usa TLS ni integridad autenticada. | Vendor Machines/transfer/worktree son autoridad. El protocolo propio es inferior y añade superficie; no portar. |
| `platform.rs` | Webhook HMAC, notificaciones de canales, backend commands y updater. | Webhook se integra con workflow server; canales/updater son capacidades de distribución/integraciones, no B0 runtime. Mantener como candidatos de extensión tras comparar con integrations vendor. |
| `plugin_bridge.rs` | Traducción de manifests comunitarios a MCP/skills; el CLI local lo invoca como importador. | Ahora escribe MCP local disabled en `mcp.servers` JSONC canónico mediante `aflyx_config::jsonc_edit`, con marcador `aflyxCommunityPlugin` preservado por schema y aflyx-mcp. `check` es read-only, `update` deshabilita y `rm` elimina solo entradas marcadas. No ejecuta JS ni crea runtime; aún falta mover el comando al CLI vendor/PluginHost y retirar el adaptador local. |
| `policy.rs` | Bearer token y scopes coarse para API legacy. | Vendor server/permission policy es autoridad y más granular. No portar el modelo coarse. |
| `prompt.rs` | Slash commands, mentions, rangos de archivos y fuzzy completions. | Vendor Prompt/CLI/TUI/Runner ya resuelve comandos y contexto. Falta comparar mentions/rangos; cualquier gap debe integrarse en vendor prompt/attachment. |
| `providers.rs` | Cliente HTTP provider, streaming SSE, tool calls y costes. | Vendor `aflyx-ai` transport/catalog/provider adapters es autoridad; no duplicar HTTP clients ni router. |
| `pty_pool.rs` | Pool PTY con ring buffer y lectura/escritura. | Vendor App/PTYs/PersistentPty y ShellService son autoridad; no mantener pool legacy. |
| `qr.rs` | Generación QR para pairing. | No aporta valor sin protocolo de pairing aprobado; no portar el pairing custom. |
| `repo_map.rs` | Parser heurístico de símbolos y outline. | Vendor project index/symbol/search tiene mejor arquitectura; parser textual legacy no sustituye AST/LSP. No portar sin evidencia de mejora. |
| `router.rs` | Selección y fallback de modelos legacy. | Vendor Models/AI routing/Provider reload es autoridad. No duplicar routing. |
| `sandbox.rs` | Plan heurístico bwrap/sandbox-exec y allowlist de hosts. | Vendor `aflyx-sandbox` y policy son autoridad; el planner antiguo no prueba aislamiento real. No portar un fallback que pueda dar falsa seguridad. |
| `secrets.rs` | Fetch desde Bitwarden, 1Password y secret-tool con allowlist y caché TTL. | Portado a `aflyx-orchestration::secrets`: argv fijo por provider, validación de referencia, entorno reducido, timeout de 10 s, salida máxima 64 KiB, TTL 30 s, sin stderr en errores y redacción existente. Las llamadas se ejecutan en spawn_blocking. |
| `server.rs` | Servidor HTTP legacy y rutas de producto. | Sustituido por `aflyx-server` + `aflyx-backend`; migrar rutas exclusivas, luego retirar servidor. |
| `session_phases.rs` | Estado UI efímero: cola/stash, aprobación, tabs, rewind/redo, agent/model variants y preferencias. | Vendor Sessions/Inbox/Forms/Permissions/TUI y durable events son autoridades. No persistir todo este estado en un segundo Store; mapear solo interacciones UX que falten al TUI vendor. |
| `settings.rs` | Config por capas, temas, preferencias UI y validación. | Vendor config schema/fold y TUI config son autoridades. Migrar settings y temas útiles; retirar archivos/config legacy duplicados. |
| `settings_catalog.rs` | Catálogo de providers/models y parser de cuota. | Vendor Models/Catalog/UsageLimits es autoridad. Portar solo proveedores/modelos que realmente falten, no mantener catálogo duplicado. |
| `skill_layer.rs` | SCL: tools/commands/resources/workflows/hooks/setup/deps, namespaces, firma, hash trust y auditoría. | La categoría Tools de skills locales ya está conectada: Runner registra `SkillCapabilityTool`, que vuelve a validar el hash y ejecuta mediante el Shell tool vendor con Permission/Sandbox. No se porta el executor legacy. Quedan fuera del lifecycle ejecutable Commands/Resources/Workflows/Hooks/Setup/Dependencies y los orígenes no locales; publisher identity/key pinning también sigue abierto. |
| `store.rs` | SQLite legacy de sesiones, tareas, workflows, eventos, credenciales y settings. | Importadores semánticos y archivo no destructivo. No es una autoridad en el producto final; retirar después de migración/consumidores. |
| `supervisor.rs` | PID file, start/stop/status/logs del daemon. | Vendor CLI service/runtime lifecycle es autoridad. Integrar únicamente UX faltante sin supervisor alternativo. |
| `telemetry.rs` | Exportación OTLP/OpenTelemetry. | **No portar**: la decisión del producto es sin telemetría por defecto. Diagnóstico y auditoría locales no deben enviar datos. |
| `tool_registry.rs` | Catálogo lazy de schemas, discovery y deny. | Vendor Registry/ToolDefinition/Plugin transforms es autoridad. Comparar coste de carga; si falta lazy schema, implementarlo en Registry vendor. |
| `tools/api.rs` | Fachada para herramientas de port/reverse/diff/templates/plugins/skills. | Migrar solo comandos que sigan siendo parte del producto; no conservar fachada/dispatcher. |
| `tools/mod.rs` | Agregador de módulos api/codemode/diffview/port/reverse/scaffold/templates; no registra por sí mismo runtime ni tools. | No requiere port como subsistema. Retirar junto con los consumidores legacy; auditar cada hijo por separado (filas anteriores). |
| `tools/codemode.rs` | Intérprete DSL de Code Mode en Rust, con límites de pasos/output/tool calls. | Vendor `aflyx-codemode` ya es un intérprete Rust de un subset de JavaScript, con AST/parser, tipos, catálogo, límites, replay/journal y host de herramientas; Bun es una extensión opcional del modo full, no un requisito para el intérprete base. La DSL legacy (let/if/for/print) es mucho más limitada y no aporta una mejora demostrada. **No portar**. |
| `tools/diffview.rs` | Parser/render unificado y side-by-side. | Vendor TUI/diff tools y Git son autoridades. Portar solo renderer si se demuestra mejor UX/precisión; no duplicar git diff parser. |
| `tools/port.rs` | Wrapper de `rust-anything` para planificar ports. | Utilidad de desarrollo opcional, no runtime. Puede ser plugin/tool independiente, no B0. |
| `tools/reverse.rs` | Identificación básica de binarios, headers y strings. | Utilidad especializada ausente del core vendor; no es mejora del runtime agente por sí sola. Candidato a plugin opcional de análisis binario, no al core. |
| `tools/scaffold.rs` | Generación de skeletons de plugins/skills. | Vendor CLI/plugin SDK gestiona plugins, pero scaffold UX puede faltar. Portar como comando del CLI vendor después de asegurar el formato de manifiesto final. |
| `tools/templates.rs` | Plantillas offline para CLI/API/daemon/MCP/TUI. | No debe generar servidores/runtimes paralelos al producto; puede vivir como plantilla de proyecto externo en CLI si sigue siendo deseado. |
| `tui.rs` | TUI completa legacy con paneles, tabs, dialogs y settings. | Vendor `aflyx-tui` es la TUI principal. No mantener dos TUI. Portar diferencias UX específicas tras comparación visual/funcional. |
| `tui/anim.rs` | Animaciones de TUI. | Componente de presentación; integrar solo si vendor TUI carece de equivalente y no perjudica Termux. |
| `tui/images.rs` | Imágenes/video frames/OCR y protocolos Kitty/iTerm2/Sixel. | Vendor attachments/media/video y TUI; comparar capacidades de render terminal. Gap potencial de inline image preview, no otro TUI. |
| `tui/render.rs` | Renderizado de componentes TUI. | Vendor TUI renderer es autoridad; no portar renderer completo. |
| `tui/sidebar.rs` | Sidebar de sesiones y navegación. | Vendor TUI/session list es autoridad; portar solo información Aflyx útil que falte. |
| `tui/terminal.rs` | Integración de terminal TUI. | Vendor PTY/ShellService/TUI es autoridad. |
| `tui/trajectory.rs` | Visualización de trayectoria/estado del agente. | Vendor events/steps/tool outputs pueden soportar esto; gap UX a evaluar dentro de vendor TUI. |
| `voice.rs` | Grabación WAV mediante Termux:API. | Capacidad Android específica, no está demostrado que vendor tenga captura local equivalente. Candidato a adaptador Android opt-in; no introducir permiso/micrófono genérico ni bloquear otros targets. |
| `workflow_authoring.rs` | Extrae JSON de respuesta LLM y valida spec. | Portado a `aflyx-orchestration::authoring`, usando parser/validator canónico. Falta conectar al flujo de creación asistida del CLI/API/agent. |
| `workflows_io.rs` | Bundle YAML import/export. | Portado a `aflyx-orchestration::workflow_io`: YAML v1 legacy y YAML v2 vendor se importan al dominio canónico; exporta v2 con DAG/vars/secrets. Import deduplica specs, siempre crea deshabilitado y sin aprobación. CLI aliases `workflows-export/import` usan los nuevos endpoints vendor; no conservar el Store legacy. |
| `workspace.rs` | FS workspace con límites de tamaño y path confinement. | Vendor Location/Filesystem/Permission/Sandbox es autoridad; el MCP legacy usa Location, pero falta completar autorización y protección TOCTOU descriptor-relative. |

## Inventario detallado de rutas legacy `/api/ext`

El router legacy publica solo `/api/ext` y `/api/ext/{*tail}`, pero su dispatcher contiene estos grupos funcionales. Se clasifican por comportamiento, no por el nombre de la ruta.

| Grupo de rutas | Funciones antiguas | Destino / decisión vendor-first |
|---|---|---|
| Sessions | status, read/unread, archive-all, side conversations, resume, timeline, reminders, compaction preview, references, instructions, import | Vendor Sessions/Events/Inbox/Instructions/Compaction son base. Revisar read/unread, side conversations y reminders como posibles gaps durables. Import debe usar el importador vendor y preservar procedencia. |
| Connectors / OAuth | listar, añadir, eliminar, cuentas, auth, completar/cancelar OAuth, importar | Vendor Integrations + Credential store + OAuth flows. No mantener manager de conectores legacy; portar solo esquemas/providers que falten. |
| Marketplace | listar plugins/sources, añadir sources, instalar/eliminar plugin, confianza | Vendor PluginHost/SDK/Plugin CLI. Marketplace de terceros requiere firmas, procedencia, licencias y revisión; si se implementa, debe administrar paquetes del vendor, no ejecutar el bridge legacy. |
| MCP | iniciar/completar OAuth y trust hash/scopes | OAuth ya cubierto por `aflyx-mcp`; revisar únicamente la política de trust por hash/scopes y representarla en permisos vendor. |
| Webhooks | recepción y verificación HMAC | Integrar con triggers Webhook del Workflow Scheduler y policy del servidor; no otro webhook dispatcher. |
| Channels / IM | envío a canales, bots, mensajes | No existe paridad demostrada con el runtime base; convertir en integrations/plugins opt-in con secretos del vault, consentimiento y rate limits. |
| Backends / updater | backend command metadata y consulta de actualización | Toolchain adapters y updater del CLI vendor. No incorporar un updater/installer legacy al runtime. |
| Licenses / billing / commissions | licencias Ed25519, invoices, QvaPay, balance, callbacks y comisión marketplace | No portar al B0: decisión comercial abierta. Si se decide comercializar, separar en servicio/integración, nunca en el core agente. |
| Secrets | fetch desde proveedores externos | Gap real respecto a SecretRef env/file. Portar como fuente tipada al resolver vendor con allowlist, timeout, redacción y cache TTL. |
| Telemetry | flush OTLP | No portar; producto sin telemetría por defecto. |
| Memory / context / metrics | perfil de memoria, archivos de contexto, insights de métricas | Memoria/Instructions/ContextUsage/diagnostics vendor. Revisar métricas locales sin exportación; no portar un metrics store. |
| Remote pairing | listar, emparejar, quitar dispositivos y auth remota | El protocolo antiguo no es wire-compatible con iroh. No portar; usar Machines/transfer/worktree vendor. |
| Voice | transcripción y speech synthesis | Capacidad multimodal opcional. Vendor AI/media debe ser base; captura Termux:API solo adaptador Android opt-in, con permiso explícito. |
| Search / code review | búsqueda, listar PRs y publicar comentarios | Vendor search/Review/GitHub integration. No añadir token/GitHub client paralelo. |
| Worktrees / changes / FS | crear/listar/eliminar worktrees, status/diff, write bytes, glob/grep/apply patch | Vendor Git/Worktree/Filesystem/Tools. El MCP filesystem sigue necesitando cierre TOCTOU y permisos por Location. |
| Agents / orchestration | listar agentes, MoA, team, arena, goals, mensajes | Vendor Agents/Coordinator/Goals/Inbox. MoA/team/arena son estrategias candidatas solo si la evaluación demuestra mejor resultado que el scheduler/coordinator existente. |
| Workflows | author, tareas y automatización observations/recommendations | Authoring validado ya portado; ejecución/DB vendor. Observations/recommendations deben ser extensiones del workflow scheduler si demuestran utilidad y no cambian aprobación automática. |
| Settings / credentials | modelos, API keys, credenciales, import | Vendor Config/Models/Integrations/Credentials. Migrar configuración y secretos; nunca importar claves como texto en logs o memoria. |
| Skills | curator, learn, capabilities y trust | Vendor Skills/PluginHost; SCL primitives ya portadas. Curator/learn deben producir propuestas revisables, nunca instalar/autorizar automáticamente. |

## Gaps de portabilidad que bloquean el cierre de B0

Estos son los únicos candidatos que deben seguir recibiendo trabajo antes de declarar B0 terminado:

1. **SCL — completar alcance, no conexión básica:** la categoría Tools de skills locales ya se descubre, registra en Runner Registry y ejecuta mediante `SkillCapabilityTool` → Shell tool vendor con Permission/Sandbox y revalidación del paquete. Falta definir lifecycle seguro para Commands/Resources/Workflows/Hooks/Setup/Dependencies, integrar orígenes community/plugin y autenticar publisher keys; el manifiesto nunca puede concederse permisos a sí mismo.
2. **MCP trust policy:** resuelto. OAuth PKCE permanece en `aflyx-mcp`; la identidad de permisos por herramienta ahora incluye SHA-256 del contrato, por lo que un cambio de schema/description genera un nuevo permiso en el sistema vendor.
3. **Hooks de compatibilidad:** resuelto como no-port. El modelo PluginHost vendor ya existe; el executor legacy lanza procesos externos sin permiso explícito ni sandbox, por lo que no es una mejora. No se debe ejecutar `hooks.json` automáticamente. Solo reconsiderar un adaptador si existe un flujo de consentimiento y ejecución a través de Permission/Sandbox/ShellService vendor.
4. **Secret providers externos:** ya integrados como fuentes tipadas de SecretRef (Bitwarden/1Password/secret-tool) con argv fijo, entorno allowlist, timeout, salida limitada, TTL y redacción. Pendiente: probar en cada plataforma/gestor real y verificar el comportamiento de cancelación de procesos hijos.
5. **Agentes:** resuelto como no-port para AgentPool. Vendor child Sessions/Inbox/Coordinator/Jobs comparte Runtime y Database; el pool legacy usa HTTP `/v1/chat`, threads y snapshots JSON paralelos, por lo que es inferior. MoA/arena/team son estrategias heurísticas sin evidencia comparativa; quedan fuera de B0 hasta benchmark y decisión de producto.
6. **Code Mode Rust reducido:** resuelto como no-port. El intérprete vendor ya está implementado en Rust y soporta un lenguaje más amplio; la DSL legacy no añade capacidades ni seguridad demostrables.
7. **Rutas API exclusivas:** enumerar cada ruta de `ext_compat.rs` y `api_contract.rs`, mapearla a un servicio vendor y portar solo las operaciones sin equivalente a `aflyx-server`/NativeBackend.
8. **Filesystem MCP:** lectura y listado ya usan handles/descriptor y verificación de identidad, con fail-closed en targets no soportados; falta cerrar autorización explícita por sesión/Location y verificar `/proc/self/fd` en dispositivos Android físicos.
9. **Consumers/data cleanup:** migrar consumidores de memoria/eventos/config/credenciales y sesiones; retirar legacy DB/daemon/CLI/server una vez paridad y migración demostradas.
10. **Compatibilidad de datos:** formas y permisos históricos que no tienen equivalente durable no se convierten en aprobaciones o forms activos. Se conservan en archivo recuperable con procedencia.

## No portar al runtime canónico

- Telemetría OTLP por defecto.
- Monetización/pagos/marketplace financiero sin decisión comercial explícita.
- Protocolo P2P custom no compatible con iroh.
- Sandboxing heurístico legacy cuando vendor tiene un subsistema de sandbox con contratos más fuertes.
- Shadow-Git checkpoint store, PTY pool, router/providers, Store, servidor HTTP, TUI o permission system paralelos.
- ACP server legacy que no ejecutaba el modelo.
- Código muerto o módulos no conectados solo porque existen.

## Criterio de cierre

B0 solo puede marcarse completo cuando los gaps anteriores estén resueltos o documentados como no-portables con evidencia, los consumidores legacy hayan migrado, los datos estén archivados/importados, el binario `aflyx` use un solo Runtime/Engine/Database y no exista autoridad legacy paralela. La validación consolidada se ejecutará una sola vez al final, con autorización expresa; este documento no equivale a validación.


## B0.18 — Trust MCP ligado al contrato de herramienta

Cada `McpTool` calcula un SHA-256 estable de servidor, nombre, descripción, input/output schema y flags de ejecución. El hash forma parte del action y resource de `ToolContext::permission`; las decisiones se guardan en el Permission system vendor. Cambiar el contrato cambia la identidad de permiso y fuerza aprobación nueva; no se mantiene un TrustStore legacy separado. El test de regresión cubre estabilidad y cambio del hash, pendiente de ejecución en la validación final.


## B0.19 — Bundle YAML sobre WorkflowSpec vendor

Se portó la compatibilidad de YAML sin mantener el antiguo executor/Store. La importación acepta bundles v1 (linear legacy) y v2 (WorkflowSpec vendor), valida cada spec con el validator canónico, normaliza `enabled=false`, deduplica por spec+directory y crea solo workflows deshabilitados/no aprobados. La exportación produce v2 con el spec completo, incluido DAG, variables y referencias a secretos. El CLI vendor ofrece `workflow export-yaml`/`import-yaml`; los aliases antiguos conservan su semántica YAML.
