#!/usr/bin/env python3
"""Compare two committed OpenAPI artifacts deterministically.

Reads `openapi/v1/openapi.json` from two git revisions in --api-dir (never a
working-tree file), then writes a machine-readable diff and a Markdown summary.
Only the Python standard library and `git show` are used.
"""
from __future__ import annotations

import argparse
import json
import subprocess
import sys
from pathlib import Path

METHODS = {"get", "put", "post", "delete", "patch"}


def load(api_dir: Path, revision: str) -> dict:
    raw = subprocess.check_output(
        ["git", "-C", str(api_dir), "show", f"{revision}:openapi/v1/openapi.json"],
        text=True,
    )
    return json.loads(raw)


def operations(document: dict) -> dict:
    result = {}
    for path, item in document.get("paths", {}).items():
        for method, operation in item.items():
            if method in METHODS:
                result[f"{method.upper()} {path}"] = operation
    return result


def diff(a, b, path: str = "", out: list | None = None) -> list:
    if out is None:
        out = []
    if type(a) is not type(b):
        out.append({"path": path, "change": "type", "old": a, "new": b})
        return out
    if isinstance(a, dict):
        for key in sorted(set(a) | set(b)):
            child = f"{path}/{key}"
            if key not in a:
                out.append({"path": child, "change": "added", "new": b[key]})
            elif key not in b:
                out.append({"path": child, "change": "removed", "old": a[key]})
            else:
                diff(a[key], b[key], child, out)
    elif isinstance(a, list):
        if a != b:
            out.append({"path": path, "change": "list", "old": a, "new": b})
    elif a != b:
        out.append({"path": path, "change": "value", "old": a, "new": b})
    return out


def parameter_key(parameter: dict) -> tuple:
    return (parameter.get("in"), parameter.get("name"))


def operation_changes(old: dict, new: dict) -> list:
    changes = []
    old_params = {parameter_key(p): p for p in old.get("parameters", [])}
    new_params = {parameter_key(p): p for p in new.get("parameters", [])}
    for key in sorted(set(old_params) | set(new_params)):
        name = f"{key[0]} parameter {key[1]}"
        if key not in old_params:
            changes.append({"field": name, "change": "added", "new": new_params[key]})
        elif key not in new_params:
            changes.append({"field": name, "change": "removed", "old": old_params[key]})
        elif old_params[key] != new_params[key]:
            changes.append({
                "field": name,
                "change": "changed",
                "details": diff(old_params[key], new_params[key]),
            })
    old_responses = old.get("responses", {})
    new_responses = new.get("responses", {})
    for code in sorted(set(old_responses) | set(new_responses)):
        if code not in old_responses:
            changes.append({"field": f"response {code}", "change": "added", "new": new_responses[code]})
        elif code not in new_responses:
            changes.append({"field": f"response {code}", "change": "removed", "old": old_responses[code]})
        elif old_responses[code] != new_responses[code]:
            changes.append({
                "field": f"response {code}",
                "change": "changed",
                "details": diff(old_responses[code], new_responses[code]),
            })
    old_content = sorted((old.get("requestBody") or {}).get("content", {}))
    new_content = sorted((new.get("requestBody") or {}).get("content", {}))
    if old_content != new_content:
        changes.append({
            "field": "request content types",
            "change": "changed",
            "old": old_content,
            "new": new_content,
        })
    if old.get("requestBody") != new.get("requestBody"):
        changes.append({
            "field": "request body",
            "change": "changed",
            "details": diff(old.get("requestBody"), new.get("requestBody")),
        })
    if old.get("security") != new.get("security"):
        changes.append({
            "field": "security",
            "change": "changed",
            "old": old.get("security"),
            "new": new.get("security"),
        })
    return changes


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--api-dir", required=True)
    parser.add_argument("--from", dest="old", required=True)
    parser.add_argument("--to", dest="new", required=True)
    parser.add_argument("--json-out", required=True)
    parser.add_argument("--md-out", required=True)
    args = parser.parse_args()

    old = load(Path(args.api_dir), args.old)
    new = load(Path(args.api_dir), args.new)
    old_ops, new_ops = operations(old), operations(new)
    old_schemas = old.get("components", {}).get("schemas", {})
    new_schemas = new.get("components", {}).get("schemas", {})

    changed_ops = {}
    for key in sorted(set(old_ops) & set(new_ops)):
        if old_ops[key] != new_ops[key]:
            changed_ops[key] = operation_changes(old_ops[key], new_ops[key])

    schema_changes = {}
    for name in sorted(set(old_schemas) | set(new_schemas)):
        if name not in old_schemas:
            schema_changes[name] = {"change": "added", "new": new_schemas[name]}
        elif name not in new_schemas:
            schema_changes[name] = {"change": "removed", "old": old_schemas[name]}
        elif old_schemas[name] != new_schemas[name]:
            schema_changes[name] = {
                "change": "changed",
                "details": diff(old_schemas[name], new_schemas[name]),
            }

    report = {
        "schema": "melodee-openapi-diff/1",
        "from": {"revision": args.old, "version": old["info"]["version"]},
        "to": {"revision": args.new, "version": new["info"]["version"]},
        "counts": {
            "paths": [len(old.get("paths", {})), len(new.get("paths", {}))],
            "operations": [len(old_ops), len(new_ops)],
            "schemas": [len(old_schemas), len(new_schemas)],
        },
        "paths_added": sorted(set(new.get("paths", {})) - set(old.get("paths", {}))),
        "paths_removed": sorted(set(old.get("paths", {})) - set(new.get("paths", {}))),
        "operations_added": sorted(set(new_ops) - set(old_ops)),
        "operations_removed": sorted(set(old_ops) - set(new_ops)),
        "changed_operations": changed_ops,
        "schemas_added": sorted(set(new_schemas) - set(old_schemas)),
        "schemas_removed": sorted(set(old_schemas) - set(new_schemas)),
        "changed_schemas": schema_changes,
        "security_schemes_changed": old.get("components", {}).get("securitySchemes")
        != new.get("components", {}).get("securitySchemes"),
    }
    Path(args.json_out).write_text(json.dumps(report, indent=2) + "\n")

    lines = [
        "# OpenAPI contract diff",
        "",
        f"From **{report['from']['version']}** (`{args.old}`) to "
        f"**{report['to']['version']}** (`{args.new}`).",
        "",
        "| Item | Old | New |",
        "|---|---:|---:|",
    ]
    for label, (before, after) in [
        ("Paths", report["counts"]["paths"]),
        ("Operations", report["counts"]["operations"]),
        ("Schemas", report["counts"]["schemas"]),
    ]:
        lines.append(f"| {label} | {before} | {after} |")
    lines += [
        "",
        f"- Added paths: {len(report['paths_added'])}",
        f"- Removed paths: {len(report['paths_removed'])}",
        f"- Added operations: {len(report['operations_added'])}",
        f"- Removed operations: {len(report['operations_removed'])}",
        f"- Changed operations: {len(changed_ops)}",
        f"- Added schemas: {len(report['schemas_added'])}",
        f"- Removed schemas: {len(report['schemas_removed'])}",
        f"- Changed schemas: {len(schema_changes)}",
        f"- Security schemes changed: {report['security_schemes_changed']}",
        "",
        "## Changed operations",
        "",
    ]
    if not changed_ops:
        lines.append("None.")
    for key, changes in changed_ops.items():
        lines.append(f"### `{key}`")
        lines.append("")
        for change in changes:
            lines.append(f"- **{change['field']}** — {change['change']}")
        lines.append("")
    lines += ["## Changed component schemas", ""]
    if not schema_changes:
        lines.append("None.")
    for name, change in schema_changes.items():
        lines.append(f"- `{name}` — {change['change']}")
    lines.append("")
    Path(args.md_out).write_text("\n".join(lines))
    print(
        f"{report['from']['version']} -> {report['to']['version']}: "
        f"{len(changed_ops)} changed operation(s), "
        f"{len(schema_changes)} changed schema(s), "
        f"{len(report['operations_added'])} added, {len(report['operations_removed'])} removed"
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
