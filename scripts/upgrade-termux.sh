#!/usr/bin/env bash
# Actualiza el único ELF Termux con verificación SHA-256 y rollback.
set -euo pipefail
ROOT="${AFLYX_ROOT:-$HOME/.local/aflyxcode}"
REPO="anyelolordmerab-maker/aflyxcode"
API="https://api.github.com/repos/$REPO/releases/latest"
TMP="$(mktemp -d "${TMPDIR:-/tmp}/aflyx-upgrade.XXXXXX")"
trap 'rm -rf "$TMP"' EXIT
JSON="$(curl -fsSL "$API")"
ASSET="$(printf '%s' "$JSON" | python3 -c 'import json,sys; d=json.load(sys.stdin); print(next(a["name"] for a in d["assets"] if a["name"].endswith("-termux-aarch64.tar.zst") and not a["name"].endswith(".sha256")))')"
URL="$(ASSET="$ASSET" python3 -c 'import json,sys,os; d=json.load(sys.stdin); n=os.environ["ASSET"]; print(next(a["browser_download_url"] for a in d["assets"] if a["name"]==n))' <<<"$JSON")"
SHA_URL="$(ASSET="$ASSET" python3 -c 'import json,sys,os; d=json.load(sys.stdin); n=os.environ["ASSET"]+".sha256"; print(next(a["browser_download_url"] for a in d["assets"] if a["name"]==n))' <<<"$JSON")"
curl -fsSL "$URL" -o "$TMP/$ASSET"
curl -fsSL "$SHA_URL" -o "$TMP/$ASSET.sha256"
( cd "$TMP" && sha256sum -c "$ASSET.sha256" )
tar --zstd -xf "$TMP/$ASSET" -C "$TMP"
test -s "$TMP/aflyx"
VERSION="release-$(date +%Y%m%d-%H%M%S)"
DEST="$ROOT/versions/$VERSION"
mkdir -p "$DEST/bin"
install -m 700 "$TMP/aflyx" "$DEST/bin/aflyx"
( cd "$DEST" && sha256sum bin/aflyx > SHA256SUMS )
OLD="$(readlink "$ROOT/current" || true)"
ln -sfn "$DEST" "$ROOT/current"
if ! "$ROOT/current/bin/aflyx" --version >/dev/null 2>&1; then
  if [ -n "$OLD" ]; then ln -sfn "$OLD" "$ROOT/current"; fi
  echo "Actualización fallida; se restauró la versión anterior" >&2
  exit 1
fi
echo "AflyxCode actualizado: $VERSION"
