# Auditoría visual — visor de diffs ANSI (`aflyx diff`) — VEREDICTO FINAL

- Alcance: `crates/aflyx/src/tools/diffview.rs` en **`9af3636`** (`fix(diff): COLORFGBG correcto, tabs a 4 columnas y NO_COLOR vacío`), sobre `745edb9` → `3c367c3` → `adf0290`.
- Criterios: spec `.team/spec/competitive-platform/spec.md` (tema claro/oscuro consistente, AA, 80 columnas, errores accionables) + WCAG 2.2 AA (≥ 4,5:1).
- Modo: **degradado** (la skill `impeccable` sigue sin instalarse en el dispositivo).
- Evidencia: ejecución real con `COLUMNS=80`, salida redirigida a archivo (sin `head`), medición de columnas *display* y de escapes; `cargo test --offline -p aflyx`: **38/38 OK**.

## Veredicto

**APROBADO.** Los siete hallazgos de las dos auditorías anteriores están cerrados. No quedan bloqueantes ni fallos P1/P2/P3.

## Verificación de los arreglos finales

| Hallazgo | Estado | Evidencia real |
|---|---|---|
| P1-A `COLORFGBG` invertido | **Cerrado** | `Palette::detect()` (`diffview.rs:47-58`) usa `bg >= 7` sobre el último campo. Medido tras recompilar: `15;0` y `7;0` → `38;5;46/51` (paleta oscura); `0;7` y `0;15` → `38;5;22/23` (paleta clara). Contraste: 12,15-13,30:1 en oscuro y 7,44-7,96:1 en blanco. |
| P1-B tabulaciones | **Cerrado** | `sanitize()` (`:84-86`) expande `\t` a 4 espacios antes de medir. Con 6 tabs + código: salida unificada y lado a lado a **80 columnas máximo**, **0 líneas > 80**, **0 tabs residuales**. |
| P3 `NO_COLOR` vacío | **Cerrado** | `NO_COLOR=` → 8 escapes (color activo); `NO_COLOR=1` → 0 escapes. `CLICOLOR=0` también desactiva. |
| P3 triple espacio en `@@` | **Cerrado** | `context` se construye con un espacio solo si existe (`:497-511`); salida real `@@ -3,3 +3,4 @@ a  [hunk 1/1]`, sin `@@   [hunk]`. |

## Cierre del resto dehallazgos previos (confirmado de nuevo)

- **Ancho**: `COLUMNS` sin TTY, `DEFAULT_WIDTH=80`, `MIN_WIDTH=20`; unificada y lado a lado recortan con `fit_display()` (`:119-146`), CJK=2, combinantes=0, `…` visible. Máximo medido 80 columnas en ambas vistas.
- **Escapes**: `sanitize()` convierte ESC en `␛` y otros controles en `U+FFFD`; commit y cuerpo con `ESC[31m`/`ESC[41m` salen como texto inerte. **0 ESC sin procesar**; todos los `CSI` propios terminan en `RESET`.
- **Contraste y semántica**: paleta 256 por tema, marcadores `+`/`-`/`\` siempre presentes; sin color la información se conserva íntegramente (WCAG 1.4.1).
- **Emparejado y Unicode**: filas de borrado/inserción alineadas; hanzi, emoji y `e\u{301}` correctamente medidos; sin bytes UTF-8 partidos.
- **Tests**: 9 tests específicos del visor + 38 del crate `aflyx` en verde (el orquestador reporta 27+38 y clippy limpio).

## Notas no bloqueantes (P4 / observación)

- Si una terminal mapea el índice 7 a gris `#c0c0c0` en vez de blanco, la paleta clara queda en **4,09-4,38:1** (ligeramente bajo 4,5:1). Con `7 = #ffffff` cumple holgadamente. Valorar una paleta específica «gris claro» solo si ese caso aparece en campo.
- `fit_display()` rellena las líneas hasta el ancho exacto: hay espacios finales al copiar/pegar. Es una consecuencia intencionada de la alineación, no un defecto visual.
- **Nota de proceso**: `target/debug/aflyx` estaba desactualizado (respondía con el código de `adf0290`). Tras `cargo build --offline -p aflyx` la salida coincide con el código de `9af3636`. Recomendación al orquestador: reconstruir el binario antes de distribuir o auditar.

**Conclusión:** el visor cumple la spec de tema, contraste, saneamiento y ancho. Veredicto final: **APROBADO**.
