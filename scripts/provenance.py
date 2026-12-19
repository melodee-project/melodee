#!/usr/bin/env python3
"""Capture and verify the exact source contents behind a built component image.

Revision labels alone are not provenance: a dirty working tree built after a
change would still be labelled with HEAD. This tool records a *content
identity* instead and makes the build prove it:

* ``revision`` — the Git commit the build was based on (or ``unknown``);
* ``dirty`` — whether tracked/untracked (non-ignored) files differ;
* ``sha256`` — a deterministic digest over the paths and bytes of the exact
  working-tree files that make up the build, so two different source contents
  cannot share an identity;
* image labels ``io.melodee.source.{revision,dirty,sha256}`` written by the
  Dockerfiles from these same build arguments.

Candidate/release builds must be clean: ``build --candidate`` refuses a dirty
working tree, refuses a Git checkout that cannot be identified, and re-checks the
identity after the build so sources cannot change underneath it. Development
builds may be dirty, but the dirty flag and content digest are recorded
explicitly in the image and the manifest. ``verify`` re-derives the identity and
compares it with the manifest and the image labels, and can read the served
``version.json`` from a UI image so a relabelled image cannot pass.

Usage::

    python3 scripts/provenance.py show
    python3 scripts/provenance.py build api --tag melodee-api:ci
    python3 scripts/provenance.py build api --tag melodee-api:ci --candidate --manifest /tmp/manifest.json
    python3 scripts/provenance.py verify --manifest /tmp/manifest.json --require-clean
    python3 scripts/provenance.py verify --manifest /tmp/manifest.json --served

Exit codes: 0 verified, 1 verification/build-policy failure, 2 tooling error.
"""

from __future__ import annotations

import argparse
import fnmatch
import hashlib
import json
import os
import re
import subprocess
import sys
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
IGNORED_DIRS = {".git", "node_modules", "target", "dist", "build", "coverage", ".venv", "venv",
                "__pycache__", ".pytest_cache", ".mypy_cache", ".ruff_cache", "playwright-report",
                "test-results", ".prechecks"}
COMPONENTS = {
    "api": {"path": "api", "version_file": "VERSION", "version_arg": "VERSION"},
    "admin-ui": {"path": "admin-ui", "version_file": "VERSION", "version_arg": "APP_VERSION"},
    "auth-ui": {"path": "auth-ui", "version_file": "VERSION", "version_arg": "APP_VERSION"},
    "cli": {"path": "cli", "version_file": "VERSION", "version_arg": "VERSION"},
}
SERVED_VERSION_JSON = {
    "admin-ui": "/usr/share/nginx/html/admin/version.json",
    "auth-ui": "/usr/share/nginx/html/version.json",
}
MANIFEST_SCHEMA = "melodee-build-manifest/2"
SHA256_RE = re.compile(r"^sha256:[a-f0-9]{64}$")


class ProvenanceError(Exception):
    """A build or verification precondition failed."""


def _run(command: list[str], *, cwd: Path = ROOT, check: bool = True, timeout: int = 600) -> subprocess.CompletedProcess:
    try:
        result = subprocess.run(command, cwd=str(cwd), capture_output=True, text=True, timeout=timeout)
    except FileNotFoundError as error:
        raise ProvenanceError(f"required command not found: {command[0]}") from error
    except subprocess.TimeoutExpired as error:
        raise ProvenanceError(f"command timed out: {' '.join(command[:3])}") from error
    if check and result.returncode != 0:
        detail = (result.stderr or result.stdout).strip().splitlines()
        raise ProvenanceError(f"command failed ({result.returncode}): {' '.join(command)}: "
                              f"{detail[-1] if detail else 'no output'}")
    return result


def git(*args: str, check: bool = True) -> subprocess.CompletedProcess:
    return _run(["git", "-C", str(ROOT), *args], check=check, timeout=120)


def git_available() -> bool:
    result = git("rev-parse", "--verify", "--quiet", "HEAD", check=False)
    return result.returncode == 0


# Build-context directories that are never part of a component image, whether or
# not a component .dockerignore happens to name them.
IGNORED_COMPONENT_PARTS = {
    ".git", "node_modules", "target", "dist", "build", "coverage", ".venv",
    "venv", "__pycache__", ".pytest_cache", ".mypy_cache", ".ruff_cache",
    "playwright-report", "test-results", ".prechecks",
}


def dockerignore_patterns(component_dir: Path) -> list[str]:
    """Read the component's Docker build-context exclusion rules."""
    path = component_dir / ".dockerignore"
    if not path.is_file():
        return []
    patterns = []
    for raw in path.read_text(encoding="utf-8", errors="replace").splitlines():
        line = raw.strip()
        if not line or line.startswith("#"):
            continue
        patterns.append(line)
    return patterns


def _dockerignore_matches(relative: str, pattern: str) -> bool:
    pattern = pattern.removeprefix("./").rstrip("/")
    if not pattern:
        return False
    if fnmatch.fnmatchcase(relative, pattern):
        return True
    # A bare name (no slash) excludes any matching path component. This covers
    # Dockerfile/context conventions such as `target` or `design`.
    if "/" not in pattern and any(
        fnmatch.fnmatchcase(part, pattern) for part in relative.split("/")
    ):
        return True
    # A literal path excludes itself and its descendants.
    if not any(character in pattern for character in "*?["):
        return relative == pattern or relative.startswith(pattern + "/")
    return False


def _dockerignored(relative: str, patterns: list[str]) -> bool:
    excluded = False
    for raw in patterns:
        negated = raw.startswith("!")
        pattern = raw[1:].strip() if negated else raw
        if not pattern:
            continue
        if _dockerignore_matches(relative, pattern):
            excluded = not negated
    return excluded


def component_files(component: str) -> list[str]:
    """Component-relative files that form the Docker build context.

    Mirrors the component `.dockerignore` plus build-output directories, so the
    candidate snapshot, provenance verification and the image build all describe
    the same set of paths.
    """
    base = ROOT / COMPONENTS[component]["path"]
    patterns = dockerignore_patterns(base)
    files: list[str] = []
    for directory, subdirectories, names in os.walk(base):
        relative_dir = os.path.relpath(directory, base)
        kept = []
        for name in sorted(subdirectories):
            relative = name if relative_dir == "." else f"{relative_dir}/{name}"
            if name in IGNORED_COMPONENT_PARTS:
                continue
            if _dockerignored(relative, patterns) or _dockerignored(relative + "/", patterns):
                continue
            kept.append(name)
        subdirectories[:] = kept
        for name in sorted(names):
            relative = name if relative_dir == "." else f"{relative_dir}/{name}"
            if any(part in IGNORED_COMPONENT_PARTS for part in relative.split("/")):
                continue
            if _dockerignored(relative, patterns):
                continue
            files.append(relative)
    return sorted(files)


def _content_digest(base: Path, files: list[str]) -> str:
    digest = hashlib.sha256()
    digest.update(b"melodee-source-identity/1\0")
    for relative in sorted(files):
        path = base / relative
        digest.update(relative.encode("utf-8", "surrogateescape"))
        digest.update(b"\0")
        try:
            data = path.read_bytes()
        except FileNotFoundError:
            digest.update(b"missing")
        else:
            digest.update(hashlib.sha256(data).digest())
        digest.update(b"\0")
    return "sha256:" + digest.hexdigest()


def directory_content_identity(directory: Path) -> dict:
    """Digest a copied build snapshot using component-relative paths."""
    files = []
    for path in directory.rglob("*"):
        if not path.is_file():
            continue
        relative = path.relative_to(directory).as_posix()
        if any(part in IGNORED_COMPONENT_PARTS for part in relative.split("/")):
            continue
        if _dockerignored(relative, dockerignore_patterns(directory)):
            continue
        files.append(relative)
    return {"sha256": _content_digest(directory, files), "fileCount": len(files)}


def component_source_identity(component: str) -> dict:
    """Content identity of a component's actual Docker build context."""
    base = ROOT / COMPONENTS[component]["path"]
    files = component_files(component)
    available = git_available()
    if available:
        revision = git("rev-parse", "HEAD").stdout.strip()
        status = git("status", "--porcelain=v1", "--untracked-files=all", "--",
                     COMPONENTS[component]["path"]).stdout
        dirty_files = sorted({line[3:].strip() for line in status.splitlines() if line[3:].strip()})
        state = "clean" if not dirty_files else "dirty"
    else:
        revision = "unknown"
        dirty_files = []
        state = "unidentified"
    return {
        "revision": revision,
        "dirty": state != "clean",
        "state": state,
        "dirtyFiles": dirty_files,
        "dirtyFileCount": len(dirty_files),
        "sha256": _content_digest(base, files),
        "fileCount": len(files),
        "identityScope": (
            f"component Docker build context under {COMPONENTS[component]['path']}/: "
            ".dockerignore-filtered component-relative paths and bytes"
        ),
    }


def repo_files(scope: str | None = None) -> list[str]:
    """Tracked plus untracked non-ignored files, matching the build content.

    ``scope`` limits the identity to one component directory so an unrelated
    edit cannot invalidate (or be hidden by) that component's image identity.
    """
    pathspec = ["--", scope] if scope else []
    if git_available():
        result = git("ls-files", "-z", "--cached", "--others", "--exclude-standard", *pathspec)
        return sorted({path for path in result.stdout.split("\0") if path})
    base_dir = ROOT / scope if scope else ROOT
    files = []
    for base, directories, names in os.walk(base_dir):
        directories[:] = sorted(name for name in directories if name not in IGNORED_DIRS)
        for name in sorted(names):
            files.append(os.path.relpath(os.path.join(base, name), ROOT))
    return files


def source_identity(component: str | None = None) -> dict:
    """Content identity of a component tree (or the whole repository)."""
    if component:
        return component_source_identity(component)
    scope = None
    available = git_available()
    if available:
        revision = git("rev-parse", "HEAD").stdout.strip()
        pathspec = ["--", scope] if scope else []
        status = git("status", "--porcelain=v1", "--untracked-files=all", *pathspec).stdout
        dirty_files = sorted({line[3:].strip() for line in status.splitlines() if line[3:].strip()})
        state = "clean" if not dirty_files else "dirty"
    else:
        revision = "unknown"
        dirty_files = []
        state = "unidentified"
    files = repo_files(scope)
    digest = hashlib.sha256()
    digest.update(b"melodee-source-identity/1\0")
    for relative in files:
        path = ROOT / relative
        digest.update(relative.encode("utf-8", "surrogateescape"))
        digest.update(b"\0")
        try:
            data = path.read_bytes()
        except FileNotFoundError:
            digest.update(b"missing")
        else:
            digest.update(hashlib.sha256(data).digest())
        digest.update(b"\0")
    return {
        "revision": revision,
        "dirty": state != "clean",
        "state": state,
        "dirtyFiles": dirty_files,
        "dirtyFileCount": len(dirty_files),
        "sha256": "sha256:" + digest.hexdigest(),
        "fileCount": len(files),
        "identityScope": f"git working tree under {scope}/: tracked + untracked non-ignored paths and bytes"
        if scope else "git working tree: tracked + untracked non-ignored paths and bytes",
    }


def component_version(component: str) -> str:
    return (ROOT / COMPONENTS[component]["path"] / COMPONENTS[component]["version_file"]).read_text(
        encoding="utf-8").strip()


def contract_sha256(component: str) -> str | None:
    directory = ROOT / COMPONENTS[component]["path"]
    for relative in ("contracts/openapi/v1/openapi.json", "openapi/v1/openapi.json"):
        artifact = directory / relative
        if artifact.is_file():
            return hashlib.sha256(artifact.read_bytes()).hexdigest()
    return None


def dockerfile_bases(component: str) -> list[dict]:
    path = ROOT / COMPONENTS[component]["path"] / "Dockerfile"
    bases = []
    for number, line in enumerate(path.read_text(encoding="utf-8").splitlines(), 1):
        if line.startswith("FROM "):
            bases.append({"line": number, "instruction": line.split(" #", 1)[0].strip()})
    return bases


def image_inspect(tag: str) -> dict:
    result = _run(["docker", "image", "inspect", tag, "--format", "{{json .}}"], timeout=120)
    try:
        return json.loads(result.stdout)
    except json.JSONDecodeError as error:
        raise ProvenanceError(f"cannot parse image inspection for {tag}") from error


def image_labels(tag: str) -> dict[str, str]:
    inspected = image_inspect(tag)
    labels = (inspected.get("Config") or {}).get("Labels") or {}
    return {str(key): str(value) for key, value in labels.items()}


def image_identity(tag: str) -> dict:
    inspected = image_inspect(tag)
    return {
        "tag": tag,
        "id": inspected.get("Id"),
        "repoDigests": sorted(inspected.get("RepoDigests") or []),
        "labels": image_labels(tag),
    }


def expected_labels(component: str, identity: dict) -> dict[str, str]:
    return {
        "io.melodee.source.revision": identity["revision"],
        "io.melodee.source.dirty": "true" if identity["dirty"] else "false",
        "io.melodee.source.sha256": identity["sha256"],
    }


def served_version_json(tag: str, component: str) -> dict:
    path = SERVED_VERSION_JSON.get(component)
    if not path:
        raise ProvenanceError(f"{component}: no served version artifact is defined")
    result = _run(["docker", "run", "--rm", "--network", "none", "--entrypoint", "cat", tag, path],
                  timeout=120)
    try:
        return json.loads(result.stdout)
    except json.JSONDecodeError as error:
        raise ProvenanceError(f"{component}: served {path} is not valid JSON") from error


def write_manifest(manifest: dict, path: Path | None) -> None:
    if path is None:
        print(json.dumps(manifest, indent=2))
        return
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(manifest, indent=2) + "\n", encoding="utf-8")
    print(f"recorded build provenance in {path}")


def build_manifest(component: str, tag: str, identity: dict | None = None) -> dict:
    identity = identity or source_identity(component)
    labels = image_labels(tag)
    image = image_identity(tag)
    expected = expected_labels(component, identity)
    problems = [f"{key}: image label {labels.get(key)!r} != {value!r}"
                for key, value in expected.items() if labels.get(key) != value]
    if labels.get("io.melodee.source.revision") == "unrecorded":
        problems.append("image carries the 'unrecorded' provenance defaults; build through this tool")
    if problems:
        raise ProvenanceError("; ".join(problems))
    served = None
    if component in SERVED_VERSION_JSON:
        served = served_version_json(tag, component)
        if served.get("sourceRevision") != identity["revision"]:
            raise ProvenanceError(
                f"{component}: served version.json sourceRevision {served.get('sourceRevision')!r} "
                f"does not match the recorded revision {identity['revision']!r}"
            )
    return {
        "schema": MANIFEST_SCHEMA,
        "generatedAt": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
        "component": component,
        "applicationVersion": component_version(component),
        "source": identity,
        "image": {**image, "servedVersionJson": served},
        "bases": dockerfile_bases(component),
        "contractSha256": contract_sha256(component),
        "reproducibility": [
            "Base images are pinned by multi-arch index digest in the Dockerfile.",
            "Application dependencies install from the committed lockfile with --locked/npm ci.",
            "Byte-identical rebuilds are not claimed: OS package mirrors and build timestamps are not frozen.",
        ],
    }


def build_component(component: str, tag: str, *, candidate: bool, allow_dirty: bool,
                    manifest_path: Path | None) -> dict:
    if component not in COMPONENTS:
        raise ProvenanceError(f"unknown component: {component}")
    before = source_identity(component)
    if candidate and not allow_dirty:
        if before["state"] != "clean":
            raise ProvenanceError(
                "candidate build requires a clean, identified source tree; "
                f"state={before['state']} dirtyFiles={before['dirtyFileCount']} "
                f"({', '.join(before['dirtyFiles'][:5])}{' ...' if before['dirtyFileCount'] > 5 else ''})"
            )
    elif before["dirty"]:
        print(
            f"WARNING: development build from {before['state']} sources "
            f"({before['dirtyFileCount']} changed path(s)); recording dirty=true "
            f"source {before['sha256']}",
            file=sys.stderr,
        )
    directory = COMPONENTS[component]["path"]
    version = component_version(component)
    command = [
        "docker", "build",
        "--build-arg", f"{COMPONENTS[component]['version_arg']}={version}",
        "--build-arg", f"SOURCE_REVISION={before['revision']}",
        "--build-arg", f"SOURCE_DIRTY={'true' if before['dirty'] else 'false'}",
        "--build-arg", f"SOURCE_SHA256={before['sha256']}",
        "--build-context", f"melodee-metadata={ROOT / 'shared' / 'melodee-metadata'}",
        "--tag", tag,
        directory,
    ]
    print(f"building {component} -> {tag} from source {before['sha256']} ({before['state']})")
    _run(command, timeout=3600)
    after = source_identity(component)
    changed = after["sha256"] != before["sha256"] or after["revision"] != before["revision"]
    if changed and candidate:
        raise ProvenanceError(
            "source contents changed during the candidate build; the image was built from an "
            "unrecorded mixture. Discard it and rebuild from a stable tree."
        )
    manifest = build_manifest(component, tag, identity=before)
    manifest["mode"] = "candidate" if candidate else "development"
    manifest["source"]["changedDuringBuild"] = changed
    if changed:
        manifest["source"]["sha256AfterBuild"] = after["sha256"]
        print(
            "WARNING: source contents changed during the development build; the image is "
            f"recorded against the {before['sha256']} state and is not claimed to match the "
            f"current tree ({after['sha256']}). Rebuild from a stable tree.",
            file=sys.stderr,
        )
    write_manifest(manifest, manifest_path)
    print(f"VERIFIED: {component} {tag} labels and served identity match source {manifest['source']['sha256']} "
          f"(dirty={str(manifest['source']['dirty']).lower()})")
    return manifest


def verify_manifest(manifest_path: Path, *, require_clean: bool, served: bool) -> None:
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    if manifest.get("schema") != MANIFEST_SCHEMA:
        raise ProvenanceError(f"unsupported manifest schema: {manifest.get('schema')!r}")
    identity = source_identity(manifest["component"])
    recorded = manifest["source"]
    problems = []
    if identity["sha256"] != recorded["sha256"]:
        problems.append(
            f"source contents changed since the build: recorded {recorded['sha256']} "
            f"now {identity['sha256']}"
        )
    if identity["revision"] != recorded["revision"]:
        problems.append(f"revision changed: recorded {recorded['revision']} now {identity['revision']}")
    if require_clean and (recorded.get("dirty") or identity["dirty"]):
        problems.append(
            f"candidate verification requires clean sources; recorded dirty={recorded.get('dirty')} "
            f"current dirty={identity['dirty']}"
        )
    if problems:
        raise ProvenanceError("; ".join(problems))
    component = manifest["component"]
    tag = manifest["image"]["tag"]
    labels = image_labels(tag)
    for key, value in expected_labels(component, recorded).items():
        if labels.get(key) != value:
            problems.append(f"{tag}: label {key}={labels.get(key)!r} != {value!r}")
    inspected = image_inspect(tag)
    if manifest["image"].get("id") and inspected.get("Id") != manifest["image"]["id"]:
        problems.append(f"{tag}: image id {inspected.get('Id')} != recorded {manifest['image']['id']}")
    if served and component in SERVED_VERSION_JSON:
        artifact = served_version_json(tag, component)
        if artifact.get("sourceRevision") != recorded["revision"]:
            problems.append(
                f"{tag}: served version.json revision {artifact.get('sourceRevision')!r} "
                f"!= recorded {recorded['revision']!r}"
            )
    if problems:
        raise ProvenanceError("; ".join(problems))
    print(
        f"PASS: {component} {tag} manifest, image labels and source identity agree "
        f"({recorded['sha256']}, dirty={str(recorded['dirty']).lower()})"
    )


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = parser.add_subparsers(dest="action", required=True)

    sub.add_parser("show", help="print the current source content identity")

    build = sub.add_parser("build", help="build one component and record its provenance")
    build.add_argument("component", choices=sorted(COMPONENTS))
    build.add_argument("--tag", required=True)
    build.add_argument("--candidate", action="store_true",
                       help="release/candidate policy: reject dirty or unidentified sources")
    build.add_argument("--allow-dirty", action="store_true",
                       help="explicitly allow recorded dirty development inputs")
    build.add_argument("--manifest", type=Path)

    verify = sub.add_parser("verify", help="verify a recorded manifest against sources and the image")
    verify.add_argument("--manifest", type=Path, required=True)
    verify.add_argument("--require-clean", action="store_true")
    verify.add_argument("--served", action="store_true", help="also read the UI served version.json")

    args = parser.parse_args()
    try:
        if args.action == "show":
            print(json.dumps(source_identity(), indent=2))
            return 0
        if args.action == "build":
            build_component(args.component, args.tag, candidate=args.candidate,
                            allow_dirty=args.allow_dirty, manifest_path=args.manifest)
            return 0
        verify_manifest(args.manifest, require_clean=args.require_clean, served=args.served)
        return 0
    except ProvenanceError as error:
        print(f"ERROR: {error}", file=sys.stderr)
        return 1
    except (OSError, ValueError, KeyError) as error:
        print(f"ERROR: provenance tooling failed: {error}", file=sys.stderr)
        return 2


if __name__ == "__main__":
    sys.exit(main())
