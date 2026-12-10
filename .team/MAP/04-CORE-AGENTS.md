# 04 · Core /loop de agente, tools, permisos, subagentes

## Estructura del rival (OpenCode + DSH + ZCode)

```mermaid
flowchart TB
  LLM["LLM.streamText"] --> PROC["SessionProcessor.process"]
  PROC --> TOOL["registry de tools + Schema"]
  TOOL --> PERM["permission.ask allow/ask/deny"]
  PERM --> HOOKS["hooks before/after"]
  HOOKS --> EXEC["execute"]
  EXEC --> BUS["bus.publish(Event.Session.Idle)"]
  PROC --> SUB["task tool: fork/background/inbox"]
  SUB --> STATE["running/parked/completed/failed/killed/lost (ZCode)"]
  STATE --> MSG["SendMessage / TaskStop / notificaciones tipadas"]
  PROC --> MEM["auto-memory + compaction"]
```

Archivos exactos del rival: `core/src/session.ts`, `core/src/tool.ts`, `core/src/permission.ts`, `core/src/bus.ts`, `core/src/tool/plugin/subagent.ts`.

## Nuestro código

- `server.rs`: loop `chat` y `chat_stream`; permisos por scopes; `runtime_lock` con guard.
- `context_engine.rs`: compactación (test `preserve_system_and_latest_message`, `hostile_window_and_utilization_values_do_not_overflow`).
- `agent_pool.rs`: estados, SendMessage, TaskStop, watchdog, persistencia SQLite, notificaciones y backoff.
- `tool_registry.rs`: registry con deny-list y deferred discovery.
- `memory.rs`: consentimiento y detección de secretos.

## Punto exacto

- **HECHO**: stream, permisos fail-closed, subagentes con estados y persistencia, compactación segura.
- **PARCIAL**: auto-skills que aprenden, curator, memoria FTS5 real (hoy LIKE acotado), tool registry sin cablear al loop del todo.
- **FALTA**: background/inbox completo, agent view con attach/logs/respawn, MoA/fallback avanzado.

## Test de paridad requerido

Secuencia completa: prompt → tool call → permiso deny/allow → ejecución → evento → persistencia → reanudación, con el mismo orden de estados que OpenCode.
