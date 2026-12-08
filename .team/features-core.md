# Features core — competitive platform (T4, T6, T7)

Módulos nuevos bajo `crates/aflyx/src/tools/` (registro en `aflyx_main.rs` / `cli.rs` pendiente de aplicar por el orquestador). Sin crates nuevas: `std` + `anyhow`/`thiserror`/`serde`/`serde_json` ya presentes. Sin `unwrap`/`expect` en producción, sin tocar `Cargo.toml`, `Cargo.lock` ni `aflyx_main.rs` en este commit.

## T4 — `crates/aflyx/src/tools/templates.rs`

- `pub struct NewCmd`
  - `pub fn run(name: &str, template: &str) -> anyhow::Result<()>` — firma pedida; imprime la ruta creada.
  - `pub fn create(name: &str, template: &str, base: &Path) -> anyhow::Result<PathBuf>` — **devuelve la ruta creada**; es la que llama `run`.
- `pub const TEMPLATE_NAMES: [&str; 5] = ["cli", "api", "daemon", "mcp", "tui"]`
- `pub fn render(source: &str, name: &str) -> String` — sustituye `{{name}}`.
- `pub enum TemplateError` (tipado, `thiserror`): `UnknownTemplate`, `InvalidName`, `AlreadyExists`, `FileExists`, `BadBaseDir`, `Io`, `SmokeFailed`.
- Cinco plantillas embebidas con `include_str!` desde `crates/aflyx/assets/templates/{cli,api,daemon,mcp,tui}/`; cada una con `Cargo.toml`, `src/main.rs`, `.gitignore`, `README.md`, `tests/smoke.rs`. Proyectos generados sin dependencias, listos para `cargo test --offline`.
- Validación de nombre (`^[A-Za-z_][A-Za-z0-9_-]*$`, ≤64), rechazo de directorio no vacío, escritura con `create_new(true)` y limpieza de lo ya escrito si falla. Test de humo: `cargo test --offline --quiet --manifest-path <destino>/Cargo.toml` con `CARGO_NET_OFFLINE=true`.
- Tests: render, las 5 plantillas sin placeholders, nombres/plantillas inválidos, rechazo a sobrescritura (directorio y archivo) con limpieza.

## T6 — `crates/aflyx/src/tools/port.rs`

- `pub struct PortCmd { pub path: PathBuf, pub output: Option<PathBuf>, pub workload: Vec<String>, pub speed: bool, pub json: bool }`
  - `pub fn new(path: impl Into<PathBuf>, output: Option<PathBuf>, workload: Vec<String>, speed: bool, json: bool) -> Self`
  - `pub fn run(&self) -> anyhow::Result<()>` — imprime texto o **un único JSON válido** con `--json`.
- `pub enum PortError` (tipado): `NotInstalled`, `MissingPath`, `Failed { cmd, code, detail }`, `MissingWorkload`, `BadReport`, `Io`.
- Detecta `rust-anything` en `PATH` (comprobando bit ejecutable); si falta: `rust-anything no está en PATH; instálalo con: cargo install rust-anything && rust-anything setup`.
- Comandos ejecutados: `rust-anything analyze <ruta> -o <salida>` (plan legible), `rust-anything analyze <ruta> --json [-o <salida>]` (datos), y con `--speed`: `rust-anything profile <ruta> [--json] -- <workload>`. Errores de ejecución incluyen código, stderr y la sugerencia `rust-anything doctor`.
- Muestra/serializa `start_here`, `keep` y `blocked` (id, ola, prioridad y motivo de `notes`), además de resumen, avisos, ruta del plan y perfil.
- Tests: parseo/formatos, error accionable sin binario, `--speed` sin workload, y end-to-end con stub de `rust-anything` en `PATH` (JSON y humano).

## T7 — `crates/aflyx/src/tools/reverse.rs`

- `pub struct ReverseCmd { pub path: PathBuf, pub json: bool }`
  - `pub fn new(path: impl Into<PathBuf>, json: bool) -> Self`
  - `pub fn run(&self) -> anyhow::Result<()>`
  - `pub fn analyze(&self) -> anyhow::Result<Analysis>`
- `pub enum FileKind { Elf, Pe, MachO, Zip, Wasm, Unknown }` (`label()`), `pub struct ToolFinding`, `pub struct Analysis` (Serializa; `to_json()`, `render_human()`), `pub enum ReverseError`.
- Magic bytes y cabeceras mínimas: ELF (clase, endian, `e_machine`, tipo), PE (`e_lfanew` → `PE\0\0`, machine, PE32/PE32+, secciones), Mach-O (32/64, endian, CPU, fat), ZIP (variante/versión), WASM (versión).
- `file`, `readelf -h` y `nm -D` (sólo ELF) se intentan sólo si están en `PATH`; fallos se degradan a `ToolFinding { ok: false }` sin abortar. Lectura limitada a 8 MiB.
- Strings ASCII imprimibles: longitud ≥6, máx. 200, deduplicados. `--json` imprime `Analysis` completo vía `serde_json`.
- Tests: ELF real (`current_exe()`), archivo temporal de texto, firmas sintéticas de los 5 formatos, límites de strings y validez del JSON.

## Snippet de registro (aplicar en `aflyx_main.rs` y `cli.rs`)

```rust
// crates/aflyx/src/aflyx_main.rs — añadir junto a `mod cli; mod client;`
mod tools;
```

```rust
// crates/aflyx/src/cli.rs — dentro de `enum Command`
    /// Create a new project from an embedded template.
    New {
        name: String,
        #[arg(long, default_value = "cli", value_parser = ["cli", "api", "daemon", "mcp", "tui"])]
        template: String,
    },
    /// Plan a port to Rust with rust-anything (requires `cargo install rust-anything && rust-anything setup`).
    Port {
        path: PathBuf,
        #[arg(long)]
        output: Option<PathBuf>,
        #[arg(long)]
        speed: bool,
        #[arg(long)]
        json: bool,
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        workload: Vec<String>,
    },
    /// Identify a binary and extract basic metadata and printable strings.
    Reverse {
        path: PathBuf,
        #[arg(long)]
        json: bool,
    },
```

```rust
// crates/aflyx/src/cli.rs — en `pub async fn run()`, ANTES de `ApiClient::from_env(...)`
    let args = Args::parse();
    // Estos tres comandos son locales: no necesitan servidor ni token.
    match &args.command {
        Command::New { name, template } => {
            return crate::tools::templates::NewCmd::run(name, template);
        }
        Command::Port { path, output, speed, json, workload } => {
            return crate::tools::port::PortCmd::new(
                path.clone(),
                output.clone(),
                workload.clone(),
                *speed,
                *json,
            )
            .run();
        }
        Command::Reverse { path, json } => {
            return crate::tools::reverse::ReverseCmd::new(path.clone(), *json).run();
        }
        _ => {}
    }
    let client = ApiClient::from_env(Some(&args.server))?;
    // ... `match args.command` existente (añadir brazos `New`/`Port`/`Reverse` es innecesario
    //     porque el despacho local anterior ya hace `return`).
```

Nota: `ApiClient::from_env` exige `AFLYX_API_TOKEN` (≥32 chars); por eso el despacho local va antes. `aflyxd` (`main.rs`) no necesita cambios.

## Verificación

- `cargo fmt --all`: OK.
- `cargo test --all-targets --offline`: 23/23 en bin `aflyx` (incluye los 13 tests nuevos) y 38/38 en `aflyxd`; 0 fallos.
- `cargo clippy --all-targets --offline`: 0 errores (avisos de `dead_code` de los módulos hasta que se registren; desaparecen al aplicar el snippet).
- Humo real de las 5 plantillas generadas con `cargo test --offline`: 5/5 OK.
- `grep unwrap()/expect(`: 0 en los tres módulos. Sin descargas en el teléfono.
