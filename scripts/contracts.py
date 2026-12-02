#!/usr/bin/env python3
"""One authoritative OpenAPI artifact, vendored consumer copies and drift checks.

`api/openapi/v1/openapi.json` is the only authority for the contract. The Admin
UI, Auth UI and CLI keep a byte-identical vendored copy so their container
builds stay self-contained; this tool proves that the copies are identical and
that each consumer's recorded provenance points at the current digest.

    python3 scripts/contracts.py check   # fail on drift (root quality gate)
    python3 scripts/contracts.py sync    # copy the authoritative artifact

`sync` never regenerates consumer-specific files. After a contract change, run
`sync`, regenerate the consumer bindings (`npm run contract:generate` in each
browser application, `python3 scripts/generate-openapi-client.py` in the CLI),
then run the root gate. All of that fits in one commit.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import shutil
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
ARTIFACT = ROOT / "api/openapi/v1/openapi.json"
# component -> (vendored artifact, provenance file or None)
CONSUMERS = {
    "admin-ui": (ROOT / "admin-ui/contracts/openapi/v1/openapi.json", ROOT / "admin-ui/contracts/openapi/PROVENANCE.json"),
    "auth-ui": (ROOT / "auth-ui/contracts/openapi/v1/openapi.json", ROOT / "auth-ui/contracts/openapi/PROVENANCE.json"),
    "cli": (ROOT / "cli/contracts/openapi/v1/openapi.json", None),
}


def sha256(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def check() -> list[str]:
    problems: list[str] = []
    if not ARTIFACT.is_file():
        return [f"authoritative artifact missing: {ARTIFACT.relative_to(ROOT)}"]
    document = json.loads(ARTIFACT.read_text(encoding="utf-8"))
    version = document.get("info", {}).get("version")
    digest = sha256(ARTIFACT)
    print(f"authoritative contract: api/openapi/v1/openapi.json {version} {digest}")
    for component, (artifact, provenance_path) in CONSUMERS.items():
        if not artifact.is_file():
            problems.append(f"{component}: vendored artifact missing: {artifact.relative_to(ROOT)}")
            continue
        if sha256(artifact) != digest:
            problems.append(
                f"{component}: vendored artifact {sha256(artifact)} != authoritative {digest}"
            )
        if provenance_path and provenance_path.is_file():
            provenance = json.loads(provenance_path.read_text(encoding="utf-8"))
            if provenance.get("artifactSha256") != digest:
                problems.append(
                    f"{component}: PROVENANCE artifactSha256 {provenance.get('artifactSha256')} != {digest}"
                )
            if provenance.get("contractVersion") != version:
                problems.append(
                    f"{component}: PROVENANCE contractVersion {provenance.get('contractVersion')} != {version}"
                )
    if problems:
        for problem in problems:
            print(f"FAIL: {problem}", file=sys.stderr)
        print("Run `make contracts` to re-vendor the authoritative artifact.", file=sys.stderr)
    else:
        print("PASS: every consumer vendors the authoritative artifact byte-for-byte.")
    return problems


def sync() -> int:
    digest = sha256(ARTIFACT)
    for component, (artifact, _provenance) in CONSUMERS.items():
        artifact.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(ARTIFACT, artifact)
        print(f"vendored api/openapi/v1/openapi.json -> {artifact.relative_to(ROOT)} ({digest[:12]})")
    print("Now regenerate consumer bindings and run the root quality gate.")
    return 0


def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("command", choices=("check", "sync"))
    args = parser.parse_args(argv)
    if args.command == "sync":
        return sync()
    return 1 if check() else 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
