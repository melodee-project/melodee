#!/usr/bin/env python3
"""Starter verification: unit tests, optional real Compose render and static checks."""
import argparse
import shutil
import subprocess
import sys

import system

ROOT = system.ROOT


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--require-compose', action='store_true')
    parser.add_argument('--require-nginx', action='store_true')
    args = parser.parse_args()
    system.read_lock()
    subprocess.run([sys.executable, '-m', 'unittest', 'discover', '-s', str(ROOT / 'tests'), '-v'],
                   cwd=ROOT, check=True)
    subprocess.run(['sh', '-n', str(ROOT / 'melodee')], check=True)
    if shutil.which('docker') and subprocess.run(['docker', 'compose', 'version'], capture_output=True).returncode == 0:
        # Test rendering with syntactically valid but intentionally fictitious
        # pins. Never pull/run them; fixture values are not a release manifest.
        env = system.clean_environment()
        env.update({'COMPOSE_PROJECT_NAME': 'melodee-prechecks', 'MELODEE_HOSTNAME': 'music.example.test',
                    'MELODEE_BIND_IP': '127.0.0.1', 'MELODEE_DB_PASSWORD': 'a'*64,
                    'MELODEE_LIBRARY_PATH': './data/library', 'MELODEE_INBOUND_PATH': './data/inbound',
                    'MELODEE_TLS_PATH': './secrets/tls', 'MELODEE_CLI_PATH': './cli-work'})
        for repo, key in system.KEYS.values():
            env[key] = repo + '@sha256:' + '0'*64
        subprocess.run(['docker', 'compose', '--env-file', '/dev/null', '-f', str(ROOT / 'compose.yaml'),
                        '--profile', 'tools', 'config', '--quiet'], cwd=ROOT, env=env, check=True)
        print('PASS: real Docker Compose interpolation (no pull/start).')
    elif args.require_compose:
        print('FAIL: Docker Compose unavailable.', file=sys.stderr)
        return 1
    else:
        print('NOT RUN: Docker Compose unavailable. Local checks are partial.')
    extras = [sys.executable, str(ROOT / 'scripts/do-static-extras.py')]
    if args.require_nginx:
        extras.append('--require-nginx')
    result = subprocess.run(extras, cwd=ROOT)
    if result.returncode != 0:
        return result.returncode
    edge = 'including edge routing' if shutil.which('nginx') and shutil.which('openssl') \
        else '(edge routing skipped: nginx/openssl unavailable)'
    print(f'PASS: static/unit checks {edge}. NOT a runtime/release qualification.')
    return 0


if __name__ == '__main__':
    sys.exit(main())
