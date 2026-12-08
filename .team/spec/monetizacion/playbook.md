# Playbook de monetización: copiar el modelo de la competencia con coste cero

> Fuentes: pricing público consultado 2026-12-08 (OpenCode Go/Zen, Cursor, Claude Code, Kilo Code, Cline, marketplaces de skills). Precios orientativos; verificar antes de fijar los propios.

## Principio

Construir, probar y lanzar **no debe costar nada**. Los rivales no cobran por construir: cobran por **valor añadido** sobre un core gratuito. Copiamos esa forma, no sus herramientas de pago.

## Cómo monetizan los rivales (patrones verificados)

| Patrón | Ejemplo real 2026 | Precio de referencia |
|---|---|---|
| Core open source + BYOK | OpenCode, Kilo Code, Cline | Gratis; el modelo lo paga el usuario |
| Plan individual Pro | Cursor Plus $8; ClinePass/Kilo Pass $9.99; Claude Code con Claude Pro $20 | ~$10–20/mes |
| Plan "modelos incluidos" | OpenCode Go $10, Go Plus $40 (Zen paga por token + 4.6% + $0.31 por recarga) | $10–40/mes |
| Tier de alto consumo | Claude Max, Cursor Super/Ultra | $100–200/mes |
| Teams por asiento | Kilo Teams $15; Claude Code $20–25; Cursor Teams $30+; Go Teams $20/miembro | $15–30/usuario/mes |
| Enterprise | Custom + uso de API aparte | A medida |
| Marketplace de skills/plugins | Creadores se quedan ~70% (algunas plataformas 90–95%) | Comisión 10–30% |
| Créditos/usage | Zen pay-as-you-go, Kilo Pass | Recarga prepago |

## Traducción a AflyxCode (lo que implementaremos)

| Nivel | Producto Aflyx | Precio propuesto | Se cobra con |
|---|---|---|---|
| Core | `aflyx` + `aflyxd` open source, BYOK, temas, MCP, workflows | **Gratis siempre** | Nada |
| Pro | Sync cifrado de settings/sesiones entre dispositivos, voz e imágenes alojadas, analítica de uso, temas premium, marketplace sin anuncios | **$9.99/mes o $79/año** | QvaPay payment link (anual) y `POST /v2/charge` (mensual) |
| Power | Límites altos de automatizaciones/workflows y agentes concurrentes (features propias, no tokens) | **$29/mes** | QvaPay `charge` |
| Teams | Políticas centrales, scopes, auditoría, licencias por asiento, factura única | **$15/usuario/mes** | QvaPay `charge` + backend de licencias |
| Enterprise | SSO, auditoría extendida, soporte, despliegue propio | A medida | Acuerdo + QvaPay/transferencia según jurisdicción |
| Marketplace | Skills, plugins y temas de terceros | Comisión plataforma 25–30%; creador 70–75% | QvaPay marketplace o links + payouts QvaPay |
| Modelos | Catálogo con nombres reales del proveedor; upgrade Zen→Go lo paga el proveedor | **La app no cobra tokens** | Enlace al checkout del proveedor |

**Decisión clave:** no venderemos tokens ni reventaremos claves. Competimos en la capa de producto (UX, TUI, automatización, marketplace), como Kilo/Cline, no en ser proveedor de modelos.

## Stack de coste cero para construir y lanzar

| Necesidad | Herramienta gratuita | Coste |
|---|---|---|
| Código y CI | GitHub público + GitHub Actions (plan free) | $0 |
| Binarios y releases | GitHub Releases | $0 |
| Backend de licencias/webhooks | Cloudflare Workers free tier | $0 hasta volúmenes altos |
| Web y docs | Cloudflare Pages / GitHub Pages | $0 |
| Dominio | `*.workers.dev` / `*.pages.dev` (opcional comprar dominio) | $0 |
| Builds nativos Android | Colab free + Termux, sin proot | $0 |
| Toolchain | Rust/Cargo en Termux, crates.io | $0 |
| Extensión VS Code | Marketplace, publicación gratuita | $0 |
| Pagos | QvaPay (sin cuota mensual; comisión por transacción) | 0.5% en `charge`, 3–5% marketplace |
| Diseño/UI | CSS propio + temas ANSI; sin Figma de pago | $0 |

Únicos costes variables: comisiones por cobro y, opcionalmente, un dominio. No hace falta Stripe, PayPal ni cuenta en EE. UU.

## Secuencia de lanzamiento (todo gratis)

1. Publicar core open source con licencia clara y README con install desde Termux/Linux/macOS.
2. Activar GitHub Actions: `cargo fmt`, `cargo test`, `cargo clippy` en cada PR.
3. Publicar extensión VS Code y binarios en Releases; docs en Pages.
4. Backend mínimo en Cloudflare Worker: webhooks de QvaPay + licencias firmadas (JWT) verificables offline por la CLI.
5. Abrir cuenta QvaPay con KYC, crear app (`app-id`/`app-secret`) con `allowed_payment_auth`; activar payment links.
6. Probar cobros con $1 antes de activar planes.
7. Abrir marketplace: primero themes/skills propios; después invitar creadores con 70–75% para el creador.
8. Cumplimiento: datos reales, declaración de ingresos en Cuba, asesoría de sanciones antes de cobrar; sin cobros a regiones no soportadas por proveedores.

## Criterios de aceptación

- [ ] `git push` → CI verde; release generado sin gasto.
- [ ] Webhook QvaPay activa licencia Pro sin intervención manual.
- [ ] CLI verifica licencia offline; sin secretos de pago en el dispositivo.
- [ ] Marketplace con reparto declarado (creador ≥70%).
- [ ] Ningún pago recibido viola ToS de un proveedor ni exige cuenta falsa.
