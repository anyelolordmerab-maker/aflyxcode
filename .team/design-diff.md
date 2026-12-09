# Auditoría visual — visor de diffs ANSI (`aflyx diff`)

- Alcance: `crates/aflyx/src/tools/diffview.rs` en `745edb9` y `3c367c3`.
- Modo: **degradado** (la skill `impeccable` no está instalada en este dispositivo). Se aplican criterios propios: contraste WCAG 2.2 AA para texto normal (≥ 4,5:1), ANSI 16-color estándar xterm, ancho en columnas *display*, higiene de secuencias de escape y legibilidad sin color.
- Evidencia: ejecución real del binario `target/debug/aflyx` (commits `745edb9`/`3c367c3`) en repos git temporales con diffs controlados; salida capturada con `cat -v` y medida tras eliminar `CSI.*m`.
- Fecha: 2026-12-08.

## Veredicto

**CAMBIOS REQUERIDOS.** La semántica de color y el emparejado lado a lado son correctos, pero **la vista por defecto desborda una terminal de 80 columnas**, **el modo `--side-by-side` usa 99 columnas por defecto**, el contraste falla AA en terminales claras (y el rojo en oscuras), y el contenido no fiable inyecta escapes ANSI sin saneamiento.

---

## Hallazgos por severidad

### P0 — Bloqueante

Ninguno. El comando funciona y la información del diff es completa y correcta.

### P1 — Alto

**P1-1. La vista unificada (por defecto) no acota el ancho: desborda 80 columnas.**
`render_unified` (`diffview.rs:329-377`) no recibe `width` y escribe el texto original sin recortar (`diffview.rs:361`, `:364`, `:367`, `:370`). Prefijo fijo = 15 columnas (`  {:>5} {:>5} + `), por lo que **cualquier línea de código de > 65 caracteres ya desborda**.
Medición real: línea fuente de 120 `x` + sufijo → **135 columnas visibles**. Las cabeceras `@@` y `==> ruta <==` tampoco se acotan (ver P2-1).
Sugerencia: pasar `terminal_width()` también a `render_unified` y aplicar el mismo `fit()` usado en lado a lado al componente de texto, con indicador de recorte (p. ej. `…` o `>` al final) para que el truncamiento sea visible, no silencioso.

**P1-2. `--side-by-side` imprime 99 columnas por defecto en una terminal de 80.**
`terminal_width()` (`diffview.rs:181-190`) devuelve `DEFAULT_WIDTH = 100` siempre que stdout no es TTY **o cuando `COLUMNS` no está exportada** (lo habitual en shells interactivos: `COLUMNS` es variable de shell, no de entorno). Con 100: `col_width = (100-3)/2 = 48`, cada celda mide exactamente `4 + 1 + 1 + 1 + 41 = 48` (`render_cell`, `:520-535`) y la fila `48 + 3 (' │ ') + 48 = 99`.
Medición real: filas de **99 columnas visibles** con salida redirigida; con `COLUMNS=80` y TTY forzado las filas bajan a 77 y sí caben.
Sugerencia: usar el ancho real de la TTY (`ioctl(TIOCGWINSZ)` vía `libc` ya presente en el árbol, o `terminal_size`) en lugar de depender de `COLUMNS` exportada; fijar el fallback a **80**, no 100; y eliminar/rebajar el filtro `MIN_WIDTH = 80` (`:188`), que descarta `COLUMNS=60..79` y vuelve a 100, empeorando el desborde en terminales estrechas.

**P1-3. Escapes ANSI del contenido no se saneamiento: se inyectan en la salida.**
`parse_diff` guarda cadenas crudas (`diffview.rs:200-257`, preámbulo `:215-217`) y los renderizadores las interpolan sin filtrar: preámbulo `:335`, `file.path` `:342`/`:398`, `hunk.context` `:348`/`:402`, `line.text` `:361-370`/`:524`.
Prueba real: un mensaje de commit con `ESC[31m` y una línea de código con `ESC[41m` aparecieron **tal cual y activos** en la salida, sobrescribiendo el verde/rojo propios y dejando fondo rojo hasta el `RESET` final. Un `ESC[2J` o `ESC[1;1H` de un commit hostile borraría la pantalla o movería el cursor.
Sugerencia: función `sanitize_control()` que sustituya `ESC` por `␛` (o `\\x1b`) en **todas** las cadenas externas antes de formatear; aplicarla también a `hunk.context` y `file.path`. Los `RESET` propios están bien puestos, pero no pueden proteger contra escapes incrustados en mitad de la línea.

### P2 — Medio

**P2-1. Contraste insuficiente en terminales claras; rojo insuficiente en oscuras.**
Paleta fija (`diffview.rs:19-22`): `31` rojo, `32` verde, `36` cian, `1` negrita. Cálculo WCAG sobre xterm estándar (`#cd0000`, `#00cd00`, `#00cdcd`):

| Color | Fondo oscuro `#1e1e1e` | Fondo claro `#ffffff` |
|---|---:|---:|
| rojo `31` `#cd0000` | **2,85:1 ✗** | 5,84:1 ✓ |
| verde `32` `#00cd00` | 7,73:1 ✓ | **2,16:1 ✗** |
| cian `36` `#00cdcd` | 8,43:1 ✓ | **1,98:1 ✗** |

No hay detección de tema (`COLORFGBG`, OSC 11), ni `NO_COLOR`/`CLICOLOR=0`, ni variantes brillantes. La negrita (`:342`, `:348`) no arregla el contraste de la cabecera cian sobre fondo claro.
Sugerencia: seleccionar paleta por fondo — oscura: rojo `#ff6b6b` (6,01:1), verde `#00cd00`, cian `#00cdcd`; clara: rojo `#cd0000`, verde `#006400` (7,44:1), cian `#006666` (6,79:1). Si no se quiere detectar el tema, ofrecer `--color=auto|dark|light` y honors `NO_COLOR`. Mantener siempre los marcadores `+`/`-`/`\` (ya presentes) para no depender solo del color (WCAG 1.4.1).

**P2-2. Cabecera `@@`: contexto pegado y longitud libre.**
El formato `@@ -{},{} +{},{} @@{}  [hunk {}/{}]` (`diffview.rs:348`, `:402`) no deja espacio entre `@@` y `{}`. Salida real: `@@ -4,3 +4,4 @@fn una_funcion_con_un_nombre...` — el contexto Git queda **fusionado** con la marca `@@`, rompiendo el formato canónico `@@ -a,b +c,d @@ contexto`. Además es ilimitado: con una firma larga se midieron **124 columnas** en modo unificado con `COLUMNS=80`.
Sugerencia: `"@@ -{},{} +{},{} @@ {}{}  [hunk {}/{}]"` (un espacio tras `@@`; dos si el contexto está vacío) y recortar `context` con `fit()` al ancho disponible, precedido de `…` si se trunca. Aplicar lo mismo a `==> {path} <==` (`:342`, `:398`) y a las líneas del preámbulo (`:335`, `:390`).

**P2-3. `fit()` recorta por caracteres, no por anchura de pantalla.**
`diffview.rs:539-546` usa `chars().take(width)`. Los ideogramas CJK, emoji y caracteres de anchura 2 ocupan 2 columnas: 41 `漢` en una celda de `text_width = 41` producen 82 columnas y la fila pasa de 99 a **140**. El test `:693-705` solo usa `á` (anchura 1), por lo que no detecta el caso.
Sugerencia: medir con `unicode-width` (o una tabla mínima de rangos anchos + ignorar marcas combinantes) y recortar por columnas *display*, rellenando con espacios hasta el ancho real. Añadir caso de regresión con `漢`/`😀` y `e\u{301}`.

### P3 — Bajo

- `diffview.rs:188` descarta `COLUMNS` fuera de `80..=400`; en terminales de 60-79 columnas el fallback a 100 garantiza desborde. Aceptar `>= 20` y dejar que `width.max(20)` (`:386`) haga el mínimo.
- El sufijo `[hunk N/M]` usa el total global, lo cual es correcto, pero aparece en cada cabecera incluso al filtrar con `--hunk`; considerar `hunk N` cuando se filtra para ahorrar 6-8 columnas en pantallas estrechas.
- Los números `{:>5}` (`:361-364`) y `{:>4}` (`:532-534`) crecen sin límite en repos con > 99999 líneas, sumando columnas no contabilizadas en `text_width`.

### P4 — Cosmético

- El separador `│` (`:414`) es visualmente claro, pero sin color y con doble espacio alrededor; en fuentes bitmap puede parecer una barra continua. Valorar `┃` o `·` con la misma anchura.
- Los mensajes de error de `anyhow` no llevan color ni `RESET`: correcto, pero conviene documentar que la salida de error es siempre monocroma para facilitar redirecciones.

---

## Comprobaciones que SÍ pasan

- **Escapes propios equilibrados**: todas las escrituras con `GREEN`/`RED`/`CYAN`/`BOLD` terminan en `RESET` (`:129`, `:335`, `:342`, `:348`, `:361`, `:364`, `:370`, `:391`, `:398`, `:402`, `:534`). Las líneas de contexto (`:367`, `:532`) no abren color y por tanto no necesitan `RESET`. No se encontró ningún `CSI` propio sin cierre.
- **Color no es el único canal**: los marcadores `+`/`-`/`\` y los números de línea están siempre presentes en ambas vistas; cumple WCAG 1.4.1 (salvo el P1-3, que puede sobrescribirlos).
- **Emparejado correcto** en `--side-by-side` (`side_rows`, `:448-518`): borrados e inserciones comparten fila; las celdas vacías se rellenan con espacios, sin desalineación.
- **Unicode íntegro**: el recorte no parte bytes UTF-8 (test `:679-712`); el fallo es solo de anchura (P2-3), no de codificación.
- **Estado vacío**: mensaje cian con `RESET` (`:129`), sin pantalla en blanco. Errores accionables y sin escapes.
- **Filtro `--hunk`** y numeración global funcionan en ambas vistas.

## Prioridad de corrección sugerida

1. P1-1 y P1-2 (acotar ambas vistas a 80 columnas reales con truncamiento visible).
2. P1-3 (saneamiento de ESC en contenido externo).
3. P2-1 (paleta por tema + `NO_COLOR`) y P2-2 (espacio y recorte en `@@`).
4. P2-3 (anchura *display*) y P3.
