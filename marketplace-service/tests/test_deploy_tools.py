import importlib.util
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch

ROOT = Path(__file__).resolve().parent.parent


def load(name):
    spec = importlib.util.spec_from_file_location(name, ROOT / "scripts" / (name.replace("_", "-") + ".py"))
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


env_tool = load("configure_vps")
nginx_tool = load("install_nginx_route")
webhook_tool = load("telegram_webhook")


class DeploymentTests(unittest.TestCase):
    def test_existing_webhook_is_not_replaced(self):
        values={"PUBLIC_BASE_URL":"https://192.0.2.1","TELEGRAM_BOT_TOKEN":"123:test_fixture","TELEGRAM_WEBHOOK_SECRET":"w"*32}
        with patch.object(webhook_tool,"call") as call:
            with self.assertRaises(ValueError):
                webhook_tool.install(values,"https://other.example/handler")
        call.assert_not_called()

    def test_webhook_install_preserves_pending_updates(self):
        values={"PUBLIC_BASE_URL":"https://192.0.2.1","TELEGRAM_BOT_TOKEN":"123:test_fixture","TELEGRAM_WEBHOOK_SECRET":"w"*32}
        with patch.object(webhook_tool,"call",return_value=True) as call:
            self.assertTrue(webhook_tool.install(values,""))
        self.assertFalse(call.call_args.args[2]["drop_pending_updates"])
        self.assertEqual(call.call_args.args[2]["secret_token"],values["TELEGRAM_WEBHOOK_SECRET"])

    def test_credentials_preserved_and_configuration_idempotent(self):
        with tempfile.TemporaryDirectory() as directory:
            old, new = Path(directory) / "accounts.env", Path(directory) / "market.env"
            before = "POSTGRES_PASSWORD=existing_database_password\nJWT_SECRET=existing_jwt_value_do_not_replace\nTELEGRAM_BOT_TOKEN=12345:test_fixture_only\n"
            old.write_text(before)
            self.assertTrue(env_tool.configure(old, new, "https://192.0.2.1", "accounts-access"))
            self.assertTrue(old.read_text().startswith(before))
            first = env_tool.read_env(new)
            self.assertNotIn("JWT_SECRET", first)
            self.assertNotIn("POSTGRES_PASSWORD", first)
            self.assertEqual(len(first["PLAYBACK_SECRET"]), 64)
            self.assertEqual(first["ACCOUNTS_SERVICE_KEY"], env_tool.read_env(old)["ACCOUNTS_SERVICE_KEY"])
            self.assertFalse(env_tool.configure(old, new, "https://192.0.2.1", "accounts-access"))
            for key in ("MARKETPLACE_DB_PASSWORD", "PLAYBACK_SECRET", "TELEGRAM_WEBHOOK_SECRET", "ACCOUNTS_SERVICE_KEY"):
                self.assertEqual(first[key], env_tool.read_env(new)[key])

    def test_conflicting_keys_refused_without_modifying_env(self):
        with tempfile.TemporaryDirectory() as directory:
            old, new = Path(directory) / "accounts.env", Path(directory) / "market.env"
            old.write_text("TELEGRAM_BOT_TOKEN=12345:test_fixture_only\nACCOUNTS_SERVICE_KEY=" + "a" * 32 + "\n")
            new.write_text("MARKETPLACE_DB_PASSWORD=" + "p" * 32 + "\nPLAYBACK_SECRET=" + "q" * 32 + "\nTELEGRAM_WEBHOOK_SECRET=" + "w" * 32 + "\nACCOUNTS_SERVICE_KEY=" + "b" * 32 + "\n")
            before = new.read_bytes()
            with self.assertRaises(ValueError):
                env_tool.configure(old, new, "https://192.0.2.1", "accounts-access")
            self.assertEqual(before, new.read_bytes())

    def test_escaped_dotenv_and_plain_http_refused(self):
        with tempfile.TemporaryDirectory() as directory:
            p = Path(directory) / "test.env"
            p.write_text("KEY=value\\\n")
            with self.assertRaises(ValueError):
                env_tool.read_env(p)
            p.write_text("TELEGRAM_BOT_TOKEN=12345:test_fixture_only\n")
            with self.assertRaises(ValueError):
                env_tool.configure(p, Path(directory) / "market.env", "http://192.0.2.1", "accounts-access")

    def test_nginx_route_idempotent_and_does_not_replace_ssl(self):
        with tempfile.TemporaryDirectory() as directory:
            config, snippet = Path(directory) / "server.conf", Path(directory) / "snippet.conf"
            config.write_text("server {\n listen 443 ssl;\n ssl_certificate /original/fullchain.pem;\n location / { proxy_pass http://127.0.0.1:8081; }\n}\n")
            with patch.object(nginx_tool.subprocess, "run") as run:
                nginx_tool.install(config, snippet)
                nginx_tool.install(config, snippet)
            text = config.read_text()
            self.assertEqual(text.count(f"include {snippet.resolve()};"), 1)
            self.assertIn("/original/fullchain.pem", text)
            self.assertIn("127.0.0.1:8081", text)
            self.assertEqual(run.call_count, 4)

    def test_nginx_validation_failure_restores_config_and_snippet(self):
        with tempfile.TemporaryDirectory() as directory:
            config, snippet = Path(directory) / "server.conf", Path(directory) / "snippet.conf"
            config.write_text("server {\n listen 443 ssl;\n}\n")
            snippet.write_text("previous snippet")
            before = config.read_bytes()
            with patch.object(nginx_tool.subprocess, "run", side_effect=subprocess.CalledProcessError(1, "nginx")):
                with self.assertRaises(subprocess.CalledProcessError):
                    nginx_tool.install(config, snippet)
            self.assertEqual(before, config.read_bytes())
            self.assertEqual(snippet.read_text(), "previous snippet")


if __name__ == "__main__":
    unittest.main()
