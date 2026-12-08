# CI de release — resumen T1

Workflow: `.github/workflows/release.yml`. Genera y publica 6 artefactos verificables para
`aflyx` y `aflyxd` con sus `.sha256`. El job `publish` solo corre si los 6 artefactos pasaron
su verificación; si falla uno, no se publica nada.

## Decisiones y versiones verificadas

Consultado con Context7 + GitHub Releases API el 2026-12-08:

| Acción | Versión usada | Motivo |
|---|---|---|
| `actions/checkout` | `@v7` | v7.0.1 es la última estable |
| `actions/upload-artifact` | `@v7` | v7.0.2; `if-no-files-found: error` |
| `actions/download-artifact` | `@v8` | v8.0.2; `pattern` + `merge-multiple` |
| `softprops/action-gh-release` | `@v3` | v3.0.5; `fail_on_unmatched_files` |
| `dtolnay/rust-toolchain` | `@stable` | instala el target de cada matriz |

Los labels `macos-13`/`macos-14` ya no existen en la documentación oficial de runners (2026).
Se usan `macos-15-intel` (x86_64) y `macos-15` (arm64), que producen los targets pedidos
`x86_64-apple-darwin` y `aarch64-apple-darwin`.

Otras decisiones: `cargo build --release --locked --bins --target <triple>` sobre el SHA exacto
del tag; `gcc-aarch64-linux-gnu` como linker y `CC`/`AR` para el C de `rusqlite` (bundled);
verificación de arquitectura con `file` (PE `MZ` en Windows); `.sha256` generado con
`sha256sum`/`shasum -a 256` y verificado dentro del job.

## Cómo disparar

El workflow debe estar mergeado en la rama desde la que se crea el tag.

```bash
git tag v0.1.0
git push origin v0.1.0          # publica release v0.1.0
```

`workflow_dispatch` (pestaña Actions → *release* → *Run workflow*):

- `publish=false` (por defecto): compila y deja los 5 artefactos nativos como artefactos del
  run. No crea release.
- `publish=true`: exige `tag` con formato `v*` **existente**; compila ese commit, exige el
  artefacto Termux y publica.
- `termux_tag`: release de staging del que se toma el artefacto validado (por defecto
  `termux-staging`).

## Los 6 artefactos

Para `vX.Y.Z` (en dispatch sin tag, `ci-<run_id>`):

| Plataforma | Runner / target | Asset | Dentro |
|---|---|---|---|
| linux-x86_64 | ubuntu-latest / x86_64-unknown-linux-gnu | `aflyx-vX.Y.Z-linux-x86_64.tar.gz` | `aflyx`, `aflyxd` |
| linux-aarch64 | ubuntu-latest / aarch64-unknown-linux-gnu + gcc-aarch64 | `aflyx-vX.Y.Z-linux-aarch64.tar.gz` | `aflyx`, `aflyxd` |
| macos-x86_64 | macos-15-intel / x86_64-apple-darwin | `aflyx-vX.Y.Z-macos-x86_64.tar.gz` | `aflyx`, `aflyxd` |
| macos-aarch64 | macos-15 / aarch64-apple-darwin | `aflyx-vX.Y.Z-macos-aarch64.tar.gz` | `aflyx`, `aflyxd` |
| windows-x86_64 | windows-latest / x86_64-pc-windows-msvc | `aflyx-vX.Y.Z-windows-x86_64.zip` | `aflyx.exe`, `aflyxd.exe` |
| termux-aarch64 | handoff Colab → `termux-staging` | `aflyx-vX.Y.Z-termux-aarch64.tar.zst` | `aflyx`, `aflyxd` (bionic) |

Cada asset tiene `<asset>.sha256` con formato `sha256sum`. Paso manual de Termux:
`.team/release-termux.md`.

## Verificación

```bash
gh release view vX.Y.Z --json assets --jq '.assets[].name'   # 12 líneas: 6 + 6 .sha256
gh release download vX.Y.Z --dir verif --clobber
cd verif
sha256sum -c *.sha256
file aflyx aflyxd                       # tras extraer cada tar.gz / zip / tar.zst
```

Comprobaciones específicas: en Linux aarch64 esperar `ELF ... ARM aarch64`; en macOS,
`Mach-O 64-bit executable`; en Windows, cabecera `MZ`; en Termux, además
`readelf -l aflyx | grep /system/bin/linker64`.

## Estado y limitaciones

- No se ejecutó el workflow localmente: requiere el repositorio en GitHub. Este checkout no
  tiene `remote` configurado, así que no se pudo hacer `push` de tag ni ver un run real.
- Colab no se puede disparar desde Actions sin credenciales/runtime; el artefacto Termux se
  entrega a mano a `termux-staging` y el job falla en rojo si no está. **Nunca** se publica un
  binario falso ni una release incompleta.
- No se descargó nada en el teléfono.
- No se tocaron `crates/` ni `Cargo.toml`.
