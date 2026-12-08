# Constitución del proyecto — AflyxCode

Principios que gobiernan TODAS las decisiones técnicas. Los agentes no pueden violarlos; cambiarlos requiere acuerdo explícito del usuario.

## Principios de producto
- El producto es un harness de agentes de código, no un proveedor de modelos. Los modelos se muestran con el **nombre exacto del catálogo del proveedor**; nunca se renombran con marca propia.
- BYOK-first: el usuario trae sus claves y su plan. Contexto, tokens, precios y límites los publica el proveedor; la app los refleja, no los inventa.
- Cuando se agota un plan gratuito, la app informa y ofrece el enlace de upgrade del **propio proveedor** (p. ej. OpenCode Zen → Go). La app no cobra ni gestiona ese pago.

## Calidad de código
- Rust editions 2021, `cargo fmt`, `cargo test --all-targets` y `cargo clippy --all-targets` en verde antes de cualquier merge.
- Cero `unwrap`/`panic!` en producción; errores tipados y mensajes públicos sin detalles internos.
- Todo cambio de comportamiento actualiza su spec viva en `.team/spec/<slug>/`.

## Experiencia de usuario
- Temas y ajustes son configuración observable y persistente; ningún ajuste rompe el arranque del daemon.
- La UI (CLI/TUI) muestra siempre estado, error y salida; sin pantallas vacías ni mensajes ambiguos.

## Seguridad
- Secretos solo por entorno o almacenamiento del sistema; nunca en logs, eventos ni repositorio.
- Entradas externas validadas; hostname loopback y HTTPS salvo excepción explícita; fail-closed en autenticación.
- Auditoría de seguridad y code review antes de release.

## Arquitectura
- Un crate `aflyx` con dos bins (`aflyxd` daemon, `aflyx` CLI); SQLite WAL para estado; HTTP local para la API; MCP stdio/HTTP.
- La configuración vive en `~/.config/aflyx/`; el workspace es una ruta explícita, nunca el directorio del config.
- Integraciones (VS Code, Cloudflare, Termux) son consumidoras de la API, no lógica duplicada.

## Proceso
- Flujo SDD: constitución → spec → plan → tareas → implementación → convergencia.
- Commits atómicos con mensaje convencional; briefings completos a los subagentes; artefactos en `.team/`.
- Velocidad: se paralelizan frentes independientes (máx. 3–4) y se serializan los dependientes.

## Cumplimiento (Cuba / proveedores)
- Cuba no figura en las regiones soportadas de Anthropic ni OpenAI (política vigente 2026): **no** usar sus servicios desde Cuba ni crear cuentas con ubicación falsa.
- **No** revender claves de LLM ni revender acceso a proveedores a usuarios en regiones no soportadas.
- La facturación y el cobro se diseñan para jurisdicciones soportadas, con entidad/merchant de registro legal y asesoría de sanciones OFAC. Nada en este.repo es asesoría legal.
