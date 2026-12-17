//! Standalone binary for the AflyxCode CLI library (tests and direct use).

#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

fn main() {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    aflyx_cli::main_with_argv(argv);
}
