# Anexo operativo: monetización vía QvaPay

> Fuentes: documentación oficial qvapay.com/docs (consultada 2026-12-08), guía Nexempleo (nov 2026), docs QvaPay `withdraw/us-rails`. Verificado con webfetch.

## Veredicto

**SÍ se puede monetizar con QvaPay desde Cuba**, como riel de cobro para software propio (licencias, suscripción Pro, marketplace de skills/temas). **NO** como forma de eludir las restricciones de proveedores de LLM: QvaPay es un MSB sujeto a BSA/AML y OFAC, y aplica sus propias reglas de KYC y declaraciones. El comprador también debe tener cuenta verificada en QvaPay.

## Tres límites que condicionan el diseño

1. **El pagador necesita QvaPay con KYC aprobado.** `POST /v2/charge` falla con `KYC_REQUIRED {party:"payer"}` si el comprador no verificó identidad. El saldo recibido no requiere KYC, pero moverlo sí. → QvaPay cubre bien clientes en Cuba/LatAm y a usuarios que ya usen QvaPay; para el resto hace falta otro merchant fuera de Cuba.
2. **Retiro a cuenta propia en EE. UU. suspendido.** Desde nov 2026, un titular en Cuba que retira por `BANK`, `PAYPAL`, `ZELLE`, `WISE`, etc. debe declarar `us_payment` (destinatario, propósito, factura PDF) y la opción "cuenta mía" responde `403 CU_OWN_ACCOUNT_SUSPENDED`. → El cobro entra en QvaPay; el retiro práctico es a rieles cubanos (`BANK_CUP`, `CLASICA`, `USDCASH`) o salida cripto con su autocertificación.
3. **No resuelve ToS de proveedores.** Anthropic (política efectiva 12 nov 2026) no incluye Cuba. Vender *software* a terceros en países soportados es distinto a revender acceso a modelos. → La app vende licencias propias; el usuario trae su clave (BYOK) y contrata el plan directamente con el proveedor.

## Cómo cobrar exactamente

### Riel A — Venta única (rápido, sin backend propio)
- Endpoint: `POST https://api.qvapay.com/user/payment-links` con Bearer del usuario, body `{name, product_id, amount}`. Devuelve `id` y link compartible.
- Webhook: al crear la factura se registra `webhook_url`; QvaPay hace `POST` con la transacción cuando se paga → confirmar licencia.
- Uso: enlace "Aflyx Pro anual" en la web/README; licencia entregada por clave firmada (JWT con `exp`, `plan`, `user_uuid`), verificable offline por la CLI.
- Coste: sin comisión de cargo automático (0.5% solo aplica a `charge`); ver comisiones de retiro en coins.qvapay.com.

### Riel B — Suscripción mensual (recomendado)
- Alta: `Mis Aplicaciones` en qvapay.com/dev → crear app → copiar **App ID (UUID)** y **App Secret** (se muestra una sola vez). Activar permiso `allowed_payment_auth`.
- Autorización del usuario: endpoint "Autorizar Pagos" devuelve una URL; el usuario elige el **límite** y autoriza. El callback entrega `auth_secret` (credencial por usuario y autorización).
- **Importante (fechas)**: autoraciones vencen a los **30 días**; el usuario debe reautorizar. `auth_secret` es obligatorio desde **24 dic 2026** (`401 PAYMENT_AUTH_TOKEN_REQUIRED`). Nunca enviarlo al navegador ni guardarlo en la CLI: vive solo en el backend.
- Cobro mensual: `POST https://api.qvapay.com/v2/charge` con headers `app-id` + `app-secret` y body:
  `{amount, user_uuid, description, remote_id, idempotency_key, auth_secret}`.
  - `idempotency_key`: 8–64 caracteres, distinta por cobro (p. ej. `pro-2026-12-uuid`); reintentar con la misma clave devuelve el cobro original (`duplicate:true`). Se recuerda 24 h.
  - Límites: 1 cobro/s por app, 1 cada 3 s por usuario.
  - Comisión: **0.5% pagada encima por el pagador**; el comercio recibe el monto completo (GOLD exento). Si el pagador quiere usar todo su saldo, debe dejar margen.
  - Errores accionables: `PAYMENT_AUTH_EXPIRED` → reautorizar; `PAYMENT_AUTH_LIMIT_EXCEEDED` → mostrar `limit`/`remaining`; `INSUFFICIENT_BALANCE` → pedir recarga; `KYC_REQUIRED` → llevar a `/onboarding`.
- Webhooks: confirmar pago y actualizar licencia; guardar `transaction.uuid`.

### Riel C — Marketplace de skills/plugins/temas
- Requisitos: cuenta **habilitada como vendedor** (rollout gradual: hoy solo cuentas autorizadas) + **KYC** completo.
- `POST /market/shops` con Bearer, `{name, description, country:"CU", category:"digital"|"services"}` → tienda en `pending` hasta aprobación de un administrador.
- `POST /market/products` (o similar, ver docs) con `kind:"digital"` y entregable; el comprador paga con saldo y el vendedor recibe el neto al instante.
- Comisión marketplace: tasa por tienda típicamente **3–5%** (default 4%), descontada del payout; vendedores GOLD pagan 1% menos. Los productos digitales pasan a `fulfilled` automáticamente al comprar.
- `balance_only:true` es para entregas físicas en Cuba; no aplica a artefactos digitales.

## Arquitectura sugerida en el producto

- La CLI **nunca** guarda `app-secret`, `auth_secret` ni tokens de pago: solo una licencia firmada y verificable offline.
- Backend mínimo (Cloudflare Worker propio o servidor pequeño): recibe webhooks, guarda `user_uuid ↔ plan ↔ exp`, renueva licencias y llama a `/v2/charge`.
- `qvapay` queda como **adaptador de pago opcional** en settings: `payment_provider = qvapay | external | none`. El catálogo de modelos sigue siendo BYOK y con `region_supported`.
- Flujo de upgrade de plan de proveedor (Zen → Go) se mantiene separado: eso lo paga el proveedor directamente, sin QvaPay.

## Cumplimiento y reglas de oro

- Cuenta KYC real, datos verdaderos; sin direcciones falsas en PayPal/Stripe/Wise (no atienden residentes en Cuba y congelan saldo).
- Declarar ingresos en Cuba como trabajador por cuenta propia o MIPYME (Resolución 102/2026 eliminó la autorización previa para cuentas en divisas).
- Retiro desde Cuba por rieles de EE. UU.: declarar `us_payment` con factura PDF (≤10 MB) vía `GET /withdraw/us-rail`; no usar la opción "cuenta mía".
- Registro de cobros (fecha, cliente, importe, vía) para riesgos fiscales/AML; respetar Travel Rule en envíos ≥ $3,000.
- **Revisión de abogado de sanciones antes de activar cobros**; este anexo no es asesoría legal.

## Criterios de aceptación añadidos a `monetizacion`

- [ ] Cuenta QvaPay con KYC aprobada y, si se usa marketplace, habilitación como vendedor + tienda aprobada.
- [ ] Adaptador `qvapay` implementado con webhooks, idempotencia y renovación de `auth_secret` cada 30 días.
- [ ] Licencia firmada verificable offline; cero secretos de pago en la CLI.
- [ ] Prueba con montos pequeños antes de cobrar suscripciones reales.
