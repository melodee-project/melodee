#!/usr/bin/env python3
"""Pre-release validation of the CI-only surfaces.

``make check-ci`` is the strict local aggregate gate, but a few surfaces it
does not cover have repeatedly been the difference between a first-run-green
release PR and a fix-after-push cycle:

* the hosted fuzz job (api.yml): cargo-fuzz target builds and short runs on
  the pinned nightly toolchain, including the corpus-directory preparation
  and the musl-driver workaround that only exist in that job;
* website content freshness: ``website/components`` is generated from the
  component documentation by ``website/scripts/import-components.mjs`` and a
  stale generated tree fails the hosted website build.

``make release-check`` runs exactly those surfaces locally, in the same
configuration the hosted jobs use, so a release PR that passes
``make check-ci`` and ``make release-check`` has no known CI-only surprises.
It does not replace ``make check-ci``; run both before pushing a release PR.

Environment overrides:

* ``FUZZ_TOOLCHAIN`` — the nightly toolchain for the fuzz build and run
  (default: ``nightly-2026-12-12``, the version pinned by ``.github/workflows/api.yml``).
* ``FUZZ_SECONDS``   — seconds each fuzz target runs (default: ``30``,
  matching the hosted job's ``-max_total_time=30``).

Exit code is 0 only when every surface passes.
"""

from __future__ import annotations

import os
import shutil
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
DEFAULT_FUZZ_TOOLCHAIN = "nightly-2026-12-12"
DEFAULT_FUZZ_SECONDS = "30"
CARGO_FUZZ_VERSION = "0.13.2"  # pinned by .github/workflows/api.yml


def run(cmd: list[str], **kwargs) -> subprocess.CompletedProcess:
    print(f"+ {' '.join(cmd)}", flush=True)
    return subprocess.run(cmd, cwd=ROOT, **kwargs)


def check_fuzz_prerequisites(toolchain: str) -> list[str]:
    problems: list[str] = []
    if shutil.which("cargo-fuzz") is None:
        problems.append(
            "cargo-fuzz is not on PATH; install the pinned version:\n"
            f"    cargo +{toolchain} install cargo-fuzz@{CARGO_FUZZ_VERSION} --locked"
        )
    else:
        result = subprocess.run(
            ["cargo", "fuzz", "--version"], capture_output=True, text=True, check=False
        )
        if CARGO_FUZZ_VERSION not in result.stdout:
            print(
                f"WARNING: local cargo-fuzz is {result.stdout.strip() or 'unknown version'};"
                f" the hosted job uses {CARGO_FUZZ_VERSION}.",
                file=sys.stderr,
            )
    rustup = shutil.which("rustup")
    if rustup is None:
        problems.append("rustup is not on PATH; install the pinned toolchain:\n"
                        f"    rustup toolchain install {toolchain} --profile minimal")
    else:
        result = subprocess.run(
            [rustup, "toolchain", "list"], capture_output=True, text=True, check=False
        )
        if not any(line.startswith(toolchain) for line in result.stdout.splitlines()):
            problems.append(
                f"toolchain {toolchain} is not installed;\n"
                f"    rustup toolchain install {toolchain} --profile minimal"
            )
    return problems


def fuzz_step(toolchain: str, seconds: str) -> bool:
    print("\n=== fuzz build + smoke run (hosted api.yml parity) ===")
    problems = check_fuzz_prerequisites(toolchain)
    for problem in problems:
        print(f"FAIL: {problem}", file=sys.stderr)
    if problems:
        return False
    # The api Makefile fuzz target builds every target and then runs each for
    # FUZZ_SECONDS, creating the gitignored corpus directories first (the same
    # preparation the hosted job performs).
    result = run(
        ["make", "-C", "api", "fuzz", f"FUZZ_TOOLCHAIN={toolchain}", f"FUZZ_SECONDS={seconds}"]
    )
    if result.returncode != 0:
        print("FAIL: fuzz build/run failed; see the output above.", file=sys.stderr)
        return False
    return True


def website_freshness_step() -> bool:
    print("\n=== website component content freshness ===")
    npm = shutil.which("npm")
    if npm is None:
        print("FAIL: npm is not on PATH; the website content freshness check needs Node.js.",
              file=sys.stderr)
        return False
    result = run([npm, "--prefix", "website", "run", "import:components"], check=False)
    if result.returncode != 0:
        print("FAIL: website component import failed; see the output above.", file=sys.stderr)
        return False
    status = subprocess.run(
        ["git", "status", "--short", "--", "website/components"],
        capture_output=True, text=True, check=False, cwd=ROOT,
    ).stdout.strip()
    if status:
        print(
            "FAIL: website component content is stale; regenerate and commit it:\n"
            f"{status}\n"
            "    node website/scripts/import-components.mjs  (already run; commit the result)",
            file=sys.stderr,
        )
        return False
    print("website component content is fresh.")
    return True


def main() -> int:
    toolchain = os.environ.get("FUZZ_TOOLCHAIN", DEFAULT_FUZZ_TOOLCHAIN)
    seconds = os.environ.get("FUZZ_SECONDS", DEFAULT_FUZZ_SECONDS)
    results = {
        "fuzz": fuzz_step(toolchain, seconds),
        "website": website_freshness_step(),
    }
    print("\n=== release-check summary ===")
    for name, ok in results.items():
        print(f"  {name}: {'PASS' if ok else 'FAIL'}")
    if all(results.values()):
        print("\nrelease-check: PASS. The CI-only surfaces match the hosted configuration.")
        return 0
    print("\nrelease-check: FAIL. Fix the failing surfaces before opening the release PR.",
          file=sys.stderr)
    return 1


if __name__ == "__main__":
    sys.exit(main())
