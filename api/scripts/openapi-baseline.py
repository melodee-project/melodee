#!/usr/bin/env python3
"""Regenerate the authoritative OpenAPI artifact for a release baseline.

The artifact is the contract's authoritative source; this tool does **not**
generate paths, schemas or operations from code. It rewrites only release
metadata (`info.version`, `info.description`, contract status/provenance) while
asserting that the functional surface (paths, components, security, servers) is
byte-for-byte unchanged, then records the new SHA-256 in `PROVENANCE.json`.

    python3 scripts/openapi-baseline.py --apply
    python3 scripts/openapi-baseline.py --version 1.0.0 \
        --previous-version 1.8.0 --previous-digest <sha256> \
        --previous-revision <git-rev> --release-baseline --apply

Running it without `--apply` prints the plan and writes nothing.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import subprocess
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
ARTIFACT = ROOT / "openapi" / "v1" / "openapi.json"
PROVENANCE = ROOT / "openapi" / "v1" / "PROVENANCE.json"
DEFAULT_DESCRIPTION = (
    "Melodee native API. Release baseline {version}: the first official API and "
    "application release baseline, not yet published or production-qualified. URL "
    "major remains /api/v1. Development-era 1.x revisions through 1.8.0 were "
    "internal pre-release engineering revisions, not supported public API versions."
)


def operations(document: dict) -> dict[str, dict]:
    result = {}
    for path, item in document["paths"].items():
        for method, operation in item.items():
            if method in {"get", "post", "put", "delete", "patch"}:
                result[f"{method.upper()} {path}"] = operation
    return result


def functional_surface(document: dict) -> dict:
    """Everything a client observes except release-version metadata."""
    return {
        "openapi": document.get("openapi"),
        "info": {
            key: value
            for key, value in document.get("info", {}).items()
            if key not in {"version", "description", "license"}
        },
        "x-melodee-api-major": document.get("x-melodee-api-major"),
        "servers": document.get("servers"),
        "security": document.get("security"),
        "components": document.get("components"),
        "paths": document.get("paths"),
    }


def digest(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def git_revision(ref: str = "HEAD") -> str:
    return subprocess.check_output(["git", "rev-parse", ref], cwd=ROOT, text=True).strip()


def semantic_version(value: str) -> tuple[int, int, int]:
    parts = value.split(".")
    if len(parts) != 3 or not all(part.isdigit() for part in parts):
        raise ValueError(f"not a stable semantic version: {value!r}")
    return int(parts[0]), int(parts[1]), int(parts[2])


def main() -> None:
    parser = argparse.ArgumentParser(
        description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter
    )
    parser.add_argument("--version", help="release version (default: VERSION file)")
    parser.add_argument("--description", help="override the generated info.description")
    parser.add_argument("--source-revision", default="HEAD", help="release source revision/ref")
    parser.add_argument(
        "--previous-version", help="previous artifact version (default: current artifact)"
    )
    parser.add_argument(
        "--previous-digest", help="previous artifact SHA-256 (default: current artifact)"
    )
    parser.add_argument(
        "--previous-revision", help="previous source revision (default: source revision)"
    )
    parser.add_argument(
        "--previous-status",
        default=(
            "internal development-era pre-release contract revision; never published "
            "as a supported public API version"
        ),
    )
    parser.add_argument("--status", default="release-baseline", help="x-melodee-contract-status")
    parser.add_argument(
        "--release-baseline", action="store_true", help="mark this as a release baseline"
    )
    parser.add_argument(
        "--comparison-stem",
        help="evidence stem, e.g. openapi-diff-1.8.0-to-1.0.0 (recorded in PROVENANCE.json)",
    )
    parser.add_argument(
        "--apply", action="store_true", help="write the artifact and PROVENANCE.json"
    )
    args = parser.parse_args()

    version = args.version or (ROOT / "VERSION").read_text(encoding="utf-8").strip()
    major, _minor, _patch = semantic_version(version)
    document = json.loads(ARTIFACT.read_text(encoding="utf-8"))
    before = functional_surface(document)
    old_version = document["info"]["version"]
    old_digest = digest(ARTIFACT)
    previous_version = args.previous_version or old_version
    previous_digest = args.previous_digest or old_digest
    source_revision = git_revision(args.source_revision)
    previous_revision = args.previous_revision or source_revision

    info = document["info"]
    info["version"] = version
    info["description"] = (args.description or DEFAULT_DESCRIPTION).format(version=version)
    # The repository declares MIT (Cargo.toml, LICENSE). Correct the stale
    # placeholder without touching any wire schema.
    info["license"] = {"name": "MIT", "identifier": "MIT"}
    document["x-melodee-contract-status"] = args.status
    document["x-melodee-contract-provenance"] = {
        "source": "melodee-api",
        "sourceDevelopmentRevision": source_revision,
        "contractVersion": version,
        "contractStatus": args.status,
        "releaseBaseline": args.release_baseline,
        "previousArtifactVersion": previous_version,
        "previousArtifactSha256": previous_digest,
        "note": (
            "Release-baseline metadata regeneration. No path, operation, schema, "
            "authentication, authorization, pagination, error or streaming behavior "
            "was changed."
        ),
    }

    if functional_surface(document) != before:
        raise SystemExit(
            "openapi-baseline: refusing to write: release metadata update changed the "
            "functional contract surface"
        )

    rendered = json.dumps(document, indent=2, ensure_ascii=False) + "\n"
    new_bytes = rendered.encode("utf-8")
    new_digest = hashlib.sha256(new_bytes).hexdigest()
    ops = operations(document)
    counts = {
        "paths": len(document["paths"]),
        "operations": len(ops),
        "administrativeOperations": sum(
            1 for key in ops if key.split(" ", 1)[1].startswith("/api/v1/admin")
        ),
        "schemas": len(document.get("components", {}).get("schemas", {})),
    }
    provenance = {
        "schema": "melodee-openapi-provenance/2",
        "source": "melodee-api",
        "contractVersion": version,
        "contractStatus": args.status,
        "apiMajor": str(major),
        "artifact": "openapi/v1/openapi.json",
        "artifactSha256": new_digest,
        "artifactBytes": len(new_bytes),
        "sourceDevelopmentRevision": source_revision,
        "sourceDevelopmentRevisionShort": source_revision[:7],
        "candidateProvenance": (
            "Working tree based on the development revision above; the release-baseline "
            "commit is created by the repository server and is not created by this tool."
        ),
        "releaseBaseline": args.release_baseline,
        "publicationStatus": "not-published",
        "productionQualification": "not-qualified",
        "supportedPublicVersions": [],
        "previousDevelopmentContract": {
            "contractVersion": previous_version,
            "artifactSha256": previous_digest,
            "sourceRevision": previous_revision,
            "status": args.previous_status,
        },
        "counts": counts,
        "note": (
            f"{version} is the first official API and application release baseline. "
            f"The previous artifact was the internal development-era {previous_version} "
            "contract revision; it was never a supported public API version. The "
            "pre-reset artifact, its digest and its source revision are preserved in "
            "Git history and referenced explicitly here and in the checked-in contract "
            "comparison."
        ),
    }
    if args.comparison_stem:
        provenance["comparison"] = {
            "machine": f"design/evidence/implementation/{args.comparison_stem}.json",
            "human": f"design/evidence/implementation/{args.comparison_stem}.md",
        }

    print(json.dumps({
        "version": version,
        "oldVersion": old_version,
        "oldSha256": old_digest,
        "newSha256": new_digest,
        "sourceDevelopmentRevision": source_revision,
        "counts": counts,
        "apply": args.apply,
    }, indent=2))

    if not args.apply:
        print("openapi-baseline: dry run; pass --apply to write", flush=True)
        return

    ARTIFACT.write_bytes(new_bytes)
    PROVENANCE.write_text(json.dumps(provenance, indent=2) + "\n", encoding="utf-8")
    print(f"openapi-baseline: wrote {ARTIFACT.relative_to(ROOT)} and PROVENANCE.json")
    print(f"openapi-baseline: new SHA-256 {new_digest}")


if __name__ == "__main__":
    main()
