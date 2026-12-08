# AflyxCode en Termux / Android

Este adaptador permite ejecutar `aflyxd` nativamente en Termux, sin proot. El servidor y sus workflows son procesos locales; no se envía la automatización a Cloudflare.

## Inicio en arranque

1. Instala Termux y Termux:Boot desde fuentes compatibles y con firma compatible con tu instalación de Termux.
2. Compila AflyxCode para `aarch64-linux-android`/el target Android que corresponda a tu toolchain, o instala el binario nativo validado.
3. Coloca la configuración en `~/.config/aflyx/aflyx.toml`, define `[workspace] root = "/ruta/al/proyecto"` (debe existir) y crea el directorio de datos. El path de la base de datos se resuelve respecto al TOML.
4. Copia `boot/aflyxd` a `~/.termux/boot/aflyxd` y dale permiso ejecutable.
5. Abre Termux:Boot al menos una vez y reinicia para comprobar el arranque. Revisa `~/.local/state/aflyx/aflyxd.log`.

El script no adquiere un wake lock automáticamente. Si un workflow de larga duración necesita CPU con la pantalla apagada, el usuario puede ejecutar `termux-wake-lock` manualmente y liberar con `termux-wake-unlock`, entendiendo el coste de batería. No evita que Android o el fabricante detengan/restrinjan la app.

## Acciones del dispositivo

Termux:API requiere la aplicación complementaria y el paquete `termux-api` dentro de Termux. En `[automation]`, la lista `allowed_termux_commands` está vacía por defecto. Añade solo comandos que hayas instalado y revisado, por ejemplo:

```toml
allowed_termux_commands = ["termux-toast", "termux-notification", "termux-battery-status"]
```

No habilites comandos sensibles (SMS, llamadas, contactos, ubicación, micrófono, cámara) como una capacidad general del agente. Añade capacidades de forma individual, con permisos y consentimiento.

## Garantía de ejecución

- Con `aflyxd` vivo, los triggers `interval` se ejecutan desde el scheduler local; `startup` se dispara al iniciar el servicio. Las ejecuciones se registran en SQLite.
- `manual` solo corre cuando un cliente/API lo solicita.
- `file_changed` no está soportado todavía.
- Si Android mata el proceso, no se ejecutan triggers hasta que el servicio vuelva a arrancar. Termux:Boot ayuda a reiniciar tras boot, pero no equivale a un servicio Android nativo con garantía de ejecución.
- Para alarmas exactas, ejecución garantizada, accesibilidad/UI automation o integración profunda de sistema se necesita una app companion Android con APIs oficiales, permisos visibles y política de Play Store; no se puede simular desde Rust/Termux.


## v0.8 CLI/TUI client

Build both binaries on-device (or use a verified release built for `aarch64-linux-android`):

```sh
cargo build --release --bins
export AFLYX_API_TOKEN="$(openssl rand -hex 32)"
export AFLYX_API_SCOPES="status:read,context:plan,memory:read,extensions:read,workspace:read,tasks:read,workflow:read,events:read,chat:run,workflow:create,workflow:approve,workflow:run,workflow:manage,workspace:write,tasks:write,tasks:claim,tasks:worker,memory:write,automation:create,automation:approve"
./target/release/aflyxd --config "$HOME/.config/aflyx/aflyx.toml" serve
```

En otra sesión de Termux:

```sh
export AFLYX_API_TOKEN="..."
export AFLYX_SERVER="http://127.0.0.1:8787"
./target/release/aflyx status
./target/release/aflyx capabilities
./target/release/aflyx tui
```

El ejemplo de scopes de escritura es deliberadamente explícito: no copies permisos de workflows o escritura si no deseas habilitarlos. El token es un límite local de usuario único, no RBAC multiusuario. Para persistir el servidor en Android, consulta las limitaciones de Termux:Boot, Doze y batería descritas arriba; este cliente no puede mantener el proceso vivo por sí solo.

## MCP client outbound on Termux (v0.11)

Outbound MCP servers are opt-in in `aflyx.toml`. Use absolute executable paths; for a Node/Bun/Python script whose shebang uses `/usr/bin/env`, pass only the required environment variables (commonly `PATH` and, if required, `HOME`) through `pass_env`. The child receives no other inherited environment. Keep the configured server count small on phones; the implementation caps it at 16, starts processes lazily, serializes calls per server, and reaps idle connections after five minutes. `aflyxd` must remain alive for the pool to exist. Do not treat this as Android background execution: Doze, force-stop and OEM process management still apply.

Grant `mcp:call` only after reviewing the exact `allowed_tools` entries. `mcp:read` permits discovery but not invocation. The MCP child runs with the same OS identity and filesystem permissions as `aflyxd`; this is not a kernel sandbox.
