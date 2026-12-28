//! Thin product entrypoint. All command parsing, runtime construction, protocol adapters,
//! storage and lifecycle are owned by the vendor-backed aflyx-cli crate.

fn main() {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    aflyx_cli::main_with_argv(argv);
}
