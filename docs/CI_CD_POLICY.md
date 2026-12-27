# Política de CI/CD y validación

## Objetivo

Mantener controles de calidad útiles sin consumir minutos de GitHub Actions por
cada commit, apertura de PR o sincronización de ramas. Ninguna suite de desarrollo
o Termux debe ejecutarse sin una acción manual explícita y una confirmación
afirmativa.

Esta política no reduce los criterios funcionales de las pruebas existentes ni
declara que una validación no ejecutada haya pasado.

## Modelo de autorización

| Workflow | Disparador | Confirmación | Alcance |
|---|---|---|---|
| `preflight` | `workflow_dispatch` | `confirm=true` | Formato, análisis estático y `cargo check` del ref indicado |
| `verify` | `workflow_dispatch` | `confirm=true` | Suite de pruebas seleccionadas y compilación de binarios |
| `termux-tests` | `workflow_dispatch` | `confirm=true` | Compilación cruzada y ejecución QEMU del ref indicado |
| `release` | Tag `v*` o despacho manual | Según parámetros de publicación | Artefactos de release; no es una suite rutinaria |

No hay triggers por `push`, `pull_request`, `schedule` ni `workflow_run`
para los tres workflows de validación. Crear o actualizar una rama/PR no debe
iniciar esas suites una vez que esta política esté integrada en la rama base.

### Confirmación y ref

- `confirm` tiene valor predeterminado `false`; el job queda omitido si no se
  marca explícitamente.
- `ref` identifica la rama o SHA que se valida. Para auditorías reproducibles,
  se recomienda SHA inmutable.
- El usuario que despacha el workflow es quien autoriza el consumo de minutos.
- Las validaciones no se disparan unas a otras: completar `verify` no inicia
  Termux automáticamente.

## Concurrencia y cancelaciones

Los workflows autorizados se serializan por tipo y utilizan `queue: max`.
Una ejecución en curso no se cancela por la llegada de otra; las ejecuciones
pendientes esperan en cola. GitHub admite hasta 100 ejecuciones pendientes por
grupo; superar ese límite provoca rechazo, por lo que la cola debe vigilarse.
No se usa `cancel-in-progress: true` en suites costosas.

## Optimización de verify

### Cambios de estructura

- Se consolidan los targets de pruebas de `aflyx-cli` en un solo shard.
- Se consolidan los filtros de pruebas de `aflyx-tui` en un solo shard.
- Se conserva el job de compilación de binarios del workspace: las pruebas no
  sustituyen la comprobación de los ejecutables.
- `fail-fast: false` se conserva para obtener el conjunto de resultados y no
  ocultar errores de otros shards.
- Se mantienen los comandos y filtros de pruebas preexistentes; no se amplía ni
  reduce silenciosamente el alcance funcional.

### Caché Rust

Cada shard utiliza una clave `shared-key` propia y guarda su propio `target/`.
La configuración anterior compartía una clave entre todos los shards y solo
permitía guardar al job `server`; eso no conservaba de forma independiente los
artefactos compilados por los demás shards. `preflight` tiene una caché separada
y de solo lectura para no mezclar los artefactos de `cargo check` con los de tests.

La caché acelera ejecuciones posteriores, pero no se considera garantía de
reproducibilidad ni sustituto de compilación. Se vigilarán tamaño, tasa de hit,
evicciones y tiempo de restauración. Si el almacenamiento crece demasiado, se
ajustarán grupos y directorios de caché usando métricas, no con suposiciones.

### Línea base observada

En la ejecución `verify #76` (27-12-2026), se observaron 13 jobs y una duración
de pared aproximada de 5 min 41 s. Entre los tiempos de compilación registrados:
backend ~3 min 18 s, CLI ~3 min 30 s, server ~2 min 37 s y workspace bins
~4 min 38 s. El job de binarios no se elimina porque valida un artefacto distinto
al harness de tests.

Estos valores son una línea base de una sola ejecución, no un benchmark
estadístico. Tras una ejecución autorizada con la nueva política se compararán
tiempo de pared, suma de minutos de runner, caché hit/miss, tiempo de checkout,
instalación y compilación por job, y resultados de pruebas.

## Termux y Android

La suite QEMU deja de ejecutarse por programación diaria o como consecuencia
automática de `verify`. Solo se inicia con despacho manual y confirmación. QEMU
es una comprobación de compatibilidad útil, pero no reemplaza la aceptación en
un dispositivo Android/Termux físico ARM64/Bionic.

## Seguridad y mantenimiento

- Mantener `permissions: contents: read` como mínimo para validaciones.
- No exponer secretos en logs, argumentos ni artefactos.
- No usar `pull_request_target` para ejecutar código no confiable.
- Revisar versiones y SHA de Actions externas en una tarea separada; no cambiar
  versiones por intuición.
- Los workflows de release conservan sus disparadores deliberados y permisos
  de publicación separados.
- Cambios de política se hacen mediante rama y PR; no modificar directamente
  ramas protegidas o existentes.

## Procedimiento operativo

1. Ejecutar `preflight` con `confirm=true` sobre el SHA candidato.
2. Corregir los errores antes de consumir la suite completa.
3. Ejecutar `verify` con `confirm=true` sobre el mismo SHA.
4. Ejecutar `termux-tests` solo cuando el cambio afecte compatibilidad Android
   o cuando la aceptación de plataforma lo requiera, siempre con confirmación.
5. Registrar SHA, run URL, duración, minutos de runner, cache hit/miss y
   conclusiones. No declarar éxito a partir de jobs omitidos o no ejecutados.

## Fuentes oficiales

- [Workflow syntax y filtros de eventos](https://docs.github.com/en/actions/reference/workflows-and-actions/workflow-syntax)
- [Control de concurrencia y cola](https://docs.github.com/en/actions/how-tos/write-workflows/choose-when-workflows-run/control-workflow-concurrency)
- [Construir y probar Rust con GitHub Actions](https://docs.github.com/en/actions/tutorials/build-and-test-code/rust)
- [Límites de GitHub Actions](https://docs.github.com/en/actions/reference/limits)
