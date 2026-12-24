#!/usr/bin/env python3
"""Pre-commit quality gate for the Melodee administration UI.

Run this before a commit. It executes the repository's quality, security,
contract, test and build checks against the working tree and prints one verdict.
It is intentionally stricter than a single `npm run gate`: it also guards the
design inputs, test inventory, generated evidence, source-level security rules,
repository hygiene and dependency audit that a fast local loop tends to miss.

    python3 scripts/do-prechecks.py              # the pre-commit gate
    python3 scripts/do-prechecks.py --fast       # quick iteration only (not the gate)
    python3 scripts/do-prechecks.py --list       # what is checked
    python3 scripts/do-prechecks.py --json       # machine-readable verdict

Optional qualification suites are opt-in because they need disposable external
services or a running development server:

    python3 scripts/do-prechecks.py --with-integration
    python3 scripts/do-prechecks.py --with-scale
    python3 scripts/do-prechecks.py --with-visual

Guarantees and limits:

* Checks never edit tracked files. Formatting runs with `--check`, generated
  artifacts are compared without writing, and build/test output goes to ignored
  directories. The script itself writes nothing unless `--report` is given.
* A missing required tool is a failure unless `--allow-missing-tools` is used.
  An offline npm advisory lookup is a failure unless `--allow-offline` is used.
  Any deliberately reduced run is explicit in the verdict and JSON payload.
* The gate proves build, tests, dependency policy, contract drift, generated
  evidence freshness and repository hygiene. It does not prove real-media,
  NAS, provider, production-security or production-scale behaviour; those need
  the disposable integration/qualification evidence and owner authorization.

Exit codes: 0 every executed check passed (gaps are printed), 1 a check failed,
2 the gate itself could not run (bad invocation or missing repository layout).
"""

from __future__ import annotations

import argparse
import contextlib
import hashlib
import json
import os
import re
import shlex
import shutil
import subprocess
import sys
import threading
import time
from collections.abc import Callable
from dataclasses import dataclass, field
from enum import Enum
from pathlib import Path

SCRIPT_PATH = Path(__file__).resolve()
REPO_ROOT = SCRIPT_PATH.parent.parent
DEFAULT_TIMEOUT_SECONDS = 900
LONG_TIMEOUT_SECONDS = 1800
POLL_INTERVAL_SECONDS = 0.05
REDRAW_SECONDS = 0.1
HEARTBEAT_SECONDS = 15.0
CLEAR_LINE = "\r\033[K"

SKIP_DIR_NAMES = {
    ".git",
    "node_modules",
    "dist",
    "coverage",
    "playwright-report",
    "test-results",
    "__pycache__",
    ".venv",
    "venv",
    ".pytest_cache",
    ".mypy_cache",
    ".ruff_cache",
}
BINARY_EVIDENCE_DIRS = {"design/design-kit", "design/evidence/screenshots"}

# Generated evidence that is deliberately checked into the repository: generated
# content must be current, but it is ignored by the formatter so `--check` can
# compare the generator's exact bytes.
GENERATED_ARTIFACTS = (
    "src/api/validators.generated.ts",
    "design/evidence/implementation/operation-contracts.json",
    "design/evidence/implementation/route-operation-capability.md",
)

REQUIRED_DESIGN_INPUTS = (
    "design/design-kit/README.md",
    "design/design-kit/design/ACCEPTANCE.md",
    "design/design-kit/design/DESIGN-SYSTEM.md",
    "design/design-kit/design/IMPLEMENTATION.md",
    "design/design-kit/design/SCREEN-SPEC.md",
    "design/design-kit/design/screen-inventory.json",
    "design/design-kit/contracts/CONTRACT-BASELINE.md",
    "design/design-kit/styles/tokens.css",
    "design/design-kit/styles/tokens.json",
    "design/design-kit/styles/operations.css",
    "design/design-kit/brand/melodee-circular-badge-2048.webp",
    "contracts/openapi/v1/openapi.json",
    "contracts/openapi/PROVENANCE.json",
    "contracts/supplemental-responses.json",
)

REQUIRED_TESTS = (
    "src/api/validate.test.ts",
    "src/shared/continuation-contract.test.ts",
    "src/shared/session-protocol.test.ts",
    "src/app/navigation.test.ts",
    "src/design-system/components.test.tsx",
    "src/shared/format.test.ts",
    "src/shared/return-to.test.ts",
    "src/shared/status.test.ts",
    "tests/fixtures/data.mjs",
    "tests/fixtures/mock-api.mjs",
    "tests/e2e/support.ts",
    "tests/e2e/admin.spec.ts",
    "tests/integration/run.sh",
    "tests/integration/seed.sql",
    "tests/integration/admin-real-stack.spec.ts",
    "tests/integration/scale.spec.ts",
    "tests/visual/routes.mjs",
    "tests/visual/sweep.mjs",
    "tests/visual/audit-responsive.mjs",
    "tests/visual/axe-all.mjs",
    "tests/visual/overflow-all.mjs",
    "tests/visual/capture.mjs",
)

# Source-level invariants. Generated OpenAPI types are excluded because they are
# inspected as generated data, not application source.
SOURCE_SCAN_SUFFIXES = (".ts", ".tsx", ".css")
ALLOWED_STORAGE_FILES = {
    "src/app/AppearanceProvider.tsx",
    # The shared session protocol writes only non-secret coordination markers
    # (timestamps, a rotation deadline and an invalidation reason). It never
    # writes a cookie, bearer token or refresh secret.
    "src/shared/session-protocol.ts",
    # The account-provisioning draft is session-scoped and stores only the
    # display name, capability grants and invitation lifetime so a recent-auth
    # step-up does not discard the operator's form. It never stores a token,
    # credential or enrollment secret.
    "src/shared/invite-draft.ts",
    "src/shared/artwork-search.ts",
    "src/features/catalog/SearchOnMenu.tsx",
    # Test-only verification of the non-secret draft validation and cleanup.
    "src/shared/invite-draft.test.ts",
    "src/features/catalog/SearchOnMenu.test.tsx",
    "src/features/session/SessionProvider.test.tsx",
    "src/test/setup.ts",
}
ALLOWED_FETCH_FILES = {"src/api/transport.ts"}
ALLOWED_COLOR_FILES = {
    "src/app/theme.ts",
    "src/styles/tokens.css",
    "src/styles/operations.css",
}
# This page documents the provider API surface in a visible key/value row; it is
# not transport code. Keep the direct-path warning useful everywhere else.
ALLOWED_API_PATH_DOC_FILES = {"src/features/integrations/ProviderCircuitsPage.tsx"}
FORBIDDEN_SOURCE_PATTERNS = {
    "dangerouslySetInnerHTML": re.compile(r"dangerouslySetInnerHTML"),
    "innerHTML assignment": re.compile(r"\binnerHTML\s*="),
    "eval()": re.compile(r"\beval\s*\("),
    "new Function()": re.compile(r"\bnew\s+Function\s*\("),
    "document.write": re.compile(r"\bdocument\.write\s*\("),
}
HEX_COLOR = re.compile(r"#[0-9a-fA-F]{3,8}")
LOCAL_STORAGE = re.compile(r"\b(?:localStorage|sessionStorage)\b")
FETCH_CALL = re.compile(r"\bfetch\s*\(")
TODO_MARKER = re.compile(r"\b(?:TODO|FIXME)\b")

ANSI_ESCAPE = re.compile(r"\x1b\[[0-9;]*[A-Za-z]|\x1b\([A-Za-z]")


def strip_ansi(text: str) -> str:
    return ANSI_ESCAPE.sub("", text)


def tail(text: str, lines: int = 40) -> str:
    clean = strip_ansi(text).rstrip().splitlines()
    return "\n".join(clean[-lines:])


class Status(str, Enum):
    PASS = "PASS"
    FAIL = "FAIL"
    SKIP = "SKIP"
    WARN = "WARN"


@dataclass
class Result:
    name: str
    title: str
    status: Status
    detail: str = ""
    command: str = ""
    output: str = ""
    seconds: float = 0.0


@dataclass
class Context:
    fast: bool = False
    ci: bool = False
    allow_offline: bool = False
    allow_missing_tools: bool = False
    skip_e2e: bool = False
    with_integration: bool = False
    with_scale: bool = False
    with_visual: bool = False
    color: bool = False
    verbose: bool = False
    node_version: str = ""
    npm_version: str = ""
    python_version: str = ""
    on_progress: Callable[[float], None] | None = None
    on_line: Callable[[str], None] | None = None

    def run(
        self,
        args: list[str],
        *,
        timeout: int = DEFAULT_TIMEOUT_SECONDS,
        extra_env: dict[str, str] | None = None,
    ) -> tuple[int | None, str]:
        return run(
            args,
            timeout=timeout,
            extra_env=extra_env,
            on_progress=self.on_progress,
            on_line=self.on_line,
        )


COLORS = {
    Status.PASS: "\033[32m",
    Status.FAIL: "\033[31m",
    Status.SKIP: "\033[33m",
    Status.WARN: "\033[35m",
}
BOLD = "\033[1m"
DIM = "\033[2m"
RESET = "\033[0m"


def paint(text: str, code: str, enabled: bool) -> str:
    return f"{code}{text}{RESET}" if enabled else text


def run(
    args: list[str],
    *,
    timeout: int = DEFAULT_TIMEOUT_SECONDS,
    extra_env: dict[str, str] | None = None,
    on_progress: Callable[[float], None] | None = None,
    on_line: Callable[[str], None] | None = None,
) -> tuple[int | None, str]:
    """Run a command at the repository root, capturing its combined output."""
    env = os.environ.copy()
    env.setdefault("NO_COLOR", "1")
    env.setdefault("CLICOLOR", "0")
    env.setdefault("FORCE_COLOR", "0")
    env.setdefault("PLAYWRIGHT_HTML_OPEN", "never")
    if extra_env:
        env.update(extra_env)

    try:
        process = subprocess.Popen(
            args,
            cwd=REPO_ROOT,
            env=env,
            stdout=subprocess.PIPE,
            stderr=subprocess.STDOUT,
            text=True,
            errors="replace",
            bufsize=1,
        )
    except FileNotFoundError:
        return None, f"command not found: {args[0]}"
    except OSError as error:  # pragma: no cover - defensive
        return None, f"cannot execute {args[0]}: {error}"

    chunks: list[str] = []

    def pump() -> None:
        assert process.stdout is not None
        try:
            for line in process.stdout:
                chunks.append(line)
                if on_line is not None:
                    on_line(line)
        finally:
            process.stdout.close()

    reader = threading.Thread(target=pump, name="do-prechecks-reader", daemon=True)
    reader.start()

    started = time.monotonic()
    timed_out = False
    while True:
        try:
            returncode = process.wait(timeout=POLL_INTERVAL_SECONDS)
            break
        except subprocess.TimeoutExpired:
            elapsed = time.monotonic() - started
            if on_progress is not None:
                on_progress(elapsed)
            if elapsed > timeout:
                timed_out = True
                process.kill()
                process.wait()
                returncode = None
                break

    reader.join(timeout=5)
    if timed_out:
        return None, f"timed out after {timeout}s: {shlex.join(args)}"
    return returncode, strip_ansi("".join(chunks))


class Reporter:
    """Stream progress while checks run, then print a final verdict."""

    def __init__(
        self,
        out,
        *,
        interactive: bool,
        color: bool,
        verbose: bool,
        total: int,
        width: int,
    ) -> None:
        self.out = out
        self.interactive = interactive
        self.color = color
        self.verbose = verbose
        self.total = total
        self.width = width
        self.index = 0
        self.current = ""
        self.started = time.monotonic()
        self.last_redraw = 0.0
        self.last_heartbeat = 0.0

    def header(self, header: dict[str, str], fast: bool) -> None:
        print(paint("Melodee admin UI pre-commit quality gate", BOLD, self.color), file=self.out)
        for key, value in header.items():
            print(f"  {key}: {value}", file=self.out)
        mode = "fast subset (not the gate)" if fast else "full pre-commit gate"
        print(f"  mode: {mode}", file=self.out)
        print(file=self.out)

    def start(self, name: str, title: str) -> None:
        self.index += 1
        self.current = name
        self.started = time.monotonic()
        self.last_redraw = 0.0
        self.last_heartbeat = self.started
        if not self.interactive:
            print(f"RUN   {name:<{self.width}} {title}", file=self.out, flush=True)

    def progress(self, elapsed: float) -> None:
        if not self.interactive:
            now = time.monotonic()
            if now - self.last_heartbeat >= HEARTBEAT_SECONDS:
                print(f"      … {self.current} still running ({elapsed:.0f}s)", file=self.out, flush=True)
                self.last_heartbeat = now
            return
        now = time.monotonic()
        if now - self.last_redraw < REDRAW_SECONDS:
            return
        self.last_redraw = now
        print(
            f"{CLEAR_LINE}[{self.index}/{self.total}] {self.current:<{self.width}} "
            f"{elapsed:6.1f}s",
            end="",
            file=self.out,
            flush=True,
        )

    def line(self, line: str) -> None:
        if self.verbose:
            if self.interactive:
                print(CLEAR_LINE, end="", file=self.out)
            print(f"      {line.rstrip()}", file=self.out, flush=True)

    def finish(self, result: Result) -> None:
        if self.interactive:
            print(CLEAR_LINE, end="", file=self.out)
        marker = {
            Status.PASS: paint("PASS", COLORS[Status.PASS], self.color),
            Status.FAIL: paint("FAIL", COLORS[Status.FAIL], self.color),
            Status.SKIP: paint("SKIP", COLORS[Status.SKIP], self.color),
            Status.WARN: paint("WARN", COLORS[Status.WARN], self.color),
        }[result.status]
        print(
            f"{marker:<18} {result.name:<{self.width}} {result.seconds:6.1f}s  {result.detail}",
            file=self.out,
            flush=True,
        )
        if result.status == Status.FAIL and result.output:
            for line in tail(result.output).splitlines():
                print(f"      {line}", file=self.out)
            if result.command:
                print(f"      reproduce: {result.command}", file=self.out)


def result_from(
    name: str,
    title: str,
    code: int | None,
    output: str,
    command: str = "",
    *,
    allow_missing: bool = False,
    pass_detail: str = "",
) -> Result:
    if code is None:
        status = Status.SKIP if allow_missing else Status.FAIL
        return Result(name, title, status, output.splitlines()[0] if output else "could not run", command, output)
    if code == 0:
        return Result(name, title, Status.PASS, pass_detail, command, output)
    return Result(name, title, Status.FAIL, f"exit {code}", command, output)


def cmd_text(args: list[str]) -> str:
    return " ".join(shlex.quote(part) for part in args)


def first_line(text: str) -> str:
    for line in text.splitlines():
        if line.strip():
            return line.strip()
    return ""


def last_passed(text: str) -> str:
    matches = re.findall(r"\b(\d+)\s+passed\b", text)
    return f"{matches[-1]} passed" if matches else ""


def npm_script(ctx: Context, name: str, title: str, script: str, timeout: int = DEFAULT_TIMEOUT_SECONDS) -> Result:
    args = ["npm", "run", script]
    code, output = ctx.run(args, timeout=timeout)
    return result_from(name, title, code, output, cmd_text(args), pass_detail=last_passed(output))


# --------------------------------------------------------------------------- #
# Cheap repository and tooling checks
# --------------------------------------------------------------------------- #


def parse_version(text: str) -> tuple[int, int, int] | None:
    match = re.search(r"(\d+)\.(\d+)\.(\d+)", text)
    if not match:
        return None
    return tuple(int(part) for part in match.groups())


def check_toolchain(ctx: Context) -> Result:
    code, out = ctx.run(["node", "--version"])
    if code != 0:
        return Result("toolchain", "Node/npm/Python versions", Status.FAIL,
                      "node is required; install the version in package.json engines", "node --version")
    ctx.node_version = first_line(out)
    node = parse_version(ctx.node_version)
    code_npm, out_npm = ctx.run(["npm", "--version"])
    ctx.npm_version = first_line(out_npm) if code_npm == 0 else "missing"
    npm = parse_version(ctx.npm_version)
    ctx.python_version = sys.version.split()[0]

    try:
        package = json.loads((REPO_ROOT / "package.json").read_text(encoding="utf-8"))
        engines = package.get("engines", {})
    except (OSError, json.JSONDecodeError) as error:
        return Result("toolchain", "Node/npm/Python versions", Status.FAIL,
                      f"cannot read package.json: {error}")

    def engine_ok(actual: tuple[int, int, int] | None, spec: str) -> bool:
        match = re.fullmatch(r">=\s*(\d+\.\d+\.\d+)\s*<\s*(\d+)", spec.strip())
        if actual is None or not match:
            return False
        minimum = tuple(int(part) for part in match.group(1).split("."))
        return actual >= minimum and actual[0] < int(match.group(2))

    node_spec = engines.get("node", "")
    npm_spec = engines.get("npm", "")
    if not engine_ok(node, node_spec):
        return Result("toolchain", "Node/npm/Python versions", Status.FAIL,
                      f"Node {ctx.node_version} does not satisfy {node_spec}")
    if not engine_ok(npm, npm_spec):
        return Result("toolchain", "Node/npm/Python versions", Status.FAIL,
                      f"npm {ctx.npm_version} does not satisfy {npm_spec}")
    if sys.version_info < (3, 11):
        return Result("toolchain", "Node/npm/Python versions", Status.FAIL,
                      f"Python {ctx.python_version} is too old; this gate needs 3.11+")
    return Result("toolchain", "Node/npm/Python versions", Status.PASS,
                  f"Node {ctx.node_version} · npm {ctx.npm_version} · Python {ctx.python_version}")


def check_git_hygiene(ctx: Context) -> Result:
    name, title = "git-hygiene", "tracked generated files and design-kit state"
    code, out = ctx.run(["git", "rev-parse", "--is-inside-work-tree"])
    if code != 0:
        return Result(name, title, Status.SKIP, "not a git repository; filesystem checks still apply")
    code, status = ctx.run(["git", "status", "--porcelain"])
    dirty = len([line for line in status.splitlines() if line.strip()]) if code == 0 else 0
    code, tracked = ctx.run(["git", "ls-files", "-z"])
    if code != 0:
        return Result(name, title, Status.SKIP, "git metadata unavailable", "git ls-files")
    paths = [part for part in tracked.split("\0") if part]
    forbidden = (
        re.compile(r"(^|/)node_modules/"),
        re.compile(r"(^|/)dist/"),
        re.compile(r"(^|/)test-results/"),
        re.compile(r"(^|/)playwright-report/"),
        re.compile(r"(^|/)__pycache__/"),
        re.compile(r"(^|/)\.env$"),
    )
    bad = [path for path in paths if any(pattern.search(path) for pattern in forbidden)]
    if bad:
        return Result(name, title, Status.FAIL,
                      f"generated/secret files are tracked: {', '.join(bad[:8])}",
                      "git ls-files")
    design_status = [line for line in status.splitlines() if "design/design-kit" in line]
    note = f"{len(paths)} tracked files · working tree dirty (+{dirty})"
    if design_status:
        note += f" · design kit has {len(design_status)} modified path(s); review intentionally"
    return Result(name, title, Status.PASS, note)


def check_lockfile(ctx: Context) -> Result:
    name, title = "lockfile", "package-lock is present and matches package.json"
    lock_path = REPO_ROOT / "package-lock.json"
    package_path = REPO_ROOT / "package.json"
    if not lock_path.exists():
        return Result(name, title, Status.FAIL, "package-lock.json is missing; run `npm install` and commit it")
    try:
        package = json.loads(package_path.read_text(encoding="utf-8"))
        lock = json.loads(lock_path.read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError) as error:
        return Result(name, title, Status.FAIL, f"cannot parse package metadata: {error}")
    if lock.get("lockfileVersion", 0) < 3:
        return Result(name, title, Status.FAIL, f"unsupported lockfileVersion {lock.get('lockfileVersion')}")
    root = lock.get("packages", {}).get("", {})
    if root.get("name") != package.get("name") or root.get("version") != package.get("version"):
        return Result(name, title, Status.FAIL, "lock root name/version differs from package.json")
    return Result(name, title, Status.PASS,
                  f"lockfile v{lock.get('lockfileVersion')} · {len(lock.get('packages', {}))} entries")


def check_deps(ctx: Context) -> Result:
    args = ["node", "scripts/check-deps.mjs"]
    code, output = ctx.run(args)
    return result_from("deps", "dependencies and lockfile hygiene", code, output, cmd_text(args),
                       pass_detail=first_line(output))


def check_version(ctx: Context) -> Result:
    args = ["node", "scripts/check-version.mjs"]
    code, output = ctx.run(args)
    return result_from("version", "VERSION/release/provenance consistency", code, output, cmd_text(args),
                       pass_detail=first_line(output))


def check_contract(ctx: Context) -> Result:
    args = ["node", "scripts/check-contract.mjs"]
    code, output = ctx.run(args)
    return result_from("contract", "pinned OpenAPI artifact and generated types", code, output, cmd_text(args),
                       pass_detail=first_line(output))


def check_cross_app(ctx: Context) -> Result:
    args = ["node", "scripts/check-cross-app.mjs"]
    code, output = ctx.run(args)
    return result_from(
        "cross-app",
        "Admin/Auth shared continuation and session contracts are identical",
        code,
        output,
        cmd_text(args),
        pass_detail=first_line(output),
    )


def check_validators(ctx: Context) -> Result:
    args = ["node", "scripts/generate-response-validators.mjs", "--check"]
    code, output = ctx.run(args)
    return result_from("validators", "generated response validators are current", code, output, cmd_text(args),
                       pass_detail=first_line(output))


def check_matrix(ctx: Context) -> Result:
    args = ["node", "scripts/generate-contract-matrix.mjs", "--check"]
    code, output = ctx.run(args)
    return result_from("matrix", "generated route/operation evidence is current", code, output, cmd_text(args),
                       pass_detail=first_line(output))


def check_secrets(ctx: Context) -> Result:
    args = ["node", "scripts/check-secrets.mjs"]
    code, output = ctx.run(args)
    return result_from("secrets", "credential and private-key scan", code, output, cmd_text(args),
                       pass_detail=first_line(output))


def check_licenses(ctx: Context) -> Result:
    args = ["node", "scripts/check-licenses.mjs"]
    code, output = ctx.run(args)
    return result_from("licenses", "runtime dependency licence allowlist", code, output, cmd_text(args),
                       pass_detail=first_line(output))


def check_design_inputs(_ctx: Context) -> Result:
    name, title = "design-inputs", "approved design and contract inputs are retained"
    missing = [path for path in REQUIRED_DESIGN_INPUTS if not (REPO_ROOT / path).is_file()]
    if missing:
        return Result(name, title, Status.FAIL, f"missing: {', '.join(missing)}")
    return Result(name, title, Status.PASS, f"{len(REQUIRED_DESIGN_INPUTS)} required inputs present")


def check_test_inventory(_ctx: Context) -> Result:
    name, title = "test-inventory", "required test suites and fixtures are present"
    missing = [path for path in REQUIRED_TESTS if not (REPO_ROOT / path).is_file()]
    if missing:
        return Result(name, title, Status.FAIL, f"missing: {', '.join(missing)}")
    return Result(name, title, Status.PASS, f"{len(REQUIRED_TESTS)} required test/fixture files present")


def check_docs(_ctx: Context) -> Result:
    name, title = "docs", "relative documentation links resolve"
    roots = [
        REPO_ROOT / "README.md",
        *(REPO_ROOT / "docs").glob("*.md"),
        *(REPO_ROOT / "design/evidence").rglob("*.md"),
        REPO_ROOT / "tests/integration/README.md",
    ]
    link_pattern = re.compile(r"\[[^\]]*\]\(([^)]+)\)")
    missing: list[str] = []
    files = 0
    links = 0
    for path in roots:
        if not path.is_file():
            continue
        files += 1
        text = path.read_text(encoding="utf-8")
        for match in link_pattern.finditer(text):
            target = match.group(1).strip()
            if target.startswith(("http://", "https://", "#", "mailto:")):
                continue
            target = target.split("#", 1)[0]
            if not target:
                continue
            links += 1
            resolved = (path.parent / target).resolve()
            if not resolved.exists():
                missing.append(f"{path.relative_to(REPO_ROOT)} -> {target}")
    if missing:
        return Result(name, title, Status.FAIL, f"{len(missing)} broken link(s): {missing[:5]}")
    return Result(name, title, Status.PASS, f"{links} links across {files} files")


def check_hygiene(_ctx: Context) -> Result:
    name, title = "hygiene", "no env/credential/binary blobs or unknown source files"
    problems: list[str] = []
    large: list[str] = []
    source_files = 0
    for current, dirs, files in os.walk(REPO_ROOT):
        relative_dir = Path(current).relative_to(REPO_ROOT).as_posix()
        dirs[:] = [
            directory
            for directory in dirs
            if directory not in SKIP_DIR_NAMES
            and f"{relative_dir}/{directory}" not in BINARY_EVIDENCE_DIRS
        ]
        for filename in files:
            path = Path(current) / filename
            relative = path.relative_to(REPO_ROOT).as_posix()
            if filename == ".env" or (filename.startswith(".env.") and filename != ".env.example"):
                problems.append(f"environment file: {relative}")
            if filename in {".DS_Store", "Thumbs.db"} or filename.endswith((".pyc", ".pem", ".key", ".p12", ".pfx")):
                problems.append(f"unexpected file: {relative}")
            if path.is_symlink():
                try:
                    path.resolve().relative_to(REPO_ROOT)
                except ValueError:
                    problems.append(f"symlink escapes repository: {relative}")
            with contextlib.suppress(OSError):
                size = path.stat().st_size
                if size > 5 * 1024 * 1024 and not relative.startswith(("design/design-kit/", "design/evidence/screenshots/")):
                    large.append(f"{relative} ({size // (1024 * 1024)} MiB)")
            if relative.startswith("src/"):
                source_files += 1
                # JSON is accepted only for the shared, byte-compared security
                # rule vectors; it is text data with no executable content.
                if path.suffix not in {".ts", ".tsx", ".css", ".json"}:
                    problems.append(f"unexpected source file type: {relative}")
                try:
                    if b"\0" in path.read_bytes()[:8192]:
                        problems.append(f"binary data under src/: {relative}")
                except OSError:
                    pass
    if large:
        problems.append(f"large files: {', '.join(large[:5])}")
    if problems:
        return Result(name, title, Status.FAIL, "; ".join(problems[:8]))
    return Result(name, title, Status.PASS, f"{source_files} source files scanned; no hygiene findings")


def check_source_rules(_ctx: Context) -> Result:
    name, title = "source-rules", "no unsafe HTML/storage/fetch/colour bypasses"
    problems: list[str] = []
    warnings: list[str] = []
    scanned = 0
    for path in sorted((REPO_ROOT / "src").rglob("*")):
        if not path.is_file() or path.suffix not in SOURCE_SCAN_SUFFIXES:
            continue
        relative = path.relative_to(REPO_ROOT).as_posix()
        if relative == "src/api/schema.d.ts":
            continue
        scanned += 1
        text = path.read_text(encoding="utf-8")
        for label, pattern in FORBIDDEN_SOURCE_PATTERNS.items():
            for match in pattern.finditer(text):
                line = text.count("\n", 0, match.start()) + 1
                problems.append(f"{relative}:{line} uses {label}")
        if LOCAL_STORAGE.search(text) and relative not in ALLOWED_STORAGE_FILES:
            problems.append(f"{relative} uses browser storage outside {sorted(ALLOWED_STORAGE_FILES)}")
        if FETCH_CALL.search(text) and relative not in ALLOWED_FETCH_FILES:
            problems.append(f"{relative} calls fetch outside {sorted(ALLOWED_FETCH_FILES)}")
        if HEX_COLOR.search(text) and relative not in ALLOWED_COLOR_FILES:
            problems.append(f"{relative} hardcodes a colour outside the token/theme files")
        if relative.startswith("src/") and re.search(r"design/design-kit|design/evidence/screenshots|screenshots/", text):
            problems.append(f"{relative} references design/preview evidence")
        for match in TODO_MARKER.finditer(text):
            line = text.count("\n", 0, match.start()) + 1
            warnings.append(f"{relative}:{line}")
        if (
            re.search(r'["\'`]/api/v1/', text)
            and not relative.startswith("src/api/")
            and relative not in ALLOWED_API_PATH_DOC_FILES
        ):
            warnings.append(f"{relative}: direct /api/v1 literal (verify it is documentation, not transport)")
    if problems:
        return Result(name, title, Status.FAIL, "; ".join(problems[:8]))
    detail = f"{scanned} source files scanned"
    if warnings:
        detail += f" · warnings: {', '.join(warnings[:5])}"
    return Result(name, title, Status.PASS, detail)


def check_brand(_ctx: Context) -> Result:
    name, title = "brand", "served brand asset is byte-identical to the design original"
    served = REPO_ROOT / "public/brand/melodee-circular-badge.webp"
    original = REPO_ROOT / "design/design-kit/brand/melodee-circular-badge-2048.webp"
    if not served.is_file() or not original.is_file():
        return Result(name, title, Status.FAIL, "served or original brand asset is missing")
    served_hash = hashlib.sha256(served.read_bytes()).hexdigest()
    original_hash = hashlib.sha256(original.read_bytes()).hexdigest()
    if served_hash != original_hash:
        return Result(name, title, Status.FAIL,
                      f"hash mismatch: served {served_hash[:12]}… vs design {original_hash[:12]}…")
    return Result(name, title, Status.PASS, f"sha256 {served_hash[:12]}…")


def check_python_syntax(_ctx: Context) -> Result:
    name, title = "python-syntax", "Python scripts compile and are syntactically valid"
    failures: list[str] = []
    files = sorted((REPO_ROOT / "scripts").glob("*.py"))
    for path in files:
        try:
            compile(path.read_text(encoding="utf-8"), str(path), "exec")
        except SyntaxError as error:
            failures.append(f"{path.name}:{error.lineno}: {error.msg}")
    if failures:
        return Result(name, title, Status.FAIL, "; ".join(failures))
    return Result(name, title, Status.PASS, f"{len(files)} Python script(s) compile")


# --------------------------------------------------------------------------- #
# Build, test and audit checks
# --------------------------------------------------------------------------- #


def check_format(ctx: Context) -> Result:
    return npm_script(ctx, "format", "Prettier check", "format:check")


def check_lint(ctx: Context) -> Result:
    args = ["npm", "run", "lint"]
    code, output = ctx.run(args)
    if code != 0:
        return result_from("lint", "ESLint (no errors allowed)", code, output, cmd_text(args))
    warnings = re.search(r"✖\s+\d+\s+problems?\s+\((\d+) errors?, (\d+) warnings?\)", output)
    detail = f"{warnings.group(1)} errors, {warnings.group(2)} warnings" if warnings else "clean"
    return Result("lint", "ESLint (no errors allowed)", Status.PASS, detail, cmd_text(args), output)


def check_typecheck(ctx: Context) -> Result:
    return npm_script(ctx, "typecheck", "strict TypeScript", "typecheck")


def check_unit(ctx: Context) -> Result:
    args = ["npm", "test"]
    code, output = ctx.run(args)
    return result_from("unit", "unit/component tests", code, output, cmd_text(args),
                       pass_detail=last_passed(output) or first_line(output))


def check_build(ctx: Context) -> Result:
    args = ["npm", "run", "build"]
    code, output = ctx.run(args, timeout=LONG_TIMEOUT_SECONDS)
    built = re.search(r"built in ([0-9.]+s)", output)
    detail = f"built in {built.group(1)}" if built else (last_passed(output) or "build completed")
    return result_from("build", "production build", code, output, cmd_text(args), pass_detail=detail)


def check_audit(ctx: Context) -> Result:
    name, title = "audit", "runtime dependency advisories (npm audit)"
    args = ["npm", "audit", "--omit=dev", "--audit-level=high", "--json"]
    code, output = ctx.run(args, timeout=180)
    if code is None:
        return Result(name, title, Status.FAIL, output.splitlines()[0] if output else "npm audit could not run",
                      cmd_text(args), output)
    try:
        payload = json.loads(output[output.find("{"): output.rfind("}") + 1])
    except (ValueError, json.JSONDecodeError):
        if re.search(r"ENOTFOUND|ECONNREFUSED|network|registry|EAI_AGAIN", output, re.IGNORECASE):
            status = Status.SKIP if ctx.allow_offline else Status.FAIL
            return Result(name, title, status,
                          "npm registry unavailable; rerun with --allow-offline to record the gap",
                          cmd_text(args), output)
        return Result(name, title, Status.FAIL, f"npm audit exit {code}", cmd_text(args), output)
    vulnerabilities = payload.get("metadata", {}).get("vulnerabilities", {})
    high = int(vulnerabilities.get("high", 0)) + int(vulnerabilities.get("critical", 0))
    if high:
        return Result(name, title, Status.FAIL,
                      f"{high} high/critical runtime advisor{'ies' if high != 1 else 'y'}",
                      cmd_text(args), output)
    if code != 0:
        return Result(name, title, Status.FAIL, f"npm audit exit {code}", cmd_text(args), output)
    return Result(name, title, Status.PASS,
                  f"0 high/critical runtime advisories · {vulnerabilities.get('total', 0)} total")


def chromium_available() -> bool:
    roots = []
    configured = os.environ.get("PLAYWRIGHT_BROWSERS_PATH")
    if configured == "0":
        roots.append(REPO_ROOT / "node_modules/playwright-core/.local-browsers")
    elif configured:
        roots.append(Path(configured).expanduser())
    roots.extend(
        [
            Path.home() / ".cache/ms-playwright",
            Path.home() / "Library/Caches/ms-playwright",
            Path(os.environ.get("LOCALAPPDATA", "")) / "ms-playwright" if os.environ.get("LOCALAPPDATA") else Path("/nonexistent"),
        ]
    )
    for root in roots:
        if not root.is_dir():
            continue
        if any(root.glob("chromium-*")):
            return True
    return False


def check_e2e(ctx: Context) -> Result:
    name, title = "e2e", "Playwright fixture acceptance suite"
    if ctx.skip_e2e:
        return Result(name, title, Status.SKIP,
                      "skipped with --skip-e2e; not a completion-gate run")
    if not chromium_available():
        if ctx.allow_missing_tools:
            return Result(name, title, Status.SKIP,
                          "Chromium is not installed; run `npx playwright install chromium` (allowed gap)")
        return Result(name, title, Status.FAIL,
                      "Chromium is not installed; run `npx playwright install chromium` "
                      "or use --allow-missing-tools to record the gap")
    args = ["npm", "run", "test:e2e"]
    code, output = ctx.run(args, timeout=LONG_TIMEOUT_SECONDS)
    return result_from(name, title, code, output, cmd_text(args),
                       pass_detail=last_passed(output) or first_line(output))


def check_integration(ctx: Context) -> Result:
    name, title = "integration", "disposable real API/PostgreSQL/volume integration"
    api_bin = os.environ.get("MELODEE_API_BIN", "/tmp/melodee-api-pinned-target/debug/melodee-api")
    missing = [tool for tool in ("initdb", "pg_ctl", "psql") if not shutil.which(tool)]
    if not Path(api_bin).is_file():
        missing.append(f"API binary {api_bin}")
    if missing:
        return Result(name, title, Status.FAIL,
                      "missing prerequisites: " + ", ".join(missing) +
                      "; build the pinned API or set MELODEE_API_BIN")
    args = ["bash", "tests/integration/run.sh"]
    code, output = ctx.run(args, timeout=LONG_TIMEOUT_SECONDS,
                           extra_env={"MELODEE_API_BIN": api_bin})
    return result_from(name, title, code, output, cmd_text(args),
                       pass_detail=last_passed(output) or first_line(output))


def check_scale(ctx: Context) -> Result:
    name, title = "scale", "500k synthetic Track bounded-read qualification"
    api_bin = os.environ.get("MELODEE_API_BIN", "/tmp/melodee-api-pinned-target/debug/melodee-api")
    missing = [tool for tool in ("initdb", "pg_ctl", "psql") if not shutil.which(tool)]
    if not Path(api_bin).is_file():
        missing.append(f"API binary {api_bin}")
    if missing:
        return Result(name, title, Status.FAIL,
                      "missing prerequisites: " + ", ".join(missing) +
                      "; build the pinned API or set MELODEE_API_BIN")
    args = ["bash", "tests/integration/run.sh", "--grep", "bounded catalog|global search|seeded count"]
    code, output = ctx.run(args, timeout=LONG_TIMEOUT_SECONDS,
                           extra_env={"MELODEE_API_BIN": api_bin, "MELODEE_SCALE": "1"})
    return result_from(name, title, code, output, cmd_text(args),
                       pass_detail=last_passed(output) or first_line(output))


def check_visual(ctx: Context) -> Result:
    name, title = "visual", "live visual/overflow sweep against a running dev server"
    args = ["npm", "run", "test:visual"]
    code, output = ctx.run(args, timeout=LONG_TIMEOUT_SECONDS)
    if code != 0:
        return result_from(name, title, code, output, cmd_text(args))
    args = ["npm", "run", "test:overflow"]
    code, output = ctx.run(args, timeout=LONG_TIMEOUT_SECONDS)
    return result_from(name, title, code, output, cmd_text(args),
                       pass_detail=first_line(output))


# --------------------------------------------------------------------------- #
# Check plan and selection
# --------------------------------------------------------------------------- #

Step = tuple[str, Callable[[Context], Result]]
CHECK_SEQUENCE: tuple[Step, ...] = (
    ("toolchain", check_toolchain),
    ("git-hygiene", check_git_hygiene),
    ("lockfile", check_lockfile),
    ("deps", check_deps),
    ("version", check_version),
    ("contract", check_contract),
    ("cross-app", check_cross_app),
    ("validators", check_validators),
    ("matrix", check_matrix),
    ("secrets", check_secrets),
    ("licenses", check_licenses),
    ("design-inputs", check_design_inputs),
    ("test-inventory", check_test_inventory),
    ("docs", check_docs),
    ("hygiene", check_hygiene),
    ("source-rules", check_source_rules),
    ("brand", check_brand),
    ("python-syntax", check_python_syntax),
    ("format", check_format),
    ("lint", check_lint),
    ("typecheck", check_typecheck),
    ("unit", check_unit),
    ("build", check_build),
    ("audit", check_audit),
    ("e2e", check_e2e),
)

OPTIONAL_CHECKS: tuple[Step, ...] = (
    ("integration", check_integration),
    ("scale", check_scale),
    ("visual", check_visual),
)

ALL_CHECKS = dict(CHECK_SEQUENCE + OPTIONAL_CHECKS)
CHECK_NAMES = tuple(ALL_CHECKS)
FAST_CHECKS = (
    "toolchain",
    "git-hygiene",
    "lockfile",
    "deps",
    "version",
    "contract",
    "validators",
    "matrix",
    "secrets",
    "licenses",
    "design-inputs",
    "test-inventory",
    "docs",
    "hygiene",
    "source-rules",
    "brand",
    "python-syntax",
    "format",
    "lint",
    "typecheck",
)

CHECK_DESCRIPTIONS = {
    "toolchain": "Node/npm/Python match package.json engines and this gate's needs",
    "git-hygiene": "no generated/secret files tracked; design-kit edits surfaced",
    "lockfile": "package-lock is present, v3 and matches package.json",
    "deps": "dependency declarations and lockfile are consistent",
    "version": "VERSION/release metadata/OpenAPI/provenance agree",
    "contract": "pinned OpenAPI artifact, refs, operations and generated types",
    "cross-app": "Admin/Auth shared continuation and session contracts are identical",
    "validators": "generated runtime response validators are current",
    "matrix": "generated route/operation/capability evidence is current",
    "secrets": "credential/private-key scan",
    "licenses": "runtime dependency licence allowlist",
    "design-inputs": "approved design kit and contract inputs are retained",
    "test-inventory": "required unit/e2e/integration/visual suites and fixtures exist",
    "docs": "relative Markdown links resolve",
    "hygiene": "no env/credential/oversize/unexpected binary files",
    "source-rules": "no unsafe HTML/storage/fetch/colour bypasses",
    "brand": "served brand asset is byte-identical to the design original",
    "python-syntax": "Python scripts compile",
    "format": "Prettier --check",
    "lint": "ESLint (zero errors)",
    "typecheck": "strict TypeScript",
    "unit": "Vitest unit/component tests",
    "build": "production Vite build",
    "audit": "npm audit high/critical runtime advisories",
    "e2e": "Playwright fixture acceptance suite",
    "integration": "OPTIONAL: disposable API/PostgreSQL/volume integration",
    "scale": "OPTIONAL: 500k synthetic Track bounded-read qualification",
    "visual": "OPTIONAL: live visual/overflow sweep (requires dev server)",
}


def select_steps(ctx: Context, args: argparse.Namespace) -> list[Step]:
    if args.only:
        return [(name, ALL_CHECKS[name]) for name in args.only]
    names = list(FAST_CHECKS) if ctx.fast else [name for name, _ in CHECK_SEQUENCE]
    if ctx.with_integration:
        names.append("integration")
    if ctx.with_scale:
        names.append("scale")
    if ctx.with_visual:
        names.append("visual")
    seen: set[str] = set()
    steps: list[Step] = []
    for name in names:
        if name in seen:
            continue
        seen.add(name)
        steps.append((name, ALL_CHECKS[name]))
    return steps


def execute(ctx: Context, steps: list[Step], reporter: Reporter) -> list[Result]:
    results: list[Result] = []
    for name, runner in steps:
        reporter.start(name, CHECK_DESCRIPTIONS.get(name, name))
        ctx.on_progress = reporter.progress
        ctx.on_line = reporter.line
        started = time.monotonic()
        try:
            result = runner(ctx)
        except KeyboardInterrupt:
            raise
        except Exception as error:  # noqa: BLE001 - report gate defects, don't lose the run
            result = Result(name, CHECK_DESCRIPTIONS.get(name, name), Status.FAIL,
                            f"check crashed: {error}")
        result.seconds = time.monotonic() - started
        results.append(result)
        reporter.finish(result)
    ctx.on_progress = None
    ctx.on_line = None
    return results


def probe_environment(ctx: Context) -> dict[str, str]:
    code, out = ctx.run(["git", "rev-parse", "--short", "HEAD"])
    _code_b, out_b = ctx.run(["git", "rev-parse", "--abbrev-ref", "HEAD"])
    if code == 0:
        branch = out_b.strip()
        revision = out.strip()
        code_s, out_s = ctx.run(["git", "status", "--porcelain"])
        dirty = len([line for line in out_s.splitlines() if line.strip()]) if code_s == 0 else 0
        git_state = f"{branch} @ {revision}" + (f" (+{dirty} uncommitted)" if dirty else " (clean)")
    else:
        git_state = "not a git repository; filesystem state is authoritative"
    return {
        "repository": str(REPO_ROOT),
        "git": git_state,
        "node": ctx.node_version or "unknown",
        "npm": ctx.npm_version or "unknown",
        "python": ctx.python_version or sys.version.split()[0],
        "platform": sys.platform,
    }


def render_summary(results: list[Result], ctx: Context, elapsed: float, fast: bool, filtered: bool) -> int:
    failures = [result for result in results if result.status == Status.FAIL]
    gaps = [result for result in results if result.status == Status.SKIP]
    print()
    if failures:
        print(paint("RESULT: FAIL", COLORS[Status.FAIL], ctx.color),
              f"— {len(failures)} check(s) failed, {elapsed:.1f}s")
        for result in failures:
            print(f"  - {result.name}: {result.detail}")
        return 1
    if fast:
        print(paint("RESULT: FAST PASS", COLORS[Status.SKIP], ctx.color),
              "— only the quick subset ran; this is not the pre-commit gate.")
        return 0
    if filtered:
        print(paint("RESULT: FILTERED PASS", COLORS[Status.SKIP], ctx.color),
              f"— only {len(results)} selected check(s) ran; this is not the completion gate.")
        return 0
    if gaps:
        print(paint("RESULT: PASS (with gaps)", COLORS[Status.WARN], ctx.color),
              f"— every executed check passed; {len(gaps)} check(s) skipped. "
              "Claim only the scope that was verified.")
        for result in gaps:
            print(f"  - {result.name}: {result.detail}")
        return 0
    print(paint("RESULT: PASS", COLORS[Status.PASS], ctx.color),
          "— all checks executed and passed. Evidence for review; "
          "no commit, publish or deploy authorization is implied.")
    return 0


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(
        prog="do-prechecks.py",
        formatter_class=argparse.RawDescriptionHelpFormatter,
        description=(
            "Run every Melodee administration UI quality check before a commit. "
            "The working tree is authoritative; a dirty tree is expected."
        ),
        epilog=(
            "Examples:\n"
            "  python3 scripts/do-prechecks.py            # the pre-commit gate\n"
            "  python3 scripts/do-prechecks.py --fast     # quick iteration loop\n"
            "  python3 scripts/do-prechecks.py --only fmt --only unit\n"
            "  python3 scripts/do-prechecks.py --json --report prechecks.json\n"
        ),
    )
    parser.add_argument("--fast", action="store_true",
                        help="run only the quick subset (not the pre-commit gate)")
    parser.add_argument("--ci", action="store_true",
                        help="non-interactive output without colour, for CI logs")
    parser.add_argument("--no-color", action="store_true", help="disable colour")
    parser.add_argument("--list", action="store_true", help="list the checks and exit")
    parser.add_argument("-v", "--verbose", action="store_true",
                        help="stream each check's command output while the gate runs")
    parser.add_argument("--json", action="store_true",
                        help="print the verdict as JSON on stdout instead of the table")
    parser.add_argument("--report", metavar="PATH", help="also write the JSON verdict to PATH")
    parser.add_argument("--only", action="append", metavar="CHECK",
                        help="run only the named check(s); repeatable")
    parser.add_argument("--allow-offline", action="store_true",
                        help="downgrade an unreachable npm advisory registry to an explicit gap")
    parser.add_argument("--allow-missing-tools", action="store_true",
                        help="downgrade a missing Playwright browser to a gap")
    parser.add_argument("--skip-e2e", action="store_true",
                        help="omit the Playwright suite from an otherwise full run")
    parser.add_argument("--with-integration", action="store_true",
                        help="also run the disposable real-stack integration suite")
    parser.add_argument("--with-scale", action="store_true",
                        help="also run the 500k synthetic Track scale qualification")
    parser.add_argument("--with-visual", action="store_true",
                        help="also run the live visual/overflow sweep (requires a dev server)")
    return parser


def list_checks() -> None:
    print("Required checks run by scripts/do-prechecks.py (in order):\n")
    for name, _runner in CHECK_SEQUENCE:
        print(f"  {name:<15} {CHECK_DESCRIPTIONS[name]}")
    print("\nOptional checks (opt in explicitly):\n")
    for name, _runner in OPTIONAL_CHECKS:
        print(f"  {name:<15} {CHECK_DESCRIPTIONS[name]}")
    print("\nThe --fast subset is: " + ", ".join(FAST_CHECKS))
    print("A skipped check is a coverage gap, never a silent pass.")


def write_report(path: str, payload: dict) -> Path:
    report_path = Path(path)
    if not report_path.is_absolute():
        report_path = REPO_ROOT / report_path
    report_path.parent.mkdir(parents=True, exist_ok=True)
    report_path.write_text(json.dumps(payload, indent=2) + "\n", encoding="utf-8")
    return report_path


def main(argv: list[str] | None = None) -> int:
    parser = build_parser()
    args = parser.parse_args(argv)
    if args.list:
        list_checks()
        return 0
    if args.only:
        unknown = sorted(set(args.only) - set(CHECK_NAMES))
        if unknown:
            print(f"do-prechecks: unknown check name(s): {', '.join(unknown)}", file=sys.stderr)
            print("Run with --list to see the available checks.", file=sys.stderr)
            return 2
    if not (REPO_ROOT / "package.json").exists():
        print(f"do-prechecks: {REPO_ROOT} has no package.json; run from the repository", file=sys.stderr)
        return 2

    color = (
        sys.stdout.isatty()
        and not args.ci
        and not args.no_color
        and not os.environ.get("NO_COLOR")
    )
    ctx = Context(
        fast=args.fast,
        ci=args.ci,
        allow_offline=args.allow_offline,
        allow_missing_tools=args.allow_missing_tools,
        skip_e2e=args.skip_e2e,
        with_integration=args.with_integration,
        with_scale=args.with_scale,
        with_visual=args.with_visual,
        color=color,
        verbose=args.verbose,
    )

    started = time.monotonic()
    try:
        # Probe the toolchain once so the header is informative even if a check
        # depends on those versions.
        code, out = ctx.run(["node", "--version"])
        ctx.node_version = first_line(out) if code == 0 else ""
        code, out = ctx.run(["npm", "--version"])
        ctx.npm_version = first_line(out) if code == 0 else ""
        ctx.python_version = sys.version.split()[0]
        steps = select_steps(ctx, args)
        if not steps:
            print("do-prechecks: no checks selected; refusing to report a verdict", file=sys.stderr)
            return 2
        out_stream = sys.stderr if args.json else sys.stdout
        reporter = Reporter(
            out_stream,
            interactive=color and not args.json,
            color=color,
            verbose=args.verbose,
            total=len(steps),
            width=max(len(name) for name, _ in steps),
        )
        header = probe_environment(ctx)
        reporter.header(header, fast=ctx.fast)
        results = execute(ctx, steps, reporter)
    except KeyboardInterrupt:
        print("\ndo-prechecks: interrupted", file=sys.stderr)
        return 130

    elapsed = time.monotonic() - started
    failures = [result for result in results if result.status == Status.FAIL]
    filtered = bool(args.only)
    full_gate = not ctx.fast and not filtered
    mode = "fail" if failures else ("fast" if ctx.fast else ("filtered" if filtered else "full"))
    payload = {
        "result": "fail" if failures else "pass",
        "mode": mode,
        "full_gate": full_gate,
        "completion_eligible": full_gate and not failures and not any(
            result.status == Status.SKIP for result in results
        ),
        "selected_checks": [name for name, _runner in steps],
        "reduced_coverage": bool(ctx.allow_offline or ctx.allow_missing_tools or ctx.skip_e2e),
        "fast_mode": ctx.fast,
        "duration_seconds": round(elapsed, 2),
        "checks": [
            {
                "name": result.name,
                "status": result.status.value,
                "detail": result.detail,
                "command": result.command,
                "seconds": round(result.seconds, 3),
            }
            for result in results
        ],
        "coverage_gaps": [result.name for result in results if result.status == Status.SKIP],
        "environment": header,
    }
    if args.json or args.report:
        rendered = json.dumps(payload, indent=2)
        if args.report:
            report_path = write_report(args.report, payload)
            if not args.json:
                print(f"\nreport written: {report_path}", file=sys.stdout)
        if args.json:
            print(rendered)
            return 1 if failures else 0
    return render_summary(results, ctx, elapsed, ctx.fast, filtered)


if __name__ == "__main__":
    sys.exit(main())
