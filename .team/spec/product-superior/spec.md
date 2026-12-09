# Spec: Producto superior (síntesis competitiva)

> Estado: revisada · Dueño: usuario · Fecha: 2026-12-08
> Fuentes: `.team/competitor-tui-cli.md`, `.team/opencode-v2-map.md`, specs `settings-tui` y `ui-superior`.
> Evaluación honesta del estado actual: `.team/honest-gap-assessment.md` (aún NO superior en agente/multimedia).

## Objetivo
Construir un harness que contenga **lo mejor de cada competidor**, lo que cada uno tiene de único, y que **explote sus debilidades reales**, con OpenCode v2 como línea base a superar. Todo en Rust, coste $0, portable y con binario nativo para Termux/Linux/macOS/Windows.

## Principio de superioridad frente a OpenCode v2
OpenCode gana por TUI, contrato de 195 ops, protocol-first, keybinds/temas, worktrees y servidor local. Nosotros **superamos** donde ellos son débiles:
- **Rust puro, un binario** vs TypeScript/Bun + `opentui-sys` nativo (parches en Android/Windows).
- **Fail-closed y cero telemetría** vs sandbox relajado/telemetría de competidores.
- **Estabilidad versionada** vs developer preview con breaking changes (dsh) y cambios frecuentes.
- **Sin Electron/React/Node** en runtime vs OpenCode/ZCode/Cline/Electron.
- **Monetización propia (QvaPay) sin lock-in de proveedor** vs Zen/Go, Claude/ChatGPT, Kimi.
- **Termux nativo como target de primera clase** con install aislado/upgradeable.

## Matriz: tomar / mejorar / explotar

| Capacidad | Mejor rival | Qué tomamos | Cómo lo superamos / explotamos su debilidad |
|---|---|---|---|
| TUI por paneles, palette, `@` archivos, `!` shell, `/btw`, tabs, undo/redo | OpenCode v2 | Leader `Ctrl+X`, `Ctrl+P`, temas/keybinds, navegación, worktrees | Ratatui puro, sin `.so` nativa; táctil/ratón; tema en caliente; render propio libre de Electron |
| Contrato/API/SDK y parity | OpenCode v2 | Protocol-first: contrato versionado → CLI/TUI/desktop | Contrato **Rust** con `serde` + tests de golden/parity, sin generador TS; versionado semver y sin breaking changes silenciosos |
| Todo es plugin / Creator mode | DeepSeek dsh | Plugins intercambiables, trajectory view, subagentes que hablan entre sí | Plugins **locales** (TOML + Markdown, sin npm), fail-closed; trajectory view sobre `/v1/events`; comunicación bidireccional padre↔subagente |
| Auto-skills que aprenden y memoria | Hermes | Auto-skills, FTS5, modelado usuario | Aprendizaje **opt-in** con consentimiento y borrado; mismo binario sin Python/Node/VM |
| Seguridad y sandbox | (debilidad de dsh/Qwen/ZCode) | — | Sandbox fail-closed por defecto, logs de sesión **nunca** se suben, MCP desactivado hasta autorización explícita, token efímero en servidor, permisos `allow/deny/ask` |
| Voz, imágenes, Agent Arena, worktrees | Qwen Code | Voz, `image_gen`, arena multi-modelo, worktrees | Features opcionales en Rust (`ratatui-image`, `rodio`), sin daemon sin auth; arena sobre proveedores BYOK |
| Binario único y arranque rápido | Kimi Code / Codex | Single binary, arranque en ms | Multi-proveedor (no atado a Kimi/OpenAI) y nativo Windows sin Git Bash |
| Checkpoints, Plan/Act, agentes con cron, conectores chat | Cline | Diffs revisables, planes, cron, Telegram/Discord | Aprobación inteligente por scopes (no fatiga), scheduler en `local_automation`, sin Node/Tauri/Bun |
| Git-native y leaderboards | Aider | Repository map, edit formats, métricas | Git embebido en Rust y eventos/trayectoria pública local (sin telemetría) |
| Multi-superficie con misma cuenta | Claude Code / ZCode | CLI/IDE/desktop/web con estado compartido | Mismo `aflyxd` para TUI, VS Code y web; sin suscripción forzosa; sesión portable con licencia firmada |
| Marketplace y trust levels | Kimi/Cline | Marketplace de skills/MCP/plugins con nivel de confianza | Comisión 25–30%, creador 70–75%, cobro QvaPay, licencias MIT/Apache auditadas |
| OpenCode Zen como proveedor | OpenCode | Catálogo real, endpoints nativos, upgrade a Go | Lo tratamos como **proveedor más**, sin copiar su nube ni su `/zen/go/v1/usage`; nombres nativos y `region_supported` |

## Funcionalidades que DEBEMOS tener para ser "mejor que todos"

### P0 — Base (en curso)
- [x] Rust 1.98, 65+ tests, clippy limpio, auditoría y code review aplicadas.
- [x] Settings por capas, temas JSON, keybinds, catálogo de proveedores, upgrade de plan.
- [x] `new`/`port`/`reverse`/`diff`, install aislado Termux con rollback.
- [ ] Binario release estable Termux + verificación en el teléfono.
- [ ] Compuertas de calidad finales sobre TUI/settings.

### P1 — Lo que OpenCode tiene y nosotros debemos igualar/superar
- [ ] `aflyx tui` con paneles, command palette `@`/`!`/`/btw`, tabs, undo/redo, worktrees, temas y táctil.
- [ ] Contrato de API versionado y tests de parity contractual (empezar por los endpoints ya implementados).
- [ ] Subagentes: `agents/*.md`, tool `task`, `session.fork`, background, inbox y **mensajería bidireccional** (de dsh).
- [ ] Trajectory view en TUI sobre `/v1/events` con payload/tiempos (de dsh).
- [ ] Auto-skills con consentimiento y memoria FTS5 local (de Hermes, sin su peso).
- [ ] Plan/Act y aprobación por scopes `allow|deny|ask` con diálogo TUI (de OpenCode/Cline, sin fatiga).

### P2 — Diferenciadores
- [ ] Voz e imágenes como features opcionales; entrada de vídeo estilo Kimi.
- [ ] Agent Arena: mismo prompt en varios proveedores/worktrees con comparación local.
- [ ] Scheduler/cron con entrega a Telegram/Discord (de Cline/Hermes), sin servicios propios.
- [ ] Marketplace de skills/plugins/temas con trust levels y cobro QvaPay.
- [ ] LSP y MCP OAuth PKCE; ACP como adaptador.
- [ ] Desktop/web en Rust (WASM/GUI) sobre la misma API, sin TS escrito a mano.

## Criterios de aceptación
- [ ] Cada función de la matriz tiene un test y una spec viva.
- [ ] Ninguna dependencia de Node/Bun/Electron/React en el binario principal.
- [ ] Termux, Linux, macOS y Windows comparten el mismo código y contrato.
- [ ] Ninguna debilidad explotada reintroduce telemetría, lock-in o sandbox flojo.
- [ ] La CLI/TUI supera a OpenCode v2 en: arranque, portabilidad, ausencia de runtime externo, segurança y monetización del creador.

## Decisiones
- No replicar 195 endpoints por conteo: crecer por contrato versionado y parity real.
- No copiar Code Mode sin sandbox (riesgo documentado en `RUST-RISKS.md`).
- No admitir modelos gratuitos de OpenCode Zen desde otros clientes: respetar la nota oficial y apuntar a Go.
