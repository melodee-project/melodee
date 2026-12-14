#!/usr/bin/env python3
"""Fault-injection regression for manual release verification.

The release workflow must check out the requested tag and fail closed when HEAD is
not that tag's commit. This test parses the checked-in workflow, extracts the
verification step it actually runs, and executes that script against disposable
Git repositories:

* annotated tag checked out at its own commit -> success;
* branch HEAD that is not the requested tag's commit -> failure;
* missing tag -> failure.

It uses only the standard library and the installed `git`, so it runs in the
ordinary precheck gate.
"""

from __future__ import annotations

import os
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
# The consolidated repository keeps every workflow at the repository root.
WORKFLOW = ROOT.parent / ".github" / "workflows" / "release-verify.yml"
CHECKOUT_MARKER = "- uses: actions/checkout"
VERIFY_MARKER = "- name: Verify the checked-out revision is the requested tag"
RUN_MARKER = "run: |"
INDENT = " " * 10


def fail(message: str) -> None:
    print(f"release-workflow: FAIL: {message}", file=sys.stderr)
    raise SystemExit(1)


def extract_verify_script() -> str:
    lines = WORKFLOW.read_text(encoding="utf-8").splitlines()
    try:
        verify = next(
            index for index, line in enumerate(lines) if line.strip() == VERIFY_MARKER
        )
    except StopIteration:
        fail("release workflow has no tag-verification step")
    try:
        run = next(
            index
            for index in range(verify + 1, len(lines))
            if lines[index].strip() == RUN_MARKER
        )
    except StopIteration:
        fail("tag-verification step has no run block")
    body: list[str] = []
    for line in lines[run + 1 :]:
        if not line.startswith(INDENT):
            break
        body.append(line[len(INDENT) :])
    if not body:
        fail("tag-verification run block is empty")
    return "\n".join(body) + "\n"


def run(command: list[str], cwd: Path, env: dict[str, str] | None = None) -> None:
    # A hook can export GIT_DIR/GIT_INDEX_FILE; nested repositories created here
    # must resolve through their own cwd, never through the caller's repository.
    merged = {key: value for key, value in os.environ.items() if not key.startswith("GIT_")}
    if env:
        merged.update(env)
    subprocess.run(command, cwd=cwd, check=True, env=merged, capture_output=True, text=True)


def write(path: Path, text: str) -> None:
    path.write_text(text, encoding="utf-8")


def main() -> int:
    workflow = WORKFLOW.read_text(encoding="utf-8")
    checkout_index = workflow.find(CHECKOUT_MARKER)
    if checkout_index < 0:
        fail("release workflow has no explicit release checkout step")
    next_step = workflow.find("\n      - name:", checkout_index + 1)
    checkout_block = workflow[checkout_index : next_step if next_step > 0 else None]
    if "ref:" not in checkout_block or "inputs.tag" not in checkout_block:
        fail("release checkout does not select the requested workflow_dispatch tag")
    script = extract_verify_script()

    with tempfile.TemporaryDirectory(prefix="melodee-release-test-") as temporary:
        root = Path(temporary)
        repo = root / "repo"
        repo.mkdir()
        run(["git", "init", "-q", "-b", "main"], repo)
        # Identity is passed per command rather than persisted: a stray
        # `git config` once rewrote the real repository's identity.
        identity = [
            "-c", "user.email=test@example.invalid",
            "-c", "user.name=Release Workflow Test",
        ]
        write(repo / "VERSION", "1.0.0\n")
        run(["git", "add", "VERSION"], repo)
        run(["git", *identity, "commit", "-q", "-m", "candidate"], repo)
        run(["git", *identity, "tag", "-a", "v1.0.0", "-m", "v1.0.0"], repo)
        tagged = subprocess.check_output(
            ["git", "rev-parse", "HEAD"], cwd=repo, text=True
        ).strip()
        write(repo / "VERSION", "1.0.1\n")
        run(["git", "add", "VERSION"], repo)
        run(["git", *identity, "commit", "-q", "-m", "later"], repo)
        later = subprocess.check_output(
            ["git", "rev-parse", "HEAD"], cwd=repo, text=True
        ).strip()

        script_path = root / "verify.sh"
        write(script_path, script)
        summary = root / "summary.md"
        env_file = root / "env"
        output_file = root / "output"
        for path in (summary, env_file, output_file):
            write(path, "")

        def invoke() -> subprocess.CompletedProcess[str]:
            env = dict(os.environ)
            env.update(
                {
                    "RELEASE_TAG": "v1.0.0",
                    "GITHUB_STEP_SUMMARY": str(summary),
                    "GITHUB_ENV": str(env_file),
                    "GITHUB_OUTPUT": str(output_file),
                }
            )
            return subprocess.run(
                ["bash", str(script_path)],
                cwd=repo,
                env=env,
                capture_output=True,
                text=True,
            )

        run(["git", "checkout", "-q", "v1.0.0"], repo)
        exact = invoke()
        if exact.returncode != 0:
            fail(f"annotated tag at HEAD was rejected: {exact.stderr.strip()}")
        if tagged not in output_file.read_text(encoding="utf-8"):
            fail("verified tag commit was not exported for the build")

        run(["git", "checkout", "-q", "main"], repo)
        mismatched = invoke()
        if mismatched.returncode == 0:
            fail("branch HEAD that is not the tag commit was accepted")
        combined = mismatched.stdout + mismatched.stderr
        if "mismatched revision" not in combined:
            fail("mismatch failure did not explain the refused revision")

        missing = invoke()
        if missing.returncode == 0:
            fail("a checkout without the requested tag was accepted")

        if later == tagged:
            fail("test fixture did not create a distinct later commit")

    print(
        "release-workflow: requested-tag checkout, exact-commit verification, "
        "mismatch rejection and missing-tag rejection all behave as required"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
