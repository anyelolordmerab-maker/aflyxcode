---
name: aflyxcode-parity
description: Mapa y guía exacta de AflyxCode para alcanzar y superar a OpenCode, DSH, Claude Code, Codex, Kilo, ZCode, QCode, Hermes y demás competidores. Úsala SIEMPRE que se mencione AflyxCode, paridad, competencia, herramientas, modos, TUI, proveedores, skills o plugins, o que se trabaje en el repo aflyxcode-v4.
---

# AflyxCode: mapa exacto de paridad y ejecución

Esta skill es el protocolo obligatorio de cada bloque. No hay bloques parciales, stubs que
digan "hecho", ni tests que solo compilen. Cada elemento se documenta con su
comportamiento real, se implementa y se verifica con una prueba ejecutada.

## 1. Orden de consulta (antes de tocar código)

1. `.team/INDEX-DOCS.md` — índice de todos los documentos del proyecto. Puede estar
   desactualizado en cifras: contrasta siempre con `.team/MASTER-PARITY.md`.
2. `.team/MASTER-PARITY.md` — matriz maestra (A–M): estado real por capacidad.
3. `.team/GAP-ANALYSIS.md` — brechas agrupadas por prioridad.
4. `.team/INTERACTIVE-PHASES-PLAN.md` — fases interactivas de la TUI, atajos y matriz
   rival vs AflyxCode.
5. `.team/COMPETITOR-MATRIX.md` — dossier elemento a elemento de cada competidor.
6. `.team/SEQUENTIAL-PLAN.md` y `.team/EXECUTION-PROTOCOL.md` — orden y compuertas.
7. `.team/constitution.md` y `.team/honest-gap-assessment.md` — principios y severidad.
8. Investigación de rivales: `.team/opencode-v2-map.md`,
   `.team/research-installed-real.md`, `.team/research-competitors-web.md`,
   `.team/competitor-tui-cli.md`, `.team/explore-map.md`.
9. Specs de producto: `.team/spec/settings-tui/`, `.team/spec/ui-superior/`,
   `.team/spec/product-superior/`, `.team/spec/monetizacion/`.
10. Compuertas: `.team/code-review.md`, `.team/security-audit.md`,
    `.team/design-diff.md`, `.team/features-core.md`, `.team/diffview.md`,
    `.team/fixes-edge.md`, `.team/ci-release.md`, `.team/release-termux.md`,
    `.team/skills-check.md`.
11. Raíz: `README.md`, `API.md`, `DECISIONS.md`, `SECURITY.md`,
    `aflyxcode-harness-v4.md`, `docs/TERMUX-INSTALL.md`.
12. Contrato HTTP: `contracts/compat-2.4.3.json`.

Si un documento no existe, se dice explícitamente y se crea solo con evidencia;
nunca se inventa su contenido.

## 2. Fuentes de la competencia

Prioridad de la base: **OpenCode 2.4.3 es la referencia primaria**; después DSH, Hermes,
Claude Code, Codex, Kilo, ZCode, QCode, Cline, Gemini CLI y el resto.

- Código de referencia: **NO EXISTE fuente local autorizada de OpenCode 2.4.3 salvo el binario instalado.** Regla dura: nunca buscar ni usar el repositorio `opencode-rs-termux` para nada. Si se necesita detalle de implementación, se obtiene del propio binario 2.4.3 (runtime embebido, `--help`, `api`, `serve`) o de documentación oficial de OpenCode 2.4.3.
- Binario real: `~/opencode-243-isolated/bin/opencode-243`.
- DSH: `/data/data/com.termux/files/usr/bin/dsh` (0.2.2-rc.5 instalado; las notas del
  proyecto hablan de 0.3.0-rc.1, verificar versión antes de citar).
- Hermes: `~/hermes-agent/` y `/data/data/com.termux/files/usr/bin/hermes`.
- Claude Code: `/data/data/com.termux/files/usr/bin/claude` (puede requerir binario nativo).
- ZCode: `/data/data/com.termux/files/usr/bin/zcode` (3.11.2-24 / runtime 0.16.5).
- Codex, Kilo, QCode u otros: si no hay fuente local, se investigan en la web (paso 3).

## 3. Búsqueda e investigación en la web

Cuando falte evidencia local, o para precios/planes/documentación oficial:

1. `websearch` con el producto, la versión y el concepto exactos
   (ej. `OpenCode 2.4.3 session.background keybind`).
2. `webfetch` de la página oficial, repo o documento; preferir documentación oficial y
   código fuente público sobre blogs.
3. Registrar en `.team/COMPETITOR-MATRIX.md`: URL, fecha de consulta, versión, cita
   textual o fragmento, y nivel de confianza (VERIFICADO / PROBABLE / PENDIENTE).
4. Contrastar al menos dos fuentes para precios, planes, OAuth o flujos de pago.
5. Nunca afirmar de memoria una API, un precio o un comportamiento; si no se pudo
   verificar, queda PENDIENTE.

## 4. Formato obligatorio de cada elemento

Cada fila del dossier (`.team/COMPETITOR-MATRIX.md`) lleva:

| Campo | Contenido |
|---|---|
| `id` | `PRODUCTO-SUPERFICIE-N` (ej. `OC-TUI-KEY-001`) |
| `producto` / `versión` | OpenCode 2.4.3, DSH 0.2.2-rc.5, etc. |
| `superficie` | server, TUI, CLI, tool, provider, plugin, skill, modo, monetización |
| `fuente` | `archivo:línea` o URL + fecha |
| `comportamiento exacto` | entrada, salida, errores, casos borde, diferencias por SO |
| `dependencias` | paquetes/servicios de terceros exactos |
| `monetización` | plan, precio, pasos del usuario, qué se emula |
| `estado AflyxCode` | HECHO / PARCIAL / FALTA / SUPERADO + evidencia |
| `test` | nombre del test real que lo verifica |
| `mejora` | cómo superarlo sin romper compatibilidad |

## 5. Ciclo de trabajo por bloque

1. **Revisar antes de implementar**: leer el código/documento del rival y el nuestro.
2. **Escribir el plan del bloque** en el documento correspondiente: elementos incluidos,
   comportamiento esperado, tests y criterio de aceptación.
3. **Escribir el test real** (HTTP real, TUI por teclas, archivos reales, git real, PTY
   real, proveedor mock, o binario del rival cuando sea seguro).
4. **Implementar** lo mínimo completo; sin `501`, `5xx` de relleno ni respuestas falsas.
5. **Una sola verificación por bloque**: `CARGO_BUILD_JOBS=1 cargo test --all-targets
   --offline` + `cargo clippy --all-targets --offline -- -D warnings`. Agrupar cambios
   para no repetir compilaciones lentas.
6. **Actualizar** `MASTER-PARITY.md`, `COMPETITOR-MATRIX.md` y el documento del bloque
   solo con resultados reales.
7. **Commit/push** y confirmar CI. Un bloque no está cerrado hasta que CI pasa.

## 5b. Cómo prueban los competidores (orden obligatorio de tests)

Fuentes verificadas: `cli/package.json`, `app/package.json`, `core/package.json`, `tui/package.json` y `app/e2e/` de OpenCode 2.4.3; `pyproject.toml` (`pytest`, `pytest-asyncio`) y `tests/` de Hermes Agent.

| Nivel | OpenCode 2.4.3 | Hermes | AflyxCode (equivalente) |
|---|---|---|---|
| Unitario de estado | `bun test --only-failures --isolate` sobre máquinas (composer, model picker, session queue) | `pytest` sobre adaptadores y módulos | tests unitarios de reglas puras: parser, hash, firma, comisión, allowlist |
| Componentes | `playwright test --config playwright.components.config.ts` (diálogos, sidebar, terminal, timeline) | tests ACP de eventos/permisos | tests de estado de TUI con teclas → estado y snapshots de texto del frame |
| E2E regresión | `playwright test`, decenas de specs en `app/e2e/regression/` | `tests/acp/test_*_e2e.py`, MCP y permisos | `tests/ext_real.rs`, `tests/api_http_real.rs`, `tests/cli_real.rs` contra daemon real |
| Estabilidad | `test:stability` con `oracle.test.ts` y `fixture.test.ts` | pruebas de aislamiento de permisos | propiedades aleatorias (repo map, dominios) y repetición anti-flake |
| Tipos/estático | `bun check` / `tsc -b` | `ty`, `ruff` | `cargo clippy --all-targets -- -D warnings` |
| Contrato | Tipos generados y server tests | esquema ACP | 195 operaciones por HTTP + esquemas de tools contra contrato |

### Pruebas cambiantes (obligatorio)

“Test que cambien” no significa añadir líneas nuevas cada día: significa que la
misma suite explora **entradas nuevas, semillas nuevas y estados nuevos** en cada
ejecución, y compara contra un oráculo real, no contra un valor escrito a mano.

- **Semilla impresa**: toda prueba aleatoria imprime `seed=<valor>` al fallar para repetirla.
- **Generación**: casos con RNG determinista por semilla (longitudes, Unicode, CRLF, rutas relativas, args de tools, secuencias de teclas, tamaños de presupuesto).
- **Mutación**: de cada caso válido se derivan 3 mutantes (campo ausente, tipo erróneo, valor límite/negativo).
- **Oráculo**: comparar contra el binario real del rival cuando sea seguro (`run`, `--help`, `models`, `api`, `session`) o contra el contrato/schema del rival; no contra “lo que yo escribí”.
- **Estabilidad**: detectar vueltas/reversiones, blanking, remounts y anclas perdidas en el render (patrón `oracle.test.ts` del rival).
- **Fixture inválido**: construir mensajes/eventos malformados a propósito y exigir rechazo con error accionable (patrón `fixture.test.ts`).
- **No complacencia**: un test que solo comprueba `is_ok()` o que el JSON existe no cierra un elemento.

Cada elemento del mapa debe tener al menos **tres pruebas distintas**:
1. **Felicidad**: entrada real → efecto real verificable (archivo, SQLite, HTTP, git, PTY o subprocess).
2. **Fallo**: error accionable y específico, sin `501`/`5xx` de relleno ni éxito falso.
3. **Seguridad/regresión**: manipulación (firma, path traversal, state CSRF, permisos, límites) y caso límite; si el rival tiene suite de estabilidad, añadir propiedad o repetición.

Antes de marcar HECHO: una sola verificación del bloque (`cargo test --all-targets --offline` + clippy), revisar `git diff`, actualizar mapa con evidencia y confirmar CI. Nunca marcar por “compila”.

## 6. Tipos de prueba exigidos

- **Contrato HTTP**: todas las operaciones contra el daemon real, sin 501/405/5xx, con
  JSON válido y efectos en SQLite.
- **Diferencial vs rival**: mismo comando/entrada en el binario del rival y en el nuestro;
  comparar salida normalizada, claves, códigos y errores.
- **TUI real**: teclas → estado → render (texto del frame), sin mocks del render.
- **Tools**: archivos reales, git real, HTTP mock local, shell real, PTY real.
- **Proveedores**: protocolo exacto (OpenAI-compatible, Anthropic, Gemini), incluyendo
  tool calls, streaming y errores.
- **Monetización/flujo de planes**: pasos exactos del usuario contra el servicio oficial
  (sin saltarse OAuth, sin credenciales falsas); si no se puede ejecutar, test de
  contrato con el endpoint/documento oficial y marcar PENDIENTE el pago real.
- **Multiplataforma**: Termux/Android primero; Linux/macOS/Windows compilan y sus tests
  específicos pasan en CI.

## 7. Reglas duras

- Nombres de competidores solo en catálogo de proveedores/API, nunca en el código del producto.
- BYOK y credenciales por perfil; jamás secretos embebidos ni tokens del usuario en tests.
- Fail-closed: sin configuración, error accionable (400), no éxito falso.
- No borrar `target/`; `CARGO_BUILD_JOBS=1`, `--offline`.
- No editar brazos existentes del despacho con scripts masivos; añadir guards al inicio.
- Un bloque se marca HECHO solo con test ejecutado y CI verde.
- Si un elemento no se puede completar, se informa con causa exacta; no se disimula.

## 8. Salida esperada en cada intercambio

- Bloque del mapa en el que estamos.
- Qué está HECHO / PARCIAL / FALTA, con números reales.
- Tests ejecutados y su resultado.
- Qué sigue, qué decisiones necesito del usuario y qué opciones hay.

## 9. Orden de cierre obligatorio (sin saltos)

1. **Diferencial CLI**: ejecutar `opencode-243 --help` y `<subcomando> --help`; comparar subcomandos/flags con `aflyx --help`. Todo lo que falte se implementa ANTES de marcar K.
2. **Comportamiento exacto**: para cada subcomando leer el handler real (`cli/src/commands/handlers/*.ts`) y reproducir: mensajes, errores, persistencia, salida JSON/texto, flags y alias. Nunca “poner el nombre”.
3. **Tests cambiantes**: help diferencial + effects reales + mutantes (flag ausente, modo inválido, archivo malo) + semilla impresa al fallar.
4. **Mapa**: actualizar K1–K13 con evidencia de los tests ejecutados. Solo entonces pasar a I/J/M.

## 10. Builds en background (GitHub Actions, nunca en el teléfono)

- Prohibido lanzar `cargo build/test/clippy` en Termux salvo que el usuario lo pida expresamente: consumen RAM y llenan el almacenamiento.
- Aquí solo se escribe código, se revisa el binario instalado y se formatea con `rustfmt`.
- La verificación va en GitHub Actions (solo Ubuntu/Linux; Termux por su pipeline): push → run en background → descargar log del job por la API de GitHub → corregir leyendo el log → reempujar.
- Los tests deben ser de rigor (comportamiento real, mutantes, oráculo del rival), pero se ejecutan allí, no en el teléfono.
- CI con caché y `concurrency: cancel-in-progress` para no encolar runs viejos.
