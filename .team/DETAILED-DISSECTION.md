# Disección detallada de estructuras, funcionamiento y puntos exactos

> Fecha: 2026-12-10. Fuentes: binarios instalados inspeccionados + docs oficiales + código real de AflyxCode.
> **Advertencia metodológica: **registrar una ruta no es implementarla**. El benchmark actual dice 195 rutas registradas pero solo 20 operaciones con comportamiento real; el resto devuelve `501` documentado. Eso NO es paridad y no se presentará como tal.

## 1. Estructura completa de OpenCode v2.4.3 (línea base)

```mermaid
flowchart TB
  subgraph CLI["CLI — cli/src/index.ts"]
    C1["run/serve/api/auth/agent/session/mcp/plugin"]
    C2["models/stats/debug/mini/upgrade/uninstall/reload"]
    C3["machine/pair/acp/worktree/websearch/service"]
    C4["flags: --server --standalone --auto --continue --session --prompt --wizard --cors --stdio"]
  end
  subgraph TUI["TUI — OpenTUI"]
    T1["leader ctrl+x + palette ctrl+p"]
    T2["27 diálogos: model/provider/permission/session/mcp/skill/stash/variant/go-upsell/..."]
    T3["13 animaciones: one-cell-spinner/fade/shimmer/title-shimmer/tab-pulse/go-upsell-art/startup-loading/..."]
    T4["diff vim: j/k gg/G ]/[ n/p b s d v f m ?"]
    T5["@archivo:rango, !shell, /btw, /models, /agents, /undo, /redo, /editor"]
    T6["tabs de sesión + cola de prompts + picker de subagentes + terminal PTY + timeline"]
  end
  subgraph SERVER["Servidor — 195 operaciones"]
    S1["session 44: create/get/list/prompt/message/context/compact/diff/fork/background/inbox/permission"]
    S2["experimental 37: automation/artifacts/mcp/pty/generate/voice/usage/flag/migration"]
    S3["mcp 8 + permission 8 + pty 7 + filesystem 6 + vcs 6 + worktree 4"]
    S4["config/agent/model/provider/plugin/skill/project/location/event/rpc/debug 30"]
    S5["SSE /api/event: Last-Event-ID + heartbeat + bus de eventos"]
    S6["auth Basic efímero + CORS + UI estática"]
  end
  subgraph CORE["Core — effect-ts"]
    K1["session processor: LLM.streamText → tool → permission → hooks → bus"]
    K2["registry de tools con Schema + built-ins + plugins + MCP + skills"]
    K3["subagentes: fork/background/inbox/worktree"]
    K4["LSP + codemode + compaction + auto-memory"]
    K5["AGENTS.md + skills/commands Markdown por capas"]
  end
  subgraph STORE["Persistencia"]
    D1["SQLite WAL: sesiones, mensajes, eventos, permisos, worktrees"]
    D2["contrato OpenAPI → SDK → parity tests"]
  end
  CLI --> SERVER
  TUI --> SERVER
  SERVER --> CORE
  CORE --> STORE
```

### Qué hace único a OpenCode

- **Protocol-first**: el contrato manda; SDK, handlers y parity se generan desde él.
- **Arquitectura cliente delgado/servidor/vistas**: TUI, web y API comparten estado.
- **Ergonomía de teclado** y composición de plugins con capas auditables (`--dump-config`).
- **Debilidades**: TypeScript/Bun + `.so` nativa, Electron/React, Zen/Go como lock-in, pesos 200–281 MB.

## 2. DSH — lo que se diferencia de OpenCode

```mermaid
flowchart LR
  subgraph CORDIS["Cordis — todo es plugin"]
    P1["modelo / loop / logs / sandbox / tools"]
    P2["capas: bundle → perfil → $DSH_HOME → --patch"]
    P3["--dump-config muestra la fuente de cada entrada"]
  end
  subgraph PTC["PTC runtime"]
    R1["el modelo escribe un programa"]
    R2["bindings tipados a herramientas"]
    R3["Node sandbox"]
  end
  subgraph SUP["Superficies"]
    U1["Desktop/Web/headless/SDK/ACP"]
    U2["Creator mode: el agente crea plugins"]
    U3["trajectory view + agent teams + subagentes que invocan Claude/Codex"]
  end
  CORDIS --> PTC --> SUP
  CORDIS -.->|debilidad| X1["logs de sesión upload"]
  CORDIS -.->|debilidad| X2["lecturas/red sin sandbox"]
  CORDIS -.->|debilidad| X3["patch inexistente rompe arranque"]
```

## 3. Hermes — lo que se diferencia de OpenCode y DSH

```mermaid
flowchart TB
  subgraph LEARN["Closed learning loop"]
    L1["auto-skills tras tareas complejas"]
    L2["automejora + curator"]
    L3["memoria FTS5 + perfil de usuario"]
    L4["journey Star Map animado"]
  end
  subgraph GATE["Gateway multi-canal"]
    G1["Telegram/Discord/Slack/WhatsApp/Signal/Email"]
    G2["cola durable sobrevive reinicio"]
    G3["DM pairing + attach por ticket"]
  end
  subgraph BACK["Backends intercambiables"]
    B1["local / Docker / SSH / Modal / Daytona / Vercel"]
    B2["hibernación serverless"]
  end
  subgraph SAFE["Seguridad y estado"]
    V1["shadow-git checkpoints antes de write/patch/terminal"]
    V2["command approval + secrets externos + firewall egress"]
    V3["kanban SQLite con claim atómico"]
  end
  LEARN --> GATE --> BACK --> SAFE
  SAFE -.->|debilidad| W1["Python + Node + pnpm + FFmpeg"]
  SAFE -.->|debilidad| W2["TUI subproceso, no binario único"]
```

## 4. Resto de competidores (lo único que aportan)

```mermaid
graph LR
  Z["ZCode: máquina de estados de subagentes<br/>running/parked/stalled/lost + SendMessage/TaskStop"]
  Q["Qwen: Agent Arena + workflows JS + goals con verificador + voz en vivo"]
  K["Kimi: vídeo como input + /mcp-config conversacional + Tower"]
  C["Cline: mismo core CLI/IDE/SDK + schedules export/import YAML + zen"]
  A["Aider: repo map + auto-commit por cambio + loop lint/test"]
  X["Codex: Rust + two-face + imágenes Kitty/iTerm2 + app-server"]
  CL["Claude: agent view + supervisor + remote control + vim mode"]
  Z --> Q --> K --> C --> A --> X --> CL
```

## 5. AflyxCode — punto exacto (medido)

```mermaid
flowchart TB
  subgraph IMPL["Implementado con comportamiento real — tests verdes"]
    A1["CLI 27 comandos: new/port/reverse/diff/settings/checkpoint/agent/plugins/skills/tui/code/...")
    A2["TUI: chat SSE token a token, thinking, cola, rewind, JSONL, 44 /commands"]
    A3["Sidebar tipo OpenCode: 34 columnas, secciones, estado idle/working/blocked, monitor 2s"]
    A4["Code Mode Rust: intérprete, tools tipados, sandbox, presupuestos"]
    A5["Creator: plugins/skills locales con manifiestos validados"]
    A6["Checkpoints shadow-git: snapshot/rollback/prune + auto antes de shell"]
    A7["Subagentes: estados + persistencia SQLite + notificaciones + backoff"]
    A8["Imágenes inline + PTY persistente + diff vim + terminal táctil/responsive"]
    A9["Settings por capas + catálogo Zen/Go + region_supported + upgrade"]
    A10["Install aislado: current + SHA + rollback"]
  end
  subgraph REG["Registrado pero NO implementado — 501 honesto"]
    B1["175 de 195 operaciones del contrato OpenCode"]
  end
  subgraph FALTAN["No existe aún"]
    C1["voz/TTS, vídeo real reproductor, LSP, ACP completo"]
    C2["195 diálogos/13 animaciones completos, vim mode, agent view remoto"]
    C3["cron con timezone, export/import YAML, canales, marketplace/QvaPay"]
  end
  IMPL --> REG --> FALTAN
```

### Métricas reales

- **133 tests**: 73 CLI + 52 daemon + 7 integración + 1 benchmark.
- Benchmark: **20/195 operaciones con comportamiento real**, 175 pendientes.
- Binario: 7,8 MB (CLI) + 25 MB (daemon), ~10 MB comprimido.
- CI: última verde registrada; las cancelaciones recientes fueron por cola de runs, no por código.

## 6. Automatización local real (disección)

### Nuestra implementación real (`local_automation.rs`, `automation.rs`)

| Elemento | Comportamiento real | Límite actual |
|---|---|---|
| Triggers | `Manual`, `Startup`, `Interval{every_seconds}`, `FileChanged{path,poll_seconds}` | Sin cron con timezone ni triggers por evento de herramienta |
| Validación | intervalo 5 s..1 año; `file_changed` poll 10..3600 s; fingerprint contenido+metadata; archivo ≤1 MiB | Sin watchers del SO (usa polling acotado) |
| Acciones | `Process`, `WriteFile`, `CopyFile`, `TermuxApi`, `Delay` | Sin `agent`/`shell` como acción nativa de alto nivel |
| Sandbox | allowlist exacta, argv-only, `env_clear`, cwd dentro del workspace, `process_group(0)`, kill de grupo, salida acotada, timeout por acción y global | Sin sandbox de OS (landlock/seccomp) |
| Persistencia | `store` guarda workflow, runs y eventos; `finish_run` con guard | Sin export/import YAML (Cline) |
| Aprobación | booleano `approved`, fail-closed en permisos | Sin aprobación interactiva por tool-call en TUI |

### Objetivo de paridad (Hermes/ZCode/Cline/Qwen/OpenCode)

```mermaid
flowchart LR
  T["Trigger"] --> V["Validación estricta"]
  V --> A["Acción"]
  A --> S["Sandbox + allowlist"]
  S --> P["Permiso ask/deny/allow"]
  P --> E["Evento SSE"]
  E --> D["Persistencia SQLite/JSONL"]
  D --> R["Replay/checkpoint"]
  T2["cron timezone"] --> T
  T3["file watcher"] --> T
  T4["webhook/channel"] --> T
  X["export/import YAML"] --> D
```

**Para completar**: cron con timezone, `export/import`, triggers por evento y webhook, aprobación interactiva en TUI, y action `agent`/prompt.

## 7. Vídeo, voz e imágenes — disección y punto exacto

```mermaid
flowchart TB
  subgraph IMG["Imágenes"]
    I1["Nuestro: Kitty/iTerm2/Sixel + halfblocks, /image, chips, OCR opcional"]
    I2["Codex: two-face + image"]
    I3["Claude: Ctrl+V chip"]
    I4["Falta: preview dentro del diff y galería lateral con miniaturas"]
  end
  subgraph VOICE["Voz"]
    V1["Nuestro: NO EXISTE"]
    V2["Claude/Qwen/Aider: dictado + TTS/ASR"]
    V3["Falta: feature flag voice + proveedor del usuario + sin servicio propio"]
  end
  subgraph VIDEO["Vídeo"]
    D1["Nuestro: solo primer fotograma vía ffmpeg + OCR opcional"]
    D2["Kimi/Qwen: vídeo como input y speech-to-speech con pantalla"]
    D3["Falta: reproductor de frames, controles, transcripción, límites"]
  end
```

## 8. Mapa exacto de cierre (sin parciales)

| Orden | Bloque | Debe incluir | Cierre objetivo |
|---|---|---|---|
| 1 | API 195 | Los 175 operationId reales con datos locales/cloud claramente diferenciados | Benchmark ≥195/195 con 0 `501` sin justificación |
| 2 | Automatización | cron timezone, export/import YAML, triggers webhook/evento, aprobación TUI, action `agent` | Tests de trigger→acción→persistencia→rollback |
| 3 | Vídeo | reproductor de frames, controles, OCR/ASR, límites de tamaño | Test de render de frames y detección de formato |
| 4 | Voz | dictado + TTS por proveedor del usuario, feature flag | Test de captura simulada y de respuesta hablada |
| 5 | LSP | diagnostics/hover/definition/references/code actions | Tests contra un repo real |
| 6 | ACP | stdio + HTTP/SSE con session/new/prompt/cancel | Test de cliente ACP real |
| 7 | UI avanzada | 27 diálogos, 13 animaciones, vim mode, agent view remoto | Tests de render exactos por diálogo y animación |
| 8 | Marketplace | trust levels + QvaPay + licencia firmada | Test de compra/ licencia offline |
| 9 | Canales | Telegram/Slack/Discord + claim atómico | Test de idempotencia y entrega |

## 9. Regla de oro para no dejar nada suelto

Cada entrada del mapa se cierra solo si:
1. Existe código real en el módulo indicado.
2. Tiene test unitario, de integración y de render cuando aplica.
3. `MASTER-PARITY.md` pasa a `HECHO`.
4. Se escribe propuesta de mejora, se aprueba y se aplica.
5. Compuertas: debugger + security + diseñador.
