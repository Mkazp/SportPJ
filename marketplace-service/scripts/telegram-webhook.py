"""Inspect webhook; install only when no other endpoint exists and operator explicitly requests it."""
import argparse
from pathlib import Path
import json
import runpy
import urllib.request
import urllib.error

ROOT = Path(__file__).resolve().parent.parent
read_env = runpy.run_path(str(ROOT / "scripts/configure-vps.py"))["read_env"]


def call(token, method, data=None):
    request = urllib.request.Request(
        f"https://api.telegram.org/bot{token}/{method}",
        data=json.dumps(data or {}).encode(), headers={"Content-Type": "application/json"}, method="POST")
    try:
        with urllib.request.urlopen(request, timeout=15) as response:
            value = json.load(response)
    except (urllib.error.URLError, OSError, ValueError):
        raise ValueError(f"Telegram {method} failed; check connectivity and bot token (credential hidden)") from None
    if not value.get("ok"):
        raise ValueError(f"Telegram {method} rejected the request (credential hidden)")
    return value["result"]


def install(values, current_url):
    target = values["PUBLIC_BASE_URL"].rstrip("/") + "/api/v1/marketplace/telegram/webhook"
    if not target.startswith("https://"):
        raise ValueError("HTTPS public URL required")
    if current_url and current_url != target:
        raise ValueError("Another webhook is already configured. Keep it and coordinate forwarding with the bot developer; nothing was changed")
    return call(values["TELEGRAM_BOT_TOKEN"], "setWebhook", {
        "url": target, "secret_token": values["TELEGRAM_WEBHOOK_SECRET"],
        "allowed_updates": ["message", "pre_checkout_query"], "drop_pending_updates": False})


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--env", default=str(ROOT / ".env"))
    parser.add_argument("--install-if-empty", action="store_true", help="Use only after coordinating any getUpdates/polling handler of this bot")
    args = parser.parse_args()
    try:
        values = read_env(Path(args.env))
        info = call(values["TELEGRAM_BOT_TOKEN"], "getWebhookInfo")
        print("Current webhook:", info.get("url") or "not configured (polling may still be in use)")
        print("Pending updates:", info.get("pending_update_count", 0))
        if args.install_if_empty:
            install(values, info.get("url", ""))
            print("Marketplace webhook installed. Pending updates were not dropped.")
        else:
            print("Read-only check. No webhook changes made.")
    except (ValueError, KeyError, OSError) as exc:
        parser.exit(1, f"Stopped: {exc}\n")


if __name__ == "__main__":
    main()
