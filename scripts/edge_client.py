"""Tiny keep-alive HTTPS client for the disposable Melodee edge.

The qualification edge is reachable on loopback but its certificate and SNI name
are the run hostname. ``http.client`` has no public switch for a separate connect
address, so the connection subclass connects to 127.0.0.1 and verifies the
certificate against the run hostname. No certificate checking is disabled.

Access credentials rotate every 15 minutes. ``SessionKeeper`` refreshes once
under a process lock and persists the replacement token, so a 30-minute load (or
a long fault window) never replays a consumed credential.
"""

from __future__ import annotations

import http.client
import json
import socket
import ssl
import threading
from pathlib import Path


class EdgeConnection(http.client.HTTPSConnection):
    def __init__(self, host: str, port: int, context: ssl.SSLContext):
        super().__init__(host, port, context=context, timeout=60)

    def connect(self) -> None:
        raw = socket.create_connection(('127.0.0.1', self.port), self.timeout)
        self.sock = self._context.wrap_socket(raw, server_hostname=self.host)


class SessionKeeper:
    def __init__(
        self,
        host: str,
        port: int,
        ca_file: str,
        token: str,
        token_path: str | Path | None = None,
    ):
        self.host = host
        self.port = port
        self.context = ssl.create_default_context(cafile=ca_file)
        # The disposable test CA omits an Authority Key Identifier. Python 3.13+
        # enables strict RFC 5280 extension checking by default; relax only that
        # extension policy. Chain, hostname and validity verification stay on.
        self.context.verify_flags &= ~ssl.VERIFY_X509_STRICT
        self.token_path = Path(token_path) if token_path else None
        self._token = token
        self._lock = threading.Lock()

    def get(self) -> str:
        with self._lock:
            return self._token

    def rotate(self, seen: str) -> str:
        with self._lock:
            if self._token != seen:
                return self._token
            connection = EdgeConnection(self.host, self.port, self.context)
            try:
                body = json.dumps({'refreshToken': self._token}).encode()
                connection.request(
                    'POST',
                    '/api/v1/auth/refresh',
                    body=body,
                    headers={
                        'Accept': 'application/json',
                        'Content-Type': 'application/json',
                        'Content-Length': str(len(body)),
                        'Connection': 'close',
                    },
                )
                response = connection.getresponse()
                payload = response.read()
                if response.status != 200:
                    raise RuntimeError(f'session refresh failed: HTTP {response.status} {payload[:200]!r}')
                document = json.loads(payload)
                replacement = document.get('accessToken')
                if not replacement:
                    raise RuntimeError('session refresh returned no access token')
                self._token = replacement
                if self.token_path is not None:
                    self.token_path.write_text(replacement + '\n', encoding='utf-8')
                    self.token_path.chmod(0o600)
                return replacement
            finally:
                connection.close()


class EdgeClient:
    def __init__(
        self,
        host: str,
        port: int,
        ca_file: str,
        token: str | None = None,
        *,
        keeper: SessionKeeper | None = None,
    ):
        if keeper is None:
            if token is None:
                raise ValueError('token or keeper is required')
            keeper = SessionKeeper(host, port, ca_file, token)
        self.keeper = keeper
        self.host = host
        self.port = port
        self.context = keeper.context
        self._connection: EdgeConnection | None = None

    @property
    def token(self) -> str:
        return self.keeper.get()

    def _connect(self) -> EdgeConnection:
        connection = EdgeConnection(self.host, self.port, self.context)
        connection.connect()
        return connection

    def close(self) -> None:
        if self._connection is not None:
            try:
                self._connection.close()
            except OSError:
                pass
            self._connection = None

    def _request_once(
        self,
        token: str,
        method: str,
        path: str,
        body: bytes | None,
        headers: dict[str, str] | None,
        timeout: int,
    ) -> tuple[int, bytes, dict[str, str], EdgeConnection]:
        connection = self._connection or self._connect()
        connection.timeout = timeout
        if connection.sock is not None:
            connection.sock.settimeout(timeout)
        request_headers = {'Accept': 'application/json', 'Connection': 'keep-alive'}
        if token:
            request_headers['Authorization'] = f'Bearer {token}'
        if body is not None:
            request_headers['Content-Type'] = 'application/json'
            request_headers['Content-Length'] = str(len(body))
        request_headers.update(headers or {})
        connection.request(method, path, body=body, headers=request_headers)
        response = connection.getresponse()
        payload = response.read()
        self._connection = connection
        return response.status, payload, dict(response.getheaders()), connection

    def request(
        self,
        method: str,
        path: str,
        *,
        body: dict | bytes | None = None,
        headers: dict[str, str] | None = None,
        timeout: int = 60,
    ) -> tuple[int, bytes, dict[str, str]]:
        payload = None
        if isinstance(body, dict):
            payload = json.dumps(body).encode()
        elif isinstance(body, bytes):
            payload = body
        last_error: Exception | None = None
        for attempt in range(2):
            token = self.keeper.get()
            try:
                status, data, response_headers, _ = self._request_once(token, method, path, payload, headers, timeout)
            except (http.client.RemoteDisconnected, ConnectionError, OSError) as error:
                last_error = error
                self.close()
                if attempt == 0:
                    continue
                raise
            if status == 401 and attempt == 0:
                self.close()
                self.keeper.rotate(token)
                continue
            return status, data, response_headers
        raise last_error or RuntimeError('edge request failed')

    def json(
        self,
        method: str,
        path: str,
        *,
        body: dict | bytes | None = None,
        headers: dict[str, str] | None = None,
        timeout: int = 60,
    ) -> tuple[int, object]:
        status, payload, _ = self.request(method, path, body=body, headers=headers, timeout=timeout)
        try:
            return status, json.loads(payload or b'null')
        except json.JSONDecodeError:
            return status, {'_raw': payload[:300].decode('latin-1', 'replace')}

    def stream(self, path: str, timeout: int = 120):
        """Open a fresh streaming response; the caller owns the returned pair."""
        for attempt in range(2):
            token = self.keeper.get()
            connection = self._connect()
            connection.timeout = timeout
            connection.request(
                'GET',
                path,
                headers={
                    'Accept': 'application/json',
                    'Authorization': f'Bearer {token}',
                    'Connection': 'close',
                },
            )
            response = connection.getresponse()
            if response.status == 401 and attempt == 0:
                response.read()
                connection.close()
                self.keeper.rotate(token)
                continue
            return connection, response
        raise RuntimeError('streaming request was not authorized')
