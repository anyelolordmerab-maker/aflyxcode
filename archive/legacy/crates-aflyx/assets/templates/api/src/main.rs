//! {{name}} — plantilla API generada por `aflyx new --template api`.
//!
//! Enrutador minimalista en `std`; sustitúyelo por tu framework HTTP favorito.

use std::{env, process::ExitCode};

fn route(path: &str) -> &'static str {
    match path {
        "/health" => r#"{"status":"ok"}"#,
        "/ping" => r#"{"pong":true}"#,
        _ => r#"{"error":"not found"}"#,
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.is_empty() || args.iter().any(|arg| arg == "--help" || arg == "-h") {
        println!("{{name}} — esqueleto API");
        println!("Uso: {{name}} [/health|/ping|...]");
        println!("Rutas de ejemplo: {}", route("/health"));
        return ExitCode::SUCCESS;
    }
    println!("{}", route(&args[0]));
    ExitCode::SUCCESS
}
