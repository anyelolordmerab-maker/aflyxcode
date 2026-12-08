//! {{name}} — plantilla TUI generada por `aflyx new --template tui`.

use std::{env, process::ExitCode};

fn frame(width: usize) -> String {
    let title = "{{name}}";
    let inner = width.saturating_sub(2);
    let rule = "-".repeat(inner + 1);
    format!("+{rule}+\n| {title:inner$} |\n|     pulsa Ctrl-C para salir     |\n+{rule}+")
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.is_empty() || args.iter().any(|arg| arg == "--help" || arg == "-h") {
        println!("{{name}} — esqueleto TUI");
        println!("Uso: {{name}} [ancho]");
        println!("Imprime un fotograma de ejemplo; sin argumentos muestra la ayuda.");
        return ExitCode::SUCCESS;
    }
    let width = match args[0].parse::<usize>() {
        Ok(width) => width.clamp(20, 120),
        Err(error) => {
            eprintln!("{{name}}: ancho inválido: {error}");
            return ExitCode::FAILURE;
        }
    };
    println!("{}", frame(width));
    ExitCode::SUCCESS
}
