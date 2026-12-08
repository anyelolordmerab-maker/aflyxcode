# AflyxCode v0.11 — runtime local, supervisor de procesos y clientes

Este paquete es una primera implementación fuente del plano de control de AflyxCode; aún requiere compilación y pruebas de integración. No es todavía el IDE completo ni el harness equivalente a DSH/VS Code: es una base real de servidor, persistencia, enrutamiento de modelos y automatización con aprobación explícita.

## Incluye

- `aflyxd serve`, `aflyxd doctor` y servidor MCP local `aflyxd mcp` (stdio).
- API HTTP: `/health`, `/v1/status`, `/v1/chat`, `/v1/automations`, workspace files/read/write y `/v1/tasks` con claim/heartbeat/complete.
- SQLite con WAL: sesiones, mensajes, eventos, uso/coste, automatizaciones, ejecuciones y DAG de tareas con leases de workers.
- Adaptadores HTTP nativos para OpenAI-compatible, Anthropic Messages y Gemini generateContent.
- Router por prioridad con fallback solo ante errores reintentables.
- Presupuesto diario, límite por petición, registro de tokens y coste estimado.
- Scheduler dentro del mismo proceso `aflyxd`; no necesita un servicio de terceros.
- Workflows locales declarativos con triggers manuales, startup, intervalo y `file_changed` por polling persistente limitado, y acciones de proceso argv-only, escritura/copia de archivos, espera y adaptador Termux:API bajo allowlist explícita.
- Persistencia de workflows y ejecuciones, aprobación separada, bloqueo SQLite global de una ejecución local simultánea entre workflows, scheduler heredado y MCP (adecuado para teléfonos de recursos limitados) y captura de salida limitada.
- MCP server basado en el SDK Rust oficial `rmcp`, con lectura/listado confinados al workspace y ejecución únicamente de workflows previamente aprobados.
- Descubrimiento HTTP de Agent Skills `SKILL.md` y manifiestos de plugins declarativos; sin cargar bibliotecas nativas arbitrarias.
- Automatizaciones guardadas y deshabilitadas hasta aprobación manual; allowlist de ejecutables, argumentos separados (sin shell), directorio restringido al workspace y timeout.

## Lo que NO se debe asumir

- No se ha compilado en este entorno: no hay `rustc` ni `cargo` instalados en el entorno de construcción. El código requiere `cargo fmt`, `cargo check`, `cargo test`, clippy y pruebas de integración antes de considerarse validado.
- Los costes son estimaciones configuradas, no facturación real. Si un proveedor no reporta tokens, el coste queda marcado como estimado.
- El scheduler usa SQLite síncrono dentro de handlers Tokio: adecuado como primera versión funcional de un solo proceso, pero debe migrarse a un actor de almacenamiento o pool bloqueante antes de cargas concurrentes altas.
- ACP existe y tiene SDK Rust oficial; todavía no está conectado como cliente/agent/proxy en este incremento. La integración ACP estable v1 y el borrador v2 se implementarán con el SDK oficial en el siguiente bloque.
- MCP cliente para conectar servidores externos, transporte Streamable HTTP del MCP, ACP como puente persistente de sesiones e instalación/actualización/ejecución aislada de plugins aún no están integrados. El polling de archivos disponible no equivale a un watcher nativo del kernel.
- En el corte histórico v0.6, `file_changed` se rechazaba; desde v0.9 se admite polling persistente limitado (ver sección v0.9).
- No hay streaming, OAuth de OpenCode Go, secretos cifrados, sandbox OS, worktrees, DAG de agentes ni editor integrado todavía.
- Las automatizaciones no deben exponerse a Internet hasta añadir autenticación, TLS y una política de identidad/roles completa.

## Compilar

```bash
cargo fmt --all -- --check
cargo check --all-targets
cargo test --all-targets
cargo clippy --all-targets -- -D warnings
cargo build --release --bins
```

## Ejecutar

```bash
cp aflyx.example.toml aflyx.toml
# El workspace.root es relativo al directorio del TOML; usa ruta absoluta en Termux:Boot.
# AFLYX_WORKSPACE puede sobrescribir workspace.root.
# Edita modelos, precios y providers. Un presupuesto de 0 bloquea proveedores de pago, pero permite proveedores marcados explícitamente como `pricing_mode = "free"`.
export OPENAI_API_KEY='...'
cargo run --release -- --config ./aflyx.toml doctor
cargo run --release -- --config ./aflyx.toml serve
# Para que un cliente MCP inicie el servidor local como proceso hijo:
cargo run --release -- --config ./aflyx.toml mcp
```

La configuración de ejemplo escucha solo en `127.0.0.1`. Para LAN/Internet, configurar TLS en un reverse proxy, un token de al menos 32 caracteres y límites de red. No usar secretos en el TOML versionado.

## Automatizaciones

`POST /v1/automations` crea una tarea pendiente de aprobación. `POST /v1/automations/{id}/approve` la habilita. La tarea ejecuta el binario permitido directamente con `argv`, nunca `sh -c`. Su directorio de trabajo debe estar dentro de `[workspace].root`, resuelto respecto al archivo TOML.

## Cloudflare

Cloudflare es un adaptador opcional de borde/control-plane, no el runtime obligatorio. Workers Free tiene límites demasiado bajos de CPU por invocación para compilar proyectos o ejecutar agentes de larga duración. El servidor `aflyxd` debe seguir ejecutándose en el dispositivo/host del usuario o en un runner propio. Un Worker puede servir una UI estática y actuar como gateway/proxy. Antes de publicar el Worker, protegerlo con Cloudflare Access u otra autenticación de usuario; el secreto `AFLYX_EDGE_TOKEN` no sustituye el login de los usuarios finales. Un runner propio consume eventos pequeños y ejecuta el trabajo. Si el usuario agota cuotas, el producto debe pausar y explicar el límite, no ocultar consumo ni disparar cargos.

## v0.5 increment: context safety and governed memory

This increment adds:

- `POST /v1/context/plan`: estimates context utilization and proposes reversible summarization candidates without changing source messages. System and user messages are protected; the latest message is always retained. The heuristic is not a substitute for provider tokenizers.
- `POST /v1/memory`, `/v1/memory/search`, `/v1/memory/{id}/forget`: explicit-consent, scoped SQLite memory with expiration and a first-pass credential detector.
- `context_engine.rs`: context budget planner with explicit over-budget result rather than retry/compact loops.
- `tool_registry.rs`: lazy tool metadata catalog, exact-name or relevant-term discovery, schema size caps, per-project visibility and deny rules. The MCP stdio server is now wired as a separate protocol adapter; the unified model tool loop and external MCP client pool remain pending.

The memory scanner is deliberately a first defensive layer, not a DLP guarantee. Do not send secrets to memory. Soft-forget is not secure erasure from backups/WAL; a production erase workflow must checkpoint/rotate backups and document retention.


## v0.6 — Local Runtime & MCP

### Workflows locales reales

Los workflows se guardan en SQLite y permanecen inactivos hasta aprobación. `manual` se ejecuta por API; `startup` se dispara una vez al iniciar `aflyxd serve`; `interval` lo ejecuta el scheduler residente de `aflyxd`. Cada workflow tiene pasos secuenciales: `process` (argv, nunca shell), `write_file` (escritura atómica), `copy_file`, `termux_api` (comando explícitamente allowlisted) y `delay`. Los procesos tienen timeout, kill-on-drop y drenaje de stdout/stderr con límite de bytes para evitar que una salida enorme agote la memoria. El runtime valida workspace, ejecutables, tamaño de payload, número de acciones y duración.

El adaptador Termux:API está desactivado por defecto. Añadir, por ejemplo, `allowed_termux_commands = ["termux-toast", "termux-notification", "termux-battery-status"]` solo habilita esos binarios si Termux:API está instalado y autorizado. La API de Termux expone funciones Android a comandos locales y requiere la aplicación complementaria compatible/firma compatible. No se debe asumir que Termux puede operar como una aplicación Android con permisos arbitrarios.

### MCP

`aflyxd mcp` expone un servidor MCP stdio con `workspace_list`, `workspace_read`, `skills_list`, `skill_read`, `plugins_list`, `local_workflows_list` y `local_workflow_run`. Se usa el SDK Rust oficial `rmcp` (3.12.1), que soporta MCP estable `2026-07-28` y compatibilidad con `2025-11-25`. El MCP no ejecuta comandos arbitrarios: solo puede ejecutar workflows aprobados previamente por el usuario en AflyxCode. No se exponen herramientas de SMS, llamadas, contactos, ubicación ni control general del dispositivo.

Esta entrega implementa el servidor MCP local, no todavía el cliente MCP multiproveedor ni el puente de MCP-over-ACP. Para la siguiente iteración, las listas `tools/list` deben cachearse por servidor/versión y no se debe reinicializar cada proceso en cada turno; los esquemas internos del catálogo deben descubrirse progresivamente. La política de ejecución de workflows ya aprobados se comparte mediante SQLite, pero el policy broker unificado para cada tool interno/externo todavía está pendiente.

### Skills y plugins

`extensions.rs` descubre skills Agent Skills en directorios con `SKILL.md`, valida frontmatter, nombre portable, coincidencia nombre/directorio y tamaño. También descubre `plugin.toml` con id, versión, transporte, capacidades y permisos. Un manifiesto no ejecuta nada: plugins aún no se cargan como código nativo ni se instalan automáticamente. La ejecución futura debe ser out-of-process (MCP stdio/HTTP loopback) o WASM con capacidades declaradas, límites de recursos, procedencia y aprobación.

### ACP

ACP es el protocolo editor↔agente, no un sustituto de MCP. El SDK Rust oficial `agent-client-protocol` publica versiones estables y distingue protocolo v1 estable de v2 draft/unstable. El siguiente bloque debe integrar ACP como adaptador/proxy, mapear sesiones a sesiones persistentes Aflyx, propagar cancelación/updates/permisos y permitir MCP servers adjuntos por sesión. No se implementa una versión artesanal del protocolo.

### Android/Termux y límites honestos

Aflyx debe tener tres modos de ejecución: foreground (el proceso server está activo), scheduled (el scheduler del SO despierta una tarea) y best-effort (polling local mientras el proceso vive). En Termux, `aflyxd` puede ejecutar automatizaciones locales mientras el proceso está vivo; Termux:API permite invocar funciones Android que el complemento expone. Para ejecución fiable tras cierre del proceso, Doze o reinicio se necesita un companion Android con servicios/WorkManager/AlarmManager y permisos explícitos. Android 14 exige declarar tipos y permisos de foreground service; no se puede prometer un daemon persistente invisible ni alarmas exactas universales.

### API v0.6

- `GET /v1/local/workflows`: lista workflows y estado de aprobación.
- `POST /v1/local/workflows`: valida y crea workflow pendiente.
- `POST /v1/local/workflows/{id}/approve`: habilita el workflow.
- `GET /v1/local/workflows/{id}/runs`: historial y resultado de las ejecuciones.
- `POST /v1/local/workflows/{id}/run`: ejecuta manualmente un workflow aprobado.
- `POST /v1/local/workflows/{id}/disable`: detiene futuras ejecuciones programadas.
- `GET /v1/extensions/skills` y `/v1/extensions/plugins`: descubren metadatos y manifiestos; no ejecutan scripts ni plugins.
- `aflyxd mcp`: inicia MCP stdio (lo lanza el cliente MCP como proceso hijo).

### Limitaciones de seguridad conocidas

El confinamiento de rutas usa canonicalización previa y comprobación de ancestros, pero todavía no es resistente a todas las carreras TOCTOU por enlaces simbólicos en un workspace hostil. No es un sandbox del kernel. Los procesos heredan una PATH explícita del entorno local y la allowlist por nombre no equivale a fijar el hash/ruta del ejecutable. El servidor MCP es local stdio; no se debe exponer directamente a red. Para producción faltan descriptor-relative filesystem APIs, aislamiento OS (Landlock/seccomp/bwrap/Job Objects según plataforma), secretos cifrados, control de egress y un policy broker común.

### Conexión de un cliente MCP

El cliente MCP debe lanzar `aflyxd mcp` como proceso stdio y establecer `cwd` en la raíz del proyecto que debe exponer. Ejemplo conceptual de configuración compatible con clientes que usan `mcpServers`:

```json
{
  "mcpServers": {
    "aflyx-local": {
      "command": "/ruta/absoluta/aflyxd",
      "args": ["--config", "/ruta/a/aflyx.toml", "mcp"],
      "cwd": "/ruta/al/workspace"
    }
  }
}
```


## v0.8 — cliente CLI/TUI y descubrimiento de capacidades

El proyecto compila dos binarios separados: `aflyxd` (servidor y único propietario del estado) y `aflyx` (cliente HTTP). El cliente ofrece `status`, `workflows`, `approve`, `run`, `disable`, `runs`, `events`, `skills`, `plugins`, `post` y `tui`. El TUI actual es una consola interactiva de comandos del producto, no una shell; no evalúa comandos ni expone ejecución arbitraria.

Configura `AFLYX_API_TOKEN` con un secreto de al menos 32 caracteres y arranca el servidor. El cliente usa `AFLYX_SERVER` (por defecto `http://127.0.0.1:8787`). Para un servidor remoto exige HTTPS. La credencial se lee del entorno, nunca se acepta como argumento de línea de comandos.

`GET /v1/capabilities` permite a las interfaces adaptar funciones y límites a la versión real del servidor. La respuesta no contiene secretos. El control de permisos sigue siendo server-side: la UI y el TUI no pueden elevar scopes.

### Permisos del API

El servidor usa `AFLYX_API_SCOPES` como lista separada por comas. Si no se define, solo se conceden capacidades de lectura. Para habilitar una acción, concede únicamente el scope correspondiente; por ejemplo, `chat:run`, `workflow:create`, `workflow:approve`, `workflow:run` y `workflow:manage`. La interfaz no puede conceder scopes ni sustituir la aprobación persistida del workflow. Consulta `GET /v1/capabilities` para conocer las capacidades reales del servidor.


## v0.9 — file triggers persistentes y workflow CLI

- `file_changed` ya no es un enum decorativo: el servidor sondea hasta 32 workflows aprobados por tick, con intervalo configurable de 10 a 3600 segundos.
- Solo admite archivos regulares dentro del workspace y de hasta 1 MiB. El fingerprint combina contenido y metadatos. El primer sondeo crea baseline y no ejecuta acciones.
- Si el archivo cambia, el workflow conserva el fingerprint anterior mientras está pendiente/en ejecución. El lock SQLite global evita ejecución concurrente con otros runtimes. Al finalizar se actualiza el baseline antes de liberar el lock para evitar bucles si el workflow modifica el archivo observado.
- El polling es una alternativa de bajo consumo para Termux/Android, no un watcher de kernel ni una garantía de latencia exacta. Se calcula un fingerprint de contenido y metadatos fuera de la transacción SQLite; el servidor solo abre transacciones breves para persistir el resultado.
- CLI: `aflyx policy` consulta la política efectiva y `aflyx workflow-create workflow.json` crea una definición pendiente de aprobación. La consola `aflyx tui` admite `policy` y `create FILE.json`.
- La versión de paquete es 0.9.0.


## v0.10 — validación previa y supervisión de procesos

- `aflyx workflow-validate workflow.json` valida contra la política efectiva del servidor sin guardar, aprobar ni ejecutar el workflow.
- La consola `aflyx tui` admite `validate FILE.json`; `create FILE.json` sigue creando únicamente un borrador pendiente.
- En Unix, cada acción de proceso y Termux API se inicia en un grupo dedicado. Al vencer el plazo, Aflyx envía SIGKILL al grupo y recoge el proceso principal para reducir procesos descendientes huérfanos. En plataformas no Unix se conserva el fallback de terminación del proceso directo.
- La validación no equivale a sandbox: continúan pendientes el aislamiento de kernel, límites CPU/memoria, control de egress y acceso a archivos resistente a TOCTOU.
- Versión de paquete: 0.10.0.

## v0.11 — cliente MCP saliente gobernado

AflyxCode incorpora un cliente MCP basado en `rmcp` 3.12.1 oficial. Soporta procesos stdio configurados y MCP Streamable HTTP. El servidor no acepta comandos ni URLs suministrados en una llamada API: la lista de servidores se declara localmente en `aflyx.toml` y se valida al arrancar.

La invocación requiere dos decisiones explícitas: el nombre exacto de herramienta debe aparecer en `allowed_tools` del servidor y el token API debe recibir el scope `mcp:call`. El scope `mcp:read` permite únicamente listar servidores y descubrir herramientas. Por defecto, `mcp:call` no se concede.

Comandos del cliente:

```bash
aflyx mcp-servers
aflyx mcp-tools filesystem
# Para páginas posteriores: --cursor CURSOR
aflyx mcp-call filesystem list_directory arguments.json
```

`arguments.json` debe contener un objeto JSON. El TUI de comandos incorpora `mcp-servers`, `mcp-tools NAME` y `mcp-call NAME TOOL ARGS.json`. La interfaz web y la extensión VS Code permiten descubrir herramientas y requieren confirmación explícita antes de invocar una herramienta permitida.

El cliente aplica timeout de conexión y llamada, límites de tamaño de argumentos/respuestas, límite de concurrencia, pool de conexiones lazy con recolección tras cinco minutos inactivo, cache de metadatos por 30 segundos y presupuesto de tamaño de esquemas. El journal SQLite registra inicio, éxito y fallo sin guardar argumentos. Los proveedores LLM actuales siguen siendo chat-completions sin tool-calling integrado; las llamadas MCP se hacen por las interfaces de control y quedan auditadas en el journal local.

### Configuración de MCP y permisos

El ejemplo completo está en `aflyx.example.toml`. Un servidor stdio debe tener `command` absoluto y `enabled = true`; las variables de entorno se limpian y solo se reenvían las incluidas en `pass_env`. En HTTP se configura `url` HTTPS y, opcionalmente, `bearer_token_env`. `allowed_tools` es una lista de nombres exactos, nunca patrones. Mantén `AFLYX_API_SCOPES` restringido: por ejemplo `status:read,workflow:read,mcp:read` permite descubrir herramientas pero no ejecutarlas. Añade `mcp:call` solo si autorizas expresamente llamadas a las herramientas listadas.

## Registro de cambios V0.11

- `rmcp` 3.12.1 habilitado como cliente oficial con transportes child-process stdio y Streamable HTTP reqwest.
- Pool MCP por servidor, lazy, reutilizable y recolección por inactividad; hasta 16 servidores configurados.
- Endpoints autenticados de listado, descubrimiento paginado e invocación con allowlist exacta y scopes separados.
- Auditoría SQLite de descubrimiento y llamadas, sin argumentos.
- CLI/TUI, frontend web y comandos VS Code para descubrir/invocar herramientas con confirmación.
- Se mantiene explícitamente fuera del alcance la integración automática con el tool loop de los modelos; los adaptadores actuales siguen siendo chat completion de una sola vuelta.
- Versión de paquete: 0.11.0.
