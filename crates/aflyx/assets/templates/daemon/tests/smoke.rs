//! Prueba de humo generada por `aflyx new`: sin red y sin dependencias.

use std::process::Command;

#[test]
fn generated_binary_starts() {
    let output = match Command::new(env!("CARGO_BIN_EXE_{{name}}")).arg("--help").output() {
        Ok(output) => output,
        Err(error) => panic!("el binario generado debe ejecutarse: {error}"),
    };
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("{{name}}"), "stdout inesperado: {stdout}");
}
