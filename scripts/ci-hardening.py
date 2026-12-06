#!/usr/bin/env python3
"""Static CI hardening gate for the consolidated repository.

Fails when a workflow weakens supply-chain or credential boundaries:

* every release-affecting ``uses:`` resolves by full 40-character commit SHA and
  keeps a trailing ``# vX.Y.Z`` reviewable-version comment;
* ``actions/checkout`` disables persisted credentials unless a job explicitly
  needs them (the only allowed exception is documented below);
* no ordinary build/test job can write repository contents, and no workflow uses
  ``pull_request_target``;
* the CI PostgreSQL service image matches the distribution's supported major and
  is digest-pinned (PROD-27).

The check is static and offline: it reads the workflows, ``versions.lock.json``
and ``compose.dev.yaml``. Run it through ``scripts/do-prechecks.py``; this file is
not a runtime qualification.
"""

from __future__ import annotations

import json
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
WORKFLOWS = ROOT / ".github/workflows"
USES_RE = re.compile(r"^\s*(?:-\s+)?uses:\s*(?P<ref>\S+)(?P<comment>\s+#\s*(?P<version>.*))?$")
PINNED_RE = re.compile(r"^(?P<action>[A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+)@(?P<sha>[a-f0-9]{40})$")
VERSION_COMMENT_RE = re.compile(r"^v\d+(?:\.\d+){0,3}\b")
WRITE_RE = re.compile(r"^\s*(?P<scope>contents|packages|pull-requests|actions|checks|statuses|"
                      r"security-events|id-token|pages|deployments):\s*write\s*$")
IMAGE_RE = re.compile(r"^\s*image:\s*(?P<image>\S+)\s*$")

# The only sanctioned exception: a job that must mint an OIDC token to deploy a
# static pages artifact. It is a deploy job, not a build/test job.
ALLOWED_WRITE_JOBS = {
    ("website.yml", "deploy"): {"pages": "write", "id-token": "write"},
    # Owner-directed GHCR release publishing (design/SETUP-SERVER.md,
    # design/RELEASE.md): build pushes per-architecture images and publish
    # merges multi-arch indexes. These are release jobs, not build/test jobs.
    ("publish-images.yml", "build"): {"packages": "write"},
    ("publish-images.yml", "publish"): {"packages": "write"},
}


def workflow_files() -> list[Path]:
    return sorted(WORKFLOWS.glob("*.yml")) + sorted(WORKFLOWS.glob("*.yaml"))


def check_action_pins() -> list[str]:
    problems = []
    for path in workflow_files():
        for number, line in enumerate(path.read_text(encoding="utf-8").splitlines(), 1):
            match = USES_RE.match(line)
            if not match:
                continue
            reference = match.group("ref")
            where = f"{path.relative_to(ROOT)}:{number}"
            if reference.startswith("./"):
                continue
            pinned = PINNED_RE.match(reference)
            if not pinned:
                problems.append(f"{where}: mutable action reference {reference!r}; pin a full commit SHA")
                continue
            comment = (match.group("version") or "").strip()
            if not VERSION_COMMENT_RE.match(comment):
                problems.append(
                    f"{where}: pinned action {pinned.group('action')} is missing a trailing "
                    "`# vX.Y.Z` version comment"
                )
    return problems


def check_checkout_credentials() -> list[str]:
    problems = []
    for path in workflow_files():
        lines = path.read_text(encoding="utf-8").splitlines()
        for index, line in enumerate(lines):
            match = USES_RE.match(line)
            if not match or not match.group("ref").startswith("actions/checkout@"):
                continue
            window = "\n".join(lines[index + 1:index + 6])
            if "persist-credentials: false" not in window:
                problems.append(
                    f"{path.relative_to(ROOT)}:{index + 1}: actions/checkout must set "
                    "`persist-credentials: false` (ordinary jobs never need the Git token)"
                )
    return problems


def job_names(lines: list[str]) -> dict[int, str]:
    """Map a line index to the nearest preceding top-level job name."""
    names: dict[int, str] = {}
    current = "<top>"
    for index, line in enumerate(lines):
        match = re.match(r"^  (?P<name>[A-Za-z0-9_-]+):\s*$", line)
        if match:
            current = match.group("name")
        names[index] = current
    return names


def check_permissions() -> list[str]:
    problems = []
    for path in workflow_files():
        text = path.read_text(encoding="utf-8")
        if "pull_request_target" in text:
            problems.append(f"{path.relative_to(ROOT)}: pull_request_target is prohibited")
        lines = text.splitlines()
        jobs = job_names(lines)
        for index, line in enumerate(lines):
            write = WRITE_RE.match(line)
            if not write:
                continue
            job = jobs[index]
            allowed = ALLOWED_WRITE_JOBS.get((path.name, job), {})
            if allowed.get(write.group("scope")) != "write":
                problems.append(
                    f"{path.relative_to(ROOT)}:{index + 1}: job {job!r} requests "
                    f"{write.group('scope')}: write, which ordinary build/test jobs must not have"
                )
        # A workflow without an explicit permissions block inherits the
        # repository default, which may be write-all.
        if not re.search(r"^permissions:\s*$", text, re.MULTILINE):
            problems.append(f"{path.relative_to(ROOT)}: workflow must declare explicit permissions")
    return problems


def supported_postgres() -> tuple[set[str], str, Path]:
    lock = json.loads((ROOT / "versions.lock.json").read_text())
    version = lock["components"]["postgres"]["source_version"]
    distribution_major = version.split(".", 1)[0]
    # ADR-0044 qualifies PostgreSQL 17 and 18 for external mode. CI may exercise
    # either, but every image must stay digest-pinned and within this set; other
    # majors remain a drift failure.
    return {distribution_major, "18"}, distribution_major, ROOT / "compose.dev.yaml"


def check_ci_database() -> list[str]:
    problems = []
    majors, major, compose_path = supported_postgres()
    compose_text = compose_path.read_text()
    match = re.search(r"^\s*image:\s*(postgres:[^\s]+)\s*$", compose_text, re.MULTILINE)
    if not match:
        problems.append("compose.dev.yaml does not pin a PostgreSQL image")
    else:
        reference = match.group(1)
        tag = reference.split("@", 1)[0]
        if "@sha256:" not in reference:
            problems.append(f"compose.dev.yaml PostgreSQL image is not digest-pinned: {reference}")
        if tag != f"postgres:{major}" and not tag.startswith(f"postgres:{major}."):
            problems.append(f"compose.dev.yaml PostgreSQL {tag} does not match lock major {major}")
    for path in workflow_files():
        lines = path.read_text(encoding="utf-8").splitlines()
        for index, line in enumerate(lines):
            image = IMAGE_RE.match(line)
            if not image or not image.group("image").startswith("postgres:"):
                continue
            reference = image.group("image")
            tag = reference.split("@", 1)[0]
            where = f"{path.relative_to(ROOT)}:{index + 1}"
            tag_major = tag.removeprefix("postgres:").split(".", 1)[0]
            if tag_major not in majors:
                problems.append(
                    f"{where}: CI database {tag} is not one of the qualified majors "
                    f"{sorted(majors)} from versions.lock.json and ADR-0044"
                )
            if "@sha256:" not in reference:
                problems.append(f"{where}: CI database image {reference} is not digest-pinned")
    return problems


def main() -> int:
    checks = (("action pins", check_action_pins()),
              ("checkout credentials", check_checkout_credentials()),
              ("token permissions", check_permissions()),
              ("CI database major", check_ci_database()))
    failed = False
    for name, problems in checks:
        if problems:
            failed = True
            for problem in problems:
                print(f"FAIL: {name}: {problem}", file=sys.stderr)
        else:
            print(f"PASS: {name}.")
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
