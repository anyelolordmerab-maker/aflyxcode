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

- Legacy local_automation workflows stay disabled until a separate approval call and use a SQLite global runtime_lock for that legacy execution path. This lock does not cover vendor workflows::start_run() or the separate Runtime created by aflyxd mcp; vendor runs still need a durable per-workflow lock.
- Legacy local_automation uses direct argv and RuntimePolicy executable allowlists. Vendor workflow execution uses aflyx-sandbox and .aflyx/policy.json; when no policy exists, allowCommands defaults to an empty list and denies all structured executables and shell. An existing policy that explicitly contains "*" still permits all programs. Workspace profile can degrade to workspace-confined execution without kernel isolation; that fallback does not block network or prevent a child from accessing arbitrary OS paths. Strict profile fails closed when bwrap/Landlock isolation is unavailable.
- MCP stdio is a local child-process integration, not a network endpoint. aflyxd mcp uses vendor Engine for workspace-bounded read/list and can trigger previously approved workflows; it cannot execute arbitrary process commands directly. It still creates a separate Runtime instead of acting as an authenticated client of the HTTP server, and its workflow start path is not covered by the legacy runtime_lock.
- Legacy Termux API access is disabled unless each command is explicitly listed in automation.allowed_termux_commands. Vendor workflows now also require an exact allowedTermuxCommands entry in .aflyx/policy.json; the vendor list defaults empty. Do not add SMS, call log, contacts, location, microphone, camera, or other sensitive device APIs to a generic agent allowlist.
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


## B0 migration security status (2026-12-28)

The older sections above describe different legacy and vendor execution paths; they must not be read as proof that all boundaries are already unified.

- The vendor scheduler has a leader lease and scheduled DAG claims are transactional, but manual vendor workflow starts, webhook starts and retries call start_run() without a durable per-workflow lock. A pending approval must retain the lock; active execution needs heartbeat/recovery.
- MCP permission identity now combines the tool contract with a non-secret server-config fingerprint. Community imports add a manifest fingerprint and remain disabled until reviewed. The fingerprint covers manifest name/version/server/command/args and server config, but not arbitrary package file contents; a code update that preserves those values can still reuse a saved grant. A verified package/release digest remains a B0 security requirement.
- The legacy Store runtime_lock protects only legacy local_automation. It is not a substitute for the vendor lock and must not be carried forward as a second authority.
- Vendor SandboxConfig now has allowedTermuxCommands with exact matching and an empty default. TermuxApi actions are denied unless the command is listed. The old global automation.allowlisted_termux_commands is not automatically migrated into each workspace policy.
- Vendor SandboxConfig now defaults allowCommands to an empty list (deny all process execution until explicitly allowlisted). Existing policy files that explicitly contain "*" remain permissive and need a deliberate user migration; the workflow adapter still needs to surface degraded/notes.
- Sandbox WrappedShell exposes isolation/degraded/notes. Workflow execution now emits `workflow.sandbox.degraded` with the effective backend and capability notes when kernel isolation is unavailable; per-command WrappedShell notes are still not attached to each ActionResult.
- On Android/Termux, do not assume bwrap or Landlock is available. If neither is usable, Workspace profile is not a kernel sandbox and does not block network; use Strict when untrusted code must fail closed, or do not run it.
- ext_compat is still registered by aflyxd serve. It checks loopback Host/bearer but does not apply vendor Permission per route and still calls the legacy Store or external side effects.
- The SCL capability validator is not yet connected to Tool Registry/Runner. Its old executor must not be restored: it does not enforce side-effect scopes and launches shell/python/node without the vendor sandbox.
- Vendor credential.value and session_environment KV values are plaintext JSON at rest. SQLite owner-only permissions are not encryption; both need the shared Vault migration before B0 can claim secret-at-rest protection.
