//! `aflyx reverse`: reconoce formatos binarios y extrae datos básicos sin crates nuevas.
//!
//! Lee magic bytes y cabeceras mínimas directamente; `file`, `readelf -h` y
//! `nm -D` se usan sólo si están en PATH y nunca son obligatorios.

use std::{
    collections::HashSet,
    ffi::OsStr,
    fs::File,
    io::Read,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

use anyhow::Result;
use serde::Serialize;
use thiserror::Error;

/// Máximo de bytes leídos del archivo (para no cargar binarios enormes).
const READ_LIMIT: u64 = 8 * 1024 * 1024;
/// Máximo de cadenas devueltas.
const MAX_STRINGS: usize = 200;
/// Longitud mínima de una cadena imprimible.
const MIN_STRING_LEN: usize = 6;

#[derive(Debug, Error)]
pub enum ReverseError {
    #[error("el archivo `{0}` no existe o no es un archivo")]
    MissingFile(PathBuf),
    #[error("no se pudo leer `{path}`: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("no se pudo serializar el informe: {0}")]
    Serialize(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FileKind {
    Elf,
    Pe,
    MachO,
    Zip,
    Wasm,
    Unknown,
}

impl FileKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Elf => "ELF",
            Self::Pe => "PE (Windows)",
            Self::MachO => "Mach-O (macOS/iOS)",
            Self::Zip => "ZIP",
            Self::Wasm => "WebAssembly",
            Self::Unknown => "desconocido",
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct ToolFinding {
    pub tool: &'static str,
    pub available: bool,
    pub ok: bool,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Analysis {
    pub path: String,
    pub size_bytes: u64,
    pub kind: FileKind,
    pub class: Option<String>,
    pub endian: Option<String>,
    pub machine: Option<String>,
    pub extra: Option<String>,
    pub strings: Vec<String>,
    pub tools: Vec<ToolFinding>,
    pub warnings: Vec<String>,
}

impl Analysis {
    pub fn to_json(&self) -> Result<String> {
        serde_json::to_string_pretty(self)
            .map_err(|error| ReverseError::Serialize(error.to_string()).into())
    }

    pub fn render_human(&self) -> String {
        let mut out = String::new();
        out.push_str(&format!("Archivo: {}\n", self.path));
        out.push_str(&format!("Tamaño: {} bytes\n", self.size_bytes));
        out.push_str(&format!("Formato: {}\n", self.kind.label()));
        for (label, value) in [
            ("Clase", self.class.as_deref()),
            ("Endian", self.endian.as_deref()),
            ("Arquitectura", self.machine.as_deref()),
            ("Detalle", self.extra.as_deref()),
        ] {
            if let Some(value) = value {
                out.push_str(&format!("{label}: {value}\n"));
            }
        }
        out.push_str(&format!(
            "Strings imprimibles ({} de hasta {MAX_STRINGS}):\n",
            self.strings.len()
        ));
        for value in self.strings.iter().take(20) {
            out.push_str(&format!("  - {value}\n"));
        }
        if self.strings.len() > 20 {
            out.push_str(&format!(
                "  ... y {} más (usa --json para ver todas)\n",
                self.strings.len() - 20
            ));
        }
        out.push_str("Herramientas externas:\n");
        for finding in &self.tools {
            let state = if !finding.available {
                "no disponible".to_string()
            } else if finding.ok {
                finding.detail.clone()
            } else {
                format!("sin resultado útil: {}", finding.detail)
            };
            out.push_str(&format!("  - {}: {state}\n", finding.tool));
        }
        for warning in &self.warnings {
            out.push_str(&format!("Aviso: {warning}\n"));
        }
        out
    }
}

/// Comando `reverse`.
#[derive(Debug, Clone)]
pub struct ReverseCmd {
    pub path: PathBuf,
    pub json: bool,
}

impl ReverseCmd {
    pub fn new(path: impl Into<PathBuf>, json: bool) -> Self {
        Self {
            path: path.into(),
            json,
        }
    }

    pub fn run(&self) -> Result<()> {
        let analysis = self.analyze()?;
        let rendered = if self.json {
            analysis.to_json()?
        } else {
            analysis.render_human()
        };
        println!("{rendered}");
        Ok(())
    }

    pub fn analyze(&self) -> Result<Analysis> {
        if !self.path.is_file() {
            return Err(ReverseError::MissingFile(self.path.clone()).into());
        }
        let file = File::open(&self.path).map_err(|source| ReverseError::Io {
            path: self.path.clone(),
            source,
        })?;
        let size_bytes = file
            .metadata()
            .map_err(|source| ReverseError::Io {
                path: self.path.clone(),
                source,
            })?
            .len();
        let mut bytes = Vec::new();
        let read = file
            .take(READ_LIMIT)
            .read_to_end(&mut bytes)
            .map_err(|source| ReverseError::Io {
                path: self.path.clone(),
                source,
            })?;

        let mut warnings = Vec::new();
        if (read as u64) >= READ_LIMIT {
            warnings.push(format!(
                "archivo truncado a {} bytes para el análisis",
                READ_LIMIT
            ));
        }
        let header = detect(&bytes);
        let strings = extract_strings(&bytes);
        let tools = external_findings(&self.path, header.kind);
        Ok(Analysis {
            path: self.path.to_string_lossy().to_string(),
            size_bytes,
            kind: header.kind,
            class: header.class,
            endian: header.endian,
            machine: header.machine,
            extra: header.extra,
            strings,
            tools,
            warnings,
        })
    }
}

#[derive(Debug)]
struct HeaderInfo {
    kind: FileKind,
    class: Option<String>,
    endian: Option<String>,
    machine: Option<String>,
    extra: Option<String>,
}

impl HeaderInfo {
    fn new(kind: FileKind, class: &str, endian: &str, machine: String, extra: String) -> Self {
        Self {
            kind,
            class: Some(class.to_string()),
            endian: Some(endian.to_string()),
            machine: Some(machine),
            extra: Some(extra),
        }
    }

    fn unknown() -> Self {
        Self {
            kind: FileKind::Unknown,
            class: None,
            endian: None,
            machine: None,
            extra: None,
        }
    }
}

fn detect(bytes: &[u8]) -> HeaderInfo {
    if bytes.starts_with(&[0x7f, b'E', b'L', b'F']) {
        elf_info(bytes)
    } else if bytes.starts_with(b"MZ") {
        pe_info(bytes)
    } else if macho_layout(bytes).is_some() {
        macho_info(bytes)
    } else if bytes.starts_with(b"PK\x03\x04")
        || bytes.starts_with(b"PK\x05\x06")
        || bytes.starts_with(b"PK\x07\x08")
    {
        zip_info(bytes)
    } else if bytes.starts_with(&[0x00, b'a', b's', b'm']) {
        wasm_info(bytes)
    } else {
        HeaderInfo::unknown()
    }
}

fn elf_info(bytes: &[u8]) -> HeaderInfo {
    let little = bytes.get(5) != Some(&2);
    let class = match bytes.get(4) {
        Some(1) => "ELF32",
        Some(2) => "ELF64",
        _ => "clase desconocida",
    };
    let endian = if little {
        "little-endian"
    } else {
        "big-endian"
    };
    let machine = u16_at(bytes, 18, little)
        .map(elf_machine)
        .unwrap_or_else(|| "desconocida".into());
    let extra = u16_at(bytes, 16, little)
        .map(elf_type)
        .unwrap_or_else(|| "desconocido".into());
    HeaderInfo::new(FileKind::Elf, class, endian, machine, extra)
}

fn elf_machine(value: u16) -> String {
    match value {
        0 => "no especificada".to_string(),
        3 => "x86".to_string(),
        8 => "MIPS".to_string(),
        20 => "PowerPC".to_string(),
        21 => "PowerPC64".to_string(),
        40 => "ARM".to_string(),
        62 => "x86-64".to_string(),
        183 => "AArch64".to_string(),
        243 => "RISC-V".to_string(),
        other => format!("desconocida (0x{other:04x})"),
    }
}

fn elf_type(value: u16) -> String {
    match value {
        1 => "relocatable".to_string(),
        2 => "executable".to_string(),
        3 => "shared object".to_string(),
        4 => "core dump".to_string(),
        other => format!("tipo 0x{other:04x}"),
    }
}

fn pe_info(bytes: &[u8]) -> HeaderInfo {
    let offset = u32_at(bytes, 0x3c, true).unwrap_or(0) as usize;
    if bytes.get(offset..offset.saturating_add(4)) != Some(&b"PE\0\0"[..]) {
        return HeaderInfo::new(
            FileKind::Pe,
            "desconocida",
            "little-endian",
            "desconocida".to_string(),
            "MZ sin cabecera PE: la firma PE\\0\\0 no aparece en e_lfanew".to_string(),
        );
    }
    let machine = u16_at(bytes, offset + 4, true)
        .map(pe_machine)
        .unwrap_or_else(|| "desconocida".into());
    let class = match u16_at(bytes, offset + 24, true) {
        Some(0x10b) => "PE32",
        Some(0x20b) => "PE32+",
        _ => "desconocida",
    };
    let sections = u16_at(bytes, offset + 6, true).unwrap_or(0);
    HeaderInfo::new(
        FileKind::Pe,
        class,
        "little-endian",
        machine,
        format!("secciones: {sections}"),
    )
}

fn pe_machine(value: u16) -> String {
    match value {
        0x014c => "x86".to_string(),
        0x8664 => "x86-64".to_string(),
        0x01c0 => "ARM".to_string(),
        0x01c4 => "ARMNT".to_string(),
        0xaa64 => "ARM64".to_string(),
        other => format!("desconocida (0x{other:04x})"),
    }
}

/// Devuelve `(little_endian, es_de_64_bits)` para las firmas Mach-O conocidas.
fn macho_layout(bytes: &[u8]) -> Option<(bool, bool)> {
    match bytes.get(..4)? {
        [0xce, 0xfa, 0xed, 0xfe] => Some((true, false)),
        [0xcf, 0xfa, 0xed, 0xfe] => Some((true, true)),
        [0xfe, 0xed, 0xfa, 0xce] => Some((false, false)),
        [0xfe, 0xed, 0xfa, 0xcf] => Some((false, true)),
        [0xca, 0xfe, 0xba, 0xbe] | [0xbe, 0xba, 0xfe, 0xca] => Some((false, false)),
        _ => None,
    }
}

fn macho_info(bytes: &[u8]) -> HeaderInfo {
    let (little, is_64) = macho_layout(bytes).unwrap_or((true, false));
    let class = if is_64 { "Mach-O 64" } else { "Mach-O 32" };
    let endian = if little {
        "little-endian"
    } else {
        "big-endian"
    };
    let machine = u32_at(bytes, 4, little)
        .map(macho_cpu)
        .unwrap_or_else(|| "desconocida".into());
    HeaderInfo::new(FileKind::MachO, class, endian, machine, String::new())
}

fn macho_cpu(value: u32) -> String {
    match value {
        7 => "i386".to_string(),
        0x0100_0007 => "x86-64".to_string(),
        12 => "ARM".to_string(),
        0x0100_000c => "ARM64".to_string(),
        other => format!("desconocida (0x{other:08x})"),
    }
}

fn zip_info(bytes: &[u8]) -> HeaderInfo {
    let variant = if bytes.starts_with(b"PK\x05\x06") {
        "end of central directory"
    } else if bytes.starts_with(b"PK\x07\x08") {
        "spanned archive"
    } else {
        "local file header"
    };
    let version = u16_at(bytes, 4, true).unwrap_or(0);
    HeaderInfo::new(
        FileKind::Zip,
        "ZIP",
        "little-endian",
        "independiente de arquitectura".to_string(),
        format!("{variant}; versión {version}"),
    )
}

fn wasm_info(bytes: &[u8]) -> HeaderInfo {
    let version = u32_at(bytes, 4, true).unwrap_or(0);
    HeaderInfo::new(
        FileKind::Wasm,
        "WASM",
        "little-endian",
        "independiente de arquitectura".to_string(),
        format!("versión {version}"),
    )
}

fn u16_at(bytes: &[u8], offset: usize, little: bool) -> Option<u16> {
    let slice = bytes.get(offset..offset.checked_add(2)?)?;
    let array: [u8; 2] = slice.try_into().ok()?;
    Some(if little {
        u16::from_le_bytes(array)
    } else {
        u16::from_be_bytes(array)
    })
}

fn u32_at(bytes: &[u8], offset: usize, little: bool) -> Option<u32> {
    let slice = bytes.get(offset..offset.checked_add(4)?)?;
    let array: [u8; 4] = slice.try_into().ok()?;
    Some(if little {
        u32::from_le_bytes(array)
    } else {
        u32::from_be_bytes(array)
    })
}

fn extract_strings(bytes: &[u8]) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    let mut current: Vec<u8> = Vec::new();
    for &byte in bytes {
        if (0x20..=0x7e).contains(&byte) {
            current.push(byte);
        } else {
            flush_string(&mut current, &mut found, &mut seen);
            if found.len() >= MAX_STRINGS {
                break;
            }
        }
    }
    flush_string(&mut current, &mut found, &mut seen);
    found
}

fn flush_string(current: &mut Vec<u8>, found: &mut Vec<String>, seen: &mut HashSet<String>) {
    if current.len() >= MIN_STRING_LEN && found.len() < MAX_STRINGS {
        let value = String::from_utf8_lossy(current).into_owned();
        if seen.insert(value.clone()) {
            found.push(value);
        }
    }
    current.clear();
}

fn external_findings(path: &Path, kind: FileKind) -> Vec<ToolFinding> {
    let lookup = std::env::var_os("PATH").unwrap_or_default();
    let mut findings = vec![run_tool("file", &[path], &lookup)];
    if kind == FileKind::Elf {
        findings.push(run_tool("readelf", &[Path::new("-h"), path], &lookup));
        findings.push(run_tool("nm", &[Path::new("-D"), path], &lookup));
    }
    findings
}

fn run_tool(tool: &'static str, args: &[&Path], lookup: &OsStr) -> ToolFinding {
    let Some(binary) = find_in_path(tool, lookup) else {
        return ToolFinding {
            tool,
            available: false,
            ok: false,
            detail: "no está en PATH".to_string(),
        };
    };
    let output = Command::new(binary)
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .output();
    match output {
        Ok(output) if output.status.success() => ToolFinding {
            tool,
            available: true,
            ok: true,
            detail: clip(String::from_utf8_lossy(&output.stdout).trim(), 1200),
        },
        Ok(output) => ToolFinding {
            tool,
            available: true,
            ok: false,
            detail: format!("código de salida {:?}", output.status.code()),
        },
        Err(error) => ToolFinding {
            tool,
            available: true,
            ok: false,
            detail: format!("no se pudo ejecutar: {error}"),
        },
    }
}

fn find_in_path(program: &str, lookup: &OsStr) -> Option<PathBuf> {
    std::env::split_paths(lookup)
        .map(|dir| dir.join(program))
        .find(|candidate| candidate.is_file())
}

fn clip(text: &str, max_chars: usize) -> String {
    text.chars().take(max_chars).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn magic_detection_for_known_formats() {
        let mut elf = vec![0x7f, b'E', b'L', b'F', 2, 1, 1, 0];
        elf.extend_from_slice(&[0; 10]);
        elf.extend_from_slice(&183u16.to_le_bytes());
        let info = detect(&elf);
        assert_eq!(info.kind, FileKind::Elf);
        assert_eq!(info.class.as_deref(), Some("ELF64"));
        assert_eq!(info.machine.as_deref(), Some("AArch64"));

        let mut pe = vec![b'M', b'Z'];
        pe.extend_from_slice(&[0; 58]);
        pe.extend_from_slice(&64u32.to_le_bytes());
        pe.extend_from_slice(b"PE\0\0");
        pe.extend_from_slice(&0x8664u16.to_le_bytes());
        let info = detect(&pe);
        assert_eq!(info.kind, FileKind::Pe);
        assert_eq!(info.machine.as_deref(), Some("x86-64"));

        let mut macho = vec![0xcf, 0xfa, 0xed, 0xfe];
        macho.extend_from_slice(&0x0100_000cu32.to_le_bytes());
        assert_eq!(detect(&macho).machine.as_deref(), Some("ARM64"));

        assert_eq!(detect(b"PK\x03\x04\x14\x00").kind, FileKind::Zip);
        assert_eq!(detect(b"\0asm\x01\0\0\0").kind, FileKind::Wasm);
        assert_eq!(detect(b"texto normal").kind, FileKind::Unknown);
    }

    #[test]
    fn analyses_real_system_binary() {
        let path = match std::env::current_exe() {
            Ok(path) => path,
            Err(error) => panic!("current_exe: {error}"),
        };
        let analysis = match ReverseCmd::new(path, false).analyze() {
            Ok(analysis) => analysis,
            Err(error) => panic!("analizar binario: {error}"),
        };
        let expected = if cfg!(target_os = "windows") {
            FileKind::Pe
        } else if cfg!(target_os = "macos") {
            FileKind::MachO
        } else {
            FileKind::Elf
        };
        assert_eq!(analysis.kind, expected);
        if expected == FileKind::Elf {
            assert!(
                analysis
                    .class
                    .as_deref()
                    .is_some_and(|class| class.contains("ELF"))
            );
        }
        assert!(
            analysis
                .machine
                .as_deref()
                .is_some_and(|machine| !machine.is_empty())
        );
        assert!(!analysis.strings.is_empty());
        let json = match analysis.to_json() {
            Ok(json) => json,
            Err(error) => panic!("serializar: {error}"),
        };
        let _: serde_json::Value =
            serde_json::from_str(&json).unwrap_or_else(|error| panic!("JSON: {error}"));
    }

    #[test]
    fn analyses_plain_text_file_without_external_tools() {
        let file = match tempfile::NamedTempFile::new() {
            Ok(file) => file,
            Err(error) => panic!("tempfile: {error}"),
        };
        if let Err(error) = std::fs::write(file.path(), b"hello world from aflyx reverse\n") {
            panic!("escribir temporal: {error}");
        }
        let analysis = match ReverseCmd::new(file.path(), true).analyze() {
            Ok(analysis) => analysis,
            Err(error) => panic!("analizar texto: {error}"),
        };
        assert_eq!(analysis.kind, FileKind::Unknown);
        assert_eq!(analysis.size_bytes, 31);
        assert!(
            analysis
                .strings
                .iter()
                .any(|value| value.contains("hello world from aflyx"))
        );
        assert!(analysis.tools.iter().all(|tool| tool.tool != "readelf"));
        assert!(analysis.render_human().contains("Formato: desconocido"));
    }

    #[test]
    fn string_extraction_respects_limits() {
        let bytes = b"tiny\0valid string\0another valid one";
        let strings = extract_strings(bytes);
        assert_eq!(strings, vec!["valid string", "another valid one"]);
        let many: Vec<u8> = (0..250)
            .flat_map(|index| format!("value{index:04}\0").into_bytes())
            .collect();
        assert_eq!(extract_strings(&many).len(), MAX_STRINGS);
    }
}
