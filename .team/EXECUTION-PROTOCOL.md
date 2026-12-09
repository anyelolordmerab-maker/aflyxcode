# Protocolo de ejecución por capacidad (paridad → mejora → aprobación)

> Objetivo del usuario: que cada capacidad quede **exactamente igual en funcionalidad y estructura** a la competencia, reimplementada en Rust, y solo después proponer mejoras para que él acepte. Avanzar a la siguiente únicamente cuando la anterior esté verificada al 100 %.

## Reglas innegociables

1. **Orden**: FASE 1 OpenCode → FASE 2 DSH → FASE 3 Hermes → FASE 4 resto → FASE 5 explotación de debilidades (ver `SEQUENTIAL-PLAN.md`).
2. **Una capacidad por ciclo**. No se agrupan para evitar entregas a medias.
3. **Paridad primero**: reproduce comportamiento, comandos, atajos, estados, salida y estructura del rival. Sin "inventar" antes de tiempo.
4. **Rust puro**: misma estructura, sin Node/Bun/Python/Electron.
5. **Mejora después**:_al proponerla por escrito en `.team/proposals/<ID>.md` y **esperar aceptación explícita** del usuario.
6. **Cierre**: solo con tests, code review, auditoría de seguridad y validación visual (si aplica).
7. **Registro**: `MASTER-PARITY.md` se actualiza a `HECHO` solo tras el cierre.

## Pasos de cada ciclo (plantilla)

| Paso | Acción | Evidencia |
|---|---|---|
| 1 | Leer la fila en `MASTER-PARITY.md` y la fuente real en `research-installed-real.md` / `research-competitors-web.md` | ID y rival citado |
| 2 | Ejecutar/leer el comando real del rival instalado (si aplica) y capturar salida, atajos y estados | Transcripción en el informe |
| 3 | Implementar en el módulo indicado, con la misma estructura de datos y flujo | Diff + rutas |
| 4 | Tests unitarios + de integración que cubran cada rama observada | `cargo test --all-targets` en verde |
| 5 | Verificación de paridad 100 %: mismos comandos, mismos estados, mismos atajos, mismos mensajes de error (salvo la marca) | Checklist firmada |
| 6 | Escribir propuesta de mejora en `.team/proposals/<ID>.md`: qué cambia, por qué, riesgo y兼容性 | Archivo de propuesta |
| 7 | **Preguntar al usuario** y esperar: aceptar / rechazar / posponer | Respuesta registrada |
| 8 | Si se acepta, implementar la mejora con tests | Diff + tests |
| 9 | Compuertas: `debugger` (code review), `security-auditor`, `designer` si hay UI | Informes aprobados |
| 10 | Marcar `HECHO` en `MASTER-PARITY.md`, commit, push y pasar a la siguiente capacidad | `git log` y matriz |

## Checklist de "100 % funcional igual"

- [ ] Misma entrada (comando/flag/atajo/mensaje) que el rival.
- [ ] Misma salida y formato (JSON, texto, ANSI), salvo el nombre del producto.
- [ ] Mismos estados y transiciones (running/parked/failed, pending/done, allow/ask/deny).
- [ ] Mismos límites y errores (presupuesto, timeout, permiso denegado).
- [ ] Misma persistencia y recuperación (formato de archivo y ruta equivalente).
- [ ] Test por cada comportamiento observado.
- [ ] Sin regresiones: toda la suite anterior sigue verde.

## Plantilla de propuesta de mejora

```markdown
# Propuesta <ID> — <capacidad>

## Paridad verificada
- Rival: <nombre y versión>.
- Comportamiento reproducido: <comandos, atajos, salidas>.
- Evidencia: <test / transcripción>.

## Mejora propuesta
- Cambio: <qué hacemos distinto y mejor>.
- Beneficio: <por qué supera al rival>.
- Riesgo: <qué puede romperse y cómo se mitiga>.
- Coste: <archivos y tiempo estimado>.

## Decisión del usuario
- [ ] Aceptada / [ ] Rechazada / [ ] Pospuesta
- Comentario: ________________________________
```

## Estado actual (2026-12-09)

- 140 capacidades: **27 HECHO · 36 PARCIAL · 64 FALTA**.
- Ya cerradas con paridad funcional básica: chat, cola de prompts, thinking, rewind, persistencia JSONL, Code Mode, Creator mode, catálogo de proveedores, settings por capas, diff, TUI responsive.
- Compuertas: 87 tests en verde, clippy limpio, CI verde en 4 plataformas.
- Siguiente capacidad a tratar: **K5 — render markdown/código resaltado en el chat** (P0). E2 cerrada: SSE con `Last-Event-ID`, heartbeat, alias `/v1/event`, evento `ready` y filtro por tipo.
