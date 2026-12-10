# 05 · Tools y Code Mode

## Estructura del rival

- OpenCode: `core/src/codemode/{index,instructions,discovery,invoke}.ts`, tool `execute`, `Bun.write`, `fetch`, `path`, `agent()`.
- DSH: PTC runtime, bindings tipados, sandbox Node.
- Aider: repo map tree-sitter, auto-commit, loop lint/test.
- Kimi: `/mcp-config` conversacional.

## Nuestro código

- `tools/codemode.rs`: intérprete Rust, tokens, AST, `read_file/list_dir/glob/grep/write_file/run_shell/search`, sandbox de workspace, presupuestos.
- `tools/port.rs`: traductor a Rust vía `rust-anything` con gate.
- `tools/reverse.rs`: ELF/PE/Mach-O/Zip/Wasm + strings.
- `tools/templates.rs`: 5 plantillas.
- `tools/diffview.rs`: diff estilo GitHub.
- `tools/scaffold.rs`: Creator mode de plugins/skills.

Tests reales: `codemode_ejecuta_programa_real_con_sandbox`, `crea_plugin_valido_en_directorio_temporal`, `plantillas_generan_proyecto_y_checkpoints_funcionan`, `analyses_real_system_binary`, `parsea_rangos_y_atajos`.

## Punto exacto

- **HECHO**: Code Mode, port, reverse, templates, diff, creator.
- **PARCIAL**: `port` depende de `rust-anything` externo; sin `agent()` dentro del intérprete.
- **FALTA**: repo map, auto-commit por tool-call, MCP wizard conversacional.

## Mejora

Integrar `agent()` como binding de Code Mode y añadir repo map en Rust puro.
