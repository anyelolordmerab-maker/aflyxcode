# AflyxCode architecture decisions — cumulative implementation log

1. `aflyxd` owns state and scheduling. CLI, TUI, VS Code and web are clients.
2. The same server process owns the automation scheduler. SQLite is the durable queue/state store.
3. Automation is not delegated to Cloudflare Workers. Workers are edge gateways only; execution remains on a user-controlled host/runner.
4. Provider adapters are built-in Rust modules; the first slice implements OpenAI-compatible Chat Completions, Anthropic Messages and Gemini generateContent.
5. OpenCode Zen and any other OpenAI-compatible service can be configured by base URL and key where its supported API/auth contract allows. OpenCode Go OAuth is not implemented in this slice; do not spoof its authentication protocol.
6. Paid providers are opt-in. The router must not silently switch to a paid provider outside the user's configured allowlist.
7. Budget accounting reserves a conservative estimate before requests, then reconciles reported usage. This is not a guaranteed provider-side hard cap; set provider billing limits too.
8. The VS Code integration uses the official VS Code editor/workbench as the editor host. Aflyx adds its agent/server/tree/status integration and should later contribute LSP/DAP/Test/Task adapters. It does not reimplement or bundle the VS Code editor.
9. No Ollama or llama.cpp dependency. The Aflyx Rust inference engine remains a later, separately benchmarked milestone.

10. Conversation source is immutable; context compaction produces a proposal, never a destructive rewrite.
11. System/user requirements remain protected by the first context planner; token estimates are labelled estimates until provider tokenizers are used.
12. Tool schemas are deferred and bounded; no irrelevant padding is returned. The local MCP stdio server is integrated with `rmcp`; the external MCP client pool and unified model tool loop remain separate milestones.
13. Durable memory is scope-bound and requires explicit consent; automatic extraction is disabled. Soft-forget is not secure erasure from WAL/backups.
14. Community complaints and issue reports inform failure-mode tests, not unsupported claims of competitor-wide defects.


## V0.6 decisions

- Local automation is a first-class runtime feature, not a cloud-only scheduler.
- Workflow definitions are declarative, persisted, and disabled until explicit approval. Triggers v0.6: manual, startup-on-server-boot, and interval; file watchers follow later. A SQLite runtime lock serializes legacy automations, local workflows and MCP child-process runs globally, to protect small devices.
- Actions use typed variants; process actions are argv-only and never pass through a shell.
- Termux:API commands require a per-command allowlist; the default is empty. Android capabilities are exposed individually, not as unrestricted device control.
- MCP uses the official Rust `rmcp` SDK. The first server transport is stdio and the tool surface is workspace-scoped.
- ACP is a separate editor-agent protocol. Use the official Rust SDK; do not write an ad-hoc incompatible ACP implementation. v1 is the stable baseline; v2 remains opt-in until stable.
- Agent Skills remain portable `SKILL.md` directories with progressive disclosure. Plugins are declarative manifests first; native dynamic loading is prohibited.
- Android persistence is split into foreground, scheduled OS work, and best-effort process-live modes. No promise of invisible always-on execution.


## V0.8 decisions

- Split `aflyx` client and `aflyxd` server into separate binaries; the server remains the sole state owner.
- CLI and terminal console use the same authenticated HTTP API as the web and editor clients; no direct SQLite access.
- Terminal console commands are product operations, not a shell. Arbitrary process execution remains behind reviewed workflow definitions, executable allowlists, and explicit approval.
- Capability discovery is authenticated and versioned by the server package; clients must degrade gracefully when a capability is absent.
- Client credentials are environment-sourced and never accepted as command-line flags.


## V0.9 decisions

- `file_changed` uses persistent SQLite polling rather than requiring inotify/FSEvents/ReadDirectoryChangesW, so the baseline works on Termux/Android and other platforms without a platform-specific daemon.
- Polling interval is 10–3600 seconds; target files are regular workspace files no larger than 1 MiB; scheduler inspection is capped at 128 workflows per tick.
- Fingerprints include content and metadata. A pending change preserves the previous fingerprint until completion/recovery. The server rebases after a run before releasing the global runtime lock to suppress self-trigger loops.
- CLI exposes the effective security policy and JSON workflow creation, but creation never implies approval or execution.

- La extensión VS Code solo crea borradores pendientes; aprobar y ejecutar son acciones separadas que requieren scopes y confirmación de usuario. Los paths devueltos por el servidor se rechazan si contienen separadores/backtracking o prefijos de unidad no confiables.


## V0.10 decisions

- Add a non-mutating workflow preflight endpoint so clients can check policy compatibility before submitting a draft. It uses the same server-side validator as create; create and execution still revalidate.
- Process and Termux actions on Unix get a dedicated process group, enabling group termination on timeout. This is a containment improvement, not a sandbox. Other operating systems require native process supervisors before equivalent claims are made.
- Keep CLI/TUI as API clients. Validation, creation, approval, execution and disable remain distinct operations.

## V0.11 — outbound MCP governance

- Se adopta `rmcp` 3.12.1 oficial como cliente MCP; no se reimplementa JSON-RPC ni el framing stdio.
- Transportes admitidos: stdio mediante child process y Streamable HTTP mediante reqwest/rustls. El protocolo HTTP+SSE antiguo no se implementa.
- Los servidores se declaran en configuración local, nunca mediante endpoints de alta remota.
- Se separa descubrimiento (`mcp:read`) de ejecución (`mcp:call`). La ejecución requiere además allowlist exacta por servidor.
- Se opta por conexión por operación en este incremento para limitar procesos vivos y complejidad de lifecycle en Android. `tools/list` se cachea 30 s. La persistencia de conexiones requiere un supervisor con health checks, cancelación, restart policy y límite global de procesos antes de activarse.
- MCP no se conecta aún al ciclo de herramientas del modelo: los modelos actuales no implementan tool-calling multi-turn uniforme para OpenAI-compatible, Anthropic y Gemini. Se exponen operaciones gobernadas a CLI/TUI/UI/VS Code sin simular autonomía inexistente.

## MCP runtime lifecycle details

- Máximo 16 servidores declarados; se conectan bajo demanda, no en el arranque.
- Máximo 4 operaciones MCP activas en el servidor; cada servidor serializa sus solicitudes mediante un mutex para preservar el orden y limitar la presión de recursos en Android.
- Las conexiones se conservan entre solicitudes y se retiran tras 300 s sin uso. Si una conexión ya está cerrada, la siguiente solicitud la vuelve a inicializar.
- `tools/list` es paginado por cursor; cada página se cachea 30 s. Se exponen como máximo 512 herramientas por página, 64 KiB de schema por herramienta y 256 KiB de schemas agregados por respuesta.
- Se auditan eventos de descubrimiento e invocación en SQLite, excluyendo argumentos y secretos.
