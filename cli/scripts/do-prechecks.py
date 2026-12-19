#!/usr/bin/env python3
"""Unfiltered starter quality gate. Required failures never become skips."""
import ast
import json
import os
import re
import shutil
import subprocess
import sys
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
WARNINGS = 0


def docs():
    required = ["README.md", "AGENTS.md", "LICENSE", "design/PRD.md", "design/SPEC.md",
                "design/IMPLEMENTATION.md", "design/ROADMAP.md", "design/ACCEPTANCE.md",
                "design/STATUS.md", "../design/ADR/README.md", "design/START-HERE.md",
                "design/evidence/BOOTSTRAP.md", "contracts/README.md",
                "contracts/api-v1.observed.md", "design/evidence/LEGACY-SCHEMA-1.md",
                "contracts/openapi/README.md", "contracts/openapi/v1/openapi.json",
                "../design/ADR/0029-openapi-client.md",
                "../design/ADR/0030-device-auth-and-credential-store.md",
                "../design/ADR/0031-generated-operation-catalog.md",
                "design/evidence/C3-IMPLEMENTATION.md",
                "design/evidence/C4-AUTH.md",
                "design/evidence/C6-ADMIN.md",
                "docs/administration.md",
                "design/evidence/C6-PERF.json",
                "design/evidence/C5-C7-BLOCKERS.md",
                "design/evidence/COMPLETION-AUDIT.md",
                "design/evidence/OPERATION-COUNT-RECONCILIATION.md",
                "design/evidence/UPSTREAM-DEFECTS.md",
                "design/evidence/CONTRACT-AUDIT-1.6.2.md",
                "design/evidence/CONTRACT-AUDIT-1.6.2.json",
                "design/evidence/OPENAPI-1.6.0-TO-1.6.2.md",
                "design/evidence/OPENAPI-1.6.0-TO-1.6.2.json",
                "design/evidence/CONTRACT-AUDIT-1.0.0.md",
                "design/evidence/CONTRACT-AUDIT-1.0.0.json",
                "design/evidence/OPENAPI-1.6.2-TO-1.0.0.md",
                "design/evidence/OPENAPI-1.6.2-TO-1.0.0.json",
                "design/evidence/C5-LISTENER-STATE.md",
                "design/evidence/C7-RELEASE.md",
                "VERSION",
                "release/README.md",
                "release/metadata.json",
                "design/C6-COVERAGE.md",
                "design/evidence/C3-LIVE.md",
                "design/evidence/S1-06-CLI-PROOF.md",
                "design/evidence/C3-LIVE-REPORT.json"]
    errors = [f"missing {p}" for p in required if not (ROOT / p).is_file()]
    for p in ROOT.rglob("*.md"):
        if any(
            part in {"target", ".git", "dist", ".local", "__pycache__"}
            for part in p.relative_to(ROOT).parts
        ):
            continue
        in_fence = False
        for line in p.read_text(encoding="utf-8").splitlines():
            if line.lstrip().startswith("```"):
                in_fence = not in_fence
                continue
            if in_fence:
                continue
            for link in re.findall(r"(?<!!)\[[^\]]+\]\(([^)]+)\)", line):
                if "://" in link or link.startswith(("#", "mailto:")):
                    continue
                target = link.split("#", 1)[0]
                if target and not (p.parent / target).exists():
                    errors.append(f"{p.relative_to(ROOT)}: missing {target}")
    if errors:
        raise ValueError("; ".join(errors))
    return "required docs and relative links present"


def openapi():
    result = run_command(["python3", "scripts/check-openapi.py"])
    if result.returncode != 0:
        raise ValueError("pinned OpenAPI artifact or drift check failed")
    return "pinned OpenAPI 3.1 contract version/major/sha/operations valid"


def generated():
    result = run_command(["python3", "scripts/generate-openapi-client.py", "--check"])
    if result.returncode != 0:
        raise ValueError("generated native operation catalog is stale")
    document = json.loads(
        (ROOT / "contracts/openapi/v1/openapi.json").read_text(encoding="utf-8")
    )
    operations = sum(
        1
        for item in document["paths"].values()
        for method in item
        if method in {"get", "post", "put", "patch", "delete"}
    )
    return f"generated {operations}-operation catalog matches the pinned contract"


def fixtures():
    examples = ROOT / "docs/examples"
    static = json.loads((examples / "playlist.json").read_text(encoding="utf-8"))
    concert = json.loads((examples / "concert.json").read_text(encoding="utf-8"))
    dynamic = json.loads((examples / "dynamic-playlist.json").read_text(encoding="utf-8"))
    mql = json.loads((examples / "legacy-mql.json").read_text(encoding="utf-8"))
    health = json.loads((ROOT / "contracts/healthz.example.json").read_text(encoding="utf-8"))
    rows = [json.loads(line) for line in (examples / "legacy-state.ndjson").read_text(encoding="utf-8").splitlines() if line.strip()]
    if not (static["schema_version"] == 1 and static["kind"] == "static"
            and static["entries"][0] == static["entries"][-1]
            and static["entries"][0]["title"] == 'This is "SPECIAL"'
            and dynamic["kind"] == "dynamic" and "entries" not in dynamic
            and any("original_artist" in entry for entry in concert["entries"])
            and mql["schemaVersion"] == 2 and mql["forUserId"] is None
            and health == {"status": "ok", "service": "melodee-api", "version": "0.0.0"}
            and all(isinstance(row, dict) and row.get("synthetic") is True for row in rows)):
        raise ValueError("fixture invariant failed")
    return "six synthetic fixtures parsed; repeat/quote/cover/MQL/liveness invariants checked (Python only)"


def python_syntax():
    paths = [path for path in (ROOT / "scripts").rglob("*.py") if "__pycache__" not in path.parts]
    for path in paths:
        ast.parse(path.read_text(encoding="utf-8"), filename=str(path))
    return f"{len(paths)} Python script(s) parse"


def hygiene():
    forbidden = []
    for p in ROOT.rglob("*"):
        relative = p.relative_to(ROOT)
        if any(part in {".git", "target", ".local", "__pycache__"} for part in relative.parts):
            continue
        if p.is_file() and (
            p.name == ".env"
            or p.name == "users.ndjson"
            or p.name.startswith("legacy-user-state")
            or p.suffix.lower() in {".zip", ".db", ".sqlite", ".pem", ".key"}
        ):
            forbidden.append(str(relative))
    if forbidden:
        raise ValueError(f"unexpected local data artifacts: {', '.join(forbidden)}")
    return "no obvious real export, database, private key or live .env artifacts (not a full secret scan)"


def lockfile():
    if not (ROOT / "Cargo.lock").is_file():
        raise ValueError("Cargo.lock missing; generate and review it on the development machine")
    return "Cargo.lock present; locked Cargo steps check consistency"


def version():
    result = run_command(["python3", "scripts/release-version.py", "--check"])
    if result.returncode != 0:
        raise ValueError("CalVer or release metadata validation failed")
    return "CalVer, Cargo package/lock and release metadata agree; API contract declared separately"


def packaging():
    script = ROOT / "scripts/package-release.sh"
    if not (script.is_file() and os.access(script, os.X_OK)):
        raise ValueError(f"required executable {script} is unavailable")
    result = run_command([str(script)])
    if result.returncode != 0:
        raise ValueError("release packaging failed")
    result = run_command([str(script), "--check"])
    if result.returncode != 0:
        raise ValueError("packaged artifact verification failed")
    # The source archive keeps cli/ and shared/melodee-metadata/ as siblings so
    # the reviewed path dependency needs no generated manifest or copied crate.
    # Build from the extracted archive, not from the working tree.
    import tarfile
    import tempfile
    version = (ROOT / "VERSION").read_text(encoding="utf-8").strip()
    archive_path = ROOT / "dist" / f"melodee-cli-{version}-source.tar.gz"
    if not archive_path.is_file():
        raise ValueError("current CLI source archive is missing")
    with tempfile.TemporaryDirectory(prefix="melodee-cli-source-") as temporary:
        with tarfile.open(archive_path, "r:gz") as archive:
            archive.extractall(temporary, filter="data")
        manifests = sorted(Path(temporary).glob("melodee-cli-*/cli/Cargo.toml"))
        if len(manifests) != 1:
            raise ValueError("source archive does not contain the sibling cli and shared layout")
        result = subprocess.run(
            ["cargo", "check", "--locked", "--quiet"],
            cwd=manifests[0].parent,
            capture_output=True,
            text=True,
            timeout=1200,
            check=False,
        )
        if result.returncode != 0:
            raise ValueError("extracted CLI source archive does not build")
    return "deterministic Linux x86_64 binary/source archives built, checksum-verified and source archive compiled"


def run_command(argv, timeout=600, quiet=False, extra_env=None):
    if shutil.which(argv[0]) is None:
        raise ValueError(f"required executable {argv[0]} is unavailable")
    env = None
    if extra_env:
        import os
        env = os.environ.copy()
        env.update(extra_env)
    result = subprocess.run(
        argv, cwd=ROOT, timeout=timeout, check=False, capture_output=True, text=True, env=env
    )
    if not quiet:
        sys.stdout.write(result.stdout)
        sys.stderr.write(result.stderr)
    return result


def command(argv, timeout=600, quiet=False, count_warnings=True):
    """Run one command. Compiler/clippy warnings are failures, not noise."""
    global WARNINGS
    result = run_command(argv, timeout=timeout, quiet=quiet)
    output = result.stdout + "\n" + result.stderr
    if count_warnings:
        warnings = sum(1 for line in output.splitlines() if line.startswith("warning:"))
        WARNINGS += warnings
    else:
        warnings = 0
    if result.returncode != 0:
        raise ValueError(f"exit {result.returncode}: {' '.join(argv)}")
    if warnings:
        raise ValueError(f"{warnings} compiler warning(s): {' '.join(argv)}")
    return f"exit 0, {warnings} warning(s)"


def toolchain():
    rustc = command(["rustc", "--version"], count_warnings=False)
    cargo = command(["cargo", "--version"], count_warnings=False)
    return f"{rustc}; {cargo}"


def metadata():
    command(
        ["cargo", "metadata", "--locked", "--format-version", "1"],
        quiet=True,
        count_warnings=False,
    )
    return "locked metadata resolves"


def deny():
    result = run_command(["cargo", "deny", "--all-features", "check", "licenses", "bans", "sources"])
    if result.returncode != 0:
        raise ValueError("dependency licence/ban/source policy failed")
    policy = sum(
        1
        for line in (result.stdout + "\n" + result.stderr).splitlines()
        if line.startswith("warning[")
    )
    return f"exit 0, {policy} recorded policy warning(s)"


TRANSIENT_ADVISORY_HINTS = re.compile(
    r"(failed to (?:fetch|download|update|clone)|could not resolve host|"
    r"network is unreachable|unable to connect|connection (?:refused|reset)|"
    r"temporary failure in name resolution|dns error|timed out|tls)",
    re.IGNORECASE,
)
CONFIRMED_ADVISORY_HINTS = re.compile(
    r"(error\[vulnerability\]|error\[yanked\]|detected (?:a )?yanked|RUSTSEC-\d{4}-\d{4})",
    re.IGNORECASE,
)


def advisories():
    for attempt in range(1, 4):
        result = run_command(
            ["cargo", "deny", "--all-features", "check", "advisories"], timeout=900
        )
        output = result.stdout + "\n" + result.stderr
        if result.returncode == 0:
            suffix = f" after {attempt} attempt(s)" if attempt > 1 else ""
            return f"no known advisories for resolved crates{suffix}"
        if "advisory database lock" in output or "read-only path" in output:
            raise ValueError(
                "advisory database is not writable here; run the complete gate with a "
                "writable CARGO_HOME (this is not a pass)"
            )
        # A confirmed vulnerability/yanked crate is an immediate failure.
        if CONFIRMED_ADVISORY_HINTS.search(output):
            raise ValueError("a known advisory or yanked crate affects a resolved crate")
        if not TRANSIENT_ADVISORY_HINTS.search(output):
            raise ValueError(
                "the advisory tool failed for a non-network reason; the mandatory security "
                "verdict cannot be given"
            )
        if attempt < 3:
            time.sleep(2 ** (attempt - 1))
    raise ValueError(
        "cannot reach the RustSec database after 3 attempts; the mandatory security "
        "verdict has no current advisory coverage"
    )


def shared_metadata():
    """Run the shared crate's own locked tests and hygiene checks."""
    manifest = "../shared/melodee-metadata/Cargo.toml"
    command(["cargo", "fmt", "--manifest-path", manifest, "--", "--check"])
    command(["cargo", "clippy", "--manifest-path", manifest, "--locked", "--all-targets", "--", "-D", "warnings"])
    command(["cargo", "test", "--manifest-path", manifest, "--locked"])
    return "fmt, clippy and locked tests passed for melodee-metadata"


def main():
    if len(sys.argv) != 1:
        print("Only the complete, unfiltered gate is supported.", file=sys.stderr)
        return 2
    start = time.monotonic()
    checks = [
        ("docs", docs),
        ("openapi", openapi),
        ("generated", generated),
        ("fixtures", fixtures),
        ("python-syntax", python_syntax),
        ("hygiene", hygiene),
        ("lockfile", lockfile),
        ("version", version),
        ("metadata", metadata),
        ("toolchain", toolchain),
        ("fmt", lambda: command(["cargo", "fmt", "--all", "--", "--check"])),
        ("clippy", lambda: command(["cargo", "clippy", "--locked", "--all-targets", "--", "-D", "warnings"])),
        ("build", lambda: command(["cargo", "build", "--locked"])),
        ("shared-metadata", shared_metadata),
        ("test", lambda: command(["cargo", "test", "--locked"])),
        ("packaging", packaging),
        ("deny", deny),
        ("advisories", advisories),
    ]
    passed = failed = 0
    for name, check in checks:
        print(f"RUN  {name}", flush=True)
        try:
            detail = check()
            passed += 1
            print(f"PASS {name}: {detail}", flush=True)
        except Exception as exc:  # every failure is recorded; no bypass
            failed += 1
            print(f"FAIL {name}: {exc}", flush=True)
    print(
        f"{len(checks)} checks: {passed} passed, {failed} failed, 0 skipped, "
        f"{WARNINGS} compiler warning(s); {time.monotonic()-start:.2f}s"
    )
    print("RESULT: PASS" if failed == 0 else "RESULT: FAIL")
    return int(failed != 0)


if __name__ == "__main__":
    sys.exit(main())
