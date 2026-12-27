# AflyxCode — Inventario inicial de integración y procedencia

> Corte inicial: rama `integration3`, commit `49df9c3ffb1da3779f35036d6b69eba9cc43a226`.  
> Fecha: 2026-12-27.  
> Estado: inventario preliminar; no es una auditoría exhaustiva de cada archivo.

## 1. Objetivo

Identificar la procedencia y el estado real de integración de los componentes del vendor y de los desarrollos propios anteriores. La similitud de nombres o responsabilidades no demuestra duplicación. No borrar, mover ni reemplazar componentes hasta conocer su origen, consumidores, divergencias y contratos.

## 2. Observaciones verificadas en la inspección documental

- La raíz contiene `Cargo.toml`, `Cargo.lock`, `README.md`, `SECURITY.md`, `THIRD_PARTY_NOTICES.md`, `LICENSE`, `contracts/`, `crates/`, `docs/`, `integrations/`, `platform/`, `scripts/`, `site/` y `tests/`.
- En la raíz no aparece un directorio `vendor/` en el listado consultado. Esto no demuestra que no existan componentes vendorizados o trasladados en otras rutas.
- `contracts/compat-2.4.3.json` existe como contrato de compatibilidad.
- `docs/` contiene inicialmente `TERMUX-INSTALL.md` y `deploy-cloudflare-pages.md`; no se encontraron todavía documentos maestros de arquitectura/roadmap en esa carpeta.
- El manifiesto raíz declara dos entradas binarias: `aflyx` y `aflyxd`. Esto no satisface todavía el objetivo aprobado de un único binario integrado.
- `THIRD_PARTY_NOTICES.md` atribuye la base MIT a `sphinxid/ocd` y menciona una base Rust 2.4.6. Se requiere completar la trazabilidad con repositorio, commit, tag, archivos derivados y obligaciones de licencia.
- `SECURITY.md` documenta brechas relevantes: sandbox de SO no implementado para automatización, ausencia de RBAC/ACL completas, TLS de servidor, protección CSRF, cifrado en reposo, redacción integral de secretos, límites de red y protección race-free de filesystem, entre otras. Esas declaraciones deben verificarse contra el código antes de cambiar su estado.

## 3. Workspace visible

Crates detectados bajo `crates/`:

- `aflyx-ai`
- `aflyx-backend`
- `aflyx-cli`
- `aflyx-codemode`
- `aflyx-config`
- `aflyx-core`
- `aflyx-git`
- `aflyx-latex`
- `aflyx-lsp`
- `aflyx-machine`
- `aflyx-mcp`
- `aflyx-merman`
- `aflyx-orchestration`
- `aflyx-persistent-pty`
- `aflyx-plugin`
- `aflyx-review`
- `aflyx-sandbox`
- `aflyx-schema`
- `aflyx-server`
- `aflyx-storage`
- `aflyx-tools`
- `aflyx-tui`
- `aflyx-tunnel`
- `aflyx-util`
- `aflyx` (paquete raíz)

El inventario de nombres no demuestra que cada crate esté completo, cableado, compilado o utilizado por la ruta principal.

## 4. Registro de procedencia por completar

| Componente/ruta | Origen | Consumidores | Divergencias | Estado |
|---|---|---|---|---|
| `crates/aflyx-ai` | Pendiente de mapear | Pendiente | Pendiente | Inventario requerido |
| `crates/aflyx-server` | Pendiente de mapear | Pendiente | Pendiente | Inventario requerido |
| `crates/aflyx-cli` | Pendiente de mapear | Pendiente | Pendiente | Inventario requerido |
| `crates/aflyx-tui` | Pendiente de mapear | Pendiente | Pendiente | Inventario requerido |
| `crates/aflyx-plugin` | Pendiente de mapear | Pendiente | Pendiente | Inventario requerido |
| `crates/aflyx-mcp` | Pendiente de mapear | Pendiente | Pendiente | Inventario requerido |
| `crates/aflyx-lsp` | Pendiente de mapear | Pendiente | Pendiente | Inventario requerido |
| `crates/aflyx-sandbox` | Pendiente de mapear | Pendiente | Pendiente | Inventario requerido |
| `crates/aflyx-orchestration` | Pendiente de mapear | Pendiente | Pendiente | Inventario requerido |
| Módulos del paquete raíz | Pendiente de mapear | Pendiente | Pendiente | Inventario requerido |
| `contracts/compat-2.4.3.json` | Pendiente de verificar origen/hash | Contratos/API | Pendiente | Inventario requerido |

## 5. Procedimiento obligatorio

Para cada crate, módulo o archivo crítico:

1. Identificar origen exacto: vendor, desarrollo propio, generado, tercero o desconocido.
2. Registrar repositorio/tag/commit/archivo original y licencia.
3. Identificar importadores, llamadas, rutas CLI/TUI/API y consumidores de runtime.
4. Comparar comportamiento, contratos y diferencias con el origen.
5. Determinar si está integrado, parcialmente integrado, solo copiado, obsoleto o sin uso demostrado.
6. Revisar pruebas existentes y evidencia; no ejecutar nuevas durante implementación sin autorización.
7. Elegir conservar, integrar, fusionar, sustituir o retirar; justificar y obtener revisión.
8. Mantener diffs y checkpoints recuperables.

## 6. Riesgos iniciales para revisión

- Dos binarios actuales frente al objetivo de uno.
- Estado de procedencia de la base Rust insuficientemente documentado.
- Diferencia entre versión del paquete y compatibilidad funcional con el contrato 2.4.3.
- Brechas de seguridad expresamente reconocidas en `SECURITY.md`.
- Instalación Termux usa rutas de checkout antiguas y presupone releases que no están acreditadas en el inventario.
- Compatibilidad Android debe verificarse en dispositivo Bionic real; QEMU/rootfs no basta.
- La descripción del README incluye afirmaciones de capacidad que deben clasificarse por estado de evidencia.

## 7. No objetivos de esta fase

- No borrar ni mover módulos por similitud.
- No reestructurar workspace sin mapa de dependencias.
- No declarar compatibilidad total por presencia de un JSON de contrato.
- No cambiar versión o identidad legal antes de auditar procedencia/licencias.
- No ejecutar builds, tests, benchmarks ni workflows durante la implementación.
