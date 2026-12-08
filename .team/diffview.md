# T9 — Visor de diffs (`aflyx diff`)

## Entregado

- `crates/aflyx/src/tools/diffview.rs`: módulo `tools::diffview` sin dependencias
  nuevas (solo `anyhow`, ya presente, y `std::process::Command`).
- `crates/aflyx/src/tools/mod.rs`: se añadió `pub mod diffview;`. El archivo ya
  existía (lo creó otro agente); NO se tocó `aflyx_main.rs`, `Cargo.toml` ni
  `Cargo.lock`.

## API pública

```rust
pub struct DiffCmd;

impl DiffCmd {
    pub fn run(
        commit: Option<&str>,
        hunk: Option<usize>,
        side_by_side: bool,
    ) -> anyhow::Result<()>;
}

pub fn parse_diff(input: &str) -> ParsedDiff;
pub fn render_unified<W: std::io::Write>(
    out: &mut W, diff: &ParsedDiff, selected: Option<usize>,
) -> std::io::Result<()>;
pub fn render_side_by_side<W: std::io::Write>(
    out: &mut W, diff: &ParsedDiff, selected: Option<usize>, width: usize,
) -> std::io::Result<()>;
```

Tipos de datos: `ParsedDiff { preamble, files }`, `FileDiff { path, header,
hunks }`, `Hunk { index, old_start, old_count, new_start, new_count, context,
lines }`, `DiffLine { kind, text }`, `LineKind::{Context, Added, Removed, Meta}`.

## Comportamiento

1. Comprueba `git --version`, `git rev-parse --is-inside-work-tree` y (sin
   commit) `git rev-parse --verify HEAD`, con mensajes accionables en español.
2. Obtiene el diff con `git diff --no-color HEAD`, o con
   `git show --format=fuller --no-color <commit>` (valida revisión con
   `git cat-file -e <commit>^{commit}`; rechaza revisiones vacías o que
   empiecen por `-`). Los argumentos se pasan como argv, sin shell.
3. Parsea `diff --git`, `---`/`+++`, `@@ -a,b +c,d @@ contexto` (cuenta por
   defecto 1) y líneas `+`/`-`/` `/`\` — esta última como `Meta` para
   `\ No newline at end of file`. Las cabeceras mal formadas se ignoran sin
   descartar el resto del diff. Soporta rutas citadas y Unicode.
4. Renderiza cabecera de archivo en **cyan+negrita**, cabecera de hunk con
   `[hunk N/M]` y números de línea; `+` en verde, `-` en rojo, meta en cyan,
   todo con `\x1b[0m` al final. `--hunk N` (1-based, global) filtra a ese hunk;
   fuera de rango produce error accionable. Sin cambios imprime un mensaje,
   nunca una pantalla vacía.
5. `--side-by-side` empareja borrados/inserciones en la misma fila con
   separador `│`; ancho = `COLUMNS` solo si hay TTY (80..=400), si no 100.
   El recorte es por caracteres, seguro con UTF-8.
6. Sin `unwrap`/`expect` en producción (solo en tests). Errores de git,
   UTF-8 o escritura se propagan con `anyhow::Context`.

## Registro exacto en `aflyx_main.rs`

IMPORTANTE: otro agente añadió `mod tools;` y luego lo revirtió mientras
depuraba; al integrar T9 hay que asegurar que esté presente (yo NO edité ese
archivo). El inicio de `crates/aflyx/src/aflyx_main.rs` debe quedar así:

```rust
mod cli;
mod client;
mod tools; // <-- requerido por T4/T6/T7/T9
```

`tools/mod.rs` debe conservar:

```rust
pub mod diffview;
pub mod port;
pub mod reverse;
pub mod templates;
```

## Registro del comando en `cli.rs` (para el orquestador; no lo hice yo)

Añadir variante al enum `Command`:

```rust
    /// Muestra el diff de HEAD o de un commit, con resaltado ANSI.
    Diff {
        /// Revisión git (hash, rama o tag). Por defecto, HEAD.
        commit: Option<String>,
        /// Muestra solo el hunk N (1-based).
        #[arg(long)]
        hunk: Option<usize>,
        /// Muestra dos columnas alineadas.
        #[arg(long)]
        side_by_side: bool,
    },
```

Y en el `match args.command` de `cli::run()`:

```rust
        Command::Diff {
            commit,
            hunk,
            side_by_side,
        } => crate::tools::diffview::DiffCmd::run(
            commit.as_deref(),
            hunk,
            side_by_side,
        )?,
```

Uso: `aflyx diff`, `aflyx diff abc1234`, `aflyx diff --hunk 2`,
`aflyx diff --side-by-side`, `aflyx diff --hunk 1 --side-by-side`.

## Verificación

- 6 tests unitarios en `tools::diffview`: parser (2 archivos/3 hunks, Unicode,
  preámbulo de `git show`, meta-línea, cabecera malformada) y render ANSI
  (unificado, filtro por hunk, dos columnas con recorte Unicode).
- `cargo fmt --check`: OK. `cargo clippy --all-targets --offline`: exit 0
  (solo avisos `dead_code` de módulos aún no enlazados al CLI, igual que los
  otros módulos de `tools`).
- `cargo test --offline diffview`: 6/6 OK cuando `mod tools;` estuvo presente.
  Además se compilaron los tests con `rustc --test` contra el `anyhow` ya
  cacheado y pasaron 6/6 de forma aislada.
- `cargo test --all-targets --offline`: 4 + 38 tests en verde. Esa pasada no
  incluye `tools::diffview` porque `mod tools;` no está actualmente en
  `aflyx_main.rs` (lo revirtió otro agente); vuelve a ejecutarla tras
  restaurar la línea del apartado anterior.
- Smoke test manual en un repo git temporal: diff unificado, `--hunk 1`,
  `--side-by-side`, `git show HEAD`, commit inexistente, fuera de repo y diff
  vacío: todos los mensajes son accionables y el formato es correcto.
