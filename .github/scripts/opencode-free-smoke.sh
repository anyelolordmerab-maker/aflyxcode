#!/bin/sh
set -eu

BIN=${AFLYX_BIN:-target/release/aflyx}
RESULTS=${RESULTS:-dist/linux-functional}
SUMMARY="$RESULTS/opencode-provider-summary.txt"
ROOT=${AFLYX_PROVIDER_ROOT:-"${TMPDIR:-/tmp}/aflyx-opencode-provider-$$"}
CATALOG=${AFLYX_MODELS_CATALOG:-"$(pwd)/assets/models-dev/snapshot.txt"}
case "$BIN" in /*) ;; *) BIN="$(pwd)/$BIN" ;; esac
case "$RESULTS" in /*) ;; *) RESULTS="$(pwd)/$RESULTS" ;; esac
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
test -r "$CATALOG"
cd "$ROOT/project"
token_prefix="AFLYX_OPENCODE_FREE_SMOKE"
prompt="Return exactly this marker and nothing else:"

protocols=$(python3 - "$CATALOG" <<'PY'
import json, sys
catalog = json.load(open(sys.argv[1], encoding="utf-8"))
models = catalog.get("opencode", {}).get("models", {})
supported = {"chat-completions", "messages", "responses"}
routes = set()
for model in models.values():
    if model.get("status") == "deprecated":
        continue
    cost = model.get("cost", {}).get("text", {})
    if cost.get("input", {}).get("price") != 0 or cost.get("output", {}).get("price") != 0:
        continue
    if not model.get("capabilities", {}).get("tools", {}).get("supported", False):
        continue
    routes.update(supported.intersection(model.get("api", {})))
for route in sorted(routes):
    print(route)
PY
)
if [ -z "$protocols" ]; then
  echo "No active free OpenCode models with tool support exist in the bundled catalog" >&2
  exit 1
fi

candidates_for() {
  python3 - "$CATALOG" "$1" <<'PY'
import json, sys
catalog = json.load(open(sys.argv[1], encoding="utf-8"))
route = sys.argv[2]
models = catalog.get("opencode", {}).get("models", {})
for model_id, model in models.items():
    if model.get("status") == "deprecated" or route not in model.get("api", {}):
        continue
    cost = model.get("cost", {}).get("text", {})
    if cost.get("input", {}).get("price") != 0 or cost.get("output", {}).get("price") != 0:
        continue
    if model.get("capabilities", {}).get("tools", {}).get("supported", False):
        print(model_id)
PY
}

run_candidate() {
  model=$1
  protocol=$2
  marker="${token_prefix}_${protocol}_${model}"
  title="AflyxCode provider test $protocol $model"
  output="$RESULTS/provider-$protocol-$model.txt"

  if ! timeout -k 5s 120s "$BIN" --standalone run \
    --model "opencode/$model" --format json --title "$title" "$prompt $marker" >"$output" 2>&1; then
    if grep -Eq 'provider\.no-route|Model unavailable:' "$output"; then
      echo "MODEL_ROUTE_UNAVAILABLE=SKIP protocol=$protocol model=$model" | tee -a "$SUMMARY"
      return 2
    fi
    cat "$output" >&2
    echo "OpenCode model request failed: protocol=$protocol model=$model" >&2
    return 1
  fi
  if ! grep -Fq "$marker" "$output"; then
    cat "$output" >&2
    echo "Model did not return the required response marker: $model" >&2
    return 1
  fi

  list="$RESULTS/sessions-$protocol-$model.json"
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
    return 1
  fi

  export_file="$RESULTS/export-$protocol-$model.json"
  timeout -k 5s 30s "$BIN" --standalone session export "$session_id" >"$export_file" 2>&1
  if ! grep -Fq "$marker" "$export_file"; then
    cat "$export_file" >&2
    echo "Model transcript was not persisted for $model" >&2
    return 1
  fi
  echo "LIVE_MESSAGE_AND_TRANSCRIPT_PERSISTENCE=PASS protocol=$protocol model=$model session=$session_id" | tee -a "$SUMMARY"
  return 0
}

: > "$SUMMARY"
tested=0
for protocol in $protocols; do
  passed=0
  attempts=0
  for model in $(candidates_for "$protocol"); do
    attempts=$((attempts + 1))
    [ "$attempts" -le 3 ] || break
    if run_candidate "$model" "$protocol"; then
      passed=1
      tested=$((tested + 1))
      break
    else
      status=$?
      [ "$status" -eq 2 ] || exit "$status"
    fi
  done
  if [ "$passed" -ne 1 ]; then
    echo "No live free model route succeeded for protocol: $protocol" >&2
    exit 1
  fi
done

echo "OPEN_CODE_PROTOCOLS_TESTED=$(printf '%s' "$protocols" | tr '\n' ',')" | tee -a "$SUMMARY"
echo "LIVE_PROVIDER_PROTOCOLS_PASSED=$tested" | tee -a "$SUMMARY"
