"""Regression: `./scripts/dev cli` must place `--profile tools` before `run`.

Docker Compose accepts `--profile` only as a global flag, before the
subcommand. A previous form (`compose run --rm --profile tools cli ...`)
failed with "unknown flag: --profile", so the documented bundled-CLI
command could not start.
"""

from __future__ import annotations

import os
import sys
import tempfile
import unittest
from pathlib import Path
from typing import Any

ROOT = Path(__file__).resolve().parents[1]


def import_dev(captured: list[list[str]]) -> Any:
    environment = {**os.environ}
    environment.pop("MELODEE_DEV_ENV_FILE", None)
    os.environ.clear()
    os.environ.update(environment)
    sys.path.insert(0, str(ROOT / "scripts"))
    try:
        import dev  # type: ignore[import-not-found]

        def fake_compose(*args: str, **_kwargs: Any) -> None:
            captured.append(list(args))

        dev.compose = fake_compose
        return dev
    finally:
        sys.path.pop(0)


class DevCliInvocationTest(unittest.TestCase):
    def test_profile_flag_precedes_the_run_subcommand(self) -> None:
        captured: list[list[str]] = []
        dev = import_dev(captured)
        dev.cli_command(["server", "capabilities", "-o", "json"])
        self.assertEqual(len(captured), 1)
        argv = captured[0]
        self.assertIn("--profile", argv)
        self.assertIn("run", argv)
        self.assertLess(argv.index("--profile"), argv.index("run"))
        self.assertEqual(argv[argv.index("--profile") + 1], "tools")
        self.assertEqual(argv[-4:], ["server", "capabilities", "-o", "json"])

    def test_dev_origin_is_injected_like_the_production_launcher(self) -> None:
        captured: list[list[str]] = []
        dev = import_dev(captured)
        dev.read_env = lambda: {"MELODEE_DEV_HOSTNAME": "test.localhost"}
        dev.EDGE_PORT = 8443
        dev.cli_command(["status"])
        argv = captured[0]
        self.assertEqual(argv[argv.index("cli") + 1:argv.index("cli") + 3],
                         ["--server", "https://test.localhost:8443"])

    def test_explicit_server_flag_is_not_duplicated(self) -> None:
        captured: list[list[str]] = []
        dev = import_dev(captured)
        dev.cli_command(["--server", "https://other.host:9443", "status"])
        argv = captured[0]
        self.assertEqual(argv.count("--server"), 1)
        self.assertIn("https://other.host:9443", argv)

    def test_running_services_includes_restarting_containers(self) -> None:
        captured: list[list[str]] = []
        dev = import_dev(captured)
        original_env_file = dev.ENV_FILE

        def fake_compose(*args: str, **_kwargs: Any) -> Any:
            captured.append(list(args))
            return type("Result", (), {"stdout": "api\nproxy\n"})()

        dev.compose = fake_compose
        dev.ENV_FILE = ROOT / "compose.dev.yaml"
        try:
            services = dev.running_services()
        finally:
            dev.ENV_FILE = original_env_file

        self.assertEqual(services, {"api", "proxy"})
        self.assertEqual(len(captured), 1)
        argv = captured[0]
        self.assertIn("ps", argv)
        self.assertIn("running", argv)
        self.assertIn("restarting", argv)

    def test_compose_prefers_dev_env_db_passwords_over_ambient_shell(self) -> None:
        sys.path.insert(0, str(ROOT / "scripts"))
        try:
            import importlib
            import dev  # type: ignore[import-not-found]
            importlib.reload(dev)
        finally:
            sys.path.pop(0)

        captured_env: list[dict[str, str] | None] = []
        original_run = dev.run
        original_env_file = dev.ENV_FILE
        original_db_pw = os.environ.get("MELODEE_DB_PASSWORD")
        original_app_pw = os.environ.get("MELODEE_APP_DB_PASSWORD")

        def fake_run(_command: list[str], *, env: dict[str, str] | None = None, **_kwargs: Any) -> Any:
            captured_env.append(env)
            return type("Result", (), {"stdout": ""})()

        with tempfile.TemporaryDirectory() as tmp:
            env_file = Path(tmp) / "dev.env"
            env_file.write_text(
                "MELODEE_DB_PASSWORD=from-dev-env\n"
                "MELODEE_APP_DB_PASSWORD=app-from-dev-env\n",
                encoding="utf-8",
            )
            os.environ["MELODEE_DB_PASSWORD"] = "ambient-shell-secret"
            os.environ["MELODEE_APP_DB_PASSWORD"] = "ambient-app-secret"
            dev.run = fake_run
            dev.ENV_FILE = env_file
            try:
                dev.compose("ps")
            finally:
                dev.run = original_run
                dev.ENV_FILE = original_env_file
                if original_db_pw is None:
                    os.environ.pop("MELODEE_DB_PASSWORD", None)
                else:
                    os.environ["MELODEE_DB_PASSWORD"] = original_db_pw
                if original_app_pw is None:
                    os.environ.pop("MELODEE_APP_DB_PASSWORD", None)
                else:
                    os.environ["MELODEE_APP_DB_PASSWORD"] = original_app_pw

        self.assertEqual(len(captured_env), 1)
        assert captured_env[0] is not None
        self.assertEqual(captured_env[0]["MELODEE_DB_PASSWORD"], "from-dev-env")
        self.assertEqual(captured_env[0]["MELODEE_APP_DB_PASSWORD"], "app-from-dev-env")


if __name__ == "__main__":
    unittest.main()
