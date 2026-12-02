#!/usr/bin/env python3
"""Lockfile-based dependency advisory gate for the browser UI and website.

Runs ``npm audit`` against the *committed* lockfile in a target directory,
records the exact tool/Node/npm versions, UTC date and SHA-256 of both
``package.json`` and ``package-lock.json``, and fails on actionable advisories.
It never runs ``npm audit fix`` and never edits a lockfile.

Policy (``config/node-audit-policy.json``) is explicit and per target:

* ``admin-ui`` / ``auth-ui`` fail on high and critical advisories (build-time
  tooling advisories below high are reported but do not fail CI);
* ``website`` fails on any severity because its published static output is
  independently held to a zero-advisory policy;
* reviewed exceptions must name the advisory, target and package, carry an
  expiry date and a justification. An expired exception is a failure, and an
  exception that no longer matches a finding is reported as stale.

A scanner/network failure is a failure, never "clean": a missing JSON body or an
audit error is reported as ERROR with a non-zero exit code.

Usage::

    python3 scripts/node-audit.py                       # all targets, summary
    python3 scripts/node-audit.py auth-ui                # one target
    python3 scripts/node-audit.py --report /tmp/audit.json
    python3 scripts/node-audit.py website --report design/evidence/website/audit.json
"""

from __future__ import annotations

import argparse
import datetime as dt
import hashlib
import json
import re
import shutil
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
POLICY_FILE = ROOT / "config/node-audit-policy.json"
TARGETS = {
    "admin-ui": ROOT / "admin-ui",
    "auth-ui": ROOT / "auth-ui",
    "website": ROOT / "website",
}
SEVERITIES = ("critical", "high", "moderate", "low", "info")
DEFAULT_POLICY = {
    "schema": 1,
    "policy": {"admin-ui": {"failAt": "high"}, "auth-ui": {"failAt": "high"},
               "website": {"failAt": "low"}},
    "exceptions": [],
}


class AuditError(Exception):
    """The scanner could not produce a trustworthy report."""


def sha256(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as handle:
        for chunk in iter(lambda: handle.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def load_policy() -> dict:
    if not POLICY_FILE.exists():
        return DEFAULT_POLICY
    policy = json.loads(POLICY_FILE.read_text(encoding="utf-8"))
    if policy.get("schema") != 1:
        raise AuditError(f"unsupported policy schema in {POLICY_FILE}")
    return policy


def tool_versions() -> dict[str, str]:
    def version(command: list[str], pattern: str) -> str:
        result = subprocess.run(command, capture_output=True, text=True)
        if result.returncode != 0:
            raise AuditError(f"cannot determine tool version: {' '.join(command)}")
        match = re.search(pattern, result.stdout + result.stderr)
        if not match:
            raise AuditError(f"unexpected version output from {' '.join(command)}")
        return match.group(1)

    return {
        "node": version(["node", "--version"], r"v?(\d+\.\d+\.\d+)"),
        "npm": version(["npm", "--version"], r"(\d+\.\d+\.\d+)"),
    }


def run_audit(target: str, directory: Path, fail_at: str) -> dict:
    lock = directory / "package-lock.json"
    package = directory / "package.json"
    if not lock.is_file() or not package.is_file():
        raise AuditError(f"{target}: committed package.json/package-lock.json required")
    result = subprocess.run(
        ["npm", "audit", "--json", f"--audit-level={fail_at}"],
        cwd=str(directory),
        capture_output=True,
        text=True,
        timeout=600,
    )
    raw = result.stdout
    try:
        payload = json.loads(raw) if raw.strip() else None
    except json.JSONDecodeError as error:
        raise AuditError(f"{target}: npm audit did not return JSON (exit {result.returncode})") from error
    if payload is None or payload.get("error"):
        message = (payload or {}).get("error", {}).get("summary") if payload else None
        detail = message or (result.stderr or result.stdout).strip().splitlines()[-1:] or ["no output"]
        raise AuditError(
            f"{target}: npm audit scanner/registry failure (exit {result.returncode}): "
            f"{detail if isinstance(detail, str) else detail[0]}"
        )
    if "metadata" not in payload or "vulnerabilities" not in payload:
        raise AuditError(f"{target}: npm audit returned no metadata (exit {result.returncode})")
    findings = []
    for name, entry in sorted(payload.get("vulnerabilities", {}).items()):
        findings.append(
            {
                "package": name,
                "severity": entry.get("severity"),
                "isDirect": entry.get("isDirect"),
                "range": entry.get("range"),
                "via": [
                    item if isinstance(item, str) else item.get("title", "")
                    for item in entry.get("via", [])
                ],
                "fixAvailable": entry.get("fixAvailable"),
            }
        )
    return {
        "target": target,
        "directory": str(directory.relative_to(ROOT)),
        "failAt": fail_at,
        "exitCode": result.returncode,
        "node": tool_versions()["node"],
        "npm": tool_versions()["npm"],
        "packageSha256": sha256(package),
        "lockSha256": sha256(lock),
        "counts": payload["metadata"].get("vulnerabilities", {}),
        "dependencies": payload["metadata"].get("dependencies", {}),
        "findings": findings,
        "raw": payload,
    }


def advisory_ids(finding: dict) -> set[str]:
    ids = set()
    for item in finding.get("via", []):
        match = re.search(r"GHSA-[a-z0-9]{4}-[a-z0-9]{4}-[a-z0-9]{4}", str(item))
        if match:
            ids.add(match.group(0))
        elif str(item).startswith("https://github.com/advisories/"):
            ids.add(str(item).rsplit("/", 1)[-1])
    return ids


def apply_exceptions(report: dict, exceptions: list[dict], today: dt.date) -> list[str]:
    problems = []
    matched = set()
    for exception in exceptions:
        target = exception.get("target")
        package = exception.get("package")
        advisory = exception.get("advisory")
        expires = exception.get("expires")
        justification = (exception.get("justification") or "").strip()
        if not all((target, package, advisory, expires, justification)):
            problems.append(f"incomplete exception: {exception}")
            continue
        try:
            expiry = dt.date.fromisoformat(expires)
        except ValueError:
            problems.append(f"exception {advisory} has an invalid expiry: {expires}")
            continue
        if target != report["target"]:
            continue
        for finding in report["findings"]:
            if finding["package"] != package or advisory not in advisory_ids(finding):
                continue
            matched.add((target, package, advisory))
            if expiry < today:
                problems.append(
                    f"exception for {advisory} ({package}) expired on {expires}; "
                    "remediate or renew with a reviewed justification"
                )
    for exception in exceptions:
        key = (exception.get("target"), exception.get("package"), exception.get("advisory"))
        if key[0] == report["target"] and key not in matched:
            problems.append(f"stale exception (no matching finding): {exception.get('advisory')} ({exception.get('package')})")
    return problems


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("targets", nargs="*", choices=sorted(TARGETS), metavar="target")
    parser.add_argument("--report", type=Path, help="write the replayable JSON report here")
    args = parser.parse_args()
    selected = args.targets or list(TARGETS)
    try:
        policy = load_policy()
        today = dt.datetime.now(dt.timezone.utc).date()
        reports = []
        failed = False
        for target in selected:
            rule = policy.get("policy", {}).get(target, {"failAt": "high"})
            fail_at = rule.get("failAt", "high")
            if fail_at not in SEVERITIES:
                raise AuditError(f"{target}: unsupported failAt policy {fail_at!r}")
            try:
                report = run_audit(target, TARGETS[target], fail_at)
            except AuditError as error:
                print(f"ERROR: {error}", file=sys.stderr)
                return 1
            problems = apply_exceptions(report, policy.get("exceptions", []), today)
            threshold = SEVERITIES.index(fail_at)
            actionable = [finding for finding in report["findings"]
                          if finding["severity"] in SEVERITIES and SEVERITIES.index(finding["severity"]) <= threshold]
            counts = report["counts"]
            if actionable:
                problems.append(
                    f"{len(actionable)} {fail_at}+ advisor{'ies' if len(actionable) != 1 else 'y'} "
                    f"(critical={counts.get('critical', 0)}, high={counts.get('high', 0)}, "
                    f"moderate={counts.get('moderate', 0)}, low={counts.get('low', 0)})"
                )
            report["problems"] = problems
            report["result"] = "FAIL" if problems else "PASS"
            reports.append(report)
            if problems:
                failed = True
                for problem in problems:
                    print(f"FAIL: {target}: {problem}", file=sys.stderr)
            else:
                print(
                    f"PASS: {target}: 0 advisories at or above {fail_at} "
                    f"(total {counts.get('total', 0)}; lock sha256 {report['lockSha256']})"
                )
        report_document = {
            "schema": "melodee-node-audit/1",
            "generatedAt": dt.datetime.now(dt.timezone.utc).replace(microsecond=0).isoformat().replace("+00:00", "Z"),
            "tool": tool_versions(),
            "policyFile": str(POLICY_FILE.relative_to(ROOT)),
            "reports": reports,
            "result": "FAIL" if failed else "PASS",
        }
        if args.report:
            args.report.parent.mkdir(parents=True, exist_ok=True)
            args.report.write_text(json.dumps(report_document, indent=2) + "\n", encoding="utf-8")
            print(f"recorded replayable advisory report in {args.report}")
        return 1 if failed else 0
    except (AuditError, OSError, ValueError, KeyError, subprocess.SubprocessError) as error:
        print(f"ERROR: dependency audit could not complete: {error}", file=sys.stderr)
        return 2


if __name__ == "__main__":
    sys.exit(main())
