# CI y validación real en Termux

## Objetivo

La política separa cuatro clases de comprobación para no confundir emulación con hardware:

1. **Preflight Linux:** formato, análisis estático y cargo check del workspace. Solo manual.
2. **Verify Linux:** suites seleccionadas y compilación de binarios, en cuatro grupos paralelos con caché persistente por grupo. Solo manual.
3. **Android/Bionic build:** compila únicamente el ejecutable de producto aflyx para aarch64-linux-android y publica un artefacto temporal de siete días.
4. **Termux físico:** el artefacto se ejecuta en un dispositivo Android real mediante scripts/termux/device-smoke.sh. No se considera completado hasta ejecutar el script en el teléfono y conservar su resultado.

QEMU/rootfs Termux es auxiliar. La ejecución programada anterior #47 compiló la suite aarch64/Bionic, pero falló antes de ejecutar los tests porque el rootfs QEMU no tenía /system/bin/getprop. No fue un fallo de compilación del producto. El workflow nuevo proporciona un getprop determinista para que termux-exec pueda inicializarse. Eso no simula el runtime completo ni demuestra el comportamiento del teléfono, del kernel Android, del fabricante ni de sus políticas de procesos.

## Política de disparadores

- verify.yml: únicamente workflow_dispatch.
- preflight.yml: únicamente workflow_dispatch.
- termux-tests.yml: únicamente workflow_dispatch; QEMU está desactivado por defecto y exige activar run_qemu.
- No hay ejecución por cada push, apertura/sincronización de PR ni programación diaria en estos tres workflows.
- No se usa cancel-in-progress: true; un run nuevo no cancela una validación activa. queue: max conserva ejecuciones pendientes.
- release.yml mantiene su ciclo de publicación separado.

La validación manual es el control de autorización. No se debe añadir un disparador automático sin revisar coste, alcance y riesgo. En este PR no se generó un run de verify ni checks automáticos: la configuración nueva del workflow elimina el evento pull_request del resultado del PR. No hace falta gastar una ejecución inicial; las ejecuciones nuevas quedan manuales.

## Optimización Rust / Actions

- Cada grupo compila y ejecuta sus suites en el mismo runner y target directory; se elimina la compilación previa --no-run repetida en jobs distintos.
- Se reducen trece jobs a cuatro grupos paralelos: core, runtime, interfaces y binaries. El build de binarios queda en paralelo con las pruebas de interfaces para no alargar la suite principal.
- Cada grupo tiene caché estable independiente. cache-workspace-crates: true conserva artefactos de crates del workspace, excluidos por defecto en rust-cache.
- cache-on-failure: true conserva compilaciones útiles aunque alguna prueba falle.
- mold se instala solo cuando no está presente.
- Se mantienen --locked, límites por comando y reportes de duración.
- Se usa Swatinem/rust-cache, no una caché genérica de todo target sin limpieza.

La primera ejecución automática al abrir el PR de esta política pertenece al workflow anterior de la rama base. Es la única ejecución inicial prevista. No subir commits adicionales a ese PR mientras siga vigente la configuración anterior; una vez aplicado el cambio, los siguientes runs serán manuales.

## Compilar el binario de producto para Termux

1. Abrir Actions → termux-tests → Run workflow.
2. En Use workflow from, seleccionar la rama exacta que se quiere probar (por ejemplo, work/ci-termux-optimization-2026-12-27). El campo ref puede dejarse vacío; en ese caso se usa la rama seleccionada.
3. Dejar run_qemu=false para obtener solo el artefacto; activar QEMU únicamente cuando se necesite esa comprobación adicional.
4. Descargar aflyx-product-termux-aarch64.
5. Transferir el ejecutable aflyx al teléfono y verificarlo:

```sh
sha256sum -c SHA256SUMS
readelf -l ./aflyx | grep '/system/bin/linker64'
```

El workflow compila explícitamente --bin aflyx. No fusiona, renombra ni sustituye aflyxd ni otros ejecutables del vendor. El empaquetado final del producto se decide en su bloque arquitectónico propio.

## Prueba funcional en el teléfono

En Termux instala herramientas auxiliares si faltan:

```sh
pkg update
pkg install curl binutils
```

Desde la raíz del checkout que contiene el script:

```sh
bash scripts/termux/device-smoke.sh /ruta/al/artefacto/aflyx
```

La prueba comprueba:

- ARM64, nivel Android y cargador ELF Bionic /system/bin/linker64;
- aflyx --version, ayuda general, ayuda de run y serve, y listado de temas;
- arranque real del servidor en loopback con puerto efímero;
- autenticación HTTP correcta y rechazo de contraseña incorrecta;
- consulta autenticada del estado y listado de sesiones por HTTP;
- conexión del CLI al servidor y lectura de la sesión creada;
- apagado/reinicio del servidor, disponibilidad de la API y reconexión del CLI.

No se expone el servidor fuera de 127.0.0.1. Los datos se escriben en un HOME temporal y se eliminan al terminar. Para conservar logs:

```sh
AFLYX_SMOKE_KEEP=1 bash scripts/termux/device-smoke.sh /ruta/al/artefacto/aflyx
```

Para ejecutar además pruebas unitarias Rust nativas en el teléfono (más consumo de CPU, RAM, almacenamiento y batería):

```sh
AFLYX_RUN_CARGO_TESTS=1 AFLYX_CARGO_BUILD_JOBS=2 \
  bash scripts/termux/device-smoke.sh /ruta/al/artefacto/aflyx
```

Las pruebas unitarias requieren el código fuente, Cargo y dependencias disponibles en Termux. El smoke test funcional no necesita compilar en el teléfono.

## Interpretación de resultados

- Linux verify/preflight: evidencia de compilación y tests en Linux.
- Android cross-build: evidencia de generación de ELF Android ARM64 con linker Bionic.
- QEMU: evidencia auxiliar dentro del rootfs emulado.
- Termux físico: evidencia del dispositivo concreto donde se ejecutó el script.

No afirmar compatibilidad con todos los Android/Termux basándose en un único teléfono. Registrar commit SHA, versión Android, arquitectura, versión Termux, versión Rust cuando aplique, duración, pruebas pasadas/fallidas y logs. No ocultar fallos mediante reintentos automáticos; cualquier retry debe identificarse como flaky y conservar el primer fallo.


## Referencias técnicas

- GitHub Actions: concurrencia, cancelación y colas: https://docs.github.com/en/actions/how-tos/write-workflows/choose-when-workflows-run/control-workflow-concurrency
- GitHub Actions: sintaxis de workflows y workflow_dispatch: https://docs.github.com/en/actions/reference/workflows-and-actions/workflow-syntax
- Swatinem/rust-cache: claves, cache-workspace-crates y cache-on-failure: https://github.com/Swatinem/rust-cache
- Termux Docker: limitaciones del rootfs respecto a servicios Android: https://github.com/termux/termux-docker
- Termux Dockerfile: /system es un enlace a $PREFIX/opt/aosp: https://github.com/termux/termux-docker/blob/master/Dockerfile
- Termux execution environment: ejecución nativa Android/Bionic y linker del sistema: https://github.com/termux/termux-packages/wiki/Termux-execution-environment
