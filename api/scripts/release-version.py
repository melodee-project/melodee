#!/usr/bin/env python3
"""Validate the release version and the declarations derived from it.

The authoritative release version is the root `VERSION` file. Cargo workspace
metadata, `Cargo.lock`, the OpenAPI artifact, `PROVENANCE.json`, runtime headers,
container labels and the primary user documentation must agree with it. The
pre-commit gate runs this in `--check` mode; the release workflow additionally
passes `--tag` so a tag cannot disagree with the source baseline.

    python3 scripts/release-version.py --check
    python3 scripts/release-version.py --check --tag v1.0.0
    python3 scripts/release-version.py --check --tag v1.0.0-rc.1 --json
"""

from __future__ import annotations

import argparse
import hashlib
import json
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
VERSION_FILE = ROOT / "VERSION"
STABLE_VERSION = re.compile(r"^\d+\.\d+\.\d+$")
RELEASE_TAG = re.compile(r"^v(?P<base>\d+\.\d+\.\d+)(?:-rc\.(?P<rc>[1-9]\d*))?$")


class Problems(list):
    """Collected, human-readable consistency defects."""


def section_version(text: str, header: str) -> str | None:
    match = re.search(
        rf"^\[{re.escape(header)}\]\s*$(?P<body>.*?)(?=^\[|\Z)",
        text,
        re.MULTILINE | re.DOTALL,
    )
    if not match:
        return None
    version = re.search(r'^version\s*=\s*"([^"]+)"', match.group("body"), re.MULTILINE)
    return version.group(1) if version else None


def lock_version(lock: str, package: str) -> str | None:
    match = re.search(
        rf'\[\[package\]\]\s*\nname = "{re.escape(package)}"\s*\nversion = "([^"]+)"',
        lock,
    )
    return match.group(1) if match else None


def sha256(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def check_source() -> tuple[str, Problems]:
    problems = Problems()
    version = VERSION_FILE.read_text(encoding="utf-8").strip()
    if not STABLE_VERSION.fullmatch(version):
        problems.append(f"VERSION is not a stable semantic version: {version!r}")
        return version, problems
    major = version.split(".")[0]

    root_manifest = (ROOT / "Cargo.toml").read_text(encoding="utf-8")
    workspace = section_version(root_manifest, "workspace.package")
    if workspace != version:
        problems.append(f"Cargo [workspace.package] version {workspace!r} != VERSION {version!r}")
    if section_version(root_manifest, "package") is not None:
        problems.append("root [package] must inherit version.workspace, not declare a literal")
    if not re.search(r"^version\.workspace\s*=\s*true$", root_manifest, re.MULTILINE):
        problems.append("root [package] does not set version.workspace = true")

    domain_manifest = (ROOT / "crates" / "melodee-domain" / "Cargo.toml").read_text(
        encoding="utf-8"
    )
    if section_version(domain_manifest, "package") is not None:
        problems.append(
            "melodee-domain [package] must inherit version.workspace, not declare a literal"
        )
    if not re.search(r"^version\.workspace\s*=\s*true$", domain_manifest, re.MULTILINE):
        problems.append("melodee-domain does not set version.workspace = true")

    lock = (ROOT / "Cargo.lock").read_text(encoding="utf-8")
    for package in ("melodee-api", "melodee-domain"):
        locked = lock_version(lock, package)
        if locked != version:
            problems.append(f"Cargo.lock {package} version {locked!r} != VERSION {version!r}")

    artifact = ROOT / "openapi" / "v1" / "openapi.json"
    provenance_path = ROOT / "openapi" / "v1" / "PROVENANCE.json"
    try:
        document = json.loads(artifact.read_text(encoding="utf-8"))
        provenance = json.loads(provenance_path.read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError) as error:
        problems.append(f"cannot read the OpenAPI artifact/provenance: {error}")
        return version, problems

    if document.get("info", {}).get("version") != version:
        problems.append(
            "OpenAPI info.version "
            f"{document.get('info', {}).get('version')!r} != VERSION {version!r}"
        )
    if document.get("x-melodee-api-major") != major:
        problems.append("OpenAPI x-melodee-api-major does not match the VERSION major")
    if provenance.get("contractVersion") != version:
        problems.append("PROVENANCE.json contractVersion does not match VERSION")
    if provenance.get("apiMajor") != major:
        problems.append("PROVENANCE.json apiMajor does not match the VERSION major")
    actual_digest = sha256(artifact)
    if provenance.get("artifactSha256") != actual_digest:
        problems.append(
            "PROVENANCE.json artifactSha256 "
            f"{provenance.get('artifactSha256')!r} != artifact {actual_digest}"
        )
    if provenance.get("artifactBytes") != artifact.stat().st_size:
        problems.append("PROVENANCE.json artifactBytes does not match the artifact size")
    if not re.fullmatch(r"[0-9a-f]{40}", str(provenance.get("sourceDevelopmentRevision", ""))):
        problems.append("PROVENANCE.json sourceDevelopmentRevision is not a full Git SHA")
    for label, relative in provenance.get("comparison", {}).items():
        if not (ROOT / relative).is_file():
            problems.append(f"PROVENANCE.json comparison.{label} does not exist: {relative}")

    operations = 0
    for item in document.get("paths", {}).values():
        for method in item:
            if method in {"get", "post", "put", "delete", "patch"}:
                operations += 1
    counts = provenance.get("counts", {})
    actual_counts = {
        "paths": len(document.get("paths", {})),
        "operations": operations,
        "administrativeOperations": sum(
            1
            for path, item in document.get("paths", {}).items()
            if path.startswith("/api/v1/admin")
            for method in item
            if method in {"get", "post", "put", "delete", "patch"}
        ),
        "schemas": len(document.get("components", {}).get("schemas", {})),
    }
    if counts != actual_counts:
        problems.append(f"PROVENANCE.json counts {counts} != artifact counts {actual_counts}")

    artifact_provenance = document.get("x-melodee-contract-provenance", {})
    if artifact_provenance.get("contractVersion") != version:
        problems.append(
            "artifact x-melodee-contract-provenance.contractVersion does not match VERSION"
        )
    # The current predecessor is the immediately previous release/candidate; a
    # development-era contract may also be retained for history. Schema /3
    # provenance records the predecessor as `previousArtifact`.
    previous = (
        provenance.get("previousReleaseContract")
        or provenance.get("previousDevelopmentContract")
        or provenance.get("previousArtifact")
        or {}
    )
    if artifact_provenance.get("previousArtifactVersion") != previous.get("contractVersion"):
        problems.append("artifact previousArtifactVersion disagrees with PROVENANCE.json")
    if artifact_provenance.get("previousArtifactSha256") != previous.get("artifactSha256"):
        problems.append("artifact previousArtifactSha256 disagrees with PROVENANCE.json")
    if artifact_provenance.get("contractStatus") != provenance.get("contractStatus"):
        problems.append("artifact contractStatus disagrees with PROVENANCE.json")

    runtime = (ROOT / "src" / "http" / "api" / "openapi.rs").read_text(encoding="utf-8")
    if 'pub const OPENAPI_VERSION: &str = env!("CARGO_PKG_VERSION");' not in runtime:
        problems.append("served OpenAPI version must derive from env!(\"CARGO_PKG_VERSION\")")
    if re.search(r'OPENAPI_VERSION: &str = "\d+\.\d+\.\d+"', runtime):
        problems.append("served OpenAPI version is hardcoded instead of derived from Cargo")

    dockerfile = (ROOT / "Dockerfile").read_text(encoding="utf-8")
    label = 'org.opencontainers.image.version="${VERSION}"'
    if "ARG VERSION" not in dockerfile or label not in dockerfile:
        problems.append("Dockerfile does not label the image with the VERSION build argument")
    if f"ARG VERSION={version}" not in dockerfile:
        problems.append("Dockerfile build-argument default does not match VERSION")

    expected = {
        "README.md": [f"**API release baseline:** {version}"],
        "CHANGELOG.md": [f"## {version}"],
        "docs/api-versioning.md": [f"`{version}`", actual_digest],
        "docs/cli-openapi-pin.md": [f"contract `{version}`", actual_digest],
        "docs/downstream-handoff.md": [f"`{version}`", actual_digest],
    }
    for relative, needles in expected.items():
        text = (ROOT / relative).read_text(encoding="utf-8")
        for needle in needles:
            if needle not in text:
                problems.append(f"{relative} is missing the release declaration {needle!r}")

    return version, problems


def check_tag(tag: str, version: str) -> tuple[str | None, str | None, Problems]:
    problems = Problems()
    match = RELEASE_TAG.fullmatch(tag)
    if not match:
        problems.append(
            f"tag {tag!r} must be vMAJOR.MINOR.PATCH or vMAJOR.MINOR.PATCH-rc.N "
            "(no other prerelease or build metadata)"
        )
        return None, None, problems
    if match.group("base") != version:
        problems.append(f"tag base {match.group('base')!r} != VERSION {version!r}")
    rc = match.group("rc")
    artifact_version = tag[1:]
    kind = "release-candidate" if rc else "stable"
    return artifact_version, kind, problems


def main() -> int:
    parser = argparse.ArgumentParser(
        description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter
    )
    parser.add_argument("--check", action="store_true", help="validate source version declarations")
    parser.add_argument("--tag", help="also validate a release tag against VERSION")
    parser.add_argument("--json", action="store_true", help="print the result as JSON")
    args = parser.parse_args()

    version, problems = check_source()
    artifact_version = version
    kind = "stable"
    if args.tag:
        artifact_version, kind, tag_problems = check_tag(args.tag, version)
        problems.extend(tag_problems)

    if args.json:
        print(json.dumps({
            "ok": not problems,
            "version": version,
            "artifactVersion": artifact_version,
            "releaseKind": kind,
            "tag": args.tag,
            "problems": problems,
        }, indent=2))
    elif problems:
        print("release-version: FAIL", file=sys.stderr)
        for problem in problems:
            print(f"  - {problem}", file=sys.stderr)
    else:
        if args.tag:
            kind_label = "release candidate" if kind == "release-candidate" else "stable release"
            print(
                f"release-version: tag {args.tag} is a {kind_label}; artifact version "
                f"{artifact_version}; API contract baseline remains {version}"
            )
        print(
            f"release-version: VERSION {version} matches Cargo workspace/packages, Cargo.lock, "
            "OpenAPI info.version, PROVENANCE digest/counts, runtime derivation, container labels "
            "and primary documentation"
        )
    return 0 if not problems else 1


if __name__ == "__main__":
    sys.exit(main())
