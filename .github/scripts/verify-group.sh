#!/usr/bin/env bash
# Cada suite compila y se ejecuta en el mismo target directory.
# Continúa después de un fallo para informar del resto del grupo.
set -uo pipefail
group="${1:-}"
failed=0
summary="${GITHUB_STEP_SUMMARY:-/dev/null}"
started_all=$SECONDS

run_step() {
  local label="$1"; shift
  local started=$SECONDS rc
  echo "::group::${label}"
  echo "+ $*"
  timeout --signal=TERM --kill-after=5s 300s "$@"
  rc=$?
  echo "::endgroup::"
  local elapsed=$((SECONDS - started))
  if [ "$rc" -eq 0 ]; then
    echo "PASS: ${label} (${elapsed}s)"
    echo "- PASS — ${label} (${elapsed}s)" >> "$summary"
  else
    echo "::error::${label} terminó con código ${rc} (${elapsed}s)"
    echo "- FAIL — ${label}: código ${rc} (${elapsed}s)" >> "$summary"
    failed=1
  fi
}

case "$group" in
  core)
    run_step rustfmt cargo fmt --all --check
    run_step orchestration cargo test --locked --no-fail-fast -p aflyx-orchestration --lib
    run_step sandbox cargo test --locked --no-fail-fast -p aflyx-sandbox --lib
    run_step core-project-context cargo test --locked --no-fail-fast -p aflyx-core --lib project_context
    run_step review cargo test --locked --no-fail-fast -p aflyx-review
    ;;
  runtime)
    run_step lsp cargo test --locked --no-fail-fast -p aflyx-lsp --lib --test lsp_flow
    run_step mcp-stdio cargo test --locked --no-fail-fast -p aflyx-mcp --lib --test stdio
    run_step server-http-stream cargo test --locked --no-fail-fast -p aflyx-server --test stream --test orchestration --test lsp
    run_step backend cargo test --locked --no-fail-fast -p aflyx-backend --test client_mcp --test credential_events --test v2_2_5 --test workflows
    ;;
  interfaces)
    run_step cli cargo test --locked --no-fail-fast -p aflyx-cli --test security --test lsp --test golden --test review --test orchestration
    run_step tui-home cargo test --locked --no-fail-fast -p aflyx-tui --lib home_
    run_step tui-orchestration cargo test --locked --no-fail-fast -p aflyx-tui --lib orchestration_tests
    run_step tui-workflow-canvas cargo test --locked --no-fail-fast -p aflyx-tui --lib workflow_canvas
    run_step tui-policy-editor cargo test --locked --no-fail-fast -p aflyx-tui --lib policy_editor
    ;;
  binaries)
    run_step workspace-binaries cargo build --locked --workspace --bins
    ;;
  *)
    echo "::error::Grupo desconocido: ${group}"
    exit 2
    ;;
esac

elapsed=$((SECONDS - started_all))
if [ "$failed" -ne 0 ]; then
  echo "::error::El grupo ${group} terminó con errores (${elapsed}s)."
  exit 1
fi
echo "Grupo ${group}: todas las comprobaciones pasaron (${elapsed}s)."
