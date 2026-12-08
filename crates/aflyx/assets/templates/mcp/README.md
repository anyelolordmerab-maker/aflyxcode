# {{name}}

Esqueleto de servidor MCP stdio generado con `aflyx new --template mcp`.

```sh
cargo test --offline
printf '%s\n' '{"method":"initialize"}' | cargo run --quiet -- initialize
```

Esta plantilla no depende de crates: implementa el protocolo MCP completo con
`serde_json` y `tokio` cuando lo necesites.
