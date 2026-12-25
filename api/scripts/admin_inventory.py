#!/usr/bin/env python3
"""Generate the deterministic administrative operation inventory from OpenAPI.

The classification mirrors the API's route-scope table: reporting reads,
operational job/storage/provider reads and writes, and catalog-admin reads/writes.
This is a contract inventory, not a test fixture.
"""

from __future__ import annotations

import argparse
import json
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
ARTIFACT = ROOT / "openapi" / "v1" / "openapi.json"


def classify(path: str, method: str) -> tuple[str, str]:
    if path == "/api/v1/admin/reviews/bulk-delete":
        return ("interactive-only", "admin_catalog")
    if path in ("/api/v1/admin/configuration", "/api/v1/admin/doctor", "/api/v1/admin/logs"):
        return (("operations.read", "admin_jobs") if method == "GET"
                else ("interactive-only", "admin_jobs"))
    if path == "/api/v1/admin/configuration/purge-extensions":
        return (("operations.write", "admin_jobs") if method == "PUT"
                else ("interactive-only", "admin_jobs"))
    if path == "/api/v1/admin/musicbrainz/status":
        return ("operations.read", "admin_catalog")
    if path == "/api/v1/admin/musicbrainz/sync":
        return ("operations.write", "admin_jobs")
    if path == "/api/v1/admin/now-playing":
        return ("reporting.read", "admin_reports")
    if path.startswith("/api/v1/admin/reports/curations/views"):
        return (
            ("reporting.read", "admin_reports")
            if method == "GET"
            else ("catalog.admin.write", "admin_catalog")
        )
    if method == "POST" and (
        path.endswith("/curations/reconcile") or path.endswith("/curations/recalculate")
    ):
        return ("catalog.admin.write", "admin_catalog")
    if path.startswith("/api/v1/admin/reports/curation") or path.startswith(
        "/api/v1/admin/reports/acclaim"
    ):
        return ("reporting.read", "admin_reports")
    if path.startswith("/api/v1/admin/curations") or path.startswith(
        "/api/v1/admin/curation-"
    ) or (path.startswith("/api/v1/admin/releases/") and path.endswith("/curations")) or (
        path.startswith("/api/v1/admin/artists/") and path.endswith("/curations")
    ):
        read = method == "GET" or (method == "POST" and path.endswith("/preview"))
        return (
            ("catalog.admin.read", "admin_catalog")
            if read
            else ("catalog.admin.write", "admin_catalog")
        )
    if path.startswith("/api/v1/admin/reports/"):
        return (
            ("reporting.read", "admin_reports")
            if method == "GET"
            else ("interactive-only", "admin_reports")
        )
    if path.startswith("/api/v1/admin/providers/circuits"):
        return (
            ("providers.read", "admin_providers")
            if method == "GET"
            else ("providers.write", "admin_providers")
        )
    if path == "/api/v1/admin/auth/mail-diagnostics":
        return ("interactive-only", "admin_accounts")
    if path == "/api/v1/admin/notifications" or path.startswith(
        "/api/v1/admin/notifications/"
    ):
        return (
            ("operations.read", "admin_jobs")
            if method == "GET"
            else ("operations.write", "admin_jobs")
        )
    if path == "/api/v1/admin/metrics":
        return ("operations.read", "admin_jobs")
    if path == "/api/v1/admin/jobs" or path.startswith(
        ("/api/v1/admin/job-controls", "/api/v1/admin/job-schedules", "/api/v1/admin/jobs/")
    ):
        return (
            ("operations.read", "admin_jobs")
            if method == "GET"
            else ("operations.write", "admin_jobs")
        )
    if path.startswith("/api/v1/admin/curations") or path.startswith(
        "/api/v1/admin/curation-"
    ):
        read = method == "GET" or (method == "POST" and path.endswith("/preview"))
        return ("catalog.admin.read" if read else "catalog.admin.write", "admin_catalog")
    if path == "/api/v1/admin/dynamic-playlists" or path.startswith(
        "/api/v1/admin/dynamic-playlists/"
    ):
        # Draft preview and definition reads are semantic reads.
        read = method == "GET" or (
            method == "POST" and path == "/api/v1/admin/dynamic-playlists/preview"
        )
        return ("catalog.admin.read" if read else "catalog.admin.write", "admin_catalog")
    if path.startswith("/api/v1/admin/accounts"):
        return ("interactive-only", "admin_accounts")
    if path.startswith("/api/v1/admin/storage/") or path.startswith(
        "/api/v1/admin/ingest/sidecar-inspector"
    ):
        return ("interactive-only", "admin_storage")
    return (
        ("catalog.admin.read", "admin_catalog")
        if method == "GET"
        else ("catalog.admin.write", "admin_catalog")
    )


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--check", action="store_true",
                        help="fail when the committed inventory is stale")
    args = parser.parse_args()
    document = json.loads(ARTIFACT.read_text())
    operations = []
    for path, item in document["paths"].items():
        if not path.startswith("/api/v1/admin/"):
            continue
        for method, operation in item.items():
            if method not in {"get", "post", "put", "delete", "patch"}:
                continue
            scope, capability = classify(path, method.upper())
            operations.append(
                {
                    "operationId": operation["operationId"],
                    "method": method.upper(),
                    "path": path,
                    "scope": scope,
                    "capability": capability,
                    "tags": operation.get("tags", []),
                }
            )
    operations.sort(key=lambda row: (row["path"], row["method"]))
    inventory = {
        "contractVersion": document["info"]["version"],
        "artifactSha256": __import__("hashlib").sha256(ARTIFACT.read_bytes()).hexdigest(),
        "totalAdminOperations": len(operations),
        "byScope": {
            scope: sum(1 for row in operations if row["scope"] == scope)
            for scope in sorted({row["scope"] for row in operations})
        },
        "operations": operations,
    }
    json_target = ROOT / "design" / "evidence" / "implementation" / "admin-operation-inventory.json"
    json_content = json.dumps(inventory, indent=2) + "\n"
    lines = [
        "# Administrative operation inventory",
        "",
        f"Generated from OpenAPI **{inventory['contractVersion']}** "
        "by `scripts/admin_inventory.py`.",
        f"Total: **{inventory['totalAdminOperations']}** administrative operations.",
        "",
        "| Scope | Count |",
        "|---|---:|",
    ]
    lines += [f"| `{scope}` | {count} |" for scope, count in inventory["byScope"].items()]
    lines += ["", "| Operation ID | Method | Path | Scope | Capability |", "|---|---|---|---|---|"]
    for row in operations:
        lines.append(
            f"| `{row['operationId']}` | {row['method']} | `{row['path']}` "
            f"| `{row['scope']}` | `{row['capability']}` |"
        )
    markdown_target = (
        ROOT / "design" / "evidence" / "implementation" / "admin-operation-inventory.md"
    )
    markdown_content = "\n".join(lines) + "\n"
    if args.check:
        stale = [str(target.relative_to(ROOT)) for target, content in (
            (json_target, json_content), (markdown_target, markdown_content))
            if not target.is_file() or target.read_text(encoding="utf-8") != content]
        if stale:
            print("admin-inventory: stale: " + ", ".join(stale))
            return 1
        print(f"admin-inventory: current ({len(operations)} operations)")
        return 0
    json_target.write_text(json_content, encoding="utf-8")
    markdown_target.write_text(markdown_content, encoding="utf-8")
    print(json.dumps({"total": len(operations), "byScope": inventory["byScope"]}))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
