#!/usr/bin/env python3
"""Classify changed repository paths into verification scope (ADR-0092).

The classifier is deliberately fail-closed: any path that is not explicitly
classified as documentation, a mechanical contract artifact, or a component
source tree selects the full component/release matrix. `scripts/ci-hardening.py`
checks that the CI workflows call this classifier and that the component
workflows no longer trigger duplicate pull-request or push runs on their own.

Outputs are flat booleans suitable for GitHub Actions job outputs:

  full               full matrix (all component gates + distribution + website)
  api/admin_ui/...   run the full component reusable workflow
  distribution       run the root distribution gate
  website            run the website verification gate
  contract           run the contract-consumer verification job
  contract_api/...   consumer flags used by the contract job
  lock               lock-only release/lock/version verification gate
"""

from __future__ import annotations

import argparse
import fnmatch
import json
import subprocess
from dataclasses import dataclass, field
from pathlib import Path

SCHEMA = "melodee-ci-scope/1"
COMPONENTS = ("api", "admin-ui", "auth-ui", "cli")
CONTRACT_CONSUMERS = ("api", "admin-ui", "auth-ui", "cli")

# Component contract artifacts and generated outputs. A change that only touches
# these paths runs contract verification (and the root distribution/contract
# drift gate) instead of unrelated E2E/database/fuzz/soak suites.
CONTRACT_PATTERNS: dict[str, tuple[str, ...]] = {
    "api": (
        "api/openapi/**",
        "api/design/evidence/implementation/admin-operation-inventory.json",
        "api/design/evidence/implementation/admin-operation-inventory.md",
        "api/design/evidence/implementation/openapi-diff-*.json",
        "api/design/evidence/implementation/openapi-diff-*.md",
    ),
    "admin-ui": (
        "admin-ui/contracts/openapi/**",
        "admin-ui/src/api/schema.d.ts",
        "admin-ui/src/api/validators.generated.ts",
        "admin-ui/design/evidence/implementation/operation-contracts.json",
        "admin-ui/design/evidence/implementation/route-operation-capability.md",
        "admin-ui/release-metadata.json",
    ),
    "auth-ui": (
        "auth-ui/contracts/openapi/**",
        "auth-ui/src/api/schema.d.ts",
        "auth-ui/release-metadata.json",
    ),
    "cli": (
        "cli/contracts/openapi/**",
        "cli/src/generated/operations.rs",
        "cli/release/metadata.json",
    ),
}

# Documentation and generated release/site metadata do not change component
# executable behavior; they still run the distribution and website gates.
DOC_PATTERNS: tuple[str, ...] = (
    "README.md",
    "CHANGELOG.md",
    "AGENTS.md",
    "CONTRIBUTING.md",
    "SECURITY.md",
    "NOTICE.md",
    "LICENSE",
    "docs/**",
    "design/**",
    "graphics/**",
    "api/docs/**",
    "api/README.md",
    "api/CHANGELOG.md",
    "api/design/**",
    "admin-ui/docs/**",
    "admin-ui/README.md",
    "admin-ui/CHANGELOG.md",
    "auth-ui/docs/**",
    "auth-ui/README.md",
    "auth-ui/CHANGELOG.md",
    "cli/docs/**",
    "cli/README.md",
    "cli/CHANGELOG.md",
    "cli/design/**",
    "website/**",
    "VERSION",
    "versions.lock.json",
)

WEBSITE_PATTERNS: tuple[str, ...] = (
    "website/**",
    "docs/**",
    "design/**",
    "graphics/**",
    "api/openapi/**",
    "api/docs/**",
    "api/README.md",
    "admin-ui/docs/**",
    "admin-ui/README.md",
    "auth-ui/docs/**",
    "auth-ui/README.md",
    "cli/docs/**",
    "cli/README.md",
    "VERSION",
    "versions.lock.json",
)

# Parser / untrusted-input paths that require running the cargo-fuzz suite in
# api.yml. Routine API endpoints, migrations, or unrelated Cargo bumps skip the
# 12+ minute sanitizer fuzz job on PRs (full matrix and workflow_dispatch still
# run it).
API_FUZZ_PATTERNS: tuple[str, ...] = (
    "api/fuzz/**",
    "api/crates/**",
    "api/src/ingest/**",
    "api/src/mql/**",
    "api/src/domain/**",
    "api/src/playlists/**",
    "api/src/legacy/**",
    "shared/melodee-metadata/**",
)

# CI/release tooling changes are never eligible for scoped checks or verified
# tree reuse; they force the full matrix.
TRUSTED_TOOLING_PATTERNS: tuple[str, ...] = (
    ".github/**",
    "scripts/**",
)

LOCK_ONLY_PATHS = frozenset({"versions.lock.json"})


@dataclass
class Scope:
    full: bool = False
    api: bool = False
    api_fuzz: bool = False
    admin_ui: bool = False
    auth_ui: bool = False
    cli: bool = False
    distribution: bool = False
    website: bool = False
    contract: bool = False
    contract_api: bool = False
    contract_admin_ui: bool = False
    contract_auth_ui: bool = False
    contract_cli: bool = False
    lock: bool = False
    reasons: list[str] = field(default_factory=list)

    def as_dict(self) -> dict[str, object]:
        return {
            "schema": SCHEMA,
            "full": self.full,
            "api": self.api,
            "api-fuzz": self.api_fuzz,
            "admin-ui": self.admin_ui,
            "auth-ui": self.auth_ui,
            "cli": self.cli,
            "distribution": self.distribution,
            "website": self.website,
            "contract": self.contract,
            "contract_api": self.contract_api,
            "contract_admin_ui": self.contract_admin_ui,
            "contract_auth_ui": self.contract_auth_ui,
            "contract_cli": self.contract_cli,
            "lock": self.lock,
            "reasons": list(self.reasons),
        }

    def github_outputs(self) -> dict[str, str]:
        data = self.as_dict()
        keys = (
            "full", "api", "api-fuzz", "admin-ui", "auth-ui", "cli", "distribution",
            "website", "contract", "contract_api", "contract_admin_ui",
            "contract_auth_ui", "contract_cli", "lock",
        )
        return {
            key.replace("-", "_"): ("true" if data[key] else "false")
            for key in keys
        }


def matches(path: str, patterns: tuple[str, ...]) -> bool:
    return any(fnmatch.fnmatchcase(path, pattern) for pattern in patterns)


def classify(changed_files: list[str]) -> Scope:
    files = sorted({path.strip().lstrip("./") for path in changed_files if path.strip()})
    scope = Scope()
    if not files:
        scope.full = True
        scope.reasons.append("no changed-file list (fail closed)")
        return full_matrix(scope)

    if any(matches(path, TRUSTED_TOOLING_PATTERNS) for path in files):
        scope.reasons.append("CI/release tooling changed; full matrix required")
        return full_matrix(scope)

    if set(files) <= LOCK_ONLY_PATHS:
        scope.lock = True
        scope.reasons.append("lock-only change: versions.lock.json")
        return scope

    for path in files:
        if path == "versions.lock.json":
            scope.distribution = True
            scope.website = True
            scope.reasons.append(f"{path}: lock manifest change")
            continue
        if matches(path, DOC_PATTERNS) and not matches(path, CONTRACT_PATTERNS["api"] + CONTRACT_PATTERNS["admin-ui"] + CONTRACT_PATTERNS["auth-ui"] + CONTRACT_PATTERNS["cli"]):
            scope.distribution = True
            if matches(path, WEBSITE_PATTERNS):
                scope.website = True
            scope.reasons.append(f"{path}: documentation/release metadata")
            continue
        if matches(path, CONTRACT_PATTERNS["api"]):
            scope.distribution = True
            scope.contract = True
            if path.startswith("api/openapi/"):
                scope.contract_api = True
                scope.contract_admin_ui = True
                scope.contract_auth_ui = True
                scope.contract_cli = True
                scope.website = True
                scope.reasons.append(f"{path}: authoritative contract change; all consumers affected")
            else:
                scope.contract_api = True
                scope.reasons.append(f"{path}: API contract evidence")
            continue
        if matches(path, CONTRACT_PATTERNS["admin-ui"]):
            scope.distribution = True
            scope.contract = True
            scope.contract_admin_ui = True
            scope.reasons.append(f"{path}: Admin UI contract metadata")
            continue
        if matches(path, CONTRACT_PATTERNS["auth-ui"]):
            scope.distribution = True
            scope.contract = True
            scope.contract_auth_ui = True
            scope.reasons.append(f"{path}: Auth UI contract metadata")
            continue
        if matches(path, CONTRACT_PATTERNS["cli"]):
            scope.distribution = True
            scope.contract = True
            scope.contract_cli = True
            scope.reasons.append(f"{path}: CLI contract metadata")
            continue
        if path.startswith("shared/melodee-metadata/"):
            scope.distribution = True
            scope.api = True
            scope.api_fuzz = True
            scope.cli = True
            scope.reasons.append(f"{path}: shared metadata crate change affects API, fuzz, and CLI")
            continue
        if path.startswith("api/"):
            scope.distribution = True
            scope.api = True
            if matches(path, API_FUZZ_PATTERNS):
                scope.api_fuzz = True
                scope.reasons.append(f"{path}: API parser/fuzz source change")
            else:
                scope.reasons.append(f"{path}: API source/build/test change")
            continue
        if path.startswith("admin-ui/"):
            scope.distribution = True
            scope.admin_ui = True
            scope.reasons.append(f"{path}: Admin UI source/build/test change")
            continue
        if path.startswith("auth-ui/"):
            scope.distribution = True
            scope.auth_ui = True
            scope.reasons.append(f"{path}: Auth UI source/build/test change")
            continue
        if path.startswith("cli/"):
            scope.distribution = True
            scope.cli = True
            scope.reasons.append(f"{path}: CLI source/build/test change")
            continue
        if path.startswith("website/"):
            scope.distribution = True
            scope.website = True
            scope.reasons.append(f"{path}: website source/content change")
            continue
        if matches(path, DOC_PATTERNS):
            scope.distribution = True
            if matches(path, WEBSITE_PATTERNS):
                scope.website = True
            scope.reasons.append(f"{path}: documentation/release metadata")
            continue
        scope.reasons.append(f"{path}: unclassified path; full matrix required")
        return full_matrix(scope)
    return scope


def full_matrix(scope: Scope) -> Scope:
    scope.full = True
    scope.api = True
    scope.api_fuzz = True
    scope.admin_ui = True
    scope.auth_ui = True
    scope.cli = True
    scope.distribution = True
    scope.website = True
    scope.contract = False
    scope.contract_api = False
    scope.contract_admin_ui = False
    scope.contract_auth_ui = False
    scope.contract_cli = False
    scope.lock = False
    return scope


def git_changed_files(base: str, head: str) -> list[str]:
    if not base or not head or set(base) <= {"0"} or set(head) <= {"0"}:
        raise RuntimeError("base/head revision is missing or the null SHA")
    result = subprocess.run(
        ["git", "diff", "--name-only", "--diff-filter=ACMRD", f"{base}...{head}"],
        capture_output=True, text=True, check=False,
    )
    if result.returncode != 0:
        raise RuntimeError(result.stderr.strip() or "git diff failed")
    return [line for line in result.stdout.splitlines() if line.strip()]


def write_github_output(path: str, outputs: dict[str, str]) -> None:
    with Path(path).open("a", encoding="utf-8") as handle:
        for key, value in outputs.items():
            handle.write(f"{key}={value}\n")


def summary_markdown(scope: Scope, tree_sha: str | None = None) -> str:
    lines = ["## Verification scope (ADR-0092)", ""]
    if tree_sha:
        lines += [f"- Tested tree: `{tree_sha}`"]
    outputs = scope.github_outputs()
    selected = [key for key, value in outputs.items() if value == "true"]
    lines.append(f"- Selected checks: {', '.join(selected) if selected else 'none'}")
    lines.append("- Classification reasons:")
    lines.extend(f"  - {reason}" for reason in scope.reasons)
    if scope.full:
        lines.append("- **Fail-closed full matrix selected.**")
    return "\n".join(lines) + "\n"


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--base", help="base commit/ref for pull-request diff")
    parser.add_argument("--head", help="head commit/ref for pull-request diff")
    parser.add_argument("--changed-file", action="append", default=[],
                        help="explicit changed path (repeatable; for tests/scripts)")
    parser.add_argument("--full", action="store_true",
                        help="force the fail-closed full matrix")
    parser.add_argument("--tree-sha", help="exact Git tree SHA tested by the caller")
    parser.add_argument("--github-output", help="append GITHUB_OUTPUT key=value lines")
    parser.add_argument("--summary", help="append a Markdown summary to this path")
    parser.add_argument("--json", action="store_true", help="print the JSON decision")
    args = parser.parse_args(argv)

    if args.full:
        scope = full_matrix(Scope(reasons=["forced full matrix"]))
    elif args.changed_file:
        scope = classify(args.changed_file)
    elif args.base and args.head:
        try:
            scope = classify(git_changed_files(args.base, args.head))
        except RuntimeError as exc:
            scope = full_matrix(Scope(reasons=[f"changed-file classification failed: {exc}"]))
    else:
        parser.error("provide --full, --changed-file, or both --base and --head")

    if args.github_output:
        write_github_output(args.github_output, scope.github_outputs())
    if args.summary:
        with Path(args.summary).open("a", encoding="utf-8") as handle:
            handle.write(summary_markdown(scope, args.tree_sha))
    if args.json:
        print(json.dumps(scope.as_dict(), indent=2, sort_keys=True))
    else:
        print(summary_markdown(scope, args.tree_sha), end="")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
