#!/usr/bin/env python3
"""Reproducible static checks: local Markdown links and nginx configuration syntax.

No network or Docker is required. The nginx check needs an `nginx` binary (CI
installs one); when it is unavailable the check reports NOT RUN instead of
claiming a pass. Both templates are rendered with synthetic values into a
disposable prefix, never into the repository or a live edge.
"""
from __future__ import annotations

import argparse
import re
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
LINK_RE = re.compile(r'!?\[[^\]]*\]\(([^)]+)\)')
FENCE_RE = re.compile(r'^\s*(```|~~~)')
MD_ROOTS = ('README.md', 'AGENTS.md', 'CHANGELOG.md', 'CONTRIBUTING.md', 'SECURITY.md', 'NOTICE.md')


def markdown_files() -> list[Path]:
    files = [ROOT / name for name in MD_ROOTS if (ROOT / name).is_file()]
    for directory in ('docs', 'design', 'graphics', '.github'):
        files.extend(sorted((ROOT / directory).rglob('*.md')))
    return files


def check_links() -> list[tuple[str, str]]:
    broken: list[tuple[str, str]] = []
    for path in markdown_files():
        in_fence = False
        for line in path.read_text().splitlines():
            if FENCE_RE.match(line):
                in_fence = not in_fence
                continue
            if in_fence:
                continue
            for match in LINK_RE.finditer(line):
                target = match.group(1).strip()
                if not target or target.startswith(('http://', 'https://', '#', 'mailto:')):
                    continue
                # Absolute paths are website routes published by Docusaurus, not
                # local repository files; the website output checker validates them.
                if target.startswith('/'):
                    continue
                target = target.split('#', 1)[0]
                if target and not (path.parent / target).exists():
                    broken.append((str(path.relative_to(ROOT)), target))
    return broken


def substitute(text: str, values: dict[str, str]) -> str:
    for key, value in values.items():
        text = text.replace('${' + key + '}', value)
    return text


def self_signed_certificate(directory: Path) -> tuple[Path, Path]:
    key, cert = directory / 'privkey.pem', directory / 'fullchain.pem'
    subprocess.run(['openssl', 'req', '-x509', '-newkey', 'rsa:2048', '-nodes',
                    '-keyout', str(key), '-out', str(cert), '-days', '1',
                    '-subj', '/CN=edge.test'], check=True,
                   stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    key.chmod(0o600)
    return key, cert


def http_wrapper(prefix: Path, name: str, server_block: str) -> str:
    return f"""worker_processes 1;
pid {prefix}/{name}.pid;
error_log {prefix}/{name}-error.log notice;
events {{ worker_connections 64; }}
http {{
    access_log off;
    client_body_temp_path {prefix}/client_body;
    proxy_temp_path {prefix}/proxy_temp;
    fastcgi_temp_path {prefix}/fastcgi_temp;
    uwsgi_temp_path {prefix}/uwsgi_temp;
    scgi_temp_path {prefix}/scgi_temp;
{server_block}
}}
"""


def write_configs(prefix: Path) -> list[Path]:
    inc = prefix / 'proxy.inc'
    inc.write_text((ROOT / 'config/nginx/proxy.inc').read_text())
    streaming = prefix / 'streaming.inc'
    streaming.write_text((ROOT / 'config/nginx/streaming.inc').read_text())
    headers = prefix / 'security-headers.conf'
    headers.write_text((ROOT / 'config/auth-ui/security-headers.conf').read_text())
    key, cert = self_signed_certificate(prefix)

    edge = substitute((ROOT / 'config/nginx/default.conf.template').read_text(),
                      {'MELODEE_HOSTNAME': 'edge.test'})
    edge = (edge.replace('error_log /var/log/nginx/error.log crit;',
                         f'error_log {prefix}/edge-error.log crit;')
                .replace('/etc/nginx/conf.d/melodee-proxy.inc', str(inc))
                .replace('/etc/nginx/conf.d/melodee-streaming.inc', str(streaming))
                .replace('/etc/nginx/tls/fullchain.pem', str(cert))
                .replace('/etc/nginx/tls/privkey.pem', str(key))
                .replace('listen 443 ssl;', 'listen 127.0.0.1:18443 ssl;'))
    edge_conf = prefix / 'edge.conf'
    edge_conf.write_text(http_wrapper(prefix, 'edge', edge))

    auth = substitute((ROOT / 'config/auth-ui/default.conf.template').read_text(),
                      {'MELODEE_UI_PORT': '18080'})
    auth = (auth.replace('error_log /var/log/nginx/error.log crit;',
                         f'error_log {prefix}/auth-error.log crit;')
                .replace('/etc/nginx/melodee-security-headers.conf', str(headers)))
    auth_conf = prefix / 'auth.conf'
    auth_conf.write_text(http_wrapper(prefix, 'auth', auth))
    return [edge_conf, auth_conf]


def check_nginx(required: bool) -> bool:
    nginx = shutil.which('nginx')
    if nginx is None or shutil.which('openssl') is None:
        print('NOT RUN: nginx/openssl unavailable; edge and Auth UI syntax were not validated.')
        return not required
    prefix = Path(tempfile.mkdtemp(prefix='melodee-nginx-'))
    try:
        configs = write_configs(prefix)
        for config in configs:
            result = subprocess.run([nginx, '-t', '-e', str(prefix / f'{config.stem}-error.log'),
                                     '-c', str(config), '-p', str(prefix)],
                                    capture_output=True, text=True)
            if result.returncode != 0:
                print(f'FAIL: nginx -t rejected {config.name}:\n{result.stderr.strip()}', file=sys.stderr)
                return False
            print(f'PASS: nginx -t {config.name}')
    finally:
        # A containerized nginx may have created root-owned temp paths.
        shutil.rmtree(prefix, ignore_errors=True)
    print(f'PASS: nginx configuration syntax (nginx {subprocess.run([nginx, "-v"], capture_output=True, text=True, check=True).stderr.strip()}).')
    return True


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--require-nginx', action='store_true',
                        help='Fail when nginx is unavailable instead of reporting NOT RUN')
    args = parser.parse_args()
    broken = check_links()
    if broken:
        for source, target in broken:
            print(f'FAIL: broken local link {source} -> {target}', file=sys.stderr)
        return 1
    print(f'PASS: local Markdown links ({len(markdown_files())} files).')
    return 0 if check_nginx(args.require_nginx) else 1


if __name__ == '__main__':
    sys.exit(main())
