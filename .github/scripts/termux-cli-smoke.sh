#!/bin/sh
set -eu

RESULTS=/results
BIN=/audit/aflyx
STATE_DIR="$HOME/.cache/aflyx-audit"
mkdir -p "$STATE_DIR/config" "$STATE_DIR/data" "$STATE_DIR/cache" "$RESULTS"
export LD_LIBRARY_PATH="$PREFIX/lib${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
export XDG_CONFIG_HOME="$STATE_DIR/config"
export XDG_DATA_HOME="$STATE_DIR/data"
export XDG_CACHE_HOME="$STATE_DIR/cache"

for command_name in curl timeout sed head grep; do
  command -v "$command_name" >/dev/null 2>&1 || {
    echo "Missing required Termux command: $command_name" >&2
    exit 127
  }
done
TERMUX_ARCH=$(uname -m)
case "$TERMUX_ARCH" in aarch64|arm64) ;; *) echo "Termux container is not ARM64: $TERMUX_ARCH" >&2; exit 1 ;; esac
echo "TERMUX_ARCH=$TERMUX_ARCH"
if [ ! -x /system/bin/linker64 ]; then
  echo "Missing executable Bionic linker: /system/bin/linker64" >&2
  ls -la /system/bin 2>&1 | head -40 || true
  exit 1
fi
if [ ! -s /system/lib64/libc.so ]; then
  echo "Missing Bionic libc: /system/lib64/libc.so" >&2
  ls -la /system/lib64 2>&1 | head -40 || true
  exit 1
fi
test -x "$BIN"
echo "BIONIC_LINKER_PATH=/system/bin/linker64"
echo "BIONIC_LIBC_PATH=/system/lib64/libc.so"

run_cli() {
  output_file=$1
  shift
  if "$BIN" "$@" > "$output_file" 2>&1; then
    cat "$output_file"
  else
    cat "$output_file" >&2
    return 1
  fi
}
run_cli "$RESULTS/cli-version.txt" --version
run_cli "$RESULTS/cli-help.txt" --help
run_cli "$RESULTS/cli-debug-paths.txt" debug paths
grep -Eiq 'aflyx' "$RESULTS/cli-version.txt"
grep -Fq 'ΔFLYXCODE' "$RESULTS/cli-help.txt"
if grep -Fq 'Δ AFLYXCODE' "$RESULTS/cli-help.txt"; then
  echo "CLI help rendered Delta as a separate symbol instead of the A" >&2
  exit 1
fi
grep -Eiq 'home|data|cache' "$RESULTS/cli-debug-paths.txt"

# Actual product CLI tests: persistence, task lifecycle, shell execution and security gates.
AFLYX_BIN="$BIN" RESULTS="$RESULTS/functional" sh /audit-scripts/termux-functional-smoke.sh

server_pid=
start_server() {
  : > "$STATE_DIR/server.log"
  "$BIN" serve --port 0 > "$STATE_DIR/server.log" 2>&1 &
  server_pid=$!
  url=
  password=
  attempt=0
  while [ "$attempt" -lt 60 ]; do
    url=$(sed -n 's/^server listening on //p' "$STATE_DIR/server.log" | head -n 1)
    password=$(sed -n 's/^server password //p' "$STATE_DIR/server.log" | head -n 1)
    if [ -n "$url" ] && [ -n "$password" ]; then break; fi
    if ! kill -0 "$server_pid" 2>/dev/null; then
      sed -E 's/^server password .*/server password [REDACTED]/' "$STATE_DIR/server.log"
      return 1
    fi
    sleep 0.5
    attempt=$((attempt + 1))
  done
  test -n "$url"
  test -n "$password"
}
stop_server() {
  if [ -n "${server_pid:-}" ] && kill -0 "$server_pid" 2>/dev/null; then
    kill -TERM "$server_pid" 2>/dev/null || true
    if wait "$server_pid"; then status=0; else status=$?; fi
    if [ "$status" -ne 0 ] && [ "$status" -ne 143 ]; then
      echo "Server did not stop cleanly: status=$status" >&2
      return 1
    fi
  fi
  server_pid=
}
cleanup() {
  stop_server || true
}
trap cleanup EXIT HUP INT TERM

write_auth_config() {
  auth_password=$1
  config_path=$2
  escaped_password=$(printf '%s' "$auth_password" | sed 's/\\/\\\\/g; s/"/\\"/g')
  printf 'user = "aflyx:%s"\n' "$escaped_password" > "$config_path"
  chmod 600 "$config_path"
}

start_server
write_auth_config "$password" "$STATE_DIR/valid-auth.conf"
no_auth_code=$(curl -sS -o "$STATE_DIR/no-auth.json" -w '%{http_code}' "$url/api/info" || true)
test "$no_auth_code" = 401
write_auth_config 'deliberately-wrong' "$STATE_DIR/bad-auth.conf"
bad_auth_code=$(curl -sS -o "$STATE_DIR/bad-auth.json" -w '%{http_code}' --config "$STATE_DIR/bad-auth.conf" "$url/api/info" || true)
test "$bad_auth_code" = 401
http_code=$(curl -sS -o "$STATE_DIR/server-info.json" -w '%{http_code}' --config "$STATE_DIR/valid-auth.conf" "$url/api/info" || true)
test "$http_code" = 200
grep -q '"version"' "$STATE_DIR/server-info.json"

# Persist real user and synthetic messages without needing a live model API key.
session_code=$(curl -sS -o "$STATE_DIR/session-create.json" -w '%{http_code}' \
  --config "$STATE_DIR/valid-auth.conf" -H 'content-type: application/json' \
  -d '{"title":"Aflyx Termux functional audit"}' "$url/api/session")
test "$session_code" = 200
session_id=$(sed -n 's/.*"id"[[:space:]]*:[[:space:]]*"\([^"]*\)".*/\1/p' "$STATE_DIR/session-create.json" | head -n 1)
test -n "$session_id"

prompt_token="aflyx-user-message-$$"
prompt_code=$(curl -sS -o "$STATE_DIR/session-prompt.json" -w '%{http_code}' \
  --config "$STATE_DIR/valid-auth.conf" -H 'content-type: application/json' \
  -X POST -d "{\"text\":\"$prompt_token\",\"resume\":false}" \
  "$url/api/session/$session_id/prompt")
test "$prompt_code" = 200
synthetic_token="aflyx-synthetic-message-$$"
synthetic_code=$(curl -sS -o "$STATE_DIR/session-synthetic.json" -w '%{http_code}' \
  --config "$STATE_DIR/valid-auth.conf" -H 'content-type: application/json' \
  -X POST -d "{\"text\":\"$synthetic_token\",\"resume\":false}" \
  "$url/api/session/$session_id/synthetic")
test "$synthetic_code" = 200
inbox_code=$(curl -sS -o "$STATE_DIR/session-inbox-before.json" -w '%{http_code}' \
  --config "$STATE_DIR/valid-auth.conf" "$url/api/session/$session_id/inbox")
test "$inbox_code" = 200
grep -q "$prompt_token" "$STATE_DIR/session-inbox-before.json"
grep -q "$synthetic_token" "$STATE_DIR/session-inbox-before.json"

# Restart the server process, re-authenticate, and verify both queued messages survive.
stop_server
start_server
write_auth_config "$password" "$STATE_DIR/restarted-auth.conf"
restart_inbox_code=$(curl -sS -o "$STATE_DIR/session-inbox-after.json" -w '%{http_code}' \
  --config "$STATE_DIR/restarted-auth.conf" "$url/api/session/$session_id/inbox")
test "$restart_inbox_code" = 200
grep -q "$prompt_token" "$STATE_DIR/session-inbox-after.json"
grep -q "$synthetic_token" "$STATE_DIR/session-inbox-after.json"

printf 'unauthenticated=%s\nwrong_password=%s\nvalid_password=%s\n' \
  "$no_auth_code" "$bad_auth_code" "$http_code" > "$RESULTS/server-auth-status.txt"
printf 'session=%s\nuser_message=%s\nsynthetic_message=%s\nrestart_http=%s\n' \
  "$session_id" "$prompt_code" "$synthetic_code" "$restart_inbox_code" > "$RESULTS/session-message-persistence.txt"
cp "$STATE_DIR/server-info.json" "$RESULTS/server-info.json"
sed -E 's/^server password .*/server password [REDACTED]/' "$STATE_DIR/server.log" > "$RESULTS/server-startup.log"

stop_server
trap - EXIT HUP INT TERM

echo "BIONIC_ARCH=$TERMUX_ARCH"
echo "BIONIC_LINKER=PASS"
echo "CLI_VERSION_HELP_DEBUG_PATHS=PASS"
echo "FUNCTIONAL_MEMORY_TASK_SHELL=PASS"
echo "SERVER_AUTH_NEGATIVE_AND_POSITIVE=PASS"
echo "SESSION_USER_AND_SYNTHETIC_MESSAGE_RESTART_PERSISTENCE=PASS"
echo "SERVER_GRACEFUL_SHUTDOWN=PASS"
