# Mapa de rivales en Rust (ports y competidores) — investigación 2026-12-14

> Fuentes: GitHub API, READMEs oficiales de cada repo y el binario instalado `~/opencode-243-isolated/bin/opencode-243`. No se ejecutó `cargo build/test` en Termux.

## 1. Ports directos de OpenCode escritos en Rust

| Repo | Estado / versión | Binario y superficies | Exactitud frente al OpenCode instalado | Qué podemos extraer |
|---|---|---|---|---|
| [sphinxid/ocd](https://github.com/sphinxid/ocd) | Activo, sigue **v2.4.6** (incluye 2.4.3) | `ocd`: CLI + TUI + HTTP (207 rutas) + web UI + plugin helper Bun. Lee `opencode.json`, `.opencode/`, `~/.config/opencode`, sesiones y `OPENCODE_*`. | **402/426 escenarios byte-idénticos** contra 2.4.6. Difiere en renombrados, tiempos y orden de eventos. Arranca en 63 ms vs 289 ms, 35 MB vs 132 MB, binario 117 MB vs 273 MB. | Arquitectura de un solo binario con servidor en background; tabla de compatibilidad escenario por escenario (`docs/PARITY.md`); 207 rutas reales como lista de chequeo para nuestro contrato de 195; logger de eventos para diferencial. |
| [Eternal130/OpenCode-Rust](https://github.com/Eternal130/OpenCode-Rust) | Activo, anclado a **v2.0.24** | `opencode-rust` + `oc-pty`: 40 comandos CLI, 141 operaciones HTTP, TUI con `opentui-rust` (renderer solid sobre ratatui + taffy), 63 temas byte-iguales, plugin host Bun. | Contrato OpenAPI semánticamente idéntico al de 2.0.24; golden frames TUI (35 Tier-A byte-equal), DB SQLite lectura/escritura bidireccional; 3951/3951 tests. Desfasado frente a 2.4.3. | **Lo más valioso para la interfaz**: `opentui-rust` (chips, extmarks, flex, border, ScrollBox) y `oc-theme` (63 temas). `oc-tui-core` para keymap; `oc-ai` para protocolos; `oc-pty` daemon para PTY persistente. Verificables con golden frames. |
| [Reliary/ocserve](https://github.com/Reliary/ocserve) | Activo, anclado a 1.19.5/2.2.5 | `ocserve`, `ocserve-inspect`: solo servidor, 188 endpoints v1 + 169 v2, SSE incremental, SQLite acotado. | Lejos de 2.4.3, pero útil como implementación de referencia de SSE y paginación `data+cursor`. | Estrategia de SSE y de inspect de contrato. |
| [vakandi/opencode-rust](https://github.com/vakandi/opencode-rust) | Activo, config 1.0.7 | `opencode` (ROCode): CLI + TUI + HTTP + plugins propios, slash/@/paleta. | Muy por detrás de v2. | Diseño de plugins propios y paleta. |
| [MurrayHill1127/reopencode](https://github.com/MurrayHill1127/reopencode) | Activo, ⭐1.6k, Rust 1.75+ | `reopencode`: TUI ratatui + axum (29 endpoints), 18 herramientas, 14 proveedores, 1888 tests. | Alega paridad v2 sin versión declarada frente a 2.4.3. | **Ideas de UI moderna**: header con título+barra de contexto, panel izquierdo de sesiones, panel derecho de info (contexto/MCP/LSP/diff), footer con ruta/modelo/tokens; `Ctrl+B`, `Ctrl+R`, `Alt+E`, `Alt+K`, `Ctrl+P`, `Ctrl+M`; `!shell`. Podemos adoptar ese layout para vernos mejor. |
| [ChrisFeldmeier/OpenCodeRust](https://github.com/ChrisFeldmeier/OpenCodeRust) | Fork de vakandi | Añade plugin/LSP/web. | Derivado; útil como comparación de forks. | LSP y plugins. |
| [Blankeos/crabcode](https://github.com/Blankeos/crabcode) | Activo | TUI con UX OpenCode; sin HTTP ni plugins. | No drop-in. | Decoración y microinteracciones. |
| [rodri45l/opencode-rs](https://github.com/rodri45l/opencode-rs) | Pre-alpha | Servidor wire-compatible. | Insuficiente. | Contrato. |
| [anomalyco/opencode-rune](https://github.com/anomalyco/opencode-rune) | Activo | Desktop Rust. | No CLI/TUI. | Superficie desktop. |
| [FusionCodeAI/fusion](https://github.com/FusionCodeAI/fusion) | Activo | Rival nativo Termux. | Alternativa móvil. | Estrategia Termux. |
| [maxeonyx/oc](https://github.com/maxeonyx/oc), [nick-at-equalparts/RustyCode](https://github.com/nick-at-equalparts/RustyCode), [ErikBPF/opencode-tui](https://github.com/ErikBPF/opencode-tui) | Pequeños/archivados | TUIs mínimos. | Referencia indirecta. | Atajos y rendering simple. |

## 2. Otros agentes CLI/TUI en Rust (competencia amplia)

| Repo | ⭐ | Qué es | Extracción posible |
|---|---:|---|---|
| [Kuberwastaken/claurst](https://github.com/Kuberwastaken/claurst) | 10.3k | Agente de código en Rust, CLI/TUI propia. | Patterns de agent loop y figura de "builders who ship". |
| [1jehuang/jcode](https://github.com/1jehuang/jcode) | 22.6k | Harness de alto rendimiento para multi-agente. | Multi-agente/worktrees paralelos (nuestro `agent_pool` puede crecer aquí). |
| [srothgan/claude-code-rust](https://github.com/srothgan/claude-code-rust) | 288 | Frontend TUI nativo para Claude Code. | Cómo un TUI Rust habla con un agente externo (nuestro ACP). |
| [graykode/abtop](https://github.com/graykode/abtop) | 3.9k | Monitor tipo htop para agentes (tokens/contexto/límites/puertos). | **Sidebar de métricas en vivo** (ya tenemos snapshot; podemos mejorarlo con este formato). |
| [Dicklesworthstone/coding_agent_session_search](https://github.com/Dicklesworthstone/coding_agent_session_search) | 1.4k | TUI/CLI unificado que indexa sesiones de 30+ proveedores con búsqueda híbrida. | Nuestro historial/session search + FTS5. |
| [herdrdev/herdr](https://github.com/herdrdev/herdr) | 55k | Runtime donde viven los coding agents. | Aislamiento y ciclo de vida de agentes. |
| [ByteAsk/cli](https://github.com/ByteAsk/cli) | 955 | Fork Rust de Codex CLI con build/debug/sanitizers. | Herramientas de compilación y perfilado. |
| [gregor-tokarev/request-eagle](https://github.com/gregor-tokarev/request-eagle) | 33 | Cliente API nativo con scripts TOML, vim mode y panel de agente. | Editor de requests y vim mode (ya tenemos vim). |
| [Dragent-Term/dragent](https://github.com/Dragent-Term/dragent) | 8 | Equipos de agentes en worktrees aislados. | Worktrees + delegación. |

## 3. Lo que nos falta realmente frente a los ports Rust

1. **Renderer tipo opentui**: chips/extmarks virtuales, flex/taffy y golden frames. Hoy usamos `ratatui` con líneas de texto y estilos; es equivalente funcional pero no byte-idéntico.
2. **63 temas byte-iguales** (`oc-theme` de OpenCode-Rust) frente a nuestros 8 bundled.
3. **207 rutas HTTP** de `ocd` frente a nuestras 195 (faltan 12 por identificar; candidatas: notificaciones push/mobile, `context usage`, v1 history import, artifact endpoints de 2.4.5/2.4.6).
4. **Web UI real**: `ocd` incluye web UI en el mismo binario; la nuestra es un dashboard propio sin framework (eventos + sesiones + envío).
5. **PTY daemon persistente** (`oc-pty`) frente a nuestro PTY en proceso.
6. **Plugin host Bun** para plugins de comunidad: el rival los ejecuta sin cambios; nosotros tenemos SCL y registro MCP, no compatibilidad con plugins JS.
7. **Speech models y rich_media** (imágenes/vídeo inline) que `ocd` marca como no implementados: oportunidad para superarlo (ya tenemos póster y apertura externa; falta inline real).
8. **Golden frames** y replay de sesiones para verificar paridad visual y de eventos.

## 4. Orden de trabajo propuesto (sin saltos)

1. Extraer las 12 rutas que faltan de `ocd` y ampliar el contrato de 195 a 207 con tests.
2. Adoptar el layout de `reopencode` (header/sidebar derecha/footer) y mejorarlo con los temas de `oc-theme`.
3. Añadir golden frames para la TUI con el formato de OpenCode-Rust (`tools/parity`), comparando contra nuestro propio oráculo y contra el binario instalado.
4. PTY daemon persistente (`oc-pty`) y plugins Bun opcionales (degradación explícita en Termux).
5. Rich media inline (imagen/vídeo en la TUI) y speech models.

> Nota: todo lo anterior se decide contra el **binario instalado** (`opencode-243`), no contra los READMEs. Los READMEs sólo marcan dónde mirar.
