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
"""
import argparse
import os
import re
import shutil
import subprocess
import sys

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
    if subprocess.run(["ruff", "check", "scripts", "tests"], cwd=ROOT).returncode != 0:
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
    if subprocess.run(["shellcheck", "--format=gcc", "--severity=warning", *targets],
                      cwd=ROOT).returncode != 0:
        print("FAIL: shellcheck findings in the distribution shell entrypoints.", file=sys.stderr)
        return 1
    print("PASS: root lint (ruff + shellcheck).")
    return 0


# High-confidence credential signatures. Deliberately narrow: a scanning gate
# that cries wolf gets disabled. The patterns are checked against tracked file
# content, so this script (the only file embedding the patterns themselves) is
# excluded by identity, not by directory.
SECRET_PATTERNS = (
    re.compile(r"-----BEGIN (?:RSA |EC |DSA |OPENSSH |PGP )?PRIVATE KEY-----"),
    re.compile(r"\bAKIA[0-9A-Z]{16}\b"),
    re.compile(r"\bgh[pousr]_[A-Za-z0-9]{20,}\b"),
    re.compile(r"\bxox[baprs]-[A-Za-z0-9-]{10,}\b"),
    re.compile(r"\bAIza[0-9A-Za-z_-]{35}\b"),
)
SECRET_SCAN_SELF = "scripts/do-prechecks.py"
SECRET_SCAN_LIMIT = 4 * 1024 * 1024


def secret_problems(root, files):
    """Files under `root` whose tracked content matches a credential signature."""
    problems = []
    for name in files:
        if name == SECRET_SCAN_SELF:
            continue
        path = root / name
        try:
            data = path.read_bytes()[:SECRET_SCAN_LIMIT]
        except OSError:
            continue
        if b"\x00" in data[:8192]:  # binary artifact; not a credential text scan target
            continue
        text = data.decode("utf-8", errors="replace")
        for pattern in SECRET_PATTERNS:
            if pattern.search(text):
                problems.append(f"{name} matches credential pattern /{pattern.pattern[:48]}/")
                break
    return problems


def secret_scan() -> int:
    """Repository-wide credential scan over git-tracked files; finding fails."""
    try:
        files = tracked_files(ROOT)
    except RuntimeError as error:
        print(f"FAIL: {error}", file=sys.stderr)
        return 1
    problems = secret_problems(ROOT, files)
    if problems:
        print("FAIL: credential material in tracked files: " + "; ".join(problems[:8]), file=sys.stderr)
        return 1
    print(f"PASS: repository secret scan ({len(files)} tracked files).")
    return 0


def unit_test_suite() -> int:
    """Run the distribution unit tests, then report one summary line.

    Negative-path tests deliberately drive the gate's failure branches, so
    they emit genuine-looking "FAIL: ..." gate messages while still passing
    ("... ok"). Streamed inline those read as a failing gate; capture the
    transcript and only dump it verbatim when the suite actually fails.
    """
    completed = subprocess.run(
        [sys.executable, "-m", "unittest", "discover", "-s", str(ROOT / "tests"), "-v"],
        cwd=ROOT, capture_output=True, text=True)
    if completed.returncode != 0:
        sys.stdout.write(completed.stdout + completed.stderr)
        print("FAIL: distribution unit tests.", file=sys.stderr)
        return 1
    match = re.search(r"^Ran (\d+) tests", completed.stderr, re.MULTILINE)
    print(f"PASS: distribution unit tests ({match.group(1) if match else 'all'} tests).")
    return 0


def root_checks(args: argparse.Namespace) -> int:
    system.read_lock()
    if unit_test_suite() != 0:
        return 1
    if lint_checks() != 0:
        return 1
    if secret_scan() != 0:
        return 1
    for tool in ("scripts/versions.py", "scripts/contracts.py"):
        command = [sys.executable, str(ROOT / tool)] + (["check"] if tool.endswith("contracts.py") else [])
        if subprocess.run(command, cwd=ROOT).returncode != 0:
            return 1
    # Supply-chain gates: immutable first-party base images and pinned,
    # least-privilege GitHub Actions (PROD-25, PROD-26, PROD-27).
    if subprocess.run([sys.executable, str(ROOT / "scripts/base-images.py"), "--check"],
                      cwd=ROOT).returncode != 0:
        return 1
    if subprocess.run([sys.executable, str(ROOT / "scripts/ci-hardening.py")],
                      cwd=ROOT).returncode != 0:
        return 1
    if subprocess.run(["sh", "-n", str(ROOT / "melodee")]).returncode != 0:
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
        if subprocess.run(['docker', 'compose', '--env-file', '/dev/null', '-f', str(ROOT / 'compose.yaml'),
                           '--profile', 'tools', 'config', '--quiet'], cwd=ROOT, env=env).returncode != 0:
            return 1
        print('PASS: real Docker Compose interpolation (no pull/start).')
    elif args.require_compose:
        print('FAIL: Docker Compose unavailable.', file=sys.stderr)
        return 1
    else:
        print('NOT RUN: Docker Compose unavailable. Local checks are partial.')
    extras = [sys.executable, str(ROOT / 'scripts/do-static-extras.py')]
    if args.require_nginx:
        extras.append('--require-nginx')
    if subprocess.run(extras, cwd=ROOT).returncode != 0:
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
    if root_checks(args) != 0:
        return 1
    if args.components or args.components_fast or args.component:
        return component_checks(args)
    return 0


if __name__ == '__main__':
    sys.exit(main())
