#!/usr/bin/env python3
"""Regenerate the authoritative OpenAPI artifact's release metadata.

The artifact is the contract's authoritative source; this tool does **not**
generate paths, schemas or operations from code. It rewrites only release
metadata (`info.version`, `info.description`, contract status/provenance) while
asserting that the functional surface (paths, components, security, servers) is
byte-for-byte unchanged, then records the new SHA-256 in `PROVENANCE.json`.

    # First official baseline, reset from a development-era artifact (ADR-0016):
    python3 scripts/openapi-baseline.py --release-kind baseline \\
        --version 1.0.0 --previous-version 1.8.0 --previous-digest <sha256> \\
        --previous-revision <git-rev> --apply

    # Ordinary release over the previous published contract (ADR-0016 increment):
    python3 scripts/openapi-baseline.py --release-kind increment \\
        --version 1.12.0 --adr ADR-0086 --adr ADR-0087 --apply

The release kind is required. `baseline` records the first-official-baseline
wording and describes the previous artifact as an internal development-era
revision; `increment` records a MINOR or PATCH release over the previous
*published* contract, derives the increment from the two version numbers (a
MAJOR needs a new URL major and is refused), and requires the governing ADR IDs
(root `AGENTS.md`: every contract change cites its ADR). The tool refuses
combinations that would describe a published contract as never published, or
vice versa. Running it without `--apply` prints the plan and writes nothing.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
ADR_DIR = ROOT.parent / "design" / "ADR"
ARTIFACT = ROOT / "openapi" / "v1" / "openapi.json"
PROVENANCE = ROOT / "openapi" / "v1" / "PROVENANCE.json"

BASELINE_DESCRIPTION = (
    "Melodee native API. Release baseline {version}: the first official API and "
    "application release baseline, not yet published or production-qualified. URL "
    "major remains /api/v1. Development-era 1.x revisions through 1.8.0 were "
    "internal pre-release engineering revisions, not supported public API versions."
)
DEVELOPMENT_ERA_STATUS = (
    "internal development-era pre-release contract revision; never published "
    "as a supported public API version"
)
PUBLISHED_STATUS = "published release contract; a supported public API version"
# ADR-0016 §4.3: the increment classification and its meaning.
INCREMENT_RATIONALE = {
    "MINOR": "backward-compatible additions",
    "PATCH": "backward-compatible corrections",
}
INCREMENT_DESCRIPTION = (
    "Melodee native API. Release {version}: a {kind} release over the published "
    "{previous_version} contract under ADR-0016 ({rationale}); governing records: "
    "{adrs}. URL major remains /api/v1. Development-era 1.x revisions through 1.8.0 "
    "were internal pre-release engineering revisions, not supported public API versions."
)
ADR_ID_RE = re.compile(r"^ADR-(\d{4})$")
UNPUBLISHED_MARKERS = ("never published", "development-era", "not a supported")


class Refusal(SystemExit):
    """A combination of arguments that would record a false release statement."""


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


def increment_kind(version: str, previous: str) -> str:
    """The ADR-0016 increment of ``version`` over ``previous``.

    Raises `Refusal` when the new version is not numerically higher: an increment
    release cannot move to an equal or lower version.
    """
    new, old = semantic_version(version), semantic_version(previous)
    if new <= old:
        raise Refusal(
            f"openapi-baseline: refusing to write: an increment release must be numerically "
            f"higher than the previous published contract ({version!r} over {previous!r}); "
            "use --release-kind baseline only for a deliberate first-official-baseline reset"
        )
    if new[0] != old[0]:
        raise Refusal(
            "openapi-baseline: refusing to write: a MAJOR increment requires a new URL major "
            f"(/api/v{new[0]}) and a new artifact; this tool only rewrites the release "
            "metadata of the /api/v1 artifact"
        )
    if new[1] != old[1]:
        return "MINOR"
    return "PATCH"


def cited_adrs(values: list[str]) -> list[str]:
    """Validate ``--adr`` values against the canonical ADR directory."""
    cited: list[str] = []
    for value in values:
        match = ADR_ID_RE.match(value)
        if not match:
            raise Refusal(
                f"openapi-baseline: --adr {value!r} is not a canonical identifier (ADR-NNNN)"
            )
        if not any(ADR_DIR.glob(f"{match.group(1)}-*.md")):
            raise Refusal(
                f"openapi-baseline: --adr {value} has no record in design/ADR/ "
                f"({ADR_DIR}); every contract change cites its governing ADR"
            )
        if value not in cited:
            cited.append(value)
    return cited


def check_previous_status(kind: str, status: str) -> None:
    """Refuse a previous-contract status that contradicts the release kind."""
    unpublished = any(marker in status for marker in UNPUBLISHED_MARKERS)
    if kind == "increment" and unpublished:
        raise Refusal(
            "openapi-baseline: refusing to write: an increment release is a release over "
            "the previous published contract, so --previous-status must not describe it as "
            f"never published ({status!r})"
        )
    if kind == "baseline" and not unpublished:
        raise Refusal(
            "openapi-baseline: refusing to write: --release-kind baseline resets from an "
            "internal development-era artifact, so --previous-status must say so "
            f"({status!r}); an ordinary release over a published contract is "
            "--release-kind increment"
        )


def main(argv: list[str] | None = None) -> None:
    parser = argparse.ArgumentParser(
        description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter
    )
    parser.add_argument(
        "--release-kind", choices=("baseline", "increment"), required=True,
        help="baseline: first official baseline reset; increment: MINOR or PATCH release "
             "over the previous published contract (ADR-0016, derived from the versions); "
             "a MAJOR needs a new URL major and is refused",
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
        help="status of the previous artifact (default: derived from the release kind; a "
             "value that contradicts the kind is refused)",
    )
    parser.add_argument(
        "--adr", action="append", default=[], metavar="ADR-NNNN",
        help="governing ADR for an increment release; repeatable, at least one required",
    )
    parser.add_argument(
        "--supported-public-versions", metavar="V[,V...]",
        help="override supportedPublicVersions (increment default: the previous published "
             "contract; baseline default: none)",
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
    args = parser.parse_args(argv)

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

    kind = args.release_kind
    increment: str | None = None
    if kind == "increment":
        increment = increment_kind(version, previous_version)
        adrs = cited_adrs(args.adr)
        if not adrs:
            raise Refusal(
                "openapi-baseline: --release-kind increment requires at least one --adr "
                "naming the governing record (root AGENTS.md: every contract change cites "
                "its ADR)"
            )
        previous_status = args.previous_status or PUBLISHED_STATUS
        check_previous_status(kind, previous_status)
        supported = (
            [item.strip() for item in args.supported_public_versions.split(",") if item.strip()]
            if args.supported_public_versions else [previous_version]
        )
        rationale = INCREMENT_RATIONALE[increment]
        description = (args.description or INCREMENT_DESCRIPTION).format(
            version=version, kind=increment, previous_version=previous_version,
            rationale=rationale, adrs=", ".join(adrs),
        )
        note = (
            f"{version} is a {increment} release over the published {previous_version} "
            f"contract (ADR-0016: {rationale}). Governing records: {', '.join(adrs)}. The "
            "previous artifact's digest and source revision are recorded here and in the "
            "checked-in contract comparison."
        )
        artifact_note = (
            f"Release metadata regeneration for a {increment} release over "
            f"{previous_version}. This tool changes only release metadata; the "
            "functional contract delta for the release is recorded in the "
            "checked-in contract comparison referenced by PROVENANCE.json."
        )
    else:
        previous_status = args.previous_status or DEVELOPMENT_ERA_STATUS
        check_previous_status(kind, previous_status)
        supported = (
            [item.strip() for item in args.supported_public_versions.split(",") if item.strip()]
            if args.supported_public_versions else []
        )
        description = (args.description or BASELINE_DESCRIPTION).format(version=version)
        note = (
            f"{version} is the first official API and application release baseline. "
            f"The previous artifact was the internal development-era {previous_version} "
            "contract revision; it was never a supported public API version. The "
            "pre-reset artifact, its digest and its source revision are preserved in "
            "Git history and referenced explicitly here and in the checked-in contract "
            "comparison."
        )
        artifact_note = (
            "Release-baseline metadata regeneration. This tool changes only release "
            "metadata; the functional contract delta for the release is recorded in "
            "the checked-in contract comparison referenced by PROVENANCE.json."
        )

    info = document["info"]
    info["version"] = version
    info["description"] = description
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
        "releaseKind": kind,
        "previousArtifactVersion": previous_version,
        "previousArtifactSha256": previous_digest,
        "note": artifact_note,
    }

    if functional_surface(document) != before:
        raise Refusal(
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
        "schema": "melodee-openapi-provenance/3",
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
        "releaseKind": kind,
        "increment": increment,
        "publicationStatus": "not-published",
        "productionQualification": "not-qualified",
        "supportedPublicVersions": supported,
        "previousArtifact": {
            "contractVersion": previous_version,
            "artifactSha256": previous_digest,
            "sourceRevision": previous_revision,
            "status": previous_status,
        },
        "counts": counts,
        "note": note,
    }
    if args.comparison_stem:
        provenance["comparison"] = {
            "machine": f"design/evidence/implementation/{args.comparison_stem}.json",
            "human": f"design/evidence/implementation/{args.comparison_stem}.md",
        }

    print(json.dumps({
        "version": version,
        "releaseKind": kind,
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
    try:
        main()
    except Refusal as refusal:
        print(str(refusal), file=sys.stderr)
        sys.exit(2)
