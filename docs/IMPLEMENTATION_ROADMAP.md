# AflyxCode — Roadmap y criterios de aceptación

> Estado: plan aprobado; fases aún no verificadas.  
> Revisión: 2026-12-27.  
> No ejecutar builds, pruebas, CI ni workflows durante los bloques de implementación sin autorización expresa para la validación correspondiente.

## 1. Método de trabajo

- Trabajar exclusivamente en GitHub, mediante ramas y PR.
- Mantener `integration3`, `master`, `integration`, `integration2` y `vendor-baseline` intactas.
- Línea base del trabajo actual: `integration3` en `49df9c3ffb1da3779f35036d6b69eba9cc43a226`.
- Rama inicial: `work/master-specification-2026-12-27`.
- Organizar por grandes fases con dependencias explícitas.
- Integrar incrementalmente; aislar cambios; revisar diffs y mantener rollback.
- No borrar código por similitud de nombres.
- No iniciar validaciones automáticas. Al cerrar el bloque autorizado, solicitar/usar una única validación consolidada cuando el usuario la autorice.
- Ninguna fase se declara completa por existencia de archivos: requiere evidencia de integración y aceptación.

## 2. Estados obligatorios

| Estado | Evidencia mínima |
|---|---|
| Pendiente | Requisito identificado, sin implementación acreditada. |
| Diseñado | Contrato, límites, alternativas y decisiones documentadas. |
| Implementado | Código presente y localizado. |
| Integrado | Ruta real de ejecución/consumo demostrada. |
| Compilado | Compilación ejecutada y resultado registrado para target concreto. |
| Probado | Pruebas ejecutadas, entorno y resultado registrados. |
| Verificado | Criterios de aceptación satisfechos con evidencia reproducible. |
| Bloqueado | Dependencia, riesgo o falta de capacidad impide continuar; causa documentada. |

No usar "completo", "seguro", "compatible" o "superior" sin evidencia correspondiente.

## 3. Fases

### Fase 0 — Auditoría, procedencia y baseline
**Objetivo:** establecer una línea de base verificable antes de modificar arquitectura o runtime.

Entregables:
- Inventario de repositorio, crates, binarios, módulos, workflows, pruebas y documentación.
- Mapa de procedencia del vendor y desarrollos propios.
- Grafo de dependencias y consumidores reales.
- Registro de módulos similares: conservar, integrar, fusionar o retirar con justificación.
- Auditoría de licencias, avisos y SBOM.
- Estado de compatibilidad con el contrato OpenCode 2.4.3, incluidos endpoints experimentales en alcance.
- Matriz de plataformas y capacidades Android/Bionic.
- Riesgos de seguridad priorizados.

Aceptación:
- Cada componente crítico tiene origen y consumidor identificado, o queda explícitamente como desconocido.
- No se elimina ni mueve código en esta fase por mera semejanza.
- Los gaps de evidencia están marcados.
- La baseline se puede recuperar por SHA.

### Fase 1 — Núcleo, contratos y arquitectura integrada
**Objetivo:** definir límites estables entre runtime, server, CLI/TUI, almacenamiento, políticas y adaptadores.

Entregables:
- Diagrama de arquitectura y grafo de crates.
- Contratos versionados entre módulos.
- Modelo de ciclo de vida de una sola instancia de producto.
- Decisión técnica para el objetivo de un único binario integrado.
- Gestión común de configuración, identidad, permisos, recursos y errores.
- Compatibilidad de API y CLI documentada.

Aceptación:
- Las rutas de ejecución están demostradas.
- No hay dos fuentes de autoridad no justificadas para estado, permisos o persistencia.
- La interfaz integrada no depende de un servicio externo obligatorio.
- Las desviaciones respecto del vendor están documentadas.

### Fase 2 — Runtime de agentes e inferencia
**Objetivo:** cerrar el ciclo completo desde solicitud hasta resultado verificado.

Entregables:
- Bucle de agente: contexto → modelo → tool call → autorización → ejecución → resultado → continuación → persistencia.
- Planificador híbrido, DAG/eventos, scheduling y checkpoints.
- Especialistas y paralelismo adaptativo.
- Revisión independiente y finalización con evidencias.
- Adaptadores de proveedores y catálogo de modelos.
- Streaming, cancelación, límites y errores normalizados.
- Selección manual, fallback controlado y política de privacidad.

Aceptación:
- Cada tool call atraviesa el control de permisos.
- Cancelación, timeout, errores y recuperación tienen comportamiento definido.
- No se cambia modelo ni proveedor silenciosamente.
- Se preservan las capacidades específicas de proveedores cuando sea posible.

### Fase 3 — Proyecto, edición, Git y terminal
**Objetivo:** proporcionar un entorno de ingeniería fiable sobre proyectos reales.

Entregables:
- Indexación incremental, AST, símbolos, referencias y grafo de dependencias.
- Edición textual/estructurada, parches, diffs y transacciones.
- Protección contra conflictos y sobrescritura silenciosa.
- Git, worktrees, checkpoints y recuperación.
- PTY, procesos, señales, cancelación y limpieza.
- LSP como integración, no como única fuente de inteligencia.

Aceptación:
- Cambios externos se detectan y no se sobrescriben silenciosamente.
- La recuperación se prueba en escenarios de interrupción.
- Los procesos quedan supervisados dentro de las capacidades reales del SO.

### Fase 4 — Plugins, skills y protocolos
**Objetivo:** convertir la extensibilidad en una capacidad coherente y segura.

Entregables:
- Manifiestos, SDKs y contratos versionados.
- Plugins Rust/WASM/scripting/protocolos según soporte real.
- MCP cliente/servidor, ACP, LSP y OpenAPI/HTTP.
- Editor de plugins visual y de código.
- Pruebas aisladas, depuración, firma, procedencia y permisos.
- Marketplace/catálogos local y remoto controlado.

Aceptación:
- Descubrimiento no equivale a confianza ni autorización.
- Plugins no pueden elevar privilegios ni acceder a secretos fuera de permisos.
- Compatibilidad, lifecycle, actualización y rollback están definidos.

### Fase 5 — Seguridad, memoria y datos
**Objetivo:** completar la frontera de confianza y la persistencia local.

Entregables:
- Autenticación/autorización por endpoint y operación.
- Vault local cifrado y gestión de secretos.
- Sandbox adaptativo Linux/Android con detección de capacidades.
- Auditoría forense separada de logs operativos.
- Memoria multinivel y recuperación progresiva.
- SQLite, migraciones transaccionales, WAL, snapshots, backups y eliminación verificable.
- Límites de red, recursos y concurrencia.

Aceptación:
- No se anuncian garantías que el sistema operativo no puede hacer cumplir.
- Secretos excluidos de memoria y logs.
- Retención y eliminación abarcan los almacenes secundarios.
- Si el aislamiento requerido no existe, la operación se rechaza.

### Fase 6 — Interfaces y multimedia
**Objetivo:** completar CLI/TUI, editor y subsistemas multimodales.

Entregables:
- CLI/TUI unificadas, paneles adaptativos y navegación.
- Editor, terminal integrada, diffs, depuración y accesibilidad.
- Imagen, audio, vídeo, streaming, edición y creación 2D/3D.
- Plugins visuales y componentes composables.

Aceptación:
- Interfaz usable en terminales pequeños y Termux.
- Capacidades multimedia detectadas por dispositivo, codec, licencia y aceleración.
- Ninguna característica no soportada se presenta como disponible.

### Fase 7 — Distribución, instalación y observabilidad
**Objetivo:** entregar un artefacto nativo, íntegro y recuperable.

Entregables:
- Un único binario Rust para los targets iniciales, si la arquitectura lo permite.
- Paquetes firmados, hashes, SBOM y avisos.
- Instalación y actualización controladas, offline y con rollback.
- Logs protegidos, tracing y métricas.
- Diagnóstico local.

Aceptación:
- Instalación/actualización/rollback demostrados en Linux y Termux reales.
- Artefactos reproducibles y procedencia registrada.
- No hay telemetría sin consentimiento.

### Fase 8 — Aceptación integral y comparación de mercado
**Objetivo:** demostrar compatibilidad, calidad y ventaja por dimensión.

Entregables:
- Suite de regresión vendor y matriz de compatibilidad.
- Pruebas adversariales y de seguridad.
- Benchmarks reproducibles por tarea y recurso.
- Comparación con competidores actuales.
- Informe de gaps, limitaciones y resultados negativos.

Aceptación:
- Las pruebas se ejecutan bajo condiciones documentadas.
- Linux x86_64 y Android ARM64/Bionic se evalúan por separado.
- QEMU no se usa como sustituto de dispositivo físico.
- Superioridad solo se declara donde la evidencia la demuestra.

## 4. Gate competitivo por subsistema

Antes de cerrar el diseño de cada subsistema, registrar:
1. Productos y versiones comparados.
2. Función y problema que resuelven.
3. Fuentes primarias y fecha de revisión.
4. Arquitectura, dependencias y modelo de permisos.
5. Rendimiento, consumo, coste y limitaciones.
6. Qué se emula, adapta, mejora, investiga o descarta.
7. Razones, riesgos y criterio de aceptación.
8. Diferencias específicas Linux/Android.

## 5. Validación

Durante implementación: no ejecutar build, test, clippy, benchmark, CI ni workflows sin autorización expresa. Las afirmaciones de validación solo se registran después de ejecución real. Al autorizar validación, agruparla en un único ciclo consolidado por bloque y reportar todos los fallos sin ocultarlos.

## 6. Gestión de riesgos

- Vendor/API drift: comparar contratos y conservar fixtures.
- Pérdida de código propio: mapa de procedencia y consumidores antes de mover/borrar.
- Android: verificar Bionic y dispositivo físico; detectar limitaciones de kernel y lifecycle.
- Seguridad: revisar auth, permisos, sandbox, filesystem TOCTOU, secretos y plugins.
- Persistencia: fallos entre SQLite, WAL, backups y snapshots.
- Rendimiento: medir y reportar variabilidad.
- Licencias: auditoría antes de redistribución o relicenciamiento.
- Comercialización: permanece fuera del alcance decidido y abierto para evaluación futura.

## 7. Estado de esta rama

La primera entrega de esta rama establece la especificación, roadmap, investigación inicial e inventario preliminar. No representa una implementación funcional nueva del runtime ni certifica compatibilidad, seguridad o rendimiento.
