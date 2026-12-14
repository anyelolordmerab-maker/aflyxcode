# Spec: Paridad total 100% con OpenCode 2.4.3 — CLI, TUI y servidor (`parity-100`)

> Estado: aprobada por el usuario («vamos», 2026-12-14)
> Dueño: usuario · Fecha: 2026-12-14
> Constitución: `.team/constitution.md` (sin cambios; se respeta tal cual)

## Problema y objetivo

AflyxCode ya responde las 195 operaciones del contrato y cubre 184/184 capacidades del mapa maestro, pero la paridad **semántica** con el binario real de OpenCode 2.4.3 aún tiene huecos medibles: 80 de sus 250 acciones de teclado no existen con su nombre exacto en nuestro código, varias acciones `none` no tienen efecto real, y el servidor no se ha comparado operación por operación contra el `serve` del rival. El objetivo es cerrar **todos** esos huecos —incluidos los que el rival deja sin tecla por defecto— y demostrarlo con tests que corren en GitHub Actions.

## Historias de usuario

- Como usuario, quiero que **cada** acción del rival exista con su nombre y su tecla por defecto (o `none`), sea remapeable y haga algo real, para no encontrar una acción documentada que «no hace nada».
- Como usuario, quiero que los diálogos, el visor de diff, los temas, los paneles y la navegación de mensajes funcionen con las mismas teclas que el rival.
- Como operador, quiero que el servidor responda con la misma forma y semántica que el `serve` del rival en las 195 operaciones, verificado en vivo.
- Como usuario móvil, quiero pairing con QR real, dictado en vivo y reproducción de vídeo, no sólo menciones o transcripción por archivo.

## Requisitos funcionales (EARS)

### Keymap y acciones

- CUANDO se cargue el catálogo de teclas, EL SISTEMA DEBERÁ exponer las **250 acciones** del registro del rival con nombre, descripción y binding por defecto idéntico (incluido `none`).
- CUANDO el usuario remapee una acción en `aflyx.toml`, EL SISTEMA DEBERÁ aplicarla en la TUI y en el diálogo de keybinds sin reiniciar.
- CUANDO se invoque una acción sin tecla por defecto, EL SISTEMA DEBERÁ ejecutarla desde la paleta o el diálogo de keybinds.
- CUANDO una acción no tenga efecto implementable, EL SISTEMA DEBERÁ mostrar un error accionable, nunca silencio.

### TUI — superficies con nombre exacto

- CUANDO el usuario pulse las teclas del rival, EL SISTEMA DEBERÁ: abrir/cerrar el visor de diff (`diff.open`, `gg`, `ctrl+d/u`, `]`/`[`, `n`/`p`, `b`, `s`, `d`, `v`, `f`, `m`), cambiar tema por nombre y modo (`theme.switch`, `theme.switch_mode`, `theme.mode.lock`), enfocar paneles (`pane.focus.left/right`), navegar mensajes (`session.message.*`, `alt+end`), copiar sesión e id (`session.copy`, `session.copy.id`), alternar scrollbar, grouping, thinking y verbosidad, cambiar de directorio de sesión, abrir asides y la cola de prompts, y gestionar el prompt (`prompt.queue`, `prompt.editor`, stash pop/list, limpiar contexto del editor).
- CUANDO se abra el gestor de plugins, la lista de uso, la conexión de proveedor, la lista de variantes o las velocidades, EL SISTEMA DEBERÁ mostrar datos reales y permitir la acción.
- CUANDO el usuario use el terminal, EL SISTEMA DEBERÁ permitir cerrar el panel (`terminal.close`) y alternar el título (`terminal.title.toggle`).
- CUANDO se abra el diálogo de keybinds, EL SISTEMA DEBERÁ listar las 250 acciones con su tecla efectiva.

### Servidor

- CUANDO se comparen las 195 operaciones contra el `serve` del rival, EL SISTEMA DEBERÁ devolver el mismo estado HTTP y la misma forma de payload (claves y tipos) en las operaciones equivalentes, o un error explícito donde el rival no tenga equivalente.
- CUANDO se ejecute `POST /api/ext/telemetry/flush`, EL SISTEMA DEBERÁ enviar la cola OTLP real y devolver el número de spans enviados.

### Multimodal y pairing

- CUANDO el usuario pida emparejar, EL SISTEMA DEBERÁ mostrar un **QR real** generado en el terminal además de la URL.
- CUANDO el usuario dicte en vivo, EL SISTEMA DEBERÁ capturar audio del dispositivo y transcribirlo (con degradación explícita si falta el binario del sistema).
- CUANDO se mencione un vídeo, EL SISTEMA DEBERÁ poder abrirlo en el reproductor del sistema además de extraer el póster.
- CUANDO dos máquinas se emparejen, EL SISTEMA DEBERÁ sincronizar sesiones por TCP directo (paridad funcional; el protocolo no es wire-compatible con iroh).

## Requisitos no funcionales

- Todo el código compila en CI Ubuntu con `cargo fmt --check`, `cargo test --all-targets` y `cargo clippy --all-targets -D warnings`; cero builds locales en Termux.
- Los tests nuevos son de comportamiento (no de existencia de cadenas): cada acción cableada tiene al menos un test que verifica su efecto o su error.
- Sin `unwrap`/`panic!` en producción; sin secretos en logs.
- Los tests que necesiten el binario del rival se omiten con mensaje explícito si `AFLYX_COMPETITOR_BIN` no existe.

## Fuera de alcance (decidido y documentado)

- Compatibilidad wire-level con iroh: se implementa paridad funcional P2P por TCP, no su protocolo.
- macOS/Windows en CI: sólo Linux + Termux por decisión del usuario.
- Telemetría de producto (analytics): no se añade; la telemetría es OpenTelemetry de operaciones, como el rival.

## Criterios de aceptación

- [ ] `action_catalog()` contiene las 250 acciones y un test lo verifica contra la tabla del rival empaquetada en el repo.
- [ ] Cada una de las 80 acciones hoy ausentes tiene entrada de catálogo, binding por defecto y dispatch real (o error accionable).
- [ ] El diálogo de keybinds muestra 250 filas y permite preparar el `settings set` de cualquiera.
- [ ] Los 18 subcomandos CLI y sus flags siguen verdes en el diferencial.
- [ ] El diferencial de API cubre las 195 operaciones y compara estado + claves contra el rival (o documenta la ausencia de equivalente).
- [ ] Pairing muestra QR generado; dictado en vivo y apertura de vídeo tienen prueba de humo con degradación explícita.
- [ ] CI verde en el commit final.

## Preguntas abiertas

- Ninguna que bloquee. Decisiones tomadas: (1) paridad funcional, no wire-level, en P2P; (2) QR sin dependencia externa, generado en Rust; (3) acciones `none` ejecutables por paleta/diálogo.
