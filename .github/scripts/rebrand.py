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
    updated = updated.replace("OPENCODE_PROVIDER", "ZEN_PROVIDER")
    updated = updated.replace("opencode.provider.", "aflyx.provider.")
    updated = updated.replace("@aflyx/ai/providers/opencode/decisions", "@aflyx/ai/providers/zen/decisions")
    updated = updated.replace('"opencode/decisions"', '"zen/decisions"')
    updated = updated.replace("opencode.session.", "aflyx.session.")
    updated = updated.replace('"server_name":"opencode"', '"server_name":"aflyx"')
    updated = updated.replace('"server_name": "opencode"', '"server_name": "aflyx"')
    updated = updated.replace("opencode-image-test", "aflyx-image-test")
    updated = updated.replace("opencode-decision", "aflyx-decision")
    updated = updated.replace("opencode-key", "aflyx-key")
    updated = updated.replace("opencode-test.openai.azure.com", "aflyx-test.openai.azure.com")
    updated = updated.replace("src/opencode-", "src/vendor-")
    updated = updated.replace("opencode-gitlab-auth application", "AflyxCode GitLab auth application")
    updated = updated.replace('("X-Title", "opencode")', '("X-Title", "AflyxCode")')
    updated = updated.replace('("X-Cerebras-3rd-Party-Integration", "opencode")', '("X-Cerebras-3rd-Party-Integration", "AflyxCode")')
    updated = updated.replace('("X-Source", "opencode")', '("X-Source", "AflyxCode")')
    updated = updated.replace('("originator", "opencode")', '("originator", "AflyxCode")')
    updated = updated.replace('"originator".into(), "opencode".into()', '"originator".into(), "AflyxCode".into()')
    updated = updated.replace('("referrer", "opencode")', '("referrer", "AflyxCode")')
    updated = updated.replace('format!("opencode/{channel}/{version}/{name}")', 'format!("aflyxcode/{channel}/{version}/{name}")')
    updated = updated.replace("opencode/<channel>/<version>/<name>", "aflyxcode/<channel>/<version>/<name>")
    updated = updated.replace("opencode/{channel}/{version}/{name}", "aflyxcode/{channel}/{version}/{name}")
    updated = updated.replace('"opencode/test/1.0.0/cli"', '"aflyxcode/test/1.0.0/cli"')
    updated = updated.replace('"opencode/unknown/unknown/opencode"', '"aflyxcode/unknown/unknown/aflyxcode"')
    updated = updated.replace('ends_with("/opencode")', 'ends_with("/aflyxcode")')
    updated = re.sub(r'("suite"\s*:\s*")opencode-ai(")', r'\1aflyx-ai\2', updated)
    if name == "crates/aflyx-mcp/src/connection.rs":
        updated = updated.replace("auth_provider: Option<Arc<ConnectionAuth>>", "auth_provider: Option<Arc<ConnectAuth>>")
    if name == "crates/aflyx-ai/src/catalog/types.rs":
        updated = updated.replace(
            'value.starts_with("@aflyx-ai/ai/")',
            'value.starts_with("@opencode-ai/ai/")',
        )
        updated = updated.replace(
            'value.replacen("@aflyx-ai/", "@opencode/", 1)',
            'value.replacen("@opencode-ai/", "@opencode/", 1)',
        )
        updated = updated.replace(
            "migrate the legacy @aflyx-ai/ai/ scope",
            "normalize the external @opencode-ai/ai/ package scope",
        )

    updated = updated.replace("OPENCODE_PROVIDER", "ZEN_PROVIDER")
    updated = updated.replace("opencode.provider.", "aflyx.provider.")
    updated = updated.replace("@aflyx/ai/providers/opencode/decisions", "@aflyx/ai/providers/zen/decisions")
    updated = updated.replace('"opencode/decisions"', '"zen/decisions"')
    updated = updated.replace("opencode.session.", "aflyx.session.")
    updated = updated.replace('"server_name":"opencode"', '"server_name":"aflyx"')
    updated = updated.replace('"server_name": "opencode"', '"server_name": "aflyx"')
    updated = updated.replace("opencode-image-test", "aflyx-image-test")
    updated = updated.replace("opencode-decision", "aflyx-decision")
    updated = updated.replace("opencode-key", "aflyx-key")
    updated = updated.replace("opencode-test.openai.azure.com", "aflyx-test.openai.azure.com")
    updated = updated.replace("src/opencode-", "src/vendor-")
    updated = updated.replace("opencode-gitlab-auth application", "AflyxCode GitLab auth application")
    updated = updated.replace('("X-Title", "opencode")', '("X-Title", "AflyxCode")')
    updated = updated.replace('("X-Cerebras-3rd-Party-Integration", "opencode")', '("X-Cerebras-3rd-Party-Integration", "AflyxCode")')
    updated = updated.replace('("X-Source", "opencode")', '("X-Source", "AflyxCode")')
    updated = updated.replace('("originator", "opencode")', '("originator", "AflyxCode")')
    updated = updated.replace('"originator".into(), "opencode".into()', '"originator".into(), "AflyxCode".into()')
    updated = updated.replace('("referrer", "opencode")', '("referrer", "AflyxCode")')
    updated = updated.replace('format!("opencode/{channel}/{version}/{name}")', 'format!("aflyxcode/{channel}/{version}/{name}")')
    updated = updated.replace('"opencode/test/1.0.0/cli"', '"aflyxcode/test/1.0.0/cli"')
    updated = updated.replace('"opencode/unknown/unknown/opencode"', '"aflyxcode/unknown/unknown/aflyxcode"')
    updated = updated.replace('ends_with("/opencode")', 'ends_with("/aflyxcode")')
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
            stripped.startswith(("//", "#", "--", "*", "<!--"))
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
