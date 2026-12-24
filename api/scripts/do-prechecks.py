#!/usr/bin/env python3
"""Melodee pre-commit quality gate.

Run this **before any commit**. Commits are performed by the repository server,
not by the agent; this script is the gate that runs first and produces the
evidence attached to the change. It runs every automated quality check the
repository currently has and reports one verdict.

The working tree is expected to be dirty: the checks read the filesystem, never
"what git has staged". Missing or unusual git state is reported for information
and can never make a check fail, so the gate behaves identically in a working
copy, a fresh checkout and a server-side commit workspace.

    python3 scripts/do-prechecks.py            # the completion gate
    python3 scripts/do-prechecks.py --fast     # quick iteration only (not the gate)
    python3 scripts/do-prechecks.py --list     # what is checked
    python3 scripts/do-prechecks.py --json     # machine-readable verdict

Guarantees and limits:

* Checks never modify tracked files. `rustfmt` runs in `--check` mode; build
  artifacts only land in `target/`. The script itself writes nothing unless
  `--report` is given.
* A missing required tool is a failure, not a silent skip, unless
  `--allow-missing-tools` is used deliberately (the gap is then reported).
* A check that cannot run is reported as SKIP with a reason and listed as a
  coverage gap. SKIP is never counted as a pass.
* The gate proves build, test, dependency-policy and repository hygiene. It
  cannot prove Catalog correctness, storage safety, authentication security or
  scale behaviour; those needs their own suites and evidence packets.

Exit codes: 0 all executed checks passed (gaps are printed), 1 something failed,
2 the gate itself could not run (bad invocation, missing repository layout).
"""

from __future__ import annotations

import argparse
import contextlib
import hashlib
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import threading
import time
from collections.abc import Callable
from dataclasses import dataclass, field
from enum import Enum
from pathlib import Path

SCRIPT_PATH = Path(__file__).resolve()
REPO_ROOT = SCRIPT_PATH.parent.parent

DEFAULT_TIMEOUT_SECONDS = 1800
ADVISORIES_TIMEOUT_SECONDS = 600

# Progress reporting: poll often enough for a responsive live line without
# burning CPU, redraw at 10 Hz, and reassure a silent log every 15 s.
POLL_INTERVAL_SECONDS = 0.05
REDRAW_SECONDS = 0.1
HEARTBEAT_SECONDS = 15.0

CLEAR_LINE = "\r\033[K"


# Directories never scanned by the hygiene and documentation checks.
SKIP_DIR_NAMES = {
    ".git",
    "target",
    "node_modules",
    ".venv",
    "venv",
    "__pycache__",
    ".ruff_cache",
    ".pytest_cache",
    ".mypy_cache",
}

# Directories whose Markdown is considered project documentation.
DOC_SCAN_ROOTS = ("README.md", "AGENTS.md", "CHANGELOG.md", "design", "docs")

# Test binaries expected under tests/. "required" suites must exist: deleting one
# is a regression, not a skip. "planned" suites are announced work: their absence
# is reported as a coverage gap with the packet that owes them.
EXPECTED_SUITES: tuple[tuple[str, str, str], ...] = (
    ("integration_http", "required", "in-process HTTP integration"),
    ("contract_api", "required", "serialized native API contract"),
    ("scale_smoke", "required", "bounded in-process concurrency smoke"),
    ("labeled_vectors", "required", "labelled admission/MQS vectors (melodee-domain)"),
    ("storage", "required", "storage publication/fencing/reclaim (S0-05)"),
    ("auth_flow", "required", "session rotation, one-time challenges and PKCE (S0-06)"),
    ("jobs_flow", "required", "job admission, limits, leases and fencing (S0-07)"),
    ("media", "required", "media inspection, normalization and publication (S1-02)"),
    ("database", "configured", "schema/migration suite (S0-02, S1)"),
    (
        "ingest",
        "configured",
        "end-to-end CMA/MQS ingestion (S1-04; PostgreSQL and media tools)",
    ),
    (
        "api_v1",
        "configured",
        "secured native API v1 browse/stream/favorite/play contract (S1-05)",
    ),
    (
        "dynamic_playlists",
        "configured",
        "dynamic playlist definition/evaluation/interchange contract (DP-01–DP-05)",
    ),
    (
        "artist_relationships",
        "configured",
        "artist relationships, lifecycle guards, and bounded 1-hop search (ADR-0063)",
    ),
    ("security", "configured", "authentication/security regressions (S0-06, S3)"),
    ("auth_failure_recovery", "configured", "transactional rollback and one-time recovery races"),
    ("object_ownership", "configured", "object-level ownership, CSRF and public-share revocation"),
    ("soak", "configured", "bounded soak regression (real endurance remains S6)"),
    (
        "auto_ingest",
        "configured",
        "auto-ingest watcher seeding and per-directory scan state",
    ),
    (
        "artwork_manager",
        "configured",
        "artwork discovery, recovery, conditional publication and provider fixtures (ADR-0100)",
    ),
    (
        "drop_janitor",
        "configured",
        "drop-janitor classification, receipts and guarded reclaim (ADR-0067)",
    ),
    (
        "curations",
        "configured",
        "Curation import, reference, collection, fetch, refresh and Acclaim contract",
    ),
)

# Non-root workspace member suites: path that must exist and the cargo selection
# used to run them. A suite is required, so its disappearance or an empty run
# fails the gate.
SUITE_MEMBERS: dict[str, tuple[str, list[str]]] = {
    "labeled_vectors": (
        "crates/melodee-domain/tests/labeled_vectors.rs",
        ["-p", "melodee-domain", "--test", "labeled_vectors"],
    ),
}

# Suites that need an external, explicitly disposable service. They never pass
# without it: an unconfigured run reports a coverage gap, not a green check.
SUITE_REQUIRED_ENV: dict[str, str] = {
    "database": "MELODEE_TEST_DATABASE_URL",
    "ingest": "MELODEE_TEST_DATABASE_URL",
    "api_v1": "MELODEE_TEST_DATABASE_URL",
    "dynamic_playlists": "MELODEE_TEST_DATABASE_URL",
    "artist_relationships": "MELODEE_TEST_DATABASE_URL",
    "security": "MELODEE_TEST_DATABASE_URL",
    "auth_failure_recovery": "MELODEE_TEST_DATABASE_URL",
    "object_ownership": "MELODEE_TEST_DATABASE_URL",
    "soak": "MELODEE_TEST_DATABASE_URL",
    "auto_ingest": "MELODEE_TEST_DATABASE_URL",
    "drop_janitor": "MELODEE_TEST_DATABASE_URL",
    "artwork_manager": "MELODEE_TEST_DATABASE_URL",
    "curations": "MELODEE_TEST_DATABASE_URL",
}

# Domain crates must stay free of transport, runtime and database dependencies.
DOMAIN_LAYERING_PACKAGES = ("melodee-domain",)
FORBIDDEN_IN_DOMAIN = ("axum", "hyper", "tokio", "sqlx", "tower", "tower-http", "reqwest")

# Strong secret signals. Matches abort the gate rather than warn: raw credentials
# must never enter the repository (AGENTS.md "Absolute storage rule" neighbours).
SECRET_PATTERNS = (
    re.compile(r"-----BEGIN (?:RSA |EC |DSA |OPENSSH |PGP )?PRIVATE KEY-----"),
    re.compile(r"\bAKIA[0-9A-Z]{16}\b"),
    re.compile(r"\bgh[pousr]_[A-Za-z0-9]{20,}\b"),
    re.compile(r"\bxox[baprs]-[A-Za-z0-9-]{10,}\b"),
)

# Binary-column indicators inside SQL. Enforces the database rule early: the
# review of every future migration starts from a failing check, not a reminder.
SQL_BINARY_PATTERNS = (
    re.compile(r"\bBYTEA\b", re.IGNORECASE),
    re.compile(r"\bBLOB\b", re.IGNORECASE),
    re.compile(r"\bLARGE\s+OBJECT\b", re.IGNORECASE),
    re.compile(r"\bOID\b"),
)

ANSI_ESCAPE = re.compile(r"\x1b\[[0-9;]*[A-Za-z]|\x1b\([A-Za-z]")


def strip_ansi(text: str) -> str:
    """Remove terminal control sequences so captured output reads correctly."""
    return ANSI_ESCAPE.sub("", text)


ADVISORY_CONFIRMED_HINTS = re.compile(
    r"(error\[vulnerability\]|error\[yanked\]|detected (?:a )?yanked|"
    r"RUSTSEC-\d{4}-\d{4})",
    re.IGNORECASE,
)

NETWORK_HINTS = re.compile(
    r"(failed to (?:fetch|download|update)"
    r"|Could not resolve host"
    r"|network is unreachable"
    r"|unable to connect"
    r"|connection refused"
    r"|temporary failure in name resolution"
    r"|dns error"
    r"|TLS|timed out)",
    re.IGNORECASE,
)


class Status(str, Enum):
    """Outcome of a single check."""

    PASS = "PASS"
    FAIL = "FAIL"
    SKIP = "SKIP"
    WARN = "WARN"


@dataclass
class Result:
    """Outcome of one check, including the command used to reproduce it."""

    name: str
    title: str
    status: Status
    detail: str = ""
    command: str = ""
    output: str = ""
    seconds: float = 0.0


@dataclass
class Context:
    """Options and probed tool availability shared by all checks."""

    fast: bool = False
    ci: bool = False
    allow_offline: bool = False
    allow_missing_tools: bool = False
    color: bool = False
    nextest: bool = False
    cargo_deny: bool = False
    rustc_version: str = ""
    cargo_version: str = ""
    pinned_channel: str = ""
    tool_notes: dict[str, str] = field(default_factory=dict)
    on_progress: Callable[[float], None] | None = None
    on_line: Callable[[str], None] | None = None

    def run(
        self,
        args: list[str],
        *,
        timeout: int = DEFAULT_TIMEOUT_SECONDS,
        extra_env: dict[str, str] | None = None,
    ) -> tuple[int | None, str]:
        """Run a command wired to this run's progress reporting."""
        return run(
            args,
            timeout=timeout,
            extra_env=extra_env,
            on_progress=self.on_progress,
            on_line=self.on_line,
        )


# --------------------------------------------------------------------------- #
# Infrastructure
# --------------------------------------------------------------------------- #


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
    """Wrap `text` in an ANSI code when colour is enabled."""
    return f"{code}{text}{RESET}" if enabled else text


def run(
    args: list[str],
    *,
    timeout: int = DEFAULT_TIMEOUT_SECONDS,
    extra_env: dict[str, str] | None = None,
    on_progress: Callable[[float], None] | None = None,
    on_line: Callable[[str], None] | None = None,
) -> tuple[int | None, str]:
    """Run a command in the repository root, streaming progress while it works.

    Output is captured (its tail is shown when the check fails) and optionally
    echoed line by line through `on_line` for `--verbose`. `on_progress` is
    called repeatedly with the elapsed seconds so the caller can show that a
    long compile or advisory fetch is still alive.

    Returns `(returncode, output)`. A return code of `None` means the command
    could not be executed at all (missing binary or timeout); `output` then
    carries the explanation.
    """
    env = os.environ.copy()
    env.setdefault("CARGO_TERM_COLOR", "never")
    env.setdefault("CLICOLOR", "0")
    env.setdefault("RUST_BACKTRACE", "1")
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
        """Drain the child's output so it cannot block on a full pipe."""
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
        return None, f"timed out after {timeout}s: {' '.join(args)}"
    return returncode, strip_ansi("".join(chunks))



class Reporter:
    """Streams progress while checks run, then the final summary.

    Interactive terminals get one rewritten line per running check (so a slow
    compile visibly progresses). Non-interactive logs (CI, pipes, `--json`) get a
    `RUN` line followed by the result line, plus a heartbeat every
    `HEARTBEAT_SECONDS` so a quiet log still shows the gate is alive.
    """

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
        self.total = max(total, 1)
        self.width = max(width, 12)
        self.index = 0
        self._name = ""
        self._announced = False
        self._last_redraw = 0.0
        self._last_heartbeat = 0.0

    # -- output helpers ---------------------------------------------------- #

    def _write(self, text: str) -> None:
        print(text, file=self.out, flush=True)

    def header(self, header: dict[str, str], notes: list[str], fast: bool) -> None:
        """Print the evidence header before the first check."""
        print(file=self.out)
        self._write(paint("Melodee pre-commit checks", BOLD, self.color))
        for key, value in header.items():
            self._write(f"  {key:<11} {value}")
        for note in notes:
            self._write(f"  {paint('note', DIM, self.color):<20} {note}")
        if fast:
            print(file=self.out)
            self._write(paint("  FAST MODE: iteration loop only, not the pre-commit gate.",
                              BOLD, self.color))
        print(file=self.out)
        self._write(f"Running {self.total} checks. Progress is streamed below.")
        print(file=self.out, flush=True)

    def begin(self, index: int, name: str) -> None:
        """Announce the check that is starting."""
        self.index = index
        self._name = name
        self._announced = False
        self._last_redraw = 0.0
        self._last_heartbeat = 0.0
        if self.interactive:
            self._draw(0.0)

    def tick(self, elapsed: float) -> None:
        """Report that the current check is still working."""
        if self.interactive:
            if elapsed - self._last_redraw >= REDRAW_SECONDS:
                self._last_redraw = elapsed
                self._draw(elapsed)
            return
        if not self._announced:
            # Only a check that actually runs a command reaches a tick, so this
            # keeps instant skips to a single result line.
            self._announced = True
            self._write(f"[{self.index:>2}/{self.total}] RUN  {self._name}")
            return
        if elapsed - self._last_heartbeat >= HEARTBEAT_SECONDS:
            self._last_heartbeat = elapsed
            self._write(f"       ... {self._name} still running ({elapsed:.0f}s)")

    def echo(self, line: str) -> None:
        """Stream child output when `--verbose` is active."""
        self._write(f"       │ {line.rstrip()}")

    def end(self, result: Result) -> None:
        """Print the finished check's row."""
        if self.interactive:
            self.out.write(CLEAR_LINE)
            self.out.flush()
        status = paint(f"{result.status.value:<4}", COLORS[result.status], self.color)
        duration = f"{result.seconds:6.2f}s"
        self._write(
            f"[{self.index:>2}/{self.total}] {status} {result.name:<{self.width}} "
            f"{duration}  {result.detail}"
        )

    def _draw(self, elapsed: float) -> None:
        line = (
            f"{CLEAR_LINE}[{self.index:>2}/{self.total}] RUN  "
            f"{self._name:<{self.width}} {elapsed:5.1f}s"
        )
        self.out.write(line)
        self.out.flush()


def command_text(args: list[str]) -> str:
    """Render a command for display."""
    return " ".join(args)


def tail(text: str, lines: int = 40) -> str:
    """Return the last `lines` lines of `text`, trimmed."""
    chunks = text.rstrip().splitlines()
    if len(chunks) <= lines:
        return "\n".join(chunks)
    omitted = f"... ({len(chunks) - lines} earlier lines omitted)"
    return "\n".join([omitted, *chunks[-lines:]])


def first_version_line(text: str) -> str:
    """Extract a compact version string from command output."""
    for line in text.splitlines():
        if line.strip():
            return line.strip()
    return ""


def compact_tool_version(text: str) -> str:
    """Turn `cargo-nextest 0.9.136 (sha ...)` into `0.9.136`."""
    line = first_version_line(text)
    parts = line.split()
    if len(parts) >= 2 and parts[0].startswith("cargo-"):
        return parts[1]
    return line


def iter_files(roots: tuple[str, ...] | list[str], suffixes: tuple[str, ...] | None = None):
    """Yield tracked-candidate files under `roots`, skipping generated trees."""
    seen: set[Path] = set()
    for root in roots:
        path = REPO_ROOT / root
        if not path.exists():
            continue
        candidates = [path] if path.is_file() else path.rglob("*")
        for candidate in candidates:
            if not candidate.is_file():
                continue
            if any(part in SKIP_DIR_NAMES for part in candidate.relative_to(REPO_ROOT).parts):
                continue
            if suffixes and candidate.suffix not in suffixes:
                continue
            if candidate in seen:
                continue
            seen.add(candidate)
            yield candidate


# --------------------------------------------------------------------------- #
# Checks
# --------------------------------------------------------------------------- #


def probe_toolchain(ctx: Context) -> None:
    """Populate pinned/actual compiler values without judging them."""
    toolchain_file = REPO_ROOT / "rust-toolchain.toml"
    if toolchain_file.exists():
        text = toolchain_file.read_text(encoding="utf-8")
        match = re.search(r'channel\s*=\s*"([^"]+)"', text)
        if match:
            ctx.pinned_channel = match.group(1)
    if shutil.which("rustc"):
        code, out = ctx.run(["rustc", "--version"])
        if code == 0:
            ctx.rustc_version = first_version_line(out)
    if shutil.which("cargo"):
        code, out = ctx.run(["cargo", "--version"])
        if code == 0:
            ctx.cargo_version = first_version_line(out)


def check_toolchain(ctx: Context) -> Result:
    """The compiler in use must be the pinned one, with lint/format components."""
    if not (REPO_ROOT / "rust-toolchain.toml").exists():
        return Result("toolchain", "pinned Rust toolchain", Status.FAIL,
                      "rust-toolchain.toml is missing; builds would not be reproducible")

    probe_toolchain(ctx)
    if not ctx.pinned_channel:
        return Result("toolchain", "pinned Rust toolchain", Status.FAIL,
                      'rust-toolchain.toml has no channel = "..." entry')

    if not shutil.which("rustc"):
        return Result("toolchain", "pinned Rust toolchain", Status.FAIL,
                      "rustc is not on PATH; install the pinned toolchain with rustup")

    if not ctx.rustc_version:
        return Result("toolchain", "pinned Rust toolchain", Status.FAIL,
                      "rustc --version failed", "rustc --version")

    actual = ctx.rustc_version.split(" ")[1] if len(ctx.rustc_version.split(" ")) > 1 else ""
    ctx.cargo_version = ctx.cargo_version or "unavailable"

    missing = [tool for tool in ("cargo-clippy", "cargo-fmt") if shutil.which(tool) is None]
    if missing:
        return Result("toolchain", "pinned Rust toolchain", Status.FAIL,
                      f"missing rustup component(s): {', '.join(missing)}; "
                      f"run `rustup component add clippy rustfmt --toolchain {ctx.pinned_channel}`",
                      "rustup component add clippy rustfmt")

    if actual != ctx.pinned_channel:
        return Result(
            "toolchain",
            "pinned Rust toolchain",
            Status.FAIL,
            f"rustc {actual} does not match rust-toolchain.toml channel {ctx.pinned_channel}. "
            "The toolchain is probably not installed; run "
            f"`rustup toolchain install {ctx.pinned_channel}`",
        )

    return Result("toolchain", "pinned Rust toolchain", Status.PASS,
                  f"rustc {actual} matches pin; clippy and rustfmt present")


def check_lockfile(ctx: Context) -> Result:
    """Cargo.lock must exist, be committed and match Cargo.toml."""
    lockfile = REPO_ROOT / "Cargo.lock"
    if not lockfile.exists():
        return Result("lockfile", "dependency lock file", Status.FAIL,
                      "Cargo.lock is missing; dependency resolution would be unrepeatable")
    if not lockfile.read_text(encoding="utf-8").strip():
        return Result("lockfile", "dependency lock file", Status.FAIL,
                      "Cargo.lock is empty")

    code, _out = ctx.run(["git", "ls-files", "--error-unmatch", "Cargo.lock"])
    # Informational only: the commit is created on the repository server, so
    # index state here says nothing about whether the change is complete.
    tracked = code == 0

    args = ["cargo", "metadata", "--locked", "--format-version", "1", "--no-deps"]
    code, out = ctx.run(args)
    if code != 0:
        detail = ("Cargo.lock is out of date with Cargo.toml; "
                  "run `cargo update --workspace` (or restore the manifest) and re-run the gate")
        return Result("lockfile", "dependency lock file", Status.FAIL,
                      detail, command_text(args), out)

    note = (
        "tracked by git"
        if tracked
        else "not in the local git index (commit happens server-side)"
    )
    return Result("lockfile", "dependency lock file", Status.PASS,
                  f"lock file present and consistent with Cargo.toml; {note}",
                  command_text(args))


def check_repository_hygiene(ctx: Context) -> Result:
    """No live environment file, no credential material, no stray binary objects."""
    problems: list[str] = []
    warnings: list[str] = []

    env_file = REPO_ROOT / ".env"
    if env_file.exists():
        problems.append(
            ".env exists; only .env.example may be committed (it would hold live credentials)"
        )
    if not (REPO_ROOT / ".env.example").exists():
        warnings.append(".env.example is missing; configuration has no documented sample")

    binary_files: list[str] = []
    for path in iter_files((".",), None):
        if path.name in {".gitignore", ".gitattributes"}:
            continue
        if path == SCRIPT_PATH:
            continue
        try:
            with path.open("rb") as handle:
                chunk = handle.read(8192)
        except OSError:
            continue
        if b"\x00" in chunk:
            binary_files.append(str(path.relative_to(REPO_ROOT)))
            continue
        text = chunk.decode("utf-8", errors="replace")
        for pattern in SECRET_PATTERNS:
            if pattern.search(text):
                problems.append(f"{path.relative_to(REPO_ROOT)} contains credential material "
                                f"matching /{pattern.pattern[:40]}/")

    if binary_files:
        warnings.append(
            "binary file(s) present in the repository: " + ", ".join(sorted(binary_files)[:8])
            + (" (and more)" if len(binary_files) > 8 else "")
            + " — allowed only for reviewed fixtures, never database payloads"
        )

    if problems:
        return Result("hygiene", "repository hygiene", Status.FAIL, "; ".join(problems))
    detail = "no live .env, no credential material"
    if warnings:
        return Result("hygiene", "repository hygiene", Status.WARN,
                      detail + "; " + "; ".join(warnings))
    return Result("hygiene", "repository hygiene", Status.PASS, detail)


def blank_sql_comments(text: str) -> str:
    """Blank SQL comments, preserving offsets and line numbers.

    A rule that flags ``BYTEA`` in prose ("never use BYTEA") would be defeated by
    its own documentation, so comments are removed before scanning. String and
    dollar-quoted literals are kept verbatim: a binary type named inside a literal
    is still worth seeing, and stripping literals could hide a real definition.
    """
    out = list(text)
    index = 0
    length = len(text)
    while index < length:
        char = text[index]
        if char == "'":
            index += 1
            while index < length:
                if text[index] == "'":
                    if index + 1 < length and text[index + 1] == "'":
                        index += 2
                        continue
                    index += 1
                    break
                index += 1
            continue
        if char == "$":
            match = re.match(r"\$[A-Za-z0-9_]*\$", text[index:])
            if match:
                tag = match.group(0)
                end = text.find(tag, index + len(tag))
                index = length if end < 0 else end + len(tag)
                continue
        if text.startswith("--", index):
            end = text.find("\n", index)
            end = length if end < 0 else end
            for position in range(index, end):
                out[position] = " "
            index = end
            continue
        if text.startswith("/*", index):
            end = text.find("*/", index + 2)
            end = length if end < 0 else end + 2
            for position in range(index, end):
                if out[position] != "\n":
                    out[position] = " "
            index = end
            continue
        index += 1
    return "".join(out)


def check_no_binary_database_columns(ctx: Context) -> Result:
    """Every SQL file must stay free of binary column types and large objects."""
    sql_files = list(iter_files((".",), (".sql",)))
    if not sql_files:
        return Result("database-rule", "no binary objects in SQL", Status.PASS,
                      "no SQL/migrations exist yet; rule enforced from the first migration on")

    offenses: list[str] = []
    for path in sql_files:
        text = blank_sql_comments(path.read_text(encoding="utf-8", errors="replace"))
        for pattern in SQL_BINARY_PATTERNS:
            for match in pattern.finditer(text):
                line = text.count("\n", 0, match.start()) + 1
                offenses.append(f"{path.relative_to(REPO_ROOT)}:{line} uses {match.group(0)!r}")

    if offenses:
        return Result("database-rule", "no binary objects in SQL", Status.FAIL,
                      "binary storage is forbidden in every Melodee database (D15/STO-01): "
                      + "; ".join(offenses[:8]))

    return Result("database-rule", "no binary objects in SQL", Status.PASS,
                  f"{len(sql_files)} SQL file(s) free of BYTEA/BLOB/large-object types")


def check_domain_layering(ctx: Context) -> Result:
    """Pure domain crates must not resolve web, runtime or database dependencies."""
    problems: list[str] = []
    checked = 0
    for package in DOMAIN_LAYERING_PACKAGES:
        args = ["cargo", "tree", "-p", package, "--edges", "normal", "--prefix", "none"]
        code, out = ctx.run(args)
        if code != 0:
            return Result("layering", "domain crate dependency direction", Status.FAIL,
                          f"cargo tree failed for {package}", command_text(args), out)
        checked += 1
        for line in out.splitlines():
            crate = line.split(" ", 1)[0].strip()
            if crate in FORBIDDEN_IN_DOMAIN:
                problems.append(f"{package} depends on {crate}")
    if problems:
        return Result("layering", "domain crate dependency direction", Status.FAIL,
                      "domain crates must stay pure: " + "; ".join(sorted(set(problems))))
    return Result("layering", "domain crate dependency direction", Status.PASS,
                  f"{checked} domain crate(s) free of web/runtime/database dependencies")


def check_migration_wiring(ctx: Context) -> Result:
    """Every forward migration must be embedded by the runner, in order."""
    migrations_dir = REPO_ROOT / "migrations"
    if not migrations_dir.is_dir():
        return Result("migrations", "forward migration wiring", Status.PASS,
                      "no migrations/ directory yet")
    runner = REPO_ROOT / "src" / "store" / "migrate.rs"
    runner_text = runner.read_text(encoding="utf-8") if runner.exists() else ""
    files = sorted(
        path for path in migrations_dir.glob("*.sql") if path.name != "0000_migration_ledger.sql"
    )
    if not files:
        return Result("migrations", "forward migration wiring", Status.PASS,
                      "no forward migration files")
    problems: list[str] = []
    versions: list[int] = []
    for path in files:
        match = re.fullmatch(r"(\d{4})_([a-z0-9_]+)\.sql", path.name)
        if not match:
            problems.append(f"{path.name}: expected NNNN_lower_snake_case.sql")
            continue
        versions.append(int(match.group(1)))
        if f'migrations/{path.name}"' not in runner_text:
            problems.append(f"{path.name}: not embedded by src/store/migrate.rs")
    if len(set(versions)) != len(versions):
        problems.append("duplicate migration version numbers")
    if versions != sorted(versions):
        problems.append("migration versions are not ordered by file name")
    if problems:
        return Result("migrations", "forward migration wiring", Status.FAIL,
                      "a migration that never runs is a schema divergence: " + "; ".join(problems))
    return Result("migrations", "forward migration wiring", Status.PASS,
                  f"{len(files)} forward migration(s) embedded and ordered")


def check_python_lint(ctx: Context) -> Result:
    """Lint the repository's Python tooling, because this gate is Python."""
    scripts = sorted((REPO_ROOT / "scripts").glob("*.py"))
    if not scripts:
        return Result("python-lint", "Python tooling lint", Status.PASS,
                      "no Python tooling to lint")

    if shutil.which("ruff") is None:
        return Result("python-lint", "Python tooling lint", Status.SKIP,
                      "ruff is not installed, so the gate's own code is unlinted; install with "
                      "`pipx install ruff` or `uv tool install ruff`")

    args = ["ruff", "check", "--no-cache", *[str(path.relative_to(REPO_ROOT)) for path in scripts]]
    code, out = ctx.run(args)
    if code is None:
        return Result("python-lint", "Python tooling lint", Status.FAIL, out, command_text(args))
    if code != 0:
        return Result("python-lint", "Python tooling lint", Status.FAIL,
                      "ruff findings; run `ruff check --fix` and review the result",
                      command_text(args), out)
    return Result("python-lint", "Python tooling lint", Status.PASS,
                  f"{len(scripts)} Python file(s) clean per scripts/ruff.toml",
                  command_text(args))



def check_openapi_contract(_ctx: Context) -> Result:
    """Validate the published, versioned native OpenAPI artifact."""
    path = REPO_ROOT / "openapi" / "v1" / "openapi.json"
    if not path.exists():
        return Result(
            "openapi",
            "published native API contract",
            Status.FAIL,
            "openapi/v1/openapi.json is missing",
        )
    try:
        document = json.loads(path.read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError) as error:
        return Result(
            "openapi",
            "published native API contract",
            Status.FAIL,
            f"artifact is not valid JSON: {error}",
        )
    defects: list[str] = []
    if document.get("openapi") != "3.1.0":
        defects.append("openapi must be 3.1.0")
    info = document.get("info")
    if not isinstance(info, dict) or not isinstance(info.get("version"), str):
        defects.append("info.version is missing")
    elif not re.fullmatch(r"\d+\.\d+\.\d+", info["version"]):
        defects.append("info.version is not semantic")
    if document.get("x-melodee-api-major") != "1":
        defects.append("x-melodee-api-major must be 1")
    components = document.get("components")
    if not isinstance(components, dict) or not isinstance(
        components.get("securitySchemes", {}).get("bearerAuth"), dict
    ):
        defects.append("bearerAuth security scheme is missing")
    paths = document.get("paths")
    if not isinstance(paths, dict) or not paths:
        defects.append("paths are missing")
        paths = {}
    operation_ids: set[str] = set()
    methods = {"get", "post", "put", "delete", "patch"}
    schema_names = set((components or {}).get("schemas", {}).keys())

    def check_refs(value: object, where: str) -> None:
        if isinstance(value, dict):
            reference = value.get("$ref")
            if isinstance(reference, str):
                prefix = "#/components/schemas/"
                if not reference.startswith(prefix) or reference[len(prefix):] not in schema_names:
                    defects.append(f"unresolved schema ref at {where}: {reference}")
            for child in value.values():
                check_refs(child, where)
        elif isinstance(value, list):
            for child in value:
                check_refs(child, where)

    check_refs(paths, "paths")
    for route, item in paths.items():
        if not (route == "/healthz" or route.startswith("/api/v1/")):
            defects.append(f"path outside the versioned surface: {route}")
        if not isinstance(item, dict):
            defects.append(f"path item is not an object: {route}")
            continue
        declared_params = {
            parameter.get("name")
            for parameter in item.get("parameters", [])
            if isinstance(parameter, dict)
        }
        for method, operation in item.items():
            if method not in methods:
                continue
            operation_params = {
                parameter.get("name")
                for parameter in operation.get("parameters", [])
                if isinstance(parameter, dict)
            }
            for name in re.findall(r"\{([^}]+)\}", route):
                if name not in declared_params | operation_params:
                    defects.append(f"path parameter {{{name}}} is undocumented: {route}")
            if not isinstance(operation, dict):
                defects.append(f"operation is not an object: {method} {route}")
                continue
            operation_id = operation.get("operationId")
            if not isinstance(operation_id, str) or not operation_id:
                defects.append(f"missing operationId: {method} {route}")
            elif operation_id in operation_ids:
                defects.append(f"duplicate operationId: {operation_id}")
            else:
                operation_ids.add(operation_id)
            responses = operation.get("responses")
            if not isinstance(responses, dict) or not responses:
                defects.append(f"missing responses: {method} {route}")
            elif not any(str(code).startswith("2") for code in responses):
                defects.append(f"missing success response: {method} {route}")
            if "security" not in operation:
                defects.append(f"missing explicit security: {method} {route}")
    for required in (
        "/healthz",
        "/api/v1/openapi.json",
        "/api/v1/capabilities",
        "/api/v1/search",
        "/api/v1/tracks",
        "/api/v1/tracks/{track_id}/stream",
        "/api/v1/auth/automation-tokens",
    ):
        if required not in paths:
            defects.append(f"required native-client path is absent: {required}")
    if defects:
        return Result(
            "openapi",
            "published native API contract",
            Status.FAIL,
            "; ".join(defects[:8]),
        )
    return Result(
        "openapi",
        "published native API contract",
        Status.PASS,
        f"OpenAPI 3.1, version {info['version']}, {len(paths)} paths, "
        f"{len(operation_ids)} operations validated",
    )

def check_version_consistency(ctx: Context) -> Result:
    """Every release-version declaration must agree with `VERSION`."""
    script = SCRIPT_PATH.parent / "release-version.py"
    args = [sys.executable, str(script), "--check"]
    code, out = ctx.run(args)
    if code is None:
        return Result(
            "version",
            "release version consistency",
            Status.FAIL,
            "the release-version validator could not run",
            command_text(args),
            out,
        )
    if code != 0:
        return Result(
            "version",
            "release version consistency",
            Status.FAIL,
            "VERSION, Cargo metadata, OpenAPI, provenance or derived documentation disagree",
            command_text(args),
            out,
        )
    summary = out.strip().splitlines()[-1] if out.strip() else "version declarations agree"
    return Result(
        "version",
        "release version consistency",
        Status.PASS,
        summary,
        command_text(args),
    )


def check_release_workflow(ctx: Context) -> Result:
    """Fault-inject the manual release tag checkout and exact-commit check."""
    script = SCRIPT_PATH.parent / "release-workflow-test.py"
    args = [sys.executable, str(script)]
    code, out = ctx.run(args)
    summary = out.strip().splitlines()[-1] if out.strip() else "release workflow verified"
    if code != 0:
        return Result(
            "release-workflow",
            "release tag checkout and exact-commit verification",
            Status.FAIL,
            summary if summary else "release workflow regression failed",
            command_text(args),
            out,
        )
    return Result(
        "release-workflow",
        "release tag checkout and exact-commit verification",
        Status.PASS,
        summary,
        command_text(args),
    )


def check_release_metadata(ctx: Context) -> Result:
    """Fault-inject the release metadata tool (`openapi-baseline.py`).

    The tool stamps `info.description` and `PROVENANCE.json` for every release.
    It used to apply the first-official-baseline wording to every run, so the
    published 1.10.0 and 1.11.0 artifacts describe the tagged, deployed contract
    before them as never published. The regression suite runs it against a
    disposable copy of the real artifact and proves an increment release records
    a MINOR/PATCH release over the *published* previous contract, cites its
    governing ADR, and refuses contradictory input without writing.
    """
    script = SCRIPT_PATH.parent / "openapi-baseline-test.py"
    args = [sys.executable, str(script)]
    code, out = ctx.run(args)
    summary = out.strip().splitlines()[-1] if out.strip() else "release metadata verified"
    if code != 0:
        return Result(
            "release-metadata",
            "release metadata records a release over the published contract",
            Status.FAIL,
            summary if summary else "release metadata regression failed",
            command_text(args),
            out,
        )
    return Result(
        "release-metadata",
        "release metadata records a release over the published contract",
        Status.PASS,
        summary,
        command_text(args),
    )


def check_manifest(ctx: Context) -> Result:
    """Verify the design-package integrity manifest."""
    manifest = REPO_ROOT / "MANIFEST.sha256"
    if not manifest.exists():
        return Result("manifest", "design package integrity", Status.SKIP,
                      "MANIFEST.sha256 is absent; integrity of the design package is unverified")

    mismatches: list[str] = []
    checked = 0
    for line in manifest.read_text(encoding="utf-8").splitlines():
        if not line.strip() or line.lstrip().startswith("#"):
            continue
        parts = line.split("  ", 1)
        if len(parts) != 2:
            mismatches.append(f"malformed line: {line[:60]}")
            continue
        expected, relative = parts[0].strip(), parts[1].strip()
        path = REPO_ROOT / relative
        if not path.exists():
            mismatches.append(f"missing: {relative}")
            continue
        actual = hashlib.sha256(path.read_bytes()).hexdigest()
        if actual != expected:
            mismatches.append(f"changed: {relative}")
        checked += 1

    if mismatches:
        return Result(
            "manifest",
            "design package integrity",
            Status.FAIL,
            "design package changed without refreshing MANIFEST.sha256 (or unintended edit): "
            + "; ".join(mismatches[:10]),
        )

    return Result("manifest", "design package integrity", Status.PASS,
                  f"{checked} design-package entries verified",
                  "python3 scripts/do-prechecks.py")


def blank_fenced_code(text: str) -> str:
    """Replace fenced code blocks with blank lines, preserving offsets and lines.

    Markdown inside a ``` fence is example text, not a document link. Scanning it
    as if it were prose reports broken links for snippets intended to be pasted
    into a different directory. Fences are blanked rather than removed so that
    reported line numbers stay accurate.
    """
    lines = text.split("\n")
    in_fence = False
    fence_marker = ""
    for index, line in enumerate(lines):
        stripped = line.strip()
        if in_fence:
            if stripped.startswith(fence_marker):
                in_fence = False
            lines[index] = ""
            continue
        if stripped.startswith("```") or stripped.startswith("~~~"):
            fence_marker = stripped[:3]
            in_fence = True
            lines[index] = ""
    return "\n".join(lines)


def check_documentation_links(ctx: Context) -> Result:
    """Relative Markdown links must resolve to real files."""
    link_pattern = re.compile(r"\[[^\]]*\]\((?P<target>[^)\s]+)")
    broken: list[str] = []
    documents = 0

    for path in iter_files(DOC_SCAN_ROOTS, (".md",)):
        documents += 1
        text = path.read_text(encoding="utf-8", errors="replace")
        scannable = blank_fenced_code(text)
        for match in link_pattern.finditer(scannable):
            target = match.group("target")
            if target.startswith(("http://", "https://", "mailto:", "#", "/")):
                continue
            file_part = target.split("#", 1)[0]
            if not file_part:
                continue
            resolved = (path.parent / file_part).resolve()
            if not resolved.exists():
                line = scannable.count("\n", 0, match.start()) + 1
                broken.append(f"{path.relative_to(REPO_ROOT)}:{line} -> {target}")

    if broken:
        return Result("docs", "documentation links", Status.FAIL,
                      "broken relative link(s): " + "; ".join(broken[:10]))
    return Result("docs", "documentation links", Status.PASS,
                  f"{documents} Markdown document(s), relative links resolve "
                  f"(anchors and external URLs are not fetched)")


def check_formatting(ctx: Context) -> Result:
    """rustfmt must report no diffs."""
    args = ["cargo", "fmt", "--all", "--", "--check"]
    code, out = ctx.run(args)
    if code is None:
        return Result("fmt", "formatting", Status.FAIL, out, command_text(args))
    if code != 0:
        return Result("fmt", "formatting", Status.FAIL,
                      "formatting differs; run `make fmt` and review the diff",
                      command_text(args), out)
    return Result("fmt", "formatting", Status.PASS, "rustfmt reports no changes",
                  command_text(args))


def check_clippy(ctx: Context) -> Result:
    """Clippy must produce no warnings on any target."""
    args = ["cargo", "clippy", "--workspace", "--locked", "--all-targets",
            "--all-features", "--", "-D", "warnings"]
    code, out = ctx.run(args)
    if code is None:
        return Result("clippy", "lints", Status.FAIL, out, command_text(args))
    if code != 0:
        return Result("clippy", "lints", Status.FAIL,
                      "clippy warnings are errors; fix the lint or justify an allow with a comment",
                      command_text(args), out)
    return Result("clippy", "lints", Status.PASS,
                  "no warnings in any workspace member, library, binary or test",
                  command_text(args))


def check_build(ctx: Context) -> Result:
    """Every target must compile and link."""
    args = ["cargo", "build", "--workspace", "--locked", "--all-targets"]
    code, out = ctx.run(args)
    if code is None:
        return Result("build", "build", Status.FAIL, out, command_text(args))
    if code != 0:
        return Result("build", "build", Status.FAIL, "build failed",
                      command_text(args), out)
    return Result("build", "build", Status.PASS,
                  "all workspace targets build from the locked graph", command_text(args))


def test_command(ctx: Context, extra: list[str]) -> list[str]:
    """Build the locked test invocation, preferring nextest when installed."""
    runner = ["cargo", "nextest", "run"] if ctx.nextest else ["cargo", "test"]
    return [*runner, "--locked", *extra]


def run_test(ctx: Context, name: str, title: str, extra: list[str]) -> Result:
    """Run one test target and summarise its outcome."""
    args = test_command(ctx, extra)
    started = time.monotonic()
    code, out = ctx.run(args)
    seconds = time.monotonic() - started
    if code is None:
        return Result(name, title, Status.FAIL, out, command_text(args), seconds=seconds)
    if code != 0:
        return Result(name, title, Status.FAIL, "test failure", command_text(args), out, seconds)

    summary = ""
    for line in out.splitlines():
        stripped = line.strip()
        if "Summary [" in stripped or stripped.startswith("test result:"):
            summary = stripped
    # A required suite that runs nothing is not a pass. nextest and cargo test
    # both report "0 tests run" / "0 passed"; ignore-filtered outcomes are caught
    # by the same rule because the executed count stays zero.
    if " 0 tests run" in summary or summary.startswith("test result: ok. 0 passed"):
        return Result(name, title, Status.FAIL,
                      "suite executed no tests; empty/ignored required coverage is not a pass",
                      command_text(args), out, seconds=seconds)
    return Result(
        name, title, Status.PASS, summary or "tests passed", command_text(args), seconds=seconds
    )


def check_unit_tests(ctx: Context) -> Result:
    return run_test(ctx, "unit", "workspace unit tests", ["--workspace", "--lib", "--bins"])


def check_doctests(ctx: Context) -> Result:
    args = ["cargo", "test", "--workspace", "--locked", "--doc"]
    code, out = ctx.run(args)
    if code is None:
        return Result("doctests", "documentation tests", Status.FAIL, out, command_text(args))
    if code != 0:
        return Result("doctests", "documentation tests", Status.FAIL,
                      "doctest failure", command_text(args), out)
    passed_count = 0
    for line in out.splitlines():
        if line.startswith("test result:"):
            match = re.search(r"(\d+) passed", line)
            if match:
                passed_count += int(match.group(1))
    if passed_count == 0:
        return Result("doctests", "documentation tests", Status.FAIL,
                      "the workspace executed no doctests; the documented example is required",
                      command_text(args), out)
    return Result("doctests", "documentation tests", Status.PASS,
                  f"{passed_count} doctest(s) passed; nextest does not run doctests, so this "
                  "stays a separate check",
                  command_text(args))


def check_deny_policy(ctx: Context) -> Result:
    """cargo-deny licences, bans and registry sources."""
    if not (REPO_ROOT / "deny.toml").exists():
        return Result("deny", "dependency policy", Status.FAIL,
                      "deny.toml is missing; dependency/licence policy is not enforced")

    if not ctx.cargo_deny:
        status = Status.WARN if ctx.allow_missing_tools else Status.FAIL
        return Result(
            "deny",
            "dependency policy",
            status,
            "cargo-deny is not installed; run `cargo install cargo-deny --locked` "
            "(ENG-05 licence review cannot be verified without it)",
        )

    args = ["cargo", "deny", "--all-features", "check", "licenses", "bans", "sources"]
    code, out = ctx.run(args)
    if code is None:
        return Result("deny", "dependency policy", Status.FAIL, out, command_text(args))
    if code != 0:
        return Result(
            "deny",
            "dependency policy",
            Status.FAIL,
            "licence/ban/source policy violated; replace the dependency or record the decision "
            "in deny.toml and design/ (do not add a blanket exemption)",
            command_text(args),
            out,
        )
    return Result("deny", "dependency policy", Status.PASS,
                  "licences, bans and sources OK", command_text(args))


def _read_only_cargo_home_note(cargo_home: Path) -> str | None:
    """Describe why `cargo-deny` cannot lock its advisory database, if so.

    `cargo-deny` takes an exclusive lock on `<CARGO_HOME>/advisory-dbs/db.lock`.
    A read-only CARGO_HOME (common in sandboxed or mounted-home environments)
    otherwise fails the advisory check for an environmental reason even though
    the database itself is readable. Only an actual failed write probe triggers
    the workaround, so an ordinary writable home is untouched.
    """
    probe = cargo_home / f".melodee-write-probe-{os.getpid()}"
    try:
        probe.write_text("", encoding="utf-8")
    except OSError:
        return (
            f"CARGO_HOME {cargo_home} is read-only; cargo-deny needs a writable "
            "advisory lock file"
        )
    finally:
        with contextlib.suppress(OSError):
            probe.unlink()
    return None


def _writable_advisory_overlay(cargo_home: Path) -> Path:
    """A temporary CARGO_HOME whose advisory database can take its lock.

    Every cargo-home entry is linked to the real one so registry/cache resolution
    is unchanged. The advisory database directory is recreated with a writable
    `db.lock` next to symlinked database checkouts, so no multi-megabyte copy is
    made and the real cache is never modified.
    """
    overlay = Path(tempfile.mkdtemp(prefix="melodee-cargo-home-"))
    for entry in sorted(cargo_home.iterdir()):
        if entry.name in {"advisory-dbs", ".package-cache"}:
            continue
        target = overlay / entry.name
        try:
            target.symlink_to(entry, target_is_directory=entry.is_dir())
        except OSError:  # pragma: no cover - defensive
            continue
    advisory_source = cargo_home / "advisory-dbs"
    advisory_target = overlay / "advisory-dbs"
    if advisory_source.is_dir():
        # Copy rather than link: cargo-deny updates the checkout in place, so a
        # symlink to the read-only cache would fail the same way. The database is
        # tens of megabytes, which is cheap for one gate run and never touches
        # the real cache.
        shutil.copytree(advisory_source, advisory_target, symlinks=False)
    else:
        advisory_target.mkdir()
    (advisory_target / "db.lock").touch()
    return overlay


def check_advisories(ctx: Context) -> Result:
    """RustSec advisories, kept separate because they need a network database."""
    args = ["cargo", "deny", "--all-features", "check", "advisories"]
    if not ctx.cargo_deny:
        status = Status.WARN if ctx.allow_missing_tools else Status.FAIL
        return Result("advisories", "RustSec advisories", status,
                      "cargo-deny is not installed; advisories are unchecked", command_text(args))

    cargo_home = Path(os.environ.get("CARGO_HOME") or Path.home() / ".cargo")
    overlay_note = _read_only_cargo_home_note(cargo_home)
    overlay: Path | None = None
    extra_env: dict[str, str] | None = None
    if overlay_note is not None:
        try:
            overlay = _writable_advisory_overlay(cargo_home)
            extra_env = {"CARGO_HOME": str(overlay)}
        except OSError as error:  # pragma: no cover - defensive
            return Result("advisories", "RustSec advisories", Status.FAIL,
                          f"{overlay_note}; could not create a writable overlay: {error}")

    started = time.monotonic()
    attempts = 0
    last_output = ""
    try:
        while attempts < 3:
            attempts += 1
            code, out = ctx.run(args, timeout=ADVISORIES_TIMEOUT_SECONDS, extra_env=extra_env)
            last_output = out
            if code == 0:
                seconds = time.monotonic() - started
                detail_suffix = (
                    "" if overlay_note is None
                    else f" ({overlay_note}; used a temporary writable overlay)"
                )
                return Result("advisories", "RustSec advisories", Status.PASS,
                              f"no known advisories for resolved crates{detail_suffix}"
                              + (f" after {attempts} attempt(s)" if attempts > 1 else ""),
                              command_text(args), seconds=seconds)
            # A confirmed advisory or yanked crate is never retried.
            if ADVISORY_CONFIRMED_HINTS.search(out):
                seconds = time.monotonic() - started
                return Result("advisories", "RustSec advisories", Status.FAIL,
                              "a known advisory or yanked crate affects a resolved crate",
                              command_text(args), out, seconds)
            if not (code is None or NETWORK_HINTS.search(out)):
                break
            if attempts < 3:
                time.sleep(2 ** (attempts - 1))
    finally:
        if overlay is not None:
            shutil.rmtree(overlay, ignore_errors=True)
    seconds = time.monotonic() - started
    if ctx.allow_offline:
        return Result("advisories", "RustSec advisories", Status.SKIP,
                      "advisory database unreachable (offline run); rerun with network "
                      "before release", command_text(args), seconds=seconds)
    transient = code is None or bool(NETWORK_HINTS.search(last_output))
    return Result(
        "advisories", "RustSec advisories", Status.FAIL,
        ("cannot reach the RustSec database after 3 attempts; the mandatory security "
         "verdict has no current advisory coverage" if transient
         else "the advisory tool failed for a non-network reason; the mandatory security "
              "verdict cannot be given"),
        command_text(args), last_output, seconds)


# --------------------------------------------------------------------------- #
# Orchestration
# --------------------------------------------------------------------------- #

FAST_CHECKS = (
    "toolchain",
    "lockfile",
    "version",
    "release-workflow",
    "release-metadata",
    "hygiene",
    "python-lint",
    "fmt",
    "clippy",
    "unit",
)

CHECK_NAMES = (
    "toolchain",
    "lockfile",
    "manifest",
    "docs",
    "openapi",
    "version",
    "release-workflow",
    "release-metadata",
    "hygiene",
    "database-rule",
    "migrations",
    "layering",
    "fmt",
    "clippy",
    "build",
    "unit",
    "doctests",
    "python-lint",
    "suites",
    "deny",
    "advisories",
    *(f"suite:{name}" for name, _kind, _purpose in EXPECTED_SUITES),
)

CheckRunner = Callable[[Context], Result]
Step = tuple[str, CheckRunner]


def probe_environment(ctx: Context) -> tuple[dict[str, str], list[str]]:
    """Collect the evidence header printed with every run."""
    notes: list[str] = []

    code, out = ctx.run(["git", "rev-parse", "--short", "HEAD"])
    _code_b, out_b = ctx.run(["git", "rev-parse", "--abbrev-ref", "HEAD"])
    if code == 0:
        branch = out_b.strip()
        rev = out.strip()
        code_s, out_s = ctx.run(["git", "status", "--porcelain"])
        dirty = len([line for line in out_s.splitlines() if line.strip()]) if code_s == 0 else 0
        git_state = f"{branch} @ {rev}" + (f" (+{dirty} uncommitted)" if dirty else " (clean)")
    else:
        git_state = "not a git repository (commit is performed by the repository server)"
        notes.append("git metadata unavailable; filesystem state is authoritative for this gate")

    if ctx.nextest:
        code, out = ctx.run(["cargo", "nextest", "--version"])
        ctx.tool_notes["nextest"] = compact_tool_version(out) if code == 0 else "unknown"
    else:
        ctx.tool_notes["nextest"] = "absent (falling back to cargo test)"
    if ctx.cargo_deny:
        code, out = ctx.run(["cargo", "deny", "--version"])
        ctx.tool_notes["cargo-deny"] = compact_tool_version(out) if code == 0 else "unknown"
    else:
        ctx.tool_notes["cargo-deny"] = "absent"

    header = {
        "repository": str(REPO_ROOT),
        "git": git_state,
        "compiler": f"{ctx.rustc_version or 'unknown'} (pinned {ctx.pinned_channel or 'unknown'})",
        "tools": f"{ctx.cargo_version or 'cargo unknown'} · "
                 f"nextest {ctx.tool_notes['nextest']} · "
                 f"cargo-deny {ctx.tool_notes['cargo-deny']}",
        "platform": f"{sys.platform} · Python {sys.version.split()[0]}",
    }
    return header, notes


CHECK_SEQUENCE: tuple[Step, ...] = (
    # Cheap repository checks first: they catch wrong-compiler, stale-lockfile,
    # unauthorised design edits and hygiene problems before paying for a compile.
    ("toolchain", check_toolchain),
    ("lockfile", check_lockfile),
    ("docs", check_documentation_links),
    ("openapi", check_openapi_contract),
    ("version", check_version_consistency),
    ("release-workflow", check_release_workflow),
    ("release-metadata", check_release_metadata),
    ("hygiene", check_repository_hygiene),
    ("database-rule", check_no_binary_database_columns),
    ("migrations", check_migration_wiring),
    ("layering", check_domain_layering),
    ("python-lint", check_python_lint),
    ("fmt", check_formatting),
    ("clippy", check_clippy),
    ("build", check_build),
    ("unit", check_unit_tests),
    ("doctests", check_doctests),
)


def _suite_step(name: str, purpose: str) -> Step:
    """A step that runs one suite, in the root package or a workspace member."""

    def runner(ctx: Context) -> Result:
        extra = SUITE_MEMBERS.get(name, (None, ["--test", name]))[1]
        return run_test(ctx, f"suite:{name}", f"suite: {purpose}", extra)

    return f"suite:{name}", runner


def _skipped_step(name: str, purpose: str) -> Step:
    """A step for an announced suite that does not exist yet."""

    def runner(_ctx: Context) -> Result:
        return Result(f"suite:{name}", f"suite: {purpose}", Status.SKIP,
                      f"not implemented yet; owed by {purpose}")

    return f"suite:{name}", runner


def _unconfigured_step(name: str, purpose: str, variable: str) -> Step:
    """A suite that exists but needs an external, disposable service."""

    def runner(_ctx: Context) -> Result:
        return Result(f"suite:{name}", f"suite: {purpose}", Status.SKIP,
                      f"suite is implemented but {variable} is not set; run `make test-{name}` "
                      f"for an isolated disposable service. This is a coverage gap, not a pass.")

    return f"suite:{name}", runner


def _missing_step(name: str, purpose: str) -> Step:
    """A required suite that has disappeared: this is a regression, not a skip."""

    def runner(_ctx: Context) -> Result:
        return Result(f"suite:{name}", f"suite: {purpose}", Status.FAIL,
                      f"tests/{name}.rs is missing but this suite is required; restoring it is "
                      f"part of the change, not an optional skip")

    return f"suite:{name}", runner


def plan_suite_steps() -> list[Step]:
    """Every expected suite, plus any extra `tests/*.rs` target that appears."""
    tests_dir = REPO_ROOT / "tests"
    present = {path.stem for path in tests_dir.glob("*.rs")} if tests_dir.is_dir() else set()
    for name, (relative, _args) in SUITE_MEMBERS.items():
        if (REPO_ROOT / relative).is_file():
            present.add(name)
    expected = {name for name, _kind, _purpose in EXPECTED_SUITES}

    steps: list[Step] = []
    for name, kind, purpose in EXPECTED_SUITES:
        required_env = SUITE_REQUIRED_ENV.get(name)
        if name in present and required_env and not os.environ.get(required_env):
            steps.append(_unconfigured_step(name, purpose, required_env))
        elif name in present:
            steps.append(_suite_step(name, purpose))
        elif kind == "required":
            steps.append(_missing_step(name, purpose))
        else:
            steps.append(_skipped_step(name, purpose))
    for name in sorted(present - expected):
        steps.append(_suite_step(name, f"{name} (discovered)"))
    return steps


def build_steps() -> list[Step]:
    """The full ordered plan, so progress can show `n/total` from the start."""
    return [
        *CHECK_SEQUENCE,
        *plan_suite_steps(),
        ("deny", check_deny_policy),
        ("advisories", check_advisories),
    ]


def select_steps(ctx: Context, args: argparse.Namespace) -> list[Step]:
    """Apply `--only` / `--fast` filtering to the plan."""
    steps = build_steps()
    if args.only:
        wanted: set[str] | None = set(args.only)
    elif ctx.fast:
        wanted = set(FAST_CHECKS)
    else:
        wanted = None
    if wanted is None:
        return steps
    return [
        (name, runner)
        for name, runner in steps
        if name in wanted or (name.startswith("suite:") and "suites" in wanted)
    ]


def execute(ctx: Context, steps: list[Step], reporter: Reporter) -> list[Result]:
    """Run the plan, streaming each check's progress and result."""
    results: list[Result] = []
    for index, (name, runner) in enumerate(steps, start=1):
        reporter.begin(index, name)
        ctx.on_progress = reporter.tick
        ctx.on_line = reporter.echo if reporter.verbose else None

        started = time.monotonic()
        try:
            result = runner(ctx)
        except Exception as error:
            result = Result(name, name, Status.FAIL, f"check crashed: {error!r}")
        result.seconds = max(time.monotonic() - started, result.seconds)

        ctx.on_progress = None
        ctx.on_line = None
        results.append(result)
        reporter.end(result)
    return results


def render_summary(
    results: list[Result],
    ctx: Context,
    elapsed: float,
    fast: bool,
    filtered: bool = False,
) -> int:
    """Print the closing totals, gaps and verdict; return the process exit code."""
    counts = {status: 0 for status in Status}
    for result in results:
        counts[result.status] += 1

    failures = [result for result in results if result.status == Status.FAIL]
    gaps = [result for result in results if result.status == Status.SKIP]
    warnings = [result for result in results if result.status == Status.WARN]

    if failures:
        print()
        print(paint("Failing check output", BOLD, ctx.color))
        for result in failures:
            print()
            print(f"--- {result.name}: {result.detail}")
            if result.command:
                print(f"    command: {result.command}")
            if result.output:
                for line in tail(result.output).splitlines():
                    print(f"    {line}")

    print()
    print("-" * 96)
    print(
        f"{len(results)} checks: "
        f"{counts[Status.PASS]} passed, {counts[Status.FAIL]} failed, "
        f"{counts[Status.SKIP]} skipped, {counts[Status.WARN]} warnings   "
        f"total {elapsed:.1f}s (compile time included)"
    )

    if gaps:
        print("Coverage gaps (not passes):")
        for gap in gaps:
            print(f"  - {gap.name}: {gap.detail}")
    if warnings:
        print("Warnings:")
        for warning in warnings:
            print(f"  - {warning.name}: {warning.detail}")

    print()
    print(paint("Not proven by this gate:", BOLD, ctx.color),
          "deterministic suites cannot prove a real corpus, NAS/mount semantics, external")
    print("providers/clients, production restore, hosted CI or sustained production scale.")
    print("Those remain explicit qualification gates; this verdict is automated evidence only.")

    if failures:
        print()
        print(paint("RESULT: FAIL", COLORS[Status.FAIL], ctx.color),
              "— do not report the change as complete. Fix the failures, or record an "
              "explicit blocker in design/ and report it.")
        return 1

    if fast:
        print()
        print(paint("RESULT: FAST PASS", COLORS[Status.SKIP], ctx.color),
              "— only the quick subset ran; this is not the pre-commit gate.")
        return 0

    if filtered:
        print()
        print(paint("RESULT: FILTERED PASS", COLORS[Status.SKIP], ctx.color),
              f"— only {len(results)} selected check(s) ran; this is not the completion gate.")
        return 0

    if gaps:
        print()
        print(paint("RESULT: PASS (with gaps)", COLORS[Status.WARN], ctx.color),
              f"— every executed check passed; {len(gaps)} check(s) skipped. "
              "Claim only the scope that was verified.")
        return 0

    print()
    print(paint("RESULT: PASS", COLORS[Status.PASS], ctx.color),
          "— all checks executed and passed. Evidence for repository-server review; "
          "no commit, publish or deploy authorization is implied.")
    return 0


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(
        prog="do-prechecks.py",
        formatter_class=argparse.RawDescriptionHelpFormatter,
        description=(
            "Run every Melodee quality check before a commit. Commits are performed by the "
            "repository server; this gate runs first and its verdict is the completion evidence."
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
                        help="downgrade an unreachable RustSec database to an explicit gap")
    parser.add_argument("--allow-missing-tools", action="store_true",
                        help="downgrade a missing cargo-deny to a warning instead of a failure")
    return parser


def list_checks() -> None:
    print("Checks run by scripts/do-prechecks.py (in order):\n")
    rows = [
        ("toolchain", "compiler matches rust-toolchain.toml; clippy/rustfmt present"),
        ("lockfile", "Cargo.lock exists, is non-empty and matches Cargo.toml"),
        ("docs", "relative Markdown links resolve"),
        ("openapi", "published OpenAPI 3.1 artifact versions/operations/refs/parameters validate"),
        ("version", "VERSION matches Cargo, Cargo.lock, OpenAPI, provenance and derived docs"),
        ("hygiene", "no .env, no credential material, no unexpected binary files"),
        ("database-rule", "no BYTEA/BLOB/large-object columns in SQL"),
        ("migrations", "every forward migration is embedded by the runner, in order"),
        ("layering", "domain crates resolve no web/runtime/database dependency"),
        ("python-lint", "ruff lint of scripts/ (SKIP when ruff is not installed)"),
        ("fmt", "cargo fmt --all -- --check"),
        ("clippy", "cargo clippy --all-targets --all-features -- -D warnings"),
        ("build", "cargo build --all-targets"),
        ("unit", "unit tests (--lib --bins)"),
        ("doctests", "cargo test --doc"),
        ("suite:<name>", "each expected tests/<name>.rs suite; missing 'required' suite fails"),
        ("deny", "cargo deny check licenses bans sources"),
        ("advisories", "cargo deny check advisories (needs the RustSec database)"),
    ]
    for name, description in rows:
        print(f"  {name:<15} {description}")
    print("\nPlanned suites reported as gaps until implemented: "
          + ", ".join(name for name, kind, _ in EXPECTED_SUITES if kind == "planned"))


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

    if not (REPO_ROOT / "Cargo.toml").exists():
        print(f"do-prechecks: {REPO_ROOT} does not contain Cargo.toml; run from the repository",
              file=sys.stderr)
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
        color=color,
        nextest=shutil.which("cargo-nextest") is not None,
        cargo_deny=shutil.which("cargo-deny") is not None,
    )

    started = time.monotonic()
    try:
        probe_toolchain(ctx)
        steps = select_steps(ctx, args)
        if not steps:
            print("do-prechecks: no checks selected; refusing to report a verdict",
                  file=sys.stderr)
            return 2

        # With --json the machine-readable payload owns stdout, so progress
        # streams to stderr and the live line is disabled.
        out = sys.stderr if args.json else sys.stdout
        reporter = Reporter(
            out,
            interactive=color and not args.json,
            color=color,
            verbose=args.verbose,
            total=len(steps),
            width=max(len(name) for name, _runner in steps),
        )
        header, notes = probe_environment(ctx)
        reporter.header(header, notes, fast=ctx.fast)
        results = execute(ctx, steps, reporter)
    except KeyboardInterrupt:
        print("\ndo-prechecks: interrupted", file=sys.stderr)
        return 130

    elapsed = time.monotonic() - started
    failures = [result for result in results if result.status == Status.FAIL]
    filtered = bool(args.only)
    full_gate = not ctx.fast and not filtered
    mode = "fail" if failures else ("fast" if ctx.fast else ("filtered" if filtered else "full"))

    if args.json or args.report:
        payload = {
            # `result` alone is never completion evidence: `mode`, `full_gate`,
            # the selected check names and reduced-coverage flags must be read.
            "result": "fail" if failures else "pass",
            "mode": mode,
            "full_gate": full_gate,
            "completion_eligible": full_gate and not failures,
            "selected_checks": [name for name, _runner in steps],
            "reduced_coverage": bool(ctx.allow_offline or ctx.allow_missing_tools),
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
            "coverage_gaps": [r.name for r in results if r.status == Status.SKIP],
            "environment": header,
        }
        rendered = json.dumps(payload, indent=2)
        if args.report:
            report_path = Path(args.report)
            if not report_path.is_absolute():
                report_path = REPO_ROOT / report_path
            report_path.parent.mkdir(parents=True, exist_ok=True)
            report_path.write_text(rendered + "\n", encoding="utf-8")
        if args.json:
            print(rendered)
            return 1 if failures else 0

    return render_summary(results, ctx, elapsed, ctx.fast, filtered)


if __name__ == "__main__":
    sys.exit(main())
