#!/usr/bin/env bash
# Actualización en caliente desde GitHub Releases, con verificación SHA-256 y rollback.
set -euo pipefail

ROOT="${AFLYX_ROOT:-$HOME/.local/aflyxcode}"
REPO="anyelolordmerab-maker/aflyxcode"
ASSET="aflyxcode-termux-aarch64.tar.zst"
API="https://api.github.com/repos/$REPO/releases/latest"

TMP="$(mktemp -d "${TMPDIR:-/tmp}/aflyx-upgrade.XXXXXX")"
trap 'rm -rf "$TMP"' EXIT

JSON="$(curl -fsSL "$API")"
URL="$(printf '%s' "$JSON" | python3 -c 'import json,sys; d=json.load(sys.stdin); print(next(a["browser_download_url"] for a in d["assets"] if a["name"]=="aflyxcode-termux-aarch64.tar.zst"))')"
SHA_URL="$(printf '%s' "$JSON" | python3 -c 'import json,sys; d=json.load(sys.stdin); print(next(a["browser_download_url"] for a in d["assets"] if a["name"]=="aflyxcode-termux-aarch64.tar.zst.sha256"))')"

curl -fsSL "$URL" -o "$TMP/$ASSET"
curl -fsSL "$SHA_URL" -o "$TMP/$ASSET.sha256"
( cd "$TMP" && sha256sum -c "$ASSET.sha256" )
tar --zstd -xf "$TMP/$ASSET" -C "$TMP"
test -f "$TMP/aflyx" && test -f "$TMP/aflyxd"

VERSION="release-$(date +%Y%m%d-%H%M%S)"
DEST="$ROOT/versions/$VERSION"
mkdir -p "$DEST/bin"
install -m 700 "$TMP/aflyx" "$DEST/bin/aflyx"
install -m 700 "$TMP/aflyxd" "$DEST/bin/aflyxd"
( cd "$DEST" && sha256sum bin/aflyx bin/aflyxd > SHA256SUMS )

OLD="$(readlink "$ROOT/current" || true)"
ln -sfn "$DEST" "$ROOT/current"
if ! "$ROOT/bin/aflyx" --version >/dev/null 2>&1; then
  if [ -n "$OLD" ]; then ln -sfn "$OLD" "$ROOT/current"; fi
  echo "Actualización fallida; se restauró la versión anterior" >&2
  exit 1
fi
echo "AflyxCode actualizado a $VERSION"
