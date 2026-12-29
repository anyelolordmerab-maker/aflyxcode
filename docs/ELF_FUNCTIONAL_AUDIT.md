# Auditoría funcional del ELF AflyxCode

Estado: criterios obligatorios; el resultado solo se acepta cuando el run consolidado publica PASS para el SHA formateado.

## Producto auditado

- Workspace raíz virtual; no existe un paquete ejecutable raíz.
- Paquete Cargo: `aflyx-cli`.
- Único target binario de producto: `aflyx`.
- ELF Android: `aarch64-linux-android`, NDK 27.2.12479018, API mínima 24.
- Intérprete esperado: `/system/bin/linker64` (Bionic).
- CLI, TUI y servidor canónico se exponen desde el mismo ELF. No se distribuye `aflyxd`.

El código anterior se conserva fuera del workspace en `archive/legacy/`; no se compila, prueba ni empaqueta.

## Secuencia de un run consolidado

1. Un job de formato ejecuta `cargo fmt --all`. Si hay cambios, los registra en la rama con un commit de formato y publica el SHA exacto. Los demás jobs esperan ese SHA.
2. Lint de workflows y validación de scripts.
3. `cargo fmt --all --check` y tests host de todo el workspace activo.
4. Verificación de metadatos Cargo: paquete `aflyx-cli`, target `aflyx`, ausencia del paquete raíz antiguo.
5. Build release Android directo: `cargo build --locked --release -p aflyx-cli --bin aflyx --target aarch64-linux-android`.
6. Inspección ELF64/AArch64/PIE, intérprete Bionic, dependencias dinámicas y SHA-256.
7. Ejecución del mismo ELF dentro del runtime Termux/Bionic bajo QEMU.
8. Smoke CLI, servidor con comprobaciones de autenticación y apagado limpio, TUI en PTY con navegación, resize y salida.
9. Inventario de branding y publicación de logs, procedencia, ELF y resumen consolidado.
10. Cross-compilación y ejecución de los harnesses de test del workspace activo en Termux/Bionic, bajo el mismo Run ID.

El workflow construye el ELF de producto una sola vez. Los binarios de test son harnesses temporales y no se distribuyen.

## Interpretación de evidencia

- Build correcto no equivale a ejecución correcta.
- QEMU/Bionic no equivale a validación física en un dispositivo Termux.
- Un artifact solo es válido si su SHA coincide con el SHA auditado que aparece en el informe.
- No se declara PASS si fallan formato, lint, tests host, build Android, inspección ELF, smoke CLI/TUI/servidor o harnesses Bionic.
- El run no demuestra gaps de seguridad o paridad de datos no cubiertos por sus tests; estos permanecen en el contrato de aceptación B0.
