#!/usr/bin/env python3
"""Tests for the ADR-0092 deterministic release lock update tool."""

from __future__ import annotations

import importlib.util
import json
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

SCRIPTS = Path(__file__).resolve().parents[1] / "scripts"
ROOT = SCRIPTS.parent


def load_module():
    name = "melodee_release_lock"
    spec = importlib.util.spec_from_file_location(name, SCRIPTS / "release_lock.py")
    module = importlib.util.module_from_spec(spec)
    assert spec.loader is not None
    sys.modules[name] = module
    try:
        spec.loader.exec_module(module)
    finally:
        sys.modules.pop(name, None)
    return module


OLD = {
    "api": "sha256:" + "1" * 64,
    "admin-ui": "sha256:" + "2" * 64,
    "auth-ui": "sha256:" + "3" * 64,
    "cli": "sha256:" + "4" * 64,
}
NEW = {
    "api": "sha256:" + "a" * 64,
    "admin-ui": "sha256:" + "b" * 64,
    "auth-ui": "sha256:" + "c" * 64,
    "cli": "sha256:" + "d" * 64,
}


def digests_text(digests=NEW):
    return (
        f"api ghcr.io/melodee-project/melodee-api:1.12.0 {digests['api']}\n"
        f"admin-ui ghcr.io/melodee-project/melodee-admin-ui:2026.12.6 {digests['admin-ui']}\n"
        f"auth-ui ghcr.io/melodee-project/melodee-auth-ui:2026.12.1 {digests['auth-ui']}\n"
        f"cli ghcr.io/melodee-project/melodee-cli:2026.12.6 {digests['cli']}\n"
    )


def make_root(temporary: str, old=OLD) -> Path:
    root = Path(temporary)
    (root / "api").mkdir(parents=True)
    (root / "admin-ui").mkdir()
    (root / "auth-ui").mkdir()
    (root / "cli").mkdir()
    (root / "VERSION").write_text("1.12.0\n")
    for component, version in (
        ("api", "1.12.0"), ("admin-ui", "2026.12.6"),
        ("auth-ui", "2026.12.1"), ("cli", "2026.12.6"),
    ):
        (root / component / "VERSION").write_text(version + "\n")
    lock = {
        "schema": 1,
        "distribution_version": "1.12.0",
        "status": "candidate",
        "status_note": "pending publication",
        "platforms": ["linux/amd64", "linux/arm64"],
        "components": {
            "api": {
                "repository": "ghcr.io/melodee-project/melodee-api",
                "source_version": "1.12.0",
                "image": f"ghcr.io/melodee-project/melodee-api:1.12.0@{old['api']}",
                "env": "MELODEE_API_IMAGE",
            },
            "admin-ui": {
                "repository": "ghcr.io/melodee-project/melodee-admin-ui",
                "source_version": "2026.12.6",
                "image": f"ghcr.io/melodee-project/melodee-admin-ui:2026.12.6@{old['admin-ui']}",
                "env": "MELODEE_ADMIN_UI_IMAGE",
            },
            "auth-ui": {
                "repository": "ghcr.io/melodee-project/melodee-auth-ui",
                "source_version": "2026.12.1",
                "image": f"ghcr.io/melodee-project/melodee-auth-ui:2026.12.1@{old['auth-ui']}",
                "env": "MELODEE_AUTH_UI_IMAGE",
            },
            "cli": {
                "repository": "ghcr.io/melodee-project/melodee-cli",
                "source_version": "2026.12.6",
                "image": f"ghcr.io/melodee-project/melodee-cli:2026.12.6@{old['cli']}",
                "env": "MELODEE_CLI_IMAGE",
            },
            "postgres": {
                "repository": "docker.io/library/postgres",
                "source_version": "17",
                "image": "docker.io/library/postgres:17@sha256:" + "e" * 64,
                "env": "MELODEE_POSTGRES_IMAGE",
            },
            "proxy": {
                "repository": "docker.io/library/nginx",
                "source_version": "1.29",
                "image": "docker.io/library/nginx:1.29@sha256:" + "f" * 64,
                "env": "MELODEE_PROXY_IMAGE",
            },
        },
    }
    (root / "versions.lock.json").write_text(json.dumps(lock, indent=2) + "\n")
    return root


def init_git_repo(root: Path) -> None:
    subprocess.run(["git", "-C", str(root), "init", "-q"], check=True)
    subprocess.run(["git", "-C", str(root), "config", "user.email", "test@example.test"], check=True)
    subprocess.run(["git", "-C", str(root), "config", "user.name", "Test"], check=True)
    subprocess.run(["git", "-C", str(root), "add", "."], check=True)
    subprocess.run(["git", "-C", str(root), "commit", "-q", "-m", "fixture"], check=True)


class ReleaseLockTests(unittest.TestCase):
    def setUp(self):
        self.mod = load_module()

    def test_current_repository_lock_is_valid(self):
        lock = self.mod.load_lock(ROOT / "versions.lock.json")
        problems = self.mod.validate_lock(lock, ROOT)
        self.assertEqual(problems, [])

    def test_parse_digests_accepts_valid_artifact(self):
        digests = self.mod.parse_digests(digests_text())
        self.assertEqual(set(digests), set(self.mod.FIRST_PARTY))
        self.assertEqual(digests["api"], ("ghcr.io/melodee-project/melodee-api:1.12.0", NEW["api"]))

    def test_parse_digests_rejects_malformed_duplicate_unknown_and_missing(self):
        cases = [
            (digests_text().replace('sha256:', 'sha999:', 1), 'malformed digest'),
            (digests_text() + "api ghcr.io/melodee-project/melodee-api:1.12.0 " + NEW["api"] + "\n", "duplicate component"),
            (digests_text() + "other repo:tag " + NEW["api"] + "\n", "unknown component"),
            (digests_text().replace("cli ghcr.io/melodee-project/melodee-cli:2026.12.6 " + NEW["cli"] + "\n", ""), "missing components"),
            ("api onlytwo\n", "expected '<component>"),
        ]
        for text, expected in cases:
            with self.subTest(expected=expected):
                with self.assertRaises(self.mod.LockError) as raised:
                    self.mod.parse_digests(text)
                self.assertIn(expected, str(raised.exception))

    def test_apply_updates_only_expected_fields(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = make_root(temporary)
            before = json.loads((root / "versions.lock.json").read_text())
            updated, changes = self.mod.apply_update(
                root, digests_text(), status_note="published digests", write=True
            )
            after = json.loads((root / "versions.lock.json").read_text())
            self.assertEqual(len(changes), 5)
            self.assertEqual(updated["status_note"], "published digests")
            for component in self.mod.FIRST_PARTY:
                self.assertEqual(
                    after["components"][component]["image"],
                    f"{before['components'][component]['repository']}:{before['components'][component]['source_version']}@{NEW[component]}",
                )
                self.assertEqual(before["components"][component]["repository"], after["components"][component]["repository"])
                self.assertEqual(before["components"][component]["source_version"], after["components"][component]["source_version"])
            self.assertEqual(before["components"]["postgres"], after["components"]["postgres"])
            self.assertEqual(before["components"]["proxy"], after["components"]["proxy"])
            self.assertEqual(before["distribution_version"], after["distribution_version"])
            self.assertEqual(before["status"], after["status"])
            self.assertIn("api: ghcr.io/", changes[0])

    def test_plan_does_not_write(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = make_root(temporary)
            original = (root / "versions.lock.json").read_text()
            _updated, changes = self.mod.apply_update(root, digests_text(), write=False)
            self.assertEqual(len(changes), 4)
            self.assertEqual((root / "versions.lock.json").read_text(), original)

    def test_candidate_lock_may_still_pin_the_previous_published_tag(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = make_root(temporary)
            lock = self.mod.load_lock(root / "versions.lock.json")
            (root / "VERSION").write_text("1.13.0\n")
            (root / "api" / "VERSION").write_text("1.13.0\n")
            lock["distribution_version"] = "1.13.0"
            lock["components"]["api"]["source_version"] = "1.13.0"
            lock["components"]["api"]["image"] = (
                "ghcr.io/melodee-project/melodee-api:1.12.0@sha256:" + "1" * 64
            )
            # A candidate lock may carry the previous published image tag until
            # the deterministic publication lock-update replaces it.
            problems = self.mod.validate_lock(lock, root)
            self.assertEqual(problems, [])

    def test_rejects_wrong_image_tag_or_digest(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = make_root(temporary)
            bad_tag = digests_text().replace("melodee-api:1.12.0", "melodee-api:1.11.1")
            with self.assertRaises(self.mod.LockError) as raised:
                self.mod.apply_update(root, bad_tag, write=False)
            self.assertIn("expected", str(raised.exception))
            bad_digest = digests_text().replace(NEW["api"], "sha256:nothex")
            with self.assertRaises(self.mod.LockError):
                self.mod.parse_digests(bad_digest)

    def test_rejects_invalid_lock_before_update(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = make_root(temporary)
            lock_path = root / "versions.lock.json"
            lock = json.loads(lock_path.read_text())
            lock["distribution_version"] = "9.9.9"
            lock_path.write_text(json.dumps(lock, indent=2) + "\n")
            with self.assertRaises(self.mod.LockError) as raised:
                self.mod.apply_update(root, digests_text(), write=False)
            self.assertIn("invalid lock", str(raised.exception))

    def test_pin_commands_never_push_main_or_auto_merge(self):
        commands = self.mod.pin_commands(
            root=Path("/tmp/repo"), version="1.12.0", branch="chore/release-1.12.0-lock-digests",
            title="pin digests", body_file="/tmp/body.md",
        )
        flattened = [" ".join(command) for command in commands]
        self.assertTrue(any("gh pr create --base main" in line for line in flattened))
        self.assertTrue(any("git -C /tmp/repo push -u origin chore/release-1.12.0-lock-digests" in line for line in flattened))
        self.assertFalse(any("--auto" in line or "--merge" in line or "push origin main" in line for line in flattened))

    def test_open_lock_pr_uses_branch_and_never_main(self):
        class Result:
            def __init__(self, returncode=0, stdout="", stderr=""):
                self.returncode = returncode
                self.stdout = stdout
                self.stderr = stderr

        class Runner:
            def __init__(self):
                self.calls = []

            def __call__(self, command, **kwargs):
                self.calls.append(command)
                if "show-ref" in command:
                    return Result(returncode=1)
                if command[:2] == ["gh", "pr"]:
                    return Result(stdout="https://github.com/example/pull/99")
                return Result()

        with tempfile.TemporaryDirectory() as temporary, tempfile.TemporaryDirectory() as body_dir:
            root = make_root(temporary)
            init_git_repo(root)
            body = Path(body_dir) / "body.md"
            body.write_text("body\n")
            runner = Runner()
            url = self.mod.open_lock_pr(
                root=root, digests_text=digests_text(), status_note="published",
                body_file=str(body), runner=runner,
            )
            self.assertEqual(url, "https://github.com/example/pull/99")
            flat = [" ".join(command) for command in runner.calls]
            self.assertTrue(any("switch -c chore/release-1.12.0-lock-digests" in line for line in flat))
            self.assertTrue(any(line.startswith("gh pr create --base main --head chore/release-1.12.0-lock-digests") for line in flat))
            self.assertFalse(any("push origin main" in line or "--auto" in line for line in flat))
            lock = json.loads((root / "versions.lock.json").read_text())
            self.assertEqual(lock["status_note"], "published")
            self.assertIn(NEW["api"], lock["components"]["api"]["image"])

    def test_open_lock_pr_refuses_dirty_tree(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = make_root(temporary)
            init_git_repo(root)
            (root / "untracked").write_text("dirty")
            with self.assertRaises(self.mod.LockError) as raised:
                self.mod.open_lock_pr(
                    root=root, digests_text=digests_text(), status_note=None,
                    body_file="/tmp/body.md",
                )
            self.assertIn("working tree must be clean", str(raised.exception))

    def test_cli_verify_passes_on_current_repository(self):
        result = subprocess.run(
            [sys.executable, str(SCRIPTS / "release_lock.py"), "verify"],
            capture_output=True, text=True, check=False,
        )
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn("PASS: versions.lock.json", result.stdout)


if __name__ == "__main__":
    unittest.main()
