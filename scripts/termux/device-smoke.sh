#!/usr/bin/env bash
# Functional smoke test on a real Android device running native Termux/Bionic.
# Tests only the AflyxCode product executable: aflyx.
set -Eeuo pipefail

BIN="${1:-${AFLYX_BIN:-./aflyx}}"
[[ -x "$BIN" ]] || {
  echo "ERROR: executable not found or not executable: $BIN" >&2
  echo "Usage: bash scripts/termux/device-smoke.sh /path/to/aflyx" >&2
  exit 2
}
BIN="$(cd "$(dirname "$BIN")" && pwd)/$(basename "$BIN")"
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"

fail() { echo "FAIL: $*" >&2; exit 1; }
for tool in readelf curl getprop; do
  command -v "$tool" >/dev/null 2>&1 || fail "missing '$tool' (Termux: pkg install binutils curl)"
done
[[ "$(uname -m)" == "aarch64" ]] || fail "expected aarch64 device; got $(uname -m)"
[[ -n "${PREFIX:-}" && -d "$PREFIX" ]] || fail "PREFIX is not a valid Termux package prefix"
SDK="$(getprop ro.build.version.sdk 2>/dev/null || true)"
[[ -n "$SDK" ]] || fail "Android SDK level could not be detected"
INTERP="$(readelf -l "$BIN" | awk -F'[][]' '/Requesting program interpreter:/ { sub(/^.*: /, "", $2); print $2; exit }')"
[[ "$INTERP" == "/system/bin/linker64" ]] || fail "not a native Android/Bionic executable (interpreter: ${INTERP:-missing})"

TMP_ROOT="$(mktemp -d "${TMPDIR:-$PREFIX/tmp}/aflyx-device-smoke.XXXXXX")"
SERVER_PID=""
KEEP="${AFLYX_SMOKE_KEEP:-0}"
PASSWORD="termux-smoke-$(date +%s)-$$-local-only"

cleanup() {
  if [[ -n "$SERVER_PID" ]] && kill -0 "$SERVER_PID" 2>/dev/null; then
    kill -TERM "$SERVER_PID" 2>/dev/null || true
    wait "$SERVER_PID" 2>/dev/null || true
  fi
  if [[ "$KEEP" == "1" ]]; then echo "Diagnostic files retained at: $TMP_ROOT"; else rm -rf "$TMP_ROOT"; fi
}
trap cleanup EXIT

mkdir -p "$TMP_ROOT/home" "$TMP_ROOT/config" "$TMP_ROOT/data" "$TMP_ROOT/cache" "$TMP_ROOT/state" "$TMP_ROOT/work"
export HOME="$TMP_ROOT/home"
export XDG_CONFIG_HOME="$TMP_ROOT/config"
export XDG_DATA_HOME="$TMP_ROOT/data"
export XDG_CACHE_HOME="$TMP_ROOT/cache"
export XDG_STATE_HOME="$TMP_ROOT/state"
export TMPDIR="$TMP_ROOT"
export AFLYX_CONFIG_DIR="$TMP_ROOT/config/aflyx"
export AFLYX_DATA_DIR="$TMP_ROOT/data/aflyx"
export AFLYX_PASSWORD="$PASSWORD"
cd "$TMP_ROOT/work"

echo "Device: $(getprop ro.product.model 2>/dev/null || echo Android) / Android SDK $SDK / $(uname -m)"
echo "Binary: $BIN"
echo "ELF interpreter: $INTERP"

run_cli_check() {
  local name="$1"; shift
  local out="$TMP_ROOT/${name}.out"
  "$BIN" "$@" >"$out" 2>&1 || { cat "$out" >&2; fail "CLI command failed: aflyx $*"; }
  [[ -s "$out" ]] || fail "CLI command produced no output: aflyx $*"
  echo "PASS: aflyx $*"
}
run_cli_check version --version
run_cli_check help --help
run_cli_check run-help run --help
run_cli_check serve-help serve --help
run_cli_check themes settings themes

start_server() {
  local log="$TMP_ROOT/server.log"
  : > "$log"
  "$BIN" serve --hostname 127.0.0.1 --port 0 >"$log" 2>&1 &
  SERVER_PID=$!
  local base=""
  for ((i=0; i<100; i++)); do
    kill -0 "$SERVER_PID" 2>/dev/null || { cat "$log" >&2; fail "server exited during startup"; }
    base="$(sed -nE 's/.*server listening on (http:\/\/127\.0\.0\.1:[0-9]+).*/\1/p' "$log" | head -n 1)"
    if [[ -n "$base" ]] && curl -fsS --max-time 2 --user "aflyx:$PASSWORD" "$base/api/global/health" >"$TMP_ROOT/info.json"; then
      echo "$base"; return 0
    fi
    sleep 0.2
  done
  cat "$log" >&2
  fail "AflyxCode HTTP server did not become ready"
}
stop_server() {
  if [[ -n "$SERVER_PID" ]]; then
    kill -TERM "$SERVER_PID" 2>/dev/null || true
    wait "$SERVER_PID" 2>/dev/null || true
    SERVER_PID=""
  fi
}

BASE="$(start_server)"
echo "PASS: HTTP server ready at $BASE"
HTTP_CODE="$(curl -sS --max-time 5 -o "$TMP_ROOT/unauthorized.json" -w '%{http_code}' --user "aflyx:incorrect-password" "$BASE/api/global/health")"
[[ "$HTTP_CODE" == "401" ]] || fail "invalid credentials should be rejected (HTTP $HTTP_CODE)"
echo "PASS: HTTP authentication rejects an invalid password"

curl -fsS --max-time 5 --user "aflyx:$PASSWORD" "$BASE/api/global/health" >"$TMP_ROOT/info.json"
grep -q '"version"' "$TMP_ROOT/info.json" || fail "server info response has no version"
curl -fsS --max-time 5 --user "aflyx:$PASSWORD" "$BASE/api/session" >"$TMP_ROOT/sessions.json"
grep -q '"data"' "$TMP_ROOT/sessions.json" || fail "session list response has no data envelope"
echo "PASS: authenticated HTTP session listing"

"$BIN" --server "$BASE" session list --format json >"$TMP_ROOT/cli-session-list.txt" 2>&1 || {
  cat "$TMP_ROOT/cli-session-list.txt" >&2
  fail "CLI could not read sessions through its server connection"
}
grep -q '^\[' "$TMP_ROOT/cli-session-list.txt" || fail "CLI session list did not return JSON array output"
echo "PASS: CLI-to-server session listing"

stop_server
BASE="$(start_server)"
curl -fsS --max-time 5 --user "aflyx:$PASSWORD" "$BASE/api/global/health" >"$TMP_ROOT/health-after-restart.json"
curl -fsS --max-time 5 --user "aflyx:$PASSWORD" "$BASE/api/session" >"$TMP_ROOT/sessions-after-restart.json"
grep -q '"data"' "$TMP_ROOT/sessions-after-restart.json" || fail "session list failed after server restart"
"$BIN" --server "$BASE" session list --format json >"$TMP_ROOT/cli-session-list-after-restart.txt" 2>&1 || {
  cat "$TMP_ROOT/cli-session-list-after-restart.txt" >&2
  fail "CLI could not reconnect after server restart"
}
grep -q '^\[' "$TMP_ROOT/cli-session-list-after-restart.txt" || fail "CLI session list failed after server restart"
echo "PASS: server restart, health endpoint and CLI reconnection"
stop_server

if [[ "${AFLYX_RUN_CARGO_TESTS:-0}" == "1" ]]; then
  command -v cargo >/dev/null 2>&1 || fail "cargo is required for AFLYX_RUN_CARGO_TESTS=1"
  (
    cd "$REPO_ROOT"
    export CARGO_BUILD_JOBS="${AFLYX_CARGO_BUILD_JOBS:-2}"
    cargo test --locked --no-fail-fast -p aflyx-cli --lib
    cargo test --locked --no-fail-fast -p aflyx-server --lib
  )
  echo "PASS: on-device Rust unit tests"
else
  echo "SKIP: on-device cargo unit tests (set AFLYX_RUN_CARGO_TESTS=1 to enable)"
fi
echo
echo "TERMUX DEVICE SMOKE: PASS"
