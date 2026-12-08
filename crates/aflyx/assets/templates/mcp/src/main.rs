//! {{name}} — plantilla MCP generada por `aflyx new --template mcp`.
//!
//! Esqueleto stdio mínimo: sustituye `respond()` por tu servidor MCP real.

use std::{env, io, process::ExitCode};

fn respond(line: &str) -> String {
    if line.contains("initialize") {
        r#"{"jsonrpc":"2.0","result":{"protocolVersion":"2024-11-05"}}"#.to_string()
    } else {
        r#"{"jsonrpc":"2.0","error":{"code":-32601,"message":"method not found"}}"#.to_string()
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.is_empty() || args.iter().any(|arg| arg == "--help" || arg == "-h") {
        println!("{{name}} — esqueleto MCP stdio");
        println!("Uso: {{name}} [mensaje_json]");
        println!("Sin argumentos imprime esta ayuda y no bloquea stdin.");
        return ExitCode::SUCCESS;
    }
    let mut line = String::new();
    if let Err(error) = io::stdin().read_line(&mut line) {
        eprintln!("{{name}}: no se pudo leer stdin: {error}");
        return ExitCode::FAILURE;
    }
    println!("{}", respond(&line));
    ExitCode::SUCCESS
}
