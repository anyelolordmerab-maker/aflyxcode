//! {{name}} — plantilla CLI generada por `aflyx new --template cli`.

use std::{env, process::ExitCode};

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.is_empty() || args.iter().any(|arg| arg == "--help" || arg == "-h") {
        println!("{{name}} — esqueleto CLI");
        println!("Uso: {{name}} [texto ...]");
        println!("Sin dependencias: imprime los argumentos recibidos.");
        return ExitCode::SUCCESS;
    }
    println!("{{name}}: {}", args.join(" "));
    ExitCode::SUCCESS
}
