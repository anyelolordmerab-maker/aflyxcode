# Spec: Monetización y cumplimiento (`monetizacion`)

> Estado: borrador · Dueño: usuario · Fecha: 2026-12-08

## Problema y objetivo
El usuario quiere monetizar AflyxCode desde Cuba sin infringir leyes ni ToS, y saber cómo podrían pagarle los proveedores por los suscriptores que les traiga. La investigación (2026) muestra que los labs no tienen rev-share público por suscriptores, pero sí existen vías en agregadores, marketplaces y reventa autorizada; y que Cuba no está en las regiones soportadas de Anthropic/OpenAI, con restricciones OFAC cambio en septiembre 2026.

## Historias de usuario
- Como desarrollador en Cuba, quiero un modelo de ingresos que no me exija falsificar ubicación ni violar sanciones.
- Como usuario en país soportado, quiero pagar por funciones premium de la app sin que la app gestione mis claves de proveedor.
- Como creador de skills/plugins/temas, quiero venderlos en un marketplace con comisión transparente.

## Requisitos funcionales (EARS)
- CUANDO la app detecta una región no soportada por un proveedor, DEBERÁ mostrar el catálogo en modo solo información y desactivar compras/upgrades de ese proveedor.
- CUANDO un plan de proveedor se agota, EL SISTEMA DEBERÁ enlazar al checkout del proveedor; la app no procesa ese pago.
- CUANDO se ofrezca un plan Pro/Teams propio, EL SISTEMA DEBERÁ cobrar solo a residentes en jurisdicciones soportadas a través de un merchant de registro legal y declarado, con asesoría de sanciones.
- CUANDO un creador publique un artefacto en el marketplace, EL SISTEMA DEBERÁ declarar la comisión y el destino del pago antes de la publicación.

## Requisitos no funcionales
- Cumplimiento: revisión legal de sanciones OFAC antes de activar cobros; registro de 10 años de facturas (31 CFR §501.601).
- Transparencia: sin ubicación falsa, sin reventa de claves, sin elusión de controles de proveedor.

## Fuera de alcance
- Asesoría legal: toda decisión requiere abogado de sanciones.
- Cobrar a usuarios en Cuba o revender acceso a proveedores allí.

## Modelo de negocio recomendado (5 capas)
1. Core BYOK gratuito y open source → adopción.
2. Pro (suscripción propia, solo jurisdicciones soportadas): sync, sesiones cloud, voz/imágenes alojadas, analytics.
3. Teams/Enterprise: SSO, auditoría, facturación centralizada (referencia de mercado ~$15/usuario/mes).
4. Marketplace de skills/plugins/temas: comisión de la plataforma y rev-share al creador.
5. Gateway/reseller autorizado o programa de partner de agregadores (OpenRouter, clouds): aquí sí hay margen/comisión negociable; también afiliados donde existan.

## Hallazgos de investigación (fuentes verificadas 2026)
- Anthropic Supported Regions Policy (efectiva 12 nov 2026): Cuba NO aparece; aplica a uso personal desde región no soportada y a entidades radicadas/controladas allí. Incumplimiento → suspensión de cuenta.
- OpenAI: lista de países soportados no incluye Cuba (fuente secundaria; la página oficial devolvió 403 al automatizar, verificar manualmente).
- OFAC: reglas de Cuba efectivas 30 sep 2026; §515.578(a) sigue autorizando exportación de servicios de internet a Cuba y pago incidental bajo §515.421 (FAQ 756); desde 30 sep 2026 se eliminó §515.584(h)(2) para cuentas de emprendedores cubanos; desde 5 nov 2026 hay determinación sectorial sobre tecnología/electrónica; transacciones indirectas con Lista Restringida prohibidas (§515.209).
- Pagos: PayPal/Stripe/Payoneer/Wise no atienden residentes en Cuba; falsear dirección rompe sus ToS. Alternativas reguladas: plataformas P2P/MSB con cribado (p. ej. QvaPay) y remesas autorizadas; cripto estable con riesgo y obligaciones de registro. Nada de esto es aprobación legal de una transacción.
- Labs: sin programa público de rev-share por traer suscriptores. Agregadores/marketplaces sí tienen programas de partner; resellers garantizan márgenes (~30% en un programa consultado).

## Decisiones del usuario
- Modelo elegido: combinación completa de las 5 capas, con especial atención a viabilidad legal desde Cuba y proveedores.

## Criterios de aceptación
- [ ] Documento legal revisado por abogado de sanciones antes de activar cualquier cobro.
- [ ] `region_supported` implementado en el catálogo de proveedores (spec `settings-tui` M2).
- [ ] Ninguna ruta de pago en la app para regiones no soportadas.
- [ ] Diseño de marketplace con comisión y rev-share declarados.

## Preguntas abiertas
- ¿Qué entidad/merchant de registro se usará para Pro/Teams? (requiere decisiónLegal + asesoría).
- ¿Qué agregador tiene programa de partner abierto al perfil del usuario? (solicitar directly).
