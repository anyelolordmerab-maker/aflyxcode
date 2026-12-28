# AflyxCode

**AflyxCode** es un runtime de agentes de código en Rust con CLI, TUI completa,
servidor local, sesiones persistentes, herramientas, MCP, plugins, skills y
automatizaciones. Está pensado para funcionar igual en escritorio y en Android/Termux.

## Ejecutable de producto

- `aflyx`: único ejecutable de producto. Integra CLI, TUI y servidor local; `aflyx serve` inicia la API HTTP canónica, sesiones, workflows y automatizaciones. No se distribuye un daemon paralelo `aflyxd`.

## Capacidades principales

- TUI completa con temas, edición, historial, búsqueda, diálogos, atajos y vista de sesiones.
- CLI con subcomandos de sesiones, modelos, MCP, plugins, autenticación, servicio, pareo y diagnóstico.
- Servidor HTTP local con sesiones, mensajes, eventos, herramientas y streaming.
- Persistencia SQLite, checkpoints y reanudación de sesiones.
- Proveedores OpenAI-compatible, Anthropic, Gemini, OpenCode Zen y otros configurables.
- MCP cliente/servidor, plugins, skills y comandos personalizados.
- Automatizaciones y workflows con gates de aprobación y políticas de ejecución; el aislamiento efectivo depende del perfil y de las capacidades disponibles en el sistema.
- Objetivo de build nativo multiplataforma, incluido Android/Termux `aarch64-linux-android`; las capacidades de aislamiento kernel varían según la plataforma.

## Compilar y verificar

```bash
cargo fmt --all -- --check
cargo clippy --locked --workspace --exclude aflyx --all-targets -- -D warnings
cargo test --locked --workspace --exclude aflyx --all-targets
cargo build --locked --release -p aflyx-cli --bin aflyx_cli
```

## Uso rápido

```bash
# TUI interactiva
aflyx

# Ayuda de la CLI
aflyx --help

# Diagnosticar rutas de configuración y datos
aflyx debug paths

# Levantar el servidor local de AflyxCode
aflyx serve
```

El build de aceptación Android/Termux se genera con `.github/workflows/elf-audit.yml` para `aarch64-linux-android`; el artefacto empaqueta el binario vendor `aflyx_cli` como `aflyx` y verifica el intérprete Bionic. No distribuyas los binarios del paquete raíz legacy.

### Seguridad de ejecución y Termux

- Los workflows vendor leen la política de workspace desde `.aflyx/policy.json`.
- `allowedTermuxCommands` usa coincidencia exacta y está vacío por defecto. Cada comando de Termux API debe autorizarse individualmente; la lista legacy `automation.allowed_termux_commands` no se migra automáticamente.
- `allowCommands` está vacío por defecto: `Process` y Shell se deniegan hasta autorizar ejecutables explícitamente. Las políticas preexistentes con `*` deben revisarse como permisos explícitos heredados; no se amplían automáticamente.
- El perfil `workspace` puede degradarse a confinamiento de rutas del workspace cuando no hay bwrap/Landlock. Ese fallback **no es un sandbox kernel**: no garantiza bloquear el acceso a otras rutas del sistema ni la red.
- El perfil `strict` falla cerrado cuando no puede establecer el aislamiento requerido. En Android/Termux no presupongas que bwrap o Landlock están disponibles. No ejecutes código no confiable si el resultado informa aislamiento degradado.

## Datos y configuración

AflyxCode usa su propio espacio de configuración y datos (`AFLYX_CONFIG_DIR`,
`~/.config/aflyx`, `~/.local/share/aflyx`). Los tokens y credenciales no deben
incluirse en el repositorio.

## Licencia

MIT. Incluye componentes de terceros bajo licencias permisivas; consulta
`THIRD_PARTY_NOTICES.md` y la carpeta `licenses/`.


B0: [Runtime unification](docs/B0_RUNTIME_UNIFICATION.md) · [Legacy capability audit](docs/B0_LEGACY_CAPABILITY_AUDIT.md) · [Single ELF cutover](docs/B0_SINGLE_ELF_VENDOR_CUTOVER.md) · [ELF functional audit](docs/ELF_FUNCTIONAL_AUDIT.md)
