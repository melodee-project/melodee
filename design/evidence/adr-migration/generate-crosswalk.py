#!/usr/bin/env python3
"""Generate the durable ADR migration crosswalk from the migration metadata.

This is one-time migration evidence, not part of the quality gate. It records:

* the old component-qualified identifier and path;
* the new canonical identifier and path;
* the SHA-256 of the pre-migration baseline content (from a Git ref);
* the SHA-256 of the migrated canonical content;
* the owner authorization reference.

Run from the repository root after the normalized records are final:

    python3 design/evidence/adr-migration/generate-crosswalk.py --baseline-ref HEAD

The generated ``crosswalk.json`` is consumed by ``scripts/adr.py check
--baseline-ref`` to authorize the one-time rename/renumber/normalization while
still failing later substantive changes to established decisions.
"""
from __future__ import annotations

import argparse
import hashlib
import json
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
META = ROOT / "design/evidence/adr-migration/migration-metadata.json"
OUT_JSON = ROOT / "design/evidence/adr-migration/crosswalk.json"
OUT_MD = ROOT / "design/evidence/adr-migration/CROSSWALK.md"
AUTHORIZATION = (
    "Owner instruction for the architectural governance remediation, 2026-12-05; "
    "see design/evidence/adr-migration/OWNER-DECISION.md and ADR-0006."
)
ROOT_RECORDS = (
    ("root/0001", "ADR-0001", "design/adr/0001-distribution.md", "design/ADR/0001-distribution.md"),
    ("root/0002", "ADR-0002", "design/adr/0002-origin-and-storage.md", "design/ADR/0002-origin-and-storage.md"),
    ("root/0003", "ADR-0003", "design/adr/0003-single-repository-consolidation.md",
     "design/ADR/0003-single-repository-consolidation.md"),
    ("root/0004", "ADR-0004", "design/adr/0004-automatic-ingest.md", "design/ADR/0004-automatic-ingest.md"),
    ("root/0005", "ADR-0005", "design/adr/0005-dynamic-playlist-management.md",
     "design/ADR/0005-dynamic-playlist-management.md"),
)


def sha256_hex(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def git_show(ref: str, path: str) -> bytes:
    completed = subprocess.run(
        ["git", "-C", str(ROOT), "show", f"{ref}:{path}"],
        capture_output=True, check=False,
    )
    if completed.returncode != 0:
        raise SystemExit(f"cannot read {path} at {ref}: {completed.stderr.decode(errors='replace').strip()}")
    return completed.stdout


def git_rev(ref: str) -> str:
    completed = subprocess.run(
        ["git", "-C", str(ROOT), "rev-parse", ref],
        capture_output=True, text=True, check=False,
    )
    if completed.returncode != 0:
        raise SystemExit(f"cannot resolve {ref}: {completed.stderr.strip()}")
    return completed.stdout.strip()


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--baseline-ref", default="HEAD")
    args = parser.parse_args()

    metadata = json.loads(META.read_text(encoding="utf-8"))
    records: list[dict] = []
    for old_id, new_id, old_path, new_path in ROOT_RECORDS:
        new_file = ROOT / new_path
        if not new_file.exists():
            raise SystemExit(f"missing migrated root record {new_path}")
        records.append({
            "old_id": old_id,
            "new_id": new_id,
            "old_path": old_path,
            "new_path": new_path,
            "baseline_sha256": sha256_hex(git_show(args.baseline_ref, old_path)),
            "migrated_sha256": sha256_hex(new_file.read_bytes()),
            "authorized": True,
            "authorization": AUTHORIZATION,
        })
    for record in metadata["records"]:
        new_file = ROOT / record["new_path"]
        if not new_file.exists():
            raise SystemExit(f"missing migrated component record {record['new_path']}")
        records.append({
            "old_id": record["legacy_ids"][0],
            "new_id": record["new_id"],
            "old_path": record["old_path"],
            "new_path": record["new_path"],
            "baseline_sha256": sha256_hex(git_show(args.baseline_ref, record["old_path"])),
            "migrated_sha256": sha256_hex(new_file.read_bytes()),
            "authorized": True,
            "authorization": AUTHORIZATION,
        })
    records.append({
        "old_id": None,
        "new_id": "ADR-0006",
        "old_path": None,
        "new_path": "design/ADR/0006-flat-adr-directory-governance.md",
        "baseline_sha256": None,
        "migrated_sha256": sha256_hex((ROOT / "design/ADR/0006-flat-adr-directory-governance.md").read_bytes()),
        "authorized": True,
        "authorization": AUTHORIZATION,
    })

    document = {
        "schema_version": 1,
        "migration_date": metadata["migration_date"],
        "baseline_ref": args.baseline_ref,
        "baseline_commit": git_rev(args.baseline_ref),
        "authorization": AUTHORIZATION,
        "numbering_rule": metadata["numbering_rule"],
        "records": records,
    }
    OUT_JSON.write_text(json.dumps(document, indent=2) + "\n", encoding="utf-8")

    lines = [
        "# ADR migration crosswalk (2026-12-05)",
        "",
        "This durable crosswalk records the one-time migration from the former",
        "component ADR directories to the single flat `design/ADR/` repository.",
        "It authorizes exactly the recorded baseline-to-migrated transformation;",
        "later substantive changes to an established decision still require a new",
        "accepted superseding or amending ADR and a reviewed authorization.",
        "",
        f"- **Authorization:** {AUTHORIZATION}",
        f"- **Baseline ref used for the recorded hashes:** `{args.baseline_ref}`",
        f"- **Baseline commit:** `{document['baseline_commit']}`",
        "- **Machine-readable companion:** [`crosswalk.json`](crosswalk.json)",
        "",
        "| Old identifier | New identifier | Old path | New path | Baseline SHA-256 | Migrated SHA-256 |",
        "|---|---|---|---|---|---|",
    ]
    for record in records:
        lines.append(
            f"| {record['old_id'] or '—'} | {record['new_id']} | "
            f"`{record['old_path'] or '—'}` | `{record['new_path']}` | "
            f"`{(record['baseline_sha256'] or '—')[:16]}…` | "
            f"`{(record['migrated_sha256'] or '—')[:16]}…` |"
        )
    lines.extend([
        "",
        "The full hashes are in `crosswalk.json`. The legacy identifiers are also",
        "preserved in each migrated record's `legacy_ids` metadata. Missing legacy",
        "approval metadata is tracked separately in `legacy-exceptions.json`; it is",
        "not fabricated by this migration.",
        "",
    ])
    OUT_MD.write_text("\n".join(lines), encoding="utf-8")
    print(f"wrote {len(records)} crosswalk records to {OUT_JSON.relative_to(ROOT)} and {OUT_MD.relative_to(ROOT)}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
