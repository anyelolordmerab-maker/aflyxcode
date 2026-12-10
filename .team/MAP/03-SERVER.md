# 03 · Server / API

## Estructura del rival

```mermaid
flowchart LR
  OPENAPI["protocol/openapi.json (195 ops)"] --> SDK["packages/sdk"]
  SDK --> HANDLERS["server/src/handlers/*"]
  OPENAPI --> PARITY["scripts/parity-report.py"]
  ROUTES["server/src/routes.ts"] --> AUTH["server/src/auth.ts"]
  ROUTES --> SSE["server/src/event-feed.ts"]
  ROUTES --> CORS["server/src/cors.ts"]
  ROUTES --> WS["server/src/workerd-machine-link.ts"]
```

## Nuestro código

- `crates/aflyx/src/server.rs`: 28 rutas `/v1/*`, auth bearer, SSE, chat streaming, concurrencia.
- `crates/aflyx/src/api_contract_generated.rs`: tabla generada de 195 operaciones.
- `crates/aflyx/src/api_contract.rs`: registro de las 195 rutas y handlers reales locales.
- Tests: `last_event_id_reanuda_desde_cursor`, `contrato_tiene_195_operaciones`, `operaciones_unicas_por_metodo_y_ruta`, `tests/contract_benchmark.rs`.

## Punto exacto (honesto)

- **Registradas**: 195/195 rutas.
- **Implementadas con comportamiento real**: 20/195.
- **501 documentado**: 175 operaciones que requieren servicios cloud o lógica aún no portada.
- No se cuenta "registrada" como "hecha".

## Mejora pendiente

Convertir cada `501` en handler real usando store/config/orchestrator/workspace, o en error de ausencia de servicio con justificación técnica, nunca en falso éxito.
