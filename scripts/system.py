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
import time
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
SETTINGS = {'COMPOSE_PROJECT_NAME', 'MELODEE_HOSTNAME', 'MELODEE_BIND_IP',
            'MELODEE_LIBRARY_PATH', 'MELODEE_INBOUND_PATH', 'MELODEE_TLS_PATH', 'MELODEE_CLI_PATH'}
BUNDLED_SETTINGS = {'MELODEE_DB_PASSWORD'}
# Added after the first installations existed: optional in an existing private
# .env, written by `configure`, and never interpolated from the caller's
# environment. MELODEE_DATABASE_MODE defaults to `bundled`, so a pre-existing
# private .env keeps its documented behavior without an edit.
OPTIONAL_SETTINGS = {'MELODEE_STORAGE_GID', 'MELODEE_APP_DB_PASSWORD', 'MELODEE_DATABASE_MODE',
                     'MELODEE_DB_ADMIN_URL', 'MELODEE_DB_APP_URL', 'MELODEE_DB_CLIENT_IMAGE',
                     'MELODEE_DB_TLS_CA_PATH', 'MELODEE_EDGE_MODE', 'MELODEE_EDGE_PORT',
                     'MELODEE_API_UID', 'MELODEE_API_GID',
                     'MELODEE_JOB_MAX_SLOTS', 'MELODEE_ARTWORK_MAX_BYTES',
                     'MELODEE_ARTWORK_PROVIDER_DAILY_REQUESTS',
                     'MELODEE_LOG_FILTER', 'MELODEE_LOG_BUFFER_CAPACITY',
                     'MELODEE_DEFAULT_PAGE_SIZE', 'MELODEE_MAX_PAGE_SIZE',
                     'MELODEE_AUTO_INGEST_DELETE_VIDEOS',
                     'MELODEE_AUTO_INGEST_PURGE_EXTENSIONS',
                     'MELODEE_SPOKEN_WORD_DELETE',
                     'MELODEE_DEVICE_CLIENT_IDS',
                     'MELODEE_DROP_JANITOR_ENFORCE', 'MELODEE_DROP_JANITOR_SETTLE_SECS',
                     'MELODEE_DROP_JANITOR_SIDECAR_EXTENSIONS',
                     'MELODEE_DROP_JANITOR_RESIDUE_EXTENSIONS',
                     'MELODEE_DROP_JANITOR_REPORT_ONLY_EXTENSIONS'}
ENV_KEYS = SETTINGS | BUNDLED_SETTINGS | OPTIONAL_SETTINGS | {v[1] for v in KEYS.values()}
DATABASE_MODES = {'bundled', 'external'}
EDGE_MODES = {'tls', 'proxy-front'}
DATABASE_URL_KEYS = {'MELODEE_DB_ADMIN_URL', 'MELODEE_DB_APP_URL'}
# Values are literal, never sourced by a shell. Ordinary settings stay on the
# narrow path; PostgreSQL URLs additionally allow percent-encoding, IPv6
# brackets and TLS query parameters. `$` is excluded so Compose interpolation
# can never reinterpret a credential or URL written by the operator.
ENV_VALUE_RE = re.compile(r'[A-Za-z0-9_./:@-]*\Z')
DATABASE_URL_VALUE_RE = re.compile(r'[A-Za-z0-9_./:@?&=%+~\[\]!*(),;-]*\Z')
# MELODEE_DEVICE_CLIENT_IDS is a comma-separated list of registered native
# client ids (compose.yaml interpolates it verbatim); the comma is structural.
# `$` stays excluded so Compose interpolation can never reinterpret the value.
DEVICE_CLIENT_IDS_VALUE_RE = re.compile(r'[A-Za-z0-9_./:@,-]*\Z')
# Drop-janitor file-type lists are comma-separated lowercase extensions (with an
# optional leading dot); the comma is structural, and nothing else is accepted.
JANITOR_EXTENSION_LIST_KEYS = {
    'MELODEE_AUTO_INGEST_PURGE_EXTENSIONS',
    'MELODEE_DROP_JANITOR_SIDECAR_EXTENSIONS',
    'MELODEE_DROP_JANITOR_RESIDUE_EXTENSIONS',
    'MELODEE_DROP_JANITOR_REPORT_ONLY_EXTENSIONS',
}
JANITOR_EXTENSION_LIST_VALUE_RE = re.compile(r'[a-z0-9,._-]*\Z')
CLIENT_IMAGE_RE = re.compile(r'[a-z0-9][a-z0-9._/-]*@sha256:[a-f0-9]{64}\Z')
# Provider configuration is read from the private `config/api.env` file that
# Compose mounts as the API service environment. Every key is allowlisted and
# value-checked here; core runtime settings and the disposable test credential
# are never accepted from that file.
ARTWORK_PROVIDER_IDS = frozenset({
    'cover_art_archive',
    'cover_art_archive_group',
    'fanart',
    'theaudiodb',
    'wikimedia',
    'wikidata',
    'brave',
    'musicbrainz',
})
ARTWORK_PROVIDER_MODES = frozenset({
    'disabled',
    'off',
    'automatic',
    'auto',
    'review',
    'review_required',
    'review-required',
})
PROVIDER_VALIDATORS = {
    'MELODEE_SMTP_HOST': 'host',
    'MELODEE_SMTP_PORT': 'port',
    'MELODEE_SMTP_USERNAME': 'text',
    'MELODEE_SMTP_PASSWORD': 'text',
    'MELODEE_SMTP_FROM': 'address',
    'MELODEE_SMTP_TLS': 'smtp_tls',
    'MELODEE_GOOGLE_CLIENT_ID': 'text',
    'MELODEE_GOOGLE_CLIENT_SECRET': 'text',
    'MELODEE_GOOGLE_REDIRECT_URI': 'url',
    'MELODEE_TELEGRAM_BOT_TOKEN': 'telegram_token',
    'MELODEE_TELEGRAM_CHAT_ID': 'telegram_chat',
    'MELODEE_TELEGRAM_MIN_SEVERITY': 'severity',
    'MELODEE_TELEGRAM_EVENTS': 'events',
    'MELODEE_TELEGRAM_MAX_PER_MINUTE': 'rate',
    'MELODEE_TELEGRAM_API_BASE': 'https_url',
    'MELODEE_AUTH_BROWSER_RETURN_URL': 'browser_return',
    'MELODEE_ARTWORK_PROVIDERS': 'artwork_providers',
    'MELODEE_ARTWORK_FANART_API_KEY': 'text',
    'MELODEE_ARTWORK_THEAUDIODB_API_KEY': 'text',
    'MELODEE_ARTWORK_BRAVE_API_KEY': 'text',
    'MELODEE_ARTWORK_PROVIDER_DAILY_REQUESTS': ('int', 0, 100_000),
    'MELODEE_ARTWORK_BRAVE_DAILY_REQUESTS': ('int', 0, 100_000),
    'MELODEE_ARTWORK_BRAVE_COST_MICROS': ('int', 0, 1_000_000_000),
    'MELODEE_ARTWORK_PROVIDER_MAX_SPEND_MICROS': ('int', 0, 1_000_000_000_000),
    'MELODEE_ARTWORK_MAX_CANDIDATES': ('int', 1, 10),
    'MELODEE_ARTWORK_PROVIDER_TIMEOUT_SECS': ('int', 1, 60),
    'MELODEE_ARTWORK_PROVIDER_CONCURRENCY': ('int', 1, 32),
    'MELODEE_ARTWORK_NIGHTLY_OWNERS': ('int', 1, 10_000),
    'MELODEE_ARTWORK_NIGHTLY_MINUTE': ('int', 0, 1_439),
    'MELODEE_ARTWORK_NIGHTLY_MAX_MINUTES': ('int', 1, 120),
    'MELODEE_ARTWORK_ARTIST_COALESCE_SECONDS': ('int', 0, 3_600),
    'MELODEE_ARTWORK_LOCAL_MIN_WIDTH': ('int', 1, 100_000),
    'MELODEE_ARTWORK_LOCAL_MIN_HEIGHT': ('int', 1, 100_000),
    'MELODEE_ARTWORK_REMOTE_RELEASE_MIN_WIDTH': ('int', 1, 100_000),
    'MELODEE_ARTWORK_REMOTE_RELEASE_MIN_HEIGHT': ('int', 1, 100_000),
    'MELODEE_ARTWORK_REMOTE_RELEASE_ASPECT_PERCENT': ('int', 100, 1_000),
    'MELODEE_ARTWORK_REMOTE_RELEASE_PREFERRED_WIDTH': ('int', 1, 100_000),
    'MELODEE_ARTWORK_REMOTE_RELEASE_PREFERRED_HEIGHT': ('int', 1, 100_000),
    'MELODEE_ARTWORK_REMOTE_ARTIST_PORTRAIT_MIN_WIDTH': ('int', 1, 100_000),
    'MELODEE_ARTWORK_REMOTE_ARTIST_PORTRAIT_MIN_HEIGHT': ('int', 1, 100_000),
    'MELODEE_ARTWORK_REMOTE_ARTIST_PORTRAIT_ASPECT_PERCENT': ('int', 100, 1_000),
    'MELODEE_ARTWORK_REMOTE_ARTIST_PORTRAIT_PREFERRED_WIDTH': ('int', 1, 100_000),
    'MELODEE_ARTWORK_REMOTE_ARTIST_PORTRAIT_PREFERRED_HEIGHT': ('int', 1, 100_000),
    'MELODEE_ARTWORK_REMOTE_ARTIST_LOGO_MIN_WIDTH': ('int', 1, 100_000),
    'MELODEE_ARTWORK_REMOTE_ARTIST_LOGO_MIN_HEIGHT': ('int', 1, 100_000),
    'MELODEE_ARTWORK_REMOTE_ARTIST_LOGO_ASPECT_PERCENT': ('int', 100, 1_000),
    'MELODEE_ARTWORK_PROVIDER_HOSTS': 'host_list',
    'MELODEE_MUSICBRAINZ_DATABASE_URL': 'postgres_url',
    'MELODEE_MUSICBRAINZ_BASE_URL': 'https_url',
    'MELODEE_MUSICBRAINZ_KEEP_ARCHIVES': 'bool',
    'MELODEE_MUSICBRAINZ_ARCHIVE_DIR': 'text',
    'MELODEE_WEBAUTHN_ALLOWED_AAGUIDS': 'aaguid_list',
}
HOSTNAME_RE = re.compile(r'(?=.{1,253}$)(?:[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?\.)*[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?\Z')
HOST_RE = re.compile(r'(?=.{1,253}$)(?:[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?\.)+[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?\Z')
PATH_RE = re.compile(r'[A-Za-z0-9_./-]+\Z')
# Optional private-CA trust for the bundled CLI. The host bundle is mounted
# read-only at this container path and named through the CLI's existing
# additional-roots setting; certificate and hostname verification stay enabled.
CA_HOST_KEYS = ('MELODEE_CA_FILE', 'MELODEE_CA_BUNDLE')
CA_CONTAINER_PATH = '/run/melodee-ca/ca.pem'
CA_MAX_BYTES = 1024 * 1024
# Diagnostics and shutdown must keep working when the release lock, pins, TLS or
# storage checks are broken; only actions that create or change a deployment
# require the full qualification gate.
CONFIG_ONLY_ACTIONS = {'status', 'stop', 'smoke', 'db-backup', 'storage-check', 'ready'}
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
        if key in DATABASE_URL_KEYS:
            pattern = DATABASE_URL_VALUE_RE
        elif key == 'MELODEE_DEVICE_CLIENT_IDS':
            pattern = DEVICE_CLIENT_IDS_VALUE_RE
        elif key in JANITOR_EXTENSION_LIST_KEYS:
            pattern = JANITOR_EXTENSION_LIST_VALUE_RE
        else:
            pattern = ENV_VALUE_RE
        if not sep or key not in ENV_KEYS or key in values or not pattern.fullmatch(value):
            raise Failure(f'Invalid/duplicate .env entry on line {i}; use plain literal values.')
        values[key] = value
    values.setdefault('MELODEE_DATABASE_MODE', 'bundled')
    for key in ('MELODEE_DB_ADMIN_URL', 'MELODEE_DB_APP_URL', 'MELODEE_DB_CLIENT_IMAGE'):
        values.setdefault(key, '')
    values.setdefault('MELODEE_DB_TLS_CA_PATH', './config/db')
    if not values['MELODEE_DB_TLS_CA_PATH']:
        values['MELODEE_DB_TLS_CA_PATH'] = './config/db'
    required = SETTINGS | BUNDLED_SETTINGS
    if values['MELODEE_DATABASE_MODE'] == 'external':
        required |= DATABASE_URL_KEYS
    if not required.issubset(values):
        raise Failure('Missing .env keys; compare .env.example and the selected database mode.')
    values.setdefault('MELODEE_STORAGE_GID', str(os.getgid()))
    validate_settings(values)
    return values


def complete_pins(values: dict[str, str]) -> bool:
    """True when every component image reference is populated."""
    return all(values[env_key] for _, env_key in KEYS.values())


def parse_database_url(raw: str, key: str) -> dict:
    """Validate a literal PostgreSQL connection URL without exposing it.

    Returns parsed components for diagnostics. The URL itself is never included
    in an error message; only the key and a credential-free target are named.
    """
    from urllib.parse import parse_qsl, unquote, urlsplit

    if not raw or any(ch in raw for ch in ' \t\r\n\0'):
        raise Failure(f'{key}: a PostgreSQL URL is required and must not contain whitespace.')
    if '$' in raw:
        raise Failure(f'{key}: dollar signs are not supported; percent-encode special characters.')
    try:
        parsed = urlsplit(raw)
        port = parsed.port
    except ValueError as exc:
        raise Failure(f'{key}: invalid PostgreSQL URL ({exc}).') from exc
    if parsed.scheme not in {'postgres', 'postgresql'}:
        raise Failure(f'{key}: URL scheme must be postgres or postgresql.')
    if not parsed.hostname:
        raise Failure(f'{key}: URL must name a host (DNS name or IP address).')
    if port is not None and not 1 <= port <= 65535:
        raise Failure(f'{key}: URL port must be between 1 and 65535.')
    database = unquote(parsed.path.lstrip('/'))
    if not database or '/' in database:
        raise Failure(f'{key}: URL must name exactly one database.')
    if not unquote(parsed.username or ''):
        raise Failure(f'{key}: URL must include a database user.')
    if parsed.fragment:
        raise Failure(f'{key}: URL fragments are not supported.')
    query = dict(parse_qsl(parsed.query, keep_blank_values=True, strict_parsing=False))
    sslmode = query.get('sslmode')
    if sslmode is not None and sslmode not in {'disable', 'allow', 'prefer', 'require',
                                               'verify-ca', 'verify-full'}:
        raise Failure(f'{key}: sslmode must be disable, allow, prefer, require, verify-ca or verify-full.')
    sslrootcert = query.get('sslrootcert')
    if sslrootcert is not None and not sslrootcert.startswith('/etc/melodee-db/'):
        raise Failure(f'{key}: sslrootcert must be below /etc/melodee-db/ so the configured '
                      'certificate directory can be mounted into the API.')
    return {'host': parsed.hostname, 'port': port or 5432, 'database': database,
            'user': unquote(parsed.username or ''), 'sslmode': sslmode or 'prefer',
            'sslrootcert': sslrootcert}


def redact_database_url(raw: str) -> str:
    """Credential-free target for diagnostic output; never returns the password."""
    try:
        parts = parse_database_url(raw, 'database URL')
    except Failure:
        return '<invalid database URL>'
    return f'{parts["host"]}:{parts["port"]}/{parts["database"]}'


def validate_settings(values: dict[str, str]) -> None:
    values.setdefault('MELODEE_DATABASE_MODE', 'bundled')
    values.setdefault('MELODEE_DB_TLS_CA_PATH', './config/db')
    if not values['MELODEE_DB_TLS_CA_PATH']:
        values['MELODEE_DB_TLS_CA_PATH'] = './config/db'
    mode = values['MELODEE_DATABASE_MODE']
    if mode not in DATABASE_MODES:
        raise Failure('MELODEE_DATABASE_MODE must be bundled or external.')
    values.setdefault('MELODEE_EDGE_MODE', 'tls')
    edge_mode = values['MELODEE_EDGE_MODE']
    if edge_mode not in EDGE_MODES:
        raise Failure('MELODEE_EDGE_MODE must be tls or proxy-front.')
    edge_port = values.get('MELODEE_EDGE_PORT', '')
    if edge_port and not (edge_port.isdigit() and 1 <= int(edge_port) <= 65535):
        raise Failure('MELODEE_EDGE_PORT must be a TCP port number.')
    if edge_port and edge_mode != 'proxy-front':
        raise Failure('MELODEE_EDGE_PORT is only used with MELODEE_EDGE_MODE=proxy-front.')
    artwork_max_bytes = values.get('MELODEE_ARTWORK_MAX_BYTES', '')
    if artwork_max_bytes and (
            not artwork_max_bytes.isdigit()
            or not 1 <= int(artwork_max_bytes) <= 536_870_912):
        raise Failure(
            'MELODEE_ARTWORK_MAX_BYTES must be an integer from 1 through 536870912 bytes.'
        )
    artwork_daily_requests = values.get('MELODEE_ARTWORK_PROVIDER_DAILY_REQUESTS', '')
    if artwork_daily_requests and (
            not artwork_daily_requests.isdigit()
            or not 0 <= int(artwork_daily_requests) <= 100_000):
        raise Failure(
            'MELODEE_ARTWORK_PROVIDER_DAILY_REQUESTS must be an integer from 0 (unlimited) through 100000.'
        )
    if not HOST_RE.fullmatch(values['MELODEE_HOSTNAME']):
        raise Failure('Hostname must be a lowercase DNS name, without scheme, port or path.')
    try:
        ipaddress.IPv4Address(values['MELODEE_BIND_IP'])
    except ValueError as exc:
        raise Failure('Starter supports an explicit IPv4 bind address only.') from exc
    if not re.fullmatch(r'[a-z0-9][a-z0-9_-]{0,47}', values['COMPOSE_PROJECT_NAME']):
        raise Failure('Invalid Compose project name.')
    for key, label in (('MELODEE_DB_PASSWORD', 'bootstrap database'),
                       ('MELODEE_APP_DB_PASSWORD', 'application database')):
        value = values.get(key, '')
        # Pre-transition installations may not have the application credential
        # yet; status/stop/backup must still work. preflight enforces it before
        # any deployment or runtime action.
        if key == 'MELODEE_APP_DB_PASSWORD' and not value:
            continue
        if not re.fullmatch(r'[a-f0-9]{64}', value):
            raise Failure(f'{label} password must be 64 lowercase hex characters '
                          '(URL-safe generated secret).')
    if values.get('MELODEE_APP_DB_PASSWORD') and (
            values['MELODEE_DB_PASSWORD'] == values['MELODEE_APP_DB_PASSWORD']):
        raise Failure('Bootstrap and application database passwords must be independently '
                      'generated; reusing one credential defeats least privilege.')
    if mode == 'external':
        for key in DATABASE_URL_KEYS:
            if not values.get(key):
                raise Failure(f'{key} is required when MELODEE_DATABASE_MODE=external.')
            parse_database_url(values[key], key)
        client_image = values.get('MELODEE_DB_CLIENT_IMAGE', '')
        if client_image and not CLIENT_IMAGE_RE.fullmatch(client_image):
            raise Failure('MELODEE_DB_CLIENT_IMAGE must be an immutable '
                          'repository@sha256:<64 hex> reference.')
    else:
        for key in DATABASE_URL_KEYS:
            if values.get(key):
                raise Failure(f'{key} conflicts with MELODEE_DATABASE_MODE=bundled. '
                              'Set MELODEE_DATABASE_MODE=external or remove the external URL; '
                              'bundled is never selected implicitly when an external URL is present.')
        if values.get('MELODEE_DB_CLIENT_IMAGE'):
            raise Failure('MELODEE_DB_CLIENT_IMAGE is only used in external mode.')
    try:
        storage_gid = int(values['MELODEE_STORAGE_GID'])
    except (KeyError, ValueError) as exc:
        raise Failure('MELODEE_STORAGE_GID must be a numeric host group id.') from exc
    if not 1 <= storage_gid <= 2**31 - 1:
        raise Failure('MELODEE_STORAGE_GID must be a non-root numeric group id.')
    for key in ('MELODEE_LIBRARY_PATH', 'MELODEE_INBOUND_PATH', 'MELODEE_TLS_PATH',
                'MELODEE_CLI_PATH', 'MELODEE_DB_TLS_CA_PATH'):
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
    if edge_mode(values) != 'proxy-front':
        for name in ('fullchain.pem', 'privkey.pem'):
            if not (tls / name).is_file():
                raise Failure(f'TLS file missing: {name}.')
        if stat.S_IMODE((tls / 'privkey.pem').stat().st_mode) & 0o077:
            raise Failure('TLS private key must not be group/world accessible.')
    if not os.access(tls, os.R_OK | os.X_OK):
        raise Failure('MELODEE_TLS_PATH: directory is not readable by the current operator.')
    if stat.S_IMODE(paths[3].stat().st_mode) & 0o077:
        raise Failure('CLI workspace must be private (chmod 700).')
    storage_gid = int(values['MELODEE_STORAGE_GID'])
    for key, path in (('MELODEE_LIBRARY_PATH', paths[0]), ('MELODEE_INBOUND_PATH', paths[1]),
                      ('MELODEE_CLI_PATH', paths[3])):
        if not os.access(path, os.W_OK | os.X_OK):
            raise Failure(f'{key}: directory is not writable by the current operator; '
                          'verify ownership, mount identity and permissions.')
    for key, path in (('MELODEE_LIBRARY_PATH', paths[0]), ('MELODEE_INBOUND_PATH', paths[1])):
        info = path.stat()
        mode = stat.S_IMODE(info.st_mode)
        if mode & 0o002:
            raise Failure(f'{key}: world-writable storage is refused; use group ownership '
                          '(mode 2770), never chmod 777.')
        if mode & 0o020 != 0o020 or mode & 0o2000 != 0o2000:
            raise Failure(f'{key}: storage must be group-writable with the setgid bit '
                          '(mode 2770) so the non-root API can create the volume marker, '
                          'objects and staging directories.')
        if info.st_gid != storage_gid:
            raise Failure(f'{key}: directory group {info.st_gid} does not match '
                          f'MELODEE_STORAGE_GID {storage_gid}; chgrp the mount to that group '
                          'or correct .env. Ownership is never changed automatically.')
    ca_value = values.get('MELODEE_DB_TLS_CA_PATH')
    if ca_value:
        ca_path = resolved(ca_value)
        if not ca_path.is_dir() or ca_path == Path('/') or ca_path == ROOT:
            raise Failure('MELODEE_DB_TLS_CA_PATH: missing or unsafe directory; create it before '
                          'preflight. The default ./config/db is sufficient when no private CA is used.')
        if not os.access(ca_path, os.R_OK | os.X_OK):
            raise Failure('MELODEE_DB_TLS_CA_PATH: directory is not readable by the current operator.')
    if values.get('MELODEE_DATABASE_MODE') == 'external':
        for key in DATABASE_URL_KEYS:
            sslrootcert = parse_database_url(values.get(key, ''), key).get('sslrootcert')
            if not sslrootcert:
                continue
            relative = sslrootcert.removeprefix('/etc/melodee-db/')
            certificate = ca_path / relative
            if certificate.is_symlink() or not certificate.is_file():
                raise Failure(f'{key}: sslrootcert file is missing below MELODEE_DB_TLS_CA_PATH.')
            if not os.access(certificate, os.R_OK):
                raise Failure(f'{key}: sslrootcert file is not readable by the current operator.')
    validate_provider_file(ROOT / 'config/api.env', values)


def _plain_url(value: str) -> bool:
    """A literal http(s) URL without credentials, whitespace or fragments."""
    if any(ch in value for ch in ' \t\r\n') or '@' in value.split('/', 3)[-1]:
        return False
    return bool(re.fullmatch(r'https?://[A-Za-z0-9._~:/?#\[\]-]+', value))


def _validate_provider_value(key: str, value: str, values: dict[str, str], kind: str | tuple[str, int, int]) -> None:
    if isinstance(kind, tuple) and kind[0] == 'int':
        _, lo, hi = kind
        if not value.isdigit() or not lo <= int(value) <= hi:
            raise Failure(f'config/api.env: {key} must be an integer {lo}..{hi}.')
    elif kind == 'artwork_providers':
        raw = value.strip()
        entries = [item.strip() for item in raw.split(',') if item.strip()]
        if not raw or not entries:
            raise Failure(f'config/api.env: {key} must be a non-empty comma-separated list of provider:mode entries.')
        for entry in entries:
            if ':' in entry:
                provider_id, mode = entry.split(':', 1)
            elif '=' in entry:
                provider_id, mode = entry.split('=', 1)
            else:
                raise Failure(f'config/api.env: {key} entries must have provider:mode form.')
            provider_id = provider_id.strip().lower()
            mode = mode.strip().lower()
            if provider_id not in ARTWORK_PROVIDER_IDS:
                raise Failure(f'config/api.env: {key} contains an unknown artwork provider id.')
            if mode not in ARTWORK_PROVIDER_MODES:
                raise Failure(f'config/api.env: {key} contains an invalid artwork provider mode.')
            if provider_id == 'brave' and mode in {'automatic', 'auto'}:
                raise Failure(f'config/api.env: {key} cannot set brave to automatic mode (review_required only).')
    elif kind == 'bool':
        if value.lower() not in {'true', 'false'}:
            raise Failure(f'config/api.env: {key} must be true or false.')
    elif kind == 'postgres_url':
        if (
            not value
            or len(value) > 2048
            or any(ch in value for ch in ' \t\r\n\0')
            or not (value.startswith('postgres://') or value.startswith('postgresql://'))
        ):
            raise Failure(f'config/api.env: {key} must be a valid postgres:// or postgresql:// URL.')
    elif kind == 'text':
        if not value or len(value) > 2048 or any(ch in value for ch in '\r\n\0'):
            raise Failure(f'config/api.env: {key} is empty or malformed.')
    elif kind == 'host':
        if not HOSTNAME_RE.fullmatch(value.lower()):
            raise Failure(f'config/api.env: {key} must be a bare lowercase hostname.')
    elif kind == 'host_list':
        hosts = [item.strip().lower() for item in value.split(',') if item.strip()]
        if value.strip() and (not hosts or len(hosts) > 32
                              or any(not HOSTNAME_RE.fullmatch(h) for h in hosts)):
            raise Failure(f'config/api.env: {key} must be empty or 1..32 comma-separated bare hostnames.')
    elif kind == 'aaguid_list':
        items = [item.strip().lower() for item in value.split(',') if item.strip()]
        if not items or len(items) > 64 or any(not re.fullmatch(r'[a-f0-9]{32}', i) for i in items):
            raise Failure(f'config/api.env: {key} must be comma-separated 32-hex AAGUIDs.')
    elif kind == 'port':
        if not value.isdigit() or not 1 <= int(value) <= 65535:
            raise Failure(f'config/api.env: {key} must be a TCP port 1..65535.')
    elif kind == 'severity':
        if value not in {'info', 'warning', 'critical'}:
            raise Failure(f'config/api.env: {key} must be info, warning or critical.')
    elif kind == 'events':
        if not re.fullmatch(r'[a-z0-9_,]{1,512}', value):
            raise Failure(f'config/api.env: {key} must be lowercase event names.')
    elif kind == 'rate':
        if not value.isdigit() or not 1 <= int(value) <= 60:
            raise Failure(f'config/api.env: {key} must be an integer 1..60.')
    elif kind == 'telegram_token':
        if not re.fullmatch(r'[0-9]{5,15}:[A-Za-z0-9_-]{20,80}', value):
            raise Failure(f'config/api.env: {key} is not a Telegram bot token shape.')
    elif kind == 'telegram_chat':
        if not re.fullmatch(r'-?[0-9]{1,20}', value):
            raise Failure(f'config/api.env: {key} must be a numeric Telegram chat id.')
    elif kind == 'address':
        local, _, domain = value.partition('@')
        if not local or not HOSTNAME_RE.fullmatch(domain.lower()):
            raise Failure(f'config/api.env: {key} must be a bare email address.')
    elif kind == 'smtp_tls':
        if value not in {'starttls', 'tls', 'none'}:
            raise Failure(f'config/api.env: {key} must be starttls, tls or none.')
    elif kind == 'https_url':
        if not _plain_url(value) or not value.startswith('https://'):
            raise Failure(f'config/api.env: {key} must be an https URL.')
    elif kind == 'url':
        if not _plain_url(value):
            raise Failure(f'config/api.env: {key} must be an http(s) URL.')
    elif kind == 'browser_return':
        host = values['MELODEE_HOSTNAME']
        expected = f'https://{host}'
        if not _plain_url(value) or not (value == expected or value.startswith(expected + '/')):
            raise Failure(f'config/api.env: {key} must stay on the configured HTTPS origin '
                          f'({expected}); redirects to other origins are refused.')
    else:  # pragma: no cover - a validator table bug must fail closed
        raise Failure(f'config/api.env: no validator for {key}.')


def validate_provider_file(path: Path, values: dict[str, str], *, probe: dict[str, str] | None = None) -> None:
    """Validate the optional provider environment without printing secret values."""
    if probe is not None:
        # Test/support hook: validate a caller-supplied mapping with the same rules.
        for key, value in probe.items():
            if key not in PROVIDER_VALIDATORS:
                raise Failure(f'config/api.env: unapproved variable {key}.')
            _validate_provider_value(key, value, values, PROVIDER_VALIDATORS[key])
        return
    if path.exists() and (path.is_symlink() or not path.is_file() or stat.S_IMODE(path.stat().st_mode) & 0o077):
        raise Failure('Optional config/api.env must be a private regular file.')
    if not path.exists():
        return
    seen = set()
    for line_no, line in enumerate(path.read_text().splitlines(), 1):
        if not line.strip() or line.lstrip().startswith('#'):
            continue
        key, sep, value = line.partition('=')
        if not sep or key not in PROVIDER_VALIDATORS or key in seen:
            raise Failure(f'config/api.env line {line_no}: unapproved or duplicate variable; '
                          'core runtime and test-credential overrides are never accepted.')
        seen.add(key)
        _validate_provider_value(key, value, values, PROVIDER_VALIDATORS[key])


def private_write(path: Path, content: str) -> None:
    fd = os.open(path, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600)
    with os.fdopen(fd, 'w') as file:
        file.write(content)


def configure(hostname: str, bind: str, project: str, database_mode: str = 'bundled',
              db_admin_url: str | None = None, db_app_url: str | None = None,
              db_client_image: str | None = None, edge_mode: str = 'tls',
              edge_port: str = '') -> None:
    lock = read_lock()
    if database_mode not in DATABASE_MODES:
        raise Failure('--database-mode must be bundled or external.')
    if edge_mode not in EDGE_MODES:
        raise Failure('--edge-mode must be tls or proxy-front.')
    if edge_mode == 'proxy-front':
        edge_port = edge_port or '5000'
    if database_mode == 'external' and (not db_admin_url or not db_app_url):
        raise Failure('External mode requires --db-admin-url (migration/backup role) and '
                      '--db-app-url (restricted runtime role). Provide literal PostgreSQL URLs; '
                      'Melodee never creates an external database or role.')
    if database_mode == 'bundled' and (db_admin_url or db_app_url or db_client_image):
        raise Failure('External database values are only accepted with --database-mode external.')
    values = {'COMPOSE_PROJECT_NAME': project, 'MELODEE_HOSTNAME': hostname,
              'MELODEE_BIND_IP': bind, 'MELODEE_DB_PASSWORD': secrets.token_hex(32),
              'MELODEE_APP_DB_PASSWORD': secrets.token_hex(32),
              'MELODEE_STORAGE_GID': str(os.getgid()),
              'MELODEE_DATABASE_MODE': database_mode,
              'MELODEE_DB_ADMIN_URL': db_admin_url or '',
              'MELODEE_DB_APP_URL': db_app_url or '',
              'MELODEE_DB_CLIENT_IMAGE': db_client_image or '',
              'MELODEE_DB_TLS_CA_PATH': './config/db',
              'MELODEE_EDGE_MODE': edge_mode, 'MELODEE_EDGE_PORT': edge_port,
              'MELODEE_LIBRARY_PATH': './data/library', 'MELODEE_INBOUND_PATH': './data/inbound',
              'MELODEE_TLS_PATH': './secrets/tls', 'MELODEE_CLI_PATH': './cli-work'}
    for item in lock['components'].values():
        values[item['env']] = item['image'] or ''
    validate_settings(values)
    if ENV.exists() or ENV.is_symlink():
        raise Failure('.env already exists. Refusing to overwrite secrets/settings or change '
                      'the database mode implicitly.')
    for key, mode_bits in (('MELODEE_LIBRARY_PATH', 0o2770), ('MELODEE_INBOUND_PATH', 0o2770),
                           ('MELODEE_TLS_PATH', 0o700), ('MELODEE_CLI_PATH', 0o700),
                           ('MELODEE_DB_TLS_CA_PATH', 0o700)):
        path = resolved(values[key])
        path.mkdir(parents=True, mode=mode_bits, exist_ok=True)
        path.chmod(mode_bits)
    private_write(ENV, '# Local private settings. Do not commit.\n' + ''.join(f'{k}={v}\n' for k, v in values.items()))
    print('Created private .env and local directory scaffolding. No containers started.')
    print(f'Database mode: {database_mode}.')
    print(f'Storage directories are mode 2770 and group {values["MELODEE_STORAGE_GID"]} so the '
          'non-root API joins that group without world-writable permissions.')
    print('Local default paths were created under ./data, ./secrets and ./cli-work.')
    if database_mode == 'bundled':
        print('The bundled PostgreSQL profile is selected; its image pin comes from '
              'versions.lock.json and its data volume is created on first install.')
    else:
        print('External mode selected. Melodee will not create, start, stop or remove the '
              'external PostgreSQL server, its database or its roles.')
        print(f'Migration/backup target: {redact_database_url(values["MELODEE_DB_ADMIN_URL"])}')
        print(f'Runtime target: {redact_database_url(values["MELODEE_DB_APP_URL"])}')
        print('The bundled database passwords in .env are generated for Compose interpolation '
              'only; they are never used or sent to the external server in this mode.')
    print('If you will use a NAS or another host path, edit .env and mount it on the host '
          'before preflight. Preflight refuses a missing path; it cannot detect a mount '
          'that disappeared behind an existing directory. chgrp the mount to '
          'MELODEE_STORAGE_GID (or change that value) instead of using chmod 777.')
    warn_non_loopback_bind(values)
    if lock['status'] == 'starter':
        print('BLOCKED: release lock has no qualified image pins. See design/STATUS.md.')
    print('Next: install a trusted TLS certificate, then run:')
    if database_mode == 'external':
        print('  python3 scripts/system.py pull              # API/client images for validation')
        print('  python3 scripts/system.py preflight         # real external DB prerequisites')
    else:
        print('  python3 scripts/system.py preflight')
    print('  python3 scripts/system.py install            # migrate + register storage + start')
    print('  python3 scripts/system.py bootstrap --name "Administrator"')
    print('The install step registers /media/library as the initial Storage Volume and then '
          'restarts the API; no raw SQL or manual Compose work is required.')


def check_pins(values: dict[str, str], lock: dict, candidate: bool) -> None:
    if lock['status'] != 'qualified' and not (candidate and lock['status'] == 'candidate'):
        raise Failure('No qualified system lock. Explicit --candidate permits only a fully pinned candidate.')
    for name, item in lock['components'].items():
        if not item['image'] or values[item['env']] != item['image']:
            raise Failure(f'{name}: local pin differs from versions.lock.json; review before changing it.')


def database_mode(values: dict[str, str]) -> str:
    return values.get('MELODEE_DATABASE_MODE', 'bundled')


def edge_mode(values: dict[str, str]) -> str:
    return values.get('MELODEE_EDGE_MODE', 'tls')


def admin_database_url(values: dict[str, str]) -> str:
    """The migration/bootstrap/backup credential; never given to the long-running API."""
    if database_mode(values) == 'external':
        return values['MELODEE_DB_ADMIN_URL']
    return f'postgres://melodee:{values["MELODEE_DB_PASSWORD"]}@postgres:5432/melodee'


def app_database_url(values: dict[str, str]) -> str:
    """The restricted runtime credential used by the long-running API."""
    if database_mode(values) == 'external':
        return values['MELODEE_DB_APP_URL']
    return f'postgres://melodee_app:{values["MELODEE_APP_DB_PASSWORD"]}@postgres:5432/melodee'


def compose_cmd(values: dict[str, str], *args: str) -> list[str]:
    files = ['-f', str(ROOT / 'compose.yaml')]
    if database_mode(values) == 'external':
        files += ['-f', str(ROOT / 'compose.external.yaml')]
    if edge_mode(values) == 'proxy-front':
        files += ['-f', str(ROOT / 'compose.proxy-front.yaml')]
    return ['docker', 'compose', '--project-directory', str(ROOT), '--env-file', str(ENV),
            *files, '-p', values['COMPOSE_PROJECT_NAME'], *args]


def clean_environment() -> dict[str, str]:
    # Compose's shell environment overrides .env. Keep local file authoritative.
    # The runtime database URL is always injected explicitly for the one-shot
    # command that needs it, never inherited from the caller's shell.
    return {k: v for k, v in os.environ.items()
            if k not in ENV_KEYS and k not in {'MELODEE_DATABASE_URL', 'MELODEE_TEST_DATABASE_URL'}
            and not k.startswith('COMPOSE_')}


def compose(values: dict[str, str], *args: str, **kwargs):
    environment = kwargs.pop('env', None) or clean_environment()
    kwargs.setdefault('check', True)
    return subprocess.run(compose_cmd(values, *args), env=environment, cwd=ROOT, **kwargs)


def compose_with_database_url(values: dict[str, str], url: str, *args: str, **kwargs):
    """Run a one-shot Compose command with the URL in the environment, not argv."""
    environment = clean_environment()
    environment['MELODEE_DATABASE_URL'] = url
    return compose(values, *args, env=environment, **kwargs)


def docker_output(args: list[str]) -> str:
    return subprocess.run(['docker', *args], env=clean_environment(), cwd=ROOT,
                          check=True, capture_output=True, text=True).stdout


def client_image(values: dict[str, str]) -> str:
    """The one-shot PostgreSQL client used for backup/restore and compatibility.

    External mode prefers MELODEE_DB_CLIENT_IMAGE. When it is empty, the pinned
    bundled PostgreSQL image is a valid client only for a server of the same or
    older major; preflight checks the actual server version and refuses a
    downgrade before any dump is attempted.
    """
    if database_mode(values) == 'external' and values.get('MELODEE_DB_CLIENT_IMAGE'):
        return values['MELODEE_DB_CLIENT_IMAGE']
    return values['MELODEE_POSTGRES_IMAGE']


def require_local_image(reference: str, action: str = 'preflight') -> None:
    result = subprocess.run(['docker', 'image', 'inspect', reference], env=clean_environment(),
                            cwd=ROOT, capture_output=True, text=True, check=False)
    if result.returncode != 0:
        raise Failure(f'Required image is not present locally: {reference}. '
                      f'Run `python3 scripts/system.py pull` before {action}; '
                      'preflight never pulls an unverified image implicitly.')


def runtime_major(version: str) -> int:
    match = re.search(r'(\d+)\.\d+', version) or re.search(r'(\d+)', version)
    if not match:
        raise Failure('Could not determine the PostgreSQL server major version.')
    return int(match.group(1))


def client_tool_version(image: str) -> str:
    result = subprocess.run(['docker', 'run', '--rm', '--network', 'none', image,
                             'pg_dump', '--version'], env=clean_environment(), cwd=ROOT,
                            capture_output=True, text=True, check=False)
    if result.returncode != 0:
        detail = (result.stdout or '') + (result.stderr or '')
        raise Failure('The configured PostgreSQL client image could not run pg_dump. '
                      f'{detail.strip().splitlines()[-1] if detail.strip() else "no output"}')
    return (result.stdout or '').strip()


def external_database_preflight(values: dict[str, str]) -> int:
    """Validate external database prerequisites with the real API image and credentials."""
    for reference in (values['MELODEE_API_IMAGE'], client_image(values)):
        require_local_image(reference, 'external preflight')
    results = {}
    for role, key in (('migration', 'MELODEE_DB_ADMIN_URL'), ('runtime', 'MELODEE_DB_APP_URL')):
        result = compose_with_database_url(
            values, values[key], 'run', '--rm', '--no-deps', '-T',
            '-e', 'MELODEE_DATABASE_URL', 'schema-check',
            'db', 'preflight', '--role', role, check=False, capture_output=True, text=True)
        output = ((result.stdout or '') + (result.stderr or '')).strip()
        if result.returncode != 0:
            last = output.splitlines()[-1] if output else 'no detail'
            raise Failure(f'External database preflight failed for the {role} role at '
                          f'{redact_database_url(values[key])}: {last}. See docs/configuration.md.')
        results[role] = output
        print(output)
    server_major = None
    for line in results['migration'].splitlines():
        match = re.match(r'\s*server_major:\s*(\d+)\s*$', line)
        if match:
            server_major = int(match.group(1))
    if server_major is None:
        raise Failure('External database preflight did not report the server major version.')
    client_major = runtime_major(client_tool_version(client_image(values)))
    if client_major < server_major:
        raise Failure(f'PostgreSQL client major {client_major} cannot dump server major '
                      f'{server_major}. Configure MELODEE_DB_CLIENT_IMAGE with an immutable '
                      f'postgres:{server_major} client image (docs/configuration.md).')
    print(f'External database preflight passed: server major {server_major}, '
          f'pg_dump client major {client_major}. No migrations or data were written.')
    return server_major


def preflight(candidate: bool = False, docker: bool = True,
              database_check: bool = True) -> dict[str, str]:
    lock, values = read_lock(), read_env()
    if not values.get('MELODEE_APP_DB_PASSWORD'):
        raise Failure('MELODEE_APP_DB_PASSWORD is missing. Existing installations must run '
                      '`python3 scripts/system.py db-credential-transition` before installing '
                      'or starting the restricted runtime role.')
    check_pins(values, lock, candidate)
    validate_paths(values)
    if docker:
        # Do not print rendered config; it contains DB credentials.
        compose(values, '--profile', 'tools', 'config', '--quiet',
                stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    if database_check and database_mode(values) == 'external':
        external_database_preflight(values)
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


def storage_probe(values: dict[str, str]) -> None:
    """Prove the non-root API identity can write the real mounts before migrating.

    Runs inside the configured API image with the same mounts and supplementary
    storage group as the API service. It never changes ownership and never uses a
    world-writable fallback; a failure names the operator remedy.
    """
    script = (
        'set -eu; '
        'for path in /media/library /media/inbound /var/lib/melodee; do '
        '  if [ ! -d "$path" ]; then echo "not a directory: $path"; exit 11; fi; '
        '  if [ ! -w "$path" ]; then echo "not writable by the container identity: $path"; exit 12; fi; '
        'done; '
        'probe=/media/library/.melodee-write-probe-$$; '
        '( umask 077; : > "$probe" ) && rm -f "$probe" || { echo "cannot create a file in /media/library"; exit 13; }; '
        'echo "storage write probe ok for the non-root API identity"'
    )
    result = compose(values, 'run', '--rm', '--no-deps', '-T', '--entrypoint', 'sh', 'api', '-c', script,
                     check=False, capture_output=True, text=True)
    if result.returncode != 0:
        detail = ((result.stdout or '') + (result.stderr or '')).strip().splitlines()
        raise Failure('Storage write probe failed for the non-root API identity. '
                      f'{detail[-1] if detail else "no detail"}. '
                      'Set the storage directory group to MELODEE_STORAGE_GID with mode 2770 '
                      '(setgid); never use chmod 777. See docs/installation.md.')
    print('storage write probe ok for the non-root API identity')


def register_volume(values: dict[str, str], name: str = 'Library', kind: str = 'local') -> None:
    """Idempotently initialise and register the initial Storage Volume."""
    result = compose_with_database_url(
        values, admin_database_url(values), 'run', '--rm', '--no-deps', '-T',
        '-e', 'MELODEE_DATABASE_URL', 'api', 'storage', 'init',
        '--name', name, '--kind', kind, '--mount', '/media/library',
        check=False, capture_output=True, text=True)
    output = ((result.stdout or '') + (result.stderr or '')).strip()
    if result.returncode != 0:
        raise Failure('Initial Storage Volume registration failed: '
                      f'{output.splitlines()[-1] if output else "no detail"}. '
                      'Verify the mounted library and the volume marker; see docs/installation.md.')
    print(output)


def pull_images(values: dict[str, str]) -> None:
    """Retrieve the images selected by the deployment mode."""
    compose(values, '--profile', 'tools', 'pull')
    if database_mode(values) == 'external':
        reference = client_image(values)
        if not reference:
            raise Failure('No PostgreSQL client image is available for external backup/preflight. '
                          'Configure MELODEE_DB_CLIENT_IMAGE or a bundled PostgreSQL image pin.')
        subprocess.run(['docker', 'pull', reference], env=clean_environment(), cwd=ROOT, check=True)


def wait_ready(values: dict[str, str], timeout: int = 180) -> None:
    """Wait for /readyz, which requires the database and writable registered storage."""
    deadline = dt.datetime.now(dt.timezone.utc) + dt.timedelta(seconds=timeout)
    while dt.datetime.now(dt.timezone.utc) < deadline:
        result = compose(values, 'exec', '-T', 'api', 'curl', '-fsS',
                         'http://127.0.0.1:8080/readyz', check=False, capture_output=True, text=True)
        if result.returncode == 0:
            print(f'Readiness: {result.stdout.strip()}')
            return
        time.sleep(2)
    raise Failure('The API did not become ready within '
                  f'{timeout}s. Check `docker compose logs api`; /readyz requires the '
                  'database and a writable registered Storage Volume.')


def grant_external_runtime_role(values: dict[str, str]) -> None:
    """Grant the documented runtime privileges inside the configured Melodee database.

    This is an idempotent schema-level grant as the migration role. It never
    creates a role or database and never touches unrelated databases.
    """
    admin_url = values['MELODEE_DB_ADMIN_URL']
    require_local_image(client_image(values), 'external installation')
    app = parse_database_url(values['MELODEE_DB_APP_URL'], 'MELODEE_DB_APP_URL')
    database = parse_database_url(admin_url, 'MELODEE_DB_ADMIN_URL')['database']
    if app['database'] != database:
        raise Failure('MELODEE_DB_ADMIN_URL and MELODEE_DB_APP_URL must name the same database.')
    role = app['user'].replace('"', '""')
    quoted_role = f'"{role}"'
    quoted_database = '"' + database.replace('"', '""') + '"'
    sql = (
        f'GRANT CONNECT, TEMPORARY ON DATABASE {quoted_database} TO {quoted_role};\n'
        f'GRANT USAGE ON SCHEMA public TO {quoted_role};\n'
        f'GRANT SELECT, INSERT, UPDATE, DELETE ON ALL TABLES IN SCHEMA public TO {quoted_role};\n'
        f'GRANT USAGE, SELECT ON ALL SEQUENCES IN SCHEMA public TO {quoted_role};\n'
        f'GRANT EXECUTE ON ALL FUNCTIONS IN SCHEMA public TO {quoted_role};\n'
        f'ALTER DEFAULT PRIVILEGES IN SCHEMA public GRANT SELECT, INSERT, UPDATE, DELETE '
        f'ON TABLES TO {quoted_role};\n'
        f'ALTER DEFAULT PRIVILEGES IN SCHEMA public GRANT USAGE, SELECT ON SEQUENCES '
        f'TO {quoted_role};\n'
        f'ALTER DEFAULT PRIVILEGES IN SCHEMA public GRANT EXECUTE ON FUNCTIONS TO {quoted_role};'
    )
    environment, mounts = postgres_client_environment(values, admin_url)
    result = subprocess.run(
        ['docker', 'run', '--rm', *mounts, '--env', 'PGHOST', '--env', 'PGPORT',
         '--env', 'PGDATABASE', '--env', 'PGUSER', '--env', 'PGCONNECT_TIMEOUT',
         '--env', 'PGPASSWORD', '--env', 'PGSSLMODE', '--env', 'PGSSLROOTCERT',
         '--env', 'PGSSLCERT', '--env', 'PGSSLKEY', '--env', 'PGAPPNAME',
         '--env', 'PGOPTIONS', '--env', 'PGTARGETSESSIONATTRS',
         client_image(values), 'psql', '-v', 'ON_ERROR_STOP=1', '-c', sql],
        env=environment, cwd=ROOT, capture_output=True, text=True, check=False)
    if result.returncode != 0:
        detail = ((result.stdout or '') + (result.stderr or '')).strip()
        raise Failure('Could not grant the external runtime role its Melodee schema privileges: '
                      f'{detail.splitlines()[-1] if detail else "no output"}. '
                      'Verify that the migration role can administer its own schema.')
    print('External runtime role granted least-privilege schema access.')


def install(values: dict[str, str], resume: bool = False, storage_name: str = 'Library',
            storage_kind: str = 'local') -> None:
    """First install or explicit resume. Never silently adopts another project's data."""
    resources = project_resources(values['COMPOSE_PROJECT_NAME'])
    if database_mode(values) == 'external':
        bundled_containers = [name for name in resources['containers'] if '-postgres-' in name]
        bundled_volume = f"{values['COMPOSE_PROJECT_NAME']}_postgres-data"
        if bundled_containers or bundled_volume in resources['volumes']:
            raise Failure('External mode found bundled PostgreSQL resources for this project '
                          f'({", ".join(bundled_containers) or bundled_volume}). Stop and remove '
                          'them only after a verified recovery point, or choose a new '
                          'COMPOSE_PROJECT_NAME; external mode never manages a local database.')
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
    pull_images(values)
    if database_mode(values) == 'external':
        external_database_preflight(values)
    else:
        compose(values, 'up', '-d', '--wait', 'postgres')
    # Prove the non-root API identity can reach storage before any schema work.
    storage_probe(values)
    # migrate applies pending migrations and is expected to be idempotent for a
    # partial install; --check --require-current proves the result before serve.
    admin_url = admin_database_url(values)
    compose_with_database_url(values, admin_url, 'run', '--rm', '--no-deps', '-T',
                              '-e', 'MELODEE_DATABASE_URL', 'api', 'migrate')
    compose_with_database_url(values, admin_url, 'run', '--rm', '--no-deps', '-T',
                              '-e', 'MELODEE_DATABASE_URL', 'api', 'migrate',
                              '--check', '--require-current')
    if database_mode(values) == 'external':
        grant_external_runtime_role(values)
    # Register the first volume before the API is expected to report readiness.
    # This is idempotent; the on-disk marker wins over a generated identity.
    register_volume(values, storage_name, storage_kind)
    compose(values, 'up', '-d')
    wait_ready(values)
    print('')
    print('Install complete: schema current, initial Storage Volume registered, stack ready.')
    print('Complete first-administrator setup in a private interactive terminal:')
    print('  python3 scripts/system.py bootstrap --name "Administrator"')
    print('Then open https://<MELODEE_HOSTNAME>/auth/bootstrap and enrol a sign-in method.')
    if resume:
        print('Resumed an existing project. Partial registrations are reported rather than replaced.')


def _replace_env_value(path: Path, key: str, value: str) -> None:
    """Atomically replace one private setting without printing or losing others."""
    lines = path.read_text(encoding='utf-8').splitlines()
    found = False
    updated = []
    for line in lines:
        if line.startswith(key + '='):
            updated.append(f'{key}={value}')
            found = True
        else:
            updated.append(line)
    if not found:
        updated.append(f'{key}={value}')
    temporary = path.with_name(path.name + '.transition')
    fd = os.open(temporary, os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o600)
    with os.fdopen(fd, 'w') as file:
        file.write('\n'.join(updated) + '\n')
    os.replace(temporary, path)


def db_credential_transition() -> None:
    """Give an existing installation an independent restricted application role.

    Idempotent: rerunning after an interruption changes the application password
    again, re-grants the same least-privilege set and rewrites the private env
    atomically. The database, volumes and catalog are never deleted or recreated.
    """
    values = read_env()
    if database_mode(values) == 'external':
        raise Failure('db-credential-transition manages the bundled PostgreSQL role only. '
                      'External database roles and credentials are owned by the installation '
                      'owner; rotate them with the external server administrator and update '
                      'MELODEE_DB_ADMIN_URL and MELODEE_DB_APP_URL in the private .env.')
    if values.get('MELODEE_APP_DB_PASSWORD'):
        print('An application credential is already configured; rotating it to a new '
              'independent value.')
    project = values['COMPOSE_PROJECT_NAME']
    resources = project_resources(project)
    if not resources['containers']:
        raise Failure(f'No Compose containers were found for project {project}. Start the '
                      'installation first; transition never creates or recreates a database.')
    password = secrets.token_hex(32)
    while password == values['MELODEE_DB_PASSWORD']:
        password = secrets.token_hex(32)
    database = 'melodee'
    sql = f"""
DO $$
BEGIN
  IF NOT EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'melodee_app') THEN
    CREATE ROLE melodee_app LOGIN;
  END IF;
END
$$;
ALTER ROLE melodee_app WITH LOGIN PASSWORD '{password}'
  NOSUPERUSER NOCREATEDB NOCREATEROLE NOREPLICATION NOBYPASSRLS;
REVOKE ALL ON DATABASE "{database}" FROM melodee_app;
GRANT CONNECT, TEMPORARY ON DATABASE "{database}" TO melodee_app;
GRANT USAGE ON SCHEMA public TO melodee_app;
GRANT SELECT, INSERT, UPDATE, DELETE ON ALL TABLES IN SCHEMA public TO melodee_app;
GRANT USAGE, SELECT ON ALL SEQUENCES IN SCHEMA public TO melodee_app;
GRANT EXECUTE ON ALL FUNCTIONS IN SCHEMA public TO melodee_app;
ALTER DEFAULT PRIVILEGES IN SCHEMA public
  GRANT SELECT, INSERT, UPDATE, DELETE ON TABLES TO melodee_app;
ALTER DEFAULT PRIVILEGES IN SCHEMA public
  GRANT USAGE, SELECT ON SEQUENCES TO melodee_app;
ALTER DEFAULT PRIVILEGES IN SCHEMA public
  GRANT EXECUTE ON FUNCTIONS TO melodee_app;
"""
    compose(values, 'exec', '-T', 'postgres', 'psql', '-U', 'melodee', '-d', database,
            '-v', 'ON_ERROR_STOP=1', '-c', sql, stdout=subprocess.DEVNULL)
    # Verify the new credential over TCP, never printing it.
    verify = ("SELECT rolsuper::text || '|' || rolcreatedb::text || '|' || "
              "rolcreaterole::text || '|' || rolreplication::text || '|' || "
              "rolbypassrls::text FROM pg_roles WHERE rolname = current_user")
    environment = clean_environment()
    environment['PGPASSWORD'] = password
    result = subprocess.run(
        compose_cmd(values, 'exec', '-T', '-e', 'PGPASSWORD', 'postgres', 'psql',
                    '-h', '127.0.0.1', '-U', 'melodee_app', '-d', database,
                    '-tAc', verify),
        cwd=ROOT, env=environment, capture_output=True, text=True, check=False)
    if result.returncode != 0 or result.stdout.strip() != 'false|false|false|false|false':
        raise Failure('The application credential could not authenticate with the expected '
                      'restricted role attributes; no env change was written. Fix the database '
                      'role and rerun this command.')
    for statement in ('CREATE ROLE transition_must_fail', 'CREATE DATABASE transition_must_fail'):
        denied = subprocess.run(
            compose_cmd(values, 'exec', '-T', '-e', 'PGPASSWORD', 'postgres', 'psql',
                        '-h', '127.0.0.1', '-U', 'melodee_app', '-d', database,
                        '-v', 'ON_ERROR_STOP=1', '-c', statement),
            cwd=ROOT, env=environment, capture_output=True, text=True, check=False)
        if denied.returncode == 0:
            raise Failure('The application role unexpectedly executed a privileged statement; '
                          'the database role is not least-privilege. No env change was written.')
    _replace_env_value(ENV, 'MELODEE_APP_DB_PASSWORD', password)
    print('Application database credential transitioned. The bootstrap credential is unchanged '
          'and remains unused by the long-running API.')
    compose(values, 'up', '-d', 'api')
    print('API container recreated with the restricted application credential.')


def status(values: dict[str, str]) -> None:
    try:
        lock = read_lock()
        print(f'Release lock: {lock["status"]} ({lock["distribution_version"]}).')
    except (Failure, OSError, ValueError) as exc:
        print(f'Release lock: INVALID ({exc}).')
    mode = database_mode(values)
    print(f'Database mode: {mode}.')
    if mode == 'external':
        print(f'External database target: {redact_database_url(values["MELODEE_DB_ADMIN_URL"])} '
              '(server lifecycle owned by the installation owner).')
    else:
        print('Bundled PostgreSQL: managed by this Compose project on the private database network.')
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


def cli_ca_bundle(environ=None) -> Path | None:
    """Validate an optional host CA bundle for the CLI container.

    Returns ``None`` when neither accepted variable is set. A supplied bundle
    must be an absolute, regular, non-symlink PEM certificate file without
    private-key material. It is mounted read-only; verification is never
    disabled and the bundle is never copied into the workspace or image.
    """
    source = os.environ if environ is None else environ
    provided = [(key, source.get(key, '')) for key in CA_HOST_KEYS if source.get(key)]
    if not provided:
        return None
    if len(provided) > 1:
        raise Failure('Set only one of MELODEE_CA_FILE or MELODEE_CA_BUNDLE for the CLI.')
    key, value = provided[0]
    path = Path(value)
    if not path.is_absolute():
        raise Failure(f'{key}: use an absolute host path to a PEM certificate bundle.')
    if path.is_symlink():
        raise Failure(f'{key}: refusing a symlink; provide the certificate file itself.')
    if not path.is_file():
        raise Failure(f'{key}: bundle is not a regular file.')
    size = path.stat().st_size
    if size == 0 or size > CA_MAX_BYTES:
        raise Failure(f'{key}: bundle must be 1 byte..{CA_MAX_BYTES} bytes.')
    if stat.S_IMODE(path.stat().st_mode) & 0o022:
        raise Failure(f'{key}: bundle must not be group/world writable.')
    if not os.access(path, os.R_OK):
        raise Failure(f'{key}: bundle is not readable by the current operator.')
    content = path.read_text(encoding='utf-8', errors='replace')
    if 'PRIVATE KEY' in content:
        raise Failure(f'{key}: bundle must contain certificates only, not private keys.')
    if 'BEGIN CERTIFICATE' not in content:
        raise Failure(f'{key}: bundle contains no PEM certificate.')
    return path


def cli_compose_args(values: dict[str, str], args: list[str], ca_bundle: Path | None) -> list[str]:
    """Build the `docker compose run` argument vector for the CLI service."""
    extra: list[str] = []
    if ca_bundle is not None:
        extra = ['--env', f'MELODEE_CA_FILE={CA_CONTAINER_PATH}',
                 '--volume', f'{ca_bundle}:{CA_CONTAINER_PATH}:ro']
    return ['--profile', 'tools', 'run', '--rm', '--no-deps',
            *terminal_args(), *extra, '--user', f'{os.getuid()}:{os.getgid()}', 'cli',
            '--server', 'https://' + values['MELODEE_HOSTNAME'], *args]


def cli(args: list[str]) -> int:
    candidate = bool(args and args[0] == '--system-candidate')
    if candidate:
        args = args[1:]
    values = preflight(candidate)
    if not args:
        args = ['--help']
    # No host secrets automatically propagated; token-file in workspace only if
    # explicitly requested by the operator. No privileged keyring integration.
    # An optional public CA bundle is the only additional host input.
    ca_bundle = cli_ca_bundle()
    cmd = compose_cmd(values, *cli_compose_args(values, args, ca_bundle))
    return subprocess.run(cmd, env=clean_environment(), cwd=ROOT).returncode


def postgres_client_environment(values: dict[str, str], url: str) -> tuple[dict[str, str], list[str]]:
    """Environment and mounts for a one-shot PostgreSQL client container.

    Credentials travel in the container environment, never in process arguments.
    The optional CA directory is mounted read-only at the path preflight requires.
    """
    from urllib.parse import parse_qsl, unquote, urlsplit
    parsed = urlsplit(url)
    target = parse_database_url(url, 'database URL')
    environment = clean_environment()
    pg_host = ('host.docker.internal'
               if target['host'] in {'127.0.0.1', 'localhost', '::1'} else target['host'])
    environment.update({
        'PGHOST': pg_host,
        'PGPORT': str(target['port']),
        'PGDATABASE': target['database'],
        'PGUSER': target['user'],
        'PGCONNECT_TIMEOUT': '15',
    })
    password = unquote(parsed.password or '')
    if password:
        environment['PGPASSWORD'] = password
    mapping = {'sslmode': 'PGSSLMODE', 'sslrootcert': 'PGSSLROOTCERT',
               'sslcert': 'PGSSLCERT', 'sslkey': 'PGSSLKEY',
               'connect_timeout': 'PGCONNECT_TIMEOUT', 'application_name': 'PGAPPNAME',
               'options': 'PGOPTIONS', 'target_session_attrs': 'PGTARGETSESSIONATTRS'}
    mounts: list[str] = ['--add-host', 'host.docker.internal:host-gateway']
    for key, value in parse_qsl(parsed.query, keep_blank_values=True):
        if key in mapping:
            environment[mapping[key]] = value
    if target.get('sslrootcert'):
        ca_path = resolved(values.get('MELODEE_DB_TLS_CA_PATH', './config/db'))
        mounts += ['-v', f'{ca_path}:/etc/melodee-db:ro']
    return environment, mounts


def database_server_major(values: dict[str, str], url: str) -> int:
    """Query the server major with the configured client, using environment credentials."""
    environment, mounts = postgres_client_environment(values, url)
    result = subprocess.run(
        ['docker', 'run', '--rm', *mounts, '--env', 'PGHOST', '--env', 'PGPORT',
         '--env', 'PGDATABASE', '--env', 'PGUSER', '--env', 'PGCONNECT_TIMEOUT',
         '--env', 'PGPASSWORD', '--env', 'PGSSLMODE', '--env', 'PGSSLROOTCERT',
         '--env', 'PGSSLCERT', '--env', 'PGSSLKEY', '--env', 'PGAPPNAME',
         '--env', 'PGOPTIONS', '--env', 'PGTARGETSESSIONATTRS',
         client_image(values), 'psql', '-tAc', 'SHOW server_version_num'],
        env=environment, cwd=ROOT, capture_output=True, text=True, check=False)
    if result.returncode != 0:
        detail = ((result.stdout or '') + (result.stderr or '')).strip()
        raise Failure('Could not query the external PostgreSQL server: '
                      f'{detail.splitlines()[-1] if detail else "no output"}. '
                      'Check MELODEE_DB_ADMIN_URL, network access and TLS configuration.')
    raw = (result.stdout or '').strip()
    if not raw.isdigit():
        raise Failure('The external PostgreSQL server did not report a version number.')
    return int(raw)//10000


def db_backup(values: dict[str, str]) -> None:
    target = ROOT / 'backups'
    target.mkdir(mode=0o700, exist_ok=True)
    if target.is_symlink() or stat.S_IMODE(target.stat().st_mode) & 0o077:
        raise Failure('Backup directory must be private and not a symlink.')
    stamp = dt.datetime.now(dt.timezone.utc).strftime('%Y%m%dT%H%M%SZ')
    dest = target / f'melodee-db-{stamp}-{secrets.token_hex(3)}.dump'
    try:
        if database_mode(values) == 'external':
            url = values['MELODEE_DB_ADMIN_URL']
            require_local_image(client_image(values), 'database backup')
            target_parse = parse_database_url(url, 'MELODEE_DB_ADMIN_URL')
            server_major = database_server_major(values, url)
            client_major = runtime_major(client_tool_version(client_image(values)))
            if client_major < server_major:
                raise Failure(f'PostgreSQL client major {client_major} cannot dump server major '
                              f'{server_major}. Configure MELODEE_DB_CLIENT_IMAGE with a matching '
                              'immutable postgres client image.')
            environment, mounts = postgres_client_environment(values, url)
            with os.fdopen(os.open(dest, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600), 'wb') as out:
                subprocess.run(
                    ['docker', 'run', '--rm', *mounts, '--env', 'PGHOST', '--env', 'PGPORT',
                     '--env', 'PGDATABASE', '--env', 'PGUSER', '--env', 'PGCONNECT_TIMEOUT',
                     '--env', 'PGPASSWORD', '--env', 'PGSSLMODE', '--env', 'PGSSLROOTCERT',
                     '--env', 'PGSSLCERT', '--env', 'PGSSLKEY', '--env', 'PGAPPNAME',
                     '--env', 'PGOPTIONS', '--env', 'PGTARGETSESSIONATTRS',
                     client_image(values), 'pg_dump', '-Fc', '-d', target_parse['database']],
                    env=environment, cwd=ROOT, check=True, stdout=out)
        else:
            with os.fdopen(os.open(dest, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600), 'wb') as out:
                compose(values, 'exec', '-T', 'postgres', 'pg_dump', '-U', 'melodee', '-d', 'melodee',
                        '-Fc', stdout=out)
        with dest.open('rb') as file:
            digest = hashlib.file_digest(file, 'sha256').hexdigest()
        private_write(dest.with_suffix('.dump.sha256'), f'{digest}  {dest.name}\n')
    except BaseException:
        dest.unlink(missing_ok=True)
        raise
    print(f'Database-only backup: {dest.name}. NOT a complete system backup.')
    print('Snapshot all registered media/protected-object storage separately; see docs/backup-restore.md.')
    return dest


def verify_db_backup(values: dict[str, str], dump_path: Path) -> int:
    """Verify a pg_dump custom archive is readable via `pg_restore -l`."""
    if not dump_path.is_file():
        raise Failure(f'Backup archive not found: {dump_path}')
    if database_mode(values) == 'external':
        proc = subprocess.run(
            ['docker', 'run', '--rm', '-v', f'{dump_path.parent}:/backups:ro',
             client_image(values), 'pg_restore', '-l', f'/backups/{dump_path.name}'],
            cwd=ROOT, capture_output=True, text=True, check=False,
        )
    else:
        with dump_path.open('rb') as inp:
            proc = subprocess.run(
                ['docker', 'compose', '--project-name', values['COMPOSE_PROJECT_NAME'],
                 '-f', 'compose.yaml', 'exec', '-T', 'postgres', 'pg_restore', '-l'],
                cwd=ROOT, stdin=inp, capture_output=True, text=True, check=False,
            )
    if proc.returncode != 0:
        raise Failure(f'Backup verification (pg_restore -l) failed for {dump_path.name}: {proc.stderr.strip()}')
    lines = [line for line in proc.stdout.splitlines() if line.strip() and not line.lstrip().startswith(';')]
    if not lines:
        raise Failure(f'Backup verification returned 0 TOC entries for {dump_path.name}')
    print(f'Verified backup archive {dump_path.name} ({len(lines)} TOC entries).')
    return len(lines)


def sync_env_image_pins_from_lock(env_path: Path = ENV, lock_path: Path | None = None) -> dict[str, str]:
    """Update only the four first-party image pins in `.env` from `versions.lock.json`."""
    lock = json.loads((lock_path or (ROOT / 'versions.lock.json')).read_text(encoding='utf-8'))
    components = lock.get('components', {})
    updates = {
        components[name]['env']: components[name]['image']
        for name in ('api', 'admin-ui', 'auth-ui', 'cli')
        if name in components and components[name].get('env') and components[name].get('image')
    }
    if not updates:
        raise Failure('versions.lock.json contains no first-party image references to sync.')
    lines = env_path.read_text(encoding='utf-8').splitlines()
    seen: set[str] = set()
    out: list[str] = []
    for line in lines:
        match = re.match(r'^([A-Z0-9_]+)=.*', line)
        if match and match.group(1) in updates:
            key = match.group(1)
            out.append(f'{key}={updates[key]}')
            seen.add(key)
        else:
            out.append(line)
    for key, val in updates.items():
        if key not in seen:
            out.append(f'{key}={val}')
    tmp_path = env_path.with_name(f'.{env_path.name}.update.{os.getpid()}')
    try:
        private_write(tmp_path, '\n'.join(out) + '\n')
        os.replace(tmp_path, env_path)
    except BaseException:
        tmp_path.unlink(missing_ok=True)
        raise
    return updates


def update_stack(candidate: bool, skip_backup: bool = False) -> None:
    """Safely update a running installation from `versions.lock.json` in one command."""
    values = preflight(candidate)
    if not skip_backup:
        dump_path = db_backup(values)
        verify_db_backup(values, dump_path)
    updated = sync_env_image_pins_from_lock()
    print(f'Synced image pins from versions.lock.json: {", ".join(sorted(updated))}')
    values = preflight(candidate, database_check=False)
    pull_images(values)
    compose(values, 'up', '-d')
    status(values)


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
    conf.add_argument('--database-mode', choices=sorted(DATABASE_MODES), default='bundled',
                      help='bundled (default) or an owner-managed external PostgreSQL server')
    conf.add_argument('--db-admin-url', default=None,
                      help='external migration/backup PostgreSQL URL (never printed)')
    conf.add_argument('--db-app-url', default=None,
                      help='external restricted runtime PostgreSQL URL (never printed)')
    conf.add_argument('--edge-mode', choices=sorted(EDGE_MODES), default='tls',
                      help='tls (default) or proxy-front (plain HTTP behind an operator TLS proxy).')
    conf.add_argument('--edge-port', default='',
                      help='Published plain-HTTP port for proxy-front mode (default 5000).')
    conf.add_argument('--db-client-image', default=None,
                      help='immutable postgres client image matching the external server major')
    for action in ('preflight', 'pull', 'install', 'start', 'update', 'status', 'stop', 'bootstrap', 'db-backup',
                   'smoke', 'storage-check', 'storage-init', 'ready', 'db-credential-transition'):
        sub = subs.add_parser(action)
        sub.add_argument('--candidate', action='store_true',
                         help='Allow a fully pinned candidate lock (deploy actions only)')
        if action == 'update':
            sub.add_argument('--skip-backup', action='store_true',
                             help='Skip pre-update database backup (not recommended for production)')
        if action == 'bootstrap':
            sub.add_argument('--name', required=True)
        if action == 'install':
            sub.add_argument('--resume', action='store_true',
                             help='Continue a partially created project instead of refusing existing resources')
            sub.add_argument('--storage-name', default='Library')
            sub.add_argument('--storage-kind', default='local',
                             choices=['local', 'nas', 'nfs', 'other'])
        if action == 'storage-init':
            sub.add_argument('--name', default='Library')
            sub.add_argument('--kind', default='local', choices=['local', 'nas', 'nfs', 'other'])
    args = parser.parse_args()
    if args.action == 'configure':
        configure(args.hostname, args.bind_ip, args.project, args.database_mode,
                  args.db_admin_url, args.db_app_url, args.db_client_image,
                  edge_mode=args.edge_mode, edge_port=args.edge_port)
        return 0
    if args.action == 'db-credential-transition':
        db_credential_transition()
        return 0
    if args.action == 'update':
        update_stack(args.candidate, skip_backup=args.skip_backup)
        return 0
    if args.action in CONFIG_ONLY_ACTIONS:
        values = read_env()
        warn_non_loopback_bind(values)
    elif args.action in {'pull', 'install'}:
        # These actions retrieve images before external database validation.
        values = preflight(args.candidate, database_check=False)
    else:
        values = preflight(args.candidate)
    if args.action == 'preflight':
        print('Configuration, pins, Compose interpolation and the selected database '
              'topology checked. Not system qualification.')
    elif args.action == 'pull':
        pull_images(values)
    elif args.action == 'install':
        install(values, resume=args.resume, storage_name=args.storage_name, storage_kind=args.storage_kind)
    elif args.action == 'start':
        compose(values, 'up', '-d')
    elif args.action == 'storage-check':
        storage_probe(values)
    elif args.action == 'storage-init':
        register_volume(values, args.name, args.kind)
    elif args.action == 'ready':
        wait_ready(values)
    elif args.action == 'status':
        status(values)
    elif args.action == 'stop':
        stop(values)
    elif args.action == 'bootstrap':
        if not sys.stdin.isatty() or not sys.stdout.isatty():
            raise Failure('Bootstrap prints a one-time secret; run from a private interactive terminal.')
        compose_with_database_url(values, admin_database_url(values), 'run', '--rm', '--no-deps',
                                  '-e', 'MELODEE_DATABASE_URL', 'api', 'bootstrap',
                                  '--name', args.name)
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
