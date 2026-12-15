//! AflyxCode CLI/TUI entrypoint backed by the core workspace crates.

#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

fn main() {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    aflyx::main_with_argv(argv);
}
