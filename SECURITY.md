# AflyxCode security boundaries and current gaps — v0.11

## Implemented in this slice

- Loopback-only default bind.
- Non-loopback bind requires a 32+ character bearer token in the configured environment variable.
- Workspace path traversal and symlink rejection in workspace tools.
- File read/write size caps; writes require an explicit approval flag and create a prior-version checkpoint.
- Automation executable allowlist, bare executable names, argv execution without `sh -c`, workspace-only cwd, timeout, and reduced child environment.
- Automation is disabled until a separate approval request.
- Provider requests use TLS through rustls.
- Memory writes require a consent flag, scope and scope ID; the initial credential detector rejects several common key formats.

- The memory detector is not a DLP system; memory soft-forget does not erase SQLite WAL, snapshots or backups.

## Not yet implemented; do not expose as production service

- TLS termination (the bearer comparison is constant-time for equal-length tokens; this is not a complete remote-authentication system).
- User/team identities, RBAC, per-project ACLs for every endpoint, CSRF protection, rate limiting, audit export, encrypted secrets at rest, secret redaction of all logs, and tenant isolation. Team-scoped memory must remain disabled for multi-user deployment until these controls exist.
- OS-level sandboxing (namespaces, seccomp, Landlock, Android-specific enforcement) for automation commands.
- Race-free descriptor-relative filesystem access (`openat`/`O_NOFOLLOW`) against hostile concurrent symlink swaps.
- Approval signatures bound to exact command hashes, argument vectors, cwd, environment and source revision.
- Network egress policy and resource quotas per automation.

Do not bind this version to `0.0.0.0` or publish it through a public tunnel for untrusted users. The Cloudflare Worker injects a server token and is therefore a private gateway, not multi-user authentication: protect it with Cloudflare Access or equivalent before any public deployment. Use loopback until the missing controls are implemented and tested.


## Local runtime v0.6

- Workflows stay disabled until a separate approval call. Manual run and scheduler both require approved+enabled state. A SQLite global runtime lock permits only one local automation run at a time across the legacy scheduler, local workflows, server and MCP child processes. Stale locks are recovered after the configured runtime plus a safety margin.
- Process execution uses direct argv and an executable-name allowlist; never accept shell fragments. This is not a kernel sandbox.
- MCP stdio is a local child-process integration, not a network endpoint. It exposes workspace-bounded read/list and the ability to trigger workflows that have already received explicit approval in AflyxCode; it cannot execute arbitrary process commands directly.
- Termux API access is disabled unless each command is explicitly listed in `allowed_termux_commands`. Do not add SMS, call log, contacts, location, microphone, camera, or other sensitive device APIs to a generic agent allowlist.
- Output capture is bounded and processes have deadlines; OS-level resource limits and process-tree termination are still required.
- Path canonicalization does not fully prevent TOCTOU races in hostile workspaces. Use a kernel sandbox and descriptor-relative operations before accepting untrusted projects.
- Plugin manifests and skills are data, not trust. Do not execute plugin code or skill scripts merely because they are discovered. Verify source, version, permissions, and user approval.


## v0.9 file trigger boundary

- File triggers only observe regular files canonicalized inside the configured workspace, with a 1 MiB maximum; an absent leaf can be watched if its parent already exists and a 10–3600 second polling interval. The first poll records a baseline; it does not execute.
- The trigger fingerprint includes file content and metadata. The previous fingerprint is retained while an event is pending or executing, so a server restart before completion can detect the change again.
- Before releasing the shared runtime lock after a run, the server rebases the watched file fingerprint. This avoids an immediate self-trigger loop when the workflow itself writes the watched file.
- Polling is bounded to 32 workflows per scheduler tick. It is not a kernel watcher, sandbox, or guarantee of timely execution under Android Doze/force-stop.

## v0.8 client boundary

- The CLI reads bearer credentials from an environment variable; it does not accept tokens as command-line arguments, where they could leak through process listings or shell history.
- The CLI refuses cleartext HTTP except for loopback. Redirects are not followed by the HTTP client.
- CLI and terminal console are API clients only; they do not access the database or execute arbitrary shell commands. Resource IDs are restricted before being placed into URL paths.
- `/v1/capabilities` is authenticated and reports only feature flags, configured scopes, and bounded operational limits. It does not expose credentials.
- Local API authorization requires both a valid bearer token and a loopback Host header. This is a DNS-rebinding mitigation, not a substitute for browser Origin/CSRF policy or TLS.


## v0.10 execution supervisor boundary

- Workflow validation is a read-only preflight operation. It checks the current server policy and workspace but does not reserve a name, persist the definition, approve it, or execute it. A race can still occur between validation and later creation/approval; the server therefore revalidates at creation and again immediately before execution.
- On Unix, process actions and Termux API actions are launched in a new process group. Timeout sends SIGKILL to that group and waits for the direct child. This reduces orphaned subprocesses but is not a resource sandbox and does not constrain daemonized work that deliberately escapes its process group.
- On Windows and other non-Unix targets, the current fallback kills only the direct child. Do not claim process-tree containment there until a Job Object/platform supervisor is implemented and tested.
- The process-group operation uses libc `kill` against a negative process-group ID; it must only be invoked for the process group created by the corresponding action.

## v0.11 outbound MCP client boundary

- No API permite registrar servidores ni comandos; solo la configuración local puede hacerlo.
- Los nombres de servidor son identificadores ASCII limitados y únicos.
- Los procesos stdio requieren un path absoluto, se canonicaliza antes de ejecución, usan `env_clear`, `kill_on_drop` y solo reciben variables `pass_env` expresamente seleccionadas. No se invoca shell.
- Streamable HTTP exige HTTPS salvo loopback; credenciales HTTP se leen desde una variable de entorno y se envían en Authorization, nunca en URL ni logs de respuesta.
- `tools/list` es descubrimiento, no autorización. `tools/call` requiere `mcp:call` y coincidencia exacta en `allowed_tools`; lista vacía significa no invocable.
- Concurrencia MCP máxima: 4. Hasta 16 servidores configurados y conexiones iniciadas bajo demanda, reutilizadas y cerradas tras cinco minutos inactivas. Timeout de conexión 15 s, tool call 60 s, argumentos 256 KiB, respuesta 1 MiB (límite comprobado tras deserialización para stdio; HTTP limita respuestas JSON y eventos SSE a 1 MiB en transporte). Descubrimiento cacheado 30 s y límite de esquema 256 KiB agregados.
- La configuración MCP es una frontera de confianza local: un administrador del archivo puede declarar ejecutables y endpoints. No debe aceptarse una configuración de un repositorio no confiable sin revisión.
- El proceso hijo no está aislado por sandbox de kernel; hereda los permisos del usuario de `aflyxd`. `cwd` no es una frontera de seguridad. Las variables pasadas al hijo pueden exponer secretos a ese servidor.
- El pool mantiene conexiones reutilizables con recolección de inactividad a cinco minutos. No hay integración automática de tools en el bucle del modelo. Las llamadas directas generan eventos de auditoría SQLite sin almacenar argumentos ni secretos. La salida stdio se comprueba después de que rmcp deserializa la respuesta; el límite no evita por completo una asignación transitoria grande proveniente de un servidor MCP local malicioso.
