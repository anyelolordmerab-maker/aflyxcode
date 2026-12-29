# AflyxCode en Android / Termux

El producto Android es un único ELF nativo ARM64/Bionic: `aflyx`. CLI, TUI y servidor son modos del mismo proceso; no se instala, inicia ni supervisa un daemon separado.

## Instalación y uso

Instala el asset `*-termux-aarch64.tar.zst` de una release validada o compila el target `aarch64-linux-android`. Extrae e instala únicamente `aflyx`, verifica SHA-256 y ejecuta:

```sh
aflyx --help
aflyx
aflyx serve
```

El build debe enlazar con el NDK Android y usar el intérprete Bionic `/system/bin/linker64`. No se acepta proot ni glibc como sustituto. La ejecución bajo QEMU es una comprobación cruzada, no una prueba física del dispositivo.
