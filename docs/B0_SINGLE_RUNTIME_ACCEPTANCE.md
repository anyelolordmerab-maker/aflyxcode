# B0 — Single Runtime Acceptance Contract

Status: mandatory architecture contract; implementation and acceptance remain in progress.

## 0. Vendor-first contribution rule

The vendor implementation is the product baseline and final authority. Legacy Aflyx code is retained only when it demonstrably improves a vendor capability or contributes a useful capability the vendor does not provide. Improvements are integrated into the vendor subsystem; unique capabilities become native extensions. Code that adds no meaningful improvement or capability is removed after consumer/data migration. No parallel legacy authority, engine, store, scheduler, permission system or permanent fallback is allowed.

## 1. Non-negotiable invariant

AflyxCode has exactly one runtime architecture: the Rust vendor runtime composed by `aflyx-runtime`.

Within one AflyxCode process there must be one authoritative:
- `App` and session runner;
- backend `Engine` and server lifecycle;
- database connection domain and canonical storage;
- permission evaluator and security policy;
- workflow/automation execution authority;
- plugin and transport lifecycle.

A second entry point may expose another protocol, but it must be an adapter over these same objects or a client of the canonical local server. It must not construct an independent application graph.

## 2. Allowed architecture

- CLI, TUI, HTTP API, MCP, ACP and service entry points may have distinct frontends.
- Protocol-specific adapters may own serialization, framing, transport state and connection cancellation.
- Domain-specific schedulers may remain separate when their semantics differ (for example vendor session automations versus Aflyx DAG workflows).
- All schedulers must use the same canonical database, approval state, execution engine, permission checks and process lifecycle.
- A separate transport process is permitted only as a thin authenticated client of the canonical runtime; it must not open the product database or execute domain work itself.

## 3. Forbidden architecture

The following are acceptance failures:
- another `Store::open` or `Database::open` for the same product state from a legacy entry point;
- another `App::new`, session runner, backend Engine or workflow executor;
- direct workflow execution through `local_automation::execute`;
- legacy tables remaining authoritative for live tasks, workflows, memories, events, sessions or permissions;
- a protocol adapter that bypasses canonical identity, Location, permission checks, sandboxing, approvals, cancellation or audit;
- duplicate scheduler loops claiming or executing the same durable work;
- implicit fallback to the host process environment for unattended execution.

## 4. Verified MCP migration facts

The current branch has:
- `aflyx-runtime::Runtime` as the composition root for `App` and the session runner, with one backend `Engine` cached per runtime via `OnceCell`;
- `aflyx-runtime::backend` constructing the canonical backend Engine over that exact App/runner graph;
- `aflyx-mcp` as the vendor-side outbound MCP client, pool, manager, transport and OAuth implementation;
- `aflyx-mcp` provides the outbound MCP client, pool, manager, transports and OAuth integration; the current active tree has no inbound STDIO MCP server, which remains an explicit acceptance blocker;
- workflow listing and execution through vendor-backed workflow storage and the shared HTTP/MCP workflow dispatcher;
- workspace listing/reading through vendor filesystem services and skills/plugins through vendor location catalogs/operations;
- durable `session_environment` storage in the vendor KV namespace and an explicit, idempotent `aflyx migrate legacy <database>` command that archives before semantic import;
- unattended shell hardening in the vendor automation executor: nine-variable host allowlist plus `CI=1`, five-minute timeout, ShellService process-tree termination, per-runtime serialization, row revalidation after lock acquisition and pause-on-failure.
- YAML workflow bundles are imported/exported by the vendor WorkflowSpec domain (legacy v1 and vendor v2), with deduplication and no automatic enable/approval.

The outbound MCP client is not an inbound MCP server. Reusing its manager as though it supplied the server role would be incorrect. MCP filesystem reads/listing now use verified handles or stable Unix descriptors; explicit per-session authorization and Android physical verification remain open security acceptance items.

## 5. Required inbound MCP target

The inbound MCP server must be implemented as a protocol adapter whose tool handlers receive the canonical backend Engine (or a narrow capability facade derived from it).

Required behavior:
1. Workspace reads/listing resolve through canonical Location/workspace services and their permission boundary.
2. Workflow listing reads the canonical `aflyx-orchestration` domain.
3. Workflow execution enters the same durable claim/dispatch path as API and scheduler execution; it must not invoke the legacy executor.
4. Skills and plugin discovery use the canonical catalog/host and do not load or execute untrusted code merely by listing it.
5. Every tool revalidates approval, identity, Location and permissions at invocation time.
6. STDIO framing, cancellation, bounded payloads and shutdown are transport concerns only.
7. No independent Store, database, scheduler, agent runner or policy authority is created.

The product's canonical server and MCP adapter must have an explicit lifecycle owner. If the MCP transport cannot safely share the same in-process Engine, it must be a thin authenticated client of the canonical local server—not a second runtime.

## 5.1 Remaining security and migration gates

- Session environment values are durable in the owner-restricted vendor SQLite database, but are not cryptographically encrypted. They do not yet satisfy the encrypted-vault requirement.
- MCP filesystem access is confined to the resolved Location and uses handle/descriptor identity checks; explicit per-session authorization and Android physical verification remain open.
- The unattended shell lock is per runtime instance. A durable cross-process lock for manual invocations remains open; the vendor leader lease covers scheduled automation loops.
- Session/message records and auxiliary forms/permission history without a proven vendor semantic equivalent remain archived rather than being converted into executable history or permanent grants.
- Legacy automation guarantees have been integrated into the vendor shell executor where safe; the old executor must not remain as a second execution authority.

## 6. Migration order and deletion gate

1. Implement and wire the canonical inbound MCP adapter.
2. Move each legacy MCP tool to canonical services and preserve its documented wire contract where appropriate.
3. Route legacy MCP entry points to the adapter/client without opening the legacy Store.
4. Verify no remaining live consumer depends on legacy MCP execution or tables.
5. Only then remove the old MCP module and its dependencies.

The same gate applies to every legacy subsystem: trace provenance and consumers, migrate behavior and data, route all entry points through the canonical runtime, then remove the old implementation.

## 7. Acceptance evidence

B0 cannot be marked complete until the consolidated review demonstrates:
- one composition root and one canonical application graph;
- no legacy independent Store/Engine/scheduler execution paths;
- every public entry point reaches the same authorization and execution authority;
- all migrated data has an idempotent, non-destructive migration and recovery path;
- compatibility behavior and intentional gaps are documented;
- negative authorization, concurrency, cancellation and restart cases are covered by the final authorized validation.

This document is an architecture gate, not a claim that the MCP migration or B0 implementation is complete.


## 5.2 Auditoría de portabilidad legacy

La lista exhaustiva de módulos y su disposición se mantiene en [B0_LEGACY_CAPABILITY_AUDIT.md](B0_LEGACY_CAPABILITY_AUDIT.md). Los gaps enumerados allí bloquean la aceptación B0; no se permite cerrar por mera documentación si el comportamiento sigue sin integrarse.


## B0.16 — Secret providers externos

Se portaron Bitwarden CLI, 1Password CLI y secret-tool al resolver canónico `aflyx-orchestration::secrets`. Cada fuente usa argumentos fijos (sin shell), valida referencias, hereda solo variables necesarias, limita el proceso a 10 s y la salida a 64 KiB, no incluye stderr ni secretos en errores y mantiene caché en memoria de 30 s. La resolución se mueve a `spawn_blocking` para no bloquear workers async. No se persisten valores secretos; la redacción del workflow se aplica al resultado y a errores/salidas.


## B0.17 — Lectura MCP confinada sin carrera de symlink

`workspace_read` ahora usa `aflyx_backend::fs::read_confined_text`: resuelve dentro de la Location canónica, abre el archivo, comprueba que el handle y la ruta confinada siguen identificando el mismo objeto (dev/inode en Unix, volume/file index en Windows) y lee desde ese handle con límite de bytes. Se rechazan symlink escapes, traversal, NUL, archivos no regulares y contenido mayor al límite. La enumeración MCP también abre el directorio y enumera por descriptor estable en Unix; Windows comprueba identidad del handle antes y después. Queda pendiente autorización explícita por sesión/Location y verificación en dispositivo Android físico.


### Actualización de implementación — leases durables de workflows (28-12-2026)

- Se añadió la migración `20261228000000_aflyx_workflow_run_lease`: una fila única por workflow, vinculada al run y con estados `created`, `running` y `waiting_approval`.
- `start_run()` crea run y lease en una transacción SQLite `BEGIN IMMEDIATE`; otro proceso no puede iniciar un segundo run del mismo workflow mientras el lease esté vigente.
- El dispatcher HTTP/MCP reclama el lease con una transición atómica; dos dispatches concurrentes del mismo run no pueden ejecutar a la vez. Mientras ejecuta, renueva heartbeat cada 20 segundos.
- La espera de aprobación cambia el lease a `waiting_approval`, que no expira automáticamente; al reanudar, el dispatcher vuelve a reclamarlo. `finish_run()` cierra run y libera lease en la misma transacción.
- Un lease `created/running` sin heartbeat durante 120 segundos se recupera al siguiente intento de inicio: el run abandonado queda registrado como fallido y se libera el lease. No se expiran aprobaciones pendientes.
- El scheduler ya delega la ejecución al dispatcher canónico, en vez de ejecutar por un camino separado sin heartbeat/approval handoff.
- Se añadieron pruebas unitarias para exclusión, persistencia durante aprobación y recuperación de lease abandonado. **No se han ejecutado**; requieren la validación consolidada final.

