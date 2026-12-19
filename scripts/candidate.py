#!/usr/bin/env python3
"""Build and verify an immutable *local* distribution candidate.

This does **not** publish anything. It builds the four first-party images from
this repository's component sources, records the image ID (content address), the
source revision/dirty flag and the source-content SHA-256 in a manifest, and
re-reads the image labels to prove that the tag still resolves to the recorded
artifact. A local tag is mutable; the image ID and the recorded digest are the
identity that the qualification scripts deploy by.

Candidate policy (clean tree, identified revision) is enforced with
``--require-clean``; a remediation branch is normally dirty while multiple
owners edit, so a dirty build is recorded explicitly and is *not* a release
candidate. It is still usable for local first-run/restore/upgrade qualification.

Usage::

    python3 scripts/candidate.py build --prefix melodee-qual/abc123 \
        --out dev/qualification/abc123
    python3 scripts/candidate.py verify --manifest dev/qualification/abc123/candidate.json
"""

from __future__ import annotations

import argparse
import json
import shutil
import subprocess
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import provenance  # noqa: E402

ROOT = Path(__file__).resolve().parents[1]
COMPONENTS = ("api", "admin-ui", "auth-ui", "cli")



class CandidateError(Exception):
    """A local candidate build/verification policy failure."""


def tag_for(prefix: str, component: str) -> str:
    return f"{prefix}/{component}:local"


def _image_identity(tag: str) -> dict:
    try:
        inspected = provenance.image_inspect(tag)
    except provenance.ProvenanceError as error:
        raise CandidateError(str(error)) from error
    return {
        "tag": tag,
        "id": inspected.get("Id"),
        "labels": provenance.image_labels(tag),
        "created": inspected.get("Created"),
    }


def snapshot_identity(directory: Path, *, revision: str, dirty: bool,
                      repo_dirty_files: list[str]) -> dict:
    """Digest the exact files handed to Docker, with the shared algorithm.

    ``provenance.directory_content_identity`` is also used by
    ``provenance.source_identity``; one implementation prevents the
    component-relative/repo-relative mismatch that made both verifiers fail.
    """
    identity = provenance.directory_content_identity(directory)
    return {
        "revision": revision,
        "dirty": dirty,
        "state": "dirty" if dirty else "clean",
        "dirtyFiles": repo_dirty_files,
        "dirtyFileCount": len(repo_dirty_files),
        "sha256": identity["sha256"],
        "fileCount": identity["fileCount"],
        "identityScope": f"immutable build snapshot of {directory.name}: copied paths and bytes",
    }


def copy_snapshot(component: str, destination: Path) -> None:
    """Copy exactly the files the shared build-context rules select."""
    if destination.exists():
        shutil.rmtree(destination)
    destination.mkdir(parents=True, exist_ok=True)
    source = ROOT / component
    for relative in provenance.component_files(component):
        target = destination / relative
        target.parent.mkdir(parents=True, exist_ok=True)
        shutil.copy2(source / relative, target)


def build_snapshot(component: str, tag: str, out: Path, require_clean: bool) -> tuple[dict, dict]:
    repo = provenance.source_identity(component)
    if require_clean and repo["dirty"]:
        raise CandidateError(
            f"{component}: --require-clean refuses {repo['dirtyFileCount']} changed path(s) "
            "in a dirty tree; commit or use a clean checkout first"
        )
    snapshots = out / "snapshots"
    snapshots.mkdir(parents=True, exist_ok=True)
    destination = snapshots / component
    # Copy twice if repository edits land during the copy, so the recorded digest
    # always describes exactly the bytes the Docker build context received.
    for _attempt in range(2):
        before = provenance.source_identity(component)
        copy_snapshot(component, destination)
        after = provenance.source_identity(component)
        if before["sha256"] == after["sha256"] and before["revision"] == after["revision"]:
            break
    else:
        raise CandidateError(f"{component}: repository changed while snapshotting; retry later")
    shared_snapshot = snapshots / "shared" / "melodee-metadata"
    if shared_snapshot.exists():
        shutil.rmtree(shared_snapshot)
    shutil.copytree(
        ROOT / "shared" / "melodee-metadata",
        shared_snapshot,
        ignore=shutil.ignore_patterns("target", "dist", ".git", "__pycache__", "*.pyc"),
    )
    identity = snapshot_identity(destination, revision=before["revision"],
                                 dirty=before["dirty"], repo_dirty_files=before["dirtyFiles"])
    info = provenance.COMPONENTS[component]
    command = [
        "docker", "build",
        "--build-arg", f"{info['version_arg']}={provenance.component_version(component)}",
        "--build-arg", f"SOURCE_REVISION={identity['revision']}",
        "--build-arg", f"SOURCE_DIRTY={'true' if identity['dirty'] else 'false'}",
        "--build-arg", f"SOURCE_SHA256={identity['sha256']}",
        "--build-context", f"melodee-metadata={shared_snapshot}",
        "--tag", tag, str(destination),
    ]
    print(f"building {component} -> {tag} from immutable snapshot "
          f"{identity['sha256']} ({identity['fileCount']} files, dirty={identity['dirty']})")
    result = subprocess.run(command, cwd=str(ROOT), capture_output=True, text=True, check=False)
    if result.returncode != 0:
        detail = (result.stderr or result.stdout).strip().splitlines()
        raise CandidateError(f"{component}: docker build failed: "
                             f"{detail[-1] if detail else 'no output'}")
    manifest = provenance.build_manifest(component, tag, identity=identity)
    manifest["mode"] = "local-candidate"
    manifest["releaseCandidate"] = not identity["dirty"]
    manifest["sourceChangedDuringBuild"] = False
    manifest["snapshot"] = True
    return manifest, identity


def build(prefix: str, out: Path, require_clean: bool) -> dict:
    out.mkdir(parents=True, exist_ok=True)
    out.chmod(0o700)
    components = {}
    for component in COMPONENTS:
        tag = tag_for(prefix, component)
        manifest_path = out / f"{component}.json"
        manifest, identity = build_snapshot(component, tag, out, require_clean)
        manifest_path.write_text(json.dumps(manifest, indent=2) + "\n", encoding="utf-8")
        components[component] = {
            "tag": tag,
            "imageId": manifest["image"]["id"],
            "source": manifest["source"],
            "releaseCandidate": manifest["releaseCandidate"],
            "sourceChangedDuringBuild": False,
            "snapshot": True,
            "manifest": str(manifest_path),
        }
    distribution = {
        "schema": "melodee-local-candidate/1",
        "generatedAt": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
        "productVersion": (ROOT / "VERSION").read_text().strip(),
        "distributionLockStatus": json.loads((ROOT / "versions.lock.json").read_text()).get("status"),
        "published": False,
        "releaseCandidate": all(item["releaseCandidate"] for item in components.values()),
        "components": components,
    }
    path = out / "candidate.json"
    path.write_text(json.dumps(distribution, indent=2) + "\n", encoding="utf-8")
    print(f"recorded local candidate manifest in {path}")
    print("NOT PUBLISHED: no registry push, tag or release was created.")
    if not distribution["releaseCandidate"]:
        print("MODE: dirty local candidate; not a release candidate (releaseCandidate=false).")
    return distribution


def _verify_component(component: str, entry: dict, strict: bool) -> list[str]:
    problems: list[str] = []
    image = _image_identity(entry["tag"])
    if image["id"] != entry["imageId"]:
        problems.append(f"{entry['tag']}: image id {image['id']} != recorded {entry['imageId']}")
    source = entry["source"]
    expected = {
        "io.melodee.source.revision": source["revision"],
        "io.melodee.source.dirty": "true" if source["dirty"] else "false",
        "io.melodee.source.sha256": source["sha256"],
    }
    for key, value in expected.items():
        if image["labels"].get(key) != value:
            problems.append(f"{entry['tag']}: label {key}={image['labels'].get(key)!r} != {value!r}")
    if image["labels"].get("io.melodee.source.revision") == "unrecorded":
        problems.append(f"{entry['tag']}: unrecorded provenance labels")
    if strict:
        current = provenance.source_identity(component)
        if current["sha256"] != source["sha256"] or current["revision"] != source["revision"]:
            problems.append(
                f"{component}: current sources ({current['sha256']}) differ from the built "
                f"artifact ({source['sha256']})"
            )
    return problems


def verify(manifest_path: Path, strict: bool) -> None:
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    if manifest.get("schema") != "melodee-local-candidate/1":
        raise CandidateError(f"unsupported manifest schema: {manifest.get('schema')!r}")
    if manifest.get("published") is not False:
        raise CandidateError("local candidate manifest must record published=false")
    problems: list[str] = []
    for component, entry in manifest["components"].items():
        problems.extend(_verify_component(component, entry, strict))
    if problems:
        raise CandidateError("; ".join(problems))
    mode = "release candidate" if manifest.get("releaseCandidate") else "dirty local candidate"
    print(f"PASS: {len(manifest['components'])} local artifacts match their recorded ID, labels "
          f"and source digest ({mode}, not published).")
    if strict:
        print("PASS: current source tree still matches the recorded artifact source.")


def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__,
                                     formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = parser.add_subparsers(dest="action", required=True)
    build_parser = sub.add_parser("build", help="build and record local candidate images")
    build_parser.add_argument("--prefix", required=True,
                              help="local image repository prefix, e.g. melodee-qual/abc123")
    build_parser.add_argument("--out", required=True, type=Path)
    build_parser.add_argument("--require-clean", action="store_true",
                              help="release-candidate policy: refuse a dirty or unidentified tree")
    verify_parser = sub.add_parser("verify", help="verify a local candidate manifest")
    verify_parser.add_argument("--manifest", required=True, type=Path)
    verify_parser.add_argument("--strict", action="store_true",
                               help="also require the current source tree to match the artifact")
    args = parser.parse_args(argv)
    try:
        if args.action == "build":
            build(args.prefix, args.out, args.require_clean)
        else:
            verify(args.manifest, args.strict)
    except (CandidateError, provenance.ProvenanceError) as error:
        print(f"ERROR: {error}", file=sys.stderr)
        return 1
    except (OSError, ValueError, KeyError) as error:
        print(f"ERROR: {error}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
