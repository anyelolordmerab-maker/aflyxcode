# AflyxCode

AflyxCode es el producto independiente construido directamente sobre el vendor Rust modificado. El vendor es la única autoridad para CLI, TUI, servidor, sesiones, permisos, herramientas, almacenamiento y ciclo de vida. Las extensiones Aflyx se integran en sus crates; no hay un runtime paralelo.

## Un solo ejecutable

El único ejecutable distribuible es `aflyx`, compilado desde el target `aflyx-cli`. El mismo ELF expone CLI, TUI y servidor (`aflyx serve`). No se instala ni se distribuye un daemon separado.

## Compilar y verificar

```sh
cargo fmt --all --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace --all-targets
cargo build --locked --release -p aflyx-cli --bin aflyx
```

Android/Termux usa el target `aarch64-linux-android`, NDK y Bionic nativo. No se acepta proot ni glibc como sustituto. La auditoría QEMU/Bionic no reemplaza la comprobación final en un dispositivo Termux físico.

## Uso

```sh
aflyx --help
aflyx             # TUI
aflyx serve       # servidor canónico
aflyx debug paths
```

La arquitectura y sus criterios de aceptación están en `docs/B0_SINGLE_RUNTIME_ACCEPTANCE.md` y `docs/ELF_FUNCTIONAL_AUDIT.md`. El código anterior está archivado en `archive/legacy/` y no forma parte del workspace ni del producto.

## Seguridad y licencias

Las políticas de ejecución deben revisarse antes de habilitar herramientas con efectos externos. Se conservan las licencias y atribuciones del vendor en `THIRD_PARTY_NOTICES.md` y `licenses/`.
