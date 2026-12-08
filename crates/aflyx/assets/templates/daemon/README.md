# {{name}}

Esqueleto de servicio generado con `aflyx new --template daemon`.

```sh
cargo run --quiet -- 5
cargo test --offline
```

El bucle es finito a propósito para que la prueba de humo termine sin red.
Sustituye `thread::sleep` por tu bucle de eventos y añade manejo de señales.
