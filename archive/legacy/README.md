# Archivo de código y documentación legacy

Este directorio conserva material histórico recuperable del runtime Aflyx anterior al corte vendor-first.

**Nada bajo `archive/legacy/` pertenece al workspace Cargo, al build, a los tests de producto, a los workflows de release ni al ELF distribuido.** No añadir dependencias desde crates activos hacia este directorio.

Contenido archivado:
- `crates-aflyx/`: antiguo paquete/dispatcher, daemon, servidor, Store, TUI y módulos locales.
- `root-tests/`: tests de integración ligados al paquete antiguo.
- `termux-boot/`: arranque automático del antiguo daemon.
- `scripts/oracle-207.sh`: comparación que dependía de los tests y del servidor antiguo, ya retirados del workspace.

Las capacidades Aflyx que se conservan deben vivir en crates vendor-backed y usar el App, Engine, Database, permisos y lifecycle canónicos. El archivo es solo referencia y recuperación; no es una capa de compatibilidad.
