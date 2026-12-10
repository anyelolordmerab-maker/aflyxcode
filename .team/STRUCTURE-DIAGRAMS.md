# Diagrama de estructuras de la competencia y mapa exacto hacia la paridad total

> Fecha: 2026-12-10 · Fuente: investigación real de los binarios instalados (OpenCode 2.4.3/2.0.31, DSH, Hermes) y docs oficiales del resto. Estado del producto medido con tests reales.

## 1. Estructura canónica de un harness moderno (lo que TODOS tienen)

```mermaid
flowchart TB
  subgraph SUPERFICIES
    CLI["CLI<br/>comandos, flags, --json, headless"]
    TUI["TUI fullscreen<br/>paneles, diálogos, teclado, ratón"]
    IDE["IDE / ACP<br/>VS Code, Zed, JetBrains"]
    WEB["Web / Desktop<br/>dashboard, remote control"]
  end
  subgraph NUCLEO
    SERVER["Servidor local<br/>HTTP + SSE + auth efímera"]
    SESSION["Loop de sesión<br/>streaming, mensajes, tools, compacción"]
    TOOLS["Registry de tools<br/>esquemas, permisos allow/ask/deny"]
    AGENTS["Subagentes<br/>fork, background, teams, mensajería"]
    MEM["Memoria y contexto<br/>FTS5, skills, auto-memory"]
    MCPH["MCP / LSP / ACP<br/>clientes y servidores"]
    STORE["Persistencia<br/>JSONL / SQLite / checkpoints"]
    AUTO["Automatización<br/>cron, triggers, canales"]
  end
  subgraph PLANTA
    PROV["Proveedores<br/>nombres nativos, cuotas, upgrade"]
    MULTI["Multimodal<br/>imagen, voz, vídeo"]
    SEC["Seguridad<br/>sandbox, secretos, SBOM"]
    DIST["Distribución<br/>bins por SO, updater, rollback"]
  end
  CLI --> SERVER
  TUI --> SERVER
  IDE --> SERVER
  WEB --> SERVER
  SERVER --> SESSION
  SESSION --> TOOLS
  SESSION --> AGENTS
  SESSION --> MEM
  SESSION --> MCPH
  SESSION --> STORE
  SESSION --> AUTO
  SESSION --> PROV
  SESSION --> MULTI
  SEC -.-> NUCLEO
  DIST -.-> SUPERFICIES
```

## 2. Diferencias estructurales por competidor

| Competidor | Lo que hace distinto en la estructura | Debilidad estructural |
|---|---|---|
| **OpenCode v2** | Protocol-first: `protocol/openapi.json` (195 ops) → SDK → handlers → TUI/web; servidor local standalone con password efímera; OpenTUI con 27 diálogos y 13 animaciones | TypeScript/Bun + `.so` nativa; Electron/React arriba; Zen/Go como lock-in comercial |
| **DeepSeek Harness** | Cordis: TODO es plugin (modelo, loop, logs, sandbox); PTC runtime donde el modelo escribe un programa con bindings tipados; perfiles Desktop/Web/headless/SDK/ACP | Logs de sesión suben por defecto; lecturas/red sin sandbox; `--patch` con entries inexistentes rompe arranque |
| **Hermes Agent** | Closed learning loop (auto-skills + FTS5 + perfil de usuario); gateway multi-canal; 6 backends de terminal con hibernación serverless; shadow-git checkpoints; `journey` Star Map | Python 3.14 + Node + pnpm + FFmpeg; TUI es subproceso Node; no binario único |
| **ZCode** | Un `zcode` para TUI/Web/CLI; máquina de estados de subagentes muy rigurosa (running/parked/stalled/lost, SendMessage/TaskStop, notificaciones tipadas) | Node 24 + addons nativos + Electron; remote isolation no implementado |
| **Qwen Code** | Agent Arena, Dynamic Workflows escritos por el modelo, Goals con verificador, voz en tiempo real y screen sharing; daemon HTTP+SSE ACP | Daemon sin bearer token por defecto; demasiadas features experimentales |
| **Kimi Code** | Binario único sobre `pi-tui`; vídeo como input de primera clase; `/mcp-config` conversacional; colaboración Tower | Sesgo Moonshot; Git Bash en Windows; marketplace basado en confianza |
| **Cline** | Mismo core en CLI/IDE/SDK/dashboard; `zen` fire-and-forget; schedules con `export/import` YAML; checkpoints por diff | Auto-aprobación por defecto; Node/Tauri/Bun/Next.js |
| **Aider** | Repo map tree-sitter + auto-commit por cambio + loop lint/test; puente copy/paste a cualquier LLM web | REPL simple, sin MCP/subagentes/LSP/sandbox |
| **Codex CLI** | Rust nativo con `ratatui` + `two-face` + `image` (Kitty/iTerm2) + `syntect` + app-server `axum` | Atado a OpenAI; docs cerradas; sin cron/worktrees verificados |
| **Claude Code** | Agent view + supervisor daemon + Remote Control + vim mode + marketplace; transcripciones JSONL | Cerrado, ~100 flags, telemetría y lock-in de suscripción |
| **Devin/Windsurf** | Sandbox OS con filtro de dominios; sharing con secretos redactados; Agent Command Center | Electron, cuenta/servidor obligatoria |
| **Copilot CLI** | Token de conexión separado del token de modelo; LSP config por repo; contenedor headless | Suscripción y premium requests |

## 3. Punto exacto de AflyxCode hoy

```mermaid
flowchart LR
  subgraph HECHO["HECHO y verificado (tests reales)"]
    H1["CLI 17 comandos"]
    H2["Settings por capas + temas JSON"]
    H3["Catálogo Zen/Go + region_supported"]
    H4["Code Mode Rust sandboxed"]
    H5["Creator plugins/skills"]
    H6["Checkpoints shadow-git"]
    H7["Subagentes con estados + persistencia"]
    H8["SSE Last-Event-ID"]
    H9["Chat + cola + rewind + JSONL"]
    H10["Markdown/resaltado"]
    H11["Imágenes inline + chips"]
    H12["PTY persistente + multi-sesiones"]
    H13["Diff vim"]
    H14["Sidebar tipo OpenCode"]
    H15["Install aislado + rollback"]
  end
  subgraph PARCIAL["PARCIAL (no cerrar hasta completar)"]
    P1["Streaming SSE→chat"]
    P2["ACP completo"]
    P3["Contrato API 26/195"]
    P4["Vídeo real (solo primer frame)"]
    P5["Diálogos 13/27"]
    P6["Animaciones 3/13"]
    P7["Auto-skills / curator"]
    P8["Persistencia de familia de sesiones"]
  end
  subgraph FALTA["FALTA"]
    F1["Voz / TTS"]
    F2["LSP"]
    F3["Agent view remoto"]
    F4["Vim mode"]
    F5["Marketplace + QvaPay"]
    F6["Canales Telegram/Slack"]
    F7["Backends remotos"]
  end
  HECHO --> PARCIAL --> FALTA
```

**Medición real**: 119 tests en verde (73 + 39 + 7 de integración), clippy limpio, binario de 7,8 MB. Matriz `MASTER-PARITY.md`: 27 HECHO · 36 PARCIAL · 64 FALTA · 13 clasificadas por modos. La CI más reciente fue **cancelada por cola de runs concurrentes**, no por fallo de código; la última verde fue `eea1d0c`.

## 4. Mapa exacto para alcanzar la calidad de la competencia (sin entregas parciales)

### Nivel 0 — Criterio de "completo" por cada elemento
Un elemento solo se cierra cuando:
1. Mismo comportamiento, comandos, atajos, estados y salida que el rival (salvo el nombre del producto).
2. Implementado en Rust puro en el módulo indicado.
3. Test unitario **+ test de integración que ejecuta el binario** **+ test de render** si tiene UI.
4. Propuesta de mejora escrita en `.team/proposals/<ID>.md`, aprobada por el usuario y aplicada.
5. Code review + auditoría + diseño aprobados.

### Nivel 1 — Cerrar lo PARCIAL (en este orden, sin saltar)

| Orden | Elemento | Rival de referencia | Cierre exacto |
|---|---|---|---|
| 1 | **K1 Streaming** | OpenCode `/api/event` + dsh trajectory | Token a token en el chat con `data:` SSE, indicador de pensamiento y cancelación |
| 2 | **E1 Contrato API** | OpenCode 195 ops | Crecer de 26 rutas a 195 con tests de forma por lote (config/session/pty/mcp/fs/vcs/worktree) |
| 3 | **J Diálogos** | OpenCode 27 diálogos | Implementar los 14 que faltan con el mismo nombre, acción y estado |
| 4 | **I Animaciones** | OpenCode 13 + Hermes journey | fade, shimmer completo, tab-pulse, go-upsell-art, migration overlay, spinner propio |
| 5 | **B15 Vídeo** | Kimi/Qwen | Reproductor de frames en terminal + controles + OCR local |
| 6 | **C20 Auto-skills** | Hermes/Qwen | Creación con consentimiento, automejora, curator y FTS5 |
| 7 | **K13 ACP** | Kimi/OpenCode | stdio + HTTP/SSE con session/new, prompt/cancel y auth |
| 8 | **A5 Sesiones** | Claude/Codex | JSONL por proyecto, resume por ID/nombre/ruta, fork y export |

### Nivel 2 — Completar lo FALTA

| Orden | Elemento | Rival | Cierre exacto |
|---|---|---|---|
| 9 | **B16 Voz** | Claude/Qwen/Aider | Dictado + TTS con proveedor del usuario, sin servicio propio |
| 10 | **C15 LSP** | Qwen/Copilot/Kilo | diagnostics, hover, definition, references, code actions |
| 11 | **E4 Agent view/supervisor** | Claude | attach/logs/stop/respawn + vista de agentes en background |
| 12 | **B5 Vim mode** | Claude | movimientos, text objects, insert/normal, undo |
| 13 | **G8/G9 Marketplace + QvaPay** | Kimi/Cline + modelo propio | trust levels, comisión, links/charge/webhooks y licencia firmada |
| 14 | **F4 Canales** | Hermes/Cline/Qwen | Telegram/Slack/Discord con claim atómico y entrega |
| 15 | **H7 Backends** | Hermes | local/SSH/Docker con hibernación bajo demanda |

### Nivel 3 — Superioridad (solo después de paridad)

1. Cero telemetría + fail-closed verificados por auditoría.
2. Toolchain exclusiva `new|port|reverse|diff|code`.
3. Catálogo neutral y legal desde Cuba (BYOK, upgrade del proveedor).
4. Install atómico con rollback y SHA-256.
5. Binario único multiplataforma de ~10 MB comprimido.

## 5. Cómo usar este mapa

- `MASTER-PARITY.md` = índice de estados.
- `SEQUENTIAL-PLAN.md` = orden de fases.
- `EXECUTION-PROTOCOL.md` = reglas de cada ciclo.
- `STRUCTURE-DIAGRAMS.md` (este archivo) = visión completa y punto exacto.
- Un ciclo nunca termina con "parcial": se cierra, se prueba, se propone mejora, se aprueba y se aplica.
