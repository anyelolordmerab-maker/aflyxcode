# 02 · TUI

## Estructura del rival (OpenCode v2.4.3)

```mermaid
flowchart TB
  APP["tui/src/app.tsx"] --> LAYOUT["routes/session/layout.tsx"]
  LAYOUT --> SB["routes/session/sidebar.tsx (34 cols, shimmer, footer)"]
  LAYOUT --> DIALOGS["component/dialog-*.tsx ×27"]
  LAYOUT --> TERM["component/terminal-pane.tsx + persistentPty"]
  LAYOUT --> DIFF["component/patch-diff.tsx + keybinds diff"]
  LAYOUT --> ANIM["component/{one-cell-spinner,fade-in-text,shimmer-text,tab-pulse,...}"]
  KEY["config/keybind.ts"] --> LAYOUT
```

Keybinds reales: leader `ctrl+x`, palette `ctrl+p`, diff `j/k/gg/G/]/[/n/p/b/s/d/v/f/m`, cola `<leader>q`, worktree `ctrl+o`, tabs `ctrl+tab`, terminal `<leader>t`, sidebar `<leader>b`.

## Nuestro código

- `crates/aflyx/src/tui.rs`: event loop, 44 `/comandos`, cola, thinking, rewind, JSONL, render responsive.
- `tui/sidebar.rs`: barra de 34 columnas, secciones y `program_status`.
- `tui/terminal.rs`: PTY persistente multi-sesión.
- `tui/images.rs`: imágenes inline.
- `tui/render.rs`: markdown/resaltado.
- `tools/diffview.rs`: diff vim.

Tests reales: `render_chat_exacto_80x24`, `render_termux_40x16_sin_desbordes`, `render_diffs_y_agente_con_titulos_reales`, `render_imagen_en_terminal_de_prueba`, `abre_shell_y_recibe_salida`, `estado_agregado_working_y_blocked`, `contenido_incluye_todas_las_secciones`.

## Punto exacto

- **HECHO**: chat streaming, cola, rewind, sidebar, toolbar, 44 comandos, PTY, imágenes, diff vim, responsive 40/55/80/95 columnas.
- **PARCIAL**: 13/27 diálogos, 3/13 animaciones, vim mode no existe, Agent view remoto no existe.
- **Mejora**: táctil y responsive en Termux; DSH/Hermes/OpenCode no tienen un binario TUI tan ligero.

## Test de paridad requerido

Un test por diálogo: abrir con el mismo atajo, comprobar título, opciones, estado y salida; y un test de render por animación con frame determinista.
