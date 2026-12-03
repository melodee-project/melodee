#!/usr/bin/env python3
"""Verify the private security-reporting route for this repository.

GitHub Private Vulnerability Reporting (PVR) is the only private channel this
project publishes. This command reads the repository setting with the owner's
authenticated GitHub CLI; it never changes a setting, creates an advisory or
publishes anything. Enabling PVR is an owner action:

    gh api -X PUT repos/melodee-project/melodee/private-vulnerability-reporting \
        -F enabled=true

Then the private report form is:

    https://github.com/melodee-project/melodee/security/advisories/new

Usage::

    python3 scripts/security-route.py check [--json]
    python3 scripts/security-route.py check --repo owner/name
"""

from __future__ import annotations

import argparse
import json
import shutil
import subprocess
import sys


def gh_api(repo: str) -> dict:
    if shutil.which("gh") is None:
        raise RuntimeError("GitHub CLI (gh) is required to verify the private reporting route")
    result = subprocess.run(
        ["gh", "api", f"repos/{repo}/private-vulnerability-reporting"],
        capture_output=True, text=True, check=False,
    )
    if result.returncode != 0:
        detail = (result.stderr or result.stdout).strip().splitlines()
        raise RuntimeError("cannot read private-vulnerability-reporting setting: "
                           f"{detail[-1] if detail else 'gh api failed'}")
    try:
        return json.loads(result.stdout)
    except json.JSONDecodeError as error:
        raise RuntimeError("GitHub returned an unreadable setting response") from error


def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__,
                                     formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = parser.add_subparsers(dest="action", required=True)
    check = sub.add_parser("check")
    check.add_argument("--repo", default="melodee-project/melodee")
    check.add_argument("--json", action="store_true")
    args = parser.parse_args(argv)
    try:
        setting = gh_api(args.repo)
    except RuntimeError as error:
        print(f"FAIL: {error}", file=sys.stderr)
        return 1
    enabled = setting.get("enabled") is True
    result = {
        "repository": args.repo,
        "privateVulnerabilityReporting": enabled,
        "route": f"https://github.com/{args.repo}/security/advisories/new",
        "remediation": ("enable GitHub Private Vulnerability Reporting: gh api -X PUT "
                        f"repos/{args.repo}/private-vulnerability-reporting -F enabled=true"),
    }
    if args.json:
        print(json.dumps(result, indent=2))
    elif enabled:
        print(f"PASS: private vulnerability reporting is enabled for {args.repo}")
        print(f"      private report form: {result['route']}")
    else:
        print(f"FAIL: private vulnerability reporting is disabled for {args.repo}")
        print(f"      {result['remediation']}")
    return 0 if enabled else 1


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
