# AflyxCode — Investigación competitiva

> Documento vivo. Revisión inicial de fuentes: 2026-12-27.  
> No es un ranking definitivo ni una declaración de superioridad.

## 1. Propósito

Cada subsistema de AflyxCode debe compararse con productos relevantes antes de fijar su diseño. La investigación debe identificar competidores, versiones, capacidades, arquitectura, permisos, costes, límites y estado de mantenimiento. El resultado orienta qué emular, adaptar, mejorar, investigar o evitar.

No inferir capacidades por marketing ni por ausencia de documentación. Diferenciar función documentada, función observada y función aún no verificada.

## 2. Universo inicial de comparación

La lista es dinámica. Los productos se agrupan por tipo y no todos son competidores directos en todas las dimensiones.

| Producto/proyecto | Tipo | Áreas que deben investigarse |
|---|---|---|
| OpenCode | Harness local y ecosistema de proveedores | Paridad funcional, API, CLI/TUI, agentes, plugins, proveedores, MCP, sesiones. Es también la base funcional del vendor, por lo que requiere comparación de compatibilidad separada. |
| Claude Code | Agente de programación CLI/IDE y servicios asociados | Planificación, subagentes, hooks, skills, permisos, sandbox, MCP, tareas y flujos Git. |
| OpenAI Codex | Agente de programación CLI/IDE/desktop/cloud | Ejecución de tareas, paralelismo, revisión, worktrees, herramientas, plugins y controles. |
| Cursor | Editor con agentes | Comprensión de repositorio, edición, planificación, reglas, modelos, herramientas y UX. |
| Windsurf / productos sucesores | Editor y agentes de programación | Flujos de edición, agentes, contexto, herramientas y continuidad del producto. Confirmar marca y estado actual en cada revisión. |
| Cline | Agente extensible de programación | Plan/Act, CLI/SDK, MCP, proveedores, plugins, permisos y ejecución. |
| Kilo Code | Agente y ecosistema extensible | Modos, proveedores, marketplace, CLI, MCP/ACP, reglas y extensiones. |
| Aider | Pair-programming CLI | Mapas de repositorio, edición, Git, modos Architect/Code, coste y mantenimiento. |
| Gemini CLI / Antigravity CLI | Agentes de desarrollo de Google | CLI, extensiones, skills, subagentes, MCP, herramientas y transición de producto/canales. |
| Hermes Agent | Agente general y ecosistema de skills | Memoria persistente, skills, herramientas, plugins, automatización y ejecución. |
| DeepSeek Harness / DSH | Harness de agentes | Arquitectura extensible, tools/plugins, UI y ejecución. Verificar repositorio y versión canónicos antes de comparaciones de detalle. |
| Goose | Agente extensible local/desktop/CLI | Extensiones MCP, ACP, proveedores, recetas, políticas y ejecución local. |
| OpenHands / Agent Canvas | Plataforma de agentes de software | Entornos de ejecución, agentes, colaboración, integración y despliegue. |
| GitHub Copilot (CLI/agent) | Agente integrado en el ecosistema GitHub | PR, revisión, automatización, permisos, workflows y ecosistema. |
| Amp | Agente de programación | CLI, agentes paralelos, skills, MCP, herramientas y modelo de ejecución. |
| JetBrains Junie | Agente integrado en IDE | Flujos de ingeniería, contexto, herramientas, revisión y UX. |
| AWS Kiro | IDE/agente de desarrollo | Specs, hooks, steering, agentes y controles. |

**Comparadores históricos o de estado por confirmar:** Roo Code y otras ramas/forks. No se deben tratar automáticamente como competidores activos; registrar estado de mantenimiento, archivo, continuidad y sucesores con fuentes actuales.

## 3. Matriz de dimensiones

Cada competidor se evalúa por separado en las siguientes dimensiones:

1. Arquitectura y despliegue: local, cloud, híbrido, offline.
2. Modelos y proveedores: selección, adaptadores, credenciales, fallback, multimodalidad.
3. Runtime de agentes: bucle, planning, tool calls, subagentes, paralelismo y cancelación.
4. Herramientas: shell, filesystem, browser, Git, MCP, ACP, LSP, APIs.
5. Seguridad: permisos, sandbox, aislamiento, autenticación, secretos y auditoría.
6. Memoria y contexto: instrucciones, skills, recuperación, persistencia y temporalidad.
7. Proyecto/código: indexación, AST, símbolos, edición, refactorización y revisión.
8. Terminal/procesos: PTY, supervisión, timeouts, grupos y recuperación.
9. Git/workflows: worktrees, commits, PR, checkpoints y automatización.
10. Extensibilidad: plugins, SDK, marketplace, hooks, lifecycle y compatibilidad.
11. UX: CLI, TUI, IDE, desktop, web, accesibilidad y móvil.
12. Rendimiento: latencia, throughput, RAM, CPU, GPU, batería, tokens y coste.
13. Plataformas: Linux x86_64, Android/Bionic, macOS, Windows y entornos remotos.
14. Multimedia: imagen, audio, vídeo, streaming y creación.
15. Gobernanza: licencias, procedencia, privacidad, retención y soporte.

## 4. Política para emular, adaptar, mejorar o evitar

| Decisión | Cuándo se usa |
|---|---|
| Emular | La función resuelve un problema relevante y su diseño es seguro, portable y probado. |
| Adaptar | La idea es valiosa, pero debe cambiar para encajar con Rust, local-first, Bionic o el modelo de permisos. |
| Mejorar | Hay una debilidad verificable que AflyxCode puede resolver con una ventaja medible. |
| Investigar más | La evidencia es insuficiente, contradictoria o la versión/estado no está claro. |
| Evitar | La función crea riesgo, lock-in, coste, complejidad o dependencia que no compensa su valor. |

Cada decisión debe tener evidencia, trade-offs, coste de mantenimiento y criterio de aceptación. No copiar una función solo porque un producto conocido la ofrece.

## 5. Fuentes iniciales

Priorizar documentación oficial, repositorios originales, changelogs, contratos/API y pruebas reproducibles. Directorios y comparativas comunitarias sirven para descubrir candidatos, no para cerrar conclusiones.

- OpenCode: https://opencode.ai/ y https://github.com/anomalyco/opencode
- Claude Code: https://code.claude.com/docs/
- Codex: https://chatgpt.com/codex/ y https://github.com/openai/codex
- Cursor: https://cursor.com/
- Windsurf: https://windsurf.com/
- Cline: https://cline.bot/ y https://github.com/cline/cline
- Kilo Code: https://kilocode.ai/ y https://github.com/Kilo-Org/kilocode
- Aider: https://aider.chat/ y https://github.com/Aider-AI/aider
- Gemini CLI: https://github.com/google-gemini/gemini-cli
- Antigravity: https://antigravity.google/
- Hermes Agent: https://github.com/NousResearch/hermes-agent
- Goose: https://github.com/block/goose
- OpenHands: https://github.com/All-Hands-AI/OpenHands
- GitHub Copilot: https://docs.github.com/en/copilot
- Amp: https://ampcode.com/
- Junie: https://www.jetbrains.com/junie/
- Kiro: https://kiro.dev/

El proyecto DeepSeek Harness/DSH debe registrarse con el repositorio canónico y versión exacta antes de usarlo como referencia técnica; no inventar una URL ni asumir estabilidad.

## 6. Plantilla de ficha competitiva

Para cada subsistema, crear una ficha con:

- ID y subsistema AflyxCode.
- Producto, versión/commit y fecha.
- Fuente primaria y fecha de consulta.
- Comportamiento documentado y comportamiento probado.
- Arquitectura y dependencias.
- Permisos, aislamiento y límites.
- Privacidad, retención y tratamiento de secretos.
- Recursos, latencia, coste y rendimiento.
- Compatibilidad Linux/Android/Bionic.
- Ventajas y debilidades.
- Decisión: emular/adaptar/mejorar/investigar/evitar.
- Justificación y trade-offs.
- Criterios de aceptación AflyxCode.
- Estado y responsable de revisión.

## 7. Benchmarks

Los benchmarks deben publicar hardware, SO, versiones, modelos, prompts/tareas, parámetros, herramientas habilitadas, red, presupuesto, repeticiones y metodología estadística. Comparar por dimensión, no con una puntuación agregada opaca. Incluir tasa de éxito, calidad del diff, regresiones, latencia, coste, RAM/CPU/GPU, tokens y fallos de seguridad.

No afirmar que AflyxCode es "el mejor" hasta disponer de resultados repetibles y comparables. Los resultados negativos y limitaciones también se publican.

## 8. Comercialización

El análisis de mercado puede informar el apartado comercial, pero el modelo de negocio sigue **abierto y pendiente de especificación**. No inferir precios, planes, licencias ni componentes vendibles a partir de la lista de competidores.
