#!/usr/bin/env bash
# Instalación aislada y actualizable de AflyxCode en Termux.
# No toca $PREFIX/bin ni la config de otros agentes.
set -euo pipefail

ROOT="${AFLYX_ROOT:-$HOME/.local/aflyxcode}"
SRC_DIR="${1:-$(cd "$(dirname "$0")/.." && pwd)/target/release}"
VERSION="${2:-local-$(date +%Y%m%d-%H%M%S)}"

for bin in aflyx aflyxd; do
  test -f "$SRC_DIR/$bin" || { echo "falta $SRC_DIR/$bin" >&2; exit 1; }
done

DEST="$ROOT/versions/$VERSION"
mkdir -p "$DEST"/{bin,config,data,plugins,skills,agents,commands,themes,mcp,cache,tmp,home,backups}
install -m 700 "$SRC_DIR/aflyx" "$DEST/bin/aflyx"
install -m 700 "$SRC_DIR/aflyxd" "$DEST/bin/aflyxd"
( cd "$DEST" && sha256sum bin/aflyx bin/aflyxd > SHA256SUMS )

make_wrapper() {
  local name="$1"
  cat > "$ROOT/bin/$name" <<EOF
#!/usr/bin/env bash
set -euo pipefail
export AFLYX_ROOT="$ROOT"
export AFLYX_VERSION="$VERSION"
export AFLYX_CONFIG_DIR="$ROOT/current/config"
export AFLYX_DATA_DIR="$ROOT/current/data"
export AFLYX_PLUGINS_DIR="$ROOT/current/plugins"
export AFLYX_SKILLS_DIR="$ROOT/current/skills"
export AFLYX_AGENTS_DIR="$ROOT/current/agents"
export AFLYX_COMMANDS_DIR="$ROOT/current/commands"
export AFLYX_THEMES_DIR="$ROOT/current/themes"
export AFLYX_MCP_DIR="$ROOT/current/mcp"
export XDG_CONFIG_HOME="$ROOT/current/config/xdg"
export XDG_DATA_HOME="$ROOT/current/data/xdg"
export XDG_CACHE_HOME="$ROOT/current/cache"
export TMPDIR="$ROOT/current/tmp"
mkdir -p "\$AFLYX_CONFIG_DIR" "\$AFLYX_DATA_DIR" "\$XDG_CONFIG_HOME" "\$XDG_DATA_HOME" "\$XDG_CACHE_HOME" "\$TMPDIR"
exec "$ROOT/current/bin/$name" "\$@"
EOF
  chmod 700 "$ROOT/bin/$name"
}

mkdir -p "$ROOT/bin"
make_wrapper aflyx
make_wrapper aflyxd

ln -sfn "$DEST" "$ROOT/current"
echo "Instalado: $DEST"
echo "Binarios: $ROOT/bin/aflyx  $ROOT/bin/aflyxd"
echo "Para usar: export PATH=\"$ROOT/bin:\$PATH\""
