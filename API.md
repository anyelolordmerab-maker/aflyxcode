# AflyxCode v0.11 HTTP API (referencia acumulativa)

Default bind: `127.0.0.1:8787`. All endpoints except `/health` require Bearer auth when the server is bound to a non-loopback address.

| Method | Path | Purpose |
|---|---|---|
| GET | `/health` | Liveness |
| GET | `/v1/status` | Provider count and daily budget/usage |
| POST | `/v1/chat` | One model turn, persisted to SQLite |
| GET | `/v1/workspace/files?path=` | Safe workspace tree listing |
| POST | `/v1/workspace/read` | Read a text file (max 2 MiB) |
| POST | `/v1/workspace/write` | Write after explicit `approved: true`, with checkpoint |
| GET/POST | `/v1/tasks` | List tasks / create a DAG node |
| POST | `/v1/tasks/claim` | Atomically claim a ready task for a worker |
| POST | `/v1/tasks/{id}/heartbeat` | Extend a 90-second worker lease |
| POST | `/v1/tasks/{id}/complete` | Complete/fail a task; retry with backoff if attempts remain |
| POST | `/v1/automations` | Create disabled automation pending approval |
| POST | `/v1/automations/{id}/approve` | Enable an automation |

## Chat request

```json
{
  "session_id": "optional-stable-session-id",
  "messages": [
    { "role": "system", "content": "Project rules" },
    { "role": "user", "content": "Explain this repository" }
  ],
  "max_output_tokens": 2048,
  "temperature": 0.2,
  "max_cost_usd": 0.05
}
```

Roles: `system`, `user`, `assistant`. The response contains provider/model, input/output token counts, estimated cost and fallback count.

## Automation request

```json
{
  "name": "Rust test suite",
  "executable": "cargo",
  "args": ["test", "--workspace"],
  "working_dir": "/absolute/path/inside/the/server/workspace",
  "interval_seconds": 3600,
  "first_run_at": 1796750000,
  "disable_on_failure": true
}
```

Creation never executes the command. Approval is a separate API call. Only bare executable names in the server allowlist are accepted; no shell is invoked. The working directory must be under the configured `[workspace].root` directory.

## Task DAG node

```json
{
  "project_id": "demo",
  "title": "Run test suite",
  "description": "Run cargo test and report failures",
  "depends_on": [],
  "priority": 10,
  "max_attempts": 3,
  "budget_usd": 0.02
}
```

Dependencies must refer to existing tasks. A task becomes claimable only after all dependencies are `succeeded`. A claimed task has a 90-second lease; workers must heartbeat and report completion. Expired leases are requeued (or failed after max attempts). This queue is not yet a full autonomous agent worker: an agent runner must poll, execute, heartbeat and complete tasks.

## v0.5 context and memory endpoints

All endpoints require the configured bearer token when one is set.

- `POST /v1/context/plan`: `{ "messages": [...], "budget": { ... } }`. Returns estimated usage and a reversible compaction plan. It does not modify messages or generate a summary. User/system messages are protected; only older assistant messages can be proposed as summary candidates. Token counts are heuristic unless a provider tokenizer is configured.
- `POST /v1/memory`: stores a `MemoryDraft` only when `user_consented=true`; scopes are `user`, `project`, `session`, `team`. Credential-like content is rejected by a first-pass scanner.
- `POST /v1/memory/search`: `{ "scope":"project", "scope_id":"...", "query":"...", "limit":20 }`.
- `POST /v1/memory/{id}/forget`: soft-forgets the record and overwrites its content with `[forgotten]`.

Memory retrieval is strictly scope-bound. No automatic extraction or cross-project retrieval is enabled in this increment.


## v0.6 local workflows

| Method | Path | Purpose |
|---|---|---|
| GET | `/v1/local/workflows` | Listar workflows |
| POST | `/v1/local/workflows` | Crear workflow pendiente de aprobación |
| POST | `/v1/local/workflows/{id}/approve` | Aprobar y habilitar |
| GET | `/v1/local/workflows/{id}/runs` | Historial de ejecuciones del workflow |
| POST | `/v1/local/workflows/{id}/run` | Ejecutar workflow aprobado ahora |
| POST | `/v1/local/workflows/{id}/disable` | Deshabilitar un workflow |
| GET | `/v1/extensions/skills` | Descubrir metadatos de Agent Skills |
| GET | `/v1/extensions/plugins` | Descubrir manifiestos de plugins (sin ejecutarlos) |

Ejemplo de workflow: `{"name":"daily-check","trigger":{"type":"interval","every_seconds":3600},"actions":[{"kind":"process","program":"git","args":["status","--short"],"cwd":"."}],"max_runtime_seconds":60,"enabled":false}`. El `cwd` y los paths deben estar dentro del workspace de `aflyxd`. `enabled` enviado por el cliente no sustituye la aprobación: el servidor persiste `approved=0, enabled=0` hasta la llamada explícita a `/approve`.

Histórico v0.6: `file_changed` se rechazaba. Desde v0.9 los triggers admitidos son `manual`, `startup`, `interval` y `file_changed` mediante polling persistente. Acciones admitidas: `process`, `write_file`, `copy_file`, `termux_api`, `delay`. Los procesos no usan shell. Termux API commands requieren allowlist en configuración y complemento instalado.

## MCP stdio

`aflyxd mcp --config ./aflyx.toml` es un servidor MCP que el cliente debe iniciar como proceso hijo. Tools expuestos: `workspace_list`, `workspace_read`, `skills_list`, `skill_read`, `plugins_list`, `local_workflows_list`, `local_workflow_run`. El último solo ejecuta workflows previamente aprobados por el usuario; MCP no recibe ejecución de comandos arbitrarios. La raíz es el directorio actual del proceso. No usar stdout para logs; MCP posee el canal stdio. El servidor no ofrece transporte remoto en esta versión.


## v0.8 client and capability discovery

- `GET /v1/capabilities` (bearer-authenticated): reports runtime features, security mode, configured scopes and hard limits. It does not disclose the API token or provider credentials.
- The `aflyx` binary is an HTTP client; `aflyxd` remains the only state owner. CLI/TUI actions call the same authenticated API and never open SQLite directly.
- `aflyx tui` starts a command-driven terminal console. It does not interpret shell syntax or execute arbitrary local commands.
- `aflyx post /v1/... request.json` sends JSON to an explicit `/v1/*` endpoint; the API still enforces the token and capability scope.
- `AFLYX_SERVER` selects the server URL; `AFLYX_API_TOKEN` supplies the bearer token (or `AFLYX_TOKEN_ENV` selects another environment variable). Cleartext HTTP is refused for non-loopback hosts.

## Permisos y capacidades

Scopes de escritura/ejecución disponibles: `chat:run`, `memory:write`, `workflow:create`, `workflow:approve`, `workflow:run`, `workflow:manage`, `automation:create`, `automation:approve`, `workspace:write`, `tasks:write`, `tasks:claim`, `tasks:worker` y `mcp:call`. Scopes de lectura: `status:read`, `context:plan`, `memory:read`, `extensions:read`, `workspace:read`, `tasks:read`, `workflow:read`, `automation:read`, `events:read` y `mcp:read`. La configuración `AFLYX_API_SCOPES` es una lista separada por comas; si se omite, el servidor conserva solo scopes de lectura. El wildcard `*` concede todo y debe reservarse para una instalación local plenamente confiable.


## v0.9 file triggers

`file_changed` acepta `{"type":"file_changed","path":"src/main.rs","poll_seconds":30}`. `poll_seconds` debe estar entre 10 y 3600. La ruta debe estar dentro del workspace; se admiten archivos regulares existentes de hasta 1 MiB y rutas cuyo padre exista para detectar creación/borrado. Directorios y archivos mayores de 1 MiB se rechazan. El primer sondeo registra baseline sin ejecutar. Un cambio posterior agenda un workflow aprobado; el lock global y los límites normales siguen vigentes. Al finalizar se rebasea el fingerprint para impedir auto-disparos inmediatos si el workflow escribe el archivo observado.

El polling se ejecuta en el scheduler de `aflyxd`, con un máximo de 32 workflows inspeccionados por tick. No es un watcher del kernel: latencia máxima aproximada depende de `poll_seconds` y `automation.tick_seconds`; Android puede suspender o matar el proceso. El sondeo lee hasta 1 MiB por archivo, limita el lote a 32 y calcula fingerprints fuera de la transacción de escritura SQLite.

CLI: `aflyx policy` y `aflyx workflow-create workflow.json`. La consola `aflyx tui` también admite `policy` y `create workflow.json`.


## VS Code 0.9

La extensión registra `AflyxCode: Show Security Policy`, `New Local Workflow (Draft)` y `Submit Workflow for Approval`. El borrador se valida en el servidor al enviarse y queda deshabilitado hasta una llamada explícita a `POST /v1/local/workflows/{id}/approve`. El token se guarda en VS Code SecretStorage; no se almacena en settings.json.


## v0.10 workflow validation and execution supervisor

- `POST /v1/local/workflows/validate` accepts the same `WorkflowSpec` as workflow creation, requires `workflow:create`, and validates it against the current workspace, executable allowlist, Termux command allowlist, action count, and runtime limits. It does not persist, approve, enable, or execute anything. A successful response explicitly reports `approval_required: true`.
- `POST /v1/local/workflows` remains a separate create operation and always stores a pending, disabled workflow. Approval and execution remain separate endpoints and scopes.
- On Unix, each process/Termux action starts in a dedicated process group. Deadline expiry sends SIGKILL to the process group and reaps the direct child, reducing orphaned descendants. Non-Unix currently uses Tokio's direct-child kill fallback; Windows Job Objects and macOS-specific resource controls are not yet implemented.
- `aflyx workflow-validate workflow.json` and TUI `validate workflow.json` call the validation endpoint; they never create or approve the workflow.

## v0.11 MCP outbound client

El cliente MCP saliente utiliza `rmcp` 3.12.1 oficial y admite `stdio` y Streamable HTTP. Los servidores deben declararse en `[[mcp_servers]]` dentro de `aflyx.toml`; no existe un endpoint que permita al usuario remoto suministrar un comando, URL o ejecutable arbitrario.

- `GET /v1/mcp/servers` — lista únicamente metadatos de servidores configurados. Requiere `mcp:read`.
- `GET /v1/mcp/{name}/tools?cursor=...` — inicializa/reutiliza el servidor configurado, negocia MCP, obtiene una página de `tools/list` y devuelve los esquemas dentro de un presupuesto. Devuelve `next_cursor`/`has_more`. Requiere `mcp:read`.
- `POST /v1/mcp/{name}/call` — cuerpo `{"tool":"exact_tool_name","arguments":{}}`. Requiere `mcp:call`, servidor habilitado y coincidencia exacta del nombre en `allowed_tools`.

Límites: inicialización stdio/HTTP hasta 15 s, llamada hasta 60 s, argumentos 256 KiB, respuesta 1 MiB, máximo 4 operaciones MCP simultáneas, 16 servidores configurados, conexiones iniciadas bajo demanda y descartadas tras cinco minutos inactivas. Descubrimiento cacheado en memoria durante 30 s, hasta 128 páginas. Los esquemas se devuelven hasta 64 KiB por herramienta y 256 KiB agregados; los demás se marcan `schema_deferred`.

Ejemplo stdio:

```toml
[[mcp_servers]]
name = "filesystem"
transport = "stdio"
enabled = true
command = "/ruta/absoluta/mcp-server-filesystem"
args = ["/ruta/absoluta/proyecto"]
pass_env = []
allowed_tools = ["list_directory", "read_file"]
```

Ejemplo HTTP:

```toml
[[mcp_servers]]
name = "remote-tools"
transport = "streamable_http"
enabled = true
url = "https://mcp.example.com/mcp"
bearer_token_env = "AFLYX_MCP_REMOTE_TOKEN"
allowed_tools = ["search_docs"]
```

El token HTTP nunca se almacena en la URL ni se devuelve en API. En stdio, el proceso hijo recibe un entorno vacío y solo las variables enumeradas en `pass_env`; si un ejecutable necesita `PATH`, inclúyelo expresamente. `command` debe ser ruta absoluta. No se interpreta una línea de shell.

El servidor mantiene conexiones MCP por servidor en un pool lazy y reutilizable; no inicia procesos hasta el primer descubrimiento/uso. Un proceso se reutiliza entre llamadas y se descarta tras cinco minutos de inactividad. Si el transporte aparece cerrado, la siguiente operación intenta reconectar. Las llamadas a una misma conexión se serializan para preservar el estado del protocolo. La caché de `tools/list` dura 30 s y admite paginación mediante `?cursor=`. El loop de herramientas de los proveedores LLM aún no consume estos tools automáticamente: la invocación se realiza explícitamente mediante API, CLI, TUI o VS Code.

Las operaciones MCP generan `mcp.tools.discovered`, `mcp.tool.call.started`, `mcp.tool.call.completed` y `mcp.tool.call.failed` en el journal SQLite. Los eventos registran servidor, herramienta, duración y clase de fallo; nunca guardan los argumentos de la herramienta.
