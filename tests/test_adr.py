"""Positive and negative tests for the mandatory ADR governance validator.

The policy in ``design/ADR/README.md`` requires the validator to reject nested
folders, incorrect casing, duplicate IDs, invalid statuses, missing approval,
broken references, stale indexes, forbidden lifecycle transitions and
substantive changes to established decisions. These tests exercise each rule
against synthetic trees; the last test runs the validator against the real
repository so the migration itself stays compliant.
"""
from __future__ import annotations

import json
import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

SCRIPTS = Path(__file__).resolve().parents[1] / "scripts"
REPOSITORY = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(SCRIPTS))

import adr  # noqa: E402

APPROVAL = {
    "decision_authority": "Project owner",
    "decision_reference": "Owner decision recorded in the test fixture.",
    "status_authority": "Project owner",
    "status_reference": "Owner decision recorded in the test fixture.",
}

TEMPLATE = (REPOSITORY / "design/ADR/0000-template.md").read_text(encoding="utf-8")


def adr_text(
    adr_id: str = "ADR-0001",
    title: str = "Example decision one",
    status: str = "Accepted",
    decision: str = "The API owns the example boundary and MUST enforce it.",
    *,
    approved: bool = True,
    date_accepted: str | None = "2026-12-01",
    extra_front: dict | None = None,
    omit_section: int | None = None,
    placeholder: str | None = None,
) -> str:
    number = adr_id.split("-")[1]
    front = {
        "id": adr_id,
        "title": title,
        "status": status,
        "record_kind": "decision",
        "scope": "component",
        "components": ["api"],
        "categories": ["example"],
        "summary": "A short example summary for the ADR index.",
        "date_recorded": "2026-12-01",
        "date_proposed": "2026-12-01",
        "date_accepted": date_accepted if status == "Accepted" else None,
        "date_rejected": None,
        "date_superseded": None,
        "decision_authority": None,
        "decision_reference": None,
        "status_authority": None,
        "status_reference": None,
        "supersedes": [],
        "superseded_by": [],
        "amends": [],
        "amended_by": [],
        "refines": [],
        "related_adrs": [],
        "legacy_ids": [],
        "qualification": "Test fixture qualification.",
    }
    if status == "Accepted" and approved:
        front.update(APPROVAL)
    elif status == "Accepted":
        front["date_accepted"] = None
    if status == "Rejected":
        front["date_rejected"] = "2026-12-02"
        front["decision_authority"] = None
        front["decision_reference"] = None
        front["status_authority"] = "Project owner"
        front["status_reference"] = "Owner rejection recorded in the test fixture."
    if status == "Superseded":
        front["date_superseded"] = "2026-12-03"
        front["superseded_by"] = ["ADR-0002"]
    if extra_front:
        front.update(extra_front)

    def scalar(value):
        if value is None:
            return "null"
        if isinstance(value, list):
            return "[]" if not value else None
        return json.dumps(value)

    lines = ["---"]
    for key, value in front.items():
        if isinstance(value, list) and value:
            lines.append(f"{key}:")
            lines.extend(f"  - {item}" for item in value)
        else:
            lines.append(f"{key}: {scalar(value)}")
    lines.append("---")
    lines.append("")
    lines.append(f"# {adr_id.replace('-', ' ')} — {title}")
    lines.append("")
    sections = {
        1: "The problem is substantive and the decision is necessary now. " + (placeholder or ""),
        2: "| Requirement or constraint | Source/reference | Impact on this decision |\n"
           "|---|---|---|\n| R01 | test requirement | bounds the decision |",
        3: "| Alternative | Advantages | Disadvantages and risks | Disposition |\n"
           "|---|---|---|---|\n| Keep current behavior | cheap | does not solve the problem | rejected |",
        4: decision,
        5: "The recorded rationale is that the chosen boundary satisfies the requirement.",
        6: f"| Constraint ID | Required or prohibited behavior | Verification reference |\n"
           f"|---|---|---|\n| {adr_id}-C01 | The system MUST enforce the example boundary. | V01 |",
        7: "### Positive consequences\n\nA clear boundary.\n\n"
           "### Negative consequences and risks\n\nAdditional implementation work.\n\n"
           "### Compatibility and product behavior\n\nNo incompatible change is authorized.",
        8: "No credential or private data is introduced by this example decision.",
        9: "The decision has no significant runtime performance cost.",
        10: "Implementation is additive; recovery uses the existing mechanism.",
        11: "| Verification ID | Constraint(s) | Test/check or review method | Expected result | Evidence/status |\n"
            "|---|---|---|---|---|\n| V01 | C01 | Review the implementation | Boundary is enforced | Planned |",
        12: "| Relationship | Reference | Explanation |\n"
            "|---|---|---|\n| Related | [README](README.md) | Policy reference |",
        13: "| Date | Event | Authority | Reference / explanation |\n"
            "|---|---|---|---|\n| 2026-12-01 | Accepted | Project owner | Test fixture |",
        14: "This is not an as-built reconstruction. No unresolved decision remains.",
    }
    for number, text in sections.items():
        if number == omit_section:
            continue
        lines.extend(["", f"## {number}. {adr.SECTION_TITLES[number]}", "", text])
    return "\n".join(lines) + "\n"


def write_index(root: Path, rows: list[tuple[str, str, str, str, str]]) -> None:
    body = [
        "# ADR repository",
        "",
        "<!-- ADR-INDEX:BEGIN -->",
        "| ADR | Title | Status | Scope / qualification |",
        "|---|---|---|---|",
    ]
    for adr_id, link, title, status, qualification in rows:
        body.append(f"| [{adr_id}]({link}) | {title} | {status} | {qualification} |")
    body.append("<!-- ADR-INDEX:END -->")
    (root / "design/ADR/README.md").write_text("\n".join(body) + "\n", encoding="utf-8")


def write_exceptions(root: Path, exceptions: list[dict] | None = None) -> None:
    path = root / "design/evidence/adr-migration/legacy-exceptions.json"
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps({"version": 1, "exceptions": exceptions or []}, indent=2) + "\n",
                    encoding="utf-8")


def write_crosswalk(root: Path, records: list[dict] | None = None) -> None:
    path = root / "design/evidence/adr-migration/crosswalk.json"
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps({"version": 1, "records": records or []}, indent=2) + "\n",
                    encoding="utf-8")


def write_valid_tree(root: Path) -> None:
    (root / "design/ADR").mkdir(parents=True)
    (root / "design/evidence/adr-migration").mkdir(parents=True)
    (root / "design/ADR/0000-template.md").write_text(TEMPLATE, encoding="utf-8")
    (root / "design/ADR/0001-example-one.md").write_text(
        adr_text("ADR-0001", "Example decision one", "Accepted"), encoding="utf-8"
    )
    (root / "design/ADR/0002-example-two.md").write_text(
        adr_text("ADR-0002", "Example decision two", "Accepted"), encoding="utf-8"
    )
    write_index(root, [
        ("ADR-0001", "0001-example-one.md", "Example decision one", "Accepted", "component; api; fixture"),
        ("ADR-0002", "0002-example-two.md", "Example decision two", "Accepted", "component; api; fixture"),
    ])
    write_exceptions(root)
    write_crosswalk(root)
    (root / "AGENTS.md").write_text(
        "# Test instructions\n\nRead design/ADR/README.md and design/ADR/0000-template.md before work.\n",
        encoding="utf-8",
    )
    for component in ("api", "admin-ui", "auth-ui", "cli", "website"):
        (root / component).mkdir(parents=True, exist_ok=True)
        (root / component / "AGENTS.md").write_text(
            f"# {component} instructions\n\nRead design/ADR/README.md before work.\n",
            encoding="utf-8",
        )


def findings(root: Path, **kwargs) -> list[str]:
    return adr.check_repository(root, **kwargs)["errors"]


class ValidatorPositiveTests(unittest.TestCase):
    def test_valid_fixture_passes(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            write_valid_tree(root)
            self.assertEqual(findings(root, no_git=True), [])

    def test_qualified_legacy_exception_passes(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            write_valid_tree(root)
            (root / "design/ADR/0001-example-one.md").write_text(
                adr_text("ADR-0001", "Example decision one", "Accepted", approved=False),
                encoding="utf-8",
            )
            write_exceptions(root, [{
                "adr": "ADR-0001",
                "missing": ["date_accepted", "decision_authority", "decision_reference",
                            "status_authority", "status_reference"],
                "reason": "Historical approval evidence was not preserved.",
                "resolution": "Owner supplies the historical artifact.",
            }])
            self.assertEqual(findings(root, no_git=True), [])


class ValidatorNegativeTests(unittest.TestCase):
    def setUp(self):
        self.temporary = tempfile.TemporaryDirectory()
        self.root = Path(self.temporary.name)
        write_valid_tree(self.root)

    def tearDown(self):
        self.temporary.cleanup()

    def assert_fails(self, fragment: str):
        result = findings(self.root, no_git=True)
        self.assertTrue(any(fragment in error for error in result),
                        f"expected a finding containing {fragment!r}; got {result}")

    def test_nested_folder_fails(self):
        nested = self.root / "design/ADR/api"
        nested.mkdir()
        (nested / "0003-nested.md").write_text(adr_text("ADR-0003"), encoding="utf-8")
        self.assert_fails("subdirectories are prohibited")

    def test_lowercase_directory_fails(self):
        os.rename(self.root / "design/ADR", self.root / "design/adr")
        self.assert_fails("directory name must be uppercase")

    def test_duplicate_id_fails(self):
        (self.root / "design/ADR/0003-other.md").write_text(
            adr_text("ADR-0001", "Example decision one"), encoding="utf-8"
        )
        self.assert_fails("duplicate ADR id ADR-0001")

    def test_malformed_filename_fails(self):
        (self.root / "design/ADR/3-bad.md").write_text(adr_text("ADR-0003", "Bad"), encoding="utf-8")
        self.assert_fails("filename must match")

    def test_invalid_status_fails(self):
        (self.root / "design/ADR/0001-example-one.md").write_text(
            adr_text("ADR-0001", "Example decision one", "Approved"), encoding="utf-8"
        )
        self.assert_fails("status must be one of")

    def test_missing_approval_fails(self):
        (self.root / "design/ADR/0001-example-one.md").write_text(
            adr_text("ADR-0001", "Example decision one", "Accepted", approved=False),
            encoding="utf-8",
        )
        self.assert_fails("missing approval evidence field")

    def test_broken_reference_fails(self):
        (self.root / "design/ADR/0002-example-two.md").write_text(
            adr_text("ADR-0002", "Example decision two", extra_front={"related_adrs": ["ADR-9999"]}),
            encoding="utf-8",
        )
        self.assert_fails("unresolved ADR ADR-9999")

    def test_stale_index_status_fails(self):
        write_index(self.root, [
            ("ADR-0001", "0001-example-one.md", "Example decision one", "Proposed", "component; api; fixture"),
            ("ADR-0002", "0002-example-two.md", "Example decision two", "Accepted", "component; api; fixture"),
        ])
        self.assert_fails("status 'Proposed' does not match")

    def test_missing_index_entry_fails(self):
        write_index(self.root, [
            ("ADR-0001", "0001-example-one.md", "Example decision one", "Accepted", "component; api; fixture"),
        ])
        self.assert_fails("missing index entry for ADR-0002")

    def test_index_order_fails(self):
        write_index(self.root, [
            ("ADR-0002", "0002-example-two.md", "Example decision two", "Accepted", "component; api; fixture"),
            ("ADR-0001", "0001-example-one.md", "Example decision one", "Accepted", "component; api; fixture"),
        ])
        self.assert_fails("ordered numerically")

    def test_forbidden_transition_fails(self):
        (self.root / "design/ADR/0001-example-one.md").write_text(
            adr_text("ADR-0001", "Example decision one", "Proposed",
                     date_accepted="2026-12-01", extra_front={
                         "date_accepted": "2026-12-01", "decision_authority": "Project owner",
                         "decision_reference": "fixture", "status_authority": "Project owner",
                         "status_reference": "fixture"}),
            encoding="utf-8",
        )
        self.assert_fails("Proposed ADRs must not set date_accepted")

    def test_reserved_0000_fails(self):
        (self.root / "design/ADR/0000-real.md").write_text(
            adr_text("ADR-0000", "Real record", "Proposed", date_accepted=None), encoding="utf-8"
        )
        self.assert_fails("identifier 0000 is reserved")

    def test_missing_section_fails(self):
        (self.root / "design/ADR/0001-example-one.md").write_text(
            adr_text("ADR-0001", "Example decision one", omit_section=9), encoding="utf-8"
        )
        self.assert_fails("missing body section 9")

    def test_placeholder_fails(self):
        (self.root / "design/ADR/0001-example-one.md").write_text(
            adr_text("ADR-0001", "Example decision one", placeholder="ADR-NNNN"), encoding="utf-8"
        )
        self.assert_fails("unresolved template placeholder")

    def test_component_scope_requires_one_component(self):
        (self.root / "design/ADR/0001-example-one.md").write_text(
            adr_text("ADR-0001", "Example decision one", extra_front={"components": ["api", "cli"]}),
            encoding="utf-8",
        )
        self.assert_fails("component-scoped ADRs must name exactly one component")

    def test_obsolete_agents_reference_fails(self):
        (self.root / "AGENTS.md").write_text(
            "# Test instructions\n\nRead design/adr/README.md before work.\n", encoding="utf-8"
        )
        self.assert_fails("obsolete lowercase design/adr/ path")

    def test_symlink_inside_adr_directory_fails(self):
        target = self.root / "design/ADR/0001-example-one.md"
        link = self.root / "design/ADR/0003-link.md"
        try:
            link.symlink_to(target)
        except (OSError, NotImplementedError):
            self.skipTest("symlinks are unavailable on this platform")
        self.assert_fails("symlinks are prohibited")

    def test_missing_reciprocal_amendment_fails(self):
        (self.root / "design/ADR/0001-example-one.md").write_text(
            adr_text("ADR-0001", "Example decision one", extra_front={"amends": ["ADR-0002"]}),
            encoding="utf-8",
        )
        self.assert_fails("does not list ADR-0001 in amended_by")

    def test_refinement_cycle_fails(self):
        (self.root / "design/ADR/0001-example-one.md").write_text(
            adr_text("ADR-0001", "Example decision one", extra_front={"refines": ["ADR-0002"]}),
            encoding="utf-8",
        )
        (self.root / "design/ADR/0002-example-two.md").write_text(
            adr_text("ADR-0002", "Example decision two", extra_front={"refines": ["ADR-0001"]}),
            encoding="utf-8",
        )
        self.assert_fails("refinement relationship cycle detected")

    def test_external_adr_directory_fails(self):
        external = self.root / "api/design/ADR"
        external.mkdir(parents=True)
        (external / "0003-external.md").write_text(adr_text("ADR-0003", "External"), encoding="utf-8")
        self.assert_fails("noncanonical ADR path")

    def test_duplicate_index_entry_fails(self):
        write_index(self.root, [
            ("ADR-0001", "0001-example-one.md", "Example decision one", "Accepted", "component; api; fixture"),
            ("ADR-0001", "0001-example-one.md", "Example decision one", "Accepted", "component; api; fixture"),
            ("ADR-0002", "0002-example-two.md", "Example decision two", "Accepted", "component; api; fixture"),
        ])
        self.assert_fails("duplicate index entry for ADR-0001")

    def test_broken_index_link_fails(self):
        write_index(self.root, [
            ("ADR-0001", "9999-missing.md", "Example decision one", "Accepted", "component; api; fixture"),
            ("ADR-0002", "0002-example-two.md", "Example decision two", "Accepted", "component; api; fixture"),
        ])
        self.assert_fails("links to '9999-missing.md'")

    def test_broken_record_link_fails(self):
        path = self.root / "design/ADR/0001-example-one.md"
        path.write_text(path.read_text(encoding="utf-8") + "\n[missing](9999-missing.md)\n",
                        encoding="utf-8")
        self.assert_fails("broken relative link")

    def test_duplicate_legacy_id_fails(self):
        for name, adr_id in (("0001-example-one.md", "ADR-0001"), ("0002-example-two.md", "ADR-0002")):
            path = self.root / "design/ADR" / name
            path.write_text(
                adr_text(adr_id, f"Example decision {adr_id[-1]}",
                         extra_front={"legacy_ids": ["legacy/0001"]}),
                encoding="utf-8",
            )
        self.assert_fails("also claimed by")

    def test_exception_for_nonlegacy_adr_fails(self):
        path = self.root / "design/ADR/0002-example-two.md"
        path.write_text(
            adr_text("ADR-0002", "Example decision two", "Accepted", approved=False),
            encoding="utf-8",
        )
        write_exceptions(self.root, [{
            "adr": "ADR-0002",
            "missing": ["date_accepted", "decision_authority", "decision_reference",
                        "status_authority", "status_reference"],
            "reason": "attempted bypass",
            "resolution": "not allowed",
        }])
        self.assert_fails("not an allowed legacy migration exception")

    def test_missing_governance_agents_fails(self):
        (self.root / "AGENTS.md").unlink()
        self.assert_fails("required governance instructions are missing")

    def test_template_missing_section_fails(self):
        path = self.root / "design/ADR/0000-template.md"
        text = path.read_text(encoding="utf-8").replace(
            "## 9. Performance, memory and operational implications\n", "")
        path.write_text(text, encoding="utf-8")
        self.assert_fails("template is missing section 9")


class HistoricalIntegrityTests(unittest.TestCase):
    def setUp(self):
        self.temporary = tempfile.TemporaryDirectory()
        self.root = Path(self.temporary.name)
        write_valid_tree(self.root)
        self._git("init")
        # Identity is passed per command. Writing it with `git config` would leak
        # into the surrounding repository if a test ever ran in the wrong cwd, and
        # did exactly that on 2026-12-13.
        self._git("add", ".")
        self._git("commit", "-m", "baseline")

    def tearDown(self):
        self.temporary.cleanup()

    def _git(self, *args: str) -> None:
        # Identity per command: never persisted into a repository config.
        # Repository-location variables are stripped so a hook-exported GIT_DIR
        # cannot redirect these commands to the outer repository.
        import os

        env = {
            key: value
            for key, value in os.environ.items()
            if not key.startswith("GIT_") or key in {"GIT_CONFIG_GLOBAL", "GIT_CONFIG_SYSTEM"}
        }
        subprocess.run(
            [
                "git",
                "-c", "user.email=test@example.test",
                "-c", "user.name=Test",
                "-C", str(self.root),
                *args,
            ],
            env=env,
            check=True,
            capture_output=True,
            text=True,
        )

    def test_substantive_change_to_accepted_record_fails(self):
        path = self.root / "design/ADR/0001-example-one.md"
        path.write_text(
            adr_text("ADR-0001", "Example decision one",
                     decision="The API no longer owns the example boundary."),
            encoding="utf-8",
        )
        result = findings(self.root, baseline_ref="HEAD")
        self.assertTrue(any("substantive change" in error for error in result), result)

    def test_qualification_update_passes_baseline(self):
        path = self.root / "design/ADR/0001-example-one.md"
        text = path.read_text(encoding="utf-8").replace(
            "qualification: \"Test fixture qualification.\"",
            "qualification: \"Updated qualification evidence; decision unchanged.\"",
        )
        path.write_text(text, encoding="utf-8")
        self.assertEqual(findings(self.root, baseline_ref="HEAD"), [])

    def test_deletion_without_crosswalk_fails(self):
        (self.root / "design/ADR/0002-example-two.md").unlink()
        result = findings(self.root, baseline_ref="HEAD")
        self.assertTrue(any("deleted or renamed without authorization" in error for error in result), result)

    def test_metadata_change_to_accepted_record_fails(self):
        path = self.root / "design/ADR/0001-example-one.md"
        text = path.read_text(encoding="utf-8").replace(
            'decision_authority: "Project owner"',
            'decision_authority: "Some other authority"',
        )
        path.write_text(text, encoding="utf-8")
        result = findings(self.root, baseline_ref="HEAD")
        self.assertTrue(any("lifecycle/approval/relationship metadata" in error for error in result), result)

    def test_status_demotion_fails(self):
        path = self.root / "design/ADR/0001-example-one.md"
        text = path.read_text(encoding="utf-8")
        text = text.replace("status: Accepted", "status: Proposed")
        text = text.replace('date_accepted: "2026-12-01"', "date_accepted: null")
        text = text.replace('decision_authority: "Project owner"', "decision_authority: null")
        text = text.replace('decision_reference: "Owner decision recorded in the test fixture."',
                            "decision_reference: null")
        text = text.replace('status_authority: "Project owner"', "status_authority: null")
        text = text.replace('status_reference: "Owner decision recorded in the test fixture."',
                            "status_reference: null")
        path.write_text(text, encoding="utf-8")
        write_index(self.root, [
            ("ADR-0001", "0001-example-one.md", "Example decision one", "Proposed", "component; api; fixture"),
            ("ADR-0002", "0002-example-two.md", "Example decision two", "Accepted", "component; api; fixture"),
        ])
        result = findings(self.root, baseline_ref="HEAD")
        self.assertTrue(any("lifecycle/approval/relationship metadata" in error for error in result), result)

    def test_authorized_metadata_change_passes(self):
        path = self.root / "design/ADR/0001-example-one.md"
        text = path.read_text(encoding="utf-8").replace(
            'decision_authority: "Project owner"',
            'decision_authority: "Delegated architecture authority"',
        )
        path.write_text(text, encoding="utf-8")
        baseline_bytes = subprocess.run(
            ["git", "-C", str(self.root), "show", "HEAD:design/ADR/0001-example-one.md"],
            check=True, capture_output=True,
        ).stdout
        current_bytes = path.read_bytes()
        authorization = {
            "version": 1,
            "authorizations": [{
                "adr": "ADR-0001",
                "baseline_sha256": adr.sha256_bytes(baseline_bytes),
                "current_sha256": adr.sha256_bytes(current_bytes),
                "authorized_by": "Project owner",
                "authorization": "Test authorization for a reviewed metadata correction.",
            }],
        }
        auth_path = self.root / "design/evidence/adr-governance/authorizations.json"
        auth_path.parent.mkdir(parents=True, exist_ok=True)
        auth_path.write_text(json.dumps(authorization), encoding="utf-8")
        self.assertEqual(findings(self.root, baseline_ref="HEAD"), [])


class RealRepositoryTests(unittest.TestCase):
    def test_real_repository_is_compliant(self):
        result = adr.check_repository(REPOSITORY)
        self.assertTrue(result["ok"], "\n".join(result["errors"]))


if __name__ == "__main__":
    unittest.main()
