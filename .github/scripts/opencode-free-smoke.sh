#!/bin/sh
set -eu

BIN=${AFLYX_BIN:-target/release/aflyx}
RESULTS=${RESULTS:-dist/linux-functional}
SUMMARY="$RESULTS/opencode-provider-summary.txt"
ROOT=${AFLYX_PROVIDER_ROOT:-"${TMPDIR:-/tmp}/aflyx-opencode-provider-$$"}
mkdir -p "$RESULTS" "$ROOT/home" "$ROOT/config" "$ROOT/data" "$ROOT/cache" "$ROOT/project"
export HOME="$ROOT/home"
export XDG_CONFIG_HOME="$ROOT/config"
export XDG_DATA_HOME="$ROOT/data"
export XDG_CACHE_HOME="$ROOT/cache"

if [ -z "${OPENCODE_API_KEY:-}" ]; then
  printf '%s\n' "LIVE_PROVIDER_MESSAGES=SKIPPED (OPENCODE_API_KEY is not configured)" | tee "$SUMMARY"
  exit 0
fi

test -x "$BIN"
cd "$ROOT/project"
token_prefix="AFLYX_OPENCODE_FREE_SMOKE"
prompt="Return exactly this marker and nothing else:"
models="deepseek-v4-flash-free minimax-m2.5-free crouton-alpha-free"

for model in $models; do
  marker="${token_prefix}_${model}"
  title="AflyxCode provider test $model"
  output="$RESULTS/provider-$model.txt"
  if ! timeout -k 5s 120s "$BIN" --standalone run \
    --model "opencode/$model" --format json --title "$title" "$prompt $marker" >"$output" 2>&1; then
    cat "$output" >&2
    echo "OpenCode free model failed: $model" >&2
    exit 1
  fi
  if ! grep -Fq "$marker" "$output"; then
    cat "$output" >&2
    echo "Model did not return the required response marker: $model" >&2
    exit 1
  fi

  list="$RESULTS/sessions-$model.json"
  timeout -k 5s 30s "$BIN" --standalone session list --format json >"$list" 2>&1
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
    exit 1
  fi

  export_file="$RESULTS/export-$model.json"
  timeout -k 5s 30s "$BIN" --standalone session export "$session_id" >"$export_file" 2>&1
  if ! grep -Fq "$marker" "$export_file"; then
    cat "$export_file" >&2
    echo "Model transcript was not persisted for $model" >&2
    exit 1
  fi
  echo "LIVE_MESSAGE_AND_TRANSCRIPT_PERSISTENCE=PASS model=$model session=$session_id" | tee -a "$SUMMARY"
done

echo "OPEN_CODE_PROTOCOLS_TESTED=chat-completions,anthropic-messages,responses" | tee -a "$SUMMARY"
