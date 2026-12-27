# AflyxCode — Especificación maestra del producto

> Estado: especificación funcional aprobada; auditoría de implementación y aceptación todavía en curso.  
> Revisión inicial: 2026-12-27.  
> Rama de trabajo: `work/master-specification-2026-12-27`.  
> Base: `integration3`, commit `49df9c3ffb1da3779f35036d6b69eba9cc43a226`.

## 1. Propósito e identidad

AflyxCode es un producto propio: un harness de agentes de programación y entorno de desarrollo nativo, local-first, seguro, extensible y multimodal. Se construye sobre la base funcional Rust del vendor existente y migra/integrará desarrollos propios anteriores. No es una distribución oficial ni un producto de OpenCode.

La marca del producto, sus binarios, CLI, TUI, documentación, instaladores, experiencia e identidad visual serán **AflyxCode**. Los nombres de terceros se conservarán solo cuando identifiquen correctamente un proveedor, servicio, protocolo, extensión o componente externo. Ejemplos: OpenCode Zen y OpenCode Go deben seguir identificándose como servicios de OpenCode. Las atribuciones y avisos legales de procedencia nunca se borrarán para simular autoría propia.

El objetivo estratégico es llegar a ser el mejor producto de su categoría. Es un objetivo aspiracional, no una afirmación de superioridad ya demostrada. Cualquier afirmación comparativa requiere benchmarks reproducibles, condiciones equivalentes y evidencias.

## 2. Principios no negociables

1. **Preservar y extender:** conservar capacidades, contratos y comportamientos originales del vendor dentro del alcance de compatibilidad; extender donde exista una ventaja justificada.
2. **Trazabilidad:** cada componente debe tener procedencia, versión, licencia, modificaciones, consumidores, dependencias y estado de integración identificables.
3. **No borrar por parecido:** módulos con nombres o responsabilidades similares no se consideran duplicados hasta comparar origen, uso, comportamiento y dependencias.
4. **Rust nativo primero:** núcleo y runtime en Rust; extensiones especializadas mediante interfaces versionadas.
5. **Local-first y offline:** el producto debe funcionar localmente sin cloud obligatorio; inferencia remota es opcional y siempre sujeta a permisos.
6. **Seguridad por diseño:** Zero Trust, mínimo privilegio, autorización explícita, aislamiento verificado y auditoría.
7. **Autonomía controlada:** agentes no pueden concederse permisos, saltarse límites ni certificar su propio trabajo sin evidencias independientes.
8. **Calidad demostrable:** implementación, integración, compilación, prueba y verificación son estados distintos.
9. **Compatibilidad real:** Android significa Android/Bionic nativo en Termux, no proot/glibc como sustituto.
10. **Investigación competitiva:** cada subsistema se compara con competidores relevantes antes de cerrar su diseño.
11. **Marca propia:** el producto se presenta como AflyxCode; no se hace pasar por un producto oficial de terceros.
12. **Comercialización abierta:** no se fija todavía modelo de negocio, precio, planes, licencia comercial ni qué partes se venderían.

## 3. Plataformas y distribución objetivo

### Plataformas iniciales

- Linux x86_64.
- Android ARM64 con Bionic, ejecutado nativamente en Termux.

Otros sistemas y arquitecturas quedan para fases futuras. No introducir dependencias obligatorias de Node, Bun, proot, Docker o servicios remotos en el runtime inicial.

### Forma de distribución objetivo

Un único ejecutable Rust que integre el runtime esencial, servidor local, CLI y TUI. La arquitectura interna seguirá modular. La Web UI, cuando corresponda, será secundaria y no condicionará el producto inicial.

**Estado observado en la base de trabajo:** el manifiesto raíz declara actualmente dos binarios (`aflyx` y `aflyxd`). La transición al objetivo de un único binario es un requisito pendiente de diseño e implementación, no una capacidad ya acreditada.

## 4. Arquitectura de referencia

- Núcleo Rust: identidad, configuración, políticas, permisos, recursos, ciclo de vida, estado y auditoría.
- Runtime de agentes: planificación, DAG de tareas, ejecución, delegación, revisión independiente y recuperación acotada.
- Adaptadores de modelos: API común más adaptadores nativos para capacidades específicas.
- Herramientas y extensiones: núcleo protegido y plugins con contratos versionados.
- Proyecto/código: indexación incremental, AST, símbolos, dependencias, edición estructurada y textual.
- Terminal/procesos: PTY, supervisión, límites, señales, cancelación y recuperación.
- Persistencia: SQLite y sistema de archivos, transacciones, migraciones y copias verificables.
- Interfaces: CLI/TUI integradas; servidor local y API compartida; Web UI e integraciones IDE secundarias.
- Memoria/conocimiento: capas segmentadas, recuperación progresiva y almacenamiento local.
- Seguridad: políticas Zero Trust, vault, sandbox adaptativo y auditoría.
- Multimedia: subsistemas especializados para imagen, audio, vídeo, streaming y creación 2D/3D.
- Integración de terceros: MCP, ACP, LSP, OpenAPI/HTTP y SDKs.
- Observabilidad: logs forenses protegidos, tracing y métricas detalladas sin telemetría por defecto.

Los límites entre crates y servicios se determinarán mediante inventario de dependencias y consumidores. No se presupone que el reparto actual de crates sea definitivo.

## 5. Registro consolidado de decisiones (1–50)

Este registro resume las decisiones aprobadas por el propietario del producto. Los detalles normativos completos se mantienen en el historial de decisiones de proyecto.

| N.º | Dominio | Decisión aprobada |
|---:|---|---|
| 1 | Identidad y despliegue | Producto local y nativo; Linux y Android/Termux inicialmente; sin cloud obligatorio. |
| 2 | Targets | Linux x86_64 y Android ARM64/Bionic nativo. |
| 3 | Motor de agentes | Orquestación híbrida adaptativa; especialistas y paralelismo solo cuando aporten valor; revisión independiente y autorización humana. |
| 4 | Proveedores | API común + adaptadores nativos; proveedores múltiples; OpenCode/Zen/Go permanecen identificados y facturados como servicios externos propios. |
| 5 | Herramientas y ejecución | Ejecución adaptativa, permisos granulares, aislamiento según capacidades reales; detenerse si se exige aislamiento no disponible. |
| 6 | Memoria | Multinivel, local, aprendizaje con revisión, privacidad estricta, recuperación progresiva, skills, Git, compresión, presupuesto, background y temporalidad. |
| 7 | Tools/Skills/Plugins | Núcleo nativo y extensiones independientes; todo lo razonablemente extensible puede ser plugin; núcleo conserva autoridad. |
| 8 | Interfaces | CLI, TUI, Web UI local, API e IDE con runtime común; estado visible de recursos, sesiones y costes. |
| 9 | Workflows | Motor local visual/programable, adaptativo, persistente, con checkpoints, compensaciones y rollback cuando sea posible. |
| 10 | Conocimiento | Documentos + SQLite + índices semánticos; embeddings locales prioritarios; operación offline. |
| 11 | Comprensión/edición | Texto + AST + símbolos + LSP + índices; edición estructurada y textual; alcance de proyecto completo. |
| 12 | Terminal/procesos | PTY + procesos + sesiones; terminales concurrentes; supervisión y limpieza; limitaciones Android explícitas. |
| 13 | Seguridad | Zero Trust, permisos mínimos, vault cifrado, autorización por riesgo, auditoría y aislamiento verificado. |
| 14 | Inferencia | Local/remota; selección manual como autoridad; fallback controlado; privacidad estricta y gestión adaptativa de recursos. |
| 15 | Experiencia de desarrollo | Editor híbrido, paneles adaptativos, agentes integrados, DAP, Git avanzado e interfaz rica; Termux adaptativo. |
| 16 | Distribución | Instalador y paquetes híbridos; canal stable; actualizaciones controladas, firmadas y offline; rollback acotado. |
| 17 | Observabilidad | Logging forense, tracing completo, métricas detalladas, telemetría desactivada, exportación manual y retención configurable. |
| 18 | Calidad | Property-based, fuzzing, integración avanzada, E2E adversarial y seguridad continua; Linux y Android; aceptación basada en evidencia. |
| 19 | Compatibilidad OpenCode | Contratos y experiencia compatibles donde corresponda; CLI/TUI/ecosistema extendidos; migración transparente y upstream revisado. |
| 20 | Licencias/procedencia | Auditoría previa, avisos obligatorios, SBOM, identidad independiente, contribuciones trazables y protección legal compatible con licencias heredadas. |
| 21 | SDK/extensibilidad | Plugins Rust/WASM/scripting/protocolos; SDKs múltiples; contratos versionados; creación asistida con revisión. |
| 22 | Identidad visual | Marca futurista propia, temas y accesibilidad avanzados; un binario Rust integra server/CLI/TUI; Web UI secundaria. |
| 23 | Servidor integrado | Ciclo de vida integrado y modo independiente; transportes locales/remotos controlados; acceso remoto deshabilitado por defecto. |
| 24 | Agentes/autonomía | Orquestación adaptativa, autonomía controlada, paralelismo útil, revisión independiente y recuperación limitada. |
| 25 | Planificación | Planificador híbrido, descomposición recursiva, DAG/eventos, scheduling optimizado, estado event-sourced y finalización con evidencia. |
| 26 | Herramientas | Catálogo extensible, permisos granulares, aislamiento adaptativo, recuperación y auditoría forense. |
| 27 | Archivos/proyecto | Índice incremental, detección híbrida de cambios, edición transaccional, búsqueda avanzada y protección contra sobrescrituras. |
| 28 | Git | Capa Rust + Git nativo, worktrees, historial trazable, recuperación avanzada y operaciones remotas protegidas. |
| 29 | Memoria/conocimiento | Recuperación híbrida, aprendizaje supervisado, memoria segmentada entre agentes, temporalidad y privacidad estricta. |
| 30 | Modelos | Catálogo dinámico, selección manual con recomendaciones, inferencia híbrida, multimodalidad y vault local. |
| 31 | Plugins/SDK | Todo componente extensible puede ser plugin cuando sea razonable; SDK multi, aislamiento, marketplace y versiones. |
| 32 | Editor de plugins | Editor visual + código, Rust/WASM/scripting, pruebas aisladas, depuración y revisión de permisos. |
| 33 | Marketplace | Catálogo híbrido, firmas, procedencia, licencias, niveles de confianza, revisión y rollback controlado. |
| 34 | Automatización | Workflows visuales/programables, triggers completos, coordinación unificada y recuperación por checkpoints. |
| 35 | Indexación/búsqueda | Texto, AST, símbolos, semántica, dependencias e historial; grafo y evidencias trazables. |
| 36 | Refactorización | Edición híbrida, análisis de impacto, transformaciones seguras, diffs revisables y rollback. |
| 37 | Verificación | Análisis estático/dinámico, SMT/SAT y contratos; concurrencia, seguridad y resultados con incertidumbre explícita. |
| 38 | Build/ejecución | Orquestador híbrido de toolchains; adaptadores; ejecución y optimización adaptativas; native-first. |
| 39 | Rendimiento | Profiling completo, benchmarks reproducibles, optimización controlada y análisis estadístico. |
| 40 | UI/UX | CLI/TUI principales, editor integrado, navegación avanzada, accesibilidad y adaptación Termux. |
| 41 | Sesiones/proyectos | Multisesión, aislamiento estricto, persistencia durable, colaboración controlada y recuperación. |
| 42 | Red/conectividad | Local/remota, HTTP(S)/WebSocket/sockets Unix adaptativos, remoto controlado, Zero Trust y resiliencia. |
| 43 | Datos/almacenamiento | SQLite principal, filesystem, cifrado sensible, transacciones fuertes, backups versionados y migraciones recuperables. |
| 44 | Configuración | Capas global/proyecto/sesión/agente, perfiles adaptativos, sobrescrituras controladas y validación estricta. |
| 45 | Integración del vendor | Preservar y extender; compatibilidad funcional completa con el alcance 2.4.3; procedencia y aceptación con evidencias. |
| 46 | Documentación | Completa, Markdown + ayuda integrada + sitio local, contextual, multilingüe y reflejo del estado real. |
| 47 | UI extensible/multimodal | API visual propia, componentes composables, sandbox, contratos versionados e imagen/audio/vídeo. |
| 48 | Motor multimedia | Núcleo Rust + bibliotecas especializadas; formatos amplios, procesamiento nativo, captura con permisos, aceleración adaptativa y creación 2D/3D. |
| 49 | Integración/implementación | Fases grandes; baseline vendor inmutable e identificable; integración incremental; cambios aislados; autorización por riesgo; releases verificadas. |
| 50 | Cierre/plan maestro | Plan maestro único + matrices auxiliares; investigación competitiva por subsistema; emular/adaptar/mejorar/evitar con evidencia; comercialización abierta. |

## 6. Reglas de integración del vendor

- Preservar una referencia identificable e inmutable de la línea base.
- Integrar cambios en una rama de trabajo y mediante PR revisables.
- Mantener un mapa de origen → destino → consumidores → dependencias → diferencias → evidencia.
- Reutilizar componentes del vendor cuando sean adecuados; mejorar o sustituir solo con justificación técnica y pruebas de no regresión.
- Compatibilidad completa con OpenCode 2.4.3 es un objetivo de aceptación: el estado actual debe medirse contra contratos y comportamiento de referencia, no inferirse por el número de versión del paquete.
- Las funcionalidades experimentales se registran separadamente y se evalúan dentro del alcance acordado.
- No atribuir al vendor código propio, ni atribuirse código de terceros.

## 7. Seguridad y privacidad

- Identidad, autenticación, autorización granular y auditoría.
- Ningún agente o plugin eleva privilegios.
- Secretos en vault cifrado; nunca en memoria normal ni logs.
- Red externa controlada; sin envío privado sin autorización explícita.
- Aislamiento adaptado a capacidades verificadas del kernel y la plataforma.
- Si aislamiento estricto solicitado no está disponible, detener la operación.
- Operaciones sensibles requieren aprobación ligada al alcance exacto.
- Retención y eliminación verificables, incluyendo WAL, snapshots y backups cuando aplique.
- Logs protegidos, redacción de secretos y separación de auditoría de seguridad y telemetría.
- No habilitar acceso público por defecto.

## 8. Proveedores y servicios externos

La selección manual del modelo es autoridad del usuario. Las recomendaciones del sistema no cambian silenciosamente el modelo seleccionado. Un fallback requiere autorización cuando cambie coste, privacidad o capacidad.

Se deben conservar adaptadores independientes para OpenAI/Codex, Anthropic/Claude, Google/Gemini, DeepSeek, OpenRouter, Ollama, llama.cpp, Mistral, Groq y APIs compatibles, además de proveedores añadidos mediante plugins.

OpenCode, OpenCode Zen y OpenCode Go se mantienen como proveedores/servicios externos diferenciados cuando corresponda. Sus credenciales, cuotas, facturación y mensajes no se mezclan con otros proveedores.

## 9. Extensibilidad y multimedia

Las extensiones pueden implementar herramientas, agentes, proveedores, skills, workflows, automatizaciones, protocolos, integraciones y componentes de interfaz cuando la frontera sea segura y estable. El núcleo Rust conserva permisos, secretos, recursos, ciclo de vida y auditoría.

Las capacidades multimedia abarcan visualización, captura y procesamiento de imagen, vídeo y audio; transcripción, reproducción, streaming, edición y creación 2D/3D. La disponibilidad real depende de plataforma, codecs, licencias, dispositivo y aceleración detectada.

## 10. Investigación competitiva

Cada subsistema debe disponer de una ficha competitiva: productos y versiones, problema resuelto, comportamiento observado, fuentes, ventajas, limitaciones, seguridad, coste, rendimiento y compatibilidad. La decisión debe ser una de: emular, adaptar, mejorar, investigar más o descartar.

No se copia por popularidad. Se evalúa valor para usuarios, seguridad, mantenibilidad, coste, portabilidad, privacidad y evidencia.

Véase [Investigación competitiva](COMPETITIVE_RESEARCH.md).

## 11. Comercialización — abierta

**POR ESPECIFICAR Y REVISAR.** No se ha decidido si el producto será comercial, gratuito, abierto, de pago o híbrido. No fijar precios, planes, licencias comerciales, segmentos, marketplace de pago ni qué componentes se venderán hasta una decisión posterior informada por análisis técnico, legal y de mercado.

## 12. Criterio global de aceptación

AflyxCode solo puede declararse listo para una versión cuando los requisitos aplicables tengan evidencia reproducible para compatibilidad funcional, integración, seguridad, privacidad, rendimiento, estabilidad, instalación, Linux x86_64 y Android ARM64/Bionic. Los resultados no ejecutados permanecen pendientes. QEMU no sustituye pruebas en dispositivos Termux reales.

La superioridad frente a competidores se declara por dimensión y solo con benchmarks comparables. No se acepta una afirmación global sin un protocolo que la sostenga.

## 13. Documentos relacionados

- [Roadmap y criterios de aceptación](IMPLEMENTATION_ROADMAP.md)
- [Investigación competitiva](COMPETITIVE_RESEARCH.md)
- [Inventario y trazabilidad de integración](INTEGRATION_INVENTORY.md)
- [Límites de seguridad actuales](../SECURITY.md)
- [Instalación Termux (pendiente de actualización)](TERMUX-INSTALL.md)
- [Avisos de terceros](../THIRD_PARTY_NOTICES.md)
