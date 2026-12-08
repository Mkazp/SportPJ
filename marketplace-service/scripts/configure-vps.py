"""Prepare Marketplace settings; never regenerate existing database credentials."""
import argparse
import os
from pathlib import Path
import re
import secrets
import shlex
import shutil
import tempfile
from datetime import datetime, timezone
from urllib.parse import urlsplit

ROOT = Path(__file__).resolve().parent.parent


def read_env(path):
    result = {}
    for line in path.read_text(encoding="utf-8-sig").splitlines():
        line = line.strip()
        if not line or line.startswith("#"):
            continue
        if "=" not in line or line.endswith("\\"):
            raise ValueError(f"Invalid dotenv syntax in {path.name}; remove trailing backslashes")
        key, value = line.split("=", 1)
        if not re.fullmatch(r"[A-Z_][A-Z_0-9]*", key) or key in result:
            raise ValueError(f"Invalid or duplicate key in {path.name}")
        if value.startswith(("'", '"')):
            parts = shlex.split(value, comments=True)
            if len(parts) != 1:
                raise ValueError(f"Invalid quoted value for {key}")
            value = parts[0]
        else:
            value = value.split(" #", 1)[0].strip()
        result[key] = value
    return result


def write_atomic(path, text):
    path.parent.mkdir(parents=True, exist_ok=True)
    fd, temporary = tempfile.mkstemp(prefix=".settings-", dir=path.parent)
    try:
        os.chmod(temporary, 0o600)
        with os.fdopen(fd, "w", encoding="utf-8", newline="\n") as stream:
            stream.write(text)
        os.replace(temporary, path)
    finally:
        if os.path.exists(temporary):
            os.unlink(temporary)


def strong(value):
    return len(value or "") >= 32 and not value.startswith("replace-")


def configure(accounts_env, market_env, public_url, network, cors=None):
    accounts_env = Path(accounts_env).resolve(strict=True)
    market_env = Path(market_env).resolve()
    if accounts_env == market_env:
        raise ValueError("Accounts and Marketplace .env must be different files")
    url = urlsplit(public_url)
    if url.scheme != "https" or not url.hostname or url.username or url.password or url.query or url.fragment or url.path not in ("", "/"):
        raise ValueError("PUBLIC_BASE_URL must be an HTTPS origin without path/query")
    if not re.fullmatch(r"[A-Za-z0-9_.-]+", network):
        raise ValueError("Invalid Docker network name")
    accounts = read_env(accounts_env)
    bot = accounts.get("TELEGRAM_BOT_TOKEN", "")
    if not re.fullmatch(r"[0-9]+:[A-Za-z0-9_-]+", bot):
        raise ValueError("Accounts .env must contain the actual bot token")
    existing = market_env.exists()
    values = read_env(market_env) if existing else {}
    if existing:
        for key in ("MARKETPLACE_DB_PASSWORD", "PLAYBACK_SECRET", "TELEGRAM_WEBHOOK_SECRET"):
            if not strong(values.get(key, "")):
                raise ValueError(f"Existing Marketplace {key} is missing/weak; refusing to replace credentials")
    old_key = accounts.get("ACCOUNTS_SERVICE_KEY", "")
    market_key = values.get("ACCOUNTS_SERVICE_KEY", "")
    if strong(old_key) and strong(market_key) and old_key != market_key:
        raise ValueError("Existing service keys differ; reconcile them before deployment")
    shared = old_key if strong(old_key) else market_key if strong(market_key) else secrets.token_hex(32)
    values.setdefault("MARKETPLACE_DB", "smart_strength_marketplace")
    values.setdefault("MARKETPLACE_DB_USER", "marketplace_app")
    values.setdefault("MARKETPLACE_DB_PASSWORD", secrets.token_hex(32))
    values.setdefault("TELEGRAM_WEBHOOK_SECRET", secrets.token_hex(32))
    values.setdefault("PLAYBACK_SECRET", secrets.token_hex(32))
    if not re.fullmatch(r"[A-Za-z0-9_-]{32,256}", values["TELEGRAM_WEBHOOK_SECRET"]):
        raise ValueError("Invalid webhook secret characters/length")
    if not re.fullmatch(r"[A-Za-z0-9_-]+", values["MARKETPLACE_DB_PASSWORD"]):
        raise ValueError("Marketplace DB password must be URL-safe (letters/digits/_/-)")
    values.update(ACCOUNTS_URL="http://accounts-service:8081", ACCOUNTS_NETWORK=network,
                  ACCOUNTS_SERVICE_KEY=shared, TELEGRAM_BOT_TOKEN=bot, PUBLIC_BASE_URL=public_url.rstrip("/"))
    values["CORS_ALLOWED_ORIGINS"] = cors if cors is not None else values.get("CORS_ALLOWED_ORIGINS", accounts.get("CORS_ALLOWED_ORIGINS", "http://localhost:5173"))
    values.setdefault("MAX_UPLOAD_BYTES", "1073741824")
    values.setdefault("PLATFORM_FEE_BPS", "0")
    if any("\n" in v or "\r" in v for v in values.values()):
        raise ValueError("Newlines are forbidden in dotenv values")
    if existing:
        backup = market_env.with_name(market_env.name + ".backup-" + datetime.now(timezone.utc).strftime("%Y%m%dT%H%M%S%fZ"))
        shutil.copy2(market_env, backup)
        os.chmod(backup, 0o600)
    write_atomic(market_env, "# Private Marketplace settings; do not share.\n" + "".join(f"{k}={v}\n" for k, v in values.items()))
    updated = old_key != shared
    if updated:
        backup = accounts_env.with_name(accounts_env.name + ".backup-marketplace-" + datetime.now(timezone.utc).strftime("%Y%m%dT%H%M%S%fZ"))
        shutil.copy2(accounts_env, backup)
        os.chmod(backup, 0o600)
        lines = accounts_env.read_text(encoding="utf-8-sig").splitlines()
        lines = [line for line in lines if not line.startswith("ACCOUNTS_SERVICE_KEY=")]
        write_atomic(accounts_env, "\n".join(lines) + f"\nACCOUNTS_SERVICE_KEY={shared}\n")
    return updated


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--accounts-env", default="/opt/smart-strength/.env")
    parser.add_argument("--market-env", default=str(ROOT / ".env"))
    parser.add_argument("--public-url", required=True)
    parser.add_argument("--accounts-network", default="smart-strength_accounts-access")
    parser.add_argument("--cors")
    args = parser.parse_args()
    try:
        changed = configure(args.accounts_env, args.market_env, args.public_url, args.accounts_network, args.cors)
    except (ValueError, OSError) as exc:
        parser.exit(1, f"Configuration stopped: {exc}\n")
    print("Marketplace .env saved. Database passwords and JWT_SECRET in Accounts were not changed.")
    print("Accounts service key updated (backup saved)." if changed else "Existing shared service key preserved.")
    print("Recreate Accounts V2, then start Marketplace. No secrets printed.")


if __name__ == "__main__":
    main()
