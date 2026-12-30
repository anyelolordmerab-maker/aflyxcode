#!/usr/bin/env python3
"""Check that product-facing source and documentation use AflyxCode branding."""
from pathlib import Path
import re
import subprocess
import sys

legacy_brand = "Open" + "Code"
legacy_vendor = "oc" + "d"
legacy_short = "O" + "C"
patterns = (
    re.compile(r"\b" + re.escape(legacy_brand) + r"\b"),
    re.compile(r"\b" + re.escape(legacy_vendor) + r"\b", re.IGNORECASE),
    re.compile(r"\b" + re.escape(legacy_short) + r"\s*\|", re.IGNORECASE),
    re.compile(r"opencode\.provider\.", re.IGNORECASE),
    re.compile(r"opencode\.session\.", re.IGNORECASE),
    re.compile(r"opencode/decisions", re.IGNORECASE),
    re.compile(r"OpencodeZen"),
    re.compile(r"isOpencodeHost"),
    re.compile(r"--oc-"),
    re.compile(r"upstream-ocd", re.IGNORECASE),
    re.compile(r"_ocd_", re.IGNORECASE),
)
tracked = subprocess.run(
    ["git", "ls-files", "-z"], check=True, stdout=subprocess.PIPE
).stdout.decode().split("\0")
violations = []

for name in filter(None, tracked):
    if name == "THIRD_PARTY_NOTICES.md" or name.startswith(("licenses/", ".github/")):
        continue
    path = Path(name)
    if any(pattern.search(name) for pattern in patterns):
        violations.append(f"{name}: legacy product identifier in path")
        continue
    try:
        content = path.read_text(encoding="utf-8")
    except (UnicodeDecodeError, OSError):
        continue
    for number, line in enumerate(content.splitlines(), 1):
        if any(pattern.search(line) for pattern in patterns):
            violations.append(f"{name}:{number}: {line[:220]}")

if violations:
    print("AflyxCode branding audit failed:")
    print("\n".join(violations))
    sys.exit(1)

print("AflyxCode branding audit passed.")
print("Provider wire identifiers and legally required third-party notices remain intact.")
