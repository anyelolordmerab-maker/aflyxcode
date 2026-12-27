# AflyxCode

**AflyxCode** es un runtime de agentes de código en Rust con CLI, TUI completa,
servidor local, sesiones persistentes, herramientas, MCP, plugins, skills y
automatizaciones. Está pensado para funcionar igual en escritorio y en Android/Termux.

## Binarios

- `aflyx`: interfaz completa de línea de comandos y TUI interactiva.
- `aflyxd`: daemon/servidor local de AflyxCode con API HTTP, workflows y automatizaciones.

## Especificación y plan de implementación

- [Especificación maestra](docs/MASTER_SPECIFICATION.md)
- [Roadmap y criterios de aceptación](docs/IMPLEMENTATION_ROADMAP.md)
- [Investigación competitiva](docs/COMPETITIVE_RESEARCH.md)
- [Inventario de integración y procedencia](docs/INTEGRATION_INVENTORY.md)

La especificación distingue objetivos aprobados de capacidades implementadas y verificadas. La compatibilidad con OpenCode 2.4.3, el binario único y la superioridad comparativa son objetivos pendientes de aceptación, no afirmaciones de estado actual. La identidad del producto es AflyxCode; las marcas de terceros se conservan únicamente para identificar sus servicios, proveedores y componentes.

## Capacidades principales

- TUI completa con temas, edición, historial, búsqueda, diálogos, atajos y vista de sesiones.
- CLI con subcomandos de sesiones, modelos, MCP, plugins, autenticación, servicio, pareo y diagnóstico.
- Servidor HTTP local con sesiones, mensajes, eventos, herramientas y streaming.
- Persistencia SQLite, checkpoints y reanudación de sesiones.
- Proveedores OpenAI-compatible, Anthropic, Gemini, OpenCode Zen y otros configurables.
- MCP cliente/servidor, plugins, skills y comandos personalizados.
- Automatizaciones y workflows con aprobación explícita y ejecución segura.
- Build nativo multiplataforma, incluido Termux/aarch64.

## Compilar y verificar

Los comandos siguientes describen la validación disponible en el repositorio; su ejecución no implica que todos los targets estén ya verificados.

```bash
cargo fmt --all -- --check
cargo check --all-targets
cargo clippy --all-targets -- -D warnings
cargo test --all-targets
cargo build --release --bins
```

## Uso rápido

```bash
# TUI interactiva
aflyx

# Ayuda de la CLI
aflyx --help

# Verificar entorno del daemon
aflyxd doctor

# Levantar el servidor local de AflyxCode
aflyx serve
```

En Termux, instala los binarios compilados para `aarch64-linux-android` y colócalos
en `$PREFIX/bin` o en un directorio bajo `$HOME`; no es necesario root.

## Datos y configuración

AflyxCode usa su propio espacio de configuración y datos (`AFLYX_CONFIG_DIR`,
`~/.config/aflyx`, `~/.local/share/aflyx`). Los tokens y credenciales no deben
incluirse en el repositorio.

## Licencia

MIT. Incluye componentes de terceros bajo licencias permisivas; consulta
`THIRD_PARTY_NOTICES.md` y la carpeta `licenses/`.
