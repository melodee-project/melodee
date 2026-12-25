#!/usr/bin/env python3
"""Component version consistency for the consolidated repository.

One product version (SemVer) and one version per component: the API is SemVer,
the Admin UI, Auth UI and CLI are CalVer. Per ADR-0045 the product version
tracks the API version: the root `VERSION` must equal the API component
`VERSION`. This check proves that the root product version, the distribution
lock, every component `VERSION` file and the component package metadata agree.
Release tags are `v<SemVer>` for the product and `<component>-v<version>` for
a component.

It also proves contract-pin consistency: every consumer pin of the contract
version or artifact digest (consumer release metadata, the Auth UI integration
test pin, the CLI pinned-contract literal and the first-party lockfile entries,
including the dev-only fuzz workspace) must match the authoritative artifact.
Those pins are mechanical and move with every contract release; when one is
missed, this gate must fail locally in under a second instead of a hosted
workflow failing twenty minutes later.

    python3 scripts/versions.py check
"""

from __future__ import annotations

import hashlib
import json
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SEMVER = re.compile(r"^\d+\.\d+\.\d+$")
CALVER = re.compile(r"^(?:19|20)\d{2}\.\d{1,2}\.\d+(?:-rc\.\d+)?$")
COMPONENTS = ("api", "admin-ui", "auth-ui", "cli")
SCHEMES = {"api": ("SemVer", SEMVER), "admin-ui": ("CalVer", CALVER),
           "auth-ui": ("CalVer", CALVER), "cli": ("CalVer", CALVER)}


def read(path: Path) -> str:
    return path.read_text(encoding="utf-8").strip()


def compose_dev_build_arg(compose_dev: str, service: str, arg_name: str) -> str | None:
    """Return the quoted build arg value for a service in compose.dev.yaml."""
    block_match = re.search(
        rf"^  {re.escape(service)}:[ \t]*\n(.*?)(?=^  [a-zA-Z0-9_-]+:[ \t]*$|^[^\s#]|\Z)",
        compose_dev,
        re.MULTILINE | re.DOTALL,
    )
    if not block_match:
        return None
    arg_match = re.search(
        rf'^\s+{re.escape(arg_name)}:\s*"([^"]+)"',
        block_match.group(1),
        re.MULTILINE,
    )
    return arg_match.group(1) if arg_match else None


def check() -> list[str]:
    problems: list[str] = []
    version = read(ROOT / "VERSION")
    if not SEMVER.fullmatch(version):
        problems.append(f"root VERSION {version!r} is not SemVer")
    changelog = (ROOT / "CHANGELOG.md").read_text(encoding="utf-8")
    if not re.search(
        rf"^##\s+\[?{re.escape(version)}\]?(?:\s|$)",
        changelog,
        re.MULTILINE,
    ):
        problems.append(
            f"root CHANGELOG.md has no '## [{version}] - YYYY-MM-DD' section "
            "for VERSION; add it in the same change as the version bump"
        )
    if not re.search(r"^##\s+\[Unreleased\]", changelog, re.MULTILINE):
        problems.append(
            "root CHANGELOG.md has no '## [Unreleased]' section; "
            "pending entries belong there until a version bump"
        )
    lock = json.loads((ROOT / "versions.lock.json").read_text(encoding="utf-8"))
    if lock.get("distribution_version") != version:
        problems.append(f"versions.lock.json distribution_version {lock.get('distribution_version')} != VERSION {version}")
    components = lock.get("components", {})
    for component in COMPONENTS:
        scheme, pattern = SCHEMES[component]
        component_version = read(ROOT / component / "VERSION")
        if not pattern.fullmatch(component_version):
            problems.append(f"{component} VERSION {component_version!r} is not {scheme}")
        locked = components.get(component, {}).get("source_version")
        if locked != component_version:
            problems.append(f"versions.lock.json {component} source_version {locked!r} != {component_version!r}")

    api_version = read(ROOT / "api/VERSION")
    if version != api_version:
        problems.append(
            f"root VERSION {version!r} != api VERSION {api_version!r} "
            "(product version tracks the API version; ADR-0045)"
        )
    manifest = read(ROOT / "api/Cargo.toml")
    workspace = re.search(r'^\[workspace\.package\].*?^version\s*=\s*"([^"]+)"', manifest, re.MULTILINE | re.DOTALL)
    if not workspace or workspace.group(1) != api_version:
        problems.append(f"api Cargo [workspace.package] version does not match api VERSION {api_version}")
    # The disposable dev stack pins each component image build arg separately
    # from its component VERSION; drift here fails the compose build at image time.
    compose_dev = (ROOT / "compose.dev.yaml").read_text(encoding="utf-8")
    for service, arg_name, expected in (
        ("api", "VERSION", api_version),
        ("auth-ui", "APP_VERSION", read(ROOT / "auth-ui/VERSION")),
        ("admin-ui", "APP_VERSION", read(ROOT / "admin-ui/VERSION")),
        ("cli", "VERSION", read(ROOT / "cli/VERSION")),
    ):
        found = compose_dev_build_arg(compose_dev, service, arg_name)
        if found != expected:
            problems.append(
                f"compose.dev.yaml {service} build {arg_name} "
                f"{found or 'missing'!r} != {service} VERSION {expected}"
            )
    contract = json.loads((ROOT / "api/openapi/v1/openapi.json").read_text(encoding="utf-8"))
    if contract.get("info", {}).get("version") != api_version:
        problems.append(f"OpenAPI info.version {contract.get('info', {}).get('version')} != api VERSION {api_version}")

    for component in ("admin-ui", "auth-ui"):
        package = json.loads((ROOT / component / "package.json").read_text(encoding="utf-8"))
        component_version = read(ROOT / component / "VERSION")
        if package.get("version") != component_version:
            problems.append(f"{component} package.json version {package.get('version')} != VERSION {component_version}")

    cli_version = read(ROOT / "cli/VERSION")
    cli_manifest = read(ROOT / "cli/Cargo.toml")
    package_version = re.search(r'^version\s*=\s*"([^"]+)"', cli_manifest, re.MULTILINE)
    if not package_version or package_version.group(1) != cli_version:
        problems.append(f"cli Cargo package version does not match cli VERSION {cli_version}")

    artifact_digest = hashlib.sha256((ROOT / "api/openapi/v1/openapi.json").read_bytes()).hexdigest()
    contract_version = contract.get("info", {}).get("version")
    for component in ("admin-ui", "auth-ui", "cli"):
        provenance_path = ROOT / component / "contracts/openapi/PROVENANCE.json"
        if not provenance_path.is_file():
            problems.append(f"{component} contract provenance is missing")
            continue
        provenance = json.loads(provenance_path.read_text(encoding="utf-8"))
        if provenance.get("contractVersion") != contract_version:
            problems.append(f"{component} provenance contractVersion {provenance.get('contractVersion')} "
                            f"!= {contract_version}")
        if provenance.get("artifactSha256") != artifact_digest:
            problems.append(f"{component} provenance artifactSha256 != authoritative digest")
    pin = json.loads((ROOT / "website/reference/api-pin.json").read_text(encoding="utf-8"))
    if pin.get("contractVersion") != contract_version or pin.get("sha256") != artifact_digest:
        problems.append("website/reference/api-pin.json does not match the authoritative contract")
    reference = json.loads((ROOT / "website/src/generated/openapi-reference.json").read_text(encoding="utf-8"))
    if reference.get("version") != contract_version:
        problems.append(f"website generated API reference version {reference.get('version')} != {contract_version}")
    component_manifest = json.loads((ROOT / "website/components/manifest.json").read_text(encoding="utf-8"))
    api_component = next((item for item in component_manifest.get("components", [])
                          if item.get("id") == "melodee-api"), None)
    if api_component is None or api_component.get("version") != components["api"]["source_version"]:
        problems.append("website component manifest API version does not match versions.lock.json")

    # Contract-pin consistency. These pins are mechanical release artifacts:
    # they must move with every contract release. Each one below has, in a
    # past release, been missed locally and caught only by a hosted workflow.
    admin_release = json.loads((ROOT / "admin-ui/release-metadata.json").read_text(encoding="utf-8"))
    if admin_release.get("supportedApiContract") != contract_version:
        problems.append(
            "admin-ui/release-metadata.json supportedApiContract "
            f"{admin_release.get('supportedApiContract')!r} != contract {contract_version}"
        )
    auth_release = json.loads((ROOT / "auth-ui/release-metadata.json").read_text(encoding="utf-8"))
    baseline = auth_release.get("contractBaseline", {})
    if baseline.get("version") != contract_version:
        problems.append(
            "auth-ui/release-metadata.json contractBaseline.version "
            f"{baseline.get('version')!r} != contract {contract_version}"
        )
    if baseline.get("artifactSha256") != artifact_digest:
        problems.append(
            "auth-ui/release-metadata.json contractBaseline.artifactSha256 != authoritative digest"
        )
    cli_release = json.loads((ROOT / "cli/release/metadata.json").read_text(encoding="utf-8"))
    if cli_release.get("pinnedApiContract") != contract_version:
        problems.append(
            "cli/release/metadata.json pinnedApiContract "
            f"{cli_release.get('pinnedApiContract')!r} != contract {contract_version}"
        )
    if cli_release.get("pinnedApiContractSha256") != artifact_digest:
        problems.append(
            "cli/release/metadata.json pinnedApiContractSha256 != authoritative digest"
        )
    upstream = json.loads(
        (ROOT / "auth-ui/tests/integration/upstream.json").read_text(encoding="utf-8")
    )
    upstream_api = upstream.get("api", {})
    if upstream_api.get("contractVersion") != contract_version:
        problems.append(
            "auth-ui/tests/integration/upstream.json api.contractVersion "
            f"{upstream_api.get('contractVersion')!r} != contract {contract_version}"
        )
    if upstream_api.get("artifactSha256") != artifact_digest:
        problems.append(
            "auth-ui/tests/integration/upstream.json api.artifactSha256 != authoritative digest"
        )
    if upstream.get("cli", {}).get("pinnedContractVersion") != contract_version:
        problems.append(
            "auth-ui/tests/integration/upstream.json cli.pinnedContractVersion "
            f"{upstream.get('cli', {}).get('pinnedContractVersion')!r} != contract {contract_version}"
        )
    main_rs = (ROOT / "cli/src/main.rs").read_text(encoding="utf-8")
    pinned = re.search(r"Pinned contract: (\d+\.\d+\.\d+)", main_rs)
    if not pinned or pinned.group(1) != contract_version:
        problems.append(
            "cli/src/main.rs pinned-contract literal "
            f"{pinned.group(1) if pinned else 'missing'!r} != contract {contract_version}"
        )

    def lockfile_version(path: Path, package: str) -> str | None:
        text = path.read_text(encoding="utf-8")
        match = re.search(
            rf'\[\[package\]\]\nname = "{re.escape(package)}"\nversion = "([^"]+)"', text
        )
        return match.group(1) if match else None

    for lock_path, packages in (
        (ROOT / "api/Cargo.lock", ("melodee-api", "melodee-domain")),
        (ROOT / "api/fuzz/Cargo.lock", ("melodee-api", "melodee-domain")),
    ):
        for package in packages:
            recorded = lockfile_version(lock_path, package)
            if recorded != api_version:
                problems.append(
                    f"{lock_path.relative_to(ROOT)} {package} version {recorded!r} "
                    f"!= api VERSION {api_version}"
                )
    recorded_cli = lockfile_version(ROOT / "cli/Cargo.lock", "melodee-cli")
    if recorded_cli != cli_version:
        problems.append(
            f"cli/Cargo.lock melodee-cli version {recorded_cli!r} != cli VERSION {cli_version}"
        )

    if problems:
        for problem in problems:
            print(f"FAIL: {problem}", file=sys.stderr)
    else:
        print(
            f"PASS: product {version} (SemVer); api {api_version} (SemVer); "
            f"admin-ui {read(ROOT / 'admin-ui/VERSION')}, auth-ui {read(ROOT / 'auth-ui/VERSION')}, "
            f"cli {cli_version} (CalVer)"
        )
    return problems


def main() -> int:
    return 1 if check() else 0


if __name__ == "__main__":
    raise SystemExit(main())
