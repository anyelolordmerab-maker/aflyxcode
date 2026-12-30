#!/usr/bin/env python3
"""Apply the final AflyxCode product-facing rebrand without changing wire contracts."""
from pathlib import Path
import re
import subprocess

old_brand = "Open" + "Code"
old_vendor = "oc" + "d"
old_short = "O" + "C"

tracked = subprocess.run(
    ["git", "ls-files", "-z"], check=True, stdout=subprocess.PIPE
).stdout.decode().split("\0")

for name in filter(None, tracked):
    if name == "THIRD_PARTY_NOTICES.md" or name.startswith("licenses/") or name.startswith(".github/"):
        continue
    path = Path(name)
    try:
        original = path.read_text(encoding="utf-8")
    except (UnicodeDecodeError, OSError):
        continue

    updated = original
    updated = updated.replace(old_brand + " Zen", "Zen")
    updated = updated.replace(old_brand + " Go", "Go")
    updated = updated.replace(old_brand + " Auth", "Auth")
    updated = updated.replace(old_brand + " Console", "AflyxCode workspace")
    updated = updated.replace("<code>opencode</code>", "<code>Zen</code>")
    updated = updated.replace("<code>opencode-go</code>", "<code>Go</code>")
    updated = updated.replace(old_brand, "AflyxCode")
    updated = re.sub(r"\b" + re.escape(old_short) + r"\s*\|", "AflyxCode |", updated)
    updated = updated.replace("--oc-", "--aflyx-")
    updated = updated.replace("OpencodeZen", "ZenProvider")
    updated = updated.replace("isOpencodeHost", "isProviderHost")
    updated = updated.replace("upstream-" + old_vendor, "vendor-source")
    updated = updated.replace("_" + old_vendor + "_", "_aflyx_")

    # Lowercase product references in prose/comments are branding too. Keep
    # externally defined provider IDs, URLs, headers and auth-discovery paths.
    protected = (
        "opencode.ai", "models.opencode.ai", "opencode-go", "opencode/",
        "opencode.provider.", "opencode-cli", "OPENCODE_", "x-opencode-",
        "@opencode", "/.well-known/opencode", "opencode#",
    )
    lines = updated.splitlines(keepends=True)
    for index, line in enumerate(lines):
        stripped = line.lstrip()
        prose = (
            stripped.startswith(("//", "#", "*", "<!--"))
            or name.endswith((".md", ".html"))
        )
        if not prose or "opencode" not in line.lower():
            continue
        saved = {}
        for n, token in enumerate(protected):
            if token.lower() in line.lower():
                marker = f"__AFLYX_PROVIDER_TOKEN_{n}__"
                pattern = re.compile(re.escape(token), re.IGNORECASE)
                line, count = pattern.subn(marker, line)
                if count:
                    saved[marker] = token
        line = re.sub(r"(?i)\bopencode\b", "AflyxCode", line)
        for marker, token in saved.items():
            line = line.replace(marker, token)
        lines[index] = line
    updated = "".join(lines)

    if updated != original:
        path.write_text(updated, encoding="utf-8", newline="")

# Preserve the complete license texts and copyright holders; only neutralize
# their filenames so they are not product branding paths.
renames = {
    "licenses/opencode-MIT.txt": "licenses/third-party-provider-MIT.txt",
    "licenses/sphinxid-ocd-MIT.txt": "licenses/third-party-runtime-MIT.txt",
}
for source, destination in renames.items():
    src, dst = Path(source), Path(destination)
    if src.exists() and not dst.exists():
        src.rename(dst)
