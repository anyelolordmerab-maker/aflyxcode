#!/usr/bin/env bash
# Preflight rápido de AflyxCode: checks estáticos + cargo check de TODO lo que
# compila/ejecuta verify.yml, agregando todos los errores en una sola pasada.
set -uo pipefail

out_dir="${RUNNER_TEMP:-/tmp}/aflyx-preflight"
mkdir -p "$out_dir"
summary="$out_dir/summary.md"
details="$out_dir/details.txt"
: > "$summary"
: > "$details"
fail=0

record() { # nombre estado
  if [ "$2" = "ok" ]; then
    echo "- $1: ok" >> "$summary"
  else
    echo "- $1: FALLO" >> "$summary"
    fail=1
  fi
}

static_checks() {
  python3 - <<'PY' 2>&1 | tee -a "$details"
import pathlib, re, sys
root = pathlib.Path('.')
forbidden = ('_ocd_', 'router_with_features', 'serve_with_features')
binary = {'.png','.jpg','.jpeg','.gif','.ico','.woff','.woff2','.ttf','.zip','.gz','.wasm'}
errors = []
for p in sorted(root.rglob('*')):
    if not p.is_file():
        continue
    if set(p.parts) & {'.git', 'target', 'upstream-ocd', '.github', '.team'}:
        continue
    if p.suffix in binary or p.name in {'Cargo.lock'}:
        continue
    try:
        text = p.read_text(encoding='utf-8', errors='ignore')
    except OSError:
        continue
    for pat in forbidden:
        for m in re.finditer(re.escape(pat), text):
            line = text.count('\n', 0, m.start()) + 1
            errors.append(f'{p}:{line}: patrón prohibido `{pat}`')
if errors:
    print('\n'.join(errors))
    sys.exit(1)
print('sin patrones prohibidos (_ocd_, router_with_features, serve_with_features)')
PY
  record "static-checks" "${PIPESTATUS[0]:-1}"
}

lockfile_check() {
  cargo metadata --locked --no-deps --format-version 1 >/dev/null 2>>"$details"
  local rc=$?
  if [ $rc -ne 0 ]; then echo "Cargo.lock desactualizado o inválido (cargo metadata --locked)" >> "$details"; fi
  record "lockfile" "$rc"
}

check_cargo() { # nombre, args...
  local name="$1"; shift
  echo "===== $name: cargo $* =====" >> "$details"
  local json="$out_dir/$name.jsonl"
  local err="$out_dir/$name.stderr"
  cargo "$@" --locked --keep-going --message-format=json >"$json" 2>"$err"
  local rc=$?
  python3 - "$name" "$json" "$err" "$rc" <<'PY' 2>&1 | tee -a "$details"
import json, sys
name, json_path, err_path, rc = sys.argv[1], sys.argv[2], sys.argv[3], int(sys.argv[4])
errors = []
for raw in open(json_path, encoding='utf-8', errors='ignore'):
    raw = raw.strip()
    if not raw.startswith('{'):
        continue
    try:
        m = json.loads(raw)
    except Exception:
        continue
    if m.get('reason') != 'compiler-message':
        continue
    msg = m.get('message') or {}
    if msg.get('level') != 'error':
        continue
    rendered = (msg.get('rendered') or msg.get('message') or '').strip()
    if not rendered or rendered.startswith('aborting due to'):
        continue
    errors.append(rendered)
if rc != 0:
    if not errors:
        err = open(err_path, encoding='utf-8', errors='ignore').read().strip()
        errors.append(err[-4000:] if err else f'cargo salió con {rc} sin mensaje de error')
    print(f'{name}: {len(errors)} error(es)')
    print('\n---\n'.join(errors))
    sys.exit(1)
print(f'{name}: ok')
PY
  record "$name" "${PIPESTATUS[0]:-1}"
}

echo "== static-checks =="
static_checks
echo "== lockfile =="
lockfile_check
check_cargo workspace-libs-bins check --workspace --lib --bins
check_cargo domain-tests check --tests -p aflyx-orchestration -p aflyx-server -p aflyx-tui
check_cargo backend-workflows check -p aflyx-backend --test workflows
check_cargo cli-orchestration-golden check -p aflyx-cli --test orchestration --test golden

echo
echo "== resumen preflight =="
cat "$summary"
cat "$summary" >> "${GITHUB_STEP_SUMMARY:-/dev/null}"
if [ -s "$details" ]; then
  { echo; echo '## Detalle'; echo '```'; cat "$details"; echo '```'; } >> "${GITHUB_STEP_SUMMARY:-/dev/null}"
fi
if [ "$fail" -ne 0 ]; then
  echo "PREFLIGHT: HAY ERRORES (ver detalle arriba)"
  exit 1
fi
echo "PREFLIGHT: OK"
