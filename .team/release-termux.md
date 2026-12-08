# Termux aarch64 — paso manual antes de publicar una release

GitHub Actions **no** ejecuta Colab: el pipeline validado de Termux nativo corre en la notebook
`GptAflyx.ipynb` y su resultado se entrega al workflow mediante un release de **staging**.
El workflow `.github/workflows/release.yml` falla visiblemente si falta este artefacto; nunca
fabrica ni publica un binario falso.

## Reglas

1. La única notebook válida es `https://colab.research.google.com/drive/1ELGdeNQwABNMsUbA9UF6qBmo2GMyeLqp`.
   Nunca llamar `colab_open()` sin `url`: abre una notebook vacía y borra `/content`.
   Verificar siempre `get_ipynb` → >10 celdas y `metadata.colab.name == GptAflyx.ipynb`.
   Si el MCP está atado a otra notebook, el usuario debe pulsar **Conectar** en la correcta.
2. No instalar ni descargar nada en el teléfono sin autorización explícita. Toda la compilación y
   validación ocurre en Colab; la verificación de abajo ocurre en una estación de trabajo.
3. El artefacto debe ser un ELF aarch64 nativo bionic (`INTERP /system/bin/linker64`), con
   `aflyx` y `aflyxd`; sin Bun/Node embebidos. Los builds del skill usan NDK + Rust
   `aarch64-linux-android` (pthread vive en libc: no emitir `-lpthread`) y validan con
   `qemu-aarch64-static` sobre un rootfs Termux real antes de empaquetar.
4. Ese ELF validado se comprime con zstd y se entrega con su SHA-256. No subir binarios sueltos.

## Contrato exacto que espera el workflow

Release de staging: **`termux-staging`** (configurable con el input `termux_tag`).
Assets, con estos nombres literales:

- `aflyx-termux-aarch64.tar.zst`
- `aflyx-termux-aarch64.tar.zst.sha256`

El `.sha256` puede contener `sha256sum` estándar (`<hash>  <nombre>`) o solo el hash; el job
compara el primer token contra el SHA calculado. El job además:

- extrae el `.tar.zst` y exige los archivos `aflyx` y `aflyxd`;
- comprueba `file` = ELF aarch64 y `readelf -l` = `/system/bin/linker64` para ambos bins;
- recalcula el SHA, renombra el asset a `aflyx-<tag>-termux-aarch64.tar.zst`, genera su
  `.sha256` y lo sube al release final.

## Paso manual

En la notebook (cells de build del pipeline validado), ajustar el nombre de salida:

```bash
# ya dentro del directorio con los ELF validados aflyx y aflyxd
tar -cf - aflyx aflyxd | zstd -T0 -o aflyx-termux-aarch64.tar.zst
sha256sum aflyx-termux-aarch64.tar.zst > aflyx-termux-aarch64.tar.zst.sha256

file aflyx aflyxd                       # ELF 64-bit LSB ..., ARM aarch64
readelf -l aflyx | grep /system/bin/linker64
sha256sum -c aflyx-termux-aarch64.tar.zst.sha256
```

Si el release `termux-staging` no existe, crearlo (en estación de trabajo, con `gh auth` válido):

```bash
gh release create termux-staging \
  --title 'Termux staging (validado)' \
  --notes 'Artefacto aarch64-bionic validado en Colab' \
  aflyx-termux-aarch64.tar.zst aflyx-termux-aarch64.tar.zst.sha256
```

Si ya existe, reemplazar los assets:

```bash
gh release upload termux-staging \
  aflyx-termux-aarch64.tar.zst aflyx-termux-aarch64.tar.zst.sha256 --clobber
```

Verificación del handoff antes de disparar la release:

```bash
gh release view termux-staging --json tagName,assets
gh release download termux-staging -p 'aflyx-termux-aarch64.tar.zst*' --dir verif --clobber
cd verif && sha256sum -c aflyx-termux-aarch64.tar.zst.sha256
zstd -dc aflyx-termux-aarch64.tar.zst | tar -tf -
```

Después, disparar el tag `v*` o `workflow_dispatch` con `publish=true`. Si el artefacto no
está, el job `termux-aarch64 (handoff Colab)` falla con `::error::` y el job `publish` no
llega a ejecutarse: no se publica una release parcial.
