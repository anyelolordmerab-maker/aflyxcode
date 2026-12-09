# Auditoría visual — visor de diffs ANSI (`aflyx diff`) — REVALIDACIÓN

- Alcance: `crates/aflyx/src/tools/diffview.rs` en `adf0290` (`fix(diff): contraste AA, NO_COLOR, saneamiento ANSI y ancho por columnas`), sobre `745edb9`/`3c367c3`.
- Criterios: spec `.team/spec/competitive-platform/spec.md` (tema claro/oscuro consistente, accesibilidad AA, legibilidad en 80 columnas, errores accionables) + contraste WCAG 2.2 AA (≥ 4,5:1 texto normal).
- Modo: **degradado** (la skill `impeccable` sigue sin estar instalada).
- Evidencia: ejecución real con `COLUMNS=80`, repos git temporales, salida redirigida a archivo (sin `head`), medidas tras quitar `CSI…m` y con `expandtabs(8)`. `cargo test --offline -p aflyx diffview`: **9/9 OK**.

## Veredicto

**CAMBIOS REQUERIDOS.** Se resolvieron 5 de los 7 hallazgos anteriores (longitud, escapes propios, contraste de la paleta, cabecera `@@`, CJK). Quedan **dos regresiones/fallos P1** que incumplen directamente la spec: **(1)** la detección `COLORFGBG` está invertida y **(2)** las tabulaciones se cuentan como 1 columna y desbordan hasta 122 columnas.

---

## Correcciones verificadas (P1/P2 anteriores → cerradas)

| Hallazgo anterior | Estado | Evidencia |
|---|---|---|
| P1-1 vista unificada sin tope | **Cerrado** | `render_unified` usa `fit_display(..., text_width)`; línea de 120 `x` → 80 columnas exactas, con `…` visible. |
| P1-2 lado a lado a 99 columnas | **Cerrado** | `DEFAULT_WIDTH=80`, `COLUMNS` leída también sin TTY; filas de 79-80 columnas (79 por reparto impar, correcto). |
| P1-3 escapes inyectados | **Cerrado** | `sanitize()` (`diffview.rs:78-87`) convierte `ESC` en `␛`; commit y línea con `ESC[31m`/`ESC[41m` aparecen como texto inofensivo. 0 ESC sueltos en las 3 salidas; todos los `CSI` propios terminan en `RESET`. |
| P2-1 contraste | **Cerrado para la paleta** | Códigos 256: dark `#ff8787`/`#00ff00`/`#00ffff` → 7,20 / 12,15 / 13,30:1 sobre `#1e1e1e`; light `#af0000`/`#005f00`/`#005f5f` → 7,44 / 7,96 / 7,49:1 sobre blanco. `NO_COLOR=1` y `CLICOLOR=0` desactivan todo ANSI (salida sin escapes). Verificado. |
| P2-2 `@@` pegado y sin recorte | **Cerrado** | Formato `@@ … @@ {context}  [hunk N/M]`; salida real `@@ -5,3 +5,4 @@ viejo ……` a 80 columnas. |
| P2-3 CJK/combinantes | **Cerrado** | `char_width()` (`diffview.rs:90-113`) y `fit_display()` (`:120-142`); filas con hanzi/emoji/`e\u{301}` miden ≤ 80 columnas *display*. |

## Hallazgos restantes

### P1 — Alto

**P1-A. `COLORFGBG` invertido: la paleta AA se aplica al fondo equivocado.**
`diffview.rs:46` comenta «fondo 0-7 implica terminal clara» y `:55` calcula `light = bg < 8`. En la convención `COLORFGBG=<fg>;<bg>`, `bg=0` es **negro** (fondo oscuro) y `bg=7`/`15` son claros. Medido:

| Variable | Código emitido | Paleta real | Contraste resultante |
|---|---|---|---|
| `COLORFGBG=15;0` (blanco sobre negro, típico dark) | `38;5;23` | oscura sobre fondo oscuro | cian **2,22:1 ✗**, verde 2,09:1 ✗, rojo 2,24:1 ✗ |
| `COLORFGBG=7;0` (dark) | `38;5;23` | ídem | ✗ |
| `COLORFGBG=0;15` (negro sobre blanco, light) | `38;5;51` | clara sobre fondo claro | cian **1,25:1 ✗**, verde 1,37:1 ✗ |
| `COLORFGBG=0;7` (light) | `38;5;23` | correcta | ✓ |

Sin `COLORFGBG` el fallback es dark y funciona; el fallo aparece justo en las terminales que sí informan del tema — precisamente las que la spec quiere soportar de forma consistente.
Sugerencia: `bg == 7 || bg >= 9` ⇒ light; `bg == 0 || bg == 8` ⇒ dark; el resto (1-6) ambiguo ⇒ dark por defecto o consulta OSC 11. Añadir tests con `15;0` y `0;15`.

**P1-B. Tabulaciones: `1` columna contada, hasta 8 reales → desborde.**
`sanitize()` preserva `'\t'` (`diffview.rs:82`) y `char_width()` devuelve 1 para él (`:112`), pero la terminal lo expande al siguiente tabulador (8 columnas). Medido con una línea de 6 tabuladores + código:

- Unificada: 80 caracteres contados → **122 columnas** con `expandtabs(8)`.
- Lado a lado: 80 caracteres contados → **121 columnas** con `expandtabs(8)`.

El desborde se produce tras el recorte, así que la `…` no protege: la línea se parte en dos en pantalla y rompe la alineación de números y del separador `│`. Es código indentado con tabuladores, caso habitual.
Sugerencia: en `fit_display()` tratar `'\t'` como ancho dinámico `8 - (used % 8)` y emitir espacios en su lugar (o expandir tabuladores en `sanitize()` con 4/8 espacios fijos antes de medir). Añadir test de regresión con `'\t'` y verificar con `expandtabs(8)`.

### P3 — Bajo

- `diffview.rs:35`: `NO_COLOR` aunque esté vacío (`NO_COLOR=`) desactiva el color; la convención `no-color.org` exige valor no vacío. Inofensivo pero conviene alinearlo.
- `diffview.rs:406` (aprox.): con contexto vacío queda `@@ -1,1 +1,2 @@   [hunk 1/1]` (tres espacios). Cosmético: condicionar el espacio extra a `context.is_empty()`.
- `fit_display()` rellena todas las líneas hasta el ancho exacto → espacios finales en cada línea; correcto para alineación, pero molesto al copiar/pegar. Documentarlo o recortar el relleno en la vista unificada.

## Comprobaciones positivas

- **Escapes propios equilibrados**: cada línea coloreada abre una sección y cierra con `RESET`; 0 ESC sin procesar en unified, side-by-side y `git show`. Sanitización aplicada a preámbulo, ruta, contexto `@@` y cuerpo.
- **Color no es el único canal**: marcadores `+`/`-`/`\` y números presentes en ambas vistas; con `NO_COLOR`/`CLICOLOR=0` la semántica se conserva íntegramente.
- **Ancho y emparejado**: todas las líneas miden 79-80 columnas *display* en ambos modos con CJK/emoji; filas de borrado e inserción alineadas; truncamiento siempre con `…`.
- **Tests**: 9/9 en `tools::diffview`, incluidos los nuevos de escapes, CJK y ancho unificado.

## Prioridad de corrección

1. P1-A (invertir/completar la detección de `COLORFGBG`).
2. P1-B (tabs con ancho real y salida expandida).
3. P3 (`NO_COLOR` vacío, espacios en `@@` sin contexto).

Con esos dos arreglos el visor quedaría **APROBADO** según la spec.
