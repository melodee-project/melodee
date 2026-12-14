#!/usr/bin/env python3
"""Regression tests for `openapi-baseline.py` release metadata.

The tool used to stamp every release with the first-official-baseline wording
and to describe the previous contract as an internal development-era revision
that was "never published as a supported public API version". That was true for
the 1.9.0 re-baseline and false for every release after it: the published 1.11.0
`PROVENANCE.json` says `supportedPublicVersions: []` and calls the tagged,
deployed 1.10.0 contract never published. These tests run the tool against a
disposable copy of the real artifact and prove that:

* an increment release records a MINOR/PATCH release over the *published*
  previous contract, cites its governing ADR and lists the previous contract as
  supported;
* a baseline keeps the historical first-official wording;
* contradictory input, a missing or unknown ADR, a non-increasing version and a
  MAJOR are refused without writing anything;
* the functional contract surface is never changed.
"""

from __future__ import annotations

import contextlib
import hashlib
import importlib.util
import io
import json
import shutil
import sys
import tempfile
import unittest
from pathlib import Path

API = Path(__file__).resolve().parent.parent
REPOSITORY = API.parent
REVISION = "0" * 40


def load_tool(root: Path):
    name = "melodee_openapi_baseline"
    spec = importlib.util.spec_from_file_location(name, API / "scripts/openapi-baseline.py")
    module = importlib.util.module_from_spec(spec)
    assert spec.loader is not None
    sys.modules[name] = module
    try:
        spec.loader.exec_module(module)
    finally:
        sys.modules.pop(name, None)
    module.ROOT = root
    module.ARTIFACT = root / "openapi/v1/openapi.json"
    module.PROVENANCE = root / "openapi/v1/PROVENANCE.json"
    module.ADR_DIR = REPOSITORY / "design/ADR"
    module.git_revision = lambda ref="HEAD": REVISION
    return module


class OpenApiBaselineTests(unittest.TestCase):
    def setUp(self):
        self.temporary = tempfile.TemporaryDirectory()
        self.addCleanup(self.temporary.cleanup)
        self.root = Path(self.temporary.name)
        (self.root / "openapi/v1").mkdir(parents=True)
        for name in ("openapi.json", "PROVENANCE.json"):
            shutil.copy2(API / "openapi/v1" / name, self.root / "openapi/v1" / name)
        self.tool = load_tool(self.root)
        self.original = self.artifact_bytes()

    # helpers -----------------------------------------------------------------
    def artifact_bytes(self) -> bytes:
        return self.tool.ARTIFACT.read_bytes()

    def run_tool(self, *arguments: str) -> str:
        output = io.StringIO()
        with contextlib.redirect_stdout(output):
            self.tool.main(list(arguments))
        return output.getvalue()

    def refuse(self, *arguments: str) -> str:
        with self.assertRaises(self.tool.Refusal) as caught:
            self.run_tool(*arguments)
        return str(caught.exception)

    def artifact(self) -> dict:
        return json.loads(self.artifact_bytes())

    def provenance(self) -> dict:
        return json.loads(self.tool.PROVENANCE.read_text(encoding="utf-8"))

    def functional(self, document: dict) -> dict:
        return self.tool.functional_surface(document)

    # increments --------------------------------------------------------------
    def test_minor_increment_records_a_release_over_the_published_contract(self):
        self.run_tool(
            "--release-kind",
            "increment",
            "--version",
            "1.12.0",
            "--adr",
            "ADR-0086",
            "--adr",
            "ADR-0087",
            "--apply",
        )
        document, provenance = self.artifact(), self.provenance()
        self.assertEqual(document["info"]["version"], "1.12.0")
        description = document["info"]["description"]
        self.assertIn(
            "Release 1.12.0: a MINOR release over the published 1.11.0 contract", description
        )
        self.assertIn("backward-compatible additions", description)
        self.assertIn("governing records: ADR-0086, ADR-0087", description)
        self.assertNotIn("first official", description)
        self.assertNotIn("never a supported", description.split("Development-era")[0])
        self.assertEqual(provenance["releaseKind"], "increment")
        self.assertEqual(provenance["increment"], "MINOR")
        self.assertEqual(provenance["supportedPublicVersions"], ["1.11.0"])
        self.assertEqual(provenance["previousArtifact"]["contractVersion"], "1.11.0")
        self.assertIn("published release contract", provenance["previousArtifact"]["status"])
        self.assertIn(
            "1.12.0 is a MINOR release over the published 1.11.0 contract", provenance["note"]
        )
        self.assertEqual(
            provenance["artifactSha256"], hashlib.sha256(self.artifact_bytes()).hexdigest()
        )
        self.assertEqual(provenance["artifactBytes"], len(self.artifact_bytes()))
        self.assertEqual(
            document["x-melodee-contract-provenance"]["previousArtifactVersion"], "1.11.0"
        )

    def test_patch_increment_is_derived_from_the_version_numbers(self):
        self.run_tool(
            "--release-kind", "increment", "--version", "1.11.1", "--adr", "ADR-0075", "--apply"
        )
        self.assertEqual(self.provenance()["increment"], "PATCH")
        self.assertIn(
            "a PATCH release over the published 1.11.0 contract",
            self.artifact()["info"]["description"],
        )
        self.assertIn("backward-compatible corrections", self.artifact()["info"]["description"])

    def test_functional_surface_is_unchanged_by_an_increment(self):
        before = self.functional(json.loads(self.original))
        self.run_tool(
            "--release-kind", "increment", "--version", "1.12.0", "--adr", "ADR-0086", "--apply"
        )
        self.assertEqual(self.functional(self.artifact()), before)

    def test_dry_run_writes_nothing(self):
        self.run_tool("--release-kind", "increment", "--version", "1.12.0", "--adr", "ADR-0086")
        self.assertEqual(self.artifact_bytes(), self.original)
        self.assertIn(
            "dry run",
            self.run_tool(
                "--release-kind", "increment", "--version", "1.12.0", "--adr", "ADR-0086"
            ),
        )

    # baseline ----------------------------------------------------------------
    def test_baseline_keeps_the_first_official_wording(self):
        self.run_tool(
            "--release-kind",
            "baseline",
            "--version",
            "1.12.0",
            "--previous-version",
            "1.8.0",
            "--previous-digest",
            "f" * 64,
            "--apply",
        )
        document, provenance = self.artifact(), self.provenance()
        self.assertIn(
            "Release baseline 1.12.0: the first official API and application release baseline",
            document["info"]["description"],
        )
        self.assertEqual(provenance["releaseKind"], "baseline")
        self.assertIsNone(provenance["increment"])
        self.assertEqual(provenance["supportedPublicVersions"], [])
        self.assertEqual(provenance["previousArtifact"]["contractVersion"], "1.8.0")
        self.assertIn("never published", provenance["previousArtifact"]["status"])
        self.assertIn("first official API and application release baseline", provenance["note"])

    # refusals ----------------------------------------------------------------
    def test_an_increment_must_not_call_the_previous_contract_unpublished(self):
        message = self.refuse(
            "--release-kind",
            "increment",
            "--version",
            "1.12.0",
            "--adr",
            "ADR-0086",
            "--previous-status",
            "internal development-era revision; never published",
        )
        self.assertIn("must not describe it as never published", message)
        self.assertEqual(self.artifact_bytes(), self.original)

    def test_a_baseline_must_not_describe_a_published_previous_contract(self):
        message = self.refuse(
            "--release-kind",
            "baseline",
            "--version",
            "1.12.0",
            "--previous-status",
            "published release contract",
        )
        self.assertIn("--release-kind increment", message)

    def test_an_increment_requires_a_cited_adr(self):
        message = self.refuse("--release-kind", "increment", "--version", "1.12.0")
        self.assertIn("requires at least one --adr", message)
        message = self.refuse("--release-kind", "increment", "--version", "1.12.0", "--adr", "86")
        self.assertIn("not a canonical identifier", message)
        message = self.refuse(
            "--release-kind", "increment", "--version", "1.12.0", "--adr", "ADR-9999"
        )
        self.assertIn("has no record in design/ADR/", message)
        self.assertEqual(self.artifact_bytes(), self.original)

    def test_an_increment_must_increase_and_stay_within_the_url_major(self):
        for version in ("1.11.0", "1.10.0", "0.99.0"):
            with self.subTest(version=version):
                message = self.refuse(
                    "--release-kind", "increment", "--version", version, "--adr", "ADR-0086"
                )
                self.assertIn("numerically higher", message)
        message = self.refuse(
            "--release-kind", "increment", "--version", "2.0.0", "--adr", "ADR-0086"
        )
        self.assertIn("MAJOR increment requires a new URL major", message)
        self.assertEqual(self.artifact_bytes(), self.original)

    def test_a_modified_functional_surface_is_refused(self):
        # Inject a functional change after the "before" snapshot is taken: the
        # tool must refuse to write rather than publish a changed /api/v1 surface
        # under a release-metadata label.
        original_functional_surface = self.tool.functional_surface
        state = {"calls": 0}

        def drifting_surface(document):
            state["calls"] += 1
            surface = dict(original_functional_surface(document))
            if state["calls"] > 1:
                surface["paths"] = {**surface["paths"], "/api/v1/injected": {}}
            return surface

        self.tool.functional_surface = drifting_surface
        message = self.refuse(
            "--release-kind", "increment", "--version", "1.12.0", "--adr", "ADR-0086"
        )
        self.assertIn("changed the functional contract surface", message)
        self.assertEqual(self.artifact_bytes(), self.original)

    def test_the_release_kind_is_required(self):
        with contextlib.redirect_stderr(io.StringIO()), self.assertRaises(SystemExit) as caught:
            self.run_tool("--version", "1.12.0")
        self.assertEqual(caught.exception.code, 2)
        self.assertEqual(self.artifact_bytes(), self.original)


class CurrentArtifactTests(unittest.TestCase):
    """The checked-in artifact is generated by this tool; keep it loadable."""

    def test_current_artifact_round_trips_as_a_dry_run(self):
        tool = load_tool(API)
        output = io.StringIO()
        with contextlib.redirect_stdout(output):
            tool.main(["--release-kind", "increment", "--version", "1.99.0", "--adr", "ADR-0086"])
        plan = json.loads(output.getvalue().split("\n}\n", 1)[0] + "\n}")
        self.assertEqual(plan["releaseKind"], "increment")
        self.assertEqual(plan["oldSha256"], hashlib.sha256(tool.ARTIFACT.read_bytes()).hexdigest())
        self.assertFalse(plan["apply"])
        self.assertTrue(tool.ARTIFACT.exists())


if __name__ == "__main__":
    suite = unittest.defaultTestLoader.loadTestsFromModule(sys.modules[__name__])
    program = unittest.TextTestRunner(stream=sys.stderr, verbosity=1)
    result = program.run(suite)
    print(
        f"openapi-baseline: {'PASS' if result.wasSuccessful() else 'FAIL'}: "
        f"{result.testsRun} release-metadata tests, {len(result.failures)} failed, "
        f"{len(result.errors)} errored"
    )
    sys.exit(0 if result.wasSuccessful() else 1)
