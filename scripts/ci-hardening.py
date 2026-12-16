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
  is digest-pinned (PROD-27);
* every database-backed API suite the gate declares in
  ``api/scripts/do-prechecks.py`` ``SUITE_REQUIRED_ENV`` is executed by a workflow
  job that provides ``MELODEE_TEST_DATABASE_URL`` (ADR-0075 C07: a skipped required
  step is a failure, never a pass);
* every fuzz target under ``api/fuzz/fuzz_targets/`` is declared in the fuzz
  crate manifest and run by the workflow's fuzz job, and nothing is run or
  declared without a target file.

The check is static and offline: it reads the workflows, ``versions.lock.json``,
``compose.dev.yaml`` and the API gate's suite inventory. Run it through
``scripts/do-prechecks.py``; this file is not a runtime qualification.
"""

from __future__ import annotations

import json
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
WORKFLOWS = ROOT / ".github/workflows"
USES_RE = re.compile(r"^\s*(?:-\s+)?uses:\s*(?P<ref>\S+)(?P<comment>\s+#\s*(?P<version>.*))?$")
# `owner/repo` or one sub-action path (`github/codeql-action/init`); a full
# 40-character commit SHA is required either way.
PINNED_RE = re.compile(
    r"^(?P<action>[A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+(?:/[A-Za-z0-9_.-]+)?)@(?P<sha>[a-f0-9]{40})$"
)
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
    # CodeQL uploads its SARIF (github/codeql-action analyze uploads automatically
    # when this scope is granted). It reads source and writes findings only.
    ("analysis.yml", "codeql"): {"security-events": "write"},
}

# Database-backed suite coverage. The API gate lists the suites that never pass
# without a disposable database in ``SUITE_REQUIRED_ENV``; without the variable it
# reports them as coverage gaps and still exits 0, so a workflow that omits a suite
# looks green. These patterns read that inventory and the jobs that close it.
API_GATE = Path("api/scripts/do-prechecks.py")
SUITE_ENV_BLOCK_RE = re.compile(
    r"^SUITE_REQUIRED_ENV\s*:\s*dict\[str,\s*str\]\s*=\s*\{(?P<body>.*?)^\}",
    re.MULTILINE | re.DOTALL,
)
SUITE_ENTRY_RE = re.compile(r'"(?P<suite>[A-Za-z0-9_]+)"\s*:\s*"MELODEE_TEST_DATABASE_URL"')
NEXT_TEST_RE = re.compile(r"\bcargo nextest run --test (?P<suite>[A-Za-z0-9_]+)\b")
# Job-level ``env:`` keys are indented six spaces; a per-step value would not cover
# every step and is deliberately not counted.
JOB_DATABASE_URL_RE = re.compile(r"^ {0,6}MELODEE_TEST_DATABASE_URL\s*:\s*\S")
GATE_REDUCTION_RE = re.compile(r"--(?:only|fast)\b")

# Fuzz inventory. cargo-fuzz needs an explicit [[bin]] per target file and the
# workflow runs each target by name; the three lists must be the same set.
FUZZ_DIR = Path("api/fuzz")
FUZZ_BIN_RE = re.compile(r"^\[\[bin\]\]\s*$")
FUZZ_NAME_RE = re.compile(r'^\s*name\s*=\s*"(?P<name>[A-Za-z0-9_]+)"\s*$')
FUZZ_RUN_RE = re.compile(r"\bcargo(?:\s+\+[A-Za-z0-9._-]+)?\s+fuzz\b.*?\brun\s+(?P<name>[A-Za-z0-9_]+)\b")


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


def job_blocks(lines: list[str]) -> list[tuple[str, list[str]]]:
    """Split the ``jobs:`` section into ``(job id, body lines)`` without a YAML parser.

    Unlike :func:`job_names`, which only needs the job that precedes a
    ``permissions`` block, this keeps each job's whole body so later keys such as
    ``services:`` or ``env:`` cannot be mistaken for a job boundary.
    """
    blocks: list[tuple[str, list[str]]] = []
    current: tuple[str, list[str]] | None = None
    in_jobs = False
    for line in lines:
        if not line.strip() or line.lstrip().startswith("#"):
            continue
        indent = len(line) - len(line.lstrip())
        if indent == 0:
            in_jobs = line.rstrip() == "jobs:"
            current = None
            continue
        if in_jobs and indent == 2:
            match = re.match(r"(?P<name>[A-Za-z0-9_-]+):\s*$", line.lstrip())
            if match:
                current = (match.group("name"), [])
                blocks.append(current)
                continue
        if current is not None:
            current[1].append(line)
    return blocks


def database_backed_suites(gate_text: str) -> list[str]:
    """Return the suite names the API gate refuses to pass without a database, or
    ``[]`` when the inventory cannot be read (the caller fails closed)."""
    block = SUITE_ENV_BLOCK_RE.search(gate_text)
    if not block:
        return []
    return sorted(set(SUITE_ENTRY_RE.findall(block.group("body"))))


def check_ci_database_suites() -> list[str]:
    """Every suite in ``SUITE_REQUIRED_ENV`` must run where a database is provided.

    A job closes a suite when it sets ``MELODEE_TEST_DATABASE_URL`` at job level
    and either runs ``cargo nextest run --test <suite>`` or invokes the API gate
    without a reducing ``--only``/``--fast`` flag (the gate then runs every
    declared suite itself). Anything else is reported, so removing a suite step or
    adding a suite to the inventory without a workflow step fails the root gate.
    """
    gate_path = ROOT / API_GATE
    required = database_backed_suites(gate_path.read_text(encoding="utf-8"))
    if not required:
        return [
            f"{API_GATE}: SUITE_REQUIRED_ENV declares no database-backed suite or could not be read; "
            "the CI database-suite coverage cannot be verified"
        ]
    covered: set[str] = set()
    for path in workflow_files():
        lines = path.read_text(encoding="utf-8").splitlines()
        for _job, body in job_blocks(lines):
            if not any(JOB_DATABASE_URL_RE.match(line) for line in body):
                continue
            for line in body:
                covered.update(NEXT_TEST_RE.findall(line))
                if "do-prechecks.py" in line and not GATE_REDUCTION_RE.search(line):
                    covered.update(required)
    return [
        f"{API_GATE}: database-backed suite {suite!r} is declared in SUITE_REQUIRED_ENV but no workflow "
        "job that sets MELODEE_TEST_DATABASE_URL runs it; add `cargo nextest run --test "
        f"{suite}` to a job with the disposable PostgreSQL service "
        "(the gate reports it as a coverage gap and still exits 0; ADR-0075 C07)"
        for suite in required
        if suite not in covered
    ]


def fuzz_inventory() -> tuple[set[str], set[str], set[str]]:
    """Return (target files, manifest [[bin]] names, workflow ``fuzz run`` names)."""
    targets_dir = ROOT / FUZZ_DIR / "fuzz_targets"
    targets = {path.stem for path in targets_dir.glob("*.rs")} if targets_dir.is_dir() else set()
    manifest = ROOT / FUZZ_DIR / "Cargo.toml"
    declared: set[str] = set()
    if manifest.is_file():
        in_bin = False
        for line in manifest.read_text(encoding="utf-8").splitlines():
            if FUZZ_BIN_RE.match(line):
                in_bin = True
                continue
            if in_bin:
                name = FUZZ_NAME_RE.match(line)
                if name:
                    declared.add(name.group("name"))
                    in_bin = False
    run: set[str] = set()
    for path in workflow_files():
        for line in path.read_text(encoding="utf-8").splitlines():
            for name in FUZZ_RUN_RE.findall(line):
                run.add(name)
    return targets, declared, run


def check_ci_fuzz_targets() -> list[str]:
    """Target files, manifest ``[[bin]]`` entries and workflow runs must agree."""
    targets, declared, run = fuzz_inventory()
    if not targets:
        return [f"{FUZZ_DIR}/fuzz_targets declares no fuzz target; the untrusted-input "
                "parsers are no longer fuzzed"]
    problems = []
    for name in sorted(targets - declared):
        problems.append(f"{FUZZ_DIR}/Cargo.toml has no [[bin]] for fuzz target {name!r}; "
                        "cargo-fuzz only builds declared targets")
    for name in sorted(declared - targets):
        problems.append(f"{FUZZ_DIR}/Cargo.toml declares fuzz target {name!r} without "
                        f"{FUZZ_DIR}/fuzz_targets/{name}.rs")
    for name in sorted(targets - run):
        problems.append(f"{FUZZ_DIR}/fuzz_targets/{name}.rs is never run by a workflow; add "
                        f"`cargo fuzz run {name}` to the fuzz job in api.yml")
    for name in sorted(run - targets):
        problems.append(f"a workflow runs fuzz target {name!r} but "
                        f"{FUZZ_DIR}/fuzz_targets/{name}.rs does not exist")
    return problems



def workflow_trigger_block(text: str) -> str:
    """Return the text between the top-level ``on:`` and ``permissions:`` keys."""
    start = re.search(r"^on:\s*$", text, re.MULTILINE)
    end = re.search(r"^permissions:\s*$", text, re.MULTILINE)
    if not start or not end or end.start() <= start.end():
        return ""
    return text[start.end():end.start()]


def check_release_verification_topology() -> list[str]:
    """ADR-0092: one aggregate PR gate, reusable component workflows, trusted main verifier."""
    problems: list[str] = []
    required_files = ("pr-gate.yml", "verify-main-tree.yml", "website-verify.yml")
    for name in required_files:
        if not (WORKFLOWS / name).is_file():
            problems.append(f".github/workflows/{name}: required by ADR-0092 topology is missing")
    if problems:
        return problems
    pr_gate = (WORKFLOWS / "pr-gate.yml").read_text(encoding="utf-8")
    pr_trigger = workflow_trigger_block(pr_gate)
    if "pull_request:" not in pr_trigger:
        problems.append(".github/workflows/pr-gate.yml: must trigger on pull_request")
    for token in (
        "scripts/ci_scope.py", "--github-output", "--tree-sha",
        "./.github/workflows/api.yml", "./.github/workflows/admin-ui.yml",
        "./.github/workflows/auth-ui.yml", "./.github/workflows/cli.yml",
        "./.github/workflows/distribution.yml", "./.github/workflows/website-verify.yml",
    ):
        if token not in pr_gate:
            problems.append(f".github/workflows/pr-gate.yml: missing ADR-0092 aggregate wiring {token!r}")
    verify_main = (WORKFLOWS / "verify-main-tree.yml").read_text(encoding="utf-8")
    verify_trigger = workflow_trigger_block(verify_main)
    if not re.search(r"^  push:\s*$", verify_trigger, re.MULTILINE) or "branches: [main]" not in verify_trigger:
        problems.append(".github/workflows/verify-main-tree.yml: must trigger on push to main")
    for token in (
        "scripts/verify_verified_tree.py",
        "./.github/workflows/api.yml", "./.github/workflows/admin-ui.yml",
        "./.github/workflows/auth-ui.yml", "./.github/workflows/cli.yml",
        "./.github/workflows/distribution.yml", "./.github/workflows/website-verify.yml",
    ):
        if token not in verify_main:
            problems.append(f".github/workflows/verify-main-tree.yml: missing ADR-0092 fail-closed wiring {token!r}")
    reusable = ("api.yml", "admin-ui.yml", "auth-ui.yml", "cli.yml", "distribution.yml",
                "website-verify.yml")
    for name in reusable:
        path = WORKFLOWS / name
        if not path.is_file():
            continue
        trigger = workflow_trigger_block(path.read_text(encoding="utf-8"))
        if not re.search(r"^  workflow_call:\s*$", trigger, re.MULTILINE):
            problems.append(f".github/workflows/{name}: must declare workflow_call (ADR-0092)")
        for duplicate in ("pull_request", "push"):
            if re.search(rf"^  {duplicate}:", trigger, re.MULTILINE):
                problems.append(
                    f".github/workflows/{name}: must not trigger {duplicate} directly; "
                    "pr-gate/verify-main-tree own candidate verification (ADR-0092)"
                )
    website = WORKFLOWS / "website.yml"
    if website.is_file():
        trigger = workflow_trigger_block(website.read_text(encoding="utf-8"))
        if re.search(r"^  pull_request:", trigger, re.MULTILINE):
            problems.append(
                ".github/workflows/website.yml: pull-request verification moves to website-verify.yml "
                "(ADR-0092); keep only push main for Pages deployment"
            )
    analysis = WORKFLOWS / "analysis.yml"
    if analysis.is_file() and "pull_request:" not in workflow_trigger_block(analysis.read_text(encoding="utf-8")):
        problems.append(".github/workflows/analysis.yml: security analysis must remain a PR workflow")
    return problems

def main() -> int:
    checks = (("action pins", check_action_pins()),
              ("checkout credentials", check_checkout_credentials()),
              ("token permissions", check_permissions()),
              ("CI database major", check_ci_database()),
              ("CI database suites", check_ci_database_suites()),
              ("fuzz target inventory", check_ci_fuzz_targets()),
              ("release verification topology", check_release_verification_topology()))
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
