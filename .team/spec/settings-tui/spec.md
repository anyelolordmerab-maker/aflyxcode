# Spec: Settings y temas CLI/TUI (`settings-tui`)

> Estado: revisada · Dueño: usuario · Fecha: 2026-12-08

## Problema y objetivo
El usuario quiere paridad con los harnesses competidores: poder configurar temas, ajustes de CLI/TUI y ver el catálogo de modelos de sus proveedores con sus nombres reales, contextos y límites. Hoy la configuración es un TOML de daemon sin comandos de usuario ni tema; los proveedores están cableados pero no se exponen como catálogo navegable ni se comunican los límites de plan.

## Historias de usuario
- Como usuario, quiero `aflyx settings show/set` para ver y cambiar mi configuración sin editar TOML a mano.
- Como usuario, quiero elegir entre varios temas de CLI/TUI y que se apliquen de inmediato.
- Como usuario, quiero ver la lista de modelos de mis proveedores con su **nombre de catálogo**, contexto y precio publicado por el proveedor.
- Como usuario, cuando mi plan gratuito se agote, quiero que la app me diga qué plan del proveedor contratar y me lleve a su página oficial de upgrade.

## Requisitos funcionales (EARS)
- CUANDO se ejecuta `aflyx settings show`, EL SISTEMA DEBERÁ imprimir la configuración efectiva, marcando secretos como `[redactado]` y mostrando la ruta del archivo.
- CUANDO se ejecuta `aflyx settings set <clave> <valor>`, EL SISTEMA DEBERÁ validar el valor contra el esquema, escribirlo atómicamente en `settings.toml` y confirmar el cambio.
- CUANDO se ejecuta `aflyx settings theme <nombre>`, EL SISTEMA DEBERÁ aplicar el tema a CLI y TUI en la sesión actual y persistirlo.
- CUANDO se listan proveedores/modelos, EL SISTEMA DEBERÁ mostrar el nombre exacto del proveedor y del modelo, ventana de contexto, precio y fuente de esos datos ("proveedor"/"catálogo local"), sin inventar capacidades.
- CUANDO una llamada devuelve error de cuota/plan agotado (429 / error de plan), EL SISTEMA DEBERÁ mostrar el nombre del plan superior del proveedor y un enlace `upgrade_url` configurable del proveedor, con el aviso de que la contratación la gestiona el proveedor.
- CUANDO el proveedor no está soportado en la región del usuario, EL SISTEMA DEBERÁ marcarlo como no disponible y NO ofrecer compra ni upgrade dentro de la app.
- CUANDO se guarda un ajuste inválido, EL SISTEMA DEBERÁ rechazarlo con un mensaccion accionable y dejar la configuración anterior intacta.

### Patrones adoptados de OpenCode v2 (ver `.team/opencode-v2-map.md`)
- CUANDO se resuelve un ajuste, EL SISTEMA DEBERÁ aplicar precedencia: **bundled < global < proyecto < flag CLI < entorno**.
- CUANDO se carga un tema, EL SISTEMA DEBERÁ aceptar JSON con `defs` (hex / ansiname / ansi256) y `theme` (mapa nombre→color), con prioridad config/CLI > global (`~/.config/aflyx/themes/`) > bundled y > proyecto (`.aflyx/themes/`).
- CUANDO se cargan keybinds, EL SISTEMA DEBERÁ leer un mapa `action → tecla` en settings y permitir anularlo por proyecto; sin atajos que bloqueen `Ctrl+C`/`Ctrl+D` de salida.
- CUANDO se descubren agentes y comandos, EL SISTEMA DEBERÁ leer `agents/*.md` y `commands/*.md` globales y de proyecto con frontmatter (`description`, `mode`, `color`, `permissions`, `agent`) y sustituir `$ARGUMENTS` en el cuerpo; sin npm/Bun ni paquetes externos.
- **OpenCode Zen/Console SE soporta como proveedor** (uno más, igual que Anthropic/OpenAI/OpenRouter): el usuario configura su clave y elige modelos con su ID nativo (`opencode/<model-id>` en la app). Endpoints publicados: `https://opencode.ai/inference/openai/v1/chat/completions` (y `/responses`), `https://opencode.ai/inference/anthropic/v1/messages`, `https://opencode.ai/inference/google/v1beta/...`, `https://opencode.ai/inference/systemone/v1/systemone`; catálogo en `https://opencode.ai/inference/v1/models`.
- CUANDO el catálogo de OpenCode Zen marca un modelo como gratuito, EL SISTEMA DEBERÁ reflejar la nota oficial ("los modelos gratuitos requieren el cliente OpenCode; otros clientes deben usar modelos de pago o Go") y ofrecer el enlace de upgrade a **Go** del propio proveedor, sin cobrar dentro de la app.
- NO se adopta `cloud-api.near.ai` como backend propio ni el endpoint `/zen/go/v1/usage` como fuente de verdad de nuestra app: el catálogo se obtiene de `/inference/v1/models` y se guarda como dato con `source`/`fetched_at`.

## Requisitos no funcionales
- Arranque de la CLI con settings cargados: < 100 ms sin red.
- Sin red: el catálogo local funciona; el catálogo remoto degrada a caché con aviso.
- Compatibilidad: Termux/Android (aarch64), Linux, macOS; sin dependencias GUI nativas obligatorias.
- Accesibilidad: temas con contraste AA; tema por defecto legible en terminales de 256 colores.

## Fuera de alcance
- Cobros, suscripciones o pago dentro de la app (va en la spec `monetizacion`).
- Renombrar modelos o crear "modelos Aflyx".
- Migrar toda la TUI a otra librería (se hará en un bloque posterior).

## Criterios de aceptación
- [ ] `aflyx settings show/set/theme` funcionan y son testeados.
- [ ] Archivo `settings.toml` con esquema versionado; escritura atómica; secretos redactados.
- [ ] Al menos 4 temas con contraste verificado, aplicables a CLI y TUI.
- [ ] Catálogo de modelos muestra nombres de proveedor, nombres de modelo, contexto/precio y su fuente.
- [ ] Error de cuota muestra ruta de upgrade del proveedor y aviso de gestión externa.
- [ ] Región no soportada marca el proveedor como no disponible y bloquea upgrade.

## Preguntas abiertas
- Ninguna que bloquee. Decisión documentada: los `upgrade_url` se configuran por proveedor (datos, no código) para reflejar cambios de planes sin recompilar.
