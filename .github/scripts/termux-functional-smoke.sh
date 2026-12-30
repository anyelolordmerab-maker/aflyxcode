#!/bin/sh
set -eu

BIN=${AFLYX_BIN:-/audit/aflyx}
RESULTS=${RESULTS:-/results}
ROOT=${AFLYX_FUNCTIONAL_ROOT:-"$HOME/.cache/aflyx-functional-$$"}
WORKSPACE="$ROOT/workspace"
DENY_WORKSPACE="$ROOT/deny-workspace"
mkdir -p "$RESULTS" "$WORKSPACE" "$DENY_WORKSPACE" \
  "$ROOT/home" "$ROOT/config" "$ROOT/data" "$ROOT/cache"
export HOME="$ROOT/home"
export XDG_CONFIG_HOME="$ROOT/config"
export XDG_DATA_HOME="$ROOT/data"
export XDG_CACHE_HOME="$ROOT/cache"

for command_name in grep sed head timeout wc; do
  command -v "$command_name" >/dev/null 2>&1 || {
    echo "Missing required command: $command_name" >&2
    exit 127
  }
done
test -x "$BIN"

run() {
  name=$1
  shift
  if timeout -k 3s 30s "$BIN" "$@" > "$RESULTS/$name.txt" 2>&1; then
    echo "$name=PASS"
  else
    status=$?
    cat "$RESULTS/$name.txt" >&2
    echo "$name=FAIL exit=$status" >&2
    return "$status"
  fi
}

run version --version
grep -Eiq '^aflyx v' "$RESULTS/version.txt"
grep -q '(aflyx 1.0.0)' "$RESULTS/version.txt"
run help --help
grep -Eiq 'SUBCOMMANDS|AflyxCode' "$RESULTS/help.txt"
grep -Fq 'ΔFLYXCODE' "$RESULTS/help.txt"
if grep -Fq 'Δ AFLYXCODE' "$RESULTS/help.txt"; then
  echo "CLI help rendered Delta as a separate symbol instead of the A" >&2
  exit 1
fi
run completions --completions bash
test "$(wc -c < "$RESULTS/completions.txt")" -gt 1000
run paths debug paths
DB_PATH=$(sed -n 's/^db[[:space:]]*//p' "$RESULTS/paths.txt")
case "$DB_PATH" in "$XDG_DATA_HOME"/*) ;; *) echo "database escaped test data root: $DB_PATH" >&2; exit 1 ;; esac

# SQLite-backed memory: add in one process, retrieve in later processes.
SCOPE_ID="functional-ci-$$"
TOKEN="aflyx-functional-memory-$$"
run memory-add memory add --standalone --scope global --scope-id "$SCOPE_ID" --content "$TOKEN" --kind fact
grep -q "$TOKEN" "$RESULTS/memory-add.txt"
run memory-search memory search --standalone --scope global --scope-id "$SCOPE_ID" "$TOKEN"
grep -q "$TOKEN" "$RESULTS/memory-search.txt"
run memory-list memory list --standalone --scope global --scope-id "$SCOPE_ID"
grep -q "$TOKEN" "$RESULTS/memory-list.txt"

# Durable task lifecycle across independent CLI invocations.
PROJECT_ID="functional-ci-$$"
run task-create task create --standalone --project "$PROJECT_ID" --title "Aflyx functional task $$" --description "create, list, claim, complete, read"
TASK_ID=$(sed -n 's/.*"id"[[:space:]]*:[[:space:]]*"\([^"]*\)".*/\1/p' "$RESULTS/task-create.txt" | head -n 1)
test -n "$TASK_ID"
run task-list task list --standalone --project "$PROJECT_ID"
grep -q "$TASK_ID" "$RESULTS/task-list.txt"
run task-claim task claim --standalone --worker aflyx-functional-ci --lease-ms 30000
grep -q "$TASK_ID" "$RESULTS/task-claim.txt"
grep -q '"state": "running"' "$RESULTS/task-claim.txt"
run task-complete task complete --standalone "$TASK_ID" --worker aflyx-functional-ci --output functional-ok
run task-get task get --standalone "$TASK_ID"
grep -q '"state": "done"' "$RESULTS/task-get.txt"
grep -q 'functional-ok' "$RESULTS/task-get.txt"

# The default policy must deny shell execution.
set +e
timeout -k 3s 15s "$BIN" sandbox exec --workspace "$DENY_WORKSPACE" -- sh -c 'printf forbidden' > "$RESULTS/sandbox-default-deny.txt" 2>&1
deny_status=$?
set -e
if [ "$deny_status" -eq 0 ] || ! grep -qi 'not allowed' "$RESULTS/sandbox-default-deny.txt"; then
  echo "sandbox default policy did not deny shell execution" >&2
  cat "$RESULTS/sandbox-default-deny.txt" >&2
  exit 1
fi

# Explicit allowlist: exercise real argv execution, output capture and exit-code propagation.
mkdir -p "$WORKSPACE/.aflyx"
printf '%s\n' '{"version":1,"profile":"workspace","maxRuntimeSeconds":15,"maxOutputBytes":4096,"minimalEnvironment":true,"allowNetwork":false,"allowCommands":["sh"],"allowedTermuxCommands":[],"envAllowlist":[],"protectPolicyFiles":true,"limits":{}}' > "$WORKSPACE/.aflyx/policy.json"
set +e
timeout -k 3s 20s "$BIN" sandbox exec --workspace "$WORKSPACE" -- sh -c 'pwd; printf shell-output-ok > "$1"; exit 7' sh "$WORKSPACE/shell-output.txt" > "$RESULTS/sandbox-allowed-shell.txt" 2>&1
shell_status=$?
set -e
if [ "$shell_status" -ne 7 ] || ! grep -Fxq "$WORKSPACE" "$RESULTS/sandbox-allowed-shell.txt" || ! grep -q 'shell-output-ok' "$WORKSPACE/shell-output.txt"; then
  echo "allowlisted shell failed to preserve output/exit status (got $shell_status)" >&2
  cat "$RESULTS/sandbox-allowed-shell.txt" >&2
  exit 1
fi

# Strict isolation must fail closed if the kernel has no usable backend.
set +e
timeout -k 3s 20s "$BIN" sandbox exec --require-isolation --workspace "$WORKSPACE" -- sh -c 'printf strict-shell-ran' > "$RESULTS/sandbox-strict-isolation.txt" 2>&1
strict_status=$?
set -e
if [ "$strict_status" -ne 0 ] && grep -qi 'required isolation is unavailable' "$RESULTS/sandbox-strict-isolation.txt"; then
  strict_result="FAIL_CLOSED_NO_KERNEL_BACKEND"
elif [ "$strict_status" -eq 0 ] && grep -q 'strict-shell-ran' "$RESULTS/sandbox-strict-isolation.txt"; then
  set +e
  escape_path="/tmp/aflyx-sandbox-escape-$"
  timeout -k 3s 20s "$BIN" sandbox exec --require-isolation --workspace "$WORKSPACE" -- sh -c 'printf escaped > "$1"' sh "$escape_path" > "$RESULTS/sandbox-strict-escape.txt" 2>&1
  escape_status=$?
  set -e
  if [ "$escape_status" -eq 0 ] || [ -e "$escape_path" ]; then
    echo "strict sandbox allowed writing outside the workspace" >&2
    cat "$RESULTS/sandbox-strict-escape.txt" >&2
    exit 1
  fi
  strict_result="KERNEL_ISOLATION_AVAILABLE_EXTERNAL_WRITE_DENIED"
else
  echo "strict isolation returned an unexpected result (exit=$strict_status)" >&2
  cat "$RESULTS/sandbox-strict-isolation.txt" >&2
  exit 1
fi

run sessions session list --standalone --format json

{
  echo "MEMORY_ADD_SEARCH_LIST=PASS"
  echo "TASK_CREATE_LIST_CLAIM_COMPLETE_GET=PASS"
  echo "SHELL_DEFAULT_DENY=PASS"
  echo "SHELL_ALLOWLIST_WORKSPACE_STDOUT_EXIT=PASS exit=$shell_status"
  echo "STRICT_ISOLATION=$strict_result"
  echo "DATABASE_PATH=$DB_PATH"
} | tee "$RESULTS/functional-summary.txt"
