#!/usr/bin/env python3
"""Validate CLI CalVer and the separately declared API compatibility metadata."""
import argparse
import json
import re
import sys
import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
CALVER = re.compile(r"^(20\d{2})\.(1[0-2]|[1-9])\.(0|[1-9]\d*)(?:-(rc|dev)\.([1-9]\d*))?$")
METADATA = ROOT / "release/metadata.json"
PROVENANCE = ROOT / "contracts/openapi/PROVENANCE.json"


def fail(message: str):
    print(f"RESULT: FAIL: {message}")
    raise SystemExit(1)


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--check", action="store_true")
    parser.add_argument("--tag")
    args = parser.parse_args()

    version = (ROOT / "VERSION").read_text(encoding="utf-8").strip()
    if not CALVER.match(version):
        fail(f"VERSION {version!r} is not CalVer YYYY.M.PATCH[-rc.N|-dev.N]")

    cargo = tomllib.loads((ROOT / "Cargo.toml").read_text(encoding="utf-8"))
    if cargo["package"]["version"] != version:
        fail(f"Cargo.toml version {cargo['package']['version']!r} != VERSION {version!r}")

    lock_text = (ROOT / "Cargo.lock").read_text(encoding="utf-8")
    match = re.search(
        r'\[\[package\]\]\nname = "melodee-cli"\nversion = "([^"]+)"',
        lock_text,
    )
    if match is None:
        fail("Cargo.lock has no melodee-cli package entry")
    if match.group(1) != version:
        fail(f"Cargo.lock version {match.group(1)!r} != VERSION {version!r}")

    metadata = json.loads(METADATA.read_text(encoding="utf-8"))
    if metadata.get("version") != version:
        fail(f"release metadata version {metadata.get('version')!r} != VERSION {version!r}")
    if metadata.get("supportedApiContract") != ">=1.0.0 <2.0.0":
        fail("release metadata must declare supportedApiContract >=1.0.0 <2.0.0")
    provenance = json.loads(PROVENANCE.read_text(encoding="utf-8"))
    if metadata.get("pinnedApiContract") != provenance.get("contractVersion"):
        fail(
            "release metadata pinnedApiContract "
            f"{metadata.get('pinnedApiContract')!r} != vendored contract "
            f"{provenance.get('contractVersion')!r}"
        )
    if metadata.get("pinnedApiContractSha256") != provenance.get("artifactSha256"):
        fail("release metadata pinnedApiContractSha256 != vendored artifact digest")
    if metadata.get("published") is not False:
        fail("this candidate is not a published release")

    if args.tag:
        tag = args.tag.strip()
        accepted = {version, f"v{version}"}
        if tag not in accepted:
            fail(f"release tag {tag!r} does not match VERSION {version!r}")

    print(
        f"CalVer {version}; Cargo package, Cargo.lock and release metadata agree; "
        f"supported API contract {metadata['supportedApiContract']}; publication status "
        f"{metadata['publication']['status']}"
    )
    print("RESULT: PASS")
    return 0


if __name__ == "__main__":
    try:
        sys.exit(main())
    except SystemExit:
        raise
    except Exception as exc:  # noqa: BLE001
        fail(str(exc))
