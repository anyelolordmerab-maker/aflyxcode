# Diff de CLI vs el rival instalado (2.4.3) y línea 2.4.6

> Generado desde `--help` real de `~/opencode-243-isolated/bin/opencode-243`.
> Globales del rival: `--completions --help --log-level --print-logs --standalone --version --wizard`
> (y `--server` en los subcomandos que hablan con el daemon). Los nuestros son
> globales con clap (`global = true`), por lo que aparecen en todos.

| Subcomando | Flags propios del rival (2.4.3) | En AflyxCode | Estado |
|---|---|---|---|
| `upgrade` | `--method` (curl/npm/pnpm/bun/yarn/vp/brew/winget) | `--method` | HECHO |
| `uninstall` | `--dry-run`, `--force/-f` | `--dry-run`, `--force/-f` | HECHO |
| `acp` | `--login` | `--login` | HECHO (sin `-y` en 2.4.3) |
| `api` | `--data/-d`, `--header/-H`, `--param` | `-d/--data`, `-H/--header`, `--param` | HECHO |
| `debug` | `agents`, `config`, `heap-dump`, `paths` | las 4 acciones | HECHO |
| `auth` | `list`, `login`, `logout`, `export`, `import`, `switch` (+`set`/`remove` ocultos) | las 6 (+`set`/`remove` ocultos) | HECHO |
| `mcp` | `add`, `list`, `auth`, `debug` | `add`, `list`, `auth`, `debug` | HECHO |
| `plugin` | `add`, `check`, `rm`, `update`, `list` | las 5 + `new` (Creator) | HECHO |
| `models` | — (sólo globales) | `--provider`, `--json`; `--verbose`/`--refresh` de la línea 2.4.6 con efecto local real | HECHO |
| `stats` | `--days`, `--year`, `--all`, `--project`, `--models`, `--tools`, `--cost`, `--full`, `--limit`, `--json` | las 10 | HECHO |
| `mini` | `--continue/-c`, `--session/-s`, `--fork`, `--replay` (def. true), `--no-replay`, `--replay-limit` (def. 200), `--model/-m`, `--agent`, `--prompt` | las mismas, aplicadas a la TUI vía `MiniOptions` | HECHO |
| `run` | `--continue/-c`, `--session/-s`, `--fork`, `--worktree/-w`, `--model/-m`, `--agent`, `--format`, `--file/-f`, `--title`, `--archived`, `--thinking`, `--auto` | las mismas | HECHO |
| `session` | `list`, `delete`, `export`, `import` | las 4 | HECHO |
| `service` | `start`, `restart`, `status`, `stop`, `get`, `set`, `unset` | las 7 (supervisor propio) | HECHO |
| `reload` | — | recarga config/locations | HECHO |
| `machine` | `list`, `add`, `rm` | las 3 (`rm` también como `remove`) | HECHO |
| `pair` | `--url`, `--remote`, `--yes/-y` | las 3 | HECHO |
| `serve` | `--hostname`, `--port`, `--cors`, `--service`, `--stdio` | las 5 | HECHO |

## Pendiente (no es relleno: queda explícito)

- `--help` **byte-igual** por subcomando: el diferencial actual comprueba que
  nuestros flags son superconjunto de los del rival en raíz y `run`
  (`tests/differential_real.rs`), no igualdad de texto.
- Salidas `--json` byte-iguales por subcomando (formas comparadas, no bytes).
- `models --refresh` en 2.4.6: aquí refresca la caché local del catálogo
  bundled; no hay fetch remoto porque el catálogo va empaquetado.
