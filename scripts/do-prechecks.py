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
    make check-ci     # CI gate
"""
import argparse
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


def lint_checks() -> int:
    """Mandatory root lint: the same commands CI runs through `make lint`.

    A missing tool or a finding fails the aggregate gate; neither may be reported
    as a pass or silently skipped.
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
    if subprocess.run(["shellcheck", "-s", "sh", "melodee", ".githooks/pre-commit"], cwd=ROOT).returncode != 0:
        print("FAIL: shellcheck findings in melodee or .githooks/pre-commit.", file=sys.stderr)
        return 1
    print("PASS: root lint (ruff + shellcheck).")
    return 0


def root_checks(args: argparse.Namespace) -> int:
    system.read_lock()
    if subprocess.run([sys.executable, "-m", "unittest", "discover", "-s", str(ROOT / "tests"), "-v"],
                      cwd=ROOT).returncode != 0:
        return 1
    if lint_checks() != 0:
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


def component_checks(args: argparse.Namespace) -> int:
    selected = args.component or list(COMPONENT_GATES)
    failures = []
    for name in selected:
        directory, gate, fast = COMPONENT_GATES[name]
        command = list(fast if args.components_fast else gate)
        if args.ci and name in CI_AWARE:
            command.append("--ci")
        print(f"\n=== component gate: {name} ({directory}) ===", flush=True)
        print("$ " + " ".join(command), flush=True)
        if subprocess.run(command, cwd=ROOT / directory).returncode != 0:
            failures.append(name)
    if failures:
        print(f"\nFAIL: component gate failed: {', '.join(failures)}", file=sys.stderr)
        return 1
    print(f"\nPASS: {len(selected)} component gate(s): {', '.join(selected)}")
    return 0


def main() -> int:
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
