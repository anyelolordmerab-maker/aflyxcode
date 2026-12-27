# Política de CI/CD y validación

## Objetivo

Evitar consumo de GitHub Actions no autorizado durante el desarrollo. La
implementación de bloques B0 no ejecuta builds, tests, benchmarks ni workflows.
La validación se realiza una sola vez, de forma consolidada, al cerrar B0 y
cuando exista autorización explícita.

Esta política no reduce los criterios funcionales ni declara que una validación
no ejecutada haya pasado.

## Único punto de entrada

| Workflow | Disparador | Confirmación | Alcance |
|---|---|---|---|
| `verify` | `workflow_dispatch` únicamente | `confirm=true` obligatorio; predeterminado `false` | Formato, análisis estático, cargo check, clippy, suite completa del workspace, binarios y tests Android ARM64/Bionic bajo QEMU |
| `release` | Tag `v*` o despacho manual deliberado | Parámetros de publicación | Artefactos de release; separado de la validación rutinaria |

No se permiten triggers de validación por `push`, `pull_request`, `schedule`
ni `workflow_run`. Los antiguos workflows independientes `preflight` y
`termux-tests` se eliminan para impedir ejecuciones fragmentadas: toda la
validación vive en el único workflow `verify`.

**Importante sobre ramas base:** esta política solo queda efectiva para PRs
cuando se integra en la rama base que define los workflows. Modificar una rama
de trabajo no desactiva los triggers que todavía existan en una rama base
protegida. No se debe modificar directamente una rama protegida para forzar
esta política.

## Autorización y reproducibilidad

- `confirm` tiene valor predeterminado `false`; los jobs solo se ejecutan con
  confirmación afirmativa.
- `ref` debe identificar la rama o SHA exacto. Para una auditoría reproducible,
  usar un SHA inmutable.
- El usuario que despacha `verify` autoriza el consumo de minutos.
- Ningún job inicia otro workflow.
- El job de Termux forma parte de la misma ejecución y no se despacha aparte.
- Una ejecución sin confirmación no valida el código y nunca debe reportarse
  como éxito de calidad.

## Cobertura de la ejecución consolidada

1. `cargo fmt --all --check`.
2. Análisis estático y `cargo check` del workspace mediante
   `.github/scripts/preflight.sh`.
3. `cargo clippy --workspace --all-targets -- -D warnings`.
4. `cargo test --workspace --all-targets --no-fail-fast`.
5. `cargo build --workspace --bins`.
6. Compilación y ejecución de los harness de tests para
   `aarch64-linux-android` dentro del rootfs Termux con QEMU.

Los pasos de calidad continúan aunque falle un paso anterior y producen un
veredicto consolidado. El gate final falla si cualquiera de los dos bloques
(calidad o Termux/Bionic) falla. QEMU no sustituye la aceptación final en un
dispositivo Android/Termux físico ARM64/Bionic.

## Concurrencia, cancelación y coste

- Las validaciones autorizadas se serializan con una única cola pendiente (queue: single); una ejecución activa no se cancela.
- `cancel-in-progress: false`: una ejecución activa no se cancela por otra
  solicitud.
- Se mantienen permisos mínimos `contents: read`.
- Las cachés aceleran, pero no sustituyen compilación ni pruebas.
- Los límites de tiempo se fijan por job para evitar ejecuciones colgadas.

## Seguridad y mantenimiento

- No exponer secretos en logs, argumentos ni artefactos.
- No usar `pull_request_target` para ejecutar código no confiable.
- No cambiar versiones de Actions externas sin revisión específica.
- Los workflows de release conservan sus disparadores deliberados y permisos
  de publicación separados.
- Cambios de CI se realizan en ramas de trabajo y PR; no modificar directamente
  ramas protegidas ni PRs que deban preservarse.

## Operación B0

Durante B0: no ejecutar validaciones, no despachar workflows y no crear PRs que
disparen los workflows automáticos aún presentes en la rama base. Completar
primero el bloque de implementación. Al cierre autorizado, despachar una sola
vez `verify` con `confirm=true` y el SHA exacto del candidato.

## Fuentes oficiales

- [Workflow syntax y filtros de eventos](https://docs.github.com/en/actions/reference/workflows-and-actions/workflow-syntax)
- [Control de concurrencia y cola](https://docs.github.com/en/actions/how-tos/write-workflows/choose-when-workflows-run/control-workflow-concurrency)
- [Construir y probar Rust con GitHub Actions](https://docs.github.com/en/actions/tutorials/build-and-test-code/rust)
- [Límites de GitHub Actions](https://docs.github.com/en/actions/reference/limits)
