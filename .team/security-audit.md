# Auditoría de seguridad — AflyxCode v0.11.0

**Fecha:** 2026-12-08 · **Proyecto:** `aflyx-v4` · **Auditor:** `security-auditor` (solo lectura)

**Método:** checklist OWASP Top 10 sobre el código en alcance, búsqueda de secretos en el árbol de trabajo, revisión de autenticación por endpoint, permisos de ficheros y rutas, y verificación de dependencias contra el RustSec Advisory DB. `cargo audit` no se pudo ejecutar en este entorno (sin shell); la comprobación de dependencias fue manual y dirigida. La skill `security-audit` no está instalada en este entorno; se aplicó el checklist equivalente.

**Alcance:** `crates/aflyx/src/**/*.rs`, `Cargo.toml`/`Cargo.lock`, `integrations/vscode`, `cloudflare/` y `platform/android`.

## Resumen

| Severidad | Nº |
|---|---|
| Crítico (P0) | 0 |
| Alto (P1) | 1 |
| Medio (P2) | 3 |
| Bajo (P3) | 13 |
| Informativo (P4) | 6 |

**Veredicto global: NO APTO** (P1 en el gateway Cloudflare).
**Núcleo Rust (`crates/`, `integrations/`, `platform/`): APTO CON OBSERVACIONES** (3 P2).

## Tabla de hallazgos

| ID | Severidad | Ubicación | Hallazgo | Impacto | Remediación |
|---|---|---|---|---|---|
| A-01 | **Alto** | `cloudflare/worker.ts:15-25` (inyección en `:23`) | El gateway no autentica al cliente: toda petición `/v1/*` se reenvía con el token del servidor inyectado | Acceso no autenticado a la API local con los scopes del token: lectura total de workspace/memorias/eventos y, con scopes de escritura, escritura y ejecución de comandos vía workflows | Validar `Cf-Access-Jwt-Assertion` (Access) o un token de cliente propio antes de inyectar; fallar cerrado; limitar scopes del token upstream |
| M-01 | **Medio** | `crates/aflyx/src/config.rs:311-313`; `providers.rs:104-107,143-147,191-195` | `base_url` de proveedores solo se valida como no vacío: admite `http://` | Claves LLM y prompts viajan en claro si el operador configura `http://` (typo o proxy interno); contradice la afirmación de TLS en la documentación | En `Config::validate`, parsear con `url::Url` y exigir `https` salvo loopback; rechazar userinfo y fragment |
| M-02 | **Medio** | `crates/aflyx/src/providers.rs:18-22` | El cliente HTTP de proveedores sigue redirecciones (política por defecto de reqwest) | Fuga de `x-api-key`/`x-goog-api-key` en una redirección cross-host: reqwest solo elimina `Authorization`/`Cookie`/`Proxy-Authorization`, no las cabeceras propias de clave | `.redirect(reqwest::redirect::Policy::none())` al construir el cliente |
| M-03 | **Medio** | `Cargo.lock` (`libsqlite3-sys 0.30.1`, `rusqlite 0.32.1`) | RUSTSEC-2026-0459: corrupción de memoria en SQLite (CVE-2026-119375, CVSS 6.8); afecta `<0.39.0` | Requiere un atacante local capaz de escribir el par DB+WAL; en Termux (un usuario) el riesgo práctico es bajo, pero es una dependencia vulnerable conocida | Actualizar a `rusqlite >=0.41` (`libsqlite3-sys >=0.39.0`, requiere Rust 1.89) o enlazar un SQLite del sistema parcheado |
| B-01 | Bajo | `crates/aflyx/src/store.rs:56-62` | La DB SQLite y sus ficheros WAL/SHM se crean con el umask por defecto (0644/0755 típicos) | En hosts multiusuario, otro usuario local puede leer prompts, memorias, salidas de workflows y eventos; en Android el sandbox de la app lo contiene | Crear directorios `0700` y fijar `0600` en DB, `-wal` y `-shm` tras abrir |
| B-02 | Bajo | `crates/aflyx/src/config.rs:44-45,148-159` | `workspace.root` por defecto es `"."` y se resuelve contra el directorio del config (`~/.config/aflyx`) | Con `workspace:write` se puede sobrescribir `aflyx.toml` (p. ej. añadir un servidor MCP stdio que ejecute un binario) → escalada tras reinicio; también sobrescribir skills/plugins | Default al cwd o exigir `root` absoluto explícito; rechazar `root == directorio del config` |
| B-03 | Bajo | `crates/aflyx/src/server.rs:807` | La "aprobación" de `workspace/write` es un booleano que envía el cliente (`req.approved`) | Cualquier portador del token con `workspace:write` escribe sin aprobación interactiva; el flag no aporta seguridad | Modelar la aprobación como control real o documentar que el token ES la aprobación; separar scope de escritura aprobada |
| B-04 | Bajo | `crates/aflyx/src/local_automation.rs:277,402`; `automation.rs:86` | Los ejecutables allowlisted se resuelven por `$PATH` | Si `PATH` contiene un directorio escribible (en Termux `$PREFIX/bin` lo es para el usuario), se puede shadowear un binario permitido | Resolver a ruta absoluta de un directorio de confianza y verificar el binario; o exigir rutas absolutas |
| B-05 | Bajo | `crates/aflyx/src/workspace.rs:96-100` vs `:154,:161` | TOCTOU entre la comprobación de symlinks/`..` y el uso (`fs::copy`, `rename`) | Carrera de symlink: otro proceso con escritura en el workspace podría leer/escribir fuera del root; documentado en SECURITY.md | `openat2(RESOLVE_BENEATH)` en Linux, `cap-std`, o `O_NOFOLLOW` + dirfd |
| B-06 | Bajo | `crates/aflyx/src/local_automation.rs:249-256,495-510` | El deadline global del workflow no mata el grupo de procesos: solo el timeout por acción llama a `terminate_process_tree` | Nietos huérfanos que consumen CPU/red tras cancelar el workflow | Guard de cancelación (Drop) que invoque `terminate_process_tree`, o `select!` con cleanup |
| B-07 | Bajo | `crates/aflyx/src/automation.rs:133` | El timeout del scheduler legacy solo mata al hijo directo | Descendientes huérfanos (mismo impacto que B-06) | `process_group` + kill del grupo |
| B-08 | Bajo | `providers.rs:73`; `mcp_client.rs:206-213` | Las respuestas HTTP se bufferizan completas antes de comprobar tamaño/límite | DoS de memoria con un proveedor o servidor MCP comprometido/malicioso que envíe una respuesta enorme | Verificar `Content-Length` y leer con límite (`http_body_util::Limited` o `bytes_stream`) |
| B-09 | Bajo | `crates/aflyx/src/mcp_client.rs:110-119,206-208` | Lock global retenido durante `connect` (15 s) y lock por servidor durante `call` (60 s) | Un servidor MCP lento bloquea las operaciones MCP de todo el proceso (DoS de disponibilidad) | No retener el lock durante `await`: entradas `Arc` y lock fino por servidor |
| B-10 | Bajo | `crates/aflyx/src/server.rs:52-62,110-127` | `/v1/capabilities` y `/v1/security/policy` autentican pero no comprueban scope | Cualquier token válido enumera scopes concedidos y la ruta absoluta del workspace | Exigir `status:read` en ambos handlers |
| B-11 | Bajo | `platform/android/termux/boot/aflyxd:7-9,25-26` | Logs y PID con permisos por defecto; el PID se reutiliza sin validar el proceso | Logs de error legibles por otros usuarios locales; un PID reciclado impide arrancar el daemon | `umask 077`, `chmod 600`, validar `/proc/$PID/cmdline` antes de `kill -0` |
| B-12 | Bajo | `crates/aflyx/src/memory.rs:40-80` | La detección de secretos es una blocklist de patrones | Falsos negativos: claves desconocidas se persisten en la DB y se pueden recuperar por la API | Documentar; no persistir memorias con secretos; heurística de entropía opcional |
| B-13 | Bajo | `crates/aflyx/src/policy.rs:53-69` | Comparación de token en tiempo constante salvo la longitud (retorno temprano) | Oráculo de longitud del token (mínimo 32); documentado en SECURITY.md | Comparar `SHA-256` del token (longitud fija) en tiempo constante |
| I-01 | Info | `server.rs:33`; `providers.rs:14` | Token y claves API en `String` sin `zeroize`/`secrecy` | Copias en memoria y en el heap recuperables por volcados | `secrecy::SecretString` y `zeroize` |
| I-02 | Info | `crates/aflyx/src/server.rs:197` | `e.to_string()` devuelve detalles internos (rutas, errores SQLite) al cliente autenticado | Divulgación de rutas y estructura interna | Mapear a errores públicos y loguear el detalle |
| I-03 | Info | `crates/aflyx/src/local_automation.rs:280-320` | `env_clear` pero se restaura `HOME`/`PATH`: los procesos aprobados leen todo el home | Es ejecución aprobada con privilegios del daemon (documentado); `~/.ssh` queda accesible | Limitar `HOME` al workspace o documentar el riesgo por proyecto |
| I-04 | Info | `crates/aflyx/src/mcp_client.rs:46` | `pass_env` puede reenviar cualquier variable (p. ej. `AFLYX_API_TOKEN`) a servidores MCP | Fuga de secretos a un MCP de terceros si el operador lo configura | Denylist de variables sensibles |
| I-05 | Info | `Cargo.lock` | `quinn-proto 0.11.19` aparece como dependencia opcional (http3) de `reqwest 0.13.5` | No se compila con las features actuales; ruido en `cargo audit` | Confirmar con `cargo tree` y no habilitar http3 sin actualizar |
| I-06 | Info | `cloudflare/public/index.html:2` | CSP con `script-src 'unsafe-inline'` y sin `frame-ancestors` | Si aparece un sink XSS, el token en memoria es robable; clickjacking posible | Hashes/nonces en `script-src` y `frame-ancestors 'none'` |

## Detalle de los hallazgos principales

### A-01 · Gateway Cloudflare sin autenticación de cliente (Alto)

`cloudflare/worker.ts:15-25`: cualquier petición cuyo path empiece por `/v1/` se proxya al origen y en `:23` se hace `headers.set("Authorization", \`Bearer ${env.AFLYX_EDGE_TOKEN}\`)`. No se comprueba ninguna credencial del cliente (ni JWT de Cloudflare Access, ni bearer propio): el worker es un proxy abierto que inyecta el token.

Escenario de ataque: con el worker desplegado (un `wrangler deploy` lo publica en `workers.dev` si no se desactiva) y el origen alcanzable, un atacante en Internet llama a `/v1/workspace/read`, `/v1/memory/search` o `/v1/events` y obtiene datos del usuario sin conocer el token. Si `AFLYX_API_SCOPES="*"` (necesario para los flujos de agente), también puede crear/aprobar/ejecutar workflows locales: con el allowlist por defecto (`python3`, `node`, `git`, ...) eso equivale a ejecución de código como el usuario.

Condiciones: el `Host` debe ser loopback para `authorized()` (`server.rs:35-47`), así que el túnel debe reescribir la cabecera (`httpHostHeader`). `SECURITY.md:25` ya advierte de poner Cloudflare Access delante, pero el código no lo exige ni lo valida y el despliegue por defecto queda abierto. Sin mitigación, es el hallazgo más grave del proyecto.

Remediación: exigir en el worker un JWT de Access válido (verificar firma contra el JWKS del team domain) o un token de cliente dedicado; si falta, `401` antes de tocar el token upstream. Además, borrar cabeceras `Cf-Access-*`/`X-Forwarded-*` del cliente, limitar los scopes del token upstream y añadir rate limiting.

### M-01 · Claves LLM sobre HTTP en claro (Medio)

`config.rs:311-313` solo comprueba que `base_url` no esté vacío. `providers.rs` la usa tal cual (`:104-107`, `:143-147`, `:191-195`) y adjunta las claves en `x-api-key` (`:109`, `:147`) o `x-goog-api-key` (`:200`). Un `base_url = "http://..."` (typo, proxy interno, endpoint corporativo) envía claves y prompts sin cifrar, en contra de lo que afirma la documentación de seguridad. Remediación: en `Config::validate`, parsear la URL y exigir `https` salvo host loopback, rechazando userinfo y fragment.

### M-02 · Fuga de claves por redirección (Medio)

`providers.rs:18-22` construye el cliente de proveedores sin política de redirección. reqwest sigue hasta 10 redirecciones y elimina `Authorization`/`Cookie`/`Proxy-Authorization` al cambiar de host, pero no cabeceras personalizadas como `x-api-key` o `x-goog-api-key`. Un upstream comprometido (o un MITM favorecido por M-01) puede responder `302` a un host atacante y recibir la clave. Remediación: `Policy::none()` o una política que rechace redirecciones cross-origin.

### M-03 · `libsqlite3-sys 0.30.1` vulnerable (Medio)

RUSTSEC-2026-0459 (SQLite CVE-2026-119375) afecta a versiones `<0.39.0`; el lock fija `libsqlite3-sys 0.30.1` (vía `rusqlite 0.32.1`). Explotabilidad: requiere escritura local sobre la DB y su WAL, por lo que en el despliegue Termux mono-usuario el riesgo práctico es bajo; en un host compartido, con B-01 (DB legible) la combinación empeora. Remediación: subir a `rusqlite >=0.41` (requiere Rust 1.89) y añadir `cargo audit`/`cargo deny` a CI.

## Áreas revisadas sin hallazgos

- **Autenticación HTTP:** todas las rutas salvo `/health` exigen token (`server.rs:35-47,49`); el bind no-loopback se rechaza en configuración; token mínimo de 32 caracteres; límite de cuerpo de 2 MiB (`server.rs:1242`); comprobación de `Host` loopback (defensa anti DNS-rebinding).
- **SQL:** todas las consultas de `store.rs` están parametrizadas; no hay concatenación de SQL (el patrón `LIKE` se pasa como parámetro).
- **Sandbox de workspace:** `Workspace::resolve` rechaza rutas absolutas, `..`, prefijos y symlinks por componente, con contención por `starts_with` del root; TOCTOU documentado (B-05).
- **Ejecución local:** `Command::new(programa, args)` sin shell, `env_clear`, allowlist exacta de ejecutables y bloqueo de intérpretes de shell como programa, límite de 32 acciones, timeouts por acción y globales, salida acotada, grupo de procesos propio.
- **MCP:** URL HTTP solo HTTPS salvo loopback, bearer sin caracteres de control, nombres de herramienta por allowlist exacta, argumentos acotados a 256 KiB.
- **Proveedores:** claves solo desde variables de entorno, nunca en config, eventos ni logs; sin `Debug` que las imprima.
- **`integrations/vscode`:** token en `SecretStorage`, HTTPS obligatorio salvo loopback, `redirect: 'error'`, validación estricta de rutas de workspace.
- **UI web:** token solo en memoria de la pestaña; render con `textContent` (sin sinks XSS con datos del servidor); `redirect: 'error'` en `fetch`.
- **Secretos en el repositorio:** árbol de trabajo limpio (los únicos matches son patrones de detección y documentación); `.git/config` sin credenciales; historial local de 3 commits sin secretos visibles.
- **Dependencias:** además de M-03, se verificaron contra RustSec y no están afectadas en las versiones fijadas: `serde_json 1.0.157`, `url 2.5.9`, `rustls-webpki 0.103.17`, `rmcp 3.12.1`, `tracing-subscriber 0.3.23`, `time 0.3.55`, `tokio 1.54.1` (queda una advisory informativa de unsoundness en tokio, sin impacto en el código propio), `axum`, `reqwest`, `hyper` y `agent-client-protocol` (sin advisories publicadas).

## Limitaciones

- No se pudieron ejecutar `cargo audit`, `cargo deny`, tests ni herramientas SAST/secret-scanning: el entorno es de solo lectura y sin shell. La revisión de dependencias fue manual contra RustSec para las crates principales; el resto requiere `cargo audit` en CI.
- No se pudo inspeccionar todo el historial de git con `gitleaks`/`trufflehog`; solo el árbol de trabajo y la configuración/logs de git.
- Los límites TOCTOU y la falta de sandbox a nivel de sistema operativo están documentados y aceptados en `SECURITY.md`; se listan como Bajo/Info, no como vulnerabilidades nuevas.
- `platform/android` solo contiene el script de arranque de Termux:Boot; no hay `AndroidManifest.xml` ni permisos Android que auditar en este árbol.
