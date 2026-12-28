# B0 — Corte final a un único ELF vendor

Fecha de inspección: 2026-12-28  
Rama: `work/b0-runtime-unification-2026-12-27`  
Estado: plan de corte basado en el árbol actual; **no es evidencia de build ni de aceptación**.

## Objetivo del producto

AflyxCode debe distribuirse como un único ejecutable de producto, construido sobre `aflyx-cli` y el runtime Rust vendor compuesto por `aflyx-runtime`. Los frontends y protocolos (CLI, TUI, servicio HTTP, MCP y ACP) son modos/adaptadores de ese mismo producto; no aplicaciones independientes con Store, App, Engine, scheduler, policy o lifecycle propios.

El código Aflyx previo a adoptar el vendor no se elimina por nombre: se clasifica por capacidad y evidencia en [B0_LEGACY_CAPABILITY_AUDIT.md](B0_LEGACY_CAPABILITY_AUDIT.md). Solo se conserva una mejora o capacidad Aflyx cuando se integra dentro de un subsistema vendor. El resto se retira después de migrar consumidores y datos.

## Inventario y definición de legacy

El inventario recursivo del HEAD inspeccionado contiene **74 archivos** bajo `crates/aflyx/src` (73 archivos Rust y `keybinds_rival.tsv`). La matriz de auditoría describe módulo por módulo su función, equivalente vendor, decisión y gaps. Incluye los entrypoints `main.rs` y `aflyx_main.rs`.

“Legacy” significa las implementaciones Aflyx anteriores a la adopción del vendor como autoridad principal, no todo código propio Aflyx. Las extensiones que ya viven dentro de crates vendor-backed —por ejemplo `aflyx-orchestration`, `aflyx-runtime`, `aflyx-backend` y la SCL integrada en Runner/Tools/Plugin— no son runtimes legacy por el mero hecho de ser código Aflyx.

## Estado real del packaging en el HEAD inspeccionado

El root `Cargo.toml` sigue declarando el paquete `aflyx` y dos binarios:

- `aflyxd` → `crates/aflyx/src/main.rs`: **no es vendor-only**. `Serve` llama directamente a `server::serve(cfg)`, cuyo `AppState` contiene `Store`, `ModelRouter`, `AutomationEngine`, `Workspace`, `Orchestrator`, MCP manager y PTY pool legacy. El subcomando ACP también usa el servidor antiguo.
- `aflyx` → `crates/aflyx/src/aflyx_main.rs`: delega una parte de los comandos al CLI vendor, pero importa módulos legacy y mantiene un selector `use_local_cli()`. Entre los comandos que siguen en `cli::run()` están `new`, `port`, `reverse`, `diff`, `settings`, `checkpoint`, `agent`, `plugins`, `skills`, `status`, `capabilities`, `mcp-tools`, `mcp-call`, `events`, `providers`, `pair`, `completions`, `code` y `post`; también permanecen comportamientos legacy para ayuda raíz y ciertos formatos JSON.
- `aflyx-cli` ya contiene un binario fino `aflyx_cli` y la implementación CLI vendor. Su `Cargo.toml` tiene `autobins = false`; todavía no es el único ejecutable final llamado `aflyx`.

Por tanto, compilar el paquete raíz o ejecutar `cargo build --workspace --bins` hoy **no demuestra** un producto único: incluye entrypoints legacy y/o compila el dispatcher híbrido. No se debe presentar ese resultado como aceptación vendor-only.

## Runtime canónico ya disponible

`aflyx-runtime::Runtime` compone una única `App`, Database y Runner; `aflyx-runtime::backend` crea/cacha un backend `Engine` por Runtime; `aflyx-runtime::serve` inicia el servidor sobre ese Engine. El binario vendor CLI ya depende de `aflyx-runtime`.

Esto es la base correcta, pero no resuelve automáticamente la topología de procesos: un MCP STDIO lanzado como proceso separado todavía construye su propio Runtime. Antes del corte, debe convertirse en adaptador in-process del mismo Runtime o cliente autenticado del servicio canónico. No puede abrir su propia base de producto.

## Trabajo obligatorio antes de borrar legacy

1. **Cerrar el mapa de capacidades:** la matriz `B0_LEGACY_CAPABILITY_AUDIT.md` es el registro de procedencia. Cada módulo debe tener consumidor, destino vendor y decisión explícita: migrar mejora, extensión nativa, paridad vendor, no-port o pendiente de evidencia.
2. **Completar consumidores:** retirar `use_local_cli()`; cada comando que se conserva debe estar implementado en `aflyx-cli` o en un crate vendor-backed. No conservar aliases que invoquen `cli::run()`.
3. **Eliminar el daemon paralelo:** sustituir `aflyxd` por modos del ejecutable canónico; mover sus rutas exclusivas a `aflyx-server`/NativeBackend con permisos vendor. `ext_compat` no puede seguir leyendo/escribiendo `Store` ni usando solo bearer legacy.
4. **Unificar MCP/ACP:** todos los transportes deben compartir el Engine del proceso o ser clientes autenticados del servidor local, con principal, Location y Permission explícitos.
5. **Migrar datos antes de retirar Store:** la migración actual importa tareas, workflows, memorias, journal de eventos y `session_environment`; sesiones/mensajes/partes/adjuntos, relaciones parent/fork, inbox/forms y permisos históricos necesitan mapping semántico, import idempotente, archivo y recuperación. El archivo SQLite no equivale a paridad funcional.
6. **Cerrar secretos y seguridad:** cifrar `credential.value` y `session_environment` con un vault AEAD/KeyProvider; cerrar autorización MCP por sesión/Location, lock durable cross-process, allowlist de ejecutables y propagación de `degraded/notes` de Sandbox. No degradar silenciosamente a texto claro o aislamiento ficticio.
7. **Preservar recursos útiles:** antes de retirar `crates/aflyx`, mover assets, prompts, plantillas, schemas o datos que aún consume el vendor a sus crates canónicos. No borrar el árbol completo a ciegas.
8. **Adoptar un único target de release:** el binario final debe salir del CLI vendor, tener el nombre de producto `aflyx` y exponer los modos requeridos. El root manifest no debe volver a compilar el dispatcher legacy ni declarar `aflyxd` como segundo producto.
9. **Validación ELF:** ejecutar una sola validación consolidada sobre el HEAD final: build release del binario único; comprobar que el archivo generado es ELF y que arquitectura/ABI corresponden al target solicitado; ejecutar smoke tests CLI y servicio; comprobar que no quedan símbolos/rutas/dependencias de runtime legacy en el producto. Para Android, validar por separado `aarch64-linux-android`/Bionic en dispositivo físico; un ELF glibc de Linux no satisface ese requisito.

## Secuencia de build y retirada

La petición de build del vendor antes de borrar legacy se interpreta como una **prueba de línea base**. Debe compilarse primero el ejecutable vendor aislado (no el workspace entero) y conservar su artifact/log. Si el build falla, se corrige el vendor sin borrar la fuente legacy. Si pasa, se usa como referencia para completar el corte y después se hace la única validación final consolidada del producto único. El build de línea base y el build final deben quedar identificados como objetivos distintos; no se confunden con una validación de paridad.

No se borrará ningún módulo mientras tenga referencias de compilación, comandos activos, rutas API no migradas o datos sin estrategia semántica. La retirada se hace por grupos completos y verificables, no mediante borrado masivo de `crates/aflyx/src`.

## Auditoría automatizada y evidencia

El workflow anterior vendor-elf.yml se retiró porque compilaba únicamente el CLI y su disparador podía consumir minutos durante la implementación. La auditoría principal pasa a ser .github/workflows/elf-audit.yml. Puede ejecutarse manualmente mediante workflow_dispatch con una rama o SHA explícito, o una sola vez cuando el PR B0 pase explícitamente de Draft a Ready for review. No hay triggers por push, synchronize ni calendario.

La auditoría consolida formato, pruebas de todos los paquetes del workspace excepto el paquete raíz legacy, un único build release Android ARM64, inspección ELF, ejecución del mismo archivo en Termux/Bionic bajo QEMU, smoke tests de CLI, arranque TUI en PTY, arranque del servidor con pruebas negativas/positivas de autenticación HTTP Basic en /api/info y apagado limpio, e inventario de marca. Reutiliza el runtime Bionic que incluye Termux Docker; no descarga ni monta una segunda imagen Android encima de /system. El job reutilizable termux-tests.yml, llamado al final del mismo workflow, cross-compila y ejecuta los test harnesses ARM64 no-legacy bajo el mismo Run ID y un job final publica el resultado consolidado de ambas fases. El procedimiento, límites y criterios están descritos en [ELF_FUNCTIONAL_AUDIT.md](ELF_FUNCTIONAL_AUDIT.md).

Ningún push ni actualización/synchronize del PR dispara estas auditorías; solo la transición explícita ready_for_review puede iniciar la auditoría principal. La principal compila el binario una sola vez y ejecuta ese mismo archivo. QEMU no sustituye el gate de dispositivo físico Termux. El PR B0 permanece Draft hasta completar los bloqueos arquitectónicos y la validación correspondiente.

## Actualización de implementación (28-12-2026)

Se cerró uno de los bloqueos identificados: los runs manuales y programados ahora usan un lease SQLite durable por workflow y el dispatcher canónico comparte la ejecución, el heartbeat y el handoff de aprobaciones. La recuperación de procesos caídos se realiza al siguiente intento de ejecución, sin expirar aprobaciones pendientes. La migración y pruebas están añadidas, pero no ejecutadas.

El corte de packaging sigue deliberadamente pendiente: el binario híbrido y el daemon legacy no se retiran hasta migrar sus consumidores y las rutas de API. Se probó brevemente una sustitución prematura del entrypoint, pero se revirtió al detectar que la suite real aún contiene consumidores de `aflyxd` y contratos HTTP legacy; mantener esa compatibilidad hasta completar su migración evita romper producto y tests. El workflow compila explícitamente `aflyx_cli` como línea base vendor integrada; no afirma que el producto final ya sea un único ELF. Se eliminó el alias engañoso `aflyx` del manifest de `aflyx-cli`. El entrypoint raíz `aflyx` continúa siendo híbrido y su migración completa sigue siendo parte del corte B0.
