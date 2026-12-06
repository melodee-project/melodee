"""Bounded advisory-retrieval retry policy regression tests (QW-07).

The mandatory security verdict must distinguish a transient advisory database
outage from a confirmed vulnerability/yanked crate and from an unexpected tool
failure. Only the first is retried, at most three total attempts.
"""

import importlib.util
import sys
import unittest
from pathlib import Path
from types import SimpleNamespace
from unittest import mock

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "scripts"))


def load_cli_gate():
    path = ROOT / "cli/scripts/do-prechecks.py"
    name = "melodee_cli_gate"
    spec = importlib.util.spec_from_file_location(name, path)
    module = importlib.util.module_from_spec(spec)
    assert spec.loader is not None
    # Register before executing so dataclasses can resolve string annotations
    # through sys.modules[cls.__module__] on CPython 3.11/3.13.
    sys.modules[name] = module
    try:
        spec.loader.exec_module(module)
    finally:
        sys.modules.pop(name, None)
    return module


def result(code, output):
    return SimpleNamespace(returncode=code, stdout=output, stderr="")


class AdvisoryRetryTests(unittest.TestCase):
    def setUp(self):
        self.gate = load_cli_gate()

    def run_with(self, results):
        calls = []

        def fake_run(command, **_kwargs):
            calls.append(command)
            return results[min(len(calls) - 1, len(results) - 1)]

        with mock.patch.object(self.gate, "run_command", side_effect=fake_run), \
                mock.patch.object(self.gate.time, "sleep"):
            try:
                detail = self.gate.advisories()
                error = None
            except ValueError as exc:
                detail, error = None, str(exc)
        return detail, error, calls

    def test_immediate_success(self):
        detail, error, calls = self.run_with([result(0, "advisories ok")])
        self.assertIsNone(error)
        self.assertIn("no known advisories", detail)
        self.assertEqual(len(calls), 1)

    def test_transient_failure_then_success(self):
        detail, error, calls = self.run_with([
            result(1, "failed to fetch advisory database: connection reset"),
            result(0, "advisories ok"),
        ])
        self.assertIsNone(error)
        self.assertIn("after 2 attempt(s)", detail)
        self.assertEqual(len(calls), 2)

    def test_persistent_transient_failure_is_a_coverage_gap(self):
        detail, error, calls = self.run_with([
            result(1, "could not resolve host: github.com"),
        ])
        self.assertIsNone(detail)
        self.assertIn("after 3 attempts", error)
        self.assertIn("no current advisory coverage", error)
        self.assertEqual(len(calls), 3)

    def test_confirmed_vulnerability_is_not_retried(self):
        detail, error, calls = self.run_with([
            result(1, "error[vulnerability]: RUSTSEC-2026-0001 affects foo"),
        ])
        self.assertIsNone(detail)
        self.assertIn("known advisory", error)
        self.assertEqual(len(calls), 1)

    def test_confirmed_yanked_crate_is_not_retried(self):
        detail, error, calls = self.run_with([
            result(1, "error[yanked]: detected yanked crate foo v1.2.3"),
        ])
        self.assertIsNone(detail)
        self.assertIn("known advisory", error)
        self.assertEqual(len(calls), 1)

    def test_unexpected_tool_failure_is_not_treated_as_network(self):
        detail, error, calls = self.run_with([
            result(1, "failed to parse cargo metadata"),
        ])
        self.assertIsNone(detail)
        self.assertIn("non-network", error)
        self.assertEqual(len(calls), 1)


if __name__ == "__main__":
    unittest.main()
