"""Regression: `./scripts/dev` must use the project and ports in dev.env.

`configure` persists a unique Compose project and loopback ports in the private
dev.env. A later plain `./scripts/dev status` runs in a fresh process, so it must
load those values instead of silently falling back to 8443/8025 and probing a
different host process.
"""

from __future__ import annotations

import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]


def resolve(env_file: Path, overrides: dict[str, str]) -> str:
    environment = {**os.environ, "MELODEE_DEV_ENV_FILE": str(env_file)}
    for key in (
        "MELODEE_DEV_PROJECT",
        "MELODEE_DEV_IMAGE_PREFIX",
        "MELODEE_DEV_EDGE_PORT",
        "MELODEE_DEV_MAILPIT_PORT",
    ):
        environment.pop(key, None)
    environment.update(overrides)
    result = subprocess.run(
        [
            sys.executable,
            "-c",
            "import sys; sys.path.insert(0, 'scripts'); import dev; "
            "print(dev.PROJECT, dev.EDGE_PORT, dev.MAILPIT_PORT, dev.IMAGE_PREFIX)",
        ],
        cwd=ROOT,
        env=environment,
        capture_output=True,
        text=True,
        check=True,
    )
    return result.stdout.strip()


class DevSettingsTest(unittest.TestCase):
    def test_dev_env_values_are_loaded_without_exported_variables(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            env_file = Path(directory) / "dev.env"
            env_file.write_text(
                "COMPOSE_PROJECT_NAME=melodee-probe\n"
                "MELODEE_DEV_IMAGE_PREFIX=melodee-probe\n"
                "MELODEE_DEV_EDGE_PORT=9555\n"
                "MELODEE_DEV_MAILPIT_PORT=9125\n",
                encoding="utf-8",
            )
            self.assertEqual(
                resolve(env_file, {}),
                "melodee-probe 9555 9125 melodee-probe",
            )

    def test_exported_variables_override_the_file(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            env_file = Path(directory) / "dev.env"
            env_file.write_text(
                "COMPOSE_PROJECT_NAME=melodee-probe\n"
                "MELODEE_DEV_EDGE_PORT=9555\n",
                encoding="utf-8",
            )
            self.assertEqual(
                resolve(
                    env_file,
                    {
                        "MELODEE_DEV_PROJECT": "one-off",
                        "MELODEE_DEV_EDGE_PORT": "9666",
                    },
                ),
                "one-off 9666 8025 one-off",
            )


if __name__ == "__main__":
    unittest.main()
