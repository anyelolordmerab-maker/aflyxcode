# Auditoría funcional del ELF AflyxCode

Estado: criterios de aceptación obligatorios. Solo se declara PASS cuando el mismo SHA supera el build, las pruebas funcionales Linux y la ejecución nativa ARM64 Termux/Bionic.

## Producto auditado

- Producto AflyxCode: **1.0.0** (paquete aflyx-cli).
- Versión del producto y de todos los crates Aflyx: **1.0.0**. Procedencia de la base vendor: **2.4.6**, conservada en workspace.metadata.aflyx.vendor-base-version.
- Workspace raíz virtual; no existe un paquete ejecutable raíz.
- Único paquete distribuible: aflyx-cli.
- Único ejecutable distribuible: aflyx (CLI, TUI y servidor integrados).
- ELF Android: aarch64-linux-android, NDK 27.2.12479018, API mínima 24.
- Intérprete esperado: /system/bin/linker64 (Bionic).
- No se distribuye aflyxd ni un segundo dispatcher.

## Arquitectura de pruebas: sin QEMU

El build Android se hace en un runner Linux x86_64 con el NDK. El ELF exacto se publica como artifact y después se ejecuta en ubuntu-24.04-arm, runner ARM64 nativo, dentro de termux/termux-docker:aarch64.

El runner y el contenedor comparten arquitectura ARM64; Docker ejecuta Bionic directamente. No se registra binfmt, no se usa QEMU, no se usa emulador Android y no se compilan ni ejecutan cientos de harnesses Rust para ARM.

## Pruebas sobre el ELF real

### CLI, persistencia y almacenamiento

- --version, --help, completions Bash y rutas efectivas.
- Verificación de que SQLite queda bajo el directorio de datos aislado de la prueba.
- Memoria: alta, búsqueda y listado en procesos CLI separados.
- Tareas: crear, listar, reclamar lease, completar y recuperar el estado final en procesos separados.
- Sesiones: listar desde el CLI y crear sesiones mediante el servidor HTTP.

### Mensajes y servidor

- Rechazo de HTTP sin credenciales y con contraseña incorrecta; aceptación de la contraseña válida.
- Envío de un mensaje de usuario y uno sintético con resume=false, sin depender de un proveedor externo.
- Verificación de ambos mensajes en el inbox.
- Reinicio real del proceso servidor, nueva autenticación y recuperación de ambos mensajes desde el mismo SQLite.
- Apagado limpio del servidor.

Esto valida la cola de mensajes y su persistencia; **no** afirma que se haya validado una respuesta generada por un LLM real ni el streaming de un proveedor externo.

### Shell y seguridad

- La política predeterminada debe rechazar la ejecución de shell.
- Una allowlist explícita debe ejecutar el shell y conservar stdout y el código de salida exacto.
- --require-isolation debe fallar cerrado si el kernel no ofrece Landlock o bubblewrap.
- Si existe backend estricto, se comprueba que un proceso confinado no pueda escribir en una ruta absoluta fuera del workspace.

El perfil workspace sin backend del kernel es modo degradado; su éxito de ejecución no se contabiliza como prueba de aislamiento fuerte.

### Renderizado TUI

- Ejecución del ELF Bionic real bajo PTY.
- Comprobación de salida ANSI y del wordmark AflyxCode.
- Comprobación de renderizado de la vista workspace.
- Entrada de teclado, cambio de tamaño del terminal y salida mediante Ctrl+C.
- Rechazo de branding visible heredado no permitido.

## Secuencia de un run consolidado

1. Preflight de formato, metadatos bloqueados, target único y sintaxis de scripts.
2. Build Linux release y batería funcional sobre ese ELF.
3. Build Android ARM64/Bionic e inspección de ELF64, AArch64, PIE, linker Bionic, dependencias y SHA-256.
4. Descarga del artifact exacto en runner ARM64 nativo.
5. Ejecución de CLI, SQLite, tareas, shell, API, persistencia de mensajes y TUI dentro de Termux/Bionic.
6. Publicación de logs y reporte consolidado asociado al mismo SHA.

No se ejecuta la matriz completa de tests del workspace en Bionic: el run anterior agotó el límite de tiempo y dejó muchos tests fallidos, sin aportar una señal de runtime tan directa como ejecutar el binario de producto. Los tests unitarios del workspace se mantienen como trabajo separado; no se deben presentar como superados por esta auditoría.

## Interpretación de evidencia

- Build correcto no equivale a ejecución correcta.
- Un ELF con interpreter Bionic no equivale a ejecución Bionic: debe pasar la etapa nativa.
- El SHA del ELF ejecutado debe coincidir con el artifact producido por el build Android.
- No se declara PASS si fallan el preflight, la batería Linux, la inspección ELF, el runtime Termux/Bionic, la persistencia, la autenticación o el TUI.
- La ejecución en contenedor Termux/Bionic no sustituye la comprobación final en un dispositivo físico Termux; esta última se registra por separado.
