"""Regression tests for the root quality gate's mandatory checks.

These prove that a missing tool, a lint finding or a stale generated consumer
artifact produces a failing aggregate result instead of a silent pass. They do
not run the full gate; they exercise the decision functions directly.
"""

import hashlib
import importlib.util
import json
import sys
import tempfile
import unittest
from pathlib import Path
from types import SimpleNamespace
from unittest import mock

SCRIPTS = Path(__file__).resolve().parents[1] / "scripts"
sys.path.insert(0, str(SCRIPTS))

import contracts  # noqa: E402


def load_root_gate():
    spec = importlib.util.spec_from_file_location("melodee_root_gate", SCRIPTS / "do-prechecks.py")
    module = importlib.util.module_from_spec(spec)
    assert spec.loader is not None
    spec.loader.exec_module(module)
    return module


class RootLintGateTests(unittest.TestCase):
    def setUp(self):
        self.gate = load_root_gate()

    def test_missing_ruff_fails_instead_of_skipping(self):
        with mock.patch.object(self.gate.shutil, "which", return_value=None):
            self.assertEqual(self.gate.lint_checks(), 1)

    def test_ruff_finding_fails_the_aggregate(self):
        with mock.patch.object(self.gate.shutil, "which", return_value="/usr/bin/tool"), \
                mock.patch.object(self.gate.subprocess, "run",
                                  return_value=SimpleNamespace(returncode=1)):
            self.assertEqual(self.gate.lint_checks(), 1)

    def test_missing_shellcheck_fails_instead_of_skipping(self):
        def which(name):
            return "/usr/bin/ruff" if name == "ruff" else None

        with mock.patch.object(self.gate.shutil, "which", side_effect=which), \
                mock.patch.object(self.gate.subprocess, "run",
                                  return_value=SimpleNamespace(returncode=0)):
            self.assertEqual(self.gate.lint_checks(), 1)

    def test_shellcheck_finding_fails_the_aggregate(self):
        def which(name):
            return f"/usr/bin/{name}"

        with mock.patch.object(self.gate.shutil, "which", side_effect=which), \
                mock.patch.object(self.gate.subprocess, "run",
                                  return_value=SimpleNamespace(returncode=1)):
            self.assertEqual(self.gate.lint_checks(), 1)

    def test_clean_lint_passes(self):
        def which(name):
            return f"/usr/bin/{name}"

        with mock.patch.object(self.gate.shutil, "which", side_effect=which), \
                mock.patch.object(self.gate.subprocess, "run",
                                  return_value=SimpleNamespace(returncode=0)):
            self.assertEqual(self.gate.lint_checks(), 0)


class GeneratedContractManifestTests(unittest.TestCase):
    def test_stale_generated_artifact_is_detected(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            artifact = root / "generated.ts"
            artifact.write_text("changed by hand\n")
            manifest = root / "manifest.json"
            manifest.write_text(json.dumps({
                "schema": "melodee-generated-consumer-manifest/1",
                "files": {"generated.ts": hashlib.sha256(b"expected\n").hexdigest()},
            }))
            with mock.patch.object(contracts, "ROOT", root), \
                    mock.patch.object(contracts, "GENERATED_MANIFEST", manifest):
                problems = contracts._check_generated_manifest()
            self.assertEqual(len(problems), 1)
            self.assertIn("stale", problems[0])

    def test_missing_generated_artifact_is_detected(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            manifest = root / "manifest.json"
            manifest.write_text(json.dumps({
                "schema": "melodee-generated-consumer-manifest/1",
                "files": {"missing.ts": hashlib.sha256(b"x").hexdigest()},
            }))
            with mock.patch.object(contracts, "ROOT", root), \
                    mock.patch.object(contracts, "GENERATED_MANIFEST", manifest):
                problems = contracts._check_generated_manifest()
            self.assertEqual(len(problems), 1)
            self.assertIn("missing", problems[0])

    def test_current_generated_artifact_passes(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            artifact = root / "generated.ts"
            artifact.write_text("current\n")
            manifest = root / "manifest.json"
            manifest.write_text(json.dumps({
                "schema": "melodee-generated-consumer-manifest/1",
                "files": {"generated.ts": hashlib.sha256(b"current\n").hexdigest()},
            }))
            with mock.patch.object(contracts, "ROOT", root), \
                    mock.patch.object(contracts, "GENERATED_MANIFEST", manifest):
                self.assertEqual(contracts._check_generated_manifest(), [])


class GeneratedContractTrackingTests(unittest.TestCase):
    def _git(self, root: Path, *args: str) -> None:
        import subprocess

        subprocess.run(["git", *args], cwd=root, check=True, capture_output=True)

    def _seed_repo(self, root: Path) -> None:
        self._git(root, "init", "-q")
        self._git(root, "config", "user.email", "gate@example.invalid")
        self._git(root, "config", "user.name", "Gate Tests")
        (root / "seed.txt").write_text("seed\n")
        self._git(root, "add", "seed.txt")
        self._git(root, "commit", "-qm", "seed")

    def test_untracked_generated_artifact_is_detected(self):
        # A gitignored generated artifact passes local checks but is absent
        # from CI checkouts; the tracking check must fail it.
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            self._seed_repo(root)
            (root / "generated.ts").write_text("built locally\n")
            with mock.patch.object(contracts, "ROOT", root), mock.patch.object(
                contracts, "GENERATED_FILES", ("generated.ts",)
            ):
                problems = contracts._check_generated_tracked()
            self.assertEqual(len(problems), 1)
            self.assertIn("not tracked in git", problems[0])
            self.assertIn("generated.ts", problems[0])

    def test_tracked_generated_artifact_passes(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            self._seed_repo(root)
            (root / "generated.ts").write_text("vendored\n")
            self._git(root, "add", "generated.ts")
            self._git(root, "commit", "-qm", "vendor generated artifact")
            with mock.patch.object(contracts, "ROOT", root), mock.patch.object(
                contracts, "GENERATED_FILES", ("generated.ts",)
            ):
                self.assertEqual(contracts._check_generated_tracked(), [])

    def test_repository_generated_artifacts_are_tracked(self):
        # Guards the real repository: every contract-generated consumer file
        # must be committed so CI checkouts contain them.
        self.assertEqual(contracts._check_generated_tracked(), [])


if __name__ == "__main__":
    unittest.main()
