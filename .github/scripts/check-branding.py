#!/usr/bin/env python3
"""Reject upstream product branding in active AflyxCode source and documentation.

The third-party MIT notice is deliberately excluded: its copyright attribution
must remain intact. Provider-specific Zen/Go/Auth references are permitted only
inside the AI provider and credential adapters.
"""
from pathlib import Path
import re
import subprocess
import sys

pattern = re.compile(r"(?i)\bopencode\b|\bocd\b|(?<![A-Za-z0-9_])oc(?![A-Za-z0-9_])")
provider_paths = ("crates/aflyx-ai/src/providers/", "crates/aflyx-ai/src/credentials/")
violations = []

paths = subprocess.run(
    ["git", "ls-files", "-z"], check=True, stdout=subprocess.PIPE
).stdout.decode().split("\0")

for name in filter(None, paths):
    if name == "THIRD_PARTY_NOTICES.md":
        continue
    path = Path(name)
    if pattern.search(name):
        violations.append(f"{name}: prohibited product identifier in path")
        continue
    try:
        text = path.read_text(encoding="utf-8")
    except (UnicodeDecodeError, OSError):
        continue
    for number, line in enumerate(text.splitlines(), 1):
        if not pattern.search(line):
            continue
        provider_exception = (
            name.startswith(provider_paths)
            and "opencode" in line.lower()
            and re.search(r"(?i)\b(zen|go|auth)\b|opencode\.ai", line)
        )
        if not provider_exception:
            violations.append(f"{name}:{number}: {line[:220]}")

if violations:
    print("Brand audit failed; use AflyxCode product identity:")
    print("\n".join(violations))
    sys.exit(1)

print("Brand audit passed: active product identity is AflyxCode.")
print("Provider-specific Zen/Go/Auth integration names and required MIT attribution are preserved.")
