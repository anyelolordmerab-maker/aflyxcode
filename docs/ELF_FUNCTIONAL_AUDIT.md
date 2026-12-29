# Auditoría funcional del ELF AflyxCode

Estado: **automatización preparada; ejecución pendiente**. Este documento define la evidencia esperada y los límites de lo que se puede afirmar.

## Artefacto auditado

La auditoría principal construye una sola vez el ejecutable vendor-backed:

- Paquete Cargo: aflyx-cli.
- Target binario Cargo: aflyx_cli.
- Nombre de distribución: aflyx.
- Target: aarch64-linux-android.
- NDK: 27.2.12479018.
- API mínima de enlace: 24.
- Intérprete ELF esperado: /system/bin/linker64 (Bionic).

El paquete raíz legacy aflyx se excluye de las pruebas de workspace y del build de producto. El ELF corresponde a aflyx-cli y a las capacidades Aflyx que ya están conectadas a ese CLI. **No demuestra paridad total con los binarios legacy ni que B0 esté cerrado.**

## Workflow principal: elf-audit.yml

Se ejecuta por workflow_dispatch con rama o SHA explícito, o una sola vez cuando el PR B0 pasa explícitamente de Draft a Ready for review (pull_request.ready_for_review). No se activa por push, synchronize ni calendario. El PR permanece Draft durante la implementación.

1. **Proveniencia:** registra el SHA real de checkout, referencia solicitada, Rust, Cargo y host.
2. **Formato:** ejecuta cargo fmt --all --check.
3. **Pruebas host:** una sola invocación cargo test --locked --workspace --exclude aflyx --all-targets --no-fail-fast. Cubre todos los paquetes no-legacy del workspace y sus targets de test con features por defecto. --no-fail-fast permite que Cargo ejecute los demás tests tras fallos de tests; un error de compilación sigue deteniendo esa fase.
4. **Build Android:** compila únicamente aflyx-cli --bin aflyx_cli para aarch64-linux-android, sin compilar los binarios raíz aflyx/aflyxd.
5. **Inspección ELF:** exige ELF64, AArch64, PIE/ET_DYN, intérprete /system/bin/linker64, ausencia de dependencias glibc, guarda cabeceras/tabla dinámica/atributos y calcula SHA-256.
6. **QEMU:** registra QEMU/binfmt para ARM64 y descarga termux/termux-docker:aarch64.
7. **Bionic/Termux:** ejecuta el mismo dist/aflyx dentro del contenedor Termux ARM64. El contenedor ya incluye Bionic, linker y bibliotecas AOSP; la auditoría comprueba /system/bin/linker64 y /system/lib64/libc.so. No monta una segunda imagen sobre /system, evitando ocultar las bibliotecas del propio contenedor.
8. **CLI y servidor reales:** ejecuta --version, --help (exigiendo AflyxCode en la descripción raíz) y debug paths sobre el ELF exacto, con HOME/XDG aislados bajo /tmp. Después arranca aflyx serve --port 0, obtiene la contraseña temporal, comprueba que /api/info rechaza sin credenciales y con contraseña incorrecta, acepta HTTP Basic (usuario aflyx), y verifica el cierre mediante SIGTERM.
9. **TUI real:** abre el mismo ELF sin argumentos en un PTY, envía navegación, cambia el tamaño de terminal, intenta cerrar limpiamente y conserva la transcripción. La prueba comprueba identidad AflyxCode y rechaza el título visible legacy OC |.
10. **Marca:** inventaría coincidencias OpenCode/OC | en el código rastreado y el ELF. Las coincidencias legales, referencias de compatibilidad y nombres legítimos de proveedores se revisan por contexto; no se eliminan indiscriminadamente.
11. **Informe y artefactos:** publica logs sanitizados (sin contraseña de servidor), proveniencia, inspección ELF, SHA-256, salidas CLI, respuesta /api/info, transcripción PTY e inventario de marca, incluso si una etapa posterior falla. El informe indica outcome por gate, Run ID, SHA y duración. Un job final agrega el resultado de ambos jobs y publica PASS solo si los dos terminaron correctamente.

## Workflow ARM64 ampliado: termux-tests.yml

Es un workflow reutilizable llamado como job final por elf-audit.yml, dentro del mismo Run ID. Cross-compila los ejecutables de test de todos los paquetes del workspace excepto el paquete raíz legacy aflyx, genera una lista explícita de ejecutables y los ejecuta secuencialmente en termux/termux-docker:aarch64 bajo QEMU/Bionic.

Esta suite es más amplia y más costosa que el smoke test del ELF. No reconstruye el binario de producto; se ejecuta después de que el ELF haya superado sus gates, para no pagar el coste ARM64 cuando falla una fase anterior.

## Shell y herramientas

Las pruebas de aflyx-tools ejercitan el ShellService vendor. La suite existente cubre captura stdout/stderr, orden de salida, códigos de salida, timeout, terminación, truncamiento, persistencia de captura y eventos de lifecycle. Se añadieron tests para stdin: recepción separada del comando y rechazo previo al spawn cuando supera 1 MiB. El tool rechaza stdin en comandos background o entornos remotos antes de ejecutar hooks o pedir permisos, porque esos transportes no llevan stdin.

Estas pruebas se ejecutan en host en elf-audit.yml y, si el test harness cruza correctamente, también dentro de la suite ampliada termux-tests.yml. No se afirma que un agente real con proveedor remoto haya ejecutado todos los comandos de usuario. Los tests mock, políticas de permisos, allowlists, sandbox, MCP y dispatch se cubren por sus respectivos paquetes; los límites de aislamiento se reportan aparte.

## Cobertura adversarial ya incluida en las suites

La invocación completa del workspace ejecuta, entre otras, estas pruebas existentes:

- CLI/E2E: rechazo y conservación de configuración de servicio inválida; cancelación de ejecución por señal; cancelación de lectura stdin abierta por SIGTERM/SIGINT; streaming de texto/herramientas con proveedor mock; directorio de proceso; token OSC 7577 sin filtración a procesos hijos.
- Seguridad CLI: round-trip de política/contexto; confinamiento rootless de sandbox y ejecución; auditoría/edición de políticas.
- Auth del servidor: credenciales Basic/query, verificación y expiración de tokens, cookies same-origin, desafíos de navegación, códigos de pairing de un solo uso, alcance de file tickets y límites de caché.
- ShellService: orden intercalado stdout/stderr, timeout, terminación por eliminación, orden de eventos killed/deleted, truncamiento de captura, salida UTF-8 incompleta y stdin superior a 1 MiB.

La fase Bionic/QEMU añade pruebas de proceso real sobre el ELF: linker y bibliotecas disponibles, arranque CLI, paths, servidor HTTP, rechazo de peticiones sin contraseña o con contraseña incorrecta, aceptación de credenciales válidas, cierre SIGTERM y TUI en PTY. Los tests no sustituyen un pentest independiente ni validan servicios Android ausentes en Termux Docker.

## Optimización de coste y duración

- La ejecución completa solo corre por dispatch manual o por la transición explícita del PR B0 a Ready for review. Ningún push ni synchronize consume Actions.
- El build/ELF/CLI/TUI corre en un job; el job QEMU reutilizable depende de su éxito. Cada job hace una sola invocación Cargo para sus suites y comparten la caché Rust/NDK.
- El build Android release ocurre una vez; el mismo archivo se inspecciona y ejecuta.
- Swatinem/rust-cache conserva dependencias y artefactos entre ejecuciones.
- actions/cache conserva el NDK 27.2.12479018 por versión; sdkmanager solo lo descarga si falta el linker esperado.
- CARGO_INCREMENTAL=0 evita artefactos incrementales poco útiles en runners efímeros.
- CARGO_BUILD_JOBS=2 limita la presión de compilación; RUST_TEST_THREADS=2 en host y 1 en QEMU reducen la contención durante las suites.
- El NDK se instala sin descargar un Android system image completo.
- Termux Docker ya aporta runtime Bionic; se evita el coste de descargar, convertir, montar y desmontar una segunda imagen.
- La suite ARM64 completa permanece separada y secuencial; no se crea una matriz que multiplique builds. Los tests Shell resuelven sh desde PATH para no asumir /bin/sh, que Termux Docker no proporciona.
- Los límites de tiempo y los artefactos if: always() facilitan el diagnóstico sin repetir runs.

## Interpretación y límites obligatorios

Termux Docker aporta un entorno de paquetes Termux/Bionic y QEMU user-mode permite ejecutarlo en un host x86. No reproduce el kernel Android del dispositivo, SELinux, permisos de aplicación, servicios del framework, ART/Dalvik, APIs Android, restricciones energéticas ni particularidades del fabricante. La documentación de Termux Docker indica expresamente que no incluye componentes del runtime Android como DalvikVM u OpenSLES.

Referencias de infraestructura:
- https://github.com/termux/termux-docker
- https://github.com/termux/termux-docker/blob/master/Dockerfile
- https://github.com/termux/termux-packages/wiki/Termux-execution-environment

Los resultados se informan en tres niveles:

- **Compilación/estructura ELF:** evidencia objetiva del archivo generado.
- **Ejecución Bionic/QEMU:** evidencia del arranque y las superficies CLI/TUI probadas en un runtime Bionic ARM64 emulado.
- **Dispositivo físico Termux:** gate adicional obligatorio antes de declarar compatibilidad completa con Android/Termux.

Un PASS QEMU no autoriza a afirmar “funciona perfectamente en cualquier Android”. El test físico debe ejecutar el artefacto descargado y comprobar --version, --help, arranque/cierre TUI, conexión al servidor local, persistencia, permisos y ejecución de una herramienta Shell permitida.

## Gaps que esta auditoría no cierra

No migra comandos legacy, no retira aflyxd, no completa la migración semántica de sesiones/mensajes, no cifra credenciales ni session_environment, no convierte MCP STDIO en cliente autenticado, no completa la autorización MCP por sesión/Location y no demuestra paridad de cada ruta ext_compat. Esos puntos siguen perteneciendo a la aceptación B0.

## Criterio de reporte

Cada ejecución debe registrar SHA auditado, Run ID, duración total y por etapa, outcome por gate, resumen de tests, errores literales, ID del artefacto, SHA-256 del ELF y tests omitidos/no aplicables. Nunca se llama “PASS funcional completo” a un build que solo compile o a una ejecución QEMU sin prueba física.


## Endurecimiento tras la primera ejecución fallida

La primera ejecución consolidada quedó bloqueada por ShellCheck al analizar el bloque Bionic incrustado en YAML. Para evitar que vuelva a ocurrir:

- El smoke test Bionic y el runner de tests ARM64 se mantienen como scripts POSIX `sh` independientes, montados como solo lectura dentro del contenedor. No se incrustan scripts multilínea dentro de comillas de otro shell.
- ShellCheck valida ambos scripts antes de iniciar las suites; Python valida la sintaxis del test PTY.
- El inventario de marca crea siempre su directorio y distingue ausencia de ELF de una búsqueda sin coincidencias. Un error real de `git grep` no se oculta.
- La suite ARM64 instala Rust antes de registrar versiones, separa mensajes JSON de Cargo de stderr y valida las rutas y permisos de cada ejecutable antes de ejecutarlos.
- La lista de tests vacía es un fallo explícito; los binarios ausentes, rutas inseguras y timeouts se contabilizan como fallos, no como omisiones silenciosas.
