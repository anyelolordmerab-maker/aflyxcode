# AflyxCode — Matriz de compatibilidad API con el contrato de referencia

> Estado inicial: inventario estático, sin barrido de endpoints ni pruebas de paridad ejecutadas.  
> Revisión: 2026-12-27.  
> Referencia declarada: OpenCode 2.4.3.

## 1. Propósito

Este documento separa el contrato disponible en el repositorio de la compatibilidad realmente demostrada. El archivo `contracts/compat-2.4.3.json` es una fuente contractual útil, pero su presencia no demuestra por sí sola que todas las rutas, formas de respuesta, eventos, errores, permisos y comportamientos de OpenCode 2.4.3 estén implementados.

## 2. Metadatos observados

| Campo | Valor observado |
|---|---|
| Ruta | `contracts/compat-2.4.3.json` |
| Blob SHA | `4a7146b117e1aefb47d0fd8f00678d77c7f2b337` |
| OpenAPI | 3.1.0 |
| `info.title` | `opencode HttpApi` |
| `info.version` | `0.0.1` |
| Descripción | Experimental HttpApi surface for selected instance routes |
| Paths | 159 |
| Operaciones HTTP | 195 |
| Servidores declarados | Ninguno |

El contrato debe conservar su identidad de origen/procedencia. No cambiar el título o atribución para aparentar que es una especificación original de AflyxCode.

## 3. Estado de aceptación

| Superficie | Estado | Evidencia actual | Pendiente |
|---|---|---|---|
| Existencia del contrato | Observado | Archivo JSON presente | Verificar procedencia, versión/tag y hash de origen |
| Conteo de paths/operaciones | Analizado estáticamente | 159 paths / 195 operaciones | Comparar contra contrato upstream completo |
| Implementación de rutas | No verificada globalmente | Router modular y backend presentes | Mapear cada operación a handler real |
| Formas request/response | No verificadas globalmente | Esquemas generados y fixtures existentes | Comparación de forma y casos límite |
| Errores/status codes | No verificados globalmente | Tabla de errores y handlers presentes | Comparar códigos y cuerpos exactos |
| Autenticación/autorización | Parcialmente inspeccionada | Auth Basic/query/cookie y scopes | Matriz endpoint × permiso × identidad |
| SSE/eventos | No verificada globalmente | Infraestructura SSE presente | Contratos, orden, reconexión, cancelación |
| WebSocket/PTy | No verificada globalmente | Módulos PTY y WebSocket presentes | Protocolos, lifecycle, errores y límites |
| Experimental | No verificada globalmente | Paths experimentales en contrato | Separar estabilidad, compatibilidad y gating |
| Paridad total 2.4.3 | **Pendiente** | Ninguna suite integral ejecutada en este trabajo | Matriz completa y pruebas autorizadas |

## 4. Procedimiento de paridad

Para cada operación:

1. Registrar método, path, parámetros, cuerpo, respuesta, errores, seguridad y eventos.
2. Identificar handler real, backend, tipo de dominio y persistencia.
3. Comparar request/response JSON, nullability, defaults, enums, orden cuando sea contractual y códigos HTTP.
4. Cubrir autenticación, permisos, ubicación/proyecto, concurrencia, cancelación y streaming.
5. Marcar resultado como: no inspeccionado, handler localizado, forma revisada, prueba existente, prueba ejecutada, compatible o desviación documentada.
6. Distinguir endpoints estables y experimentales.
7. No cambiar contratos para ocultar diferencias; registrar desviaciones y compatibilidad deliberada.

## 5. Condición de aceptación

La compatibilidad completa requiere comparar el inventario contra la fuente upstream exacta de OpenCode 2.4.3 y verificar cada operación aplicable, incluyendo errores, eventos y comportamiento. El número de operaciones o el nombre del archivo no sustituyen esa comparación. La validación dinámica solo se ejecutará con autorización expresa.

## 6. Relación con la identidad AflyxCode

AflyxCode es la marca del producto. El contrato de terceros puede conservar el título y la atribución originales por procedencia y compatibilidad. La API y documentación propias de AflyxCode deben identificarse como tales, sin fingir que el producto es oficial ni eliminar avisos legalmente exigidos.
