import datetime as dt
import importlib.util
import json
import sys
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SCRIPTS = ROOT / "scripts"


def load_module(name: str, path: Path):
    spec = importlib.util.spec_from_file_location(name, path)
    assert spec and spec.loader
    module = importlib.util.module_from_spec(spec)
    sys.modules[name] = module
    spec.loader.exec_module(module)
    return module


release = load_module("melodee_release_script", SCRIPTS / "release.py")
system_mod = load_module("melodee_system_update_test", SCRIPTS / "system.py")
versions_mod = load_module("melodee_versions_script", SCRIPTS / "versions.py")


class ReleaseScriptTests(unittest.TestCase):
    def test_next_calver_increments_same_month_and_resets_on_new_month(self) -> None:
        self.assertEqual(release.next_calver("2026.12.12", dt.date(2026, 12, 22)), "2026.12.13")
        self.assertEqual(release.next_calver("2026.12.12", dt.date(2027, 1, 2)), "2027.1.0")
        with self.assertRaises(ValueError):
            release.next_calver("1.18.0", dt.date(2026, 12, 22))

    def test_compute_plan_bumps_only_selected_components(self) -> None:
        plan = release.compute_plan("1.19.0", "api,admin-ui", dt.date(2026, 12, 22))
        comps = plan["components"]
        self.assertEqual(comps["api"]["to"], "1.19.0")
        self.assertTrue(comps["admin-ui"]["changed"])
        self.assertFalse(comps["auth-ui"]["changed"])
        self.assertEqual(comps["auth-ui"]["from"], comps["auth-ui"]["to"])
        self.assertFalse(comps["cli"]["changed"])
        self.assertEqual(comps["cli"]["from"], comps["cli"]["to"])

    def test_sync_env_image_pins_preserves_other_settings(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            tmp_path = Path(tmp)
            env_path = tmp_path / ".env"
            env_path.write_text(
                "MELODEE_HOSTNAME=music.example.test\n"
                "MELODEE_DEFAULT_PAGE_SIZE=250\n"
                "MELODEE_API_IMAGE=old-api\n"
                "MELODEE_ADMIN_UI_IMAGE=old-admin\n",
                encoding="utf-8",
            )
            lock_path = tmp_path / "versions.lock.json"
            lock_path.write_text(
                json.dumps(
                    {
                        "components": {
                            "api": {"env": "MELODEE_API_IMAGE", "image": "ghcr.io/melodee-project/melodee-api:1.19.0@sha256:" + "a" * 64},
                            "admin-ui": {"env": "MELODEE_ADMIN_UI_IMAGE", "image": "ghcr.io/melodee-project/melodee-admin-ui:2026.12.13@sha256:" + "b" * 64},
                            "auth-ui": {"env": "MELODEE_AUTH_UI_IMAGE", "image": "ghcr.io/melodee-project/melodee-auth-ui:2026.12.3@sha256:" + "c" * 64},
                            "cli": {"env": "MELODEE_CLI_IMAGE", "image": "ghcr.io/melodee-project/melodee-cli:2026.12.12@sha256:" + "d" * 64},
                        }
                    }
                ),
                encoding="utf-8",
            )
            updated = system_mod.sync_env_image_pins_from_lock(env_path=env_path, lock_path=lock_path)
            self.assertEqual(len(updated), 4)
            text = env_path.read_text(encoding="utf-8")
            self.assertIn("MELODEE_DEFAULT_PAGE_SIZE=250\n", text)
            self.assertIn("MELODEE_API_IMAGE=ghcr.io/melodee-project/melodee-api:1.19.0@sha256:" + "a" * 64, text)
            self.assertIn("MELODEE_AUTH_UI_IMAGE=ghcr.io/melodee-project/melodee-auth-ui:2026.12.3@sha256:" + "c" * 64, text)
            self.assertEqual(env_path.stat().st_mode & 0o777, 0o600)

    def test_compose_dev_build_arg_extracts_per_service_values(self) -> None:
        compose_dev = (ROOT / "compose.dev.yaml").read_text(encoding="utf-8")
        self.assertEqual(
            versions_mod.compose_dev_build_arg(compose_dev, "api", "VERSION"),
            (ROOT / "api" / "VERSION").read_text(encoding="utf-8").strip(),
        )
        self.assertEqual(
            versions_mod.compose_dev_build_arg(compose_dev, "auth-ui", "APP_VERSION"),
            (ROOT / "auth-ui" / "VERSION").read_text(encoding="utf-8").strip(),
        )
        self.assertEqual(
            versions_mod.compose_dev_build_arg(compose_dev, "admin-ui", "APP_VERSION"),
            (ROOT / "admin-ui" / "VERSION").read_text(encoding="utf-8").strip(),
        )
        self.assertEqual(
            versions_mod.compose_dev_build_arg(compose_dev, "cli", "VERSION"),
            (ROOT / "cli" / "VERSION").read_text(encoding="utf-8").strip(),
        )
        self.assertIsNone(versions_mod.compose_dev_build_arg(compose_dev, "missing-svc", "VERSION"))
        self.assertIsNone(versions_mod.compose_dev_build_arg(compose_dev, "api", "MISSING_ARG"))


if __name__ == "__main__":
    unittest.main()
