#!/usr/bin/env python3
"""Compare the authoritative OpenAPI artifact with a historical revision.

The comparison separates release metadata (version, description, license,
contract status and provenance) from the functional wire contract (paths,
operations, schemas, security, servers). A release-baseline reset may change the
former; it must not change the latter.

    python3 scripts/openapi_diff.py --old-ref HEAD --expect-identical
    python3 scripts/openapi_diff.py --old-ref 1.7.0 --stem openapi-diff-1.7.0-to-1.8.0

The old artifact is read from Git (`<ref>:openapi/v1/openapi.json`), so the
pre-reset contract remains the comparison source without being rewritten into the
working tree.
"""

from __future__ import annotations

import argparse
import copy
import hashlib
import json
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
NEW = ROOT / "openapi" / "v1" / "openapi.json"
EVIDENCE = ROOT / "design" / "evidence" / "implementation"
METHODS = {"get", "post", "put", "delete", "patch"}
METADATA_INFO_KEYS = {"version", "description", "license", "summary"}
METADATA_TOP_KEYS = {"x-melodee-contract-status", "x-melodee-contract-provenance"}


def operations(document: dict) -> dict[str, dict]:
    result = {}
    for path, item in document["paths"].items():
        for method, operation in item.items():
            if method in METHODS:
                result[f"{method.upper()} {path}"] = operation
    return result


def functional_surface(document: dict) -> dict:
    """The observable contract with release metadata removed."""
    result = copy.deepcopy(document)
    info = result.get("info", {})
    for key in METADATA_INFO_KEYS:
        info.pop(key, None)
    for key in METADATA_TOP_KEYS:
        result.pop(key, None)
    return result


def git_artifact(ref: str) -> tuple[dict, bytes]:
    # Resolve the artifact path from the repository root so the tool works both
    # inside the monorepo (api/openapi/...) and from a standalone API checkout.
    toplevel = subprocess.check_output(
        ["git", "rev-parse", "--show-toplevel"], cwd=ROOT, text=True
    ).strip()
    repo_path = NEW.resolve().relative_to(toplevel).as_posix()
    raw = subprocess.check_output(["git", "show", f"{ref}:{repo_path}"], cwd=ROOT)
    return json.loads(raw), raw


def diff_keys(old: dict, new: dict) -> list[str]:
    return sorted(key for key in set(old) | set(new) if old.get(key) != new.get(key))


def metadata_changes(old: dict, new: dict) -> list[dict]:
    changes = []
    for key in sorted(METADATA_INFO_KEYS):
        before, after = old.get("info", {}).get(key), new.get("info", {}).get(key)
        if before != after:
            changes.append({"field": f"info.{key}", "old": before, "new": after})
    for key in sorted(METADATA_TOP_KEYS):
        before, after = old.get(key), new.get(key)
        if before != after:
            changes.append({"field": key, "old": before, "new": after})
    return changes


def functional_changes(old: dict, new: dict) -> list[str]:
    changes: list[str] = []
    old_ops, new_ops = operations(old), operations(new)
    changes += [f"added operation {key}" for key in sorted(set(new_ops) - set(old_ops))]
    changes += [f"removed operation {key}" for key in sorted(set(old_ops) - set(new_ops))]
    changes += [
        f"changed operation {key}"
        for key in sorted(set(old_ops) & set(new_ops))
        if old_ops[key] != new_ops[key]
    ]

    old_components = old.get("components", {})
    new_components = new.get("components", {})
    for name in diff_keys(old_components, new_components):
        if name == "schemas":
            old_schemas = old_components.get("schemas", {})
            new_schemas = new_components.get("schemas", {})
            changes += [
                f"added schema {key}" for key in sorted(set(new_schemas) - set(old_schemas))
            ]
            changes += [
                f"removed schema {key}" for key in sorted(set(old_schemas) - set(new_schemas))
            ]
            changes += [
                f"changed schema {key}"
                for key in sorted(set(old_schemas) & set(new_schemas))
                if old_schemas[key] != new_schemas[key]
            ]
        else:
            changes.append(f"changed components.{name}")

    for key in ("openapi", "x-melodee-api-major", "servers", "security"):
        if old.get(key) != new.get(key):
            changes.append(f"changed {key}")
    return changes


def main() -> int:
    parser = argparse.ArgumentParser(
        description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter
    )
    parser.add_argument("--old-ref", default="HEAD", help="Git revision of the previous artifact")
    parser.add_argument("--stem", help="evidence file stem (default derives from versions)")
    parser.add_argument(
        "--expect-identical",
        action="store_true",
        help="fail when the functional wire contract differs (release-baseline reset)",
    )
    args = parser.parse_args()

    old, old_raw = git_artifact(args.old_ref)
    new = json.loads(NEW.read_text(encoding="utf-8"))
    new_raw = NEW.read_bytes()
    old_ops, new_ops = operations(old), operations(new)
    changes = functional_changes(old, new)
    metadata = metadata_changes(old, new)
    old_version, new_version = old["info"]["version"], new["info"]["version"]
    stem = args.stem or f"openapi-diff-{old_version}-to-{new_version}"

    old_functional = functional_surface(old)
    new_functional = functional_surface(new)
    old_functional_digest = hashlib.sha256(
        json.dumps(old_functional, sort_keys=True, separators=(",", ":")).encode()
    ).hexdigest()
    new_functional_digest = hashlib.sha256(
        json.dumps(new_functional, sort_keys=True, separators=(",", ":")).encode()
    ).hexdigest()

    def admin_count(ops: dict[str, dict]) -> int:
        return sum(1 for key in ops if key.split(" ", 1)[1].startswith("/api/v1/admin"))

    diff = {
        "comparison": "release-baseline-reset" if args.expect_identical else "contract-change",
        "oldRef": args.old_ref,
        "oldVersion": old_version,
        "newVersion": new_version,
        "oldSha256": hashlib.sha256(old_raw).hexdigest(),
        "newSha256": hashlib.sha256(new_raw).hexdigest(),
        "oldBytes": len(old_raw),
        "newBytes": len(new_raw),
        "oldCounts": {
            "paths": len(old["paths"]),
            "operations": len(old_ops),
            "administrativeOperations": admin_count(old_ops),
        },
        "newCounts": {
            "paths": len(new["paths"]),
            "operations": len(new_ops),
            "administrativeOperations": admin_count(new_ops),
        },
        "functionalIdentical": not changes,
        "oldFunctionalSha256": old_functional_digest,
        "newFunctionalSha256": new_functional_digest,
        "functionalChanges": changes,
        "metadataChanges": metadata,
        "addedOperations": sorted(set(new_ops) - set(old_ops)),
        "removedOperations": sorted(set(old_ops) - set(new_ops)),
        "changedOperations": sorted(
            key for key in set(old_ops) & set(new_ops) if old_ops[key] != new_ops[key]
        ),
    }

    EVIDENCE.mkdir(parents=True, exist_ok=True)
    (EVIDENCE / f"{stem}.json").write_text(json.dumps(diff, indent=2) + "\n", encoding="utf-8")

    lines = [
        "# OpenAPI contract comparison",
        "",
        f"From **{old_version}** (`{args.old_ref}`) to **{new_version}**.",
        "",
        "## Result",
        "",
        (
            "**No functional wire-contract changes.** Paths, operations, request/response "
            "schemas, authentication, authorization, pagination, error contracts and streaming "
            "behaviour are identical after release metadata is excluded."
            if not changes
            else f"**{len(changes)} functional change(s) detected.**"
        ),
        "",
        "| Item | Previous | New |",
        "|---|---|---|",
        f"| Contract version | {old_version} | {new_version} |",
        f"| Artifact SHA-256 | `{diff['oldSha256']}` | `{diff['newSha256']}` |",
        f"| Artifact bytes | {diff['oldBytes']:,} | {diff['newBytes']:,} |",
        f"| Paths | {diff['oldCounts']['paths']} | {diff['newCounts']['paths']} |",
        f"| Operations | {diff['oldCounts']['operations']} | {diff['newCounts']['operations']} |",
        "| Administrative operations | "
        f"{diff['oldCounts']['administrativeOperations']} | "
        f"{diff['newCounts']['administrativeOperations']} |",
        f"| Functional SHA-256 | `{old_functional_digest}` | `{new_functional_digest}` |",
        "",
        "## Expected release-metadata changes",
        "",
    ]
    for change in metadata:
        lines.append(f"- `{change['field']}`")
    if not metadata:
        lines.append("- none")
    lines += ["", "## Functional changes", ""]
    lines += [f"- {change}" for change in changes] if changes else ["- none"]
    lines += [
        "",
        f"Machine-readable evidence: [`{stem}.json`]({stem}.json).",
        "",
        "The previous artifact remains recoverable from Git history at the referenced revision; "
        "it is not a supported public API version.",
        "",
    ]
    (EVIDENCE / f"{stem}.md").write_text("\n".join(lines), encoding="utf-8")

    print(json.dumps({
        "stem": stem,
        "oldVersion": old_version,
        "newVersion": new_version,
        "functionalIdentical": not changes,
        "functionalChanges": len(changes),
        "metadataChanges": len(metadata),
        "oldSha256": diff["oldSha256"],
        "newSha256": diff["newSha256"],
    }, indent=2))

    if args.expect_identical and changes:
        print("openapi-diff: functional wire-contract changes detected", file=sys.stderr)
        return 2
    return 0


if __name__ == "__main__":
    sys.exit(main())
