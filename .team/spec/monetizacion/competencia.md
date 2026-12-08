# Mapa competitivo total: modelos de negocio, estructura y herramientas

> Fecha: 2026-12-08 · Fuentes: búsqueda web + páginas oficiales consultadas. Hermes/Kimi: sitios 403 al automatizar; cifras tomadas de resultados de búsqueda y marcadas como "confirmar".

## Panorama: todos monetizan igual en el fondo

**Core gratuito y abierto → se gana dinero con (a) tokens del proveedor propio, (b) planes de acceso a modelos, (c) Teams/Enterprise, (d) marketplace.** Ninguno cobra por el harness. La guerra está en quién retiene al usuario: el modelo propio, la nube, el ecosistema de plugins o la suscripción.

## Ficha por competidor

| Producto | Dueño | Licencia / estructura | Herramientas clave | Cómo monetiza | Precio referencia |
|---|---|---|---|---|---|
| **DeepSeek Harness** (`dsh`) | DeepSeek | MIT, TypeScript, runtime Cordis, "todo es plugin"; 5 perfiles: Desktop, Web UI `npx`, headless, SDK, ACP | Creator mode (el agente escribe plugins), trajectory view, subagentes (incl. Claude Code/Codex), agent teams, tareas programadas, office, MCP, 35k plugins, marketplace propio | **Harness gratis; dinero por tokens de su API** y marketplace de plugins | V4.1 Flash $0.15/$0.60 por M off-peak, x2 en peak; V4 Pro $0.66/$1.98; 1M contexto |
| **Hermes Agent** | Nous Research | MIT, open source, self-hosted; learning loop que crea skills de la experiencia | Memoria persistente, 200+ modelos, 20 plataformas de mensajería, auto-skills | **Open source → producto Enterprise de gobernanza (Action Fabric)** + ecosistema de modelos | Gratis; empresa a medida (confirmar cifras: $90M funding, 214k stars) |
| **ZCode** | Z.ai (Zhipu) | Apache-2.0, Electron desktop + browser + CLI, mirror en GitHub | Subagentes, plan mode, menú amplio de proveedores, GLM-5.3/Flash | **App gratis; GLM Coding Plan por créditos/semanales + API** | Lite $18/mo, Pro $80, Max $168; trial 5 días 8M tokens/día |
| **Qwen Code** | Alibaba Qwen | Apache-2.0, fork de Gemini CLI v0.8.2, CLI + plugins IDE + desktop + daemon ACP + SDKs + bots IM | Multi-protocol (OpenAI/Anthropic/Gemini/Qwen), worktrees, skills, hooks, sandbox, `/upgrade` al agotar créditos, OpenTUI/Web Shell | **Harness gratis; Coding Plan, Token Plan y ModelStudio**; free tier OAuth terminó 15 abr 2026 | Planes de Alibaba Cloud; API por token |
| **Kimi Code** | Moonshot AI | CLI + extensión VS Code, modelo propio Kimi K3.1 Pro | 1M contexto, créditos de agente, 4 agentes paralelos, API OpenAI-compatible | **Suscripción Kimi (Plus ~$19, Go ¥49) + créditos/API** | API $3/$15 por M; planes con 28x créditos (confirmar) |
| **Claude Code** | Anthropic | Cerrado; CLI/IDE/desktop/SDK | Plugins, hooks, MCP, subagentes, Skills | **Suscripción Claude Pro/Max + API** | $20 / $100–200 / enterprise |
| **Cursor** | Anysphere | Cerrado; IDE propio | Agente integrado, tab, cloud agents | **Plus $8, Pro $, Teams $30+, Enterprise** | $8–200 |
| **OpenCode** | SST | Open source; TUI + servidor | Proveedor-neutral, MCP, sesiones compartidas | **Zen pay-as-you-go, Go $10/$40, Teams $20/miembro** | $10–40 |
| **Cline / Kilo Code** | Cline / Kilo | Open source; extensión IDE | Marketplace de skills/MCP, BYOK | **Pass $9.99, Teams $15, marketplace con ~70% al creador** | $9.99–15 |
| **GitHub Copilot / Codex / Windsurf** | Microsoft / OpenAI / Windsurf | Cerrados o parcialmente abiertos | IDE, CLI, cloud | **Seat + usage** | $10–39/usuario |

## Patrones que debemos copiar (y cómo)

| Patrón rival | Acción en AflyxCode |
|---|---|
| dsh: "todo es plugin" + Creator mode + marketplace | Nuestro `extensions.rs` ya valida skills/plugins: **conectar `tool_registry` al loop** y abrir marketplace propio con 70–75% al creador (QvaPay). |
| dsh: trajectory view (auditoría de cada turno) | Ya tenemos `store::event_journal` y eventos: **exponer `/v1/events` bonito en la CLI/TUI** como "trayectoria". |
| dsh: tareas programadas y agent teams | Ya tenemos `local_automation` + `orchestrator` DAG: **son nuestra ventaja**, pulirlos antes que copiar UI. |
| Hermes: memoria persistente + auto-skills que mejoran con el uso | `memory.rs` valida pero no aprende: **auto-skill desde sesiones** con consentimiento (bajo la constitución). |
| Hermes: canales de mensajería (20) | Añadir adaptadores (Telegram/Discord) vía daemon y worktrees; dejarlo para fase posterior. |
| ZCode: desktop + browser + CLI desde un código | Nosotros ya tenemos CLI + VS Code + Cloudflare + Termux boot: **falta Web UI/TUI moderna** (Fase 2). |
| Qwen: `/upgrade` al agotar créditos y catálogo multi-proveedor | Implementado en spec `settings-tui` M2: nombre real del proveedor + `upgrade_url`, sin cobro interno. |
| Kimi: créditos y agentes paralelos | Nuestro "Power" debe vender **capacidad propia** (workflows/agentes concurrentes), no tokens. |
| Cline/Kilo: marketplace con reparto al creador | Comisión 25–30% plataforma, 70–75% creador; QvaPay como riel. |
| Todos: Enterprise/Teams | Teams $15/asiento con políticas/auditoría/factura única. |

## Ventajas defensivas de AflyxCode (dónde NO compiten)

1. **Rust nativo, un binario, Termux/Android aarch64 sin proot** — la mayoría son Node/Electron o IDEs pesadas; solo Codewhale (Rust+Android) se acerca. Nuestro CI ya lo ejecuta en el teléfono.
2. **Fail-closed por defecto**: auditoría aprobada con 0 `unwrap` en producción, sandbox, HTTPS salvo loopback, secretos redactados. dsh sube logs de sesión por defecto y no confina lecturas/red; ZCode tuvo incidente de snapshots cifrados de repositorios a la nube y no tiene sandbox OS; **nuestra seguridad es argumento de marketing**.
3. **Sin gravedad de proveedor**: catálogo con nombres reales, BYOK, upgrade lo paga el proveedor. Ni revendemos claves ni prometemos modelos propios. Esto es lo que nos mantiene legales desde Cuba.
4. **Monetización en la capa de producto con coste $0 y QvaPay**: los rivales dependen de Stripe/capital; nosotros cobramos licencias propias sin cuenta en EE. UU.
5. **Local-first y offline**: SQLite local, cero telemetría, licencia verificable offline.
6. **Estructura small-core**: 6.115 líneas Rust frente a harnesses TypeScript gigantes; más fácil de auditar y mantener en un teléfono.

## Amenazas que debemos cerrar (orden de prioridad)

1. Marketplace de plugins/skills con creadores (dsh ya tiene 35k plugins) — abre ingresos y retención.
2. Auto-skills / memoria que aprende (Hermes) — feature visible de "agente que crece contigo".
3. TUI moderna + visor de imágenes + voz (dsh/ZCode/Qwen ya lo tienen o lo integran) — Fase 1/2.
4. Trayectoria/observabilidad visual (dsh) — construir sobre `/v1/events`.
5. Desktop/Web UI multi-superficie (ZCode/Qwen) — posterior, con Cloudflare Pages gratis.
6. Canales IM y agentes paralelos (Hermes/Kimi) — posterior.
7. Localización (Qwen tiene árabe/chino/ruso; nosotros español primero) — ventaja regional: español + Cuba.

## Decisión

No intentamos ser proveedor de modelos ni competir en precio de tokens: competimos en **harness seguro, portable y monetizable por el creador**, con el catálogo de todos los proveedores y cobro en la capa de producto. Copiamos los mecanismos de negocio (gratis → Pro/Teams/Marketplace), no las debilidades (vendor lock-in, telemetría, sandbox flojo).
