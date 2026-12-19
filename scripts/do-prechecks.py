#!/usr/bin/env python3
"""Root quality gate for the consolidated Melodee repository.

The root gate runs the distribution checks and then each component's own gate in
its own directory. It does not re-implement, weaken or summarise them: a
component gate failure is a root gate failure, and a skipped check inside a
component gate keeps its component verdict.

    python3 scripts/do-prechecks.py                      # distribution checks only
    python3 scripts/do-prechecks.py --components         # + every component gate
    python3 scripts/do-prechecks.py --ci --components --require-compose --require-nginx

    make check        # local pre-commit gate
    make check-ci     # strict aggregate gate (forwards --ci; coverage gaps fail)

The API gate is run inside its disposable-database harness (`scripts/dev-db.sh
exec`) whenever `initdb` is available or MELODEE_TEST_DATABASE_URL points at a
disposable server, so a root run executes the database-backed suites like the
component's own documented entry point does. Without a harness the suites
report coverage gaps; the root gate then says so in a coverage rollup, and
--ci treats any rollup gap as a failure. Hosted CI runs the per-component
workflows (with services) plus this repository's distribution checks.

Interactive terminals get live per-step progress (spinners, file and test
counters) when `rich` is installed (requirements-dev.txt); piped and CI
output stays plain text, byte-for-byte the same log.
"""
import argparse
import concurrent.futures
import contextlib
import os
import re
import shutil
import subprocess
import sys
import threading

import system

ROOT = system.ROOT

# component -> (directory, gate command, fast command). `--ci` is forwarded to
# components whose gate supports it. A component without a reduced command runs
# its real gate in both modes: there is no invented "fast" shortcut.
COMPONENT_GATES = {
    "api": ("api", ["python3", "scripts/do-prechecks.py"], ["python3", "scripts/do-prechecks.py", "--fast"]),
    "admin-ui": ("admin-ui", ["python3", "scripts/do-prechecks.py", "--skip-e2e"],
                 ["python3", "scripts/do-prechecks.py", "--fast"]),
    "auth-ui": ("auth-ui", ["npm", "run", "gate"], ["npm", "run", "gate"]),
    "cli": ("cli", ["python3", "scripts/do-prechecks.py"], ["python3", "scripts/do-prechecks.py"]),
}
CI_AWARE = {"api", "admin-ui"}


SHELL_LINT_ALWAYS = ("melodee", "scripts/dev", ".githooks/pre-commit")

try:  # optional interactive dependency; plain and CI logs never require it
    from rich.console import Console
    from rich.progress import BarColumn, MofNCompleteColumn, Progress, SpinnerColumn, TextColumn, TimeElapsedColumn
    _HAVE_RICH = True
except ImportError:
    _HAVE_RICH = False


class _TaskHandle:
    """Live task handle yielded by GateProgress.task(); a no-op without a live bar."""

    def __init__(self, live, task_id):
        self._live, self._id = live, task_id

    def advance(self, n=1):
        if self._live is not None:
            self._live.advance(self._id, n)

    def close(self, ok=True, note="FAILED"):
        if self._live is None:
            return
        task = self._live.tasks[self._id]
        total = task.total if task.total is not None else max(task.completed, 1)
        description = task.description + (f" [red]{note}[/]" if not ok else "")
        self._live.update(self._id, description=description, total=total, completed=total)


class GateProgress:
    """rich live progress on an interactive terminal; a silent no-op otherwise.

    Piped and CI output stays plain text. When active, gate messages route
    through the same rich console so output never tears the live display, and
    every finished step remains in the scrollback as a task line.
    """

    def __init__(self):
        self.active = _HAVE_RICH and sys.stdout.isatty()
        self.console = Console() if self.active else None
        self._live = None

    def __enter__(self):
        if self.active:
            self._live = Progress(SpinnerColumn(finished_text="[green]\u2713[/]"),
                                  TextColumn("[bold]{task.description}"),
                                  BarColumn(bar_width=24), MofNCompleteColumn(),
                                  TimeElapsedColumn(), console=self.console)
            self._live.start()
        return self

    def __exit__(self, *exc_info):
        if self._live is not None:
            self._live.stop()
            self._live = None
        return False

    def print(self, message=""):
        if self.active:
            self.console.print(message, markup=False, highlight=False, soft_wrap=True)
        elif message:
            print(message)

    @contextlib.contextmanager
    def task(self, description, total=None):
        handle = (_TaskHandle(self._live, self._live.add_task(description, total=total))
                  if self._live is not None else _TaskHandle(None, None))
        try:
            yield handle
        except BaseException:
            handle.close(ok=False)
            raise
        else:
            handle.close()


PROGRESS = GateProgress()

# Git exports repository-location variables to hooks (`GIT_DIR`, `GIT_INDEX_FILE`,
# …). A hook that runs this gate with those inherited makes every nested `git`
# command — including the tests that build temporary repositories — operate on the
# outer repository instead. That is how a pre-commit run once rewrote the outer
# HEAD. Child processes get the environment with these stripped so they can only
# find a repository through their own working directory.
GIT_LOCATION_ENV = (
    "GIT_DIR", "GIT_WORK_TREE", "GIT_INDEX_FILE", "GIT_OBJECT_DIRECTORY",
    "GIT_ALTERNATE_OBJECT_DIRECTORIES", "GIT_COMMON_DIR", "GIT_NAMESPACE",
    "GIT_PREFIX", "GIT_SHALLOW_FILE", "GIT_GRAFT_FILE", "GIT_CEILING_DIRECTORIES",
    "GIT_DISCOVERY_ACROSS_FILESYSTEM", "GIT_IMPLICIT_WORK_TREE", "GIT_SUPER_PREFIX",
    "GIT_QUARANTINE_PATH",
)


def sanitized_env(base=None):
    """Environment for child processes with repository-location variables removed."""
    env = dict(os.environ if base is None else base)
    for key in GIT_LOCATION_ENV:
        env.pop(key, None)
    return env


def run_captured(description, command, cwd=None, env=None):
    """Run one gate subprocess as a single live task, then replay its output.

    Child processes inherit the capture pipe, so their PASS/FAIL lines reach
    the log exactly once and stay ordered against the live display.
    """
    with PROGRESS.task(description) as task:
        completed = subprocess.run(command, cwd=cwd or ROOT, env=sanitized_env(env),
                                   capture_output=True, text=True, errors="replace")
        output = ((completed.stdout or "") + (completed.stderr or "")).rstrip("\n")
        task.close(ok=completed.returncode == 0)
    if output:
        PROGRESS.print(output)
    return completed.returncode


def tracked_files(root, patterns=()):
    """Every git-tracked path under `root` (NUL-safe); patterns filter by glob."""
    command = ["git", "-C", str(root), "ls-files", "-z", *patterns]
    completed = subprocess.run(command, capture_output=True, text=True, check=False)
    if completed.returncode != 0:
        raise RuntimeError(f"git ls-files failed: {completed.stderr.strip()}")
    return sorted(name for name in completed.stdout.split("\0") if name)


def shell_lint_targets(root):
    """Every shell entrypoint the distribution ships: launchers plus tracked *.sh."""
    return list(SHELL_LINT_ALWAYS) + [path for path in tracked_files(root, ("*.sh",))
                                      if path not in SHELL_LINT_ALWAYS]


def lint_checks() -> int:
    """Mandatory root lint: the same commands CI runs through `make lint`.

    A missing tool or a finding fails the aggregate gate; neither may be reported
    as a pass or silently skipped. Shell lint covers the distribution launchers
    and every tracked shell script, dialect taken from each shebang.
    """
    if shutil.which("ruff") is None:
        print("FAIL: ruff is not installed; root lint cannot run (install requirements-dev.txt).",
              file=sys.stderr)
        return 1
    if run_captured("ruff (Python lint)", ["ruff", "check", "scripts", "tests"]) != 0:
        print("FAIL: ruff findings in scripts/ or tests/.", file=sys.stderr)
        return 1
    if shutil.which("shellcheck") is None:
        print("FAIL: shellcheck is not installed; root shell lint cannot run.", file=sys.stderr)
        return 1
    try:
        targets = shell_lint_targets(ROOT)
    except RuntimeError as error:
        print(f"FAIL: {error}", file=sys.stderr)
        return 1
    # Severity floor: info-level advisories (SC2015, SC2317) are reported
    # inconsistently across shellcheck releases; warning-and-above findings are
    # the stable contract. gcc format keeps output compact in CI logs.
    command = ["shellcheck", "--format=gcc", "--severity=warning", *targets]
    if run_captured(f"shellcheck ({len(targets)} shell files)", command) != 0:
        print("FAIL: shellcheck findings in the distribution shell entrypoints.", file=sys.stderr)
        return 1
    print("PASS: root lint (ruff + shellcheck).")
    return 0


# High-confidence credential signatures. Deliberately narrow: a scanning gate
# that cries wolf gets disabled. The patterns are checked against tracked file
# content, so this script (the only file embedding the patterns themselves) is
# excluded by identity, not by directory.
SIGNATURE_PATTERNS = (
    re.compile(r"-----BEGIN (?:RSA |EC |DSA |OPENSSH |PGP )?PRIVATE KEY-----"),
    re.compile(r"\bAKIA[0-9A-Z]{16}\b"),
    re.compile(r"\bgh[pousr]_[A-Za-z0-9]{20,}\b"),
    re.compile(r"\bxox[baprs]-[A-Za-z0-9-]{10,}\b"),
    re.compile(r"\bAIza[0-9A-Za-z_-]{35}\b"),
)
SIGNATURE_SCAN_SELF = "scripts/do-prechecks.py"
SIGNATURE_SCAN_LIMIT = 4 * 1024 * 1024


def signature_problems(root, files, tick=None):
    """Files under `root` whose tracked content matches a credential signature."""
    problems = []
    for name in files:
        if tick is not None:
            tick()
        if name == SIGNATURE_SCAN_SELF:
            continue
        path = root / name
        try:
            data = path.read_bytes()[:SIGNATURE_SCAN_LIMIT]
        except OSError:
            continue
        if b"\x00" in data[:8192]:  # binary artifact; not a credential text scan target
            continue
        text = data.decode("utf-8", errors="replace")
        for pattern in SIGNATURE_PATTERNS:
            if pattern.search(text):
                problems.append(f"{name} matches credential pattern /{pattern.pattern[:48]}/")
                break
    return problems


def signature_scan() -> int:
    """Repository-wide credential scan over git-tracked files; finding fails."""
    try:
        files = tracked_files(ROOT)
    except RuntimeError as error:
        print(f"FAIL: {error}", file=sys.stderr)
        return 1
    with PROGRESS.task("repository secret scan", total=len(files)) as task:
        problems = signature_problems(ROOT, files, tick=task.advance)
    if problems:
        print("FAIL: credential material in tracked files: " + "; ".join(problems[:8]), file=sys.stderr)
        return 1
    print(f"PASS: repository secret scan ({len(files)} tracked files).")
    return 0


_TEST_RESULT = re.compile(r"\.\.\.\s+(?:ok|FAIL|ERROR|skipped|expected|unexpected)\b")
_TEST_RESULT_BARE = re.compile(r"ok|FAIL|ERROR|skipped|expected failure|expected success|"
                               r"unexpected success")


def _unit_test_files():
    return sorted((ROOT / "tests").glob("test_*.py"))


def _run_unit_test_file(path, env, task, lock):
    command = [sys.executable, "-m", "unittest", "-v", str(path)]
    transcript = []
    process = subprocess.Popen(command, cwd=ROOT, env=env,
                               stdout=subprocess.PIPE,
                               stderr=subprocess.STDOUT, text=True, errors="replace",
                               bufsize=1)
    assert process.stdout is not None
    for line in process.stdout:
        transcript.append(line)
        if _TEST_RESULT.search(line) or _TEST_RESULT_BARE.fullmatch(line.strip()):
            with lock:
                task.advance()
    returncode = process.wait()
    return path, returncode, "".join(transcript)


def unit_test_suite() -> int:
    """Run the distribution unit tests with a live counter; summary unless failing.

    Negative-path tests deliberately drive the gate's failure branches, so
    they emit genuine-looking "FAIL: ..." gate messages while still passing
    ("... ok"). Streamed inline those read as a failing gate; count result
    lines into the progress bar and dump the transcript verbatim only when
    the suite actually fails.
    """
    test_files = _unit_test_files()
    env = sanitized_env()
    lock = threading.Lock()
    workers = max(1, min(len(test_files), os.cpu_count() or 4))
    results = []
    with PROGRESS.task("distribution unit tests") as task:
        with concurrent.futures.ThreadPoolExecutor(max_workers=workers) as pool:
            futures = [pool.submit(_run_unit_test_file, path, env, task, lock)
                       for path in test_files]
            for future in concurrent.futures.as_completed(futures):
                results.append(future.result())
        failed = [item for item in results if item[1] != 0]
        task.close(ok=not failed)
    if failed:
        for path, _rc, transcript in sorted(failed, key=lambda item: item[0]):
            PROGRESS.print(f"=== {path.name} ===")
            PROGRESS.print(transcript.rstrip("\n"))
        print("FAIL: distribution unit tests.", file=sys.stderr)
        return 1
    total_tests = 0
    for _path, _rc, transcript in results:
        match = re.search(r"^Ran (\d+) tests?", transcript, re.MULTILINE)
        if match:
            total_tests += int(match.group(1))
    print(f"PASS: distribution unit tests ({total_tests if total_tests else 'all'} tests).")
    return 0


def adr_governance() -> int:
    """Validate the canonical ADR repository; optional Git baseline in CI.

    ADR compliance is a mandatory governance gate, not optional documentation
    tooling. ``ADR_BASELINE_REF`` (set by the distribution workflow) additionally
    enforces historical integrity against the target branch.
    """
    command = [sys.executable, str(ROOT / "scripts/adr.py"), "check"]
    baseline = os.environ.get("ADR_BASELINE_REF", "").strip()
    if baseline:
        command.extend(["--baseline-ref", baseline])
    return run_captured("ADR governance", command)


def root_checks(args: argparse.Namespace) -> int:
    system.read_lock()
    if unit_test_suite() != 0:
        return 1
    if adr_governance() != 0:
        return 1
    if lint_checks() != 0:
        return 1
    if signature_scan() != 0:
        return 1
    if run_captured("version consistency", [sys.executable, str(ROOT / "scripts/versions.py")]) != 0:
        return 1
    if run_captured("release lock verification",
                    [sys.executable, str(ROOT / "scripts/release_lock.py"), "verify"]) != 0:
        return 1
    if run_captured("OpenAPI contract drift", [sys.executable, str(ROOT / "scripts/contracts.py"),
                                               "check"]) != 0:
        return 1
    # Supply-chain gates: immutable first-party base images and pinned,
    # least-privilege GitHub Actions (PROD-25, PROD-26, PROD-27).
    if run_captured("base image pins", [sys.executable, str(ROOT / "scripts/base-images.py"),
                                        "--check"]) != 0:
        return 1
    if run_captured("GitHub Actions hardening", [sys.executable, str(ROOT / "scripts/ci-hardening.py")]) != 0:
        return 1
    if run_captured("launcher syntax", ["sh", "-n", str(ROOT / "melodee")]) != 0:
        return 1
    if shutil.which("docker") and subprocess.run(["docker", "compose", "version"], capture_output=True).returncode == 0:
        # Test rendering with syntactically valid but intentionally fictitious
        # pins. Never pull/run them; fixture values are not a release manifest.
        env = system.clean_environment()
        env.update({'COMPOSE_PROJECT_NAME': 'melodee-prechecks', 'MELODEE_HOSTNAME': 'music.example.test',
                    'MELODEE_BIND_IP': '127.0.0.1', 'MELODEE_DB_PASSWORD': 'a'*64,
                    'MELODEE_APP_DB_PASSWORD': 'b'*64,
                    'MELODEE_LIBRARY_PATH': './data/library', 'MELODEE_INBOUND_PATH': './data/inbound',
                    'MELODEE_TLS_PATH': './secrets/tls', 'MELODEE_CLI_PATH': './cli-work',
                    'MELODEE_STORAGE_GID': '1000'})
        for repo, key in system.KEYS.values():
            env[key] = repo + '@sha256:' + '0'*64
        compose_command = ['docker', 'compose', '--env-file', '/dev/null', '-f',
                           str(ROOT / 'compose.yaml'), '--profile', 'tools', 'config', '--quiet']
        if run_captured('Docker Compose interpolation', compose_command, env=env) != 0:
            return 1
        external_env = dict(env)
        external_env.update({
            'MELODEE_DATABASE_MODE': 'external',
            'MELODEE_DB_ADMIN_URL': 'postgresql://admin:example@db.example.test:5432/melodee',
            'MELODEE_DB_APP_URL': 'postgresql://app:example@db.example.test:5432/melodee',
            'MELODEE_DB_TLS_CA_PATH': './config/db',
        })
        external_command = ['docker', 'compose', '--env-file', '/dev/null',
                            '-f', str(ROOT / 'compose.yaml'),
                            '-f', str(ROOT / 'compose.external.yaml'),
                            '--profile', 'tools', 'config', '--quiet']
        if run_captured('Docker Compose external interpolation', external_command, env=external_env) != 0:
            return 1
        front_env = dict(env)
        front_env.update({'MELODEE_EDGE_MODE': 'proxy-front', 'MELODEE_EDGE_PORT': '5000'})
        front_command = ['docker', 'compose', '--env-file', '/dev/null',
                         '-f', str(ROOT / 'compose.yaml'),
                         '-f', str(ROOT / 'compose.proxy-front.yaml'),
                         '--profile', 'tools', 'config', '--quiet']
        if run_captured('Docker Compose proxy-front interpolation', front_command, env=front_env) != 0:
            return 1
        print('PASS: real Docker Compose interpolation for bundled, external and proxy-front '
              'topologies (no pull/start).')
    elif args.require_compose:
        print('FAIL: Docker Compose unavailable.', file=sys.stderr)
        return 1
    else:
        print('NOT RUN: Docker Compose unavailable. Local checks are partial.')
    extras = [sys.executable, str(ROOT / 'scripts/do-static-extras.py')]
    if args.require_nginx:
        extras.append('--require-nginx')
    if run_captured('static extras (links, headers, nginx)', extras) != 0:
        return 1
    edge = 'including edge routing' if shutil.which('nginx') and shutil.which('openssl') \
        else '(edge routing skipped: nginx/openssl unavailable)'
    print(f'PASS: distribution static/unit checks {edge}. NOT a runtime/release qualification.')
    return 0


def api_db_harness_available() -> bool:
    """True when the API gate can run with its database-backed suites active."""
    return bool(os.environ.get("MELODEE_TEST_DATABASE_URL")) or shutil.which("initdb") is not None


def component_command(name, args, harness):
    """The gate command for one component, wrapped in its own documented harness.

    The API component's documented gate entry (`make -C api prechecks`) runs the
    gate inside `scripts/dev-db.sh exec`; a root run does the same when a
    disposable database is reachable, so "every component gate" means the real
    gate — including the database-backed suites — and not a silently reduced one.
    """
    _directory, gate, fast = COMPONENT_GATES[name]
    command = list(fast if args.components_fast else gate)
    if args.ci and name in CI_AWARE:
        command.append("--ci")
    if name == "api" and harness:
        command = ["bash", "scripts/dev-db.sh", "exec", *command]
    return command


COVERAGE_GAP = re.compile(r"coverage gap", re.IGNORECASE)


def coverage_gaps(lines):
    """Component-gate output lines that announce an unexecuted check."""
    return [line.strip() for line in lines if COVERAGE_GAP.search(line)]


def run_component(command, directory):
    """Stream one component gate while keeping its output for the coverage rollup."""
    process = subprocess.Popen(command, cwd=ROOT / directory, stdout=subprocess.PIPE,
                               stderr=subprocess.STDOUT, text=True, errors="replace", bufsize=1)
    lines = []
    assert process.stdout is not None
    for line in process.stdout:
        sys.stdout.write(line)
        sys.stdout.flush()
        lines.append(line)
    return process.wait(), coverage_gaps(lines)


def component_checks(args: argparse.Namespace) -> int:
    selected = args.component or list(COMPONENT_GATES)
    harness = api_db_harness_available()
    if "api" in selected and not harness:
        message = ("API gate: no disposable database (initdb unavailable and "
                   "MELODEE_TEST_DATABASE_URL unset); the database-backed suites "
                   "will report coverage gaps")
        if args.ci:
            print(f"FAIL: {message}; --ci cannot certify reduced coverage.", file=sys.stderr)
            return 1
        print(f"NOTE: {message}.", flush=True)
    failures = []
    gaps = {}
    for name in selected:
        directory, _gate, _fast = COMPONENT_GATES[name]
        command = component_command(name, args, harness)
        print(f"\n=== component gate: {name} ({directory}) ===", flush=True)
        print("$ " + " ".join(command), flush=True)
        status, lines = run_component(command, directory)
        if lines:
            gaps[name] = lines
        if status != 0:
            failures.append(name)
    if gaps:
        print("\ncoverage rollup (unexecuted checks inside component gates):")
        for name, lines in gaps.items():
            print(f"  {name}: {len(lines)} coverage gap(s), first: {lines[0]}")
        print("  Run the component's own gate (e.g. `make -C api prechecks`) or fix the environment.")
    total = sum(len(lines) for lines in gaps.values())
    if args.ci and total:
        print(f"\nFAIL: --ci gate ran with {total} coverage gap(s); not certifiable.", file=sys.stderr)
        return 1
    if failures:
        print(f"\nFAIL: component gate failed: {', '.join(failures)}", file=sys.stderr)
        return 1
    suffix = f" ({total} coverage gap(s) reported above)" if total else ""
    print(f"\nPASS: {len(selected)} component gate(s): {', '.join(selected)}{suffix}")
    return 0


def main() -> int:
    # Line-buffer our own prints so they stay ordered against the child
    # processes' direct writes even when this gate's output is piped (CI logs).
    sys.stdout.reconfigure(line_buffering=True)
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('--require-compose', action='store_true')
    parser.add_argument('--require-nginx', action='store_true')
    parser.add_argument('--ci', action='store_true', help='CI mode; forwarded to component gates that support it')
    parser.add_argument('--components', action='store_true', help='also run every component quality gate')
    parser.add_argument('--components-fast', action='store_true', help='run component gates in fast/iteration mode')
    parser.add_argument('--component', action='append', choices=sorted(COMPONENT_GATES),
                        help='run one component gate (repeatable)')
    args = parser.parse_args()
    with PROGRESS:
        if root_checks(args) != 0:
            return 1
    # The component phase streams each gate's own progress output verbatim;
    # a live overlay would only fight it.
    if args.components or args.components_fast or args.component:
        return component_checks(args)
    return 0


if __name__ == '__main__':
    sys.exit(main())
