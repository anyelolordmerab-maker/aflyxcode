//! Visor de diffs estilo GitHub usando únicamente `git` y la biblioteca estándar.
//!
//! `DiffCmd::run` obtiene el diff con `git diff --no-color HEAD` (o `git show
//! --format=fuller --no-color <commit>`), lo parsea y lo renderiza con ANSI en
//! vista unificada o lado a lado. No añade dependencias y evita `unwrap`/`expect`
//! en código de producción.

use anyhow::{bail, Context, Result};
use std::{
    env,
    io::{self, IsTerminal, Write},
    process::Command,
};

/// Ancho conservador cuando la salida no es un TTY.
const DEFAULT_WIDTH: usize = 100;
const MIN_WIDTH: usize = 80;
const RESET: &str = "\x1b[0m";
const GREEN: &str = "\x1b[32m";
const RED: &str = "\x1b[31m";
const BOLD: &str = "\x1b[1m";
const CYAN: &str = "\x1b[36m";

/// Tipo de línea dentro de un hunk.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineKind {
    Context,
    Added,
    Removed,
    /// Líneas auxiliares de git, p. ej. `\ No newline at end of file`.
    Meta,
}

/// Una línea de contenido de un hunk (sin el prefijo `+`/`-`/` `).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiffLine {
    pub kind: LineKind,
    pub text: String,
}

/// Un bloque `@@ -a,b +c,d @@` con sus líneas.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hunk {
    /// Índice global 1-based en todo el diff, usado por `--hunk N`.
    pub index: usize,
    pub old_start: usize,
    pub old_count: usize,
    pub new_start: usize,
    pub new_count: usize,
    /// Texto opcional tras el `@@` (contexto de función).
    pub context: String,
    pub lines: Vec<DiffLine>,
}

/// Un archivo del diff (`diff --git ...`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileDiff {
    pub path: String,
    pub header: String,
    pub hunks: Vec<Hunk>,
}

/// Diff completo: preámbulo (usado por `git show`) y archivos.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ParsedDiff {
    pub preamble: Vec<String>,
    pub files: Vec<FileDiff>,
}

impl ParsedDiff {
    /// Número total de hunks en todos los archivos.
    pub fn total_hunks(&self) -> usize {
        self.files.iter().map(|f| f.hunks.len()).sum()
    }

    /// `true` cuando no hay ni archivos ni preámbulo que mostrar.
    pub fn is_empty(&self) -> bool {
        self.files.is_empty() && self.preamble.is_empty()
    }
}

/// Comando `aflyx diff`.
#[derive(Debug, Clone, Copy, Default)]
pub struct DiffCmd;

impl DiffCmd {
    /// Muestra el diff de `HEAD`, o del `commit` indicado.
    ///
    /// `hunk` es 1-based; `None` muestra todos. `side_by_side` imprime dos
    /// columnas alineadas con un ancho conservador de 100 columnas sin TTY.
    pub fn run(commit: Option<&str>, hunk: Option<usize>, side_by_side: bool) -> Result<()> {
        let git_version = run_git(&["--version"]).context("comprobando la instalación de git")?;
        if !git_version.starts_with("git version") {
            bail!("git no responde como se esperaba: instala una versión oficial de git");
        }
        let inside = run_git(&["rev-parse", "--is-inside-work-tree"])
            .context("no se pudo verificar el repositorio git; ejecuta aflyx diff desde un repo (git init o git clone)")?;
        if inside.trim() != "true" {
            bail!("el directorio actual no es un repositorio git (work tree); ejecuta aflyx diff desde un repo o crea uno con 'git init'");
        }

        let output = match commit {
            None => {
                // `git diff HEAD` falla de forma opaca en repos sin commits.
                if run_git(&["rev-parse", "--verify", "HEAD"]).is_err() {
                    bail!("HEAD no existe: este repo aún no tiene commits; haz un 'git commit' o pasa un commit válido con 'aflyx diff <commit>'");
                }
                run_git(&["diff", "--no-color", "HEAD"])?
            }
            Some(commit) => {
                validate_commit(commit)?;
                run_git(&["show", "--format=fuller", "--no-color", commit])?
            }
        };

        let diff = parse_diff(&output);
        if let Some(selected) = hunk {
            let total = diff.total_hunks();
            if selected == 0 || selected > total {
                bail!("--hunk {selected} está fuera de rango: el diff tiene {total} hunks (usa valores de 1 a {total})");
            }
        }

        let stdout = io::stdout();
        let mut out = stdout.lock();
        if diff.is_empty() {
            writeln!(
                out,
                "{CYAN}Sin cambios que mostrar: usando 'git diff --no-color HEAD' no hay diferencias (¿olvidaste guardar o hacer commit?).{RESET}"
            )
            .context("escribiendo el resultado del diff")?;
            return Ok(());
        }

        if side_by_side {
            render_side_by_side(&mut out, &diff, hunk, terminal_width())
        } else {
            render_unified(&mut out, &diff, hunk)
        }
        .context("escribiendo el diff formateado")?;
        Ok(())
    }
}

/// Valida que el argumento sea un commit (o tag/revisión) alcanzable.
fn validate_commit(commit: &str) -> Result<()> {
    if commit.is_empty() || commit.starts_with('-') {
        bail!(
            "la revisión no puede estar vacía ni empezar con '-'; usa un hash, rama o tag válido"
        );
    }
    let spec = format!("{commit}^{{commit}}");
    if run_git(&["cat-file", "-e", &spec]).is_err() {
        bail!("la revisión '{commit}' no existe o no apunta a un commit; comprueba 'git log --oneline -10'");
    }
    Ok(())
}

/// Ejecuta git con argumentos literales (sin shell) y devuelve stdout como UTF-8.
fn run_git(args: &[&str]) -> Result<String> {
    let output = Command::new("git").args(args).output().map_err(|err| {
        if err.kind() == io::ErrorKind::NotFound {
            anyhow::anyhow!("git no está instalado o no está en PATH; instálalo (en Termux: 'pkg install git') y vuelve a intentarlo")
        } else {
            anyhow::anyhow!("no se pudo ejecutar 'git {}': {err}; revisa los permisos del sistema", args.join(" "))
        }
    })?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        let detail = if stderr.is_empty() {
            format!("salida {}", output.status)
        } else {
            stderr
        };
        bail!("git {} falló: {detail}", args.join(" "));
    }
    String::from_utf8(output.stdout).context("la salida de git no es UTF-8 válido")
}

/// Ancho disponible: `COLUMNS` solo en TTY; 100 columnas en caso contrario.
fn terminal_width() -> usize {
    if !io::stdout().is_terminal() {
        return DEFAULT_WIDTH;
    }
    env::var("COLUMNS")
        .ok()
        .and_then(|value| value.parse::<usize>().ok())
        .filter(|width| (MIN_WIDTH..=400).contains(width))
        .unwrap_or(DEFAULT_WIDTH)
}

/// Parsea la salida de `git diff`/`git show`. Nunca falla: ignora metadatos y
/// líneas mal formadas para que un hunk extraño no oculte el resto del diff.
pub fn parse_diff(input: &str) -> ParsedDiff {
    let mut parsed = ParsedDiff::default();
    let mut current: Option<FileDiff> = None;
    let mut in_preamble = true;
    let mut hunk_index = 0usize;

    for raw in input.lines() {
        let line = raw.strip_suffix('\r').unwrap_or(raw);

        if line.starts_with("diff --git ") {
            if let Some(file) = current.take() {
                parsed.files.push(file);
            }
            current = Some(FileDiff {
                path: file_path(line),
                header: line.to_string(),
                hunks: Vec::new(),
            });
            in_preamble = false;
            continue;
        }
        if in_preamble {
            parsed.preamble.push(line.to_string());
            continue;
        }
        if line.starts_with("@@") {
            if let Some((old_start, old_count, new_start, new_count, context)) =
                parse_hunk_header(line)
            {
                if let Some(file) = current.as_mut() {
                    hunk_index += 1;
                    file.hunks.push(Hunk {
                        index: hunk_index,
                        old_start,
                        old_count,
                        new_start,
                        new_count,
                        context,
                        lines: Vec::new(),
                    });
                }
            }
            continue;
        }
        if is_metadata(line) {
            continue;
        }
        let Some(file) = current.as_mut() else {
            continue;
        };
        let Some(hunk) = file.hunks.last_mut() else {
            continue;
        };
        let (kind, text) = match line.as_bytes().first() {
            Some(b'+') => (LineKind::Added, &line[1..]),
            Some(b'-') => (LineKind::Removed, &line[1..]),
            Some(b' ') => (LineKind::Context, &line[1..]),
            Some(b'\\') => (LineKind::Meta, line),
            _ => continue,
        };
        hunk.lines.push(DiffLine {
            kind,
            text: text.to_string(),
        });
    }

    if let Some(file) = current {
        parsed.files.push(file);
    }
    parsed
}

/// Extrae la ruta legible de `diff --git a/x b/y` (incluye rutas citadas).
fn file_path(header: &str) -> String {
    let rest = header.trim_start_matches("diff --git ").trim();
    let token = if let Some(after_quote) = rest.strip_prefix('"') {
        let end = after_quote.find('"').unwrap_or(after_quote.len());
        &after_quote[..end]
    } else {
        rest.split_whitespace().next().unwrap_or("")
    };
    let token = token.trim_matches('"');
    token
        .strip_prefix("a/")
        .or_else(|| token.strip_prefix("b/"))
        .unwrap_or(token)
        .to_string()
}

/// Parsea `@@ -a,b +c,d @@ contexto` (la cuenta por defecto es 1).
fn parse_hunk_header(line: &str) -> Option<(usize, usize, usize, usize, String)> {
    let (old, rest) = line.strip_prefix("@@ -")?.split_once(" +")?;
    let (new, context) = rest.split_once(" @@")?;
    let (old_start, old_count) = parse_range(old)?;
    let (new_start, new_count) = parse_range(new)?;
    Some((
        old_start,
        old_count,
        new_start,
        new_count,
        context.trim().to_string(),
    ))
}

fn parse_range(range: &str) -> Option<(usize, usize)> {
    let (start, count) = match range.split_once(',') {
        Some((start, count)) => (start, count),
        None => (range, "1"),
    };
    Some((start.parse().ok()?, count.parse().ok()?))
}

fn is_metadata(line: &str) -> bool {
    line.starts_with("--- ")
        || line.starts_with("+++ ")
        || line.starts_with("index ")
        || line.starts_with("new file mode")
        || line.starts_with("deleted file mode")
        || line.starts_with("similarity index")
        || line.starts_with("dissimilarity index")
        || line.starts_with("rename from")
        || line.starts_with("rename to")
        || line.starts_with("old mode")
        || line.starts_with("new mode")
        || line.starts_with("Binary files")
}

fn selected_hunks(file: &FileDiff, selected: Option<usize>) -> Vec<&Hunk> {
    file.hunks
        .iter()
        .filter(|hunk| selected.is_none_or(|wanted| wanted == hunk.index))
        .collect()
}

/// Render unificado con números de línea y ANSI (verde/rojo/negrita/cyan).
pub fn render_unified<W: Write>(
    out: &mut W,
    diff: &ParsedDiff,
    selected: Option<usize>,
) -> io::Result<()> {
    for line in &diff.preamble {
        writeln!(out, "{CYAN}{line}{RESET}")?;
    }
    for file in &diff.files {
        let hunks = selected_hunks(file, selected);
        if hunks.is_empty() {
            continue;
        }
        writeln!(out, "{BOLD}{CYAN}==> {} <=={RESET}", file.path)?;
        for hunk in hunks {
            let mut old_no = hunk.old_start;
            let mut new_no = hunk.new_start;
            writeln!(
                out,
                "{BOLD}{CYAN}@@ -{},{} +{},{} @@{}  [hunk {}/{}]{RESET}",
                hunk.old_start,
                hunk.old_count,
                hunk.new_start,
                hunk.new_count,
                hunk.context,
                hunk.index,
                diff.total_hunks()
            )?;
            for line in &hunk.lines {
                let (old, new) = advance_numbers(&line.kind, &mut old_no, &mut new_no);
                match line.kind {
                    LineKind::Added => {
                        writeln!(out, "{GREEN}  {old:>5} {new:>5} + {}{RESET}", line.text)?
                    }
                    LineKind::Removed => {
                        writeln!(out, "{RED}  {old:>5} {new:>5} - {}{RESET}", line.text)?
                    }
                    LineKind::Context => {
                        writeln!(out, "  {old:>5} {new:>5}   {}", line.text)?;
                    }
                    LineKind::Meta => {
                        writeln!(out, "{CYAN}  {old:>5} {new:>5} \\ {}{RESET}", line.text)?
                    }
                }
            }
        }
    }
    Ok(())
}

/// Render de dos columnas alineadas; `width` es el ancho total en columnas.
pub fn render_side_by_side<W: Write>(
    out: &mut W,
    diff: &ParsedDiff,
    selected: Option<usize>,
    width: usize,
) -> io::Result<()> {
    let width = width.max(20);
    let col_width = width.saturating_sub(3) / 2;
    let text_width = col_width.saturating_sub(7).max(1);

    for line in &diff.preamble {
        writeln!(out, "{CYAN}{line}{RESET}")?;
    }
    for file in &diff.files {
        let hunks = selected_hunks(file, selected);
        if hunks.is_empty() {
            continue;
        }
        writeln!(out, "{BOLD}{CYAN}==> {} <=={RESET}", file.path)?;
        for hunk in hunks {
            writeln!(
                out,
                "{BOLD}{CYAN}@@ -{},{} +{},{} @@{}  [hunk {}/{}]{RESET}",
                hunk.old_start,
                hunk.old_count,
                hunk.new_start,
                hunk.new_count,
                hunk.context,
                hunk.index,
                diff.total_hunks()
            )?;
            for row in side_rows(&hunk.lines, hunk.old_start, hunk.new_start) {
                let left = render_cell(row.left.as_ref(), col_width, text_width);
                let right = render_cell(row.right.as_ref(), col_width, text_width);
                writeln!(out, "{left} │ {right}")?;
            }
        }
    }
    Ok(())
}

fn advance_numbers(kind: &LineKind, old_no: &mut usize, new_no: &mut usize) -> (usize, usize) {
    let pair = (*old_no, *new_no);
    match kind {
        LineKind::Added => *new_no += 1,
        LineKind::Removed => *old_no += 1,
        LineKind::Context => {
            *old_no += 1;
            *new_no += 1;
        }
        LineKind::Meta => {}
    }
    pair
}

#[derive(Clone)]
struct SideCell {
    number: usize,
    text: String,
    kind: LineKind,
}

struct SideRow {
    left: Option<SideCell>,
    right: Option<SideCell>,
}

/// Empareja borrados e inserciones para que queden en la misma fila.
fn side_rows(lines: &[DiffLine], old_start: usize, new_start: usize) -> Vec<SideRow> {
    let mut rows = Vec::new();
    let mut old_no = old_start;
    let mut new_no = new_start;
    let mut index = 0usize;

    while index < lines.len() {
        match lines[index].kind {
            LineKind::Context => {
                let (old, new) = advance_numbers(&LineKind::Context, &mut old_no, &mut new_no);
                rows.push(SideRow {
                    left: Some(SideCell {
                        number: old,
                        text: lines[index].text.clone(),
                        kind: LineKind::Context,
                    }),
                    right: Some(SideCell {
                        number: new,
                        text: lines[index].text.clone(),
                        kind: LineKind::Context,
                    }),
                });
                index += 1;
            }
            LineKind::Meta => {
                rows.push(SideRow {
                    left: Some(SideCell {
                        number: old_no,
                        text: lines[index].text.clone(),
                        kind: LineKind::Meta,
                    }),
                    right: Some(SideCell {
                        number: new_no,
                        text: lines[index].text.clone(),
                        kind: LineKind::Meta,
                    }),
                });
                index += 1;
            }
            LineKind::Removed | LineKind::Added => {
                let mut removed = Vec::new();
                while index < lines.len() && lines[index].kind == LineKind::Removed {
                    let (old, _) = advance_numbers(&LineKind::Removed, &mut old_no, &mut new_no);
                    removed.push(SideCell {
                        number: old,
                        text: lines[index].text.clone(),
                        kind: LineKind::Removed,
                    });
                    index += 1;
                }
                let mut added = Vec::new();
                while index < lines.len() && lines[index].kind == LineKind::Added {
                    let (_, new) = advance_numbers(&LineKind::Added, &mut old_no, &mut new_no);
                    added.push(SideCell {
                        number: new,
                        text: lines[index].text.clone(),
                        kind: LineKind::Added,
                    });
                    index += 1;
                }
                for position in 0..removed.len().max(added.len()) {
                    rows.push(SideRow {
                        left: removed.get(position).cloned(),
                        right: added.get(position).cloned(),
                    });
                }
            }
        }
    }
    rows
}

fn render_cell(cell: Option<&SideCell>, col_width: usize, text_width: usize) -> String {
    let Some(cell) = cell else {
        return " ".repeat(col_width);
    };
    let body = fit(&cell.text, text_width);
    let (color, marker) = match cell.kind {
        LineKind::Added => (GREEN, "+"),
        LineKind::Removed => (RED, "-"),
        LineKind::Context => ("", " "),
        LineKind::Meta => (CYAN, "\\"),
    };
    if color.is_empty() {
        format!("{:>4} {marker} {body}", cell.number)
    } else {
        format!("{color}{:>4} {marker} {body}{RESET}", cell.number)
    }
}

/// Recorta por caracteres (nunca por bytes: seguro con Unicode) y rellena.
fn fit(text: &str, width: usize) -> String {
    let mut fitted: String = text.chars().take(width).collect();
    let used = fitted.chars().count();
    if used < width {
        fitted.push_str(&" ".repeat(width - used));
    }
    fitted
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = concat!(
        "diff --git a/src/uno.rs b/src/uno.rs\n",
        "index 111..222 100644\n",
        "--- a/src/uno.rs\n",
        "+++ b/src/uno.rs\n",
        "@@ -1,3 +1,4 @@ Inicio\n",
        " contexto\n",
        "-viejo\n",
        "+nuevo ✓ ñ\n",
        "+otra línea\n",
        " tercero\n",
        "@@ -20,2 +21,1 @@ fin\n",
        "-αβγ\n",
        "-otra\n",
        "+δεζ\n",
        "diff --git a/src/dos.rs b/src/dos.rs\n",
        "new file mode 100644\n",
        "--- /dev/null\n",
        "+++ b/src/dos.rs\n",
        "@@ -0,0 +1,2 @@\n",
        "+primero\n",
        "+segundo ✓\n",
    );

    fn strip_ansi(text: &str) -> String {
        let bytes = text.as_bytes();
        let mut out = String::new();
        let mut index = 0usize;
        while index < bytes.len() {
            if bytes[index] == 0x1b && bytes.get(index + 1) == Some(&b'[') {
                index += 2;
                while index < bytes.len() && bytes[index] != b'm' {
                    index += 1;
                }
                index += 1;
            } else {
                let rest = &text[index..];
                let ch = rest.chars().next().expect("carácter válido en prueba");
                out.push(ch);
                index += ch.len_utf8();
            }
        }
        out
    }

    #[test]
    fn parsea_archivos_hunks_y_unicode() {
        let diff = parse_diff(SAMPLE);
        assert_eq!(diff.preamble, Vec::<String>::new());
        assert_eq!(diff.total_hunks(), 3);
        assert_eq!(diff.files.len(), 2);
        assert_eq!(diff.files[0].path, "src/uno.rs");
        assert_eq!(diff.files[1].path, "src/dos.rs");

        let first = &diff.files[0].hunks[0];
        assert_eq!((first.index, first.old_start, first.old_count), (1, 1, 3));
        assert_eq!((first.new_start, first.new_count), (1, 4));
        assert_eq!(first.context, "Inicio");
        assert_eq!(
            first.lines.iter().map(|l| l.kind).collect::<Vec<_>>(),
            vec![
                LineKind::Context,
                LineKind::Removed,
                LineKind::Added,
                LineKind::Added,
                LineKind::Context,
            ]
        );
        assert_eq!(first.lines[2].text, "nuevo ✓ ñ");
        assert_eq!(diff.files[0].hunks[1].lines[0].text, "αβγ");

        let third = &diff.files[1].hunks[0];
        assert_eq!((third.index, third.old_start, third.old_count), (3, 0, 0));
        assert_eq!((third.new_start, third.new_count), (1, 2));
        assert_eq!(third.lines[1].text, "segundo ✓");
    }

    #[test]
    fn parsea_preambulo_y_lineas_auxiliares() {
        let input = "commit abc123\nAuthor: Ana <ana@example.com>\n\ndiff --git a/x b/x\n\
@@ -1 +1 @@\n\
-α\n\
+β\n\
\\ No newline at end of file\n";
        let diff = parse_diff(input);
        assert_eq!(diff.preamble.len(), 3);
        assert_eq!(diff.files[0].hunks[0].lines.len(), 3);
        assert_eq!(diff.files[0].hunks[0].lines[2].kind, LineKind::Meta);
    }

    #[test]
    fn ignora_cabeceras_malformadas() {
        let diff = parse_diff("diff --git a/x b/x\n@@ -mala +1 @@\n+valor\n");
        assert_eq!(diff.total_hunks(), 0);
        assert_eq!(diff.files.len(), 1);
    }

    #[test]
    fn render_unificado_usa_ansi_y_muestra_lineas() {
        let diff = parse_diff(SAMPLE);
        let mut buffer = Vec::new();
        render_unified(&mut buffer, &diff, None).expect("escritura en buffer en prueba");
        let text = String::from_utf8(buffer).expect("UTF-8 en prueba");
        assert!(text.contains("\x1b[32m"));
        assert!(text.contains("\x1b[31m"));
        assert!(text.contains("\x1b[36m"));
        assert!(text.contains("\x1b[1m"));
        assert!(text.contains("\x1b[0m"));
        assert!(text.contains("==> src/uno.rs <=="));
        assert!(text.contains("[hunk 1/3]"));
        assert!(text.contains("nuevo ✓ ñ"));
        assert!(text.contains("αβγ"));
        assert!(text.contains("1     1"));
    }

    #[test]
    fn render_unificado_filtra_por_hunk() {
        let diff = parse_diff(SAMPLE);
        let mut buffer = Vec::new();
        render_unified(&mut buffer, &diff, Some(2)).expect("escritura en buffer en prueba");
        let text = String::from_utf8(buffer).expect("UTF-8 en prueba");
        assert!(text.contains("[hunk 2/3]"));
        assert!(text.contains("δεζ"));
        assert!(!text.contains("nuevo ✓ ñ"));
        assert!(!text.contains("src/dos.rs"));
    }

    #[test]
    fn render_lado_a_lado_alinea_y_recorta_unicode() {
        let diff = parse_diff(SAMPLE);
        let mut buffer = Vec::new();
        render_side_by_side(&mut buffer, &diff, None, 100).expect("escritura en buffer en prueba");
        let text = String::from_utf8(buffer).expect("UTF-8 en prueba");
        assert!(text.contains("│"));
        assert!(text.contains("\x1b[32m"));
        assert!(text.contains("\x1b[31m"));
        let paired = text
            .lines()
            .any(|line| line.contains("viejo") && line.contains("nuevo ✓ ñ"));
        assert!(paired, "borrado e inserción deben compartir fila");

        let wide =
            "diff --git a/x b/x\n@@ -1 +1 @@\n-largo\n+".to_string() + &"á".repeat(180) + "✓\n";
        let wide_diff = parse_diff(&wide);
        let mut wide_buffer = Vec::new();
        render_side_by_side(&mut wide_buffer, &wide_diff, None, 60)
            .expect("escritura en buffer en prueba");
        let wide_text = String::from_utf8(wide_buffer).expect("UTF-8 en prueba");
        for line in wide_text.lines() {
            assert!(
                strip_ansi(line).chars().count() <= 60,
                "fila demasiado ancha"
            );
        }
        let plain = strip_ansi(&wide_text);
        assert!(plain.contains('á'));
        assert!(
            !plain.contains('\u{fffd}'),
            "no debe romper caracteres UTF-8"
        );
    }
}
