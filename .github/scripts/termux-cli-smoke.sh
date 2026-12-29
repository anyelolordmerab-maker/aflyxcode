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
test -x /system/bin/linker64
test -s /system/lib64/libc.so
test -x "$BIN"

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
grep -Eiq 'AflyxCode' "$RESULTS/cli-help.txt"
grep -Eiq 'home|data|cache' "$RESULTS/cli-debug-paths.txt"

"$BIN" serve --port 0 > "$STATE_DIR/server.log" 2>&1 &
server_pid=$!
cleanup() {
  if [ -n "${server_pid:-}" ] && kill -0 "$server_pid" 2>/dev/null; then
    kill -TERM "$server_pid" 2>/dev/null || true
    wait "$server_pid" 2>/dev/null || true
  fi
}
trap cleanup EXIT HUP INT TERM

url=
password=
attempt=0
while [ "$attempt" -lt 60 ]; do
  url=$(sed -n 's/^server listening on //p' "$STATE_DIR/server.log" | head -n 1)
  password=$(sed -n 's/^server password //p' "$STATE_DIR/server.log" | head -n 1)
  if [ -n "$url" ] && [ -n "$password" ]; then break; fi
  if ! kill -0 "$server_pid" 2>/dev/null; then
    sed -E 's/^server password .*/server password [REDACTED]/' "$STATE_DIR/server.log"
    exit 1
  fi
  sleep 0.5
  attempt=$((attempt + 1))
done
test -n "$url"
test -n "$password"

no_auth_code=
attempt=0
while [ "$attempt" -lt 20 ]; do
  no_auth_code=$(curl -sS -o "$STATE_DIR/no-auth.json" -w '%{http_code}' "$url/api/info" || true)
  [ "$no_auth_code" = 401 ] && break
  sleep 0.25
  attempt=$((attempt + 1))
done
test "$no_auth_code" = 401

write_auth_config() {
  auth_password=$1
  config_path=$2
  escaped_password=$(printf '%s' "$auth_password" | sed 's/\\/\\\\/g; s/"/\\"/g')
  printf 'user = "aflyx:%s"\n' "$escaped_password" > "$config_path"
  chmod 600 "$config_path"
}
write_auth_config 'deliberately-wrong' "$STATE_DIR/bad-auth.conf"
bad_auth_code=
attempt=0
while [ "$attempt" -lt 20 ]; do
  bad_auth_code=$(curl -sS -o "$STATE_DIR/bad-auth.json" -w '%{http_code}' --config "$STATE_DIR/bad-auth.conf" "$url/api/info" || true)
  [ "$bad_auth_code" = 401 ] && break
  sleep 0.25
  attempt=$((attempt + 1))
done
test "$bad_auth_code" = 401

write_auth_config "$password" "$STATE_DIR/valid-auth.conf"
http_code=
attempt=0
while [ "$attempt" -lt 30 ]; do
  http_code=$(curl -sS -o "$STATE_DIR/server-info.json" -w '%{http_code}' --config "$STATE_DIR/valid-auth.conf" "$url/api/info" || true)
  [ "$http_code" = 200 ] && break
  sleep 0.5
  attempt=$((attempt + 1))
done
test "$http_code" = 200
grep -q '"version"' "$STATE_DIR/server-info.json"
printf 'unauthenticated=%s\nwrong_password=%s\nvalid_password=%s\n' "$no_auth_code" "$bad_auth_code" "$http_code" > "$RESULTS/server-auth-status.txt"
cp "$STATE_DIR/server-info.json" "$RESULTS/server-info.json"
rm -f "$STATE_DIR/bad-auth.conf" "$STATE_DIR/valid-auth.conf"
sed -E 's/^server password .*/server password [REDACTED]/' "$STATE_DIR/server.log" > "$RESULTS/server-startup.log"

kill -TERM "$server_pid"
if wait "$server_pid"; then
  server_status=0
else
  server_status=$?
fi
server_pid=
if [ "$server_status" -ne 0 ] && [ "$server_status" -ne 143 ]; then
  echo "Server did not stop cleanly: status=$server_status" >&2
  exit 1
fi
trap - EXIT HUP INT TERM

echo "BIONIC_LINKER=PASS"
echo "CLI_VERSION_HELP_DEBUG_PATHS=PASS"
echo "SERVER_AUTH_HTTP unauthenticated=$no_auth_code wrong_password=$bad_auth_code valid_password=$http_code"
echo "SERVER_START_AUTH_NEGATIVE_AND_POSITIVE_GRACEFUL_SHUTDOWN=PASS"
