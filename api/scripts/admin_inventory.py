#!/usr/bin/env python3
"""Generate the deterministic administrative operation inventory from OpenAPI.

The classification mirrors the API's route-scope table: reporting reads,
operational job/storage/provider reads and writes, and catalog-admin reads/writes.
This is a contract inventory, not a test fixture.
"""

from __future__ import annotations

import json
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
ARTIFACT = ROOT / "openapi" / "v1" / "openapi.json"


def classify(path: str, method: str) -> tuple[str, str]:
    if path.startswith("/api/v1/admin/reports/"):
        return (
            ("reporting.read", "admin_reports")
            if method == "GET"
            else ("operations.write", "admin_reports")
        )
    if path.startswith("/api/v1/admin/providers/circuits"):
        return (
            ("providers.read", "admin_providers")
            if method == "GET"
            else ("providers.write", "admin_providers")
        )
    if path == "/api/v1/admin/auth/mail-diagnostics":
        return ("operations.read", "admin_accounts")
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
    if path.startswith("/api/v1/admin/accounts"):
        return (
            ("operations.read", "admin_accounts")
            if method == "GET"
            else ("operations.write", "admin_accounts")
        )
    if path.startswith("/api/v1/admin/storage/"):
        return (
            ("operations.read", "admin_storage")
            if method == "GET"
            else ("operations.write", "admin_storage")
        )
    return (
        ("catalog.admin.read", "admin_catalog")
        if method == "GET"
        else ("catalog.admin.write", "admin_catalog")
    )


def main() -> None:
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
    (ROOT / "design" / "evidence" / "implementation" / "admin-operation-inventory.json").write_text(
        json.dumps(inventory, indent=2) + "\n"
    )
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
    (ROOT / "design" / "evidence" / "implementation" / "admin-operation-inventory.md").write_text(
        "\n".join(lines) + "\n"
    )
    print(json.dumps({"total": len(operations), "byScope": inventory["byScope"]}))


if __name__ == "__main__":
    main()
