# Mapa de dependencias y servicios externos de los competidores

> Generado del código instalado de OpenCode 2.4.3 (9 manifiestos). Cada fila registra versión, manifiesto, para qué lo usa y qué tenemos nosotros.

## Resumen

- Dependencias únicas: **153**.
- Manifiestos: **9** (`app/package.json`, `cli/package.json`, `core/package.json`, `opentui-native/package.json`, `protocol/package.json`, `sdk/package.json`, `server/package.json`, `tui/package.json`, `ui/package.json`).

- Por categoría: **UI/TUI** 37, **binario de plataforma** 31, **utilidad** 30, **interno** 23, **desarrollo/test** 12, **runtime/datos** 9, **IA/proveedores** 4, **MCP** 3, **PTY** 2, **watcher** 1, **P2P** 1.

## Tabla exacta

| Dependencia | Versión(es) | Manifiestos | Para qué | Equivalente AflyxCode |
|---|---|---|---|---|
| `@agentclientprotocol/sdk` | 1.6.0 | cli | Utilidad de runtime | agent-client-protocol |
| `@ai-sdk/openai-compatible` | 2.0.41 | core | SDK de proveedor o adaptador de modelos | reqwest + protocolos OpenAI/Anthropic/Gemini propios |
| `@ai-sdk/provider` | 3.0.19 | core | SDK de proveedor o adaptador de modelos | reqwest + protocolos OpenAI/Anthropic/Gemini propios |
| `@anthropic-ai/claude-agent-sdk` | 0.3.301 | core | SDK de proveedor o adaptador de modelos | reqwest + protocolos OpenAI/Anthropic/Gemini propios |
| `@clack/core` | 1.0.0-alpha.1 | cli | Utilidad de runtime | clap + TUI propia |
| `@clack/prompts` | 1.0.0-alpha.1 | cli | Utilidad de runtime | clap + TUI propia |
| `@corvu/drawer` | catalog: | app | Render, componentes, animación, estilos o herramientas de la interfaz | ratatui + crossterm + ratatui-image (Rust) |
| `@dnd-kit/abstract` | 0.5.0 | app | Render, componentes, animación, estilos o herramientas de la interfaz | ratatui + crossterm + ratatui-image (Rust) |
| `@dnd-kit/dom` | 0.5.0 | app | Render, componentes, animación, estilos o herramientas de la interfaz | ratatui + crossterm + ratatui-image (Rust) |
| `@dnd-kit/solid` | 0.5.0 | app | Render, componentes, animación, estilos o herramientas de la interfaz | ratatui + crossterm + ratatui-image (Rust) |
| `@effect/platform-node` | catalog: | cli, core, server | Runtime funcional, validación de esquemas o capa SQL | rusqlite + serde + serde_json + tokio |
| `@effect/platform-node-shared` | catalog: | core, server | Runtime funcional, validación de esquemas o capa SQL | rusqlite + serde + serde_json + tokio |
| `@effect/sql-sqlite-bun` | catalog: | core | Runtime funcional, validación de esquemas o capa SQL | rusqlite + serde + serde_json + tokio |
| `@effect/sql-sqlite-node` | catalog: | core | Runtime funcional, validación de esquemas o capa SQL | rusqlite + serde + serde_json + tokio |
| `@ff-labs/fff-bin-darwin-arm64` | 0.10.5 | cli | Artefacto nativo precompilado por SO/arquitectura | no aplica: Rust compila nativo por target |
| `@ff-labs/fff-bin-linux-arm64-gnu` | 0.10.5 | cli | Artefacto nativo precompilado por SO/arquitectura | no aplica: Rust compila nativo por target |
| `@ff-labs/fff-bin-linux-x64-gnu` | 0.10.5 | cli | Artefacto nativo precompilado por SO/arquitectura | no aplica: Rust compila nativo por target |
| `@ff-labs/fff-bin-win32-arm64` | 0.10.5 | cli | Artefacto nativo precompilado por SO/arquitectura | no aplica: Rust compila nativo por target |
| `@ff-labs/fff-bin-win32-x64` | 0.10.5 | cli | Artefacto nativo precompilado por SO/arquitectura | no aplica: Rust compila nativo por target |
| `@ff-labs/fff-bun` | 0.10.5 | core | Utilidad de runtime | búsqueda difusa propia |
| `@ff-labs/fff-node` | 0.10.5 | core | Utilidad de runtime | búsqueda difusa propia |
| `@happy-dom/global-registrator` | 20.0.11 | app | Compilación, tipos, formato o pruebas | cargo test + tempfile |
| `@hona/strobe` | catalog: | app, core, ui | Render, componentes, animación, estilos o herramientas de la interfaz | ratatui + crossterm + ratatui-image (Rust) |
| `@kitlangton/solid-motion` | 0.2.2 | ui | Render, componentes, animación, estilos o herramientas de la interfaz | ratatui + crossterm + ratatui-image (Rust) |
| `@kobalte/core` | catalog: | app, ui | Render, componentes, animación, estilos o herramientas de la interfaz | ratatui + crossterm + ratatui-image (Rust) |
| `@lydell/node-pty` | catalog: | core | Pseudo-terminal multiplataforma | portable-pty + libc (nativo Rust) |
| `@lydell/node-pty-darwin-arm64` | 1.2.0-beta.12 | cli | Artefacto nativo precompilado por SO/arquitectura | no aplica: Rust compila nativo por target |
| `@lydell/node-pty-darwin-x64` | 1.2.0-beta.12 | cli | Artefacto nativo precompilado por SO/arquitectura | no aplica: Rust compila nativo por target |
| `@lydell/node-pty-linux-arm64` | 1.2.0-beta.12 | cli | Artefacto nativo precompilado por SO/arquitectura | no aplica: Rust compila nativo por target |
| `@lydell/node-pty-linux-x64` | 1.2.0-beta.12 | cli | Artefacto nativo precompilado por SO/arquitectura | no aplica: Rust compila nativo por target |
| `@lydell/node-pty-win32-arm64` | 1.2.0-beta.12 | cli | Artefacto nativo precompilado por SO/arquitectura | no aplica: Rust compila nativo por target |
| `@lydell/node-pty-win32-x64` | 1.2.0-beta.12 | cli | Artefacto nativo precompilado por SO/arquitectura | no aplica: Rust compila nativo por target |
| `@modelcontextprotocol/client` | 2.4.0 | core | Cliente/servidor Model Context Protocol | rmcp + mcp_client propio |
| `@modelcontextprotocol/core` | 2.4.0 | core | Cliente/servidor Model Context Protocol | rmcp + mcp_client propio |
| `@modelcontextprotocol/server` | 2.4.0 | core | Cliente/servidor Model Context Protocol | rmcp + mcp_client propio |
| `@number0/iroh` | 1.2.0 | core | QUIC/iroh para conexión directa entre máquinas | FALTA; `iroh` existe como crate Rust |
| `@number0/iroh-darwin-arm64` | 1.2.0 | core | Artefacto nativo precompilado por SO/arquitectura | no aplica: Rust compila nativo por target |
| `@number0/iroh-linux-arm64-gnu` | 1.2.0 | core | Artefacto nativo precompilado por SO/arquitectura | no aplica: Rust compila nativo por target |
| `@number0/iroh-linux-arm64-musl` | 1.2.0 | core | Artefacto nativo precompilado por SO/arquitectura | no aplica: Rust compila nativo por target |
| `@number0/iroh-linux-x64-gnu` | 1.2.0 | core | Artefacto nativo precompilado por SO/arquitectura | no aplica: Rust compila nativo por target |
| `@number0/iroh-linux-x64-musl` | 1.2.0 | core | Artefacto nativo precompilado por SO/arquitectura | no aplica: Rust compila nativo por target |
| `@number0/iroh-win32-arm64-msvc` | 1.2.0 | core | Artefacto nativo precompilado por SO/arquitectura | no aplica: Rust compila nativo por target |
| `@number0/iroh-win32-x64-msvc` | 1.2.0 | core | Artefacto nativo precompilado por SO/arquitectura | no aplica: Rust compila nativo por target |
| `@opencode/ai` | workspace:* | core, sdk | Código del propio monorepo | no aplica: monorepo propio |
| `@opencode/client` | workspace:* | app, cli, sdk, server, tui | Código del propio monorepo | no aplica: monorepo propio |
| `@opencode/codemode` | workspace:* | core | Código del propio monorepo | no aplica: monorepo propio |
| `@opencode/core` | workspace:* | sdk, server, tui | Código del propio monorepo | no aplica: monorepo propio |
| `@opencode/gui-plugins` | workspace:* | app | Código del propio monorepo | no aplica: monorepo propio |
| `@opencode/http-recorder` | workspace:* | core | Código del propio monorepo | no aplica: monorepo propio |
| `@opencode/httpapi-codegen` | workspace:* | sdk | Código del propio monorepo | no aplica: monorepo propio |
| `@opencode/latex` | workspace:* | tui | Código del propio monorepo | no aplica: monorepo propio |
| `@opencode/merman` | workspace:* | tui | Código del propio monorepo | no aplica: monorepo propio |
| `@opencode/plugin` | workspace:* | app, cli, core, sdk, server, tui | Código del propio monorepo | no aplica: monorepo propio |
| `@opencode/plugin-browser` | workspace:* | core | Código del propio monorepo | no aplica: monorepo propio |
| `@opencode/protocol` | workspace:* | cli, sdk, server | Código del propio monorepo | no aplica: monorepo propio |
| `@opencode/pty` | 0.6.0 | cli, core, server | Código del propio monorepo | no aplica: monorepo propio |
| `@opencode/schema` | workspace:* | app, cli, core, protocol, sdk, server, tui | Código del propio monorepo | no aplica: monorepo propio |
| `@opencode/script` | workspace:* | cli | Código del propio monorepo | no aplica: monorepo propio |
| `@opencode/server` | workspace:* | cli, sdk | Código del propio monorepo | no aplica: monorepo propio |
| `@opencode/session-ui` | workspace:* | app | Código del propio monorepo | no aplica: monorepo propio |
| `@opencode/simulation` | workspace:* | server, tui | Código del propio monorepo | no aplica: monorepo propio |
| `@opencode/theme` | workspace:* | tui | Código del propio monorepo | no aplica: monorepo propio |
| `@opencode/tui` | workspace:* | cli | Código del propio monorepo | no aplica: monorepo propio |
| `@opencode/ui` | workspace:* | app, tui | Código del propio monorepo | no aplica: monorepo propio |
| `@opencode/util` | workspace:* | app, cli, core, sdk, server, tui, ui | Código del propio monorepo | no aplica: monorepo propio |
| `@opentui/core` | catalog: | cli, tui | Render, componentes, animación, estilos o herramientas de la interfaz | ratatui + crossterm + ratatui-image (Rust) |
| `@opentui/keymap` | catalog: | app, tui | Render, componentes, animación, estilos o herramientas de la interfaz | ratatui + crossterm + ratatui-image (Rust) |
| `@opentui/solid` | catalog: | cli, tui | Render, componentes, animación, estilos o herramientas de la interfaz | ratatui + crossterm + ratatui-image (Rust) |
| `@opentunnel/client` | 0.6.1 | cli | Utilidad de runtime | FALTA; túnel propio o iroh |
| `@parcel/watcher` | 2.5.1 | cli, core | Observación de archivos nativa | FALTA; equivalente Rust: crate `notify` |
| `@parcel/watcher-darwin-arm64` | 2.5.1 | cli, core | Artefacto nativo precompilado por SO/arquitectura | no aplica: Rust compila nativo por target |
| `@parcel/watcher-darwin-x64` | 2.5.1 | core | Artefacto nativo precompilado por SO/arquitectura | no aplica: Rust compila nativo por target |
| `@parcel/watcher-linux-arm64-glibc` | 2.5.1 | cli, core | Artefacto nativo precompilado por SO/arquitectura | no aplica: Rust compila nativo por target |
| `@parcel/watcher-linux-arm64-musl` | 2.5.1 | core | Artefacto nativo precompilado por SO/arquitectura | no aplica: Rust compila nativo por target |
| `@parcel/watcher-linux-x64-glibc` | 2.5.1 | cli, core | Artefacto nativo precompilado por SO/arquitectura | no aplica: Rust compila nativo por target |
| `@parcel/watcher-linux-x64-musl` | 2.5.1 | core | Artefacto nativo precompilado por SO/arquitectura | no aplica: Rust compila nativo por target |
| `@parcel/watcher-win32-arm64` | 2.5.1 | cli, core | Artefacto nativo precompilado por SO/arquitectura | no aplica: Rust compila nativo por target |
| `@parcel/watcher-win32-x64` | 2.5.1 | cli, core | Artefacto nativo precompilado por SO/arquitectura | no aplica: Rust compila nativo por target |
| `@pierre/diffs` | catalog: | ui | Render, componentes, animación, estilos o herramientas de la interfaz | ratatui + crossterm + ratatui-image (Rust) |
| `@pierre/highlights` | catalog: | app, ui | Render, componentes, animación, estilos o herramientas de la interfaz | ratatui + crossterm + ratatui-image (Rust) |
| `@pierre/trees` | 1.0.0-beta.6 | app | Render, componentes, animación, estilos o herramientas de la interfaz | ratatui + crossterm + ratatui-image (Rust) |
| `@playwright/test` | catalog: | app | Compilación, tipos, formato o pruebas | cargo test + tempfile |
| `@sentry/solid` | catalog: | app | Render, componentes, animación, estilos o herramientas de la interfaz | ratatui + crossterm + ratatui-image (Rust) |
| `@sentry/vite-plugin` | catalog: | app | Render, componentes, animación, estilos o herramientas de la interfaz | ratatui + crossterm + ratatui-image (Rust) |
| `@silvia-odwyer/photon-node` | 0.3.4 | cli, core | Utilidad de runtime | image + ratatui-image |
| `@solid-primitives/event-bus` | 1.1.2 | app, tui | Render, componentes, animación, estilos o herramientas de la interfaz | ratatui + crossterm + ratatui-image (Rust) |
| `@solid-primitives/event-listener` | catalog: | app, ui | Render, componentes, animación, estilos o herramientas de la interfaz | ratatui + crossterm + ratatui-image (Rust) |
| `@solid-primitives/keyed` | 1.5.3 | app | Render, componentes, animación, estilos o herramientas de la interfaz | ratatui + crossterm + ratatui-image (Rust) |
| `@solid-primitives/media` | catalog: | app | Render, componentes, animación, estilos o herramientas de la interfaz | ratatui + crossterm + ratatui-image (Rust) |
| `@solid-primitives/resize-observer` | catalog: | app, ui | Render, componentes, animación, estilos o herramientas de la interfaz | ratatui + crossterm + ratatui-image (Rust) |
| `@solid-primitives/storage` | catalog: | app | Render, componentes, animación, estilos o herramientas de la interfaz | ratatui + crossterm + ratatui-image (Rust) |
| `@solidjs/meta` | ^0.29.0, catalog: | app, ui | Render, componentes, animación, estilos o herramientas de la interfaz | ratatui + crossterm + ratatui-image (Rust) |
| `@solidjs/router` | catalog: | app | Render, componentes, animación, estilos o herramientas de la interfaz | ratatui + crossterm + ratatui-image (Rust) |
| `@standard-schema/spec` | catalog: | core | Runtime funcional, validación de esquemas o capa SQL | rusqlite + serde + serde_json + tokio |
| `@tailwindcss/vite` | 4.3.3 | app | Render, componentes, animación, estilos o herramientas de la interfaz | ratatui + crossterm + ratatui-image (Rust) |
| `@tanstack/solid-query` | 5.91.4 | app | Render, componentes, animación, estilos o herramientas de la interfaz | ratatui + crossterm + ratatui-image (Rust) |
| `@tanstack/solid-virtual` | catalog: | app | Render, componentes, animación, estilos o herramientas de la interfaz | ratatui + crossterm + ratatui-image (Rust) |
| `@tsconfig/bun` | catalog: | cli, core, protocol, sdk, server, tui | Compilación, tipos, formato o pruebas | cargo test + tempfile |
| `@tsconfig/node22` | catalog: | ui | Compilación, tipos, formato o pruebas | cargo test + tempfile |
| `@types/bun` | catalog: | app, cli, core, protocol, sdk, server, tui, ui | Compilación, tipos, formato o pruebas | cargo test + tempfile |
| `@types/node` | catalog: | app, core | Compilación, tipos, formato o pruebas | cargo test + tempfile |
| `@types/which` | 3.0.4 | core | Compilación, tipos, formato o pruebas | cargo test + tempfile |
| `@typescript/native` | catalog: | app, cli, protocol, sdk, server, tui, ui | Utilidad de runtime | según caso; ver tabla |
| `@yuuang/ffi-rs-darwin-arm64` | 1.3.2 | cli | Artefacto nativo precompilado por SO/arquitectura | no aplica: Rust compila nativo por target |
| `@yuuang/ffi-rs-linux-arm64-gnu` | 1.3.2 | cli | Artefacto nativo precompilado por SO/arquitectura | no aplica: Rust compila nativo por target |
| `@yuuang/ffi-rs-linux-x64-gnu` | 1.3.2 | cli | Artefacto nativo precompilado por SO/arquitectura | no aplica: Rust compila nativo por target |
| `@yuuang/ffi-rs-win32-arm64-msvc` | 1.3.2 | cli | Artefacto nativo precompilado por SO/arquitectura | no aplica: Rust compila nativo por target |
| `@yuuang/ffi-rs-win32-x64-msvc` | 1.3.2 | cli | Artefacto nativo precompilado por SO/arquitectura | no aplica: Rust compila nativo por target |
| `bun-pty` | 0.4.11 | core | Pseudo-terminal multiplataforma | portable-pty + libc (nativo Rust) |
| `diff` | catalog: | app, cli, core | Utilidad de runtime | diffview propio |
| `drizzle-kit` | catalog: | core | Runtime funcional, validación de esquemas o capa SQL | rusqlite + serde + serde_json + tokio |
| `drizzle-orm` | catalog: | core | Runtime funcional, validación de esquemas o capa SQL | rusqlite + serde + serde_json + tokio |
| `effect` | catalog: | app, cli, core, protocol, sdk, server, tui | Runtime funcional, validación de esquemas o capa SQL | rusqlite + serde + serde_json + tokio |
| `fast-check` | catalog: | core, server | Compilación, tipos, formato o pruebas | cargo test + tempfile |
| `fuzzysort` | 3.1.0, catalog: | app, core, tui, ui | Utilidad de runtime | búsqueda difusa propia |
| `get-east-asian-width` | catalog: | tui | Utilidad de runtime | ancho东亚 propio |
| `ghostty-web` | github:anomalyco/ghostty-web#e91e38a9ceb13c566ddfa15185a9393849f712a9 | app | Render, componentes, animación, estilos o herramientas de la interfaz | ratatui + crossterm + ratatui-image (Rust) |
| `gitlab-ai-provider` | 6.24.0 | core | SDK de proveedor o adaptador de modelos | reqwest + protocolos OpenAI/Anthropic/Gemini propios |
| `gray-matter` | 4.0.3 | core | Utilidad de runtime | frontmatter propio + serde_yaml |
| `happy-dom` | 20.11.1 | app | Compilación, tipos, formato o pruebas | cargo test + tempfile |
| `htmlparser2` | 8.0.2 | core | Utilidad de runtime | FALTA; equivalente Rust: html5ever/scraper |
| `http-proxy-agent` | 7.0.2 | core | Utilidad de runtime | reqwest::Proxy |
| `https-proxy-agent` | 7.0.6 | core | Utilidad de runtime | reqwest::Proxy |
| `immer` | 11.1.4 | cli, core | Utilidad de runtime | inmutabilidad de Rust |
| `jose` | 6.0.11 | core | Utilidad de runtime | FALTA; equivalente Rust: jsonwebtoken |
| `jsonc-parser` | 3.3.1 | cli, core | Utilidad de runtime | serde_json + comentarios propios |
| `katex` | 0.18.11 | ui | Utilidad de runtime | FALTA (LaTeX) |
| `knobs` | npm:@kitlangton/knobs@0.4.0-next.22 | app, ui | Código del propio monorepo | no aplica: monorepo propio |
| `marked` | catalog: | ui | Utilidad de runtime | renderer propio |
| `mime-types` | 3.0.2 | core | Utilidad de runtime | FALTA; equivalente Rust: mime_guess |
| `miniflare` | 4.20260708.1 | core | Compilación, tipos, formato o pruebas | cargo test + tempfile |
| `picocolors` | 1.1.1 | cli | Utilidad de runtime | sin color en daemon; TUI usa crossterm |
| `prettier` | 3.6.2 | protocol | Compilación, tipos, formato o pruebas | cargo test + tempfile |
| `qr-scanner` | 1.4.2 | app | Render, componentes, animación, estilos o herramientas de la interfaz | ratatui + crossterm + ratatui-image (Rust) |
| `remeda` | catalog: | tui | Utilidad de runtime | utilidades propias de Rust |
| `solid-js` | ^1.9.8, catalog: | app, cli, tui, ui | Render, componentes, animación, estilos o herramientas de la interfaz | ratatui + crossterm + ratatui-image (Rust) |
| `solid-list` | catalog: | ui | Render, componentes, animación, estilos o herramientas de la interfaz | ratatui + crossterm + ratatui-image (Rust) |
| `solid-refresh` | 0.6.3 | cli | Render, componentes, animación, estilos o herramientas de la interfaz | ratatui + crossterm + ratatui-image (Rust) |
| `solid-sonner` | catalog: | ui | Render, componentes, animación, estilos o herramientas de la interfaz | ratatui + crossterm + ratatui-image (Rust) |
| `string-width` | catalog: | tui | Utilidad de runtime | ancho Unicode propio |
| `strip-ansi` | 7.1.2 | tui | Utilidad de runtime | limpieza ANSI propia |
| `tailwindcss` | 4.3.3, catalog: | app, ui | Render, componentes, animación, estilos o herramientas de la interfaz | ratatui + crossterm + ratatui-image (Rust) |
| `tw-animate-css` | 1.4.0 | app | Render, componentes, animación, estilos o herramientas de la interfaz | ratatui + crossterm + ratatui-image (Rust) |
| `typescript` | catalog: | protocol, ui | Compilación, tipos, formato o pruebas | cargo test + tempfile |
| `undici` | 8.12.3 | core | Utilidad de runtime | reqwest |
| `vite` | 8.2.4, catalog: | app, cli, ui | Utilidad de runtime | según caso; ver tabla |
| `vite-plugin-icons-spritesheet` | 3.0.1 | ui | Render, componentes, animación, estilos o herramientas de la interfaz | ratatui + crossterm + ratatui-image (Rust) |
| `vite-plugin-pwa` | 1.3.0 | app | Render, componentes, animación, estilos o herramientas de la interfaz | ratatui + crossterm + ratatui-image (Rust) |
| `vite-plugin-solid` | 2.11.14, catalog: | app, cli, ui | Render, componentes, animación, estilos o herramientas de la interfaz | ratatui + crossterm + ratatui-image (Rust) |
| `web-tree-sitter` | 0.25.10 | cli | Utilidad de runtime | FALTA; equivalente Rust: tree-sitter o syn para Rust |
| `which` | 6.0.1 | core | Utilidad de runtime | resolución PATH propia |
| `ws` | 8.21.0 | cli | Utilidad de runtime | FALTA; equivalente Rust: tokio-tungstenite |
| `zod` | catalog: | core | Runtime funcional, validación de esquemas o capa SQL | serde + validación propia |

## Servicios externos identificados en el código

| Servicio/URL | Dónde | Para qué | Estado AflyxCode |
|---|---|---|---|
| `https://opencode.ai/console` | `core/src/console-access.ts` | Cuenta, planes y facturación | propio: OAuth/credenciales por perfil; proveedores configurables |
| `https://models.dev` | `core/src/provider/*` | Catálogo de modelos y precios | catálogo propio en settings_catalog |
| `api.github.com` | `ext_compat code-review; auth GitHub` | PRs, OAuth device flow | implementado con base configurable |
| `api.openai.com / api.anthropic.com / generativelanguage.googleapis.com` | `providers` | Modelos y tool calling | 3 protocolos nativos |
| `api.telegram.org / Slack / Discord` | `canales` | Mensajería | extensión IM implementada |
| `github.com` | `marketplace Git` | Instalar skills/plugins | extensión marketplace implementada |

## Recomendaciones (rápidas, en Rust)

| Necesidad | Rival | Decisión |
|---|---|---|
| Watcher de archivos | `@parcel/watcher` | Añadir `notify` (Rust, inotify/FSEvents/Windows). |
| P2P entre máquinas | `@number0/iroh` | `iroh` ya es Rust: usarlo o un transporte TCP/QUIC propio. |
| WebSocket | `ws` | `tokio-tungstenite` si hace falta; el contrato actual usa SSE. |
| JWT | `jose` | `jsonwebtoken` solo si un proveedor lo exige. |
| HTML→texto | `htmlparser2` | `html5ever`/`scraper` para webfetch. |
| MIME | `mime-types` | `mime_guess` para media/blob. |
| Syntax highlighting / repo map | `web-tree-sitter`, `@pierre/highlights` | `tree-sitter` (Rust) o `syn` para Rust; gramáticas solo de lenguajes usados. |
| PTY | `node-pty`, `bun-pty` | Ya tenemos `portable-pty` + libc: mantener. |
| TUI | `@opentui`, Solid | Ya tenemos ratatui/crossterm: mantener. |
| SQLite | `drizzle`, `@effect/sql-sqlite` | Ya tenemos rusqlite: mantener. |
| MCP | `@modelcontextprotocol/*` | Ya tenemos `rmcp`: mantener. |
| AI SDK | `@ai-sdk/*`, Claude SDK | Ya tenemos reqwest + protocolos propios: mantener. |

## Estado real en nuestro código (auditoría 2026-12-13, sin compilar)

Cada dependencia rival tiene su equivalente **implementado** en Rust; esto es lo que hay hoy en `Cargo.toml` y dónde vive:

| Rival (JS/TS) | Nuestro crate real | Dónde se usa |
|---|---|---|
| `@opentui` + Solid | `ratatui 0.30` + `crossterm 0.29` | `tui.rs`, `tui/render.rs`, `tui/sidebar.rs`, `tui/terminal.rs` |
| `bun`/`node-pty`/`bun-pty` | `portable-pty 0.9` + `libc` | `tui/terminal.rs`, `pty_pool.rs` |
| `@ai-sdk/*` (proveedores) | `reqwest` + protocolos propios (OpenAI/Anthropic/Gemini + tool calls) | `providers.rs`, `router.rs` |
| `effect` | `tokio 1` + `thiserror`/`anyhow` | todo el runtime async |
| `hono` (servidor HTTP) | `axum 0.8` | `server.rs`, `api_contract.rs`, `ext_compat.rs` |
| `drizzle` + SQLite | `rusqlite 0.32` (bundled) + FTS5 | `store.rs` |
| MCP SDKs | `rmcp 3.12` + cliente propio | `mcp.rs`, `mcp_client.rs`, `mcp_auth.rs` |
| ACP SDK | `agent-client-protocol 5.7` | `acp.rs`, `acp_server.rs` |
| `web-tree-sitter` | repo map nativo (sin crate tree-sitter) | `repo_map.rs` |
| `photon` (imagen) | `image 0.25` + `ratatui-image 10` | `tui/images.rs` |
| `zod` | `serde` + `serde_json` + validación propia | `models.rs`, `agent_tools.rs` |
| `jose`/crypto | `ed25519-dalek 2` + `hmac`/`sha2`/`sha1` | `monetization.rs` (Ed25519), `mcp_auth.rs` (PKCE), `dashboard.rs` (WS) |
| `fuzzysort` | difuso propio | `prompt.rs`, `ext_compat.rs` (búsqueda difusa) |
| `minimatch` | glob propio | `tools/codemode.rs::glob_files` |
| `marked` | render/strip propio | `agent_tools.rs::strip_html`, `tools/diffview.rs` |
| `iroh` (P2P) | **no incluido aún**: pairing vía HTTP del daemon (`/api/ext/remote`) | `ext_compat.rs` (remote pair), `platform.rs` (backends) |
| `@parcel/watcher` | sin crate: refresco por frame/polling en la TUI (árbol, skills y candidatos se recomputan al dibujar) | `tui.rs` (draw), `extensions.rs` |
| `ghostty`/`xterm` | terminal propia sobre PTY real | `tui/terminal.rs` |
| `sentry`/analytics | **no incluido por decisión** (sin telemetría) | — |
| `ws`/`undici` | SSE + WebSocket crudo propio | `server.rs` (SSE), `dashboard.rs` (WS handshake manual) |
| `qrcode` | **no incluido**: el pairing muestra URL de texto | `ext_compat.rs` (pair), diálogo Pairing |
| `git` (CLI) | comandos `git` del sistema vía `std::process` | worktrees, `changes`, checkpoints |
| `openssl`/paytheword | Ed25519 + HMAC propios; cobro QvaPay por HTTPS | `monetization.rs` |

Regla: si un tercero rival no tiene equivalente arriba, queda como brecha explícita (watcher, iroh, QR), no como silencio.
