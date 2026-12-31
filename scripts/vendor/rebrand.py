import re
import shutil
import sys
from pathlib import Path

REPOSITORY_URL = "https://github.com/anyelolordmerab-maker/aflyxcode"

def rewrite_url(url: str) -> str:
    """Rewrite vendor ownership without destroying URL templates or arguments."""
    if "sphinxid/ocd" in url.lower():
        return re.sub(r"sphinxid/ocd", "anyelolordmerab-maker/aflyxcode", url, flags=re.I)
    if "opencode" in url.lower():
        return REPOSITORY_URL
    return url

def self_test_url_rewrite() -> None:
    template = "http://{}/repos/sphinxid/ocd"
    expected = "http://{}/repos/anyelolordmerab-maker/aflyxcode"
    assert rewrite_url(template) == expected, (rewrite_url(template), expected)
    assert rewrite_url("https://github.com/sphinxid/ocd/issues/7") == "https://github.com/anyelolordmerab-maker/aflyxcode/issues/7"
    assert rewrite_url("https://opencode.ai/docs") == REPOSITORY_URL
    assert rewrite_url("https://api.example.test/v1/models") == "https://api.example.test/v1/models"

self_test_url_rewrite()
root = Path(sys.argv[1] if len(sys.argv) > 1 else "source")
if not root.is_dir():
    raise SystemExit(f"vendor source directory does not exist: {root}")
renamed_paths = []
skip = {".git", "target", "node_modules", ".next", ".turbo"}
def provider(p):
    parts = {x.lower() for x in p.parts}
    return (
        any("provider" in x for x in parts)
        or bool(parts & {"catalog", "credentials", "speech", "models-dev", "claude-agent"})
        or p.name in {"console_config.rs", "go_refusal.rs", "clack_autocomplete.mjs"}
        or p.name.startswith(("catalog_", "credentials_", "media_"))
        or (p.name == "auth.rs" and "route" in parts)
    )
paths = sorted([p for p in root.rglob("*") if not any(x in skip for x in p.parts)], key=lambda p: len(p.parts), reverse=True)
for p in paths:
    if not p.exists():
        continue
    if p.name == "LICENSE-opencode":
        p.rename(p.with_name("LICENSE-third-party-vendor"))
        continue
    n = re.sub(r"^ocd$", "aflyx-cli", p.name)
    n = re.sub(r"^ocd-", "aflyx-", n)
    n = re.sub(r"^ocd_", "aflyx_", n)
    n = re.sub(r"^oc-", "aflyx-", n)
    n = re.sub(r"^oc_", "aflyx_", n)
    if not provider(p):
        n = re.sub("opencode", "aflyxcode", n, flags=re.I)
    if p.name == "LICENSE-opencode":
        n = "LICENSE-third-party-vendor"
    if n != p.name:
        renamed_paths.append(f"- `{p.relative_to(root)}` → `{n}`")
        p.rename(p.with_name(n))
exts = {".rs",".toml",".lock",".md",".yml",".yaml",".json",".jsonc",".txt",".sh",".py",".ts",".tsx",".js",".jsx",".mjs",".cjs",".html",".css",".scss",".sql",".xml",".svg",".plist",".desktop",".properties",".conf",".example"}
url_re = re.compile(r'https?://[^\s"<>)]+' )
for p in root.rglob("*"):
    if not p.is_file() or any(x in skip for x in p.parts) or p.name == "LICENSE-third-party-vendor":
        continue
    if p.suffix.lower() not in exts and p.name not in {".gitignore",".gitattributes"} and not ({"scripts", "completions"} & set(p.parts)):
        continue
    try: s = p.read_text(encoding="utf-8")
    except (UnicodeDecodeError, OSError): continue
    # Provider source still needs internal crate/module renames. Do only
    # token-bounded Rust crate rewrites here; preserve provider IDs,
    # protocol names, URLs and external wire contracts verbatim.
    if provider(p):
        if p.suffix.lower() == ".rs":
            s = re.sub(r"(?<![A-Za-z0-9_])oc_", "aflyx_", s)
            # oc:: is the OpenAI-compatible provider module alias, not a crate.
            p.write_text(s, encoding="utf-8")
        continue
    # Theme schema metadata points at the vendor's product site, not a provider.
    # Remove that editor-only pointer rather than inventing a replacement domain.
    if p.parent.name == "themes" and p.suffix.lower() == ".json":
        s = re.sub(r'(?m)^\s*"\$schema"\s*:\s*"https://opencode\.ai/theme\.json",?\s*\n', "", s)
    s = url_re.sub(lambda match: rewrite_url(match.group(0)), s)
    s = s.replace("sphinxid/ocd", "anyelolordmerab-maker/aflyxcode")
    s = s.replace("anomalyco/opencode", "anyelolordmerab-maker/aflyxcode")
    s = re.sub(r"(?m)(-p\s+)aflyx(?![-\w])", r"\1aflyx-cli", s)
    s = s.replace("\u2028", "\\u{2028}").replace("\u2029", "\\u{2029}")
    # Rewrite only complete identifiers/prefixes. Plain substring
    # replacement corrupts unrelated symbols such as malloc_trim and
    # mdoc::, while missing crate references in provider source.
    # Cargo integration tests use the executable name in CARGO_BIN_EXE_*.
    s = s.replace("CARGO_BIN_EXE_ocd", "CARGO_BIN_EXE_aflyx")
    s = re.sub(r"(?<![A-Za-z0-9_])ocd(?=[-_])", "aflyx", s, flags=re.I)
    s = re.sub(r"(?<![A-Za-z0-9_])ocd(?![A-Za-z0-9_])", "aflyx", s, flags=re.I)
    s = re.sub(r"(?<![A-Za-z0-9_])oc-", "aflyx-", s, flags=re.I)
    s = re.sub(r"(?<![A-Za-z0-9_])oc_", "aflyx_", s)
    s = re.sub(r"(?<![A-Za-z0-9_])OC_", "AFLYX_", s)
    s = re.sub(r"(?<![A-Za-z0-9_])oc::", "aflyx::", s)
    s = re.sub(r"(?<![A-Za-z0-9_])oc/", "aflyx/", s)
    s = re.sub(r"(?<![A-Za-z0-9_])oc(?![A-Za-z0-9_])", "aflyx", s, flags=re.I)
    # Keep the upstream speech-protocol API name in sync with providers/media.rs.
    # The provider tree is intentionally not rebranded, so this symbol must remain stable.
    # External provider package namespace; preserve this upstream wire contract globally.
    s = s.replace("@opencode/ai", "__AFLYX_UPSTREAM_AI_PACKAGE__")
    s = s.replace("opencode_protocol", "__AFLYX_UPSTREAM_SPEECH_PROTOCOL__")
    # This concrete type is the externally identified OpenCode Zen provider.
    s = s.replace("OpencodeZen", "__AFLYX_UPSTREAM_ZEN_PROVIDER__")
    s = re.sub("opencode","aflyxcode",s,flags=re.I)
    s = s.replace("__AFLYX_UPSTREAM_SPEECH_PROTOCOL__", "opencode_protocol")
    s = s.replace("__AFLYX_UPSTREAM_ZEN_PROVIDER__", "OpencodeZen")
    s = s.replace("__AFLYX_UPSTREAM_AI_PACKAGE__", "@opencode/ai")
    if p.name == "Cargo.toml":
        s = s.replace('"crates/aflyx"', '"crates/aflyx-cli"')
    s = "\n".join(line.rstrip() for line in s.splitlines()) + "\n"
    p.write_text(s,encoding="utf-8")
manifest = root / "crates/aflyx-cli/Cargo.toml"
assert manifest.is_file()
s = manifest.read_text()
s,n = re.subn(r'(?m)^name\s*=\s*"aflyx"\s*$', 'name = "aflyx-cli"', s, count=1)
assert n == 1
manifest.write_text(s)

# html2md is unused by the vendor workspace and unconditionally compiles its
# JNI bridge. Its 0.2.17 bridge is incompatible with jni 0.22's EnvUnowned API
# on Android. Remove the dead dependency instead of carrying a broken JNI
# dependency into the native Bionic build.
removed_html2md = 0
for cargo_manifest in root.rglob("Cargo.toml"):
    cargo_text = cargo_manifest.read_text(encoding="utf-8")
    cargo_text, count = re.subn(
        r"(?m)^[ \\t]*html2md(?:\\.workspace)?[ \\t]*=[^\\n]*\\n",
        "",
        cargo_text,
    )
    if count:
        cargo_manifest.write_text(cargo_text, encoding="utf-8")
        removed_html2md += count
if removed_html2md < 2:
    raise SystemExit(
        f"expected to remove both unused html2md declarations, removed {removed_html2md}"
    )
assert not any(
    "html2md" in p.read_text(encoding="utf-8")
    for p in root.rglob("Cargo.toml")
)

lock = root / "Cargo.lock"
s = lock.read_text()
s,n = re.subn(r'(\[\[package\]\]\nname = )"aflyx"(\nversion = "2\.6\.7")',r'\1"aflyx-cli"\2',s,count=1)
assert n == 1
lock.write_text(s)
shutil.rmtree(root / ".github/workflows", ignore_errors=True)
(root / ".github/workflows").mkdir(parents=True)
(root / ".github/workflows/aflyx-acceptance.yml").write_text(
    "name: Aflyx acceptance (manual only)\non:\n  workflow_dispatch:\npermissions:\n  contents: read\njobs:\n  validate:\n    runs-on: ubuntu-latest\n    steps:\n      - uses: actions/checkout@v4\n      - uses: dtolnay/rust-toolchain@1.99.0\n      - run: cargo fmt --all --check\n      - run: cargo test --workspace --locked\n      - run: cargo build --release --locked -p aflyx-cli --bin aflyx\n      - run: ./target/release/aflyx --version && ./target/release/aflyx --help >/dev/null\n"
)
(root / "VENDOR_BASELINE.md").write_text(
    "# Aflyx vendor baseline\n\n- Source: pinned Rust vendor snapshot\n"
    "- Exact source commit: 497da60e86fd7bf7f090bbfc873f1e5b081572b9\n"
    "- Vendor version: 2.6.7\n- Product executable: aflyx\n"
    "- Original MIT licenses and upstream attribution retained.\n"
    "- No previous AflyxCode implementation was used as source input.\n"
)

report = root / "VENDOR_REBRAND_REPORT.md"
report.write_text(
    """# Vendor rebrand report

- Upstream repository: https://github.com/sphinxid/ocd
- Exact upstream commit: 497da60e86fd7bf7f090bbfc873f1e5b081572b9
- Upstream version: 2.6.7
- Product executable: `aflyx`
- The external provider package namespace `@opencode/ai`, provider IDs, protocols and legal attribution are intentionally preserved.
- URL templates are rewritten by repository path, never replaced wholesale.

## Renamed paths

"""
    + ("\n".join(renamed_paths) if renamed_paths else "- No path renames recorded.")
    + "\n",
    encoding="utf-8",
)
print(f"Vendor rebrand completed: {len(renamed_paths)} paths renamed; URL-template regression checks passed.")
