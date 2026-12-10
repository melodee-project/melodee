#!/usr/bin/env python3
"""API-only reviewed bulk-import utility for Artist Relationships (ADR-0063 §4.7).

Imports reviewed candidates from `related-artists-candidates.csv` exclusively
through the authenticated Melodee Admin API (`/api/v1/admin/artists/{id}/relationships`).
There is deliberately NO `--direct-db` bypass so all imports reuse centralized API
validation, authorization, redirect resolution, duplicate detection, and audit logging.

Review dispositions supported in `review_disposition`:
  - `IMPORT_UNVERIFIED`: create relationship as `unverified` (default safe import)
  - `IMPORT_VERIFIED`:   create relationship as `verified` (requires non-blank review_notes/evidence)
  - `KEEP_SEPARATE` / `SKIP` / anything else: skipped (not imported)

Dry-run by default; pass `--apply` to submit API requests. Idempotent on repeated runs.
"""

from __future__ import annotations

import argparse
import csv
import json
import sys
import urllib.error
import urllib.request
from pathlib import Path

VALID_IMPORT_DISPOSITIONS = {"IMPORT_UNVERIFIED", "IMPORT_VERIFIED"}


def _api_request(
    base_url: str,
    token: str,
    method: str,
    path: str,
    body: dict | None = None,
) -> tuple[int, dict | None]:
    url = base_url.rstrip("/") + path
    data = json.dumps(body).encode("utf-8") if body is not None else None
    headers = {
        "Authorization": f"Bearer {token}",
        "Accept": "application/json",
    }
    if data is not None:
        headers["Content-Type"] = "application/json"
    req = urllib.request.Request(url, data=data, headers=headers, method=method)
    try:
        with urllib.request.urlopen(req, timeout=30) as resp:
            raw = resp.read().decode("utf-8").strip()
            return resp.status, (json.loads(raw) if raw else None)
    except urllib.error.HTTPError as err:
        raw = err.read().decode("utf-8", errors="replace").strip()
        try:
            payload = json.loads(raw) if raw else None
        except json.JSONDecodeError:
            payload = {"raw": raw}
        return err.code, payload


def load_candidates(csv_path: Path) -> list[dict]:
    with csv_path.open("r", newline="", encoding="utf-8") as fh:
        return list(csv.DictReader(fh))


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(
        description="Import reviewed Artist Relationship candidates via the Melodee Admin API."
    )
    parser.add_argument("--csv", type=Path, required=True, help="Reviewed related-artists-candidates.csv")
    parser.add_argument("--base-url", required=True, help="Melodee API base URL (e.g. https://music.example.com)")
    parser.add_argument("--token", required=True, help="Bearer automation/admin token with catalog.admin.write")
    parser.add_argument("--apply", action="store_true", help="Submit API requests (default is dry-run)")
    args = parser.parse_args(argv)

    if not args.csv.is_file():
        print(f"ERROR: CSV file not found: {args.csv}", file=sys.stderr)
        return 2

    rows = load_candidates(args.csv)
    selected = [
        r for r in rows if (r.get("review_disposition") or "").strip().upper() in VALID_IMPORT_DISPOSITIONS
    ]

    report = {
        "mode": "apply" if args.apply else "dry_run",
        "total_rows": len(rows),
        "selected_for_import": len(selected),
        "created": 0,
        "skipped_duplicate_or_idempotent": 0,
        "skipped_self_reference": 0,
        "conflicts_or_errors": [],
    }

    # Cache resolved artist public IDs (following Phase 1 merge redirects via GET /api/v1/artists/{id}).
    resolved_cache: dict[str, str | None] = {}

    def resolve_artist(pub_id: str) -> str | None:
        if pub_id in resolved_cache:
            return resolved_cache[pub_id]
        status, data = _api_request(args.base_url, args.token, "GET", f"/api/v1/artists/{pub_id}")
        if status == 200 and isinstance(data, dict) and data.get("id"):
            resolved_cache[pub_id] = str(data["id"])
        else:
            resolved_cache[pub_id] = None
        return resolved_cache[pub_id]

    seen_consolidated: set[tuple[str, str, str]] = set()

    for idx, row in enumerate(selected, start=1):
        disp = (row.get("review_disposition") or "").strip().upper()
        src_pub = (row.get("source_public_id") or "").strip()
        tgt_pub = (row.get("target_public_id") or "").strip()
        rel_type = (row.get("proposed_relationship_type") or "").strip()
        evidence = (row.get("review_notes") or row.get("evidence") or "").strip()
        conf = (row.get("confidence") or "").strip() or None

        if not src_pub or not tgt_pub or not rel_type or not evidence:
            report["conflicts_or_errors"].append(
                f"row {idx}: missing required field(s) (source/target/type/evidence)"
            )
            continue

        # Resolve redirects via API so post-Phase-1 consolidated pairs deduplicate cleanly.
        res_src = resolve_artist(src_pub)
        res_tgt = resolve_artist(tgt_pub)
        if not res_src or not res_tgt:
            report["conflicts_or_errors"].append(
                f"row {idx}: unresolved artist public ID(s) src={src_pub} tgt={tgt_pub}"
            )
            continue
        if res_src == res_tgt:
            report["skipped_self_reference"] += 1
            continue

        norm_key = (
            (min(res_src, res_tgt), max(res_src, res_tgt), rel_type)
            if rel_type == "collaborates_with"
            else (res_src, res_tgt, rel_type)
        )
        if norm_key in seen_consolidated:
            report["skipped_duplicate_or_idempotent"] += 1
            continue
        seen_consolidated.add(norm_key)

        if not args.apply:
            report["created"] += 1
            continue

        status, resp = _api_request(
            args.base_url,
            args.token,
            "POST",
            f"/api/v1/admin/artists/{res_src}/relationships",
            {
                "relatedArtistId": res_tgt,
                "direction": "outgoing",
                "relationshipType": rel_type,
                "verificationStatus": "verified" if disp == "IMPORT_VERIFIED" else "unverified",
                "evidenceSourceKind": "phase1_candidate_import",
                "evidenceSourceRef": f"{args.csv.name}:row-{idx}",
                "evidenceSummary": evidence,
                "evidenceConfidence": conf,
            },
        )
        if status == 201:
            report["created"] += 1
        elif status in (400, 409, 422) and resp and "already exists" in json.dumps(resp).lower():
            report["skipped_duplicate_or_idempotent"] += 1
        else:
            report["conflicts_or_errors"].append(f"row {idx}: HTTP {status} {resp}")

    print(json.dumps(report, indent=2))
    return 1 if report["conflicts_or_errors"] else 0


if __name__ == "__main__":
    raise SystemExit(main())
