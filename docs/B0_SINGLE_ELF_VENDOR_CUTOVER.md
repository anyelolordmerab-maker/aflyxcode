# B0 — Corte vendor-only a un único ELF

Estado del corte de packaging: aplicado en el commit `0ce787d237fcca6f7b08726eea3e9c83cf881062`. La aceptación funcional y de seguridad B0 continúa pendiente de los gates descritos en `B0_SINGLE_RUNTIME_ACCEPTANCE.md`.

## Arquitectura activa

- La raíz es un workspace Cargo virtual; no existe un paquete ejecutable raíz.
- El único target binario de producto es `aflyx-cli -> aflyx`, compilado directamente desde el CLI Rust vendor modificado.
- El mismo ELF contiene el CLI, TUI, servidor HTTP y runtime canónico. `aflyx serve` inicia el servidor del vendor; no se instala un daemon separado.
- `aflyx-runtime` es la composition root de App/Runner/Engine y el resto de crates Aflyx vendor-backed son extensiones/adaptadores.
- El build de distribución compila explícitamente `cargo build --release -p aflyx-cli --bin aflyx`; los workflows no renombran `aflyx_cli` ni empaquetan un segundo ejecutable.

## Archivo legacy

El antiguo paquete `crates/aflyx`, sus entrypoints `aflyx`/ `aflyxd`, los tests ligados al paquete raíz, el script Termux:Boot y el comparador `oracle-207.sh` se movieron a `archive/legacy/`. El archivo no es miembro del workspace, no se compila, no se ejecuta y no es una ruta de fallback. No añadir dependencias desde crates activos hacia ese directorio.

## Gates que siguen siendo obligatorios

El corte de packaging no equivale a paridad funcional completa ni cierra B0. Según la auditoría de capacidades, siguen pendientes:
- cerrar la matriz de rutas API exclusivas y portar las operaciones necesarias al servidor vendor;
- completar el lifecycle SCL de Commands/Resources/Workflows/Hooks/Setup/Dependencies y los orígenes community, sin auto-conceder permisos;
- cerrar autorización MCP por sesión/Location y validar descriptor confinement en Android físico;
- completar la migración semántica y recuperación de datos que no tengan equivalente vendor;
- cifrado de secretos persistidos mediante vault/KeyProvider;
- verificar en dispositivo físico el ELF ARM64/Bionic y los flujos CLI/TUI/servidor.

No declarar B0 terminado por el mero hecho de producir el ELF. El run consolidado debe publicar el ELF del SHA exacto y pasar formato, lint, tests host, build/inspección ELF, ejecución Bionic, smoke CLI/TUI/servidor y harnesses Android.
