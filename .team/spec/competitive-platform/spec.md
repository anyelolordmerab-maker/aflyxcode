# Spec: Plataforma competitiva (`competitive-platform`)

> Estado: revisada · Dueño: usuario · Fecha: 2026-12-08

## Problema y objetivo
AflyxCode ya compila y es seguro, pero para competir con DeepSeek Harness, Hermes, ZCode, Qwen Code, Kimi Code y los líderes necesita cinco capacidades: (1) traducción asistida a Rust desde cualquier lenguaje soportado, (2) reverse engineering de código/binarios, (3) biblioteca de plantillas Rust para apps, (4) visor de código/diffs estilo commits de GitHub y (5) binarios para Linux, Windows, macOS y Termux/Android. Todo se construye y lanza coste $0.

## Historias de usuario
- Como usuario, quiero `aflyx port <repo>` para obtener un plan de migración a Rust con gate verificable, no una promesa.
- Como usuario, quiero `aflyx reverse <archivo>` para analizar código o binarios sin salir de mi terminal.
- Como usuario, quiero `aflyx new <plantilla>` para crear un proyecto Rust listo (CLI, API, daemon, MCP, TUI).
- Como usuario, quiero `aflyx diff [commit]` para ver cambios con resaltado y navegación de hunks, como en GitHub.
- Como usuario en cualquier SO, quiero descargar un binario firmado para mi plataforma desde GitHub Releases.

## Requisitos funcionales (EARS)
- CUANDO se ejecuta `aflyx port <ruta> [-o plan.md]`, EL SISTEMA DEBERÁ invocar `rust-anything analyze` (y `profile` si se pide velocidad) y exponer el plan con unidades `start_here`/`keep`/`blocked`; si la herramienta no está instalada, DEBERÁ dar instrucción exacta de instalación sin fallar opaco.
- CUANDO se ejecuta `aflyx reverse <ruta>`, EL SISTEMA DEBERÁ usar el analizador disponible (herramienta MCP o análisis nativo sin dependencias nuevas) y mostrar tipo, símbolos/metadatos y hallazgos; si no puede analizar, DEBERÁ explicar el motivo.
- CUANDO se ejecuta `aflyx new <plantilla> <nombre>`, EL SISTEMA DEBERÁ generar un proyecto Rust con `Cargo.toml`, `src/`, `.gitignore`, README y un test que pase; sin descargas en el teléfono.
- CUANDO se ejecuta `aflyx diff [commit]`, EL SISTEMA DEBERÁ mostrar el diff de git con colores, navegación por hunks y vista lado a lado opcional, usando solo `git` y código propio (sin crates nuevas).
- CUANDO se publica un tag `v*`, EL SISTEMA DEBERÁ generar artefactos para linux-x86_64, linux-aarch64, macos-x86_64, macos-aarch64, windows-x86_64 y termux-aarch64, con SHA-256 y notas de release.
- CUANDO una plataforma no pueda compilarse, EL JOB DEBERÁ fallar visiblemente y NO publicar un artefacto falso.

## Requisitos no funcionales
- Coste $0: GitHub Actions free, GitHub Releases, sin servicios de pago. Nada se descarga al teléfono sin autorización explícita.
- Sin secretos en la CLI: tokens de GitHub solo en CI.
- Portabilidad: binarios estáticos o con dependencias mínimas; Windows sin Require admin.
- Licencias: MIT/Apache-2.0; respetar licencias de plantillas y código de terceros.

## Fuera de alcance
- Prometer traducción automática "perfecta": `rust-anything` es un bucle de port con `gate`, no magia.
- Revender modelos o claves (ver spec `monetizacion`).
- Portar el daemon completo a otras plataformas si requiere reescritura: se publica el mismo código con `cfg` por plataforma.

## Criterios de aceptación
- [ ] Los 6 targets generan artefacto verificable en un tag de prueba.
- [ ] `aflyx port`, `reverse`, `new`, `diff` funcionan y tienen tests.
- [ ] `aflyx new cli demo && cd demo && cargo test --offline` funciona si las dependencias están en caché.
- [ ] `aflyx diff` muestra hunks con colores y navegación.
- [ ] Documentación de instalación por plataforma publicada en Releases.

## Riesgos
- `rust-anything` cambia de CLI: detectar versión y degradar con mensaje accionable.
- `rea-lite` solo existe como MCP: el binario debe funcionar sin él usando análisis nativo básico.
- `cross`/NDK en CI puede requerir pin de versiones: usar Context7 antes de fijar.
