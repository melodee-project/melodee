#!/usr/bin/env python3
"""Generate the deterministic native-operation catalog from the pinned OpenAPI.

Only operation metadata/path/query/body/response shapes are generated. Ergonomic
command names and authorization policy live in reviewed Rust; generated code is
never hand-edited. Run with --check in the gate.
"""
import argparse
import hashlib
import json
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
ARTIFACT = ROOT / "contracts/openapi/v1/openapi.json"
OUTPUT = ROOT / "src/generated/operations.rs"


def scope_for(path: str, method: str):
    """Required automation scope, mirroring the API's deny-by-default route table.

    This must stay aligned with the API authorization policy: an advertised
    scope that the server does not accept would make a documented command fail
    with 403 after the operator granted the scope the CLI asked for.
    """
    if path.startswith("/api/v1/auth/"):
        return None
    if path.startswith("/api/v1/admin/reports/curations/views") and method != "GET":
        return "catalog.admin.write"
    if path.startswith("/api/v1/admin/curations") or path.startswith(
        "/api/v1/admin/curation-"
    ) or path.startswith("/api/v1/admin/reports/curation") or path.startswith(
        "/api/v1/admin/reports/acclaim"
    ):
        if path.startswith("/api/v1/admin/reports/"):
            return "reporting.read"
        read = method == "GET" or (method == "POST" and path.endswith("/preview"))
        return "catalog.admin.read" if read else "catalog.admin.write"
    if path == "/api/v1/profile":
        return None
    if path == "/api/v1/admin/now-playing":
        return "reporting.read" if method == "GET" else None
    if path.startswith("/api/v1/admin/reports/"):
        return "reporting.read" if method == "GET" else None
    if path in ("/api/v1/admin/configuration", "/api/v1/admin/doctor", "/api/v1/admin/logs"):
        return "operations.read" if method == "GET" else None
    if path == "/api/v1/admin/configuration/purge-extensions":
        return "operations.write" if method == "PUT" else None
    if path == "/api/v1/admin/musicbrainz/status":
        return "operations.read" if method == "GET" else None
    if path == "/api/v1/admin/musicbrainz/sync":
        return "operations.write" if method == "POST" else None
    if path == "/api/v1/admin/musicbrainz/artists" or path.startswith("/api/v1/admin/musicbrainz/artists/"):
        return "catalog.admin.read" if method == "GET" else None
    if path == "/api/v1/admin/reviews/bulk-delete":
        return None
    if path == "/api/v1/admin/providers/circuits" or path.startswith("/api/v1/admin/providers/circuits/"):
        return "providers.read" if method == "GET" else "providers.write"
    if path == "/api/v1/admin/jobs" or path.startswith(
        (
            "/api/v1/admin/notifications",
            "/api/v1/admin/job-controls",
            "/api/v1/admin/job-schedules",
            "/api/v1/admin/jobs/",
        )
    ):
        return "operations.read" if method == "GET" else "operations.write"
    if path == "/api/v1/admin/auth/mail-diagnostics":
        return None
    if path == "/api/v1/admin/metrics":
        return "operations.read" if method == "GET" else None
    if path.startswith("/api/v1/admin/accounts"):
        return None
    if path.startswith("/api/v1/admin/storage/"):
        return None
    if path.startswith("/api/v1/admin/artwork-searches") or path.startswith("/api/v1/admin/artwork-alternatives") or path == "/api/v1/admin/artwork-providers":
        return "catalog.admin.read" if method == "GET" else "catalog.admin.write"
    if path == "/api/v1/admin/artworks" or path.startswith((
        "/api/v1/admin/artworks/", "/api/v1/admin/corrections/", "/api/v1/admin/reviews",
        "/api/v1/admin/tracks/", "/api/v1/admin/releases/", "/api/v1/admin/artists/",
        "/api/v1/admin/artist-relationships/",
        "/api/v1/admin/artist-merges",
        "/api/v1/admin/release-merges",
        "/api/v1/admin/match-decisions", "/api/v1/admin/merges",
        "/api/v1/admin/editing", "/api/v1/admin/legacy/", "/api/v1/admin/quality/",
    )):
        return "catalog.admin.read" if method == "GET" else "catalog.admin.write"
    if path == "/api/v1/admin/dynamic-playlists" or path.startswith(
        "/api/v1/admin/dynamic-playlists/"
    ):
        # Draft preview and the admin definition read are semantic reads; import
        # preview prepares an import and therefore needs the write scope.
        read = method == "GET" or (
            method == "POST" and path == "/api/v1/admin/dynamic-playlists/preview"
        )
        return "catalog.admin.read" if read else "catalog.admin.write"
    if path == "/api/v1/playlists/preview" or (
        path.startswith("/api/v1/playlists/") and path.endswith("/evaluations")
    ):
        return "listener.read" if method == "POST" else None
    if path.startswith("/api/v1/playlist-evaluations/"):
        return "listener.read" if method in ("GET", "DELETE") else None
    if path == "/api/v1/playlists/definitions":
        return "listener.read" if method == "GET" else (
            "listener.write" if method == "POST" else None
        )
    if path == "/api/v1/playlists/definition-imports/preview" or path.startswith(
        "/api/v1/playlists/definition-imports/"
    ):
        return "listener.write" if method == "POST" else None
    if path == "/api/v1/listener/community-sharing":
        return "listener.read" if method == "GET" else (
            "listener.write" if method == "PUT" else None
        )
    if path == "/api/v1/tracks/random":
        # Random eligible Tracks share the autoplay/listener policy, not the
        # generic catalog read scope.
        return "listener.read" if method == "GET" else None
    # Listener-owned state uses the dedicated listener scopes so a device
    # credential never needs an administrative scope for its own playlists,
    # history, notifications, shares or user-state import/export.
    if path == "/api/v1/playlists" or path.startswith("/api/v1/playlists/") \
            or path.startswith("/api/v1/mql/") \
            or path == "/api/v1/history" or path.startswith("/api/v1/history/") \
            or path == "/api/v1/notifications" or path.startswith("/api/v1/notifications/") \
            or path == "/api/v1/shares" or path.startswith("/api/v1/shares/") \
            or path.startswith("/api/v1/user-state/"):
        return "listener.read" if method == "GET" else "listener.write"
    if method == "GET" and path in ("/api/v1/capabilities", "/api/v1/artists", "/api/v1/releases", "/api/v1/tracks", "/api/v1/favorites", "/api/v1/search"):
        return "catalog.read"
    if path.startswith(("/api/v1/artists/", "/api/v1/releases/", "/api/v1/tracks/")):
        return "catalog.read" if method == "GET" else ("catalog.favorite.write" if path.endswith("/favorite") else None)
    if method == "PUT" or method == "DELETE":
        if path.startswith("/api/v1/tracks/") and path.endswith("/favorite"):
            return "catalog.favorite.write"
    if path == "/api/v1/plays" and method == "POST":
        return "playback.report"
    return None


def schema_name(schema):
    if not isinstance(schema, dict):
        return None
    if "$ref" in schema:
        return schema["$ref"].rsplit("/", 1)[-1]
    if schema.get("type") == "array" and "$ref" in schema.get("items", {}):
        return schema["items"]["$ref"].rsplit("/", 1)[-1]
    return None


def response_info(op):
    status = None
    schema = None
    content = []
    for code, response in sorted(op.get("responses", {}).items()):
        if code.startswith("2") and code.isdigit():
            status = int(code)
            for media, body in sorted(response.get("content", {}).items()):
                if media not in content:
                    content.append(media)
                if body.get("schema") is not None and schema is None:
                    schema = schema_name(body["schema"])
            break
    return status, schema, content


def request_info(op):
    body = op.get("requestBody") or {}
    content = []
    schema = None
    for media, entry in sorted(body.get("content", {}).items()):
        if media not in content:
            content.append(media)
        if schema is None:
            schema = schema_name(entry.get("schema"))
    return schema, content


def rust_list(values):
    return "&[" + ", ".join(json.dumps(v) for v in values) + "]"


def render():
    doc = json.loads(ARTIFACT.read_text())
    rows = []
    for path, operations in sorted(doc["paths"].items()):
        for method, op in sorted(operations.items()):
            if method not in {"get", "post", "put", "delete", "patch"}:
                continue
            params = op.get("parameters", [])
            path_params = [p["name"] for p in params if p.get("in") == "path"]
            query_params = [p["name"] for p in params if p.get("in") == "query"]
            status, response_schema, response_content = response_info(op)
            request_schema, request_content = request_info(op)
            rows.append({
                "id": op["operationId"], "method": method.upper(), "path": path,
                "tag": (op.get("tags") or ["untagged"])[0],
                "scope": scope_for(path, method.upper()),
                "path_params": path_params, "query_params": query_params,
                "request_schema": request_schema, "request_content": request_content,
                "response_schema": response_schema, "response_content": response_content,
                "success_status": status,
            })
    automation_scopes = doc["components"]["schemas"]["AutomationScope"]["enum"]
    lines = [
        "// @generated by scripts/generate-openapi-client.py from",
        f"// contracts/openapi/v1/openapi.json (contract {doc['info']['version']}).",
        "// Do not edit by hand; run the generator and review the diff.",
        "",
        "/// One published native API operation.",
        "#[derive(Debug, Clone, Copy)]",
        "pub struct Operation {",
        "    pub id: &'static str,",
        "    pub method: &'static str,",
        "    pub path: &'static str,",
        "    pub tag: &'static str,",
        "    pub scope: Option<&'static str>,",
        "    pub path_params: &'static [&'static str],",
        "    pub query_params: &'static [&'static str],",
        "    pub request_schema: Option<&'static str>,",
        "    pub request_content: &'static [&'static str],",
        "    pub response_schema: Option<&'static str>,",
        "    pub response_content: &'static [&'static str],",
        "    pub success_status: Option<u16>,",
        "}",
        "",
        f"pub const CONTRACT_VERSION: &str = {json.dumps(doc['info']['version'])};",
        f"pub const CONTRACT_SHA256: &str = {json.dumps(hashlib.sha256(ARTIFACT.read_bytes()).hexdigest())};",
        f"pub const OPERATION_COUNT: usize = {len(rows)};",
        "",
        "/// Published automation/device scope vocabulary.",
        "pub const AUTOMATION_SCOPES: &[&str] = &[",
        *[f"    {json.dumps(scope)}," for scope in automation_scopes],
        "];",
        "",
        "pub const OPERATIONS: &[Operation] = &[",
    ]
    for row in rows:
        lines += [
            "    Operation {",
            f"        id: {json.dumps(row['id'])},",
            f"        method: {json.dumps(row['method'])},",
            f"        path: {json.dumps(row['path'])},",
            f"        tag: {json.dumps(row['tag'])},",
            f"        scope: {'None' if row['scope'] is None else 'Some(' + json.dumps(row['scope']) + ')'},",
            f"        path_params: {rust_list(row['path_params'])},",
            f"        query_params: {rust_list(row['query_params'])},",
            f"        request_schema: {'None' if row['request_schema'] is None else 'Some(' + json.dumps(row['request_schema']) + ')'},",
            f"        request_content: {rust_list(row['request_content'])},",
            f"        response_schema: {'None' if row['response_schema'] is None else 'Some(' + json.dumps(row['response_schema']) + ')'},",
            f"        response_content: {rust_list(row['response_content'])},",
            f"        success_status: {'None' if row['success_status'] is None else 'Some(' + str(row['success_status']) + ')'},",
            "    },",
        ]
    lines += [
        "];",
        "",
        "/// Find a published operation by operation id.",
        "#[must_use]",
        "pub fn find(id: &str) -> Option<&'static Operation> {",
        "    OPERATIONS.iter().find(|operation| operation.id == id)",
        "}",
        "",
        "/// Operations in the administrative tag, for coverage reporting.",
        "pub fn admin_operations() -> impl Iterator<Item = &'static Operation> {",
        "    OPERATIONS",
        "        .iter()",
        '        .filter(|operation| operation.tag == "admin")',
        "}",
        "",
    ]
    return "\n".join(lines)


def formatted(content: str) -> str:
    """Render rustfmt-stable output so `cargo fmt --check` cannot stale it."""
    with tempfile.NamedTemporaryFile("w", suffix=".rs", delete=False) as handle:
        handle.write(content)
        path = Path(handle.name)
    try:
        subprocess.run(
            ["rustfmt", "--edition", "2024", str(path)],
            check=True,
            capture_output=True,
            text=True,
        )
        return path.read_text()
    except (OSError, subprocess.CalledProcessError) as error:
        print(f"rustfmt is required to generate the catalog: {error}", file=sys.stderr)
        raise SystemExit(1)
    finally:
        path.unlink(missing_ok=True)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--check", action="store_true")
    args = parser.parse_args()
    content = formatted(render())
    if args.check:
        if not OUTPUT.is_file() or OUTPUT.read_text() != content:
            print("generated operation catalog is stale; run scripts/generate-openapi-client.py", file=sys.stderr)
            return 1
        print(f"generated operation catalog is current ({json.loads(ARTIFACT.read_text())['info']['version']})")
        return 0
    OUTPUT.parent.mkdir(parents=True, exist_ok=True)
    OUTPUT.write_text(content)
    print(f"wrote {OUTPUT.relative_to(ROOT)} ({len(content)} bytes)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
