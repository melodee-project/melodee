#!/usr/bin/env python3
"""Reproducible static checks: local Markdown links and nginx configuration syntax.

No network or Docker is required. The nginx check needs an `nginx` binary (CI
installs one); when it is unavailable the check reports NOT RUN instead of
claiming a pass. Both templates are rendered with synthetic values into a
disposable prefix, never into the repository or a live edge.
"""
from __future__ import annotations

import argparse
import http.client
import re
import shutil
import socket
import subprocess
import sys
import tempfile
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
LINK_RE = re.compile(r'!?\[[^\]]*\]\(([^)]+)\)')
FENCE_RE = re.compile(r'^\s*(```|~~~)')
MD_ROOTS = ('README.md', 'AGENTS.md', 'CHANGELOG.md', 'CONTRIBUTING.md', 'SECURITY.md', 'NOTICE.md')
ADD_HEADER_RE = re.compile(r'^\s*add_header\s+([^\s]+)\s+"([^"]*)"\s+always;\s*$', re.MULTILINE)
AUTH_HEADERS_AUTHORITATIVE = ROOT / 'auth-ui/deploy/nginx/security-headers.conf'
AUTH_HEADERS_VENDORED = ROOT / 'config/auth-ui/security-headers.conf'
AUTH_CONFIGS = (
    (ROOT / 'config/auth-ui/default.conf.template', '/etc/nginx/melodee-security-headers.conf'),
    (ROOT / 'config/dev/auth-ui/default.conf.template', '/etc/nginx/snippets/melodee-security-headers.conf'),
)
REQUIRED_AUTH_HEADERS = (
    'Content-Security-Policy',
    'Cross-Origin-Opener-Policy',
    'Cross-Origin-Resource-Policy',
    'Permissions-Policy',
    'Referrer-Policy',
    'X-Content-Type-Options',
    'X-Frame-Options',
    'X-Permitted-Cross-Domain-Policies',
)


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
    auth_headers = prefix / 'auth-security-headers.conf'
    auth_headers.write_text((ROOT / 'config/auth-ui/security-headers.conf').read_text())
    key, cert = self_signed_certificate(prefix)

    edge = substitute((ROOT / 'config/nginx/default.conf.template').read_text(),
                      {'MELODEE_HOSTNAME': 'edge.test',
                       'MELODEE_ARTWORK_MAX_BYTES': '52428800'})
    edge = (edge.replace('error_log /var/log/nginx/error.log crit;',
                         f'error_log {prefix}/edge-error.log crit;')
                .replace('/etc/nginx/conf.d/melodee-proxy.inc', str(inc))
                .replace('/etc/nginx/conf.d/melodee-streaming.inc', str(streaming))
                .replace('/etc/nginx/melodee-auth-security-headers.conf', str(auth_headers))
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


def read_add_headers(path: Path) -> dict[str, str]:
    """Map header name -> value for an nginx `add_header ... always` snippet."""
    return {name: value for name, value in ADD_HEADER_RE.findall(path.read_text())}


def check_auth_header_policy() -> list[str]:
    """The composed edge must carry the Auth UI's reviewed header policy."""
    problems = []
    authoritative = read_add_headers(AUTH_HEADERS_AUTHORITATIVE)
    vendored = read_add_headers(AUTH_HEADERS_VENDORED)
    if not authoritative:
        return [f'{AUTH_HEADERS_AUTHORITATIVE.relative_to(ROOT)} defines no add_header directives']
    for name in REQUIRED_AUTH_HEADERS:
        if name not in authoritative:
            problems.append(f'authoritative Auth UI policy is missing {name}')
        if name not in vendored:
            problems.append(f'composed Auth UI edge is missing {name}; copy the reviewed policy')
        elif vendored[name] != authoritative.get(name):
            problems.append(f'{name} differs from the reviewed Auth UI policy')
    for name in sorted(set(vendored) - set(authoritative)):
        problems.append(f'composed Auth UI edge adds an unreviewed header: {name}')
    csp = vendored.get('Content-Security-Policy', '')
    if "'unsafe-eval'" in csp:
        problems.append("Auth UI CSP must not allow 'unsafe-eval'")
    if 'frame-ancestors' not in csp or "frame-ancestors 'none'" not in csp:
        problems.append("Auth UI CSP must keep frame-ancestors 'none'")
    if 'script-src' not in csp:
        problems.append('Auth UI CSP must constrain script-src')
    if 'https://accounts.google.com' not in csp:
        problems.append('Auth UI CSP must keep the reviewed Google Identity Services origins')
    permissions = vendored.get('Permissions-Policy', '')
    if 'publickey-credentials-get' in permissions:
        problems.append('Auth UI Permissions-Policy must not restrict publickey-credentials-get (WebAuthn passkeys)')
    if 'camera=()' not in permissions or 'payment=()' not in permissions or 'usb=()' not in permissions:
        problems.append('Auth UI Permissions-Policy must keep the reviewed feature restrictions')
    for template, include in AUTH_CONFIGS:
        text = template.read_text()
        if f'include {include};' not in text.split('server {', 1)[-1].split('location', 1)[0]:
            problems.append(f'{template.relative_to(ROOT)} must include the security headers at server level')
        if text.count(f'include {include};') < 3:
            problems.append(f'{template.relative_to(ROOT)} does not include the policy for its 404/error locations')
    return problems


def free_port() -> int:
    with socket.socket() as sock:
        sock.bind(('127.0.0.1', 0))
        return sock.getsockname()[1]


def request(port: int, path: str) -> tuple[int, dict[str, str], bytes]:
    conn = http.client.HTTPConnection('127.0.0.1', port, timeout=5)
    conn.request('GET', path)
    response = conn.getresponse()
    body = response.read()
    headers = {key.lower(): value for key, value in response.getheaders()}
    conn.close()
    return response.status, headers, body


def check_auth_headers_runtime(required: bool) -> bool:
    """Run each Auth UI listener and assert headers on 200 and 404 responses."""
    nginx = shutil.which('nginx')
    if nginx is None:
        print('NOT RUN: nginx unavailable; Auth UI response headers were not exercised.')
        return not required
    ok = True
    for template, _include in AUTH_CONFIGS:
        prefix = Path(tempfile.mkdtemp(prefix='melodee-auth-headers-'))
        # A CI runner and a containerized nginx may use different worker uids;
        # keep the disposable tree world-readable but never writable.
        prefix.chmod(0o755)
        process = None
        try:
            headers_file = prefix / 'melodee-security-headers.conf'
            headers_file.write_text(AUTH_HEADERS_VENDORED.read_text())
            headers_file.chmod(0o644)
            document_root = prefix / 'html'
            document_root.mkdir()
            document_root.chmod(0o755)
            (document_root / 'index.html').write_text('<!doctype html><title>auth</title>')
            (document_root / 'index.html').chmod(0o644)
            port = free_port()
            server_block = substitute(template.read_text(), {'MELODEE_UI_PORT': str(port)})
            server_block = (server_block
                            .replace('/etc/nginx/melodee-security-headers.conf', str(headers_file))
                            .replace('/etc/nginx/snippets/melodee-security-headers.conf', str(headers_file))
                            .replace('root /usr/share/nginx/html;', f'root {document_root};')
                            .replace('error_log /var/log/nginx/error.log crit;',
                                     f'error_log {prefix}/auth-error.log crit;')
                            .replace('listen ' + str(port) + ';', f'listen 127.0.0.1:{port};'))
            config = prefix / 'auth.conf'
            config.write_text(http_wrapper(prefix, 'auth-headers', server_block))
            process = subprocess.Popen([nginx, '-e', str(prefix / 'auth-error.log'), '-c', str(config),
                                        '-p', str(prefix), '-g', 'daemon off;'],
                                       stdout=subprocess.DEVNULL, stderr=subprocess.PIPE, text=True)
            deadline = time.time() + 10
            while True:
                if process.poll() is not None:
                    print(f'FAIL: Auth UI nginx exited for {template.relative_to(ROOT)}:\n'
                          f'{(process.stderr.read() if process.stderr else "").strip()}', file=sys.stderr)
                    ok = False
                    break
                try:
                    with socket.create_connection(('127.0.0.1', port), timeout=0.2):
                        break
                except OSError:
                    if time.time() > deadline:
                        print(f'FAIL: Auth UI nginx did not start for {template.relative_to(ROOT)}', file=sys.stderr)
                        ok = False
                        break
                    time.sleep(0.05)
            if not ok:
                continue
            for path, expected_status in (('/auth/login', 200), ('/index.html', 200),
                                          ('/assets/missing.js', 404), ('/nope', 404),
                                          ('/version.json', 404)):
                status, headers, body = request(port, path)
                if status != expected_status:
                    print(f'FAIL: {template.relative_to(ROOT)} {path} returned {status}, '
                          f'expected {expected_status}', file=sys.stderr)
                    ok = False
                    continue
                if expected_status == 200 and b'<!doctype html>' not in body.lower():
                    print(f'FAIL: {template.relative_to(ROOT)} {path} did not serve the index document',
                          file=sys.stderr)
                    ok = False
                for name in REQUIRED_AUTH_HEADERS:
                    if name.lower() not in headers:
                        print(f'FAIL: {template.relative_to(ROOT)} {path} ({status}) is missing {name}; '
                              'the policy must use `always` so errors and redirects carry it too',
                              file=sys.stderr)
                        ok = False
            print(f'PASS: Auth UI response headers on 200/404 for {template.relative_to(ROOT)}.')
        finally:
            if process and process.poll() is None:
                process.terminate()
                try:
                    process.wait(timeout=10)
                except subprocess.TimeoutExpired:
                    process.kill()
                    process.wait()
            shutil.rmtree(prefix, ignore_errors=True)
    return ok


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
    policy_problems = check_auth_header_policy()
    if policy_problems:
        for problem in policy_problems:
            print(f'FAIL: {problem}', file=sys.stderr)
        return 1
    print('PASS: composed Auth UI edge carries the reviewed security header policy.')
    if not check_nginx(args.require_nginx):
        return 1
    return 0 if check_auth_headers_runtime(args.require_nginx) else 1


if __name__ == '__main__':
    sys.exit(main())
