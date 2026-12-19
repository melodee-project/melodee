"""Regression tests for the root quality gate's mandatory checks.

These prove that a missing tool, a lint finding or a stale generated consumer
artifact produces a failing aggregate result instead of a silent pass. They do
not run the full gate; they exercise the decision functions directly.
"""

import contextlib
import hashlib
import importlib.util
import io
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
    name = "melodee_root_gate"
    spec = importlib.util.spec_from_file_location(name, SCRIPTS / "do-prechecks.py")
    module = importlib.util.module_from_spec(spec)
    assert spec.loader is not None
    # Register before executing so dataclasses can resolve string annotations
    # through sys.modules[cls.__module__] on CPython 3.11/3.13.
    sys.modules[name] = module
    try:
        spec.loader.exec_module(module)
    finally:
        sys.modules.pop(name, None)
    # Deterministic plain-mode transcripts even when the suite runs in a terminal.
    module.PROGRESS.active = False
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
                                  return_value=SimpleNamespace(returncode=1, stdout="", stderr="")):
            self.assertEqual(self.gate.lint_checks(), 1)

    def test_missing_shellcheck_fails_instead_of_skipping(self):
        def which(name):
            return "/usr/bin/ruff" if name == "ruff" else None

        with mock.patch.object(self.gate.shutil, "which", side_effect=which), \
                mock.patch.object(self.gate.subprocess, "run",
                                  return_value=SimpleNamespace(returncode=0, stdout="", stderr="")):
            self.assertEqual(self.gate.lint_checks(), 1)

    def test_shellcheck_finding_fails_the_aggregate(self):
        calls = []

        def which(name):
            return f"/usr/bin/{name}"

        def run(command, *args, **kwargs):
            calls.append(command)
            # ruff and git ls-files succeed; the shellcheck invocation fails.
            return SimpleNamespace(returncode=1 if command[0] == "shellcheck" else 0,
                                   stderr="", stdout="")

        with mock.patch.object(self.gate.shutil, "which", side_effect=which), \
                mock.patch.object(self.gate.subprocess, "run", side_effect=run):
            self.assertEqual(self.gate.lint_checks(), 1)
        self.assertTrue(any(call[0] == "shellcheck" for call in calls))

    def test_clean_lint_passes(self):
        def which(name):
            return f"/usr/bin/{name}"

        with mock.patch.object(self.gate.shutil, "which", side_effect=which), \
                mock.patch.object(self.gate.subprocess, "run",
                                  return_value=SimpleNamespace(returncode=0, stderr="", stdout="")):
            self.assertEqual(self.gate.lint_checks(), 0)

    def test_shell_lint_covers_every_tracked_shell_script(self):
        targets = self.gate.shell_lint_targets(self.gate.ROOT)
        for expected in ("melodee", "scripts/dev", ".githooks/pre-commit", "api/scripts/dev-db.sh",
                         "auth-ui/tests/integration/run.sh", "admin-ui/tests/integration/run.sh"):
            self.assertIn(expected, targets)
        self.assertEqual(len(targets), len(set(targets)))


class UnitTestSuiteTests(unittest.TestCase):
    """A passing suite must print one summary line, never the transcript.

    Negative-path tests emit real "FAIL: ..." gate messages while passing;
    streamed inline they read as a failing gate.
    """

    def setUp(self):
        self.gate = load_root_gate()

    @staticmethod
    def _popen(returncode):
        lines = ["test_a (t) ... ok\n" if returncode == 0 else "test_a (t) ...\n",
                 "ok\n" if returncode == 0 else "FAIL\n",
                 "Ran 1 test in 0.1s\n", "\n",
                 "OK\n" if returncode == 0 else "FAILED (failures=1)\n"]
        process = SimpleNamespace(stdout=iter(lines), wait=lambda: returncode)
        return mock.MagicMock(return_value=process)

    def test_passing_suite_reports_only_a_summary(self):
        out, err = io.StringIO(), io.StringIO()
        with mock.patch.object(self.gate, "_unit_test_files", return_value=[Path("test_a.py")]), \
                mock.patch.object(self.gate.subprocess, "Popen", self._popen(0)), \
                contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
            self.assertEqual(self.gate.unit_test_suite(), 0)
        printed = out.getvalue() + err.getvalue()
        self.assertIn("PASS: distribution unit tests (1 tests).", printed)
        self.assertNotIn("FAIL", printed)

    def test_failing_suite_dumps_the_transcript(self):
        out, err = io.StringIO(), io.StringIO()
        with mock.patch.object(self.gate, "_unit_test_files", return_value=[Path("test_a.py")]), \
                mock.patch.object(self.gate.subprocess, "Popen", self._popen(1)), \
                contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
            self.assertEqual(self.gate.unit_test_suite(), 1)
        printed = out.getvalue() + err.getvalue()
        self.assertIn("test_a (t) ...", printed)
        self.assertIn("FAIL: distribution unit tests.", printed)


class SecretScanTests(unittest.TestCase):
    def setUp(self):
        self.gate = load_root_gate()

    def test_planted_credential_is_detected(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            (root / "config").mkdir()
            token = "gh" + "p" + "_" + "A" * 24  # assembled at runtime, never literal
            (root / "config" / "app.py").write_text(f"KEY = {token!r}\n", encoding="utf-8")
            problems = self.gate.signature_problems(root, ["config/app.py"])
        self.assertEqual(len(problems), 1)
        self.assertIn("config/app.py", problems[0])

    def test_clean_tree_scans_clean(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            (root / "README.md").write_text("# melodee\nNo secrets here.\n", encoding="utf-8")
            (root / "blob.bin").write_bytes(b"\x00binary\x00" + b"x" * 100)
            self.assertEqual(self.gate.signature_problems(root, ["README.md", "blob.bin"]), [])

    def test_current_repository_is_scanned_clean(self):
        files = self.gate.tracked_files(self.gate.ROOT)
        self.assertGreater(len(files), 100)
        self.assertEqual(self.gate.signature_problems(self.gate.ROOT, files), [])


class ApiGateHarnessTests(unittest.TestCase):
    def setUp(self):
        self.gate = load_root_gate()
        self.args = SimpleNamespace(ci=False, components_fast=False,
                                    component=None, require_compose=False, require_nginx=False)

    def test_harness_wraps_the_api_gate_when_a_disposable_database_exists(self):
        command = self.gate.component_command("api", self.args, harness=True)
        self.assertEqual(command, ["bash", "scripts/dev-db.sh", "exec",
                                   "python3", "scripts/do-prechecks.py"])

    def test_api_gate_still_runs_without_a_harness(self):
        command = self.gate.component_command("api", self.args, harness=False)
        self.assertEqual(command, ["python3", "scripts/do-prechecks.py"])

    def test_harness_detection_follows_environment(self):
        with mock.patch.object(self.gate.shutil, "which", return_value=None), \
                mock.patch.dict(self.gate.os.environ, {}, clear=True):
            self.assertFalse(self.gate.api_db_harness_available())
        with mock.patch.dict(self.gate.os.environ,
                             {"MELODEE_TEST_DATABASE_URL": "postgres://x/melodee_test_x"}):
            self.assertTrue(self.gate.api_db_harness_available())

    def test_ci_mode_refuses_an_api_gate_without_a_database(self):
        args = SimpleNamespace(**{**vars(self.args), "ci": True})
        with mock.patch.object(self.gate, "api_db_harness_available", return_value=False), \
                mock.patch.object(self.gate, "run_component") as run_component:
            self.assertEqual(self.gate.component_checks(args), 1)
        run_component.assert_not_called()


class CoverageRollupTests(unittest.TestCase):
    def setUp(self):
        self.gate = load_root_gate()

    def test_gap_lines_are_collected_and_nothing_else(self):
        lines = ["[5/36] SKIP suite:soak   suite is implemented … coverage gap, not a pass.\n",
                 "[6/36] PASS advisories\n"]
        self.assertEqual(len(self.gate.coverage_gaps(lines)), 1)

    def test_ci_fails_when_component_gates_report_gaps(self):
        args = SimpleNamespace(ci=True, components_fast=False, component=["cli"],
                               require_compose=False, require_nginx=False)
        with mock.patch.object(self.gate, "api_db_harness_available", return_value=True), \
                mock.patch.object(self.gate, "run_component",
                                  return_value=(0, ["this is a coverage gap"])):
            self.assertEqual(self.gate.component_checks(args), 1)

    def test_local_mode_passes_with_a_visible_gap_rollup(self):
        args = SimpleNamespace(ci=False, components_fast=False, component=["cli"],
                               require_compose=False, require_nginx=False)
        with mock.patch.object(self.gate, "api_db_harness_available", return_value=True), \
                mock.patch.object(self.gate, "run_component",
                                  return_value=(0, ["this is a coverage gap"])):
            self.assertEqual(self.gate.component_checks(args), 0)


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


class NestedGitIsolationTests(unittest.TestCase):
    def test_sanitized_env_drops_repository_location_variables(self):
        gate = load_root_gate()
        env = gate.sanitized_env({
            "PATH": "/usr/bin",
            "GIT_DIR": "/outer/.git",
            "GIT_INDEX_FILE": "/outer/.git/index",
            "GIT_WORK_TREE": "/outer",
            "GIT_AUTHOR_NAME": "someone",
        })
        self.assertNotIn("GIT_DIR", env)
        self.assertNotIn("GIT_INDEX_FILE", env)
        self.assertNotIn("GIT_WORK_TREE", env)
        self.assertEqual(env.get("PATH"), "/usr/bin")
        self.assertEqual(env.get("GIT_AUTHOR_NAME"), "someone")

    def test_nested_repository_commit_ignores_an_exported_git_dir(self):
        # Regression: a pre-commit hook exports GIT_DIR; a test that initialises a
        # temporary repository must not touch the repository the hook belongs to.
        import os
        import subprocess

        with tempfile.TemporaryDirectory() as outer, tempfile.TemporaryDirectory() as inner:
            outer_path, inner_path = Path(outer), Path(inner)
            subprocess.run(["git", "init", "-q", str(outer_path)], check=True, capture_output=True)
            head = outer_path / ".git" / "HEAD"
            before = head.read_text(encoding="utf-8")

            saved = os.environ.get("GIT_DIR")
            os.environ["GIT_DIR"] = str(outer_path / ".git")
            try:
                case = GeneratedContractTrackingTests()
                case._seed_repo(inner_path)
            finally:
                if saved is None:
                    os.environ.pop("GIT_DIR", None)
                else:
                    os.environ["GIT_DIR"] = saved

            self.assertEqual(
                head.read_text(encoding="utf-8"),
                before,
                "the outer repository's HEAD must be untouched",
            )
            log = subprocess.run(
                ["git", "-C", str(inner_path), "log", "--oneline"],
                check=True, capture_output=True, text=True,
            ).stdout
            self.assertIn("seed", log, "the temporary repository received its own commit")


class GeneratedContractTrackingTests(unittest.TestCase):
    def _git(self, root: Path, *args: str) -> None:
        import os
        import subprocess

        # Identity is supplied per command. Persisting it with `git config` once
        # rewrote this repository's own identity and misattributed real commits,
        # and a CI checkout has no global identity to fall back on.
        # Repository-location variables are stripped for the same reason: a hook
        # that exported GIT_DIR would make these commands target the outer repo.
        env = {
            key: value
            for key, value in os.environ.items()
            if not key.startswith("GIT_") or key in {"GIT_CONFIG_GLOBAL", "GIT_CONFIG_SYSTEM"}
        }
        subprocess.run(
            [
                "git",
                "-c", "user.email=gate@example.invalid",
                "-c", "user.name=Gate Tests",
                *args,
            ],
            cwd=root,
            env=env,
            check=True,
            capture_output=True,
        )

    def _seed_repo(self, root: Path) -> None:
        self._git(root, "init", "-q")
        (root / "seed.txt").write_text("seed\n")
        self._git(root, "add", "seed.txt")
        # Inline identity: a persisted `git config` here once leaked into the real
        # repository and misattributed commits.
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
