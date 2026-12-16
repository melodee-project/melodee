#!/usr/bin/env python3
"""Tests for the ADR-0092 verified-tree reuse decision."""

from __future__ import annotations

import importlib.util
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

SCRIPTS = Path(__file__).resolve().parents[1] / "scripts"


def load_module():
    name = "melodee_verify_verified_tree"
    spec = importlib.util.spec_from_file_location(name, SCRIPTS / "verify_verified_tree.py")
    module = importlib.util.module_from_spec(spec)
    assert spec.loader is not None
    sys.modules[name] = module
    try:
        spec.loader.exec_module(module)
    finally:
        sys.modules.pop(name, None)
    return module


REPO = "melodee-project/melodee"
PUSHED = "a" * 40
PR_HEAD = "b" * 40
TREE = "c" * 40


def pr_record():
    return {
        "number": 78,
        "state": "closed",
        "merged_at": "2026-12-16T18:02:28Z",
        "merge_commit_sha": PUSHED,
        "head": {"sha": PR_HEAD},
    }


def run_record(path, *, event="pull_request", status="completed", conclusion="success",
               head_sha=PR_HEAD, repo=REPO, head_repo=REPO):
    return {
        "path": path,
        "event": event,
        "head_sha": head_sha,
        "status": status,
        "conclusion": conclusion,
        "repository": {"full_name": repo},
        "head_repository": {"full_name": head_repo},
    }


class VerifiedTreeDecisionTests(unittest.TestCase):
    def setUp(self):
        self.mod = load_module()

    def assess(self, **overrides):
        kwargs = {
            "repository": REPO,
            "pushed_sha": PUSHED,
            "pulled_requests": [pr_record()],
            "main_tree_sha": TREE,
            "pr_head_tree_sha": TREE,
            "changed_files": ["api/src/main.rs"],
            "workflow_runs": [
                run_record(".github/workflows/pr-gate.yml"),
                run_record(".github/workflows/analysis.yml"),
            ],
        }
        kwargs.update(overrides)
        return self.mod.assess_reuse(**kwargs)

    def test_identical_tree_with_trusted_successful_runs_is_reused(self):
        reuse, reasons = self.assess()
        self.assertTrue(reuse, reasons)
        self.assertTrue(any("reused PR verification" in reason for reason in reasons))

    def test_tree_mismatch_forces_full_matrix(self):
        reuse, reasons = self.assess(pr_head_tree_sha="d" * 40)
        self.assertFalse(reuse)
        self.assertTrue(any("tree mismatch" in reason for reason in reasons))

    def test_missing_merged_pr_forces_full_matrix(self):
        for prs in ([], [dict(pr_record(), merge_commit_sha="e" * 40)],
                    [pr_record(), dict(pr_record(), number=79)]):
            with self.subTest(prs=len(prs)):
                reuse, reasons = self.assess(pulled_requests=prs)
                self.assertFalse(reuse)
                self.assertTrue(any("exactly one merged PR" in reason for reason in reasons))

    def test_pr_modifying_trusted_tooling_forces_full_matrix(self):
        for path in (".github/workflows/pr-gate.yml", "scripts/ci_scope.py", "scripts/release_lock.py"):
            with self.subTest(path=path):
                reuse, reasons = self.assess(changed_files=["api/src/main.rs", path])
                self.assertFalse(reuse)
                self.assertTrue(any("trusted CI/release tooling" in reason for reason in reasons))

    def test_missing_pr_gate_run_forces_full_matrix(self):
        reuse, reasons = self.assess(workflow_runs=[run_record(".github/workflows/analysis.yml")])
        self.assertFalse(reuse)
        self.assertTrue(any("missing successful trusted PR verification" in reason for reason in reasons))

    def test_missing_analysis_run_forces_full_matrix(self):
        reuse, reasons = self.assess(workflow_runs=[run_record(".github/workflows/pr-gate.yml")])
        self.assertFalse(reuse)
        self.assertIn(".github/workflows/analysis.yml", " ".join(reasons))

    def test_untrusted_workflow_run_forces_full_matrix(self):
        reuse, reasons = self.assess(workflow_runs=[
            run_record(".github/workflows/pr-gate.yml"),
            run_record(".github/workflows/analysis.yml"),
            run_record(".github/workflows/api.yml"),
        ])
        self.assertFalse(reuse)
        self.assertTrue(any("untrusted workflow path" in reason for reason in reasons))

    def test_failed_cancelled_or_pending_run_forces_full_matrix(self):
        for status, conclusion in (
            ("completed", "failure"),
            ("completed", "cancelled"),
            ("completed", "timed_out"),
            ("in_progress", None),
        ):
            with self.subTest(status=status, conclusion=conclusion):
                reuse, reasons = self.assess(workflow_runs=[
                    run_record(".github/workflows/pr-gate.yml", status=status, conclusion=conclusion),
                    run_record(".github/workflows/analysis.yml"),
                ])
                self.assertFalse(reuse)
                self.assertTrue(any("was" in reason for reason in reasons))

    def test_wrong_head_sha_or_foreign_repository_forces_full_matrix(self):
        reuse, reasons = self.assess(workflow_runs=[
            run_record(".github/workflows/pr-gate.yml", head_sha="f" * 40),
            run_record(".github/workflows/analysis.yml"),
        ])
        self.assertFalse(reuse)
        self.assertTrue(any("head_sha" in reason for reason in reasons))
        reuse, reasons = self.assess(workflow_runs=[
            run_record(".github/workflows/pr-gate.yml", head_repo="other/repo"),
            run_record(".github/workflows/analysis.yml"),
        ])
        self.assertFalse(reuse)
        self.assertTrue(any("foreign repository" in reason for reason in reasons))

    def test_non_pr_runs_are_ignored_for_pr_reuse(self):
        reuse, reasons = self.assess(workflow_runs=[
            run_record(".github/workflows/pr-gate.yml"),
            run_record(".github/workflows/analysis.yml"),
            run_record(".github/workflows/api.yml", event="workflow_dispatch", status="completed",
                       conclusion="failure"),
        ])
        self.assertTrue(reuse, reasons)


class FakeClient:
    def __init__(self, payloads, lists=None):
        self.payloads = payloads
        self.lists = lists or {}

    def get(self, path, params=None):
        if path not in self.payloads:
            raise AssertionError(f"unexpected get {path} {params}")
        return self.payloads[path]

    def paginate(self, path, key, params=None):
        if path not in self.lists:
            raise AssertionError(f"unexpected paginate {path}")
        return self.lists[path]


class VerifyOrchestrationTests(unittest.TestCase):
    def setUp(self):
        self.mod = load_module()

    def test_verify_collects_pr_tree_files_and_runs(self):
        client = FakeClient(
            payloads={
                f"commits/{PUSHED}/pulls": [pr_record()],
                f"git/commits/{PUSHED}": {"tree": {"sha": TREE}},
                f"git/commits/{PR_HEAD}": {"tree": {"sha": TREE}},
            },
            lists={
                "pulls/78/files": [{"filename": "api/src/main.rs"}],
                "actions/runs": [
                    run_record(".github/workflows/pr-gate.yml"),
                    run_record(".github/workflows/analysis.yml"),
                ],
            },
        )
        reuse, reasons = self.mod.verify(client, REPO, PUSHED)
        self.assertTrue(reuse, reasons)

    def test_api_error_fails_closed_in_cli(self):
        with tempfile.TemporaryDirectory() as temporary:
            output = Path(temporary) / "github-output.txt"
            summary = Path(temporary) / "summary.md"
            result = subprocess.run(
                [
                    sys.executable, str(SCRIPTS / "verify_verified_tree.py"),
                    "--api-url", "http://127.0.0.1:1",
                    "--repository", REPO,
                    "--sha", PUSHED,
                    "--token", "test-token",
                    "--github-output", str(output),
                    "--summary", str(summary),
                ],
                capture_output=True, text=True, check=False,
            )
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertIn("reuse=false", output.read_text().splitlines())
            self.assertIn("failed closed", summary.read_text())


if __name__ == "__main__":
    unittest.main()
