"""Regression: `./scripts/dev cli` must place `--profile tools` before `run`.

Docker Compose accepts `--profile` only as a global flag, before the
subcommand. A previous form (`compose run --rm --profile tools cli ...`)
failed with "unknown flag: --profile", so the documented bundled-CLI
command could not start.
"""

from __future__ import annotations

import os
import sys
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


if __name__ == "__main__":
    unittest.main()
