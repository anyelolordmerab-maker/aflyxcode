# Skill Capability Layer (SCL): la skill como capa funcional real

Estado: **OBJETIVO APROBADO, PENDIENTE DE IMPLEMENTAR**. Fila `M14` del mapa maestro.
Fecha: 2026-12-12. Fuente de la idea: petición del usuario; contraste con competidores abajo.

## 1. Objetivo

Que una skill no sea solo un Markdown que el modelo lee, sino un paquete que el harness
carga y ejecuta como capa funcional de primera clase: la skill puede registrar tools,
comandos, hooks, workflows y recursos dentro de AflyxCode, potenciándose a sí misma,
sin inyectar código arbitrario en el proceso del harness.

Ejemplo de uso: una skill `deploy-audit` trae `scripts/audit.sh`, un esquema de entrada y
declara la tool `audit_deploy`. El agente la ve como `skill__deploy-audit__audit_deploy`,
la llama y el harness ejecuta el script en sandbox, con consentimiento, timeout y auditoría.

## 2. Qué NO es

- No es `eval` de JavaScript/Python dentro del proceso del harness.
- No es ejecutar scripts de una skill sin consentimiento.
- No es un plugin del sistema operativo sin sandbox.
- No es una skill que pueda saltarse permisos de tools existentes.

## 3. Modelo declarativo (frontmatter de SKILL.md)

```yaml
---
name: deploy-audit
description: Audita un despliegue y produce un informe
allowed-tools: read grep shell          # compatibilidad Agent Skills
capabilities:
  tools:
    - name: audit_deploy
      description: Audita un despliegue
      input_schema: ./schemas/audit.json
      handler: ./scripts/audit.sh
      runtime: shell                     # shell | python | node | wasm
      timeout: 60                        # segundos
      side_effect: read                  # read | write | network
      args: positional                   # positional | json-stdin
  commands:
    - name: deploy-check
      handler: ./scripts/check.sh
      description: Comprueba el despliegue actual
  hooks:
    - event: session.start               # session.start | pre_tool | post_tool | session.stop
      handler: ./scripts/on_start.sh
      timeout: 10
  workflows:
    - file: ./workflows/audit.yaml
  resources:
    - ./templates/informe.md
    - ./references/checklist.md
  setup:
    - run: ./scripts/verificar-deps.sh
      consent: true
      description: Verifica dependencias externas
  dependencies:
    binaries: [curl, jq]
    env: [DEPLOY_TOKEN]
---
```

Reglas:
- `name` y `handler` obligatorios en cada tool/comando/hook.
- `handler` debe ser una ruta relativa segura dentro del directorio de la skill
  (`..`, absolutas y symlinks que escapan se rechazan con `canonicalize`).
- `input_schema` es JSON Schema; se valida antes de ejecutar.
- `runtime: wasm` es la vía portable futura; `shell/python/node` son subprocesos.
- `side_effect` determina la política de permiso (`read` puede ser allow; `write`/`network`
  requieren aprobación o trust explícito).
- Una skill no puede declarar una tool con el nombre de una tool nativa; el namespace
  `skill__<skill>__<tool>` es obligatorio.

## 4. Confianza y consentimiento

| Nivel | Comportamiento |
|---|---|
| `untrusted` | Solo instrucciones. Las capabilities se listan pero no se registran. |
| `ask` (por defecto) | Cada ejecución pide aprobación con hash, args y side effect. |
| `trusted` | Aprobada por el usuario para esa skill+hash; ejecuta sin preguntar salvo `write`/network. |
| `signed` | Firma Ed25519 de un publisher conocido + hash; habilita hooks automáticos. |

- El consentimiento se guarda por skill, versión y hash de contenido; si cambia un byte,
  vuelve a `ask`.
- `setup` solo corre con consentimiento explícito y muestra el comando exacto.
- `dependencies` se verifican (no se instalan solas); si falta algo, error accionable.

## 5. Runtime, sandbox y límites

- Subproceso, nunca en el proceso del harness.
- Sandbox: `sandbox.rs` (bwrap/sandbox-exec si existen; política de app en Termux/Windows).
- cwd: raíz de la skill para scripts de la skill; el workspace se pasa por variable
  `AFLYX_WORKSPACE` y solo con permiso de escritura se monta escribible.
- Límites: timeout por declaración (máx. 300 s), salida máx. 1 MiB, sin stdin interactivo.
- Entorno: allowlist (`PATH`, `HOME`, `TMPDIR`, `PREFIX`, `LANG`, `AFLYX_*` no secretos)
  más las variables declaradas en `dependencies.env`; jamás todas las claves del usuario.
- Auditoría append-only en SQLite: skill, hash, tool, args (secretos enmascarados),
  exit, duración, bytes, sandbox backend.

## 6. Ciclo de vida

1. Descubrir skills (ya existe `extensions::discover_skills`).
2. Parsear y validar manifiesto; calcular hash.
3. Registrar capabilities habilitadas y confiables en el registry del proyecto.
4. Exponer tools al modelo en el siguiente turno (`ToolSpec` con namespace).
5. Al llamar: validar args → permiso → sandbox → ejecutar → auditar → devolver JSON.
6. Hooks por evento, con timeout y sin bloquear el loop más del límite.
7. Recargar al cambiar el directorio (watcher) o por comando `skills reload`.
8. Deshabilitar/desinstalar descarga el registro y mata procesos vivos.

## 7. Superficie de usuario

- API: `GET /api/ext/skills` (manifiesto y capabilities), `POST /api/ext/skills/{id}/trust`,
  `POST /api/ext/skills/{id}/reload`, `GET /api/ext/skills/{id}/audit`.
- TUI: diálogo de skill muestra capabilities, dependencias, hash y trust; `Ctrl+F` detalle.
- CLI: `aflyx skills inspect <id>`, `aflyx skills trust <id> --hash`, `aflyx skills reload`.
- Errores: `SCL_NO_MANIFEST`, `SCL_UNSAFE_PATH`, `SCL_CAPABILITY_DENIED`,
  `SCL_RUNTIME_MISSING`, `SCL_TIMEOUT`, `SCL_CONSENT_REQUIRED`.

## 8. Fases y criterios de aceptación

| Fase | Entrega | Test real que la cierra |
|---|---|---|
| S1 | Parser + validación + hash | Frontmatter válido/inválido, path traversal rechazado, hash cambia con un byte |
| S2 | Registro namespaced y exposición al modelo | `ToolSpec` aparece en el request con nombre `skill__x__y`; colisión rechazada |
| S3 | Ejecutor con sandbox, timeout, salida y auditoría | Script real que escribe un archivo; timeout mata; auditoría contiene exit y duración |
| S4 | Consentimiento y trust por hash | Sin consentimiento no ejecuta; con trust sí; cambiar el hash vuelve a pedir |
| S5 | Hooks y comandos | Hook `session.start` real; comando desde la TUI/CLI |
| S6 | Workflows y recursos | Workflow declarado se valida; recurso se lee desde la skill |
| S7 | Recarga, deshabilitar y matar procesos | Reload recoge un cambio; disable Unregister y mata el hijo |
| S8 | Firma Ed25519 y marketplace | Firma válida acepta; alterada rechaza |

## 9. Invariantes de seguridad

- Ningún script de skill corre sin entrada en la auditoría.
- Ningún path de skill puede escapar de su directorio.
- Ninguna capability puede suplantar una tool nativa.
- Ningún hook puede bloquear el loop más que su timeout.
- Ningún secreto del usuario se pasa al entorno del script salvo declaración explícita.
- Cambio de contenido ⇒ revocación del trust.

## 10. Competencia: qué existe hoy y qué no

| Producto | Qué tiene exactamente | ¿Registra capabilities desde la skill? |
|---|---|---|
| Anthropic Agent Skills | `SKILL.md` + `allowed-tools`; scripts/references/assets en el directorio; el modelo los usa con tools normales | No: el harness no registra tools nuevas desde la skill |
| OpenCode 2.4.3 | `SkillFrontmatter.allowed-tools`; el tool `skill` devuelve el MD y hasta 10 archivos del directorio (`scripts/`, `reference/`), base directory para rutas relativas | No: es instrucción + archivos; los plugins JS aparte sí registran tools/hooks |
| Hermes Agent | Skills con `scripts/`, `references/`, `templates/`, tests propios (`CONTRIBUTING.md`); el modelo ejecuta los scripts por shell | No: no hay registro declarativo en el harness |
| Claude Code | Plugins con comandos/hooks/agentes/MCP; skills con scripts | Parcial: el plugin (no la skill) registra; la skill no define tools propias |
| Nuestro objetivo SCL | La skill declara tools/comandos/hooks/workflows y el harness las registra, sandboxea y audita | **Sí, es la mejora sustancial** |

Conclusión: hay piezas en varios rivales (scripts empaquetados, allowed-tools, plugins con registro), pero **ninguno** combina skill + registro declarativo + sandbox + consentimiento + auditoría en una sola capa. SCL es una mejora real y compatible con Agent Skills.

## 11. Preguntas abiertas

- ¿Runtime WASM propio o solo subprocesos en S1–S7? (recomendado: subprocesos primero).
- ¿Trust global o por proyecto? (recomendado: por proyecto + hash).
- ¿Los hooks se ejecutan antes o después de la compuerta de permisos?
- ¿Cómo se exponen las capabilities en modo headless sin TUI? (evento + endpoint de respuesta).
