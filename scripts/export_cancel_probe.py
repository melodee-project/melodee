#!/usr/bin/env python3
"""DATA-25 composed whole-state export cancellation and disconnect probe.

Drives the real HTTPS edge and API container for a representative synthetic
catalog. It runs complete exports, a deliberately slow client, abrupt client
disconnections and repeated cancelled exports while sampling PostgreSQL
connections/transactions/temp bytes, API memory, file descriptors and storage
staging state. It then verifies that resources return to the pre-test range
within a documented bounded interval and that an export taken during concurrent
state changes is a consistent snapshot with a valid digest.

    python3 scripts/export_cancel_probe.py --run q102-data1 --tracks 200000

Writes ``design/evidence/data25-export-cancellation.json``.
"""

from __future__ import annotations

import argparse
import datetime as dt
import hashlib
import http.client
import json
import socket
import struct
import sys
import threading
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / 'scripts'))

from data_stack import DataStack  # noqa: E402
from qualification import QualError  # noqa: E402

BOUND_SECONDS = 60
PREFIX = b'{"document":'
SUFFIX = b',"digest":"'


class Sampler(threading.Thread):
    def __init__(self, stack: DataStack, interval: float = 1.0):
        super().__init__(daemon=True)
        self.stack = stack
        self.interval = interval
        self.samples: list[dict] = []
        self.stop = threading.Event()

    def run(self) -> None:
        while not self.stop.is_set():
            try:
                self.samples.append(self.stack.sample())
            except Exception:  # sampling must never break the measurement
                pass
            self.stop.wait(self.interval)


def open_export(stack: DataStack):
    client = stack.new_client()
    connection, response = client.stream('/api/v1/user-state/export', timeout=180)
    return client, connection, response


def abrupt_close(connection) -> None:
    try:
        sock = connection.sock
        if sock is not None:
            sock.setsockopt(socket.SOL_SOCKET, socket.SO_LINGER, struct.pack('ii', 1, 0))
        connection.close()
    except OSError:
        pass


def read_for(response: http.client.HTTPResponse, limit: int, delay: float, chunk: int = 1024) -> bytes:
    parts = []
    received = 0
    while received < limit:
        data = response.read(min(chunk, limit - received))
        if not data:
            break
        parts.append(data)
        received += len(data)
        if delay:
            time.sleep(delay)
    return b''.join(parts)


def read_rest(response: http.client.HTTPResponse, delay: float = 0) -> bytes:
    chunks = []
    while True:
        data = response.read(65536)
        if not data:
            break
        chunks.append(data)
        if delay:
            time.sleep(delay)
    return b''.join(chunks)


def envelope(body: bytes) -> tuple[bytes, str, dict]:
    start = len(PREFIX)
    end = body.rfind(SUFFIX)
    if not body.startswith(PREFIX) or end < 0:
        raise AssertionError('export envelope shape is invalid')
    digest = body[end + len(SUFFIX) : end + len(SUFFIX) + 64].decode('ascii')
    tail = body[end + len(SUFFIX) + 64 :]
    if tail != b'"}':
        raise AssertionError(f'export envelope tail is invalid: {tail[:16]!r}')
    document = body[start:end]
    computed = hashlib.sha256(document).hexdigest()
    if computed != digest:
        raise AssertionError('export digest does not match its document bytes')
    return document, digest, json.loads(document)


def favorites_digest(document: dict) -> str:
    # Preserve wire order: the API orders by (favorited_at, integer track id),
    # which is not the same as sorting the public UUIDs.
    rows = document.get('favorites', [])
    joined = ','.join((row.get('track') or {}).get('trackId') or '' for row in rows)
    return hashlib.sha256(joined.encode()).hexdigest() + f':{len(rows)}'


def sql_favorites_digest(stack: DataStack) -> str:
    account = stack.account_id()
    value = stack.q.psql(
        "SELECT COALESCE(json_agg(t.public_id::text ORDER BY f.favorited_at, f.track_id), '[]') "
        'FROM track_favorite f JOIN track t ON t.id = f.track_id '
        'JOIN account a ON a.id = f.account_id '
        f"WHERE a.public_id = '{account}'"
    )
    rows = json.loads(value)
    return hashlib.sha256(','.join(rows).encode()).hexdigest() + f':{len(rows)}'


def peak(samples: list[dict]) -> dict:
    def highest(key_path: list[str]) -> float:
        return max(
            (float(item) for sample in samples for item in [stack_get(sample, key_path)]),
            default=0.0,
        )

    return {
        'apiRssMiB': highest(['api', 'rssMiB']),
        'apiFds': highest(['api', 'fds']),
        'apiTmpBytes': highest(['api', 'tmpBytes']),
        'postgresConnections': highest(['postgres', 'connections']),
        'postgresActive': highest(['postgres', 'active']),
        'postgresIdleInTransaction': highest(['postgres', 'idleInTransaction']),
        'postgresTempBytes': highest(['postgres', 'tempBytes']),
        'stagingFiles': highest(['storage', 'stagingFiles']),
    }


def stack_get(sample: dict, path: list[str]):
    value = sample
    for key in path:
        value = value.get(key, 0)
    return value


def recovered(sample: dict, base: dict) -> bool:
    return (
        sample['api']['fds'] <= base['api']['fds'] + 3
        and sample['api']['rssMiB'] <= base['api']['rssMiB'] + 32
        and sample['postgres']['connections'] <= base['postgres']['connections'] + 1
        and sample['postgres']['idleInTransaction'] == 0
        and sample['storage']['stagingFiles'] <= base['storage']['stagingFiles']
    )


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument('--run', required=True)
    parser.add_argument('--tracks', type=int, default=200_000)
    parser.add_argument('--report', default=str(ROOT / 'design' / 'evidence' / 'data25-export-cancellation.json'))
    args = parser.parse_args()
    stack = DataStack(args.run)
    report: dict = {
        'schema': 'melodee-data25-export-cancellation/1',
        'generatedAt': dt.datetime.now(dt.UTC).isoformat(),
        'candidate': stack.q.docker('inspect', stack.api_container, '--format', '{{.Image}}').stdout.strip(),
        'project': stack.q.project,
        'origin': stack.q.origin,
        'catalogTracks': int(stack.q.psql('SELECT count(*) FROM track')),
        'assertions': [],
        'completeExports': [],
        'abruptDisconnects': [],
    }
    failures: list[str] = []

    baseline_samples = [stack.sample() for _ in range(3)]
    baseline = baseline_samples[-1]
    report['baseline'] = baseline

    # 1. Complete export.
    started = time.monotonic()
    client, connection, response = open_export(stack)
    body = read_rest(response)
    connection.close()
    client.close()
    seconds = round(time.monotonic() - started, 2)
    document, digest, parsed = envelope(body)
    complete = {
        'status': response.status,
        'bytes': len(body),
        'seconds': seconds,
        'digest': digest,
        'digestVerified': True,
        'favorites': len(parsed.get('favorites', [])),
        'ratings': len(parsed.get('ratings', [])),
        'plays': len(parsed.get('plays', [])),
    }
    report['completeExports'].append(complete)
    if response.status != 200:
        failures.append(f'complete export returned HTTP {response.status}')

    # 2. Slow client and snapshot consistency under concurrent state changes.
    baseline_favorites = sql_favorites_digest(stack)
    track = stack.q.psql(
        'SELECT t.public_id FROM track t WHERE t.id NOT IN '
        '(SELECT track_id FROM track_favorite WHERE account_id = '
        f"(SELECT id FROM account WHERE public_id = '{stack.account_id()}')) "
        'ORDER BY t.id LIMIT 1'
    )
    sampler = Sampler(stack, interval=0.5)
    sampler.start()
    client, connection, response = open_export(stack)
    slow_started = time.monotonic()
    slow_head = read_for(response, 128 * 1024, delay=0.02)
    status, _ = stack.api_json(f'/api/v1/tracks/{track}/favorite', method='PUT')
    if status not in (200, 204):
        failures.append(f'concurrent favorite write returned HTTP {status}')
    status, _ = stack.api_json(f'/api/v1/tracks/{track}/rating', method='PUT', body={'rating': 5})
    if status not in (200, 204):
        failures.append(f'concurrent rating write returned HTTP {status}')
    remaining = read_rest(response)
    connection.close()
    client.close()
    slow_seconds = round(time.monotonic() - slow_started, 2)
    slow_document, slow_digest, slow_parsed = envelope(slow_head + remaining)
    during_favorites = favorites_digest(slow_parsed)
    sampler.stop.set()
    sampler.join(timeout=10)
    report['slowClient'] = {
        'status': response.status,
        'bytes': len(slow_head) + len(remaining),
        'seconds': slow_seconds,
        'digestVerified': True,
        'favoritesAtStart': baseline_favorites,
        'favoritesExported': during_favorites,
        'snapshotMatchedStart': during_favorites == baseline_favorites,
        'concurrentFavoriteExcluded': all(
            (row.get('track') or {}).get('trackId') != track for row in slow_parsed.get('favorites', [])
        ),
    }
    if during_favorites != baseline_favorites:
        failures.append('export taken during concurrent writes did not match the start snapshot')
    if not report['slowClient']['concurrentFavoriteExcluded']:
        failures.append('concurrent favorite appeared inside the in-flight export snapshot')

    # 3. Repeated abrupt disconnections.
    for index in range(3):
        client, connection, response = open_export(stack)
        received = len(read_for(response, 32 * 1024, delay=0))
        abrupt_close(connection)
        client.close()
        report['abruptDisconnects'].append(
            {'attempt': index + 1, 'status': response.status, 'bytesBeforeClose': received}
        )
        time.sleep(0.5)

    # 4. A fresh complete export must still succeed and include the writes.
    started = time.monotonic()
    client, connection, response = open_export(stack)
    body = read_rest(response)
    connection.close()
    client.close()
    fresh_document, fresh_digest, fresh = envelope(body)
    fresh_seconds = round(time.monotonic() - started, 2)
    fresh_favorites = favorites_digest(fresh)
    post_write = sql_favorites_digest(stack)
    report['completeExports'].append(
        {
            'status': response.status,
            'bytes': len(body),
            'seconds': fresh_seconds,
            'digest': fresh_digest,
            'digestVerified': True,
            'favorites': len(fresh.get('favorites', [])),
            'afterConcurrentWrites': True,
        }
    )
    report['snapshotConsistency'] = {
        'format': 'sha256 of ordered favorite track ids plus count',
        'before': baseline_favorites,
        'duringExport': during_favorites,
        'afterWritesPersisted': post_write,
        'freshExport': fresh_favorites,
        'freshExportIncludesConcurrentWrite': fresh_favorites == post_write,
    }
    if response.status != 200:
        failures.append(f'post-cancellation export returned HTTP {response.status}')
    if fresh_favorites != post_write:
        failures.append('fresh export did not reflect the persisted concurrent writes')

    # 5. Recovery within the documented bound.
    report['during'] = {
        'samples': len(sampler.samples),
        'peak': peak(sampler.samples),
    }
    recovered_at = None
    recovery_samples = []
    deadline = time.monotonic() + BOUND_SECONDS
    while time.monotonic() < deadline:
        sample = stack.sample()
        recovery_samples.append(sample)
        if recovered(sample, baseline):
            recovered_at = round(BOUND_SECONDS - (deadline - time.monotonic()), 1)
            break
        time.sleep(2)
    report['recovery'] = {
        'boundSeconds': BOUND_SECONDS,
        'recoveredAfterSeconds': recovered_at,
        'final': recovery_samples[-1] if recovery_samples else None,
        'samples': len(recovery_samples),
    }
    if recovered_at is None:
        failures.append(f'resources did not return to the baseline range within {BOUND_SECONDS}s')

    report['assertions'] = {'failures': failures, 'result': 'PASS' if not failures else 'FAIL'}
    path = Path(args.report)
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(report, indent=2) + '\n', encoding='utf-8')
    print(json.dumps(report['assertions']))
    print(
        f'complete export {complete["bytes"]} bytes in {complete["seconds"]}s; '
        f'slow {slow_seconds}s; recovery {recovered_at}s'
    )
    print(f'report: {path}')
    return 0 if not failures else 1


if __name__ == '__main__':
    try:
        sys.exit(main())
    except (QualError, AssertionError) as error:
        print(f'export probe: {error}', file=sys.stderr)
        sys.exit(2)
