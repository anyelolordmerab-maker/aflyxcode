# Mapa de implementación riguroso — copiar literal, luego mejorar

> Estado: en vigor desde 2026-12-14. Este documento es la **secuencia obligatoria**.
> Regla: nada de relleno, nada de «equivalente aproximado» presentado como terminado.
> Cada fila se cierra sólo cuando su criterio de aceptación es verificable en CI.

## Decisión 2026-12-15: adoptar base upstream Rust 2.4.6

Tras verificar que `sphinxid/ocd` es MIT, está anclado a 2.4.6 y tiene 2195 archivos con
207 rutas y 402/426 escenarios byte-idénticos, se decide **adoptar esa base**
y convertirla en AflyxCode: renombrar superficie visible, conservar licencias
en `THIRD_PARTY_NOTICES.md` y portar encima nuestras piezas exclusivas (SCL,
OTEL, QR, voz, vídeo, dashboard, supervisor). Se deja de reimplementar la
TUI a trozos desde goldens; los goldens pasan a ser oráculo de verificación.

## 0. Reglas de ejecución

1. **Fuente de verdad**: el binario instalado `~/opencode-243-isolated/bin/opencode-243` para 2.4.3; `sphinxid/ocd` (2.4.6) para las 207 rutas y 402/426 escenarios; `Eternal130/OpenCode-Rust` para renderer/opentui, 63 temas y golden frames; `MurrayHill1127/reopencode` para el layout de 3 paneles.
2. **Copiar casi literalmente**先将 la superficie del rival (nombres, teclas, payloads, descripciones, orden), y sólo después introducir mejoras propias documentadas.
3. **Una tanda = ~5 elementos completos**; después un solo push y una pasada grande de errores leyendo el log de CI, no parcheando a ciegas.
4. **Sin builds en Termux**. Todo se compila en GitHub Actions: primero `termux aarch64 (bionic cross-check)`, después `test` (Ubuntu) y `termux aarch64 (tests con qemu)`.
5. **Sin nombres de la competencia** dentro del producto ni en tests/comentarios; los nombres viven sólo en `.team/`.
6. **Sin 501/5xx falsos**: si algo no existe, error accionable; si existe, implementado con datos reales.

## 1. Orden de ejecución (no saltar)

### M0 — Fundamentos (HECHO)
- [x] Tabla de 250 keybinds del rival embebida (`keymap_rival.tsv`) + parser (`keymap.rs`).
- [x] `execute_action` con las 250 acciones por nombre; `none` ejecutable desde paleta.
- [x] Leader resuelto desde la tabla (last-wins) y remapeos desde `aflyx.toml`.
- [x] CI con NDK/clang + artifact bionic + qemu/rootfs + Ubuntu.

### M1 — Servidor 2.4.6 (EN CURSO)
- [x] 195 → 207 operaciones (`api_contract_generated.rs`).
- [x] 12 operaciones nuevas con datos reales: blob CRUD (`experimental_v246`), machine file list/read/ticket, automation run, session context raw/usage.
- [ ] Contrastar las 207 contra `ocd` con el oráculo vivo (`scripts/oracle-207.sh` + `tests/differential_real.rs`, 207/207).
- [ ] Capturar los 24 escenarios que difieren en `ocd` y añadirlos como tests de regresión propios.
- [ ] Puerto web en el mismo binario con la UI del rival (rutas `/`, `/dashboard`, `/api/*`; la ruta raíz ya sirve el dashboard).

### M2 — CLI 2.4.6 (PENDIENTE)
- [x] Volcar `--help` de los 18 subcomandos del binario instalado y comparar banderas una por una.
- [x] `stats` con `--days/--year/--all/--project/--models/--tools/--cost/--full/--limit`.
- [x] Añadir los subcomandos/flags que `ocd` tiene y nosotros no (listar en `.team/CLI-DIFF.md`). Incluye `models --verbose/--refresh` y `mini` cableado con `MiniOptions`.
- [x] `mcp add/auth/debug`, `plugin add/check/rm/update`, `machine rm` (alias) y `pair --url/--remote`.
- [ ] Verificar salida, códigos de salida y formato (`--json`) con tests diferenciales.

### M3 — TUI: copiar la forma (EN CURSO)
- [x] Panel lateral de información (modelo/tokens/MCP/diff) estilo `reopencode`.
- [x] which-key real con 11 acciones, panel, grupos, páginas y layout.
- [x] Navegación de diff exacta (`]`,`[`,`n`,`p`,`b`,`s`,`d`,`v`,`f`,`m`) y pestañas no leídas.
- [x] Chips de `@menciones` en el composer.
- [x] Dashboard web rediseñado (3 columnas, sesiones/mensajes/eventos).
- [x] Puente Rust de plugins de comunidad → MCP/SCL; JS se declara incompatible con razón.
- [ ] Golden frames con `ratatui::TestBackend`: 35 escenarios Tier-A byte-iguales vs `OpenCode-Rust`.
- [ ] Chips/extmarks virtuales y scrollbox como `opentui-rust` (no sólo texto estilizado).
- [x] 63 temas bundled con paletas reales extraídas de `oc-theme` (falta verificación byte de los golden).
- [x] Footer con ruta/modelo/tokens y barra de contexto en el panel de info (tokens/ventana del catálogo).

### M4 — PTY, plugins y daemon (PENDIENTE)
- [ ] Daemon PTY persistente (`oc-pty`) para que el terminal sobreviva al reinicio de la TUI.
- [ ] Plugin host (Bun opcional) con degradación explícita en Termux; SCL sigue siendo exclusivo nuestro.
- [ ] Web UI servida desde el mismo binario con assets locales.

### M5 — Mejoras exclusivas (después de copiar)
- [ ] SCL: skills con firma Ed25519, trust por hash, hooks/workflows y `allowed-tools` (ya implementado; pulir).
- [ ] Telemetría OTEL de operaciones con opt-out y cola acotada (ya implementado).
- [ ] QR de pairing y P2P TCP (QR ya implementado; P2P pendiente).
- [x] Dictado en vivo (`termux-microphone-record`) y apertura externa de vídeo.
- [ ] Speech models completos y rich media inline (imagen/vídeo dentro de la TUI), donde `ocd` declara lagunas.
- [ ] Supervisor sin systemd y sandbox por SO con degradación explícita.

## 2. Criterios de cierre por superficie

| Superficie | Cierre |
|---|---|
| Server | 207/207 operaciones con `(status_class, keys)` iguales al oráculo; 24 escenarios discrepantes documentados y cubiertos. |
| CLI | 18 subcomandos + flags byte-iguales en `--help`; salidas con `--json` idénticas. |
| TUI | 250/250 acciones con efecto; golden frames byte-iguales; 63 temas; chips/extmarks. |
| Web | Misma UI y rutas que el rival, servida por el mismo binario; dashboard propio como mejora. |
| Terceros | Cada dependencia del rival tiene equivalente real o exclusión justificada en `.team/DEPENDENCY-MAP.md`. |

## 3. Compuertas de calidad

Todo código pasa `debugger` (code-review) y `security-auditor` (security-audit); toda UI pasa `designer` (impeccable). Si fallan, se corrige y se repite. CI debe estar verde en `fmt`, `test`, `clippy`, cross-check bionic y qemu/rootfs antes de cerrar cada M.

## Decisión de transformación (2026-12-15)

La base upstream MIT no se usa tal cual: se transforma en **AflyxCode** con identidad
propia (nombre, branding, entfernos, documentación). No se eliminan capacidades por
el simple hecho de quitar nombres: se conserva lo que aporta y se sustituye lo que
depende del origen. Los nombres del rival quedan sólo en `.team/` y avisos legales.

### Capacidades propias a añadir (alcance completo)

1. **Memoria real persistente** entre sesiones (ya hay FTS5; falta consolidar hechos y recuerdo a largo plazo).
2. **Marketplace propio** de skills/plugins/temas, con instalación local y remota y firma Ed25519.
3. **Editor de plugins en Rust** (y puente a otros lenguajes) con validación y ejecución sandbox.
4. **Traductor a Rust embebido** y **REA embebido** (análisis estático) para portar/auditar código dentro del producto.
5. **Imagen, vídeo, voz y Blender en Rust embebido** como herramientas multimodales reales.
6. **Harness estilo DeepSeek** para bucles de agente largos y verificación.
7. Fortalezas de la competencia ya mapeadas en `.team/RUST-RIVALS-MAP.md`, añadidas como mejoras propias.
