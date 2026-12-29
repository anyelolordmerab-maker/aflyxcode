# AflyxCode — límites de seguridad y aceptación

AflyxCode usa el runtime Rust vendor como autoridad única de aplicación, sesiones, permisos, almacenamiento, servidor y ejecución. El único ejecutable de producto es `aflyx`; CLI, TUI y servidor son modos del mismo producto.

## Controles implementados

- Bind loopback por defecto; el bind remoto requiere un token bearer de al menos 32 caracteres.
- Herramientas de workspace con confinamiento de rutas y rechazo de traversal/symlinks.
- Límites de tamaño para lectura/escritura; escrituras y operaciones sensibles requieren aprobación explícita.
- Shell mediante argv, allowlist de ejecutables, timeout, entorno reducido y políticas vendor de sandbox.
- Workflows deshabilitados y no aprobados al importarse; importación no concede permisos ni ejecuta código automáticamente.
- MCP aplica permisos vendor ligados al contrato de cada herramienta.
- TLS para solicitudes a proveedores mediante rustls.

## Límites que siguen abiertos

- Secretos persistidos requieren cifrado AEAD y un KeyProvider seguro; no asumir que SQLite equivale a un vault cifrado.
- La autorización MCP debe estar vinculada explícitamente a sesión y Location en todos los transportes.
- La validación en QEMU no demuestra las garantías del kernel Android físico.
- El perfil de sandbox puede degradarse a confinamiento de rutas cuando no hay aislamiento kernel. Ese fallback no bloquea red ni acceso general al sistema; el modo estricto debe fallar cerrado.
- No hay aislamiento multiusuario/RBAC completo, cuotas por tenant ni auditoría exportable integral.

No expongas el servidor a usuarios no confiables ni lo publiques detrás de un túnel sin autenticación de cliente robusta. El gateway Cloudflare es un proxy privado, no sustituye identidad, permisos ni aislamiento multiusuario.

Las decisiones y gaps de B0 se mantienen explícitos en `docs/B0_SINGLE_RUNTIME_ACCEPTANCE.md`. El archivo histórico de seguridad del runtime antiguo se encuentra en `archive/legacy/`; no describe una ruta de ejecución activa.
