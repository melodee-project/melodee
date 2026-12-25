#!/usr/bin/env python3
"""One-command Melodee release preparation (preserving independent SemVer + CalVer).

Usage:
  python3 scripts/release.py plan --version 1.19.0
  python3 scripts/release.py cut 1.19.0 [--adr ADR-0106 ...] [--components auto|all|api,admin-ui]

What `cut` automates:
  1. Detects which components changed since the last `v*` tag (or uses `--components`).
  2. Bumps product/API SemVer (`VERSION`, `api/VERSION`, `api/Cargo.toml`, `api/Dockerfile`,
     `compose.dev.yaml`, `api/README.md`) and changed UI/CLI CalVer (`YYYY.M.PATCH` in
     `<comp>/VERSION`, `package.json`/`package-lock.json` or `Cargo.toml`, `Dockerfile`,
     metadata JSONs, `cli/src/main.rs`).
  3. Updates `versions.lock.json` `distribution_version` and `source_version` fields
     (never fabricating image digests).
  4. Refreshes Rust lockfiles (`api/Cargo.lock`, `api/fuzz/Cargo.lock`, `cli/Cargo.lock`).
  5. Runs OpenAPI baseline increment (`api/scripts/openapi-baseline.py`) and diff when
     `--adr` is passed, then re-vendors and regenerates consumer bindings.
  6. Dates `CHANGELOG.md` and `api/CHANGELOG.md` under `## [Unreleased]`.
  7. Runs local version, lock, and contract consistency checks.
"""

from __future__ import annotations

import argparse
import datetime as dt
import json
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SEMVER_RE = re.compile(r"^(\d+)\.(\d+)\.(\d+)$")
CALVER_RE = re.compile(r"^(\d{4})\.(\d{1,2})\.(\d+)$")
CALVER_COMPONENTS = ("admin-ui", "auth-ui", "cli")
ALL_COMPONENTS = ("api", "admin-ui", "auth-ui", "cli")


def run(cmd: list[str], cwd: Path = ROOT, check: bool = True) -> subprocess.CompletedProcess[str]:
    print(f"$ {' '.join(cmd)}  (cwd={cwd.relative_to(ROOT) if cwd != ROOT else '.'})")
    return subprocess.run(cmd, cwd=cwd, text=True, check=check)


def last_product_tag() -> str | None:
    proc = subprocess.run(
        ["git", "tag", "--list", "v*", "--sort=-v:refname"],
        cwd=ROOT,
        capture_output=True,
        text=True,
        check=False,
    )
    if proc.returncode != 0:
        return None
    for line in proc.stdout.splitlines():
        tag = line.strip()
        if tag and SEMVER_RE.fullmatch(tag.removeprefix("v")):
            return tag
    return None


def detect_changed_components(since_tag: str | None) -> list[str]:
    if not since_tag:
        return list(ALL_COMPONENTS)
    proc = subprocess.run(
        ["git", "diff", "--name-only", f"{since_tag}...HEAD"],
        cwd=ROOT,
        capture_output=True,
        text=True,
        check=True,
    )
    changed: set[str] = set()
    for raw in proc.stdout.splitlines():
        path = raw.strip()
        if not path:
            continue
        top = path.split("/", 1)[0]
        if top in ALL_COMPONENTS:
            changed.add(top)
        elif path.startswith("shared/melodee-metadata/"):
            changed.add("api")
            changed.add("cli")
    return [c for c in ALL_COMPONENTS if c in changed]


def next_calver(current: str, release_date: dt.date) -> str:
    match = CALVER_RE.fullmatch(current.strip())
    if not match:
        raise ValueError(f"Expected CalVer YYYY.M.PATCH, got {current!r}")
    year, month, patch = int(match.group(1)), int(match.group(2)), int(match.group(3))
    if (year, month) == (release_date.year, release_date.month):
        return f"{year}.{month}.{patch + 1}"
    return f"{release_date.year}.{release_date.month}.0"


def read_text(rel: str) -> str:
    return (ROOT / rel).read_text(encoding="utf-8")


def write_text(rel: str, content: str) -> None:
    (ROOT / rel).write_text(content, encoding="utf-8")


def replace_exact_or_regex(rel: str, pattern: str, replacement: str, count: int = 0) -> None:
    text = read_text(rel)
    new_text, n = re.subn(pattern, replacement, text, count=count, flags=re.MULTILINE)
    if n == 0 and replacement not in text:
        raise RuntimeError(f"{rel}: pattern {pattern!r} matched 0 times")
    if new_text != text:
        write_text(rel, new_text)


def update_compose_dev_build_arg(service: str, arg_name: str, new_value: str) -> None:
    """Update a quoted build arg inside a specific service block of compose.dev.yaml."""
    text = read_text("compose.dev.yaml")
    block_match = re.search(
        rf"^  {re.escape(service)}:[ \t]*\n(.*?)(?=^  [a-zA-Z0-9_-]+:[ \t]*$|^[^\s#]|\Z)",
        text,
        re.MULTILINE | re.DOTALL,
    )
    if not block_match:
        raise RuntimeError(f"compose.dev.yaml: service {service!r} block not found")
    block = block_match.group(1)
    replacement = f'\\g<1>"{new_value}"'
    new_block, n = re.subn(
        rf'^(\s+{re.escape(arg_name)}:\s*)"[^"]+"',
        replacement,
        block,
        count=1,
        flags=re.MULTILINE,
    )
    if n == 0:
        raise RuntimeError(f"compose.dev.yaml: {service} build arg {arg_name!r} not found")
    if new_block != block:
        updated = text[: block_match.start(1)] + new_block + text[block_match.end(1) :]
        write_text("compose.dev.yaml", updated)


def compute_plan(
    target_version: str,
    components_arg: str,
    release_date: dt.date,
) -> dict[str, object]:
    if not SEMVER_RE.fullmatch(target_version):
        raise ValueError(f"Target version must be SemVer MAJOR.MINOR.PATCH, got {target_version!r}")
    prev_tag = last_product_tag()
    if components_arg == "auto":
        changed = detect_changed_components(prev_tag)
        if "api" not in changed:
            changed = ["api", *changed]
    elif components_arg == "all":
        changed = list(ALL_COMPONENTS)
    else:
        changed = [c.strip() for c in components_arg.split(",") if c.strip()]
        invalid = [c for c in changed if c not in ALL_COMPONENTS]
        if invalid:
            raise ValueError(f"Unknown component(s): {', '.join(invalid)}")

    versions: dict[str, dict[str, str]] = {}
    for comp in ALL_COMPONENTS:
        cur = read_text(f"{comp}/VERSION").strip()
        if comp == "api":
            nxt = target_version
        elif comp in changed:
            nxt = next_calver(cur, release_date)
        else:
            nxt = cur
        versions[comp] = {"from": cur, "to": nxt, "changed": comp in changed}

    return {
        "previous_tag": prev_tag,
        "target_version": target_version,
        "release_date": release_date.isoformat(),
        "changed_components": changed,
        "components": versions,
    }


def update_npm_package_versions(comp: str, new_ver: str) -> None:
    for fname in ("package.json", "package-lock.json"):
        path = ROOT / comp / fname
        data = json.loads(path.read_text(encoding="utf-8"))
        data["version"] = new_ver
        if fname == "package-lock.json" and isinstance(data.get("packages"), dict):
            if "" in data["packages"]:
                data["packages"][""]["version"] = new_ver
        path.write_text(json.dumps(data, indent=2) + "\n", encoding="utf-8")


def date_changelog_section(rel: str, heading: str) -> bool:
    text = read_text(rel)
    if heading in text:
        return False
    marker = "## [Unreleased]"
    if marker not in text:
        return False
    updated = text.replace(marker, f"{marker}\n\n{heading}", 1)
    write_text(rel, updated)
    return True


def apply_cut(args: argparse.Namespace) -> int:
    release_date = dt.date.fromisoformat(args.date) if args.date else dt.date.today()
    plan = compute_plan(args.version, args.components, release_date)
    comps = plan["components"]
    assert isinstance(comps, dict)

    new_api = comps["api"]["to"]
    old_api = comps["api"]["from"]
    new_admin = comps["admin-ui"]["to"]
    new_auth = comps["auth-ui"]["to"]
    new_cli = comps["cli"]["to"]

    print(json.dumps(plan, indent=2))

    # 1. Version files, manifests, Dockerfiles
    write_text("VERSION", f"{new_api}\n")
    write_text("api/VERSION", f"{new_api}\n")
    replace_exact_or_regex("api/Cargo.toml", r'^version = "[^"]+"', f'version = "{new_api}"', count=1)
    replace_exact_or_regex("api/Dockerfile", r"^ARG VERSION=[^\s]+", f"ARG VERSION={new_api}")
    update_compose_dev_build_arg("api", "VERSION", new_api)
    replace_exact_or_regex(
        "api/README.md",
        r"\*\*API release baseline:\*\* [0-9]+\.[0-9]+\.[0-9]+",
        f"**API release baseline:** {new_api}",
        count=1,
    )

    if comps["admin-ui"]["changed"]:
        write_text("admin-ui/VERSION", f"{new_admin}\n")
        update_npm_package_versions("admin-ui", new_admin)
        replace_exact_or_regex("admin-ui/Dockerfile", r'^ARG APP_VERSION="[^"]+"', f'ARG APP_VERSION="{new_admin}"')
        update_compose_dev_build_arg("admin-ui", "APP_VERSION", new_admin)

    if comps["auth-ui"]["changed"]:
        write_text("auth-ui/VERSION", f"{new_auth}\n")
        update_npm_package_versions("auth-ui", new_auth)
        replace_exact_or_regex("auth-ui/Dockerfile", r'^ARG APP_VERSION="[^"]+"', f'ARG APP_VERSION="{new_auth}"')
        update_compose_dev_build_arg("auth-ui", "APP_VERSION", new_auth)

    if comps["cli"]["changed"]:
        write_text("cli/VERSION", f"{new_cli}\n")
        replace_exact_or_regex("cli/Cargo.toml", r'^version = "[^"]+"', f'version = "{new_cli}"', count=1)
        replace_exact_or_regex("cli/Dockerfile", r"^ARG VERSION=[^\s]+", f"ARG VERSION={new_cli}")
        update_compose_dev_build_arg("cli", "VERSION", new_cli)

    # 2. Update versions.lock.json source versions (preserve existing digests)
    lock_path = ROOT / "versions.lock.json"
    lock = json.loads(lock_path.read_text(encoding="utf-8"))
    lock["distribution_version"] = new_api
    for comp in ALL_COMPONENTS:
        lock["components"][comp]["source_version"] = comps[comp]["to"]
    lock_path.write_text(json.dumps(lock, indent=2) + "\n", encoding="utf-8")

    # 3. Refresh Rust lockfiles
    if not args.skip_cargo_lock:
        run(["cargo", "update", "--workspace", "--offline"], cwd=ROOT / "api")
        run(["cargo", "update", "--workspace", "--offline"], cwd=ROOT / "api" / "fuzz")
        if comps["cli"]["changed"]:
            run(["cargo", "update", "--workspace", "--offline"], cwd=ROOT / "cli")

    # 4. OpenAPI baseline increment + diff + contract sync
    if not args.skip_contracts:
        if args.adr:
            cmd = [
                sys.executable,
                "scripts/openapi-baseline.py",
                "--release-kind",
                "increment",
                "--version",
                new_api,
                "--apply",
            ]
            for adr in args.adr:
                cmd.extend(["--adr", adr])
            run(cmd, cwd=ROOT / "api")
            prev_tag = plan["previous_tag"]
            if isinstance(prev_tag, str) and prev_tag:
                run(
                    [
                        sys.executable,
                        "scripts/openapi_diff.py",
                        "--old-ref",
                        prev_tag,
                        "--stem",
                        f"openapi-diff-{old_api}-to-{new_api}",
                    ],
                    cwd=ROOT / "api",
                )
        run([sys.executable, "scripts/contracts.py", "sync"])
        run(["npm", "run", "contract:generate"], cwd=ROOT / "admin-ui")
        run(["node", "scripts/generate-response-validators.mjs"], cwd=ROOT / "admin-ui")
        run(["node", "scripts/generate-contract-matrix.mjs"], cwd=ROOT / "admin-ui")
        run(["npm", "run", "contract:generate"], cwd=ROOT / "auth-ui")
        run([sys.executable, "scripts/admin_inventory.py"], cwd=ROOT / "api")
        run([sys.executable, "scripts/generate-openapi-client.py"], cwd=ROOT / "cli")
        run(["npm", "run", "import:api"], cwd=ROOT / "website")
        run(["npm", "run", "import:components"], cwd=ROOT / "website")

    # 5. Update consumer release metadata JSONs & CLI main.rs pinned contract string
    provenance = json.loads((ROOT / "api/openapi/v1/PROVENANCE.json").read_text(encoding="utf-8"))
    new_sha = provenance["artifactSha256"]

    admin_meta = json.loads((ROOT / "admin-ui/release-metadata.json").read_text(encoding="utf-8"))
    admin_meta["supportedApiContract"] = new_api
    write_text("admin-ui/release-metadata.json", json.dumps(admin_meta, indent=2) + "\n")

    auth_meta = json.loads((ROOT / "auth-ui/release-metadata.json").read_text(encoding="utf-8"))
    auth_meta["version"] = new_auth
    auth_meta["contractBaseline"]["version"] = new_api
    auth_meta["contractBaseline"]["artifactSha256"] = new_sha
    write_text("auth-ui/release-metadata.json", json.dumps(auth_meta, indent=2) + "\n")

    upstream = json.loads((ROOT / "auth-ui/tests/integration/upstream.json").read_text(encoding="utf-8"))
    upstream["api"]["contractVersion"] = new_api
    upstream["api"]["artifactSha256"] = new_sha
    upstream["cli"]["version"] = new_cli
    upstream["cli"]["pinnedContractVersion"] = new_api
    write_text("auth-ui/tests/integration/upstream.json", json.dumps(upstream, indent=2) + "\n")

    cli_meta = json.loads((ROOT / "cli/release/metadata.json").read_text(encoding="utf-8"))
    cli_meta["version"] = new_cli
    cli_meta["pinnedApiContract"] = new_api
    cli_meta["pinnedApiContractSha256"] = new_sha
    write_text("cli/release/metadata.json", json.dumps(cli_meta, indent=2) + "\n")

    replace_exact_or_regex(
        "cli/src/main.rs",
        r'"\\nPinned contract: [0-9]+\.[0-9]+\.[0-9]+"',
        f'"\\nPinned contract: {new_api}"',
        count=1,
    )

    # 6. Date changelogs
    date_changelog_section("CHANGELOG.md", f"## [{new_api}] - {release_date.isoformat()}")
    date_changelog_section("api/CHANGELOG.md", f"## {new_api}")

    # 7. Verify consistency
    run([sys.executable, "scripts/versions.py", "check"])
    run([sys.executable, "scripts/release_lock.py", "verify"])
    run([sys.executable, "scripts/contracts.py", "check"])
    run([sys.executable, "api/scripts/release-version.py", "--check"])

    print(f"\nRelease {new_api} prepared cleanly. Review `git diff` and open the release PR.")
    return 0


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    sub = parser.add_subparsers(dest="cmd", required=True)

    p_plan = sub.add_parser("plan", help="Show detected component bumps without editing files")
    p_plan.add_argument("--version", required=True, help="Target product/API SemVer (e.g. 1.19.0)")
    p_plan.add_argument("--components", default="auto", help="auto (default), all, or comma list")
    p_plan.add_argument("--date", default="", help="Override release date YYYY-MM-DD")

    p_cut = sub.add_parser("cut", help="Bump versions, contracts, lockfiles, and changelogs")
    p_cut.add_argument("version", help="Target product/API SemVer (e.g. 1.19.0)")
    p_cut.add_argument("--components", default="auto", help="auto (default), all, or comma list")
    p_cut.add_argument("--date", default="", help="Override release date YYYY-MM-DD")
    p_cut.add_argument("--adr", action="append", default=[], help="Governing ADR ID for OpenAPI increment (repeatable)")
    p_cut.add_argument("--skip-cargo-lock", action="store_true", help="Skip cargo update --workspace --offline")
    p_cut.add_argument("--skip-contracts", action="store_true", help="Skip OpenAPI baseline and consumer regeneration")

    args = parser.parse_args(argv)
    if args.cmd == "plan":
        release_date = dt.date.fromisoformat(args.date) if args.date else dt.date.today()
        print(json.dumps(compute_plan(args.version, args.components, release_date), indent=2))
        return 0
    return apply_cut(args)


if __name__ == "__main__":
    raise SystemExit(main())
