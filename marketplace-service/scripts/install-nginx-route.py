"""Add the Marketplace route to the existing single HTTPS listener; validate and roll back on failure."""
import argparse
from datetime import datetime, timezone
from pathlib import Path
import re
import shutil
import subprocess

ROOT = Path(__file__).resolve().parent.parent


def install(config, snippet, nginx="nginx", systemctl="systemctl"):
    config, snippet = Path(config).resolve(strict=True), Path(snippet).resolve()
    source = ROOT / "infrastructure/nginx-marketplace.location.conf"
    original = config.read_bytes()
    text = original.decode("utf-8")
    marker = f"include {snippet};"
    if text.count(marker) > 1:
        raise ValueError("Duplicate managed includes; refusing to edit")
    if marker not in text:
        # Deliberately refuse complex configs rather than inserting into an unrelated server.
        listeners = list(re.finditer(r"(?m)^\s*listen\s+443\s+ssl[^;]*;[^\S\n]*$", text))
        if len(listeners) != 1:
            raise ValueError("Expected one 'listen 443 ssl;' line; configure the include manually inside the correct HTTPS server")
        at = listeners[0].end()
        text = text[:at] + f"\n    {marker}" + text[at:]
    backup = config.with_name(config.name + ".backup-marketplace-" + datetime.now(timezone.utc).strftime("%Y%m%dT%H%M%S%fZ"))
    shutil.copy2(config, backup)
    snippet.parent.mkdir(parents=True, exist_ok=True)
    previous_snippet = snippet.read_bytes() if snippet.exists() else None
    try:
        snippet.write_bytes(source.read_bytes())
        config.write_text(text, encoding="utf-8")
        subprocess.run([nginx, "-t"], check=True)
        subprocess.run([systemctl, "reload", "nginx"], check=True)
    except (OSError, subprocess.CalledProcessError):
        config.write_bytes(original)
        if previous_snippet is None:
            snippet.unlink(missing_ok=True)
        else:
            snippet.write_bytes(previous_snippet)
        # nginx -t/reload failure does not stop the running old configuration.
        raise
    return backup


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--config", default="/etc/nginx/conf.d/smart-strength-api.conf")
    parser.add_argument("--snippet", default="/etc/nginx/snippets/smart-strength-marketplace.conf")
    args = parser.parse_args()
    try:
        backup = install(args.config, args.snippet)
    except (ValueError, OSError, subprocess.CalledProcessError) as exc:
        parser.exit(1, f"Nginx route not installed; previous config preserved: {exc}\n")
    print(f"Route installed. Backup: {backup}")
    print("No TLS certificate paths or existing Accounts routes were replaced.")


if __name__ == "__main__":
    main()
