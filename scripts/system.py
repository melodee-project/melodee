#!/usr/bin/env python3
"""Single-host distribution operator helpers; no network or Docker at import time."""
from __future__ import annotations

import argparse
import datetime as dt
import hashlib
import ipaddress
import json
import os
import re
import secrets
import stat
import subprocess
import sys
import urllib.error
import urllib.request
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
ENV = ROOT / '.env'
LOCK = ROOT / 'versions.lock.json'
KEYS = {
    'api': ('ghcr.io/melodee-project/melodee-api', 'MELODEE_API_IMAGE'),
    'admin-ui': ('ghcr.io/melodee-project/melodee-admin-ui', 'MELODEE_ADMIN_UI_IMAGE'),
    'auth-ui': ('ghcr.io/melodee-project/melodee-auth-ui', 'MELODEE_AUTH_UI_IMAGE'),
    'cli': ('ghcr.io/melodee-project/melodee-cli', 'MELODEE_CLI_IMAGE'),
    'postgres': ('docker.io/library/postgres', 'MELODEE_POSTGRES_IMAGE'),
    'proxy': ('docker.io/library/nginx', 'MELODEE_PROXY_IMAGE'),
}
SETTINGS = {'COMPOSE_PROJECT_NAME', 'MELODEE_HOSTNAME', 'MELODEE_BIND_IP', 'MELODEE_DB_PASSWORD',
            'MELODEE_LIBRARY_PATH', 'MELODEE_INBOUND_PATH', 'MELODEE_TLS_PATH', 'MELODEE_CLI_PATH'}
ENV_KEYS = SETTINGS | {v[1] for v in KEYS.values()}
HOST_RE = re.compile(r'(?=.{1,253}$)(?:[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?\.)+[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?\Z')
PATH_RE = re.compile(r'[A-Za-z0-9_./-]+\Z')
# Diagnostics and shutdown must keep working when the release lock, pins, TLS or
# storage checks are broken; only actions that create or change a deployment
# require the full qualification gate.
CONFIG_ONLY_ACTIONS = {'status', 'stop', 'smoke', 'db-backup'}
STOP_ORDER = {'proxy': 0, 'admin-ui': 1, 'auth-ui': 2, 'api': 3,
              'schema-check': 4, 'cli': 5, 'postgres': 9}


class Failure(Exception):
    """Safe operator-facing error (never include secret values)."""


def read_lock(path: Path = LOCK) -> dict:
    data = json.loads(path.read_text())
    if data.get('schema') != 1 or data.get('status') not in {'starter', 'candidate', 'qualified'}:
        raise Failure('Unsupported lock schema or status.')
    if data.get('distribution_version') != (ROOT / 'VERSION').read_text().strip():
        raise Failure('VERSION and versions.lock.json disagree.')
    if set(data.get('platforms', [])) != {'linux/amd64', 'linux/arm64'}:
        raise Failure('Expected both supported OCI platforms.')
    if set(data.get('components', {})) != set(KEYS):
        raise Failure('Component inventory does not match the distribution.')
    for name, (repo, env_key) in KEYS.items():
        item = data['components'][name]
        if item.get('repository') != repo or item.get('env') != env_key:
            raise Failure(f'Unexpected image repository or variable: {name}.')
        if not isinstance(item.get('source_version'), str) or not item['source_version']:
            raise Failure(f'Missing source version: {name}.')
        image = item.get('image')
        if image is not None and (not isinstance(image, str) or not re.fullmatch(re.escape(repo) + r'(?::[A-Za-z0-9_.-]+)?@sha256:[a-f0-9]{64}', image)):
            raise Failure(f'{name}: require the expected repository and immutable sha256 digest.')
        if image and ':latest@' in image:
            raise Failure(f'{name}: latest is prohibited.')
        if data['status'] in {'candidate', 'qualified'} and image is None:
            raise Failure(f'{name}: image is required for a candidate/qualified lock.')
    return data


def read_env(path: Path = ENV) -> dict[str, str]:
    if path.is_symlink() or not path.is_file():
        raise Failure('Missing regular .env; run configure first.')
    if stat.S_IMODE(path.stat().st_mode) & 0o077:
        raise Failure('.env must be private (chmod 600 .env).')
    values: dict[str, str] = {}
    for i, line in enumerate(path.read_text().splitlines(), 1):
        if not line.strip() or line.lstrip().startswith('#'):
            continue
        key, sep, value = line.partition('=')
        if not sep or key not in ENV_KEYS or key in values or not re.fullmatch(r'[A-Za-z0-9_./:@-]*', value):
            raise Failure(f'Invalid/duplicate .env entry on line {i}; use plain literal values.')
        values[key] = value
    if set(values) != ENV_KEYS:
        raise Failure('Missing or unexpected .env keys; compare .env.example.')
    validate_settings(values)
    return values


def complete_pins(values: dict[str, str]) -> bool:
    """True when every component image reference is populated."""
    return all(values[env_key] for _, env_key in KEYS.values())


def validate_settings(values: dict[str, str]) -> None:
    if not HOST_RE.fullmatch(values['MELODEE_HOSTNAME']):
        raise Failure('Hostname must be a lowercase DNS name, without scheme, port or path.')
    try:
        ipaddress.IPv4Address(values['MELODEE_BIND_IP'])
    except ValueError as exc:
        raise Failure('Starter supports an explicit IPv4 bind address only.') from exc
    if not re.fullmatch(r'[a-z0-9][a-z0-9_-]{0,47}', values['COMPOSE_PROJECT_NAME']):
        raise Failure('Invalid Compose project name.')
    if not re.fullmatch(r'[a-f0-9]{64}', values['MELODEE_DB_PASSWORD']):
        raise Failure('DB password must be 64 lowercase hex characters (URL-safe generated secret).')
    for key in ('MELODEE_LIBRARY_PATH', 'MELODEE_INBOUND_PATH', 'MELODEE_TLS_PATH', 'MELODEE_CLI_PATH'):
        if not PATH_RE.fullmatch(values[key]) or values[key] in {'.', '/', '..'}:
            raise Failure(f'{key}: use a simple, dedicated path without spaces or shell syntax.')
        if '..' in Path(values[key]).parts:
            raise Failure(f'{key}: parent traversal is not supported.')


def warn_non_loopback_bind(values: dict[str, str]) -> None:
    """Warn when the HTTPS edge is not loopback-only (no public exposure by default)."""
    address = ipaddress.IPv4Address(values['MELODEE_BIND_IP'])
    if not address.is_loopback:
        print(f'WARNING: MELODEE_BIND_IP={address} is not loopback; the HTTPS edge is '
              'reachable from other hosts. Restrict it with a host firewall and complete '
              'the external-exposure review before use.', file=sys.stderr)


def resolved(value: str) -> Path:
    return (ROOT / value).resolve()


def validate_paths(values: dict[str, str]) -> None:
    keys = ('MELODEE_LIBRARY_PATH', 'MELODEE_INBOUND_PATH', 'MELODEE_TLS_PATH', 'MELODEE_CLI_PATH')
    paths = [resolved(values[key]) for key in keys]
    for key, path in zip(keys, paths, strict=True):
        if not path.is_dir() or path == Path('/') or path == ROOT or path == Path.home():
            raise Failure(f'{key}: missing or unsafe directory; mount and prepare it first.')
    for i, a in enumerate(paths):
        for b in paths[i+1:]:
            if a == b or a in b.parents or b in a.parents:
                raise Failure('Library, inbound, TLS and CLI directories must not overlap.')
    tls = paths[2]
    for name in ('fullchain.pem', 'privkey.pem'):
        if not (tls / name).is_file():
            raise Failure(f'TLS file missing: {name}.')
    if stat.S_IMODE((tls / 'privkey.pem').stat().st_mode) & 0o077:
        raise Failure('TLS private key must not be group/world accessible.')
    if not os.access(tls, os.R_OK | os.X_OK):
        raise Failure('MELODEE_TLS_PATH: directory is not readable by the current operator.')
    if stat.S_IMODE(paths[3].stat().st_mode) & 0o077:
        raise Failure('CLI workspace must be private (chmod 700).')
    for key, path in (('MELODEE_LIBRARY_PATH', paths[0]), ('MELODEE_INBOUND_PATH', paths[1]),
                      ('MELODEE_CLI_PATH', paths[3])):
        if not os.access(path, os.W_OK | os.X_OK):
            raise Failure(f'{key}: directory is not writable by the current operator; '
                          'verify ownership, mount identity and permissions.')
    optional = ROOT / 'config/api.env'
    if optional.exists() and (optional.is_symlink() or not optional.is_file() or stat.S_IMODE(optional.stat().st_mode) & 0o077):
        raise Failure('Optional config/api.env must be a private regular file.')
    if optional.exists():
        # Provider inputs are explicitly allowlisted. Never enable test credentials
        # or allow an alternate DB, session origin, bind or runtime setting.
        allowed = {'MELODEE_SMTP_HOST', 'MELODEE_SMTP_PORT', 'MELODEE_SMTP_USERNAME',
                   'MELODEE_SMTP_PASSWORD', 'MELODEE_SMTP_FROM', 'MELODEE_SMTP_TLS',
                   'MELODEE_GOOGLE_CLIENT_ID', 'MELODEE_GOOGLE_CLIENT_SECRET', 'MELODEE_GOOGLE_REDIRECT_URI'}
        seen = set()
        for line in optional.read_text().splitlines():
            if not line.strip() or line.lstrip().startswith('#'):
                continue
            key, sep, _ = line.partition('=')
            if not sep or key not in allowed or key in seen:
                raise Failure('config/api.env contains an unapproved or duplicate variable.')
            seen.add(key)


def private_write(path: Path, content: str) -> None:
    fd = os.open(path, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600)
    with os.fdopen(fd, 'w') as file:
        file.write(content)


def configure(hostname: str, bind: str, project: str) -> None:
    lock = read_lock()
    values = {'COMPOSE_PROJECT_NAME': project, 'MELODEE_HOSTNAME': hostname,
              'MELODEE_BIND_IP': bind, 'MELODEE_DB_PASSWORD': secrets.token_hex(32),
              'MELODEE_LIBRARY_PATH': './data/library', 'MELODEE_INBOUND_PATH': './data/inbound',
              'MELODEE_TLS_PATH': './secrets/tls', 'MELODEE_CLI_PATH': './cli-work'}
    for item in lock['components'].values():
        values[item['env']] = item['image'] or ''
    validate_settings(values)
    if ENV.exists() or ENV.is_symlink():
        raise Failure('.env already exists. Refusing to overwrite secrets/settings.')
    for key in ('MELODEE_LIBRARY_PATH', 'MELODEE_INBOUND_PATH', 'MELODEE_TLS_PATH', 'MELODEE_CLI_PATH'):
        path = resolved(values[key])
        path.mkdir(parents=True, mode=0o700, exist_ok=True)
    private_write(ENV, '# Local private settings. Do not commit.\n' + ''.join(f'{k}={v}\n' for k, v in values.items()))
    print('Created private .env and local directory scaffolding. No containers started.')
    print('Local default paths were created under ./data, ./secrets and ./cli-work.')
    print('If you will use a NAS or another host path, edit .env and mount it on the host '
          'before preflight. Preflight refuses a missing path; it cannot detect a mount '
          'that disappeared behind an existing directory.')
    warn_non_loopback_bind(values)
    if lock['status'] == 'starter':
        print('BLOCKED: release lock has no qualified image pins. See design/STATUS.md.')
    print('Install a trusted TLS certificate, prepare storage ownership, review .env.')


def check_pins(values: dict[str, str], lock: dict, candidate: bool) -> None:
    if lock['status'] != 'qualified' and not (candidate and lock['status'] == 'candidate'):
        raise Failure('No qualified system lock. Explicit --candidate permits only a fully pinned candidate.')
    for name, item in lock['components'].items():
        if not item['image'] or values[item['env']] != item['image']:
            raise Failure(f'{name}: local pin differs from versions.lock.json; review before changing it.')


def compose_cmd(values: dict[str, str], *args: str) -> list[str]:
    return ['docker', 'compose', '--project-directory', str(ROOT), '--env-file', str(ENV),
            '-f', str(ROOT / 'compose.yaml'), '-p', values['COMPOSE_PROJECT_NAME'], *args]


def clean_environment() -> dict[str, str]:
    # Compose's shell environment overrides .env. Keep local file authoritative.
    return {k: v for k, v in os.environ.items() if k not in ENV_KEYS and not k.startswith('COMPOSE_')}


def compose(values: dict[str, str], *args: str, **kwargs):
    return subprocess.run(compose_cmd(values, *args), env=clean_environment(), cwd=ROOT, check=True, **kwargs)


def docker_output(args: list[str]) -> str:
    return subprocess.run(['docker', *args], env=clean_environment(), cwd=ROOT,
                          check=True, capture_output=True, text=True).stdout


def preflight(candidate: bool = False, docker: bool = True) -> dict[str, str]:
    lock, values = read_lock(), read_env()
    check_pins(values, lock, candidate)
    validate_paths(values)
    if docker:
        # Do not print rendered config; it contains DB credentials.
        compose(values, '--profile', 'tools', 'config', '--quiet', stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    warn_non_loopback_bind(values)
    return values


def project_resources(project: str) -> dict[str, list[str]]:
    """Existing Compose resources for this project, detected by label (not by name)."""
    label = f'label=com.docker.compose.project={project}'
    def names(args: list[str]) -> list[str]:
        return [line for line in docker_output(args).splitlines() if line]
    containers = names(['ps', '-a', '--filter', label, '--format', '{{.Names}}'])
    volumes = names(['volume', 'ls', '--filter', label, '--format', '{{.Name}}'])
    networks = names(['network', 'ls', '--filter', label, '--format', '{{.Name}}'])
    # Older or manually created volumes may not carry the Compose label.
    legacy = f'{project}_postgres-data'
    if legacy in set(names(['volume', 'ls', '--format', '{{.Name}}'])) and legacy not in volumes:
        volumes.append(legacy)
    return {'containers': containers, 'volumes': volumes, 'networks': networks}


def other_installations(project: str) -> list[str]:
    """Other Compose project names that already own a Melodee database volume."""
    suffix = '_postgres-data'
    names = docker_output(['volume', 'ls', '--format', '{{.Name}}']).splitlines()
    return sorted(name[:-len(suffix)] for name in names
                  if name.endswith(suffix) and name != project + suffix)


def install(values: dict[str, str], resume: bool = False) -> None:
    """First install or explicit resume. Never silently adopts another project's data."""
    resources = project_resources(values['COMPOSE_PROJECT_NAME'])
    present = any(resources.values())
    if present and not resume:
        found = ', '.join(sorted({*resources['containers'], *resources['volumes'], *resources['networks']}))
        raise Failure('Existing Compose resources for this project were found '
                      f'({found}). Inspect them, then use install --resume to continue '
                      'or design/STATUS.md for recovery. install never deletes or adopts data.')
    if not present:
        others = other_installations(values['COMPOSE_PROJECT_NAME'])
        if others:
            print('WARNING: Melodee database volume(s) exist for other Compose project(s): '
                  + ', '.join(others) + '. Changing COMPOSE_PROJECT_NAME does not migrate data.',
                  file=sys.stderr)
    compose(values, '--profile', 'tools', 'pull')
    compose(values, 'up', '-d', '--wait', 'postgres')
    # migrate applies pending migrations and is expected to be idempotent for a
    # partial install; --check --require-current proves the result before serve.
    compose(values, 'run', '--rm', '--no-deps', '-T', 'api', 'migrate')
    compose(values, 'run', '--rm', '--no-deps', '-T', 'api', 'migrate', '--check', '--require-current')
    compose(values, 'up', '-d')
    print('Services requested. Register/verify Storage Volumes; then bootstrap and qualify readiness.')
    if resume:
        print('Resumed an existing project. Interrupted install behavior still requires real-stack qualification.')


def status(values: dict[str, str]) -> None:
    try:
        lock = read_lock()
        print(f'Release lock: {lock["status"]} ({lock["distribution_version"]}).')
    except (Failure, OSError, ValueError) as exc:
        print(f'Release lock: INVALID ({exc}).')
    project = values['COMPOSE_PROJECT_NAME']
    print(f'Compose project: {project}.')
    table = docker_output(['ps', '-a', '--filter', f'label=com.docker.compose.project={project}',
                           '--format', 'table {{.Names}}\t{{.Image}}\t{{.Status}}'])
    print(table.rstrip() or 'No containers for this project.')
    if not complete_pins(values):
        print('Image pins are incomplete; deploy actions are blocked until a qualified lock is installed.')


def stop(values: dict[str, str]) -> None:
    """Stop the project; works without a qualified lock, TLS or storage checks."""
    project = values['COMPOSE_PROJECT_NAME']
    if complete_pins(values):
        compose(values, 'stop')
        return
    rows = docker_output(['ps', '--filter', f'label=com.docker.compose.project={project}',
                          '--format', '{{.ID}}\t{{.Label "com.docker.compose.service"}}']).splitlines()
    pairs = []
    for row in filter(None, rows):
        ident, _, service = row.partition('\t')
        pairs.append((STOP_ORDER.get(service, 6), ident))
    if not pairs:
        print('No running containers for this project.')
        return
    ids = [ident for _, ident in sorted(pairs)]
    subprocess.run(['docker', 'stop', '-t', '45', *ids], env=clean_environment(), cwd=ROOT, check=True)
    print('Stopped project containers using labels (no qualified lock).')


def terminal_args() -> list[str]:
    return [] if sys.stdin.isatty() and sys.stdout.isatty() else ['-T']


def cli(args: list[str]) -> int:
    candidate = bool(args and args[0] == '--system-candidate')
    if candidate:
        args = args[1:]
    values = preflight(candidate)
    if not args:
        args = ['--help']
    origin = 'https://' + values['MELODEE_HOSTNAME']
    # No host secrets automatically propagated; token-file in workspace only if
    # explicitly requested by the operator. No privileged keyring integration.
    cmd = compose_cmd(values, '--profile', 'tools', 'run', '--rm', '--no-deps',
                      *terminal_args(), '--user', f'{os.getuid()}:{os.getgid()}', 'cli',
                      '--server', origin, *args)
    return subprocess.run(cmd, env=clean_environment(), cwd=ROOT).returncode


def db_backup(values: dict[str, str]) -> None:
    target = ROOT / 'backups'
    target.mkdir(mode=0o700, exist_ok=True)
    if target.is_symlink() or stat.S_IMODE(target.stat().st_mode) & 0o077:
        raise Failure('Backup directory must be private and not a symlink.')
    stamp = dt.datetime.now(dt.timezone.utc).strftime('%Y%m%dT%H%M%SZ')
    dest = target / f'melodee-db-{stamp}-{secrets.token_hex(3)}.dump'
    try:
        with os.fdopen(os.open(dest, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600), 'wb') as out:
            compose(values, 'exec', '-T', 'postgres', 'pg_dump', '-U', 'melodee', '-d', 'melodee', '-Fc', stdout=out)
        with dest.open('rb') as file:
            digest = hashlib.file_digest(file, 'sha256').hexdigest()
        private_write(dest.with_suffix('.dump.sha256'), f'{digest}  {dest.name}\n')
    except BaseException:
        dest.unlink(missing_ok=True)
        raise
    print(f'Database-only backup: {dest.name}. NOT a complete system backup.')
    print('Snapshot all registered media/protected-object storage separately; see docs/backup-restore.md.')


def smoke(values: dict[str, str]) -> None:
    origin = 'https://' + values['MELODEE_HOSTNAME']
    for path in ('/healthz', '/readyz', '/auth/login', '/admin/'):
        try:
            with urllib.request.urlopen(origin + path, timeout=10) as response:
                if response.status != 200 or not response.url.startswith(origin + '/'):
                    raise Failure(f'Unexpected status/redirect: {path}')
                print(f'PASS HTTP {path}: 200')
        except (urllib.error.URLError, TimeoutError) as exc:
            raise Failure(f'Smoke check failed: {path}; check TLS, DNS and service readiness.') from exc
    print('Basic smoke only; no authenticated workflows, playback or qualification exercised.')


def main() -> int:
    if len(sys.argv) > 1 and sys.argv[1] == 'cli':
        return cli(sys.argv[2:])
    parser = argparse.ArgumentParser(description=__doc__)
    subs = parser.add_subparsers(dest='action', required=True)
    conf = subs.add_parser('configure', help='Create private local configuration, no deployment')
    conf.add_argument('--hostname', required=True)
    conf.add_argument('--bind-ip', default='127.0.0.1')
    conf.add_argument('--project', default='melodee')
    for action in ('preflight', 'pull', 'install', 'start', 'status', 'stop', 'bootstrap', 'db-backup', 'smoke'):
        sub = subs.add_parser(action)
        sub.add_argument('--candidate', action='store_true',
                         help='Allow a fully pinned candidate lock (deploy actions only)')
        if action == 'bootstrap':
            sub.add_argument('--name', required=True)
        if action == 'install':
            sub.add_argument('--resume', action='store_true',
                             help='Continue a partially created project instead of refusing existing resources')
    args = parser.parse_args()
    if args.action == 'configure':
        configure(args.hostname, args.bind_ip, args.project)
        return 0
    if args.action in CONFIG_ONLY_ACTIONS:
        values = read_env()
        warn_non_loopback_bind(values)
    else:
        values = preflight(args.candidate)
    if args.action == 'preflight':
        print('Configuration, pins and Compose interpolation checked. Not system qualification.')
    elif args.action == 'pull':
        compose(values, '--profile', 'tools', 'pull')
    elif args.action == 'install':
        install(values, resume=args.resume)
    elif args.action == 'start':
        compose(values, 'up', '-d')
    elif args.action == 'status':
        status(values)
    elif args.action == 'stop':
        stop(values)
    elif args.action == 'bootstrap':
        if not sys.stdin.isatty() or not sys.stdout.isatty():
            raise Failure('Bootstrap prints a one-time secret; run from a private interactive terminal.')
        compose(values, 'run', '--rm', '--no-deps', 'api', 'bootstrap', '--name', args.name)
    elif args.action == 'db-backup':
        db_backup(values)
    elif args.action == 'smoke':
        smoke(values)
    return 0


if __name__ == '__main__':
    try:
        sys.exit(main())
    except Failure as exc:
        print(f'ERROR: {exc}', file=sys.stderr)
        sys.exit(1)
    except FileExistsError:
        print('ERROR: refusing to overwrite an existing file.', file=sys.stderr)
        sys.exit(1)
    except (OSError, ValueError, KeyError, subprocess.CalledProcessError):
        # No exception repr: subprocess arguments/config can contain secrets.
        print('ERROR: operation failed; check local configuration, files and Docker status privately.', file=sys.stderr)
        sys.exit(1)
