#!/usr/bin/env bash
# Assert the workspace exposes one vendor-backed product target and no root legacy package.
set -euo pipefail
test ! -d crates/aflyx
# Historical code may live in archive/legacy, but must stay outside active build paths.
test -f archive/legacy/scripts/opencode-free-smoke.sh
cargo metadata --locked --no-deps --format-version 1 > "${RUNNER_TEMP:-/tmp}/aflyx-cargo-metadata.json"
python3 - "${RUNNER_TEMP:-/tmp}/aflyx-cargo-metadata.json" <<'PY'
import json, sys
data = json.load(open(sys.argv[1], encoding="utf-8"))
packages = data["packages"]
assert not any(p["name"] == "aflyx" for p in packages), "legacy root package remains in Cargo workspace"
vendor = [p for p in packages if p["name"] == "aflyx-cli"]
assert len(vendor) == 1, f"expected one aflyx-cli package, found {len(vendor)}"
assert vendor[0]["version"] == "1.0.0", f"expected AflyxCode product version 1.0.0, found {vendor[0]['version']}"
vendor_base = data.get("metadata", {}).get("aflyx", {}).get("vendor-base-version")
assert vendor_base == "2.4.6", f"expected preserved vendor base 2.4.6, found {vendor_base}"
bins = [t["name"] for t in vendor[0]["targets"] if "bin" in t["kind"]]
assert bins == ["aflyx"], f"expected only product binary aflyx, found {bins}"
print("single product target verified: aflyx-cli -> aflyx")
PY
legacy_daemon="aflyx""d"
legacy_dispatcher="aflyx""_main"
legacy_selector="use_local""_cli"
legacy_tui="AFLYX_LEGACY""_TUI"
if git grep -n -E "$legacy_daemon|$legacy_dispatcher|$legacy_selector|$legacy_tui" -- Cargo.toml .github/workflows scripts platform/android/termux README.md docs/TERMUX-INSTALL.md integrations cloudflare; then
  echo "legacy execution reference remains in an active product path" >&2
  exit 1
fi
echo "no active legacy executable/dispatcher references"
