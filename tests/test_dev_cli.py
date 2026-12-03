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


if __name__ == "__main__":
    unittest.main()
