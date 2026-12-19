#!/usr/bin/env python3
"""Tests for the ADR-0092 fail-closed CI change-scope classifier."""

from __future__ import annotations

import importlib.util
import json
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

SCRIPTS = Path(__file__).resolve().parents[1] / "scripts"


def load_module():
    name = "melodee_ci_scope"
    spec = importlib.util.spec_from_file_location(name, SCRIPTS / "ci_scope.py")
    module = importlib.util.module_from_spec(spec)
    assert spec.loader is not None
    sys.modules[name] = module
    try:
        spec.loader.exec_module(module)
    finally:
        sys.modules.pop(name, None)
    return module


class CiScopeTestCase(unittest.TestCase):
    def setUp(self):
        self.scope = load_module()

    def assert_scope(self, files, expected, *, full=False):
        result = self.scope.classify(files)
        self.assertEqual(result.full, full, result.reasons)
        for key, value in expected.items():
            self.assertEqual(getattr(result, key), value, f"{key}: {result.reasons}")
        return result

    def test_empty_input_fails_closed_to_full_matrix(self):
        result = self.assert_scope([], {
            "api": True, "admin_ui": True, "auth_ui": True, "cli": True,
            "distribution": True, "website": True, "contract": False, "lock": False,
        }, full=True)
        self.assertIn("fail closed", " ".join(result.reasons))

    def test_unknown_path_fails_closed_to_full_matrix(self):
        result = self.assert_scope(["compose.dev.yaml"], {
            "api": True, "admin_ui": True, "auth_ui": True, "cli": True,
            "distribution": True, "website": True, "contract": False, "lock": False,
        }, full=True)
        self.assertTrue(any("unclassified" in reason for reason in result.reasons))

    def test_trusted_ci_tooling_always_forces_full_matrix(self):
        for path in (".github/workflows/api.yml", "scripts/contracts.py", "scripts/ci_scope.py"):
            with self.subTest(path=path):
                self.assert_scope([path], {
                    "api": True, "admin_ui": True, "auth_ui": True, "cli": True,
                    "distribution": True, "website": True, "contract": False, "lock": False,
                }, full=True)

    def test_api_source_change_runs_only_api_and_distribution(self):
        self.assert_scope(["api/src/http/api/mod.rs"], {
            "api": True, "admin_ui": False, "auth_ui": False, "cli": False,
            "distribution": True, "website": False, "contract": False, "lock": False,
        })

    def test_shared_metadata_crate_change_runs_both_consumers(self):
        self.assert_scope(["shared/melodee-metadata/src/parser.rs"], {
            "api": True, "admin_ui": False, "auth_ui": False, "cli": True,
            "distribution": True, "website": False, "contract": False, "lock": False,
        })

    def test_component_source_tests_and_build_files_run_full_component_gate(self):
        for component, field in (
            ("api", "api"), ("admin-ui", "admin_ui"),
            ("auth-ui", "auth_ui"), ("cli", "cli"),
        ):
            with self.subTest(component=component):
                for suffix in ("src/main.rs", "tests/smoke.rs", "Cargo.toml", "package.json"):
                    with self.subTest(suffix=suffix):
                        files = [f"{component}/{suffix}"]
                        expected = {
                            "api": False, "admin_ui": False, "auth_ui": False,
                            "cli": False, "distribution": True, "website": False,
                            "contract": False, "lock": False,
                        }
                        expected[field] = True
                        self.assert_scope(files, expected)

    def test_authoritative_contract_artifact_change_requires_all_consumer_contracts(self):
        self.assert_scope(["api/openapi/v1/openapi.json"], {
            "api": False, "admin_ui": False, "auth_ui": False, "cli": False,
            "distribution": True, "website": True,
            "contract": True, "contract_api": True,
            "contract_admin_ui": True, "contract_auth_ui": True,
            "contract_cli": True, "lock": False,
        })

    def test_generated_consumer_change_is_contract_scoped_not_full_component(self):
        cases = [
            ("admin-ui/src/api/schema.d.ts", "contract_admin_ui", "admin_ui"),
            ("admin-ui/contracts/openapi/v1/openapi.json", "contract_admin_ui", "admin_ui"),
            ("auth-ui/src/api/schema.d.ts", "contract_auth_ui", "auth_ui"),
            ("cli/src/generated/operations.rs", "contract_cli", "cli"),
        ]
        for path, contract_field, _component_field in cases:
            with self.subTest(path=path):
                expected = {
                    "api": False, "admin_ui": False, "auth_ui": False, "cli": False,
                    "distribution": True, "website": False,
                    "contract": True, "contract_api": False,
                    "contract_admin_ui": False, "contract_auth_ui": False,
                    "contract_cli": False, "lock": False,
                }
                expected[contract_field] = True
                self.assert_scope([path], expected)

    def test_lock_only_change_runs_release_lock_gate_only(self):
        self.assert_scope(["versions.lock.json"], {
            "api": False, "admin_ui": False, "auth_ui": False, "cli": False,
            "distribution": False, "website": False, "contract": False,
            "lock": True,
        })

    def test_lock_with_other_changes_does_not_hide_the_other_scope(self):
        self.assert_scope(["versions.lock.json", "docs/operations.md"], {
            "api": False, "admin_ui": False, "auth_ui": False, "cli": False,
            "distribution": True, "website": True, "contract": False, "lock": False,
        })

    def test_component_docs_only_trigger_distribution_and_website(self):
        for path in ("api/README.md", "api/docs/development.md", "admin-ui/README.md",
                     "auth-ui/docs/foo.md", "cli/README.md"):
            with self.subTest(path=path):
                self.assert_scope([path], {
                    "api": False, "admin_ui": False, "auth_ui": False, "cli": False,
                    "distribution": True, "website": True, "contract": False, "lock": False,
                })

    def test_root_docs_trigger_distribution_and_website(self):
        for path in ("docs/operations.md", "design/ADR/0092-verified-tree-release-verification.md",
                     "README.md", "VERSION"):
            with self.subTest(path=path):
                self.assert_scope([path], {
                    "api": False, "admin_ui": False, "auth_ui": False, "cli": False,
                    "distribution": True, "website": ("VERSION" == path or path.startswith(("docs/", "design/"))),
                    "contract": False, "lock": False,
                })

    def test_website_source_runs_website_and_distribution(self):
        self.assert_scope(["website/src/pages/index.jsx"], {
            "api": False, "admin_ui": False, "auth_ui": False, "cli": False,
            "distribution": True, "website": True, "contract": False, "lock": False,
        })

    def test_github_outputs_use_underscore_keys(self):
        result = self.scope.classify(["versions.lock.json"])
        outputs = result.github_outputs()
        self.assertEqual(outputs["lock"], "true")
        self.assertEqual(outputs["admin_ui"], "false")
        self.assertEqual(outputs["contract_admin_ui"], "false")

    def test_cli_github_output_and_summary(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            output = root / "github-output.txt"
            summary = root / "summary.md"
            result = subprocess.run(
                [
                    sys.executable, str(SCRIPTS / "ci_scope.py"),
                    "--changed-file", "api/src/main.rs",
                    "--tree-sha", "e833ef0170e681f1152236fe941ff3bd3c79d4a4",
                    "--github-output", str(output),
                    "--summary", str(summary),
                    "--json",
                ],
                capture_output=True, text=True, check=False,
            )
            self.assertEqual(result.returncode, 0, result.stderr)
            decision = json.loads(result.stdout)
            self.assertTrue(decision["api"])
            self.assertFalse(decision["lock"])
            self.assertIn("api=true", output.read_text().splitlines())
            self.assertIn("Tested tree: `e833ef0170e681f1152236fe941ff3bd3c79d4a4`", summary.read_text())

    def test_cli_fails_closed_when_git_diff_is_unavailable(self):
        result = subprocess.run(
            [
                sys.executable, str(SCRIPTS / "ci_scope.py"),
                "--base", "deadbeef", "--head", "deadbeef", "--json",
            ],
            capture_output=True, text=True, check=False,
        )
        self.assertEqual(result.returncode, 0, result.stderr)
        decision = json.loads(result.stdout)
        self.assertTrue(decision["full"])
        self.assertTrue(any("classification failed" in reason for reason in decision["reasons"]))


if __name__ == "__main__":
    unittest.main()
