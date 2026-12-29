#!/bin/sh
set -eu

WORKSPACE_ROOT=${1:?workspace path required}
export LD_LIBRARY_PATH="$PREFIX/lib${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
export XDG_CONFIG_HOME="$HOME/.config"
export XDG_DATA_HOME="$HOME/.local/share"
export XDG_CACHE_HOME="$HOME/.cache"
mkdir -p "$HOME" "$XDG_CONFIG_HOME" "$XDG_DATA_HOME" "$XDG_CACHE_HOME"
cd "$HOME"

command -v timeout >/dev/null 2>&1 || {
  echo "Missing required Termux command: timeout" >&2
  exit 127
}
test -x /system/bin/linker64
test -s /system/lib64/libc.so
test -s "$WORKSPACE_ROOT/termux-test-binaries.txt"

total=0
failed=0
while IFS= read -r bin; do
  [ -n "$bin" ] || continue
  case "$bin" in
    /*|*../*) echo "Unsafe test executable path: $bin" >&2; exit 2 ;;
  esac
  executable="$WORKSPACE_ROOT/$bin"
  if [ ! -x "$executable" ]; then
    echo "Missing/non-executable test binary: $executable" >&2
    failed=$((failed + 1))
    continue
  fi
  total=$((total + 1))
  echo "==> $bin"
  started=$(date +%s)
  if timeout -k 5s 10m "$executable" --test-threads=1; then
    echo "TEST_BINARY_PASS=$bin elapsed_seconds=$(($(date +%s)-started))"
  else
    status=$?
    failed=$((failed + 1))
    echo "TEST_BINARY_FAIL=$bin exit=$status elapsed_seconds=$(($(date +%s)-started))"
  fi
done < "$WORKSPACE_ROOT/termux-test-binaries.txt"

echo "TERMUX_QEMU_TEST_BINARIES_TOTAL=$total"
echo "TERMUX_QEMU_TEST_BINARIES_FAILED=$failed"
test "$total" -gt 0
test "$failed" -eq 0
