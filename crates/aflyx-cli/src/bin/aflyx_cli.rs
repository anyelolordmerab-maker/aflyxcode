//! Entrypoint de la CLI de AflyxCode respaldada por `aflyx-cli`.
//!
//! Es un binario fino: toda la lógica vive en la librería `aflyx_cli`, que también usan
//! los tests de integración mediante `CARGO_BIN_EXE_aflyx_cli`.

#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

fn main() {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    aflyx_cli::main_with_argv(argv);
}
