# Publicar schemas y docs en Cloudflare Pages (gratis, sin dominio propio)

El directorio `site/` es estático y contiene:

- `site/schema/config.json`
- `site/schema/cli.json`
- `site/schema/tui.json`
- `site/schema/plugin.json`
- `site/docs/index.html`

URLs finales esperadas (proyecto `aflyxcode`): `https://aflyxcode.pages.dev/schema/config.json`, `.../schema/cli.json`, `.../schema/tui.json`, `.../schema/plugin.json`, `.../docs/`.

## Pasos en Cloudflare

1. Entra en <https://dash.cloudflare.com/> → **Workers & Pages** → **Create** → **Pages** → **Connect to Git**.
2. Autoriza GitHub y elige el repositorio `anyelolordmerab-maker/aflyxcode`.
3. Rama de producción: `master` (o `integration3` mientras se valida).
4. Configuración de build:
   - Framework preset: **None**
   - Build command: *(vacío)*
   - Build output directory: `site`
5. Guarda y espera el primer despliegue. El proyecto queda en `https://aflyxcode.pages.dev` si ese subdominio está libre; si no, crea el proyecto con otro nombre y actualiza la constante `SCHEMA_URL` en `crates/aflyx-config/src/cli/schema.rs` y `crates/aflyx-tui/src/config.rs` (y los fixtures de tests) con el subdominio elegido.
6. Comprueba que las URLs responden con `Content-Type: application/json` (los encabezados están en `site/_headers`).

Mientras Pages no esté conectado, los archivos se pueden consumir desde
`https://raw.githubusercontent.com/anyelolordmerab-maker/aflyxcode/master/site/schema/config.json`.
El runtime no descarga `$schema` ni los docs: solo los usa el editor o el navegador de ayuda.
