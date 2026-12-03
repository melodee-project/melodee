#!/usr/bin/env python3
"""One authoritative OpenAPI artifact, vendored consumer copies and drift checks.

`api/openapi/v1/openapi.json` is the only authority for the contract. The Admin
UI, Auth UI and CLI keep a byte-identical vendored copy so their container
builds stay self-contained; this tool proves that the copies are identical and
that each consumer's recorded provenance points at the current digest.

    python3 scripts/contracts.py check      # fail on drift (root quality gate)
    python3 scripts/contracts.py sync       # copy bytes and refresh provenance
    python3 scripts/contracts.py generate   # the complete regeneration sequence

`generate` is the single documented root entry point for a contract change. It
validates the authoritative artifact, synchronises every vendored copy and its
provenance, regenerates every consumer-specific artifact (Admin UI types,
response validators and operation/capability matrix; Auth UI types; CLI
operation inventory; website API reference and provenance) and then validates
the outputs. Run it twice; the second run must produce no tracked-file changes.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import shutil
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
ARTIFACT = ROOT / "api/openapi/v1/openapi.json"
# component -> (vendored artifact, provenance file or None)
CONSUMERS = {
    "admin-ui": (
        ROOT / "admin-ui/contracts/openapi/v1/openapi.json",
        ROOT / "admin-ui/contracts/openapi/PROVENANCE.json",
    ),
    "auth-ui": (
        ROOT / "auth-ui/contracts/openapi/v1/openapi.json",
        ROOT / "auth-ui/contracts/openapi/PROVENANCE.json",
    ),
    "cli": (ROOT / "cli/contracts/openapi/v1/openapi.json", ROOT / "cli/contracts/openapi/PROVENANCE.json"),
}

# Contract-generated consumer files. `generate` records their content digests in
# GENERATED_MANIFEST; `check` fails when any file no longer matches, so a stale
# generated artifact is caught by the root contract gate without requiring Node.
GENERATED_FILES = (
    "admin-ui/src/api/schema.d.ts",
    "admin-ui/src/api/validators.generated.ts",
    "admin-ui/design/evidence/implementation/operation-contracts.json",
    "admin-ui/design/evidence/implementation/route-operation-capability.md",
    "auth-ui/src/api/schema.d.ts",
    "cli/contracts/openapi/PROVENANCE.json",
    "cli/src/generated/operations.rs",
    "api/design/evidence/implementation/admin-operation-inventory.json",
    "api/design/evidence/implementation/admin-operation-inventory.md",
    "website/reference/api-pin.json",
    "website/static/reference/openapi.json",
    "website/src/generated/openapi-reference.json",
)
GENERATED_MANIFEST = ROOT / "api/openapi/v1/GENERATED-CONSUMERS.json"

# Consumer-specific generators. Each command runs from the repository root.
GENERATORS: tuple[tuple[str, list[str]], ...] = (
    ("admin-ui", ["npm", "run", "contract:generate"]),
    ("admin-ui", ["node", "scripts/generate-response-validators.mjs"]),
    ("admin-ui", ["node", "scripts/generate-contract-matrix.mjs"]),
    ("auth-ui", ["npm", "run", "contract:generate"]),
    ("api", [sys.executable, "scripts/admin_inventory.py"]),
    ("cli", [sys.executable, "scripts/generate-openapi-client.py"]),
    ("website", ["npm", "run", "import:api"]),
    ("website", ["npm", "run", "import:components"]),
)

# Drift checks that must agree with the freshly generated outputs.
VALIDATORS: tuple[tuple[str, list[str]], ...] = (
    ("admin-ui", ["node", "scripts/check-contract.mjs"]),
    ("admin-ui", ["node", "scripts/generate-response-validators.mjs", "--check"]),
    ("admin-ui", ["node", "scripts/generate-contract-matrix.mjs", "--check"]),
    ("auth-ui", ["node", "scripts/check-contract.mjs"]),
    ("api", [sys.executable, "scripts/admin_inventory.py", "--check"]),
    ("cli", [sys.executable, "scripts/check-openapi.py"]),
    ("cli", [sys.executable, "scripts/generate-openapi-client.py", "--check"]),
    ("website", ["npm", "run", "prechecks"]),
)


def sha256(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def _stats(document: dict) -> dict[str, int]:
    paths = document.get("paths") or {}
    operations = 0
    administrative = 0
    for path_item in paths.values():
        if not isinstance(path_item, dict):
            continue
        for method in ("get", "put", "post", "delete", "patch"):
            operation = path_item.get(method)
            if not isinstance(operation, dict):
                continue
            operations += 1
            if (operation.get("tags") or [""])[0] == "admin":
                administrative += 1
    schemas = (document.get("components") or {}).get("schemas") or {}
    return {
        "paths": len(paths),
        "operations": operations,
        "administrativeOperations": administrative,
        "schemas": len(schemas),
    }


def validate_artifact() -> list[str]:
    """Structural validation of the authoritative artifact (no generated consumers)."""
    problems: list[str] = []
    if not ARTIFACT.is_file():
        return [f"authoritative artifact missing: {ARTIFACT.relative_to(ROOT)}"]
    try:
        document = json.loads(ARTIFACT.read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError) as error:
        return [f"authoritative artifact is not valid JSON: {error}"]
    if document.get("openapi") != "3.1.0":
        problems.append("openapi must be 3.1.0")
    version = (document.get("info") or {}).get("version")
    if not isinstance(version, str) or not version:
        problems.append("info.version is missing")
    if document.get("x-melodee-api-major") != "1":
        problems.append("x-melodee-api-major must be 1")
    paths = document.get("paths")
    if not isinstance(paths, dict) or not paths:
        problems.append("paths are missing")
        paths = {}
    schema_names = set(((document.get("components") or {}).get("schemas") or {}).keys())
    operation_ids: set[str] = set()
    prefix = "#/components/schemas/"

    def check_refs(value: object) -> None:
        if isinstance(value, dict):
            reference = value.get("$ref")
            if isinstance(reference, str) and reference.startswith("#/"):
                if reference.startswith(prefix):
                    if reference[len(prefix):] not in schema_names:
                        problems.append(f"unresolved schema ref: {reference}")
            for child in value.values():
                check_refs(child)
        elif isinstance(value, list):
            for child in value:
                check_refs(child)

    check_refs(paths)
    for route, item in paths.items():
        if route != "/healthz" and not route.startswith("/api/v1/"):
            problems.append(f"path outside the versioned surface: {route}")
        if not isinstance(item, dict):
            problems.append(f"path item is not an object: {route}")
            continue
        for method in ("get", "put", "post", "delete", "patch"):
            operation = item.get(method)
            if not isinstance(operation, dict):
                continue
            operation_id = operation.get("operationId")
            if not isinstance(operation_id, str) or not operation_id:
                problems.append(f"missing operationId: {method} {route}")
            elif operation_id in operation_ids:
                problems.append(f"duplicate operationId: {operation_id}")
            else:
                operation_ids.add(operation_id)
            if not operation.get("responses"):
                problems.append(f"missing responses: {method} {route}")
            if "security" not in operation:
                problems.append(f"missing explicit security: {method} {route}")
    return problems


def check() -> list[str]:
    problems: list[str] = []
    if not ARTIFACT.is_file():
        return [f"authoritative artifact missing: {ARTIFACT.relative_to(ROOT)}"]
    document = json.loads(ARTIFACT.read_text(encoding="utf-8"))
    version = document.get("info", {}).get("version")
    digest = sha256(ARTIFACT)
    counts = _stats(document)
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
            recorded = provenance.get("surface") or provenance.get("counts") or {}
            for key, value in counts.items():
                if recorded.get(key) != value:
                    problems.append(
                        f"{component}: PROVENANCE {key} {recorded.get(key)} != {value}"
                    )
    problems.extend(_check_generated_manifest())
    problems.extend(_check_generated_tracked())
    if problems:
        for problem in problems:
            print(f"FAIL: {problem}", file=sys.stderr)
        print("Run `make contracts-generate` to regenerate every consumer artifact.", file=sys.stderr)
    else:
        print("PASS: every consumer vendors the authoritative artifact byte-for-byte; "
              "every generated consumer artifact is current.")
    return problems


def _check_generated_manifest() -> list[str]:
    if not GENERATED_MANIFEST.is_file():
        return [f"generated-consumer manifest missing: {GENERATED_MANIFEST.relative_to(ROOT)}"]
    manifest = json.loads(GENERATED_MANIFEST.read_text(encoding="utf-8"))
    problems: list[str] = []
    for relative, expected in manifest.get("files", {}).items():
        path = ROOT / relative
        if not path.is_file():
            problems.append(f"generated artifact missing: {relative}")
        elif sha256(path) != expected:
            problems.append(f"generated artifact is stale: {relative}")
    return problems


def _check_generated_tracked() -> list[str]:
    """Fail when a contract-generated artifact is not tracked in git.

    A gitignored generated artifact passes a check in a local worktree that
    already ran the generators, but is absent from every fresh CI checkout, so
    the drift gate silently degrades to checking nothing there. Tracked
    generated files keep the gate meaningful in every clone.
    """
    try:
        listing = subprocess.run(
            ["git", "ls-files", "-z", "--", *GENERATED_FILES],
            cwd=ROOT,
            capture_output=True,
            check=True,
        ).stdout.decode("utf-8")
    except (OSError, subprocess.CalledProcessError) as error:
        return [f"cannot verify generated artifacts are tracked in git: {error}"]
    tracked = set(filter(None, listing.split("\0")))
    return [
        f"generated artifact is not tracked in git (CI checkouts will not contain it): {relative}"
        for relative in GENERATED_FILES
        if relative not in tracked
    ]


def write_generated_manifest() -> None:
    files = {relative: sha256(ROOT / relative) for relative in GENERATED_FILES}
    GENERATED_MANIFEST.write_text(
        json.dumps(
            {
                "schema": "melodee-generated-consumer-manifest/1",
                "note": "Generated by scripts/contracts.py generate; do not hand-edit.",
                "files": files,
            },
            indent=2,
            sort_keys=True,
        )
        + "\n",
        encoding="utf-8",
    )


def _refresh_provenance(path: Path, digest: str, size: int, version: str, counts: dict[str, int]) -> None:
    if not path.is_file():
        # The CLI historically pinned the digest in a validator constant. A
        # generated provenance file keeps the drift pin with the vendored bytes.
        document = {
            "schema": "melodee-cli-contract-provenance/1",
            "source": "melodee-api",
            "artifact": "contracts/openapi/v1/openapi.json",
            "sourcePath": "api/openapi/v1/openapi.json",
            "openapi": "3.1.0",
            "apiMajor": "1",
        }
    else:
        document = json.loads(path.read_text(encoding="utf-8"))
    document["artifactSha256"] = digest
    document["artifactBytes"] = size
    document["contractVersion"] = version
    key = "counts" if "counts" in document else "surface"
    document[key] = {**document.get(key, {}), **counts}
    path.write_text(json.dumps(document, indent=2) + "\n", encoding="utf-8")


def sync() -> int:
    digest = sha256(ARTIFACT)
    size = ARTIFACT.stat().st_size
    document = json.loads(ARTIFACT.read_text(encoding="utf-8"))
    version = document.get("info", {}).get("version")
    counts = _stats(document)
    for _component, (artifact, provenance) in CONSUMERS.items():
        artifact.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(ARTIFACT, artifact)
        print(f"vendored api/openapi/v1/openapi.json -> {artifact.relative_to(ROOT)} ({digest[:12]})")
        _refresh_provenance(provenance, digest, size, version, counts)
    _refresh_provenance(ROOT / "api/openapi/v1/PROVENANCE.json", digest, size, version, counts)
    print(f"{version}: {counts['paths']} paths, {counts['operations']} operations, "
          f"{counts['administrativeOperations']} administrative, {counts['schemas']} schemas.")
    return 0


def _run(component: str, command: list[str]) -> bool:
    cwd = ROOT / component
    print(f"[{component}] $ {' '.join(command)}", flush=True)
    result = subprocess.run(command, cwd=cwd)
    if result.returncode != 0:
        print(f"FAIL: [{component}] {' '.join(command)} exited {result.returncode}", file=sys.stderr)
        return False
    return True


def generate() -> int:
    problems = validate_artifact()
    if problems:
        for problem in problems:
            print(f"FAIL: {problem}", file=sys.stderr)
        return 1
    sync()
    for component, command in GENERATORS:
        if not _run(component, command):
            return 1
    failed = False
    for component, command in VALIDATORS:
        if not _run(component, command):
            failed = True
    write_generated_manifest()
    if check():
        failed = True
    if failed:
        print("FAIL: contract regeneration did not produce a consistent tree.", file=sys.stderr)
        return 1
    print("PASS: contract regeneration complete; every generated consumer is current.")
    return 0


def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("command", choices=("check", "sync", "generate"))
    args = parser.parse_args(argv)
    if args.command == "sync":
        return sync()
    if args.command == "generate":
        return generate()
    return 1 if check() else 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
