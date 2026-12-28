# Auditoría funcional del ELF AflyxCode

Estado: **automatización preparada; ejecución pendiente**. Este documento define qué evidencia genera .github/workflows/elf-audit.yml y qué no se debe inferir de ella.

## Objetivo y artefacto auditado

La auditoría construye una sola vez el ejecutable vendor-backed:

- Paquete Cargo: aflyx-cli.
- Target binario Cargo: aflyx_cli.
- Nombre de distribución: aflyx.
- Target: aarch64-linux-android.
- NDK: 27.2.12479018.
- API mínima de enlace: 24.
- Intérprete ELF esperado: /system/bin/linker64 (Bionic).

El paquete raíz legacy (aflyx, aflyxd) no se selecciona. Por eso el resultado demuestra el estado del CLI vendor integrado y las extensiones que ya están conectadas a él; **no demuestra paridad total con todas las funciones del CLI legacy ni que B0 esté cerrado**.

## Secuencia de aceptación

La auditoría es un único job serializado. Tiene dos vías de activación controladas: workflow_dispatch y un único evento pull_request.ready_for_review para el PR B0 dirigido a integration3. No se activa por push, synchronize ni calendario. El PR se mantiene Draft hasta cerrar B0; al marcarlo Ready for review se ejecutará una sola vez.

1. **Proveniencia:** fija el SHA real de checkout y registra Rust, Cargo y host.
2. **Formato:** cargo fmt --all --check.
3. **Pruebas funcionales host:** una sola invocación cargo test --locked --all-targets para aflyx-cli, aflyx-tui, aflyx-runtime, aflyx-server, aflyx-tools, aflyx-mcp, aflyx-plugin y aflyx-orchestration. Esto incluye los tests de integración existentes de CLI/TUI/runtime/server y las pruebas de ShellService, bajo las features por defecto; no equivale a una matriz --all-features ni sustituye pruebas de dispositivo. --no-fail-fast hace que Cargo continúe con los demás targets tras fallos de tests para acumular evidencia.
4. **Build release Android:** compila únicamente aflyx-cli --bin aflyx_cli para aarch64-linux-android, sin compilar los binarios legacy del workspace.
5. **Inspección ELF:** exige ELF64, AArch64, PIE/ET_DYN, intérprete Bionic, ausencia de dependencias glibc y calcula SHA-256. Conserva cabeceras ELF y tabla dinámica.
6. **Runtime Bionic realista:** instala una imagen de sistema Android 9 ARM64, extrae su linker64 y bibliotecas de sistema, registra QEMU/binfmt y monta esos archivos en termux/termux-docker:aarch64. No se finge que el NDK contiene el linker dinámico de Android: el NDK aporta compilador/sysroot; el linker de ejecución procede de la imagen Android.
7. **CLI en el ELF exacto:** ejecuta dist/aflyx --version y dist/aflyx --help dentro del entorno ARM64/Bionic/QEMU. No ejecuta una recompilación distinta ni un binario host.
8. **TUI en PTY:** ejecuta el mismo dist/aflyx sin argumentos dentro de una terminal pseudo-TTY, envía navegación, cambia el tamaño de terminal, intenta salir limpiamente y conserva la transcripción. La prueba exige que la interfaz exponga la identidad AflyxCode.
9. **Auditoría de marca:** inventaría coincidencias OpenCode y títulos legacy del tipo OC | en CLI/TUI y en el binario. No falla por coincidencias legales o por los nombres legítimos de proveedores OpenCode Zen/Go; cada coincidencia debe revisarse por contexto.
10. **Evidencia:** publica binario, SHA-256, proveniencia, cabeceras ELF, dependencias, smoke CLI, transcripción PTY e inventario de marca, incluso si una etapa funcional falla después de haber generado evidencia.

## Qué cubre Shell y ejecución de herramientas

Los tests de aflyx-tools ejercitan la implementación vendor de ShellService. La suite existente incluye captura de stdout/stderr, preservación del orden de salida, códigos de salida, timeout, terminación por eliminación, truncamiento de salida, persistencia de captura y orden de eventos de lifecycle. Se añadieron pruebas explícitas para stdin: recepción separada del comando y rechazo previo al spawn cuando supera 1 MiB. El test consolidado de todos los paquetes no-legacy del workspace ejecuta estas pruebas en el host.

Esto no debe confundirse con un test de agente completo contra un proveedor remoto real. Para reproducibilidad, la auditoría no usa credenciales de proveedores ni ejecuta comandos arbitrarios del usuario. La cobertura de permisos, allowlists, sandbox, MCP y dispatch se evalúa mediante los tests existentes de los crates correspondientes y los escenarios mock incluidos en la suite; las limitaciones de aislamiento se mantienen como hallazgos separados. No se afirma que cada combinación de proveedor/modelo o cada flujo de usuario se ejecute en el dispositivo emulado.

## Optimización de tiempo y minutos

- Un job evita recompilar las mismas dependencias en varios runners paralelos.
- Una sola invocación de tests host cubre todos los paquetes seleccionados.
- El build Android release se hace una vez y el mismo archivo se inspecciona y ejecuta.
- Swatinem/rust-cache comparte caché de dependencias/artefactos entre ejecuciones de esta auditoría; Cargo.lock y la versión de Rust forman parte de la identidad de caché.
- CARGO_INCREMENTAL=0 evita guardar artefactos incrementales que no aportan valor a un runner efímero.
- CARGO_BUILD_JOBS=2 limita la presión de CPU/memoria en el runner estándar.
- No hay matrices por target, jobs duplicados ni triggers por push.
- El workflow tiene timeout global y timeout para la suite de pruebas, y conserva artefactos parciales para diagnóstico.

La descarga de la imagen Android/QEMU añade coste fijo; se realiza después de los tests y del build, para que un fallo temprano no pague esa etapa.

## Interpretación y límites obligatorios

QEMU user-mode + Termux Docker permite ejecutar el ELF ARM64 con Bionic y probar la superficie CLI/TUI sin un teléfono conectado. No reproduce el kernel Android del dispositivo, SELinux, permisos de aplicación, servicios del framework, ART/Dalvik, APIs Android, restricciones energéticas ni particularidades del fabricante. La propia imagen Termux Docker declara que no contiene componentes del runtime Android como DalvikVM y OpenSLES.

Por tanto, el resultado se reporta en tres niveles distintos:

- **Compilación/estructura ELF:** evidencia objetiva del archivo generado.
- **Ejecución Bionic/QEMU:** evidencia de arranque y comportamiento básico del ELF bajo un runtime Bionic ARM64 emulado.
- **Dispositivo físico Termux:** gate adicional obligatorio antes de declarar compatibilidad Android/Termux completa.

Un PASS de QEMU no autoriza a afirmar “funciona perfectamente en cualquier Android”. El test físico debe ejecutar el artefacto descargado y verificar al menos --version, --help, arranque/cierre de TUI, conexión al servidor local, persistencia, permisos y ejecución de una herramienta shell permitida.

## Gaps que esta auditoría no cierra

Esta auditoría no migra comandos legacy, no retira aflyxd, no completa la migración semántica de sesiones/mensajes, no cifra credenciales ni session_environment, no convierte MCP STDIO en cliente autenticado, no completa la autorización MCP por sesión/Location y no demuestra paridad de cada ruta ext_compat. Esos puntos siguen perteneciendo a la aceptación B0 y deben seguir visibles en la matriz de pendientes.

## Criterio de reporte

El informe de cada ejecución debe incluir SHA auditado, Run ID, duración total y por etapa, resultado de cada gate, número de tests, errores literales, artifact ID, SHA-256 del ELF, y cualquier test omitido/no aplicable. Nunca se debe llamar “PASS funcional completo” a un build que solo compile o a una ejecución QEMU sin prueba física.
