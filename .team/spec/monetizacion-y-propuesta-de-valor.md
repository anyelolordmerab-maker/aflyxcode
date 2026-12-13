# Monetización y propuesta de valor (PENDIENTE DE DECISIÓN DE PRODUCTO)

Fecha: 2026-12-13. Estado: **documentado, no implementado como oferta comercial**.
Motivo: el usuario pregunta con razón qué se vendería, cómo se cobraría y por qué
alguien pagaría por AflyxCode si hoy no es mejor que los rivales.

## 1. Lo que NO debe hacerse

- No vender “paridad”: un producto que solo iguala a OpenCode/Claude Code/Codex no da motivo de pago.
- No inventar una URL de pago ni un número de cuenta. QvaPay no está integrado con la cuenta del usuario en este repo.
- No pedir al usuario tokens, billetera, app-id/app-secret ni auth_secret para los tests.
- No cobrar por capacidades rotas, stubs, parciales o no verificadas.
- No usar nombres de competidores en el producto (solo en docs/catálogo de proveedores).

## 2. Qué hay hoy (hecho real, no oferta comercial)

- Infraestructura de pago implementada y probada con mock:
  - `/api/ext/billing/invoice` → `POST /v2/create_invoice` de QvaPay (URL pública de pago).
  - `/api/ext/billing/qvapay/charge` → `POST /v2/charge` (cobro directo con `auth_secret`).
  - `/api/ext/billing/balance` → `POST /v2/balance`.
  - `/api/ext/billing/callback` → verificación HMAC del webhook.
  - Licencias Ed25519 de 64 bytes y comisión de marketplace.
- Todo con credenciales por entorno del despliegue; sin credenciales ⇒ `400` accionable.
- Tests: qvapay exacto, Ed25519 manipulado, comisión, callback válido/inválido y E2E HTTP real.

Esto es **tubería de pagos**, no un producto que alguien quiera comprar.

## 3. Cómo se cobraría realmente con QvaPay (cuando haya oferta)

1. El titular crea una app de merchant en QvaPay, completa KYC y vincula cuenta/billetera de retiro.
2.Configura en el despliegue: `AFLYX_QVAPAY_APP_ID`, `AFLYX_QVAPAY_APP_SECRET`, `AFLYX_QVAPAY_WEBHOOK_SECRET`.
3. Vía factura: AflyxCode crea factura; el cliente paga en la URL de QvaPay; el webhook confirma y se activa la licencia Ed25519.
4. Vía cobro directo: el usuario autoriza pagos en QvaPay, entrega `auth_secret` al flujo, y se cobra con idempotencia.
5. El dinero entra al saldo QvaPay del merchant; el retiro a cuenta/billetera lo hace QvaPay, no este repo.
6. Comisión: 0.5% pagada por el usuario en cobro directo; KYC requerido para cobros y retiros.

El producto nunca guarda secrets del usuario en tests ni en el repo; solo variables de entorno del despliegue.

## 4. Qué habría que vender para que tenga sentido

Criterio: debe ser algo que los rivales no tengan o no hagan igual de bien, y que el usuario pueda verificar.

Ideas que encajan con lo ya construido:

| Producto | Valor real frente a rivales | Por qué se pagaría | Estado |
|---|---|---|---|
| **Skill Capability Layer (SCL)** | Una skill que registra tools/hooks/workflows y se ejecuta en sandbox con consentimiento y auditoría. Ningún rival lo combina. | Automatizaciones profesionales reutilizables, no solo Markdown. | Diseñado (`skill-capability-layer.md`), pendiente de implementar (M14). |
| **AflyxCode Auditor** | Auditoría de skills/plugins con firma, hash, trust y bits de seguridad; reportes verificables. | Confianza para equipos que instalan plugins de terceros. | Parcial (trust/licencias),falta producto. |
| **Team Mode** | Equipos multi-modelo con verificador independiente, en solo Rust, con costos y trazas. | Mejor calidad por respuesta, control de gasto. | Implementado en núcleo; falta UX/precio. |
| **Termux-first build** | Binario nativo aarch64-bionic, pequeño, sin Node/Bun, probado en Android/Linux/macOS/Windows. | Único agente serio que corre bien en Termux. | Parcial (release y CI); medir tamaño. |
| **Licencias offline** | Licencias Ed25519 verificables sin servidor. | Funciona en entornos sin red. | Hecho; falta producto comercial. |

La propuesta más fuerte es **SCL + auditoría**: es la mejora sustancial, no la paridad.

## 5. Condición para poner precio

No se anuncia ni se cobra nada hasta que:
1. El mapa esté 100% HECHO o, si queda algo fuera, esté explicado como decisión de producto.
2. La mejora que se venda (SCL/auditoría/team) pase pruebas de usuario reales, no solo unitarias.
3. Exista una página con precio, qué incluye y qué no.
4. La cuenta QvaPay del titular esté configurada por el titular, nunca por este repo.

## 6. Preguntas abiertas para el usuario

- ¿Quieres que el producto comercial sea SCL/auditoría, Team Mode, Termux-first o una suscripción de soporte?
- ¿Precio mensual, pago único por licencia o créditos por uso?
- ¿Qué dispositivos/sistemas se soportan oficialmente para la oferta de pago?

## 7. Regla

Mientras no haya decisión del usuario, este documento queda como **deuda de producto conscientemente asumida**, no como fallo técnico: la infraestructura de pago existe y está probada, pero no hay nada que valga la pena vender todavía.
