# Fixes edge y hardening (A-01, I-06, B-11)

Proyecto: `/data/data/com.termux/files/home/aflyxcode-v4/aflyx-v4` (AflyxCode v0.11.0). Sin despliegue: solo código.

## A-01 [ALTO] Proxy abierto en `cloudflare/worker.ts`

Ahora el worker autentica al cliente **antes** de inyectar `AFLYX_EDGE_TOKEN`:

- `AFLYX_CLIENT_TOKEN`: exige `Authorization: Bearer <token>`. La comparación es en tiempo constante sobre SHA-256 de ambos valores con `crypto.subtle` (no filtra longitud ni prefijo).
- `AFLYX_ACCESS_TEAM_DOMAIN` + `AFLYX_ACCESS_AUD`: valida `Cf-Access-Jwt-Assertion` con firma RS256 contra el JWKS del team domain (`https://<team>.cloudflareaccess.com/cdn-cgi/access/certs`), además de `iss`, `aud` (string o array), `exp` y `nbf` (60 s de tolerancia de reloj). El JWKS se cachea 1 h por isolate y, ante un `kid` desconocido (rotación), se refresca como máximo una vez por minuto para evitar amplificación.
- Si ambos métodos están configurados, **ambos** son obligatorios (defensa en profundidad, según "si además existen…").
- Fail closed: sin ninguna credencial configurada → **500**; configuración Access parcial o team domain no-https → **500**; credencial ausente/incorrecta → **401** (`WWW-Authenticate: Bearer`) sin tocar el upstream.
- Antes de fijar el token upstream se eliminan del request entrante `Authorization`, todas las `Cf-Access-*`, todas las `X-Forwarded-*` y la cookie; también se exige `AFLYX_ORIGIN`/`AFLYX_EDGE_TOKEN`.
- `cloudflare/wrangler.toml`: documentadas las variables nuevas (secrets con `wrangler secret put`).

## I-06 [BAJO] CSP en `cloudflare/public/index.html`

- `script-src` ya no usa `'unsafe-inline'`: hash SHA-256 del único script inline (`sha256-2AePW29qqxIrLBwGa01CwkBKIHcNs+Q4zYKVBUbq+h4=`).
- Añadidos `object-src 'none'` y `base-uri 'none'`.
- `frame-ancestors 'none'` no va en el meta (el navegador lo ignora ahí): se añadió `cloudflare/public/_headers` con esa cabecera CSP, que Workers Assets aplica a los estáticos.
- `style-src` conserva `'unsafe-inline'` porque hay 4 atributos `style=` y un bloque `<style>`; quitarlo requiere mover el CSS a un archivo (seguimiento).

## B-11 [BAJO] `platform/android/termux/boot/aflyxd`

- `umask 077`, directorio de estado `chmod 700`, logs y PID file `chmod 600` (también corrige permisos preexistentes).
- Antes de `kill -0` se valida `/proc/<pid>/cmdline`: solo se considera vivo el daemon si el primer argv tiene basename `aflyxd`; un PID reciclado se descarta y se arranca uno nuevo.

## Verificación realizada

- `npx wrangler deploy --dry-run` → bundle OK (sin deploy).
- `tsc --noEmit --strict` con TypeScript 5.6.3 + `@cloudflare/workers-types` → OK.
- Harness local de Node (no commiteado) sobre `worker.ts` → OK: 500 sin credenciales, 401 sin/incorrecto token, 200 con token correcto y upstream recibe solo `Bearer <edge>`, `cf-access-*`/`x-forwarded-*`/cookie/Authorization del cliente eliminadas, JWT válido aceptado y expirado/aud/iss/firma inválidos rechazados, modo doble credencial exige ambas.
- `sh -n aflyxd` → OK; prueba funcional con HOME temporal: permisos 600/700, segunda ejecución no duplica el daemon y un PID reciclado no se reutiliza.

## Verificación manual con curl (no hay infra de tests en `cloudflare/`)

Origin de eco para ver qué llega al upstream:

```sh
node -e 'require("http").createServer((q,s)=>{console.log(q.method,q.url,q.headers);s.end("ok")}).listen(8787)' &
cd cloudflare
npx wrangler dev --var AFLYX_ORIGIN:http://127.0.0.1:8787 --var AFLYX_EDGE_TOKEN:upstream-secret --var AFLYX_CLIENT_TOKEN:client-secret
```

```sh
curl -si http://127.0.0.1:8787/v1/tasks                                  # 401
curl -si -H 'Authorization: Bearer wrong' http://127.0.0.1:8787/v1/tasks  # 401
curl -si -H 'Authorization: Bearer client-secret' \
  -H 'Cf-Access-Jwt-Assertion: forged' -H 'X-Forwarded-For: 1.2.3.4' \
  -H 'Cookie: CF_Authorization=x' http://127.0.0.1:8787/v1/tasks          # 200
```

En el log del origin debe verse `authorization: Bearer upstream-secret` y ninguna `cf-access-*`, `x-forwarded-*` ni cookie. Proxy abierto (sin variables de auth): `npx wrangler dev --var ...` sin credenciales y `curl` → 500. Con Access real: `curl -H "Cf-Access-Jwt-Assertion: $JWT" ...` (JWT de la cookie `CF_Authorization`); sin JWT, expirado o con otro `aud` → 401.

## Seguimientos

- `style-src 'unsafe-inline'`: mover CSS y atributos `style=` a un archivo para poder hashear.
- `SECURITY.md` aún dice "Keep the API on loopback until the missing controls are implemented": quedó desactualizado.
- `cloudflare/` no tiene `package.json` ni tests: considerar vitest + miniflare para fijar estos casos.
- La UI envía su Bearer al worker: si se configura `AFLYX_CLIENT_TOKEN`, ese campo pasa a ser el token de borde; el token de aflyxd solo aplica en conexión directa/local.
