# Instalación aislada y actualizable en Termux

AflyxCode se instala **sin tocar `$PREFIX/bin`** y sin modificar la configuración de opencode, DSH ni otros agentes.

## Estructura

```
~/.local/aflyxcode/
├── bin/                  # wrappers: aflyx, aflyxd
├── current -> versions/<VERSION>
└── versions/<VERSION>/
    ├── bin/              # aflyx, aflyxd (modo 700)
    ├── SHA256SUMS
    ├── config/           # settings.toml, themes/, agents/, commands/
    ├── data/             # SQLite, eventos
    ├── plugins/          # plugins locales (AFLYX_PLUGINS_DIR)
    ├── skills/           # SKILL.md (AFLYX_SKILLS_DIR)
    ├── agents/           # agentes Markdown (AFLYX_AGENTS_DIR)
    ├── commands/         # comandos Markdown (AFLYX_COMMANDS_DIR)
    ├── themes/           # temas JSON (AFLYX_THEMES_DIR)
    ├── mcp/              # configuración MCP local (AFLYX_MCP_DIR)
    ├── cache/, tmp/, home/, backups/
```

El wrapper fija `AFLYX_CONFIG_DIR`, `AFLYX_DATA_DIR`, `AFLYX_PLUGINS_DIR`, `AFLYX_SKILLS_DIR`, `AFLYX_AGENTS_DIR`, `AFLYX_COMMANDS_DIR`, `AFLYX_THEMES_DIR`, `AFLYX_MCP_DIR` y `XDG_*` dentro de `current`.

## Instalar desde el build local

```bash
cd ~/aflyxcode-v4/aflyx-v4
bash scripts/install-termux.sh "$PWD/target/release"
export PATH="$HOME/.local/aflyxcode/bin:$PATH"
aflyx --help
aflyxd --help
```

## Actualizar (con rollback)

```bash
bash scripts/upgrade-termux.sh
```

Descarga el artefacto `aflyxcode-termux-aarch64.tar.zst` de la última release de GitHub, verifica `.sha256`, crea una carpeta nueva en `versions/`, cambia el symlink `current` y, si `aflyx --version` falla, restaura el symlink anterior. Las versiones antiguas quedan para reversión manual:

```bash
ln -sfn ~/.local/aflyxcode/versions/<VERSION_ANTERIOR> ~/.local/aflyxcode/current
```

## Extensibilidad en caliente (sin recompilar)

- **Skills**: coloca `SKILL.md` en `current/skills/<nombre>/`. El daemon los descubre vía `/v1/extensions` y `AFLYX_SKILLS_DIR`.
- **Plugins**: `plugin.toml` en `current/plugins/<nombre>/`, descubiertos vía `AFLYX_PLUGINS_DIR`.
- **MCP**: configuración de servidores en `current/mcp/`; el pool se crea perezosamente por servidor.
- **Temas**: JSON con `defs`/`theme` en `current/themes/`; `aflyx settings theme <nombre>` los activa.
- **Agentes/comandos**: Markdown con frontmatter en `current/agents/` y `current/commands/`.

## Reglas

- Nada se instala globalmente; añade `$HOME/.local/aflyxcode/bin` a tu `PATH` en `.bashrc` si quieres.
- Antes de actualizar, se conserva la versión anterior; no se borra nada automáticamente.
- Los binarios se verifican con SHA-256 en cada instalación.
