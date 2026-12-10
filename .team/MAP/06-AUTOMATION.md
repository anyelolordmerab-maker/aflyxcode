# 06 · Automatización local real

## Estructura del rival

- OpenCode: `core/src/automation/{index,cron,scheduler,template}.ts` + API `experimental.automation.*`.
- Cline: `schedule create --cron|event`, `export/import YAML`, entrega a adaptadores de chat.
- Hermes: cron con entrega multiplataforma y cola durable.
- Qwen: `/loop` + cron + goals.

## Nuestro código (real)

- `local_automation.rs`: triggers `Manual/Startup/Interval/FileChanged`, validación estricta, fingerprint, polling acotado.
- Acciones: `Process`, `WriteFile`, `CopyFile`, `TermuxApi`, `Delay`.
- Sandbox: allowlist exacta, argv-only, `env_clear`, cwd dentro del workspace, `process_group(0)`, kill de grupo, salida acotada, timeouts.
- `automation.rs`: scheduler, `finish_run` con guard, persistencia de runs.
- `store.rs`: workflows, runs, event journal, file triggers.

Tests: `rejects_interval_that_would_spin`, `rejects_shell_and_unapproved_termux_commands`, `file_change_trigger_requires_bounded_workspace_file_and_ten_second_poll`, `file_fingerprint_tracks_content_and_missing_to_created_transition`, `local_file_workflow_writes_atomically_inside_workspace`, `terminating_the_group_kills_grandchildren`, `timeout_kills_the_job_and_persists_the_run`.

## Punto exacto

- **HECHO**: disparadores manuales, startup, intervalo y cambio de archivo; acciones sandboxadas; persistencia y eventos.
- **FALTA**: cron con timezone, `export/import YAML`, triggers webhook/evento, aprobación interactiva en TUI, acción `agent`.
- **Mejora**: endurecer el scheduler con `tokio-cron` y firma de workflows.

## Test de paridad requerido

Crear workflow con cron, exportar/importar YAML, dispararlo por tiempo y por archivo, verificar run persistido y evento SSE.
