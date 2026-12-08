//! {{name}} — plantilla daemon generada por `aflyx new --template daemon`.

use std::{env, process::ExitCode, thread, time::Duration};

fn tick(round: u32) -> String {
    format!("tick {round}")
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.is_empty() || args.iter().any(|arg| arg == "--help" || arg == "-h") {
        println!("{{name}} — esqueleto daemon");
        println!("Uso: {{name}} [número_de_ticks]");
        println!("Termina después de los ticks indicados (por defecto, 3).");
        return ExitCode::SUCCESS;
    }
    let rounds = match args[0].parse::<u32>() {
        Ok(rounds) => rounds,
        Err(error) => {
            eprintln!("{{name}}: número inválido: {error}");
            return ExitCode::FAILURE;
        }
    };
    for round in 1..=rounds {
        println!("{}", tick(round));
        thread::sleep(Duration::from_millis(10));
    }
    ExitCode::SUCCESS
}
