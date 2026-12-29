# Instalación de AflyxCode en Termux

AflyxCode se distribuye como un único ELF ARM64/Bionic: `aflyx`. CLI, TUI y servidor son modos del mismo ejecutable; no hay daemon separado.

## Instalar un build validado

```sh
bash scripts/install-termux.sh target/aarch64-linux-android/release
export PATH="$HOME/.local/aflyxcode/bin:$PATH"
aflyx --help
aflyx                 # TUI
aflyx serve           # servidor canónico
```

El instalador conserva versiones anteriores para rollback, pero instala y verifica solo `bin/aflyx`. El SHA-256 queda junto al ejecutable.

## Actualizar

```sh
bash scripts/upgrade-termux.sh
```

La actualización descarga el asset Termux de la última release, verifica el checksum, instala el ELF único y restaura la versión anterior si falla `aflyx --version`.

La auditoría QEMU/Bionic no sustituye la validación final en un dispositivo Android/Termux físico.
