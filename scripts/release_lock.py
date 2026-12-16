#!/usr/bin/env python3
"""Deterministic release lock-digit handling for ADR-0092 C05.

`publish-images` publishes immutable component images and writes a
`digests.txt` artifact with three whitespace-separated fields per line:

    <component> <repository>:<version> sha256:<64 hex>

This tool validates those registry-confirmed digests against the lock/version
files, updates only the expected `versions.lock.json` fields (optionally the
caller-supplied release status note), and can create a normal review PR. It
never pushes to `main`, auto-merges, publishes images or changes qualification
status.

Commands:
  verify  validate the current lock structure and pins
  plan    show the update that would be made from a digests artifact
  apply   update versions.lock.json from a digests artifact
  pin     validate, update on a new branch, commit, push and open a pull request
"""

from __future__ import annotations

import argparse
import copy
import hashlib
import json
import os
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
FIRST_PARTY = ("api", "admin-ui", "auth-ui", "cli")
ALL_COMPONENTS = ("api", "admin-ui", "auth-ui", "cli", "postgres", "proxy")
EXPECTED_COMPONENTS = {
    "api": ("ghcr.io/melodee-project/melodee-api", "MELODEE_API_IMAGE"),
    "admin-ui": ("ghcr.io/melodee-project/melodee-admin-ui", "MELODEE_ADMIN_UI_IMAGE"),
    "auth-ui": ("ghcr.io/melodee-project/melodee-auth-ui", "MELODEE_AUTH_UI_IMAGE"),
    "cli": ("ghcr.io/melodee-project/melodee-cli", "MELODEE_CLI_IMAGE"),
    "postgres": ("docker.io/library/postgres", "MELODEE_POSTGRES_IMAGE"),
    "proxy": ("docker.io/library/nginx", "MELODEE_PROXY_IMAGE"),
}
DIGEST_RE = re.compile(r"^sha256:[a-f0-9]{64}$")
IMAGE_RE = re.compile(r"^(?P<repo>[a-z0-9][a-z0-9._/-]*):(?P<tag>[A-Za-z0-9_.-]+)@(?P<digest>sha256:[a-f0-9]{64})$")


class LockError(ValueError):
    """Safe validation error (no secrets)."""


def read_text(path: Path) -> str:
    return path.read_text(encoding="utf-8").strip()


def load_lock(path: Path) -> dict:
    try:
        data = json.loads(path.read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError) as exc:
        raise LockError(f"cannot read lock {path}: {exc}") from exc
    if not isinstance(data, dict):
        raise LockError("lock must be a JSON object")
    return data


def validate_lock(lock: dict, root: Path) -> list[str]:
    problems: list[str] = []
    version_path = root / "VERSION"
    if not version_path.is_file():
        return [f"missing {version_path}"]
    version = read_text(version_path)
    if lock.get("schema") != 1:
        problems.append(f"lock schema {lock.get('schema')!r} != 1")
    status = lock.get("status")
    if status not in {"starter", "candidate", "qualified"}:
        problems.append(f"invalid lock status {status!r}")
    if lock.get("distribution_version") != version:
        problems.append(
            f"lock distribution_version {lock.get('distribution_version')!r} != VERSION {version!r}"
        )
    if not isinstance(lock.get("status_note"), str) or not lock.get("status_note"):
        problems.append("lock status_note is missing or empty")
    if set(lock.get("platforms", [])) != {"linux/amd64", "linux/arm64"}:
        problems.append("lock platforms must be linux/amd64 and linux/arm64")
    components = lock.get("components")
    if not isinstance(components, dict) or set(components) != set(ALL_COMPONENTS):
        problems.append("lock components must be exactly: " + ", ".join(ALL_COMPONENTS))
        return problems
    for name in ALL_COMPONENTS:
        item = components.get(name)
        if not isinstance(item, dict):
            problems.append(f"{name}: component entry is not an object")
            continue
        repo, env_key = EXPECTED_COMPONENTS[name]
        if item.get("repository") != repo:
            problems.append(f"{name}: repository {item.get('repository')!r} != {repo!r}")
        if item.get("env") != env_key:
            problems.append(f"{name}: env {item.get('env')!r} != {env_key!r}")
        source_version = item.get("source_version")
        if not isinstance(source_version, str) or not source_version:
            problems.append(f"{name}: source_version is missing")
        elif name in FIRST_PARTY:
            component_version_path = root / name / "VERSION"
            if not component_version_path.is_file():
                problems.append(f"{name}: missing {component_version_path}")
            else:
                component_version = read_text(component_version_path)
                if source_version != component_version:
                    problems.append(
                        f"{name}: lock source_version {source_version!r} != {component_version_path} {component_version!r}"
                    )
        image = item.get("image")
        if image is None:
            if status in {"candidate", "qualified"}:
                problems.append(f"{name}: image pin is required for status {status}")
            continue
        if not isinstance(image, str):
            problems.append(f"{name}: image must be a string")
            continue
        match = IMAGE_RE.fullmatch(image)
        if not match:
            problems.append(f"{name}: image must be immutable <repo>:<version>@sha256:<64 hex>")
            continue
        if match.group("repo") != repo:
            problems.append(f"{name}: image repository {match.group('repo')!r} != {repo!r}")
        if isinstance(source_version, str) and match.group("tag") != source_version:
            problems.append(
                f"{name}: image tag {match.group('tag')!r} != source_version {source_version!r}"
            )
    return problems


def parse_digests(text: str) -> dict[str, tuple[str, str]]:
    digests: dict[str, tuple[str, str]] = {}
    for line_no, raw in enumerate(text.splitlines(), 1):
        line = raw.strip()
        if not line or line.startswith("#"):
            continue
        parts = line.split()
        if len(parts) != 3:
            raise LockError(
                f"digests line {line_no}: expected '<component> <repo:version> <sha256:...>'"
            )
        component, image_ref, digest = parts
        if component not in FIRST_PARTY:
            raise LockError(f"digests line {line_no}: unknown component {component!r}")
        if component in digests:
            raise LockError(f"digests line {line_no}: duplicate component {component!r}")
        if not DIGEST_RE.fullmatch(digest):
            raise LockError(f"digests line {line_no}: malformed digest {digest!r}")
        digests[component] = (image_ref, digest)
    missing = [name for name in FIRST_PARTY if name not in digests]
    if missing:
        raise LockError("digests artifact is missing components: " + ", ".join(missing))
    extra = sorted(set(digests) - set(FIRST_PARTY))
    if extra:
        raise LockError("digests artifact has unexpected components: " + ", ".join(extra))
    return digests


def expected_pin(item: dict, digest: str) -> str:
    return f"{item['repository']}:{item['source_version']}@{digest}"


def update_lock(
    lock: dict,
    digests: dict[str, tuple[str, str]],
    *,
    root: Path,
    status_note: str | None = None,
) -> dict:
    problems = validate_lock(lock, root)
    if problems:
        raise LockError("refusing to update an invalid lock: " + "; ".join(problems))
    if set(digests) != set(FIRST_PARTY):
        raise LockError("digest components must be exactly " + ", ".join(FIRST_PARTY))
    updated = copy.deepcopy(lock)
    for component in FIRST_PARTY:
        item = updated["components"][component]
        expected_ref = f"{item['repository']}:{item['source_version']}"
        image_ref, digest = digests[component]
        if image_ref != expected_ref:
            raise LockError(
                f"{component}: digest artifact image {image_ref!r} != expected {expected_ref!r}"
            )
        if not DIGEST_RE.fullmatch(digest):
            raise LockError(f"{component}: malformed digest {digest!r}")
        item["image"] = expected_pin(item, digest)
    if status_note is not None:
        note = status_note.strip()
        if not note:
            raise LockError("status note must not be empty")
        updated["status_note"] = note
    # Prove no unexpected field changed.
    original_cmp = copy.deepcopy(lock)
    updated_cmp = copy.deepcopy(updated)
    for component in FIRST_PARTY:
        original_cmp["components"][component]["image"] = updated_cmp["components"][component]["image"]
    original_cmp.pop("status_note", None)
    updated_cmp.pop("status_note", None)
    if original_cmp != updated_cmp:
        raise LockError("internal error: update would change fields outside image pins/status_note")
    return updated


def atomic_write(path: Path, text: str) -> None:
    mode = path.stat().st_mode & 0o777 if path.exists() else 0o644
    temporary = path.with_name(path.name + ".tmp")
    fd = os.open(temporary, os.O_WRONLY | os.O_CREAT | os.O_TRUNC, mode)
    with os.fdopen(fd, "w", encoding="utf-8") as handle:
        handle.write(text)
    os.replace(temporary, path)


def apply_update(
    root: Path,
    digests_text: str,
    *,
    status_note: str | None = None,
    lock_path: Path | None = None,
    write: bool = True,
) -> tuple[dict, list[str]]:
    path = lock_path or root / "versions.lock.json"
    lock = load_lock(path)
    digests = parse_digests(digests_text)
    updated = update_lock(lock, digests, root=root, status_note=status_note)
    changes = []
    for component in FIRST_PARTY:
        before = lock["components"][component].get("image")
        after = updated["components"][component]["image"]
        if before != after:
            changes.append(f"{component}: {before} -> {after}")
    if lock.get("status_note") != updated.get("status_note"):
        changes.append("status_note updated")
    if write and updated != lock:
        atomic_write(path, json.dumps(updated, indent=2) + "\n")
    return updated, changes


def git_clean(root: Path) -> list[str]:
    result = subprocess.run(
        ["git", "-C", str(root), "status", "--porcelain"],
        capture_output=True, text=True, check=False,
    )
    if result.returncode != 0:
        raise LockError(f"git status failed: {result.stderr.strip()}")
    return [line for line in result.stdout.splitlines() if line.strip()]


def pin_commands(
    *,
    root: Path,
    version: str,
    branch: str,
    title: str,
    body_file: str,
) -> list[list[str]]:
    return [
        ["git", "-C", str(root), "switch", "-c", branch],
        ["git", "-C", str(root), "add", "versions.lock.json"],
        ["git", "-C", str(root), "commit", "-m", title],
        ["git", "-C", str(root), "push", "-u", "origin", branch],
        [
            "gh", "pr", "create", "--base", "main", "--head", branch,
            "--title", title, "--body-file", body_file,
        ],
    ]


def open_lock_pr(
    *,
    root: Path,
    digests_text: str,
    status_note: str | None,
    branch: str | None = None,
    title: str | None = None,
    body_file: str | None = None,
    runner=subprocess.run,
) -> str:
    dirty = git_clean(root)
    if dirty:
        raise LockError(
            "working tree must be clean before pinning; reset/stash unrelated changes first: "
            + ", ".join(dirty[:10])
        )
    lock = load_lock(root / "versions.lock.json")
    digests = parse_digests(digests_text)
    updated = update_lock(lock, digests, root=root, status_note=status_note)
    version = read_text(root / "VERSION")
    branch_name = branch or f"chore/release-{version}-lock-digests"
    title_text = title or f"chore(release): pin {version} component image digests in the distribution lock"
    if not body_file:
        raise LockError("--body-file is required to open the review PR")
    # Check branch/body before mutating the tree.
    exists = runner(
        ["git", "-C", str(root), "show-ref", "--verify", "--quiet", f"refs/heads/{branch_name}"],
        capture_output=True, text=True, check=False,
    )
    if getattr(exists, "returncode", 0) == 0:
        raise LockError(f"branch {branch_name} already exists; choose another --branch")
    if updated == lock and lock.get("status_note") == updated.get("status_note"):
        raise LockError("lock is already pinned to the supplied digests; nothing to open")
    result = runner(
        ["git", "-C", str(root), "switch", "-c", branch_name],
        capture_output=True, text=True, check=False,
    )
    if getattr(result, "returncode", 1) != 0:
        raise LockError(f"git switch failed: {getattr(result, 'stderr', '')}")
    atomic_write(root / "versions.lock.json", json.dumps(updated, indent=2) + "\n")
    for command in pin_commands(
        root=root, version=version, branch=branch_name, title=title_text, body_file=body_file
    )[1:]:
        result = runner(command, capture_output=True, text=True, check=False)
        if getattr(result, "returncode", 1) != 0:
            raise LockError(
                f"command failed: {' '.join(command[:4])}...: {getattr(result, 'stderr', '')}"
            )
    url = (getattr(result, "stdout", "") or "").strip()
    return url or branch_name


def digest_of(text: str) -> str:
    return hashlib.sha256(text.encode("utf-8")).hexdigest()


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--root", default=str(ROOT), help=argparse.SUPPRESS)
    sub = parser.add_subparsers(dest="command", required=True)
    verify_parser = sub.add_parser("verify", help="validate versions.lock.json")
    verify_parser.add_argument("--lock", default="versions.lock.json")
    for name in ("plan", "apply", "pin"):
        sub_parser = sub.add_parser(name)
        sub_parser.add_argument("--digests-file", required=True)
        sub_parser.add_argument("--status-note-file")
        if name == "pin":
            sub_parser.add_argument("--branch")
            sub_parser.add_argument("--title")
            sub_parser.add_argument("--body-file", required=True)
    args = parser.parse_args(argv)
    root = Path(args.root).resolve()
    try:
        if args.command == "verify":
            lock_path = Path(args.lock)
            if not lock_path.is_absolute():
                lock_path = root / lock_path
            problems = validate_lock(load_lock(lock_path), root)
            if problems:
                for problem in problems:
                    print(f"FAIL: {problem}", file=sys.stderr)
                return 1
            print(f"PASS: versions.lock.json is valid ({read_text(root / 'VERSION')})")
            return 0
        digests_text = Path(args.digests_file).read_text(encoding="utf-8")
        status_note = (
            Path(args.status_note_file).read_text(encoding="utf-8")
            if args.status_note_file else None
        )
        if args.command == "plan":
            _updated, changes = apply_update(
                root, digests_text, status_note=status_note, write=False
            )
            if not changes:
                print("No lock changes required.")
            else:
                for change in changes:
                    print(change)
            return 0
        if args.command == "apply":
            updated, changes = apply_update(root, digests_text, status_note=status_note, write=True)
            if not changes:
                print("No lock changes required.")
            else:
                for change in changes:
                    print(change)
                print("Updated versions.lock.json")
            return 0
        if args.command == "pin":
            url = open_lock_pr(
                root=root,
                digests_text=digests_text,
                status_note=status_note,
                branch=args.branch,
                title=args.title,
                body_file=args.body_file,
            )
            print(url)
            return 0
    except LockError as exc:
        print(f"ERROR: {exc}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
