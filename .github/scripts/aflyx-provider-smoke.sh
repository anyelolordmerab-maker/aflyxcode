#!/bin/sh
set -eu

BIN=${AFLYX_BIN:-target/release/aflyx}
RESULTS=${RESULTS:-dist/linux-functional}
SUMMARY="$RESULTS/aflyx-provider-summary.txt"
ROOT=${AFLYX_PROVIDER_ROOT:-"${TMPDIR:-/tmp}/aflyx-provider-smoke-$$"}
mkdir -p "$RESULTS" "$ROOT/home" "$ROOT/config" "$ROOT/data" "$ROOT/cache" "$ROOT/project"
export HOME="$ROOT/home"
export XDG_CONFIG_HOME="$ROOT/config"
export XDG_DATA_HOME="$ROOT/data"
export XDG_CACHE_HOME="$ROOT/cache"

# OPENCODE_API_KEY remains the upstream credential name for the Aflyx provider endpoint.
if [ -z "${OPENCODE_API_KEY:-}" ]; then
  printf '%s\n' "LIVE_PROVIDER_PROTOCOLS=SKIPPED (OPENCODE_API_KEY is not configured)" | tee "$SUMMARY"
  exit 0
fi

test -x "$BIN"
cd "$ROOT/project"
token_prefix="AFLYX_PROVIDER_FREE_SMOKE"
prompt="Return exactly this marker and nothing else:"

run_model() {
  model="$1"
  protocol="$2"
  marker="${token_prefix}_${model}"
  title="AflyxCode provider test $model"
  output="$RESULTS/provider-$model.txt"

  if timeout -k 5s 60s "$BIN" --standalone run \
    --model "opencode/$model" --format json --title "$title" "$prompt $marker" >"$output" 2>&1; then
    if ! grep -Fq "$marker" "$output"; then
      cat "$output" >&2
      echo "Model did not return the required response marker: $model" >&2
      return 1
    fi
  else
    status=$?
    if grep -Eq '"type":"provider.no-route"|Model unavailable' "$output" || [ "$status" -eq 124 ] || [ "$status" -eq 137 ]; then
      echo "LIVE_PROVIDER_MODEL=SKIPPED protocol=$protocol model=$model reason=no-route-or-timeout" | tee -a "$SUMMARY"
      return 2
    fi
    cat "$output" >&2
    echo "Aflyx provider model failed: $model (exit=$status)" >&2
    return 1
  fi

  list="$RESULTS/sessions-$model.json"
  if ! timeout -k 5s 20s "$BIN" --standalone session list --format json >"$list" 2>&1; then
    cat "$list" >&2
    echo "Session listing failed after model run: $model" >&2
    return 1
  fi
  session_id=$(python3 - "$list" "$title" <<'PY'
import json, sys
data = json.load(open(sys.argv[1], encoding="utf-8"))
title = sys.argv[2]
def walk(value):
    if isinstance(value, dict):
        if value.get("title") == title and isinstance(value.get("id"), str):
            return value["id"]
        for child in value.values():
            found = walk(child)
            if found:
                return found
    elif isinstance(value, list):
        for child in value:
            found = walk(child)
            if found:
                return found
    return None
result = walk(data)
if result:
    print(result)
PY
)
  if [ -z "$session_id" ]; then
    cat "$list" >&2
    echo "Session metadata was not persisted for $model" >&2
    return 1
  fi

  export_file="$RESULTS/export-$model.json"
  if ! timeout -k 5s 20s "$BIN" --standalone session export "$session_id" >"$export_file" 2>&1; then
    cat "$export_file" >&2
    echo "Session export failed for $model" >&2
    return 1
  fi
  if ! grep -Fq "$marker" "$export_file"; then
    cat "$export_file" >&2
    echo "Model transcript was not persisted for $model" >&2
    return 1
  fi
  echo "LIVE_MESSAGE_AND_TRANSCRIPT_PERSISTENCE=PASS protocol=$protocol model=$model session=$session_id" | tee -a "$SUMMARY"
  return 0
}

try_protocol() {
  protocol="$1"
  shift
  for model in "$@"; do
    if run_model "$model" "$protocol"; then
      return 0
    else
      status=$?
      if [ "$status" -ne 2 ]; then
        return "$status"
      fi
    fi
  done
  echo "No routable Aflyx provider model found for protocol $protocol" >&2
  return 1
}

# One real response and persisted transcript are required per protocol.
# Unroutable/slow catalog entries fall through to a second free model for the same protocol.
try_protocol chat-completions big-pickle mimo-v2.6-flash-free
try_protocol messages minimax-m2.5-free qwen4-max-free
try_protocol responses crouton-alpha-free subq-savant-1.4-free

echo "AFLYX_PROVIDER_PROTOCOLS_TESTED=chat-completions,messages,responses" | tee -a "$SUMMARY"
