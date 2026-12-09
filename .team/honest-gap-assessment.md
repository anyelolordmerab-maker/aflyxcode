# Evaluación honesta: ¿es ya la CLI/TUI superior?

> Fecha: 2026-12-08 · Medido sobre el código real, no sobre la spec.

## Veredicto

**NO.** No es superior "en todo". Es superior en portabilidad, tamaño, seguridad y herramientas de sistema; **está por debajo** en capacidades de agente conversacional, multimedia y ecosistema. Declarar superioridad absoluta ahora sería falso.

## Lo que SÍ es mejor o único hoy

| Dimensión | Estado | Por qué es superior |
|---|---|---|
| Portabilidad | ✅ Mejor | Un crate Rust, binario de 7,5 MB (CLI) y 25 MB (daemon), tar.zst ~10 MB; Linux/macOS/Windows/Termux sin Node/Bun/Python/Electron. Rivales: 200–280 MB con runtime. |
| Seguridad | ✅ Mejor | Fail-closed, 0 `unwrap` en producción, auditoría aplicada, secretos redactados, SQLite 0600, MCP con timeout, permisos dialog. Rivales: logs subidos (dsh), daemon sin auth (Qwen/ZCode), sandbox laxo. |
| Instalación/upgrade | ✅ Único | `~/.local/aflyxcode` aislado, `current` + versiones + SHA-256 + rollback. No toca `$PREFIX/bin`. |
| Herramientas de sistema | ✅ Único | `new` (5 plantillas), `port` (rust-anything con gate), `reverse` (ELF/PE/Mach-O), `diff` estilo GitHub; todo en un binario. |
| Config/TUI base | ✅ Parcialmente mejor | Capas, temas JSON, keybinds, palette, `@rango`, `!shell`, `/` commands, diálogos, toolbar, animación de arranque. |
| Observabilidad local | ✅ Mejor que la versión anterior | Sesión persistente en JSON, métricas de RAM/disco/plugins/MCP en vivo, árbol de progreso y diff real de git dentro de la TUI. Tokens/coste siguen en modo local hasta conectar `/v1/status`. |
| Cumplimiento desde Cuba | ✅ Único | Catálogo con `region_supported`, OpenCode Zen como proveedor, upgrade lo paga el proveedor, sin reventa de claves, modelo QvaPay. |

## Dónde es INFERIOR (severidad)

| Sev | Gap | Evidencia real | Rival que lo supera |
|---|---|---|---|
| **P0 Crítico** | No hay bucle de agente en la TUI: no puedes mantener una conversación con streaming, tool calls ni respuestas de modelo desde la TUI | `tui.rs` solo maneja comandos locales; `/models` imprime catálogo, `/arena` dice "próxima fase" | Todos: Claude, OpenCode, dsh, Qwen, Kimi, Codex, Cline |
| **P0 Crítico** | Sin imágenes, voz ni vídeo en la TUI | `Cargo.toml` solo tiene `ratatui` y `crossterm`; no hay `ratatui-image`, `rodio`, protocolos Kitty/iTerm2/Sixel | Qwen (voz, imagen, vídeo), Kimi (vídeo), Claude (imagen/voz), Aider (voz/imágenes) |
| **P0 Crítico** | Sin resaltado de sintaxis real ni LSP | No hay `syntect`/`tree-sitter`/`lsp`; el diff colorea por `+/-` | OpenCode, Qwen, ZCode, Cursor, Claude |
| **P0 Crítico** | API muy por debajo del contrato de referencia | `server.rs` tiene **26 rutas** frente a las 195 de OpenCode v2 | OpenCode v2 |
| **P1 Alto** | Subagentes/agent teams no existen en la UI; `orchestrator.rs` hay DAG pero no se puede usar desde la TUI | No hay comando `task`/`agent spawn` en `tui.rs` | dsh (equipos 8→16), Qwen (Agent Teams/Arena), Claude, Cline |
| **P1 Alto** | Trayectoria/observabilidad no conectada al event journal real | `/timeline` inserta texto fijo; `/cost` muestra 0 fijo | dsh (trajectory view), OpenCode (`/api/event`), Cline (checkpoints) |
| **P1 Alto** | Worktrees solo se listan (`git worktree list`), no se crean/gestionan | `list_worktrees()` | OpenCode, Qwen |
| **P1 Alto** | Auto-skills no aprenden; `memory.rs` valida pero no genera skills | No hay learning loop | Hermes, Qwen `/learn` |
| **P1 Alto** | Sin desktop/web reales (solo planes); sin marketplace ni cobros QvaPay implementados | No hay crate WASM ni adaptador de pago | Claude, ZCode, Qwen, Kimi/Cline |
| **P2 Medio** | Sin Localización/idiomas; español e inglés parciales | textos fijos en español | Qwen (árabe/chino/ruso) |
| **P2 Medio** | Sin rate limiting ni pairing/canales de mensajería en producto | No hay adaptadores | Hermes, Cline, Claude |

## Lo que debemos construir para superioridad ABSOLUTA (exclusivo y con marca)

1. **Núcleo universal Rust**: un binario, seis plataformas, cero runtime externo, ~10 MB comprimido. Nadie más lo tiene con agente + tools + diff + TUI.
2. **Agente fail-closed y cero telemetría**: ningún log de sesión sale del dispositivo; aprobación `a/r/d`; trayectoria firmada local; rollback. Es el anti-dsh/anti-Qwen.
3. **Toolchain universal**: `aflyx new | port | reverse | diff` en un solo ejecutable. Ningún rival lo agrupa.
4. **Catálogo neutral con proveedores reales**: nombres nativos, BYOK, `region_supported`, upgrade Zen→Go sin lock-in ni reventa de claves. Ventaja legal desde Cuba.
5. **Monetización del creador**: marketplace con 70–75% al creador y cobro QvaPay, sin Stripe ni cuenta US.
6. **Upgrade atómico aislado**: versiones + SHA + rollback en caliente, sin tocar otros agentes.

## Plan para cerrar los P0/P1 (en este orden)

- **F1**: bucle de agente en la TUI: mensajes, streaming desde `/v1/chat` (ya existe), tool calls, permisos y sesión persistente en SQLite. ~1–2 semanas.
- **F2**: multimedia como features opcionales: `ratatui-image` (Kitty/iTerm2/Sixel, fallback ASCII), `rodio` para voz, entrada de vídeo/imagen vía archivo y proveedores vision. ~1 semana.
- **F3**: LSP + resaltado de sintaxis propios (sin tree-sitter completo), y crecer el contrato de 26 a ~60 rutas con parity real, no por conteo. ~1–2 semanas.
- **F4**: subagentes con mensajería bidireccional, agent teams, trayectoria real desde event journal, worktrees create/list, auto-skills con consentimiento. ~2 semanas.
- **F5**: desktop/web en Rust→WASM sobre la misma API, marketplace y adaptador QvaPay. ~2 semanas.

## Criterio para decir "superior" oficialmente

No basta con que CI esté verde. Deben cumplirse:
- [ ] TUI conversacional con streaming y herramientas (P0).
- [ ] Imagen + voz funcionando en al menos un terminal y un SO (P0).
- [ ] Resaltado/LSP y contrato crecido con tests de parity (P0).
- [ ] Subagentes y trayectoria real desde eventos (P1).
- [ ] Install + SHA + rollback verificados en Termux y al menos otro SO (ya ✅ en Termux).
- [ ] Diseñador y auditoría aprobando la interfaz final.

Hasta entonces: **superior en arquitectura y portabilidad, inferior en capacidades de agente y multimedia**.
