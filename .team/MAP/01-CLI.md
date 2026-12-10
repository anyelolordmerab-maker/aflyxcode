# 01 · CLI

## Estructura del rival (OpenCode v2.4.3)

```mermaid
flowchart LR
  ENTRY["cli/bin/opencode.cjs"] --> MAIN["cli/src/index.ts (main)"]
  MAIN --> SPEC["cli/src/framework/{cli,spec,runtime}.ts"]
  SPEC --> RUN["cli/src/run/{run,ui,noninteractive}.ts"]
  SPEC --> HANDLERS["cli/src/commands/handlers/*"]
  HANDLERS --> SERVICES["cli/src/services/{standalone,server-connection,service-urls,web-ui}.ts"]
```

Comandos reales: `upgrade/update`, `uninstall`, `acp`, `api`, `debug`, `auth`, `mcp`, `plugin`, `models`, `stats`, `mini`, `run`, `session`, `service`, `reload`, `machine`, `pair`, `serve`.
Flags reales: `--server`, `--standalone`, `--auto`, `--continue/-c`, `--session/-s`, `--prompt`, `--wizard`, `--log-level`, `--print-logs`.

## Nuestro código

- `crates/aflyx/src/aflyx_main.rs`: entrada del bin `aflyx`.
- `crates/aflyx/src/cli.rs`: 27 comandos (`new`, `port`, `reverse`, `diff`, `settings`, `checkpoint`, `agent`, `plugins`, `skills`, `status`, `capabilities`, `policy`, `workflows`, `workflow-create`, `workflow-validate`, `approve`, `run`, `disable`, `runs`, `events`, `mcp-servers`, `mcp-tools`, `mcp-call`, `tui`, `code`, `post`, `help`).
- Tests: `cli::tests::cursor_query_is_percent_encoded`, `cli::tests::resource_ids_are_path_safe`, `tests/cli_real.rs` (7 tests ejecutando el binario real).

## Punto exacto

- **HECHO**: comandos propios + los de OpenCode que tienen dato local (`settings`, `mcp`, `plugin`, `session` parcial, `tui`, `code`, `diff`).
- **FALTA**: `upgrade/update` real con canales, `uninstall`, `pair`, `machine`, `--completions` propio, `mini --fork/--replay/--replay-limit`, `--wizard` interactivo, `--auto` con política.
- **Mejora**: un solo binario para 6 SO con el mismo contrato, sin Bun/Node.

## Test de paridad requerido

Ejecutar el binario real con cada flag del rival y comparar: presencia, formato de salida, código de error y efecto en persistencia.
