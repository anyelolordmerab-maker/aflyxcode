# AflyxCode

AflyxCode **1.0.0** es el producto independiente construido directamente sobre el vendor Rust modificado. La base de código de origen vendor es **2.4.6**, registrada como metadato de procedencia; todos los crates del producto se versionan como **1.0.0**. El vendor es la única autoridad para CLI, TUI, servidor, sesiones, permisos, herramientas, almacenamiento y ciclo de vida. Las extensiones Aflyx se integran en sus crates; no hay un runtime paralelo.

## Un solo ejecutable

El único ejecutable distribuible es aflyx, compilado desde el paquete Cargo aflyx-cli. El mismo ELF expone CLI, TUI y servidor (aflyx serve). No se instala ni se distribuye un daemon separado.

## Compilar y verificar

```sh
cargo fmt --all --check
cargo metadata --locked --format-version 1
cargo build --locked --release -p aflyx-cli --bin aflyx
```

Android/Termux usa el target aarch64-linux-android, Android NDK y Bionic. No se acepta proot ni glibc como sustituto. La validación funcional del ELF Android se ejecuta en un runner ARM64 nativo dentro de Termux/Bionic, sin QEMU ni emulador. La ejecución en contenedor no sustituye la comprobación final en un dispositivo Termux físico.

## Uso

```sh
aflyx --help
aflyx             # TUI
aflyx serve       # servidor canónico
aflyx debug paths
```

La arquitectura y sus criterios de aceptación están en docs/B0_SINGLE_RUNTIME_ACCEPTANCE.md y docs/ELF_FUNCTIONAL_AUDIT.md. El código legacy fue eliminado del árbol del producto; no existe una copia ejecutable ni una ruta de fallback.

## Seguridad y licencias

Las políticas de ejecución deben revisarse antes de habilitar herramientas con efectos externos. El modo workspace sin backend de aislamiento del kernel es degradado y no equivale a aislamiento fuerte; --require-isolation debe fallar cerrado si no existe un backend utilizable. Se conservan las licencias y atribuciones del vendor en THIRD_PARTY_NOTICES.md y licenses/.
