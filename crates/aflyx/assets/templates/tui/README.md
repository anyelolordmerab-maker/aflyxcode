# {{name}}

Esqueleto de interfaz de terminal generado con `aflyx new --template tui`.

```sh
cargo run --quiet -- 60
cargo test --offline
```

`frame()` dibuja texto plano para que la prueba de humo no necesite TTY.
Cámbialo por `ratatui` cuando construyas la interfaz definitiva.
