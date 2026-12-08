# Code Review — AflyxCode v0.11.0 (`crates/aflyx/src/**/*.rs`)

- **Fecha:** 2026-12-08
- **Revisor:** debugger (subagente)
- **Alcance:** 40 archivos Rust de `crates/aflyx/src` (~6.100 líneas). `integrations/vscode` y `platform/android` no se revisaron en profundidad por estar fuera del alcance Rust solicitado.
- **Contexto:** compila sin errores, 28 tests pasan, clippy limpio. Esta revisión busca lo que las herramientas no ven: errores lógicos, carreras, validación de entradas, control de acceso y robustez.
- **Método:** lectura completa del crate + verificación puntual de supuestos (p. ej. comportamiento de `url::Url::host_str` en el registry local).

## Veredicto: **CAMBIOS REQUERIDOS**

Sin hallazgos críticos (no hay RCE, bypass de autenticación ni inyección SQL). Hay 2 hallazgos **altos** de disponibilidad que pueden dejar el daemon bloqueado hasta reiniciarlo, y varios medios de fuga de claves/reservas.

| Severidad | Nº |
|---|---|
| Crítico | 0 |
| Alto | 2 |
| Medio | 5 |
| Bajo | 16 |

---

## Alto

### A1. `mcp_client.rs:110-112` + `155-161` — un servidor MCP colgado bloquea todo el subsistema MCP indefinidamente

`McpManager::client()` mantiene el mutex global del mapa (`self.clients.lock().await`, línea 110) mientras espera el lock por cliente (`existing.client.lock().await`, línea 112) y mientras conecta (timeout de 15 s, línea 119). `list_tools()` (líneas 155-161) toma el lock por cliente y llama `peer().list_tools(...)` **sin timeout**. `call_tool()` sí tiene timeout de 60 s (líneas 206-208), pero durante esos 60 s mantiene el lock por cliente.

Cadena de fallo: un servidor MCP que no responde a `tools/list` deja su `Mutex<RunningService>` tomado para siempre; cualquier petición posterior a ese mismo servidor se bloquea esperando el lock **con el mutex global en la mano**, y a partir de ahí `reap_idle`, `list_tools` y `call_tool` de *todos* los servidores quedan bloqueados. Además se consumen los 4 permisos de `mcp_slots` de `server.rs`, así que la API MCP entera deja de responder. No hay recuperación sin reiniciar el proceso.

**Corrección sugerida:** clonar el `Arc` del cliente y soltar el guard del mapa antes de cualquier `await` del lock por cliente (o usar `DashMap`/`Mutex<HashMap>` solo para el `get`); envolver `list_tools` en `tokio::time::timeout` como `call_tool`; y marcar/eliminar la entrada si la conexión queda muerta.

### A2. `automation.rs:120-139` — timeout sin grupo de procesos y `drain` sin timeout: lock filtrado y scheduler muerto

`run_one()` hace `child.kill().await` en timeout, lo que mata **solo al hijo directo**. Un nieto que herede los pipes de stdout/stderr sobrevive; después `out_task.await??` / `err_task.await??` esperan EOF y pueden colgarse para siempre porque los FDs siguen abiertos en el nieto huérfano. La tarea queda colgada, el `runtime_lock` global de `automation` nunca se libera y `due_jobs` (que exige `NOT EXISTS runtime_lock`) no vuelve a devolver trabajo hasta reiniciar. Contradice el diseño de `local_automation.rs`, que sí usa `process_group(0)` y mata el grupo (`kill(-pid)`).

**Corrección sugerida:** usar `Command::process_group(0)` y matar el grupo completo igual que `local_automation.rs`; y envolver el `await` de los drains en un timeout corto tras el kill.

---

## Medio

### M1. `runtime_lock` se filtra en rutas de error (mismo patrón repetido en 5 sitios)

- `store.rs:397` — `begin_local_workflow_run` hace `tx.commit()` + `drop(c)` y **después** `self.event(...)?`. Si el INSERT de evento falla (disco lleno, etc.), el llamador recibe `Err` y nunca llama a `finish`, pero el run y el `runtime_lock` ya están commiteados.
- `store.rs:603-605` — igual en `claim_due_local_workflows`: evento tras commit; el error impide ejecutar el run reclamado.
- `server.rs:604-606`, `616-618` (`local_workflow_run`) y `988-990`, `997-1000` (`run_due_local_workflows`) — el resultado de `finish_local_workflow_run` se descarta con `let _ =`. Un fallo de BD deja el lock tomado.
- `mcp.rs:174-181` — mismo `let _ =` en `local_workflow_run` del servidor MCP.
- `automation.rs:127-131` — si esperar al hijo falla, se retorna `Err` antes de `finish_run` (línea 153).

Consecuencia: workflows/automations dejan de ejecutarse en silencio hasta reiniciar. Es un solo patrón, con varias instancias.

**Corrección sugerida:** liberar el lock en un guard `Drop` (o `finally`-equivalente) que lo borre pase lo que pase; tratar los eventos como best-effort (`let _ = self.event(...)`) o incluirlos en la misma transacción; y añadir una recuperación en caliente del lock (no solo al arrancar).

### M2. `providers.rs:12-18` (y construcción de headers) — redirects habilitados filtran claves API en cabeceras personalizadas

El `reqwest::Client` de proveedores no configura `redirect::Policy`. Reqwest sigue redirects por defecto y, en un redirect cross-host, solo elimina `Authorization`, `Cookie` y `Proxy-Authorization`: las cabeceras personalizadas `x-api-key` (Anthropic) y `x-goog-api-key` (Gemini) se reenvían al host destino. Un endpoint comprometido, un proxy mal configurado o un `base_url` con un 30x bastan para exfiltrar la clave.

**Corrección sugerida:** `redirect(reqwest::redirect::Policy::none())` (como ya hace `client.rs`), o validar que el host final coincide.

### M3. `providers.rs:73` — respuesta del proveedor leída sin límite de tamaño

`response.json::<Value>()` deserializa el cuerpo entero sin tope. Una respuesta gigante (proveedor erróneo, proxy con página HTML enorme, o atacante si se usa un `base_url` no confiable) agota la memoria del daemon. Además, si el cuerpo de error no es JSON, el mensaje que ve el usuario es "invalid JSON" en vez del código HTTP real.

**Corrección sugerida:** comprobar `Content-Length` y leer con un tope (p. ej. `response.bytes()` con cap de unos MiB) antes de deserializar; reportar `status` cuando la deserialización falle.

### M4. `mcp_client.rs:110-121` — mutex global retenido durante operaciones lentas (head-of-line blocking)

Aunque no llegue a colgarse (A1), el patrón de retener el mapa global mientras se espera el lock por cliente o la conexión (hasta 15 s) serializa todo el pool MCP: un `call_tool` de 60 s bloquea a los demás servidores y a `reap_idle`.

**Corrección sugerida:** la misma que A1: no retener el guard del mapa durante `await` de terceros.

### M5. `mcp_client.rs:210-216` — límite de salida comprobado después de materializar la respuesta

El tope de 1 MiB se aplica tras `serde_json::to_vec(&result)`; el pico de memoria ya ocurrió (rmcp ya recibió el mensaje completo, sin límite por stdio). Un servidor MCP malicioso o con bug puede agotar la memoria antes de que la comprobación actúe.

**Corrección sugerida:** acotar en recepción si rmcp lo permite; al menos comprobar `result.content` antes de serializar y documentar que el tope es post-hoc.

---

## Bajo

1. **`config.rs:260`** — el chequeo de loopback para MCP HTTP compara `host == "::1"`, pero `url::Url::host_str()` devuelve `"[::1]"` para IPv6 (verificado en `url-2.5.8`, tests/unit.rs). Se rechazan URLs loopback IPv6 válidas. `server.rs:42` sí contempla ambas formas.
2. **`providers.rs:21`** — User-Agent hardcodeado `AflyxCode/0.4` con la versión real 0.11.0.
3. **`providers.rs:73-77`** — un 429 con cuerpo no-JSON se marca `retryable = status.is_server_error()` → `false`; no hay reintento ni fallback ante rate limit en ese caso.
4. **`mcp_client.rs:165-181`** — descripción y schema del tool se truncan, pero `tool.name` no; un servidor puede devolver nombres enormes que se propagan al JSON de la API y a la caché.
5. **`context_engine.rs:70` (`plan`)** — `usable * target_utilization_percent as u64` usa multiplicación normal (la línea 60 usa `saturating_mul`). Con `model_window_tokens` cercano a `u64::MAX` desborda: panic en debug, wrap en release. Validar/clamp `model_window_tokens`.
6. **`workspace.rs:25-62, 96-104, 124-161`** — TOCTOU documentado en SECURITY.md entre `resolve` y el acceso real (swap por symlink). Además: carrera benigna en `create_dir` de `.aflyx/checkpoints` (135, dos writes concurrentes → uno falla), y los checkpoints se copian completos y nunca se podan (un archivo grande se copia entero en cada escritura → crecimiento de disco).
7. **`extensions.rs:44-57` y `137-140`** — `canonicalize` antes de comprobar symlink (TOCTOU) y se lee el archivo entero con `read_to_string` **antes** de comprobar el tamaño máximo (memoria). `discover_skills`/`discover_plugins` sí filtran symlinks correctamente.
8. **`policy.rs:53-69`** — comparación en tiempo constante solo con igual longitud; se filtra la longitud del token. Documentado en SECURITY.md.
9. **`memory.rs:63-82`** — la heurística de secretos es evadible; es un aviso, no una frontera. Documentado.
10. **`store.rs:search_memories`** — patrón `LIKE` sin escapar `%`/`_`: una consulta con comodines cambia la semántica (no es inyección; va parameterizado).
11. **`store.rs`** — `events`, `messages`, `usage` y `local_workflow_runs` crecen sin poda: crecimiento de disco sin límite.
12. **`store.rs:56-63` (`open`)** — el archivo SQLite (mensajes, memorias) se crea con el umask por defecto; no se restringe a `0600`.
13. **`automation.rs:86-88`** — `current_dir(&job.spec.working_dir)` usa la ruta sin canonicalizar, aunque `validate()` ya comprobó la canónica: TOCTOU entre validación y spawn.
14. **`client.rs:42-56`** — una ruta que no empieza por `/` se sustituye silenciosamente por `/` (línea 47) en vez de unirse; `response.bytes()` sin límite de tamaño. Configurar `AFLYX_SERVER` con `http://` remoto envía el bearer en claro (no se exige loopback/https en el cliente).
15. **`server.rs:142-156` (y demás handlers con `Json<...>`)** — los extractores deserializan el cuerpo (hasta 2 MiB) **antes** de `authorized`: un cliente no autenticado puede forzar trabajo de parseo. Bajo impacto por el `DefaultBodyLimit`, pero el orden es invertible (extraer el token primero).
16. **`server.rs:35-48` (`authorized`)** — el chequeo de `Host` no es una frontera real (es controlado por el cliente; `http://{h}` acepta `evil@127.0.0.1`) y solo protege contra DNS rebinding de navegador; el token es la defensa real. Además, si `AFLYX_API_TOKEN` falta, el daemon arranca y todas las rutas devuelven 401 (fail-closed correcto, pero sería mejor negarse a arrancar). También: `workspace_write` con `approved: true` autoafirmado por el mismo cliente que llama (capabilities anuncia "requires_approval", pero no es una aprobación real, es un contrato de API).

---

## Lo que está bien (verificado)

- **Workspace/sandbox** (`workspace.rs`): resolución por componentes sin seguir symlinks, rechazo de `..`, confinamiento con `starts_with(root)`, directorios de checkpoint ocultos y lectura acotada a 2 MiB.
- **SQL**: todas las consultas usan parámetros de rusqlite; no hay interpolación de SQL con datos de usuario. Las transacciones `IMMEDIATE` y el `runtime_lock` serializan correctamente ejecuciones entre hilos y procesos.
- **Procesos de workflow** (`local_automation.rs`): `env_clear`, allowlist de ejecutables, rechazo de intérpretes de shell, `process_group(0)` + kill del grupo, drains acotados, validación de rutas de trigger con canonicalización (el poller de `file_changed` también confina la ruta).
- **Autenticación**: bearer obligatorio en todas las rutas salvo `/health`, comparación en tiempo constante con igual longitud, scopes fail-closed por defecto (sin write), bind solo loopback validado.
- **MCP**: allowlist exacta de servidores/herramientas, validación de charset de tool names, límite de argumentos, caché con TTL.
- **Red**: `client.rs` desactiva redirects; el servidor no ejecuta shells; los handlers no tienen `unwrap`/`expect`/`panic!` en producción (solo en tests).

## Riesgos aceptados / documentados (SECURITY.md)

TOCTOU de symlinks en `workspace.rs`/`extensions.rs`, filtración de longitud del token, heurística de secretos y redirección de salida del árbol de procesos en Android. Se confirman como límites conocidos, no como regresiones.

## Nota sobre tests

Los 28 tests existentes cubren workspace, store y flujos básicos. Ninguno cubre las rutas de error que filtran `runtime_lock` (M1) ni el cuelgue de un servidor MCP (A1): recomiendo un test de regresión por cada fix (p. ej. simular `finish` fallido y comprobar que el lock se libera).
