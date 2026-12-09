# Plan técnico: settings-tui

> Basado en: `.team/spec/settings-tui/spec.md` (revisada)

## Enfoque
Reutilizar el `config.rs` existente para el esquema base y añadir un archivo `settings.toml` separado (preferencias de usuario, versionado) para no mezclar secretos ni romper el daemon. El catálogo de modelos se modela como **datos** (`catalog.toml` por proveedor) con campos `display_name`, `context_window`, `pricing` y `source`, más una capa opcional que consulta `/v1/models` del proveedor cuando el usuario configura la clave; sin clave, se usa la caché. Los enlaces de upgrade son datos configurables. Se descarta hardcodear planes/precios en el binario porque cambian con frecuencia. Se descarta cobrar dentro de la app (fuera de alcance y con riesgo legal desde Cuba).

## Stack y versiones
- Rust 1.98.1 (toolchain instalada), `clap 4.6.x` (ya en Cargo.toml), `toml 0.8.x` (ya presente), `serde`.
- Sin librería TUI nueva en este bloque: salida CLI con `anstyle`/códigos ANSI y tablas alineadas; la librería TUI moderna se evalúa en el bloque siguiente (usar Context7 antes de elegir versión).
- Catálogo en TOML; caché en SQLite (tabla nueva `model_catalog`) o JSON en el directorio de config.

## Arquitectura
- `config.rs`: añade `Settings` (tema, formato de salida, confirmaciones) con `load_or_default`, `atomic_save`, validación de esquema y `version`.
- `settings.rs` (nuevo): comandos `show`, `set`, `theme`, `providers`, `models`, `quota`; resolución de secretos redactados.
- `catalog.rs` (nuevo): struct `ProviderCatalog` y `ModelEntry` (nombre del proveedor, nombre del modelo, contexto, precio, fuente, `region_supported`, `upgrade_url`, `upgrade_plan_name`, `requires_native_client`). Carga desde `catalog.toml` y opcionalmente desde `/v1/models`; para OpenCode Zen usa `https://opencode.ai/inference/v1/models` y mapea los endpoints nativos publicados (OpenAI-compatible, Anthropic Messages, Google v1beta y System One); normaliza errores 429/`FreeUsageLimitError` a `PlanLimit { provider, plan: "Go", upgrade }`.
- `main.rs`/`aflyx_main.rs`: registrar los subcomandos nuevos en la CLI del bin `aflyx`.
- `theme.rs` (nuevo): tabla de temas con códigos ANSI (clave → estilo). Aplicar al render de la CLI y exponer al TUI.

## Capas y descubrimiento (patrón OpenCode v2 adaptado)
- `settings::resolve(key)` consulta en orden: valores bundled (constantes) → `~/.config/aflyx/settings.toml` → `<workspace>/.aflyx/settings.toml` → flag CLI → variable `AFLYX_*`; gana el primero definido. El `show` indica la fuente de cada valor.
- Temas: JSON en `~/.config/aflyx/themes/*.json` y `.aflyx/themes/*.json`, con `defs` y `theme`; se valida con `serde` (ya presente) y se aplica en caliente al render. Sin dependencias GUI.
- Keybinds: mapa en settings con acciones canónicas (`app.exit`, `session.new`, `session.list`, `prompt.submit`, `permission.reply`, `session.switch_model`); la CLI imprime la tabla y la TUI la consumirá en el siguiente bloque.
- Agentes/comandos: descubrimiento de `agents/*.md` y `commands/*.md` con parser de frontmatter propio (sin crates nuevas), prioridad proyecto > global; `$ARGUMENTS` se sustituye por el argumento del comando.

## Modelo de datos
- `settings.toml`: `version = 1`, `[ui] theme = "...", color = true`, `[output] format = "text|json"`.
- `model_catalog`: `provider`, `model`, `context_window`, `input_price`, `output_price`, `source`, `fetched_at`, `region_supported`, `upgrade_url`, `upgrade_plan_name`.
- Migración SQLite: `CREATE TABLE IF NOT EXISTS model_catalog (...)` con índice por `(provider, model)`.

## Contratos de API
- Comandos CLI: `aflyx settings show`, `aflyx settings set <key> <value>`, `aflyx settings theme <name>`, `aflyx settings providers`, `aflyx settings models [--provider <nombre>]`, `aflyx settings quota`.
- Salida JSON cuando `--format json` para integración con la extensión VS Code.
- No se añaden endpoints HTTP nuevos al daemon; la CLI lee el catálogo local y, si hay clave configurada, consulta al proveedor.

## Hitos
1. M0: esquema `Settings`, `settings show/set/theme`, 4 temas y tests.
2. M1: catálogo local de proveedores/modelos con nombres reales y tests.
3. M2: detección de 429/plan agotado y ruta de upgrade configurable; marcar regiones no soportadas.

## Riesgos y mitigaciones
- Precios/contextos cambian → `source` y `fetched_at` visibles; caché con aviso; datos editables por el usuario.
- Proveedor con ToS que prohíbe Cuba → flag `region_supported`, sin upgrade in-app allí; ver spec `monetizacion`.
- Escritura de settings corrupta → escritura atómica + validación + rollback.

## Impacto en la constitución
Ninguno; refuerza el principio BYOK y de nombres de proveedor.
