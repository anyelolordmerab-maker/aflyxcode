# Índice de documentos de inteligencia competitiva y producto

> Índice vivo · Fecha 2026-12-12 · La cifra autoritativa de capacidades está en `MASTER-PARITY.md`.

## 1. Fuente de verdad del estado

| Documento | Para qué sirve |
|---|---|
| `.team/MASTER-PARITY.md` | **Matriz maestra**: 183 capacidades (A–M) de 11 competidores, estado (HECHO/PARCIAL/FALTA), módulo destino y prioridad. Incluye 27 diálogos, 13 animaciones, 13 modos, 30 extensiones propias y 13 objetivos de IDE/ecosistema global. |
| `.team/IMPLEMENTATION-MAP.md` | Mapa de implementación riguroso: orden obligatorio, criterios de cierre por superficie y reglas de copia literal antes de mejorar. |
| `.team/CLI-DIFF.md` | Diff de CLI vs el `--help` real del rival instalado (18 subcomandos). |
| `.team/SEQUENTIAL-PLAN.md` | **Ruta secuencial**: OpenCode → DSH → Hermes → resto → explotar debilidades. |
| `.team/EXECUTION-PROTOCOL.md` | **Protocolo de ejecución por capacidad**, con compuertas y aprobación del usuario. |
| `.team/constitution.md` | Principios innegociables (BYOK, nombres nativos, fail-closed, Rust, SDD). |
| `.team/honest-gap-assessment.md` | Evaluación honesta y severidad de gaps (P0/P1/P2). |
| `.team/spec/skill-capability-layer.md` | SCL: la skill como capa funcional declarativa con sandbox, trust y auditoría. |
| `.team/spec/prompt-commands-and-mentions.md` | Spec exacta de / y @: 48 órdenes, popup, rangos, agentes/skills y fases de cierre. |
| `.team/DEPENDENCY-MAP.md` | Dependencias de terceros del rival y su equivalente Rust real en nuestro código. |
| `.team/TUI-CLI-FULL-AUDIT.md` | Auditoría TUI/CLI: superficies, brechas y decisiones de plataforma. |
| `.team/TUI-CLI-REMAINING-GAP-MAP.md` | Mapa ordenado (orden del registro del rival) de las 250 acciones: 250/250 con nombre y cableadas, 0 sin cablear; pendiente de verificación exacta por familia. |
| `.team/TUI-CLI-FULL-INVENTORY.md` | Inventario exhaustivo desde el binario: ayudas literales, 250 keybinds, slash, diálogos, eventos, env vars y terceros. |
| `.team/GAP-ANALYSIS.md` | Brechas agrupadas por prioridad y plan de olas. |
| `.team/INTERACTIVE-PHASES-PLAN.md` | Fases interactivas de la TUI, atajos rival vs AflyxCode y tests. |
| `.team/COMPETITOR-MATRIX.md` | Dossier elemento a elemento de cada competidor con fuente exacta. |
| `.team/spec/monetizacion-y-propuesta-de-valor.md` | Qué vender, cómo cobrar y por qué hoy no debe cobrarse todavía. |
| `.opencode/skills/aflyxcode-parity/SKILL.md` | Skill del proyecto que gobierna el protocolo de paridad y ejecución. |

## 2. Investigación real de los rivales

| Documento | Contenido |
|---|---|
| `.team/opencode-v2-map.md` | Mapa integral de OpenCode v2.4.3 (packages, config, tools, TUI, servidor, ACP, plugins). |
| `.team/research-installed-real.md` | **Comandos ejecutados** en los binarios instalados: OpenCode 2.4.3, DSH y Hermes. Incluye keybinds reales, 27 diálogos, 13 animaciones, modos y peculiaridades. |
| `.team/research-competitors-web.md` | 10 competidores: motor, CLI/TUI, herramientas, servidor, debilidades y 25 ideas priorizadas. |
| `.team/competitor-tui-cli.md` | Fortalezas / único / debilidad de cada CLI/TUI con fuentes. |
| `.team/explore-map.md` | Mapa interno de AflyxCode (módulos, líneas, tests y riesgos). |

## 3. Diseño y specs de producto

| Documento | Contenido |
|---|---|
| `.team/spec/settings-tui/{spec,plan,tasks}.md` | Settings por capas, temas JSON, keybinds, catálogo de proveedores. |
| `.team/spec/ui-superior/{spec,plan}.md` | Interfaz superior en Ratatui, multimedia y superficies. |
| `.team/spec/product-superior/spec.md` | Síntesis competitiva y criterios de superioridad. |
| `.team/spec/monetizacion/{spec,playbook,qvapay,competencia}.md` | 5 capas de ingresos, cobro QvaPay y panorama de mercado. |

## 4. Compuertas e informes técnicos

| Documento | Contenido |
|---|---|
| `.team/code-review.md` | Revisión inicial: hallazgos altos/medios corregidos. |
| `.team/security-audit.md` | Auditoría inicial: P1 Cloudflare, P2 proveedores/dependencias, corregidos. |
| `.team/design-diff.md` | Validación visual del visor de diffs (APROBADO). |
| `.team/review-competitive.md`, `.team/security-competitive.md` | Compuertas de la plataforma competitiva (si están presentes). |
| `.team/features-core.md` | APIs de `new`/`port`/`reverse` y registro CLI. |
| `.team/diffview.md` | APIs del visor de diffs. |
| `.team/fixes-edge.md` | Correcciones del gateway Cloudflare y boot de Termux. |
| `.team/ci-release.md`, `.team/release-termux.md` | CI multiplataforma y paso manual de Colab. |
| `.team/skills-check.md` | Verificación única de skills del equipo. |

## 5. Raíz del repo

`README.md`, `API.md`, `DECISIONS.md`, `SECURITY.md`, `aflyxcode-harness-v4.md` (documento maestro importado) y `docs/TERMUX-INSTALL.md`.

## Cómo usar este índice

0. Para el protocolo completo: `.opencode/skills/aflyxcode-parity/SKILL.md`.
1. Para decidir **qué falta**: `MASTER-PARITY.md`.
2. Para decidir **en qué orden**: `SEQUENTIAL-PLAN.md`.
3. Para ejecutar **una capacidad**: `EXECUTION-PROTOCOL.md`.
4. Para entender **cómo lo hace el rival**: `research-installed-real.md` y `competitor-tui-cli.md`.
