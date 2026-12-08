# Plan técnico: plataforma competitiva

> Basado en spec revisada `.team/spec/competitive-platform/spec.md`.

## Enfoque
Cuatro módulos nuevos en el crate `aflyx` y un workflow de CI. Se reutiliza `clap` (ya presente) y `std::process::Command`; no se añaden crates nuevas para que todo funcione offline en el teléfono. El soporte multiplataforma se resuelve en GitHub Actions: compilación nativa por runner y cross-compilación controlada para Linux-aarch64 y Android; Termux usa el pipeline probado de Colab y sube el artefacto a la misma release.

## Módulos
- `tools/port.rs`: `PortCmd` → detecta `rust-anything`, ejecuta `analyze` (o `profile` con `--speed`), parsea la salida y muestra el plan; opción `--json`.
- `tools/reverse.rs`: `ReverseCmd` → si hay herramienta MCP disponible en el entorno, la usa; si no, análisis nativo: magic bytes, ELF/PE/Mach-O headers, símbolos visibles con `nm`/`readelf`/`objdump` si están presentes y `strings` acotado; salida JSON opcional.
- `tools/templates.rs`: `NewCmd` → plantillas embebidas con `include_str!` en `assets/templates/{cli,api,daemon,mcp,tui}`; sustitución de `{{name}}`; crea archivos y ejecuta un test de humo sin red.
- `tools/diffview.rs`: `DiffCmd` → llama `git diff`/`git show`, parsea líneas `@@`, colorea con ANSI y navega con `--hunk N`/`--side-by-side`.
- `aflyx_main.rs`: registrar los subcomandos nuevos.

## CI multiplataforma
- `.github/workflows/release.yml`: matrix nativa `ubuntu-latest`, `macos-13` (x86_64), `macos-14` (aarch64), `windows-latest`; `cargo build --release --target <triple>`; subir `aflyx`/`aflyx.exe` + `.sha256`.
- Linux aarch64: `cross` con target `aarch64-unknown-linux-gnu` (Context7 antes de fijar versión).
- Termux aarch64: reuse de la receta validada (`termux-native-builds`): Colab + NDK/Zig, artefacto `.tar.zst` + `.sha256` a la misma release; sin descargas al teléfono.
- `workflow_dispatch` con `publish=true` para publicar; `tag v*` dispara la release.
- Releases con `softprops/action-gh-release` o `gh release create` desde el propio workflow (verificar versión con Context7).

## Hitos
1. M0: CI multiplataforma + release de prueba con 6 artefactos.
2. M1: `aflyx new` + 5 plantillas con tests.
3. M2: `aflyx port` + `aflyx reverse`.
4. M3: `aflyx diff` con hunks y colores.

## Riesgos y mitigaciones
- `cross` requiere Docker en runners: si falla, usar `gcc-aarch64-linux-gnu` + `CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER`.
- macOS x86_64 en `macos-13` puede retirarse: verificar disponibilidad actual con docs oficiales antes de fijar.
- Binarios Windows: `.exe`, sin dependencias externas; usar el linker por defecto de MSVC.
- No declarar paridad por conteo de comandos: cada módulo con tests y gate.
