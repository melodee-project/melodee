#!/usr/bin/env python3
"""Resolve and audit the immutable base images used by first-party Dockerfiles.

Every release-affecting ``FROM`` in ``api/``, ``admin-ui/``, ``auth-ui/`` and
``cli/`` must name a tag *and* ``@sha256:`` index digest so the same source can
not silently build on a different operating system or toolchain.  A tag alone is
mutable; a digest alone is hard to read and update.  Keeping both means the tag
documents intent while the digest pins the exact multi-arch index.

Commands::

    python3 scripts/base-images.py                 # show the recorded pins
    python3 scripts/base-images.py --check         # static gate (no network)
    python3 scripts/base-images.py --resolve       # print current registry digests
    python3 scripts/base-images.py --check-remote  # fail when a tag moved
    python3 scripts/base-images.py --write         # update pinned digests

``--write``/``--resolve``/``--check-remote`` need a working Docker buildx
resolver.  They never pull layers: ``docker buildx imagetools inspect`` reads the
registry manifest.  A base update is a reviewed dependency change: run
``--write``, review the diff (digest and date change), then rerun the affected
component gates and ``python3 scripts/do-prechecks.py``.

Only digests actually resolved from the registry are ever written.  The resolver
also refuses a tag that no longer publishes both supported platforms
(``linux/amd64`` and ``linux/arm64``).
"""

from __future__ import annotations

import argparse
import datetime as dt
import re
import shutil
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
DOCKERFILES = [
    "api/Dockerfile",
    "admin-ui/Dockerfile",
    "auth-ui/Dockerfile",
    "cli/Dockerfile",
]
SUPPORTED_PLATFORMS = ("linux/amd64", "linux/arm64")
FROM_RE = re.compile(
    r"^FROM\s+(?P<name>[^\s:@]+)(?::(?P<tag>[^\s@]+))?(?:@(?P<digest>sha256:[a-f0-9]{64}))?"
    r"(?P<rest>\s+AS\s+\S+)?\s*(?:#\s*(?P<comment>.*))?$"
)
COMMENT_RE = re.compile(
    r"^(?P<tag>[^\s,;]+)\s+index\s+\((?:linux/amd64,\s*linux/arm64|linux/arm64,\s*linux/amd64)\)"
    r"\s+resolved\s+\d{4}-\d{2}-\d{2}$"
)


class PinError(Exception):
    """A Dockerfile pin or registry resolution is unusable."""


def dockerfile_paths() -> list[Path]:
    return [ROOT / name for name in DOCKERFILES]


def parse_from_lines(path: Path) -> list[dict]:
    """Return parsed FROM records with 1-based line numbers and the pin comment.

    Dockerfiles do not support inline comments, so the version comment lives on
    the line immediately above the ``FROM`` instruction.
    """
    records = []
    lines = path.read_text(encoding="utf-8").splitlines()
    for number, line in enumerate(lines, 1):
        stripped = line.strip()
        if not stripped.startswith("FROM "):
            continue
        match = FROM_RE.match(stripped)
        if not match:
            raise PinError(f"{path.relative_to(ROOT)}:{number}: unparsable FROM line: {line}")
        comment = ""
        comment_line = None
        if number >= 2 and lines[number - 2].strip().startswith("#"):
            candidate = lines[number - 2].strip().lstrip("#").strip()
            if COMMENT_RE.match(candidate):
                comment, comment_line = candidate, number - 1
        records.append(
            {
                "path": path,
                "line": number,
                "commentLine": comment_line,
                "name": match.group("name"),
                "tag": match.group("tag"),
                "digest": match.group("digest"),
                "rest": match.group("rest") or "",
                "comment": comment,
                "raw": line,
            }
        )
    if not records:
        raise PinError(f"{path.relative_to(ROOT)}: no FROM instruction found")
    return records


def check_static() -> list[str]:
    """Offline gate: digest-pinned, tagged, version-commented FROM references."""
    problems = []
    for path in dockerfile_paths():
        try:
            records = parse_from_lines(path)
        except PinError as error:
            problems.append(str(error))
            continue
        for record in records:
            where = f"{record['path'].relative_to(ROOT)}:{record['line']}"
            if record["name"] == "scratch":
                continue
            if not record["digest"]:
                problems.append(f"{where}: FROM {record['name']} is not digest-pinned")
            if not record["tag"]:
                problems.append(f"{where}: FROM {record['name']} has no readable tag next to the digest")
            if not COMMENT_RE.match(record["comment"].strip()):
                problems.append(
                    f"{where}: missing version comment "
                    "'<name>:<tag> index (linux/amd64, linux/arm64) resolved <YYYY-MM-DD>'"
                )
    return problems


def buildx() -> str:
    docker = shutil.which("docker")
    if docker is None:
        raise PinError("docker is required to resolve base image digests")
    result = subprocess.run([docker, "buildx", "version"], capture_output=True, text=True)
    if result.returncode != 0:
        raise PinError("docker buildx is required to resolve base image digests")
    return docker


def resolve(reference: str) -> tuple[str, list[str]]:
    """Resolve a tag to its multi-arch index digest without pulling layers."""
    docker = buildx()
    result = subprocess.run(
        [docker, "buildx", "imagetools", "inspect", reference],
        capture_output=True,
        text=True,
        timeout=180,
    )
    if result.returncode != 0:
        message = (result.stderr or result.stdout).strip().splitlines()
        raise PinError(f"cannot resolve {reference}: {message[-1] if message else 'registry error'}")
    digest_match = re.search(r"^Digest:\s+(sha256:[a-f0-9]{64})$", result.stdout, re.MULTILINE)
    if not digest_match:
        raise PinError(f"registry returned no index digest for {reference}")
    platforms = sorted(set(re.findall(r"^\s+Platform:\s+(\S+)$", result.stdout, re.MULTILINE)))
    return digest_match.group(1), platforms


def verify_platforms(reference: str, platforms: list[str]) -> None:
    normalised = {platform.removesuffix("/v8") if platform.startswith("linux/arm64/") else platform
                  for platform in platforms}
    missing = [platform for platform in SUPPORTED_PLATFORMS if platform not in normalised]
    if missing:
        raise PinError(
            f"{reference} does not publish supported platform(s): {', '.join(missing)} "
            f"(found: {', '.join(platforms) or 'none'})"
        )


def render_pin(record: dict, digest: str, date: str) -> tuple[str, str]:
    reference = f"{record['name']}:{record['tag']}@{digest}"
    comment = f"# {record['name']}:{record['tag']} index (linux/amd64, linux/arm64) resolved {date}"
    return comment, f"FROM {reference}{record['rest']}"


def write_pins(today: dt.date) -> list[str]:
    changes = []
    for path in dockerfile_paths():
        records = parse_from_lines(path)
        lines = path.read_text(encoding="utf-8").splitlines()
        # Replace bottom-up so earlier line numbers stay valid when inserting.
        for record in reversed(records):
            if record["name"] == "scratch":
                continue
            if not record["tag"]:
                raise PinError(f"{path.relative_to(ROOT)}:{record['line']}: a readable tag is required")
            reference = f"{record['name']}:{record['tag']}"
            digest, platforms = resolve(reference)
            verify_platforms(reference, platforms)
            comment, updated = render_pin(record, digest, today.isoformat())
            index = record["line"] - 1
            if record["commentLine"] is not None:
                if lines[record["commentLine"] - 1] != comment:
                    changes.append(f"{path.relative_to(ROOT)}:{record['commentLine']}: {comment}")
                    lines[record["commentLine"] - 1] = comment
                if lines[index] != updated:
                    changes.append(f"{path.relative_to(ROOT)}:{record['line']}: {updated}")
                    lines[index] = updated
            else:
                changes.append(f"{path.relative_to(ROOT)}:{record['line']}: {comment} / {updated}")
                lines[index:index] = [comment, updated]
        path.write_text("\n".join(lines) + "\n", encoding="utf-8")
    return changes


def check_remote() -> list[str]:
    problems = []
    for path in dockerfile_paths():
        for record in parse_from_lines(path):
            if record["name"] == "scratch":
                continue
            where = f"{path.relative_to(ROOT)}:{record['line']}"
            if not record["tag"] or not record["digest"]:
                problems.append(f"{where}: cannot compare an unpinned reference")
                continue
            reference = f"{record['name']}:{record['tag']}"
            digest, platforms = resolve(reference)
            verify_platforms(reference, platforms)
            if digest != record["digest"]:
                problems.append(
                    f"{where}: {reference} moved from {record['digest']} to {digest}; "
                    "review the base update, run --write and rerun the affected gates"
                )
    return problems


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    action = parser.add_mutually_exclusive_group()
    action.add_argument("--check", action="store_true", help="offline gate: every FROM is digest-pinned and commented")
    action.add_argument("--resolve", action="store_true", help="print current registry index digests")
    action.add_argument("--check-remote", action="store_true", help="fail when a pinned tag has moved")
    action.add_argument("--write", action="store_true", help="update Dockerfile pins to resolved digests")
    args = parser.parse_args()

    try:
        if args.check:
            problems = check_static()
            if problems:
                for problem in problems:
                    print(f"FAIL: {problem}", file=sys.stderr)
                return 1
            print(f"PASS: {len(dockerfile_paths())} first-party Dockerfiles are digest-pinned with version comments.")
            return 0
        if args.resolve:
            for path in dockerfile_paths():
                for record in parse_from_lines(path):
                    if record["name"] == "scratch":
                        continue
                    reference = f"{record['name']}:{record['tag']}"
                    digest, platforms = resolve(reference)
                    verify_platforms(reference, platforms)
                    print(f"{reference} -> {digest} ({', '.join(platforms)})")
            return 0
        if args.check_remote:
            problems = check_remote()
            if problems:
                for problem in problems:
                    print(f"FAIL: {problem}", file=sys.stderr)
                return 1
            print("PASS: every pinned base tag still resolves to the recorded index digest.")
            return 0
        if args.write:
            changes = write_pins(dt.datetime.now(dt.timezone.utc).date())
            for change in changes:
                print(f"updated {change}")
            print(f"{len(changes)} pin(s) changed; review the diff and rerun affected gates.")
            return 0
        # Reporting mode is static-only and must never claim a registry check.
        problems = check_static()
        for path in dockerfile_paths():
            for record in parse_from_lines(path):
                print(
                    f"{path.relative_to(ROOT)}:{record['line']}: "
                    f"{record['name']}:{record['tag'] or '?'} -> {record['digest'] or 'UNPINNED'}"
                )
        if problems:
            print("\nNOT PINNED:", file=sys.stderr)
            for problem in problems:
                print(f"  {problem}", file=sys.stderr)
            return 1
        print("\nPASS (static): all pins are complete; run --check-remote to compare with the registry.")
        return 0
    except PinError as error:
        print(f"ERROR: {error}", file=sys.stderr)
        return 2


if __name__ == "__main__":
    sys.exit(main())
