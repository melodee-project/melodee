"""Edge routing integration test: real nginx, synthetic upstreams, no images.

This exercises the candidate same-origin edge contract without any Melodee
component image: Python HTTP servers stand in for the API, Auth UI and Admin UI,
and the nginx template is rendered into a disposable prefix. It validates route
precedence, redirects, the 404 catch-all, host rejection, forwarded client
address handling and the public-share rate limit.

Requires `nginx` and `openssl`; skipped otherwise. CI installs nginx and runs it
with --require-nginx so a skip cannot masquerade as a pass.
"""
from __future__ import annotations

import http.client
import http.server
import json
import shutil
import socket
import ssl
import subprocess
import tempfile
import threading
import time
import unittest
from pathlib import Path
from urllib.parse import urlparse

ROOT = Path(__file__).resolve().parents[1]
NGINX = shutil.which('nginx')
OPENSSL = shutil.which('openssl')
HOST = 'edge.test'


def free_port() -> int:
    with socket.socket() as sock:
        sock.bind(('127.0.0.1', 0))
        return sock.getsockname()[1]


class StubHandler(http.server.BaseHTTPRequestHandler):
    service = 'stub'

    def do_GET(self):  # noqa: N802 (http.server API)
        body = json.dumps({'service': self.service, 'path': self.path,
                           'xff': self.headers.get('X-Forwarded-For'),
                           'xfp': self.headers.get('X-Forwarded-Port'),
                           'xfhost': self.headers.get('X-Forwarded-Host'),
                           'request_id': self.headers.get('X-Request-Id'),
                           'host': self.headers.get('Host')}).encode()
        self.send_response(200)
        self.send_header('Content-Type', 'application/json')
        self.send_header('Content-Length', str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def log_message(self, *args):
        pass


class StubUpstream:
    def __init__(self, name: str):
        handler = type(f'Handler-{name}', (StubHandler,), {'service': name})
        self.server = http.server.ThreadingHTTPServer(('127.0.0.1', 0), handler)
        self.port = self.server.server_address[1]
        self.thread = threading.Thread(target=self.server.serve_forever, daemon=True)

    def __enter__(self):
        self.thread.start()
        return self

    def __exit__(self, *exc):
        self.server.shutdown()
        self.server.server_close()
        self.thread.join(timeout=5)


def request(port: int, path: str, host: str = HOST,
            extra_headers: dict[str, str] | None = None) -> tuple[int, dict[str, str], dict]:
    context = ssl._create_unverified_context()
    conn = http.client.HTTPSConnection('127.0.0.1', port, context=context, timeout=5)
    conn.request('GET', path, headers={'Host': host, **(extra_headers or {})})
    response = conn.getresponse()
    body = response.read()
    headers = {key.lower(): value for key, value in response.getheaders()}
    conn.close()
    try:
        payload = json.loads(body or b'{}')
    except json.JSONDecodeError:
        payload = {}
    return response.status, headers, payload


@unittest.skipUnless(NGINX and OPENSSL, 'nginx and openssl are required for the edge routing test')
class EdgeRoutingTest(unittest.TestCase):
    def setUp(self):
        self.prefix = Path(tempfile.mkdtemp(prefix='melodee-edge-'))
        self.log = open(self.prefix / 'nginx-output.log', 'w')  # noqa: SIM115 (closed in tearDown)
        self.stubs = {name: StubUpstream(name) for name in ('api', 'auth', 'admin')}
        for stub in self.stubs.values():
            stub.__enter__()
        self.port = free_port()
        self.nginx: subprocess.Popen | None = None
        try:
            self._start()
        except BaseException:
            self._cleanup()
            raise

    def _write_config(self) -> Path:
        key, cert = self.prefix / 'privkey.pem', self.prefix / 'fullchain.pem'
        subprocess.run([OPENSSL, 'req', '-x509', '-newkey', 'rsa:2048', '-nodes',
                        '-keyout', str(key), '-out', str(cert), '-days', '1',
                        '-subj', f'/CN={HOST}'], check=True,
                       stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        key.chmod(0o600)
        proxy_inc = self.prefix / 'proxy.inc'
        proxy_inc.write_text((ROOT / 'config/nginx/proxy.inc').read_text())
        auth_headers = self.prefix / 'auth-security-headers.conf'
        auth_headers.write_text((ROOT / 'config/auth-ui/security-headers.conf').read_text())
        streaming_inc = self.prefix / 'streaming.inc'
        streaming_inc.write_text((ROOT / 'config/nginx/streaming.inc').read_text())
        edge = (ROOT / 'config/nginx/default.conf.template').read_text()
        edge = edge.replace('${MELODEE_HOSTNAME}', HOST)
        edge = edge.replace('${MELODEE_ARTWORK_MAX_BYTES}', '52428800')
        edge = edge.replace('resolver 127.0.0.11 valid=10s ipv6=off;', '')
        edge = edge.replace('http://api:8080', f'http://127.0.0.1:{self.stubs["api"].port}')
        edge = edge.replace('http://auth-ui:8080', f'http://127.0.0.1:{self.stubs["auth"].port}')
        edge = edge.replace('http://admin-ui:8080', f'http://127.0.0.1:{self.stubs["admin"].port}')
        # Use literal upstream addresses so the test also works with nginx builds
        # that resolve variables differently; production keeps the variables.
        edge = edge.replace('proxy_pass $api;', f'proxy_pass http://127.0.0.1:{self.stubs["api"].port};')
        edge = edge.replace('proxy_pass $auth;', f'proxy_pass http://127.0.0.1:{self.stubs["auth"].port};')
        edge = edge.replace('proxy_pass $admin;', f'proxy_pass http://127.0.0.1:{self.stubs["admin"].port};')
        edge = edge.replace('/etc/nginx/conf.d/melodee-proxy.inc', str(proxy_inc))
        edge = edge.replace('/etc/nginx/melodee-auth-security-headers.conf', str(auth_headers))
        edge = edge.replace('/etc/nginx/conf.d/melodee-streaming.inc', str(streaming_inc))
        edge = edge.replace('/etc/nginx/tls/fullchain.pem', str(cert))
        edge = edge.replace('/etc/nginx/tls/privkey.pem', str(key))
        # The production template logs to the container's /var/log/nginx path.
        # A non-root CI runner cannot write there, so keep the server-level log in
        # the disposable prefix as well as the early/default log (-e below).
        edge = edge.replace('error_log /var/log/nginx/error.log crit;',
                            f'error_log {self.prefix}/error.log crit;')
        edge = edge.replace('listen 443 ssl;', f'listen 127.0.0.1:{self.port} ssl;')
        config = self.prefix / 'nginx.conf'
        config.write_text(f"""worker_processes 1;
pid {self.prefix}/nginx.pid;
error_log {self.prefix}/error.log notice;
events {{ worker_connections 128; }}
http {{
    access_log off;
    client_body_temp_path {self.prefix}/client_body;
    proxy_temp_path {self.prefix}/proxy_temp;
    fastcgi_temp_path {self.prefix}/fastcgi_temp;
    uwsgi_temp_path {self.prefix}/uwsgi_temp;
    scgi_temp_path {self.prefix}/scgi_temp;
{edge}
}}
""")
        return config

    def _start(self):
        config = self._write_config()
        # `-e` keeps nginx's early/default error log inside the disposable prefix;
        # without it a non-root CI runner tries to open /var/log/nginx/error.log
        # before the config's own error_log directive takes effect.
        self.nginx = subprocess.Popen([NGINX, '-e', str(self.prefix / 'error.log'),
                                       '-c', str(config), '-p', str(self.prefix),
                                       '-g', 'daemon off;'],
                                      stdout=self.log, stderr=self.log, text=True)
        deadline = time.time() + 10
        while time.time() < deadline:
            if self.nginx.poll() is not None:
                self.fail(f'nginx exited during startup:\n{(self.prefix / "nginx-output.log").read_text()}')
            try:
                with socket.create_connection(('127.0.0.1', self.port), timeout=0.2):
                    return
            except OSError:
                time.sleep(0.05)
        self.fail('nginx did not accept connections')

    def _cleanup(self):
        if self.nginx and self.nginx.poll() is None:
            self.nginx.terminate()
            try:
                self.nginx.wait(timeout=10)
            except subprocess.TimeoutExpired:
                self.nginx.kill()
                self.nginx.wait()
        for stub in self.stubs.values():
            stub.__exit__()
        self.log.close()
        shutil.rmtree(self.prefix, ignore_errors=True)

    def tearDown(self):
        self._cleanup()

    def test_ui_and_api_route_precedence(self):
        # nginx emits absolute redirects on the non-standard test port; assert
        # the path, which is the same-origin contract that matters on 443.
        status, headers, _ = request(self.port, '/', HOST)
        self.assertEqual(status, 302)
        self.assertEqual(urlparse(headers.get('location', '')).path, '/admin/')
        status, headers, _ = request(self.port, '/admin', HOST)
        self.assertEqual(status, 308)
        self.assertEqual(urlparse(headers.get('location', '')).path, '/admin/')
        status, headers, _ = request(self.port, '/auth', HOST)
        self.assertEqual(status, 308)
        self.assertEqual(urlparse(headers.get('location', '')).path, '/auth/login')

        expected = [
            ('/admin/index.html', 'admin'),
            ('/auth/login', 'auth'),
            ('/user/maya', 'auth'),
            ('/assets/app.js', 'auth'),
            ('/version.json', 'auth'),
            ('/api/v1/ping', 'api'),
            ('/api/v1/public/profiles/maya', 'api'),
            ('/healthz', 'api'),
            ('/readyz', 'api'),
            ('/rest/ping', 'api'),
        ]
        for path, service in expected:
            with self.subTest(path=path):
                status, _, payload = request(self.port, path, HOST)
                self.assertEqual(status, 200)
                self.assertEqual(payload.get('service'), service)
                self.assertEqual(payload.get('path'), path)

    def test_hsts_survives_location_level_add_header_directives(self):
        # nginx add_header inheritance is all-or-nothing. Every location that
        # declares X-Request-Id or the Auth policy must therefore repeat HSTS;
        # otherwise production silently drops it on all proxied routes.
        expected = [
            ('/auth', 308),
            ('/auth/login', 200),
            ('/user/someone', 200),
            ('/admin/index.html', 200),
            ('/api/v1/auth/capabilities', 200),
            ('/not-a-route', 404),
        ]
        for path, status in expected:
            with self.subTest(path=path):
                actual, headers, _ = request(self.port, path, HOST)
                self.assertEqual(actual, status)
                self.assertEqual(
                    headers.get('strict-transport-security'),
                    'max-age=31536000',
                    f'HSTS missing or wrong on {path}',
                )

    def test_forwarded_port_is_the_trusted_listen_port(self):
        status, headers, payload = request(self.port, '/api/v1/ping', HOST)
        self.assertEqual(status, 200)
        self.assertEqual(payload.get('xfp'), str(self.port))
        self.assertTrue(headers.get('x-request-id'))
        self.assertEqual(headers.get('x-request-id'), payload.get('request_id'))

    def test_spoofed_forwarded_headers_are_replaced(self):
        status, headers, payload = request(
            self.port, '/api/v1/ping', HOST,
            {'X-Forwarded-Port': '9999', 'X-Forwarded-Proto': 'http', 'X-Forwarded-Host': 'evil.test',
             'X-Request-Id': 'client-supplied'})
        self.assertEqual(status, 200)
        self.assertEqual(payload.get('xfp'), str(self.port))
        self.assertEqual(payload.get('xfhost'), HOST)
        self.assertNotEqual(payload.get('request_id'), 'client-supplied')
        self.assertEqual(headers.get('x-request-id'), payload.get('request_id'))

    def test_edge_access_log_redacts_credentials_and_is_correlated(self):
        secret = 'SYNTHETIC-EDGE-SECRET-9f4e2a71'
        status, _, _ = request(
            self.port,
            f'/not-a-route/{secret}?access_token={secret}&code={secret}',
            HOST,
            {'Authorization': f'Bearer {secret}', 'Cookie': f'melodee_session={secret}',
             'X-Forwarded-Port': '9999'},
        )
        self.assertEqual(status, 404)
        deadline = time.time() + 5
        output = ''
        while time.time() < deadline:
            output = (self.prefix / 'nginx-output.log').read_text()
            if 'GET other' in output:
                break
            time.sleep(0.05)
        self.assertIn('GET other', output)
        self.assertIn('request_id=', output)
        self.assertNotIn(secret, output)
        self.assertNotIn('access_token', output)
        self.assertNotIn('Bearer', output)

    def test_forwarded_client_address_replaces_incoming_spoof(self):
        conn = http.client.HTTPSConnection('127.0.0.1', self.port, timeout=5,
                                           context=ssl._create_unverified_context())
        conn.request('GET', '/api/v1/ping', headers={'Host': HOST, 'X-Forwarded-For': '203.0.113.9'})
        response = conn.getresponse()
        payload = json.loads(response.read() or b'{}')
        conn.close()
        self.assertEqual(payload.get('xff'), '127.0.0.1')

    def test_unknown_route_is_404_and_wrong_host_is_rejected(self):
        status, _, _ = request(self.port, '/not-a-route', HOST)
        self.assertEqual(status, 404)
        status, _, _ = request(self.port, '/admin/', 'other.test')
        self.assertEqual(status, 421)

    def test_auth_surface_rate_limit_is_generous_but_bounded(self):
        statuses = [request(self.port, '/api/v1/auth/login', HOST)[0] for _ in range(70)]
        self.assertIn(200, statuses)
        self.assertIn(429, statuses)

    def test_public_share_rate_limit(self):
        statuses = [request(self.port, '/api/v1/public/shares/abc', HOST)[0] for _ in range(40)]
        self.assertIn(200, statuses)
        self.assertIn(429, statuses)

    def test_public_profile_rate_limit(self):
        statuses = [request(self.port, '/api/v1/public/profiles/abc', HOST)[0] for _ in range(40)]
        self.assertIn(200, statuses)
        self.assertIn(429, statuses)


if __name__ == '__main__':
    unittest.main()
