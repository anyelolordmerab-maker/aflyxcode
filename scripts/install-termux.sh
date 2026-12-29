#!/usr/bin/env bash
# Instala exclusivamente el ELF AflyxCode nativo ARM64/Bionic.
set -euo pipefail
ROOT="${AFLYX_ROOT:-$HOME/.local/aflyxcode}"
SRC_DIR="${1:-$(cd "$(dirname "$0")/.." && pwd)/target/aarch64-linux-android/release}"
VERSION="${2:-local-$(date +%Y%m%d-%H%M%S)}"
BIN="$SRC_DIR/aflyx"
test -s "$BIN" || { echo "falta el único ELF $BIN" >&2; exit 1; }
DEST="$ROOT/versions/$VERSION"
mkdir -p "$DEST/bin" "$ROOT/bin" "$ROOT/config" "$ROOT/data" "$ROOT/config/xdg" "$ROOT/data/xdg"
install -m 700 "$BIN" "$DEST/bin/aflyx"
( cd "$DEST" && sha256sum bin/aflyx > SHA256SUMS )
cat > "$ROOT/bin/aflyx" <<EOF
#!/usr/bin/env bash
set -euo pipefail
export AFLYX_CONFIG_DIR="$ROOT/config"
export AFLYX_DATA_DIR="$ROOT/data"
export XDG_CONFIG_HOME="$ROOT/config/xdg"
export XDG_DATA_HOME="$ROOT/data/xdg"
exec "$ROOT/current/bin/aflyx" "\$@"
EOF
chmod 700 "$ROOT/bin/aflyx"
ln -sfn "$DEST" "$ROOT/current"
echo "Instalado: $DEST/bin/aflyx"
echo "Añade $ROOT/bin a PATH y ejecuta aflyx."
