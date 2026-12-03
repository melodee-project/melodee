#!/usr/bin/env python3
"""DATA-28 bounded composed mixed-load endurance probe (30 minutes by default).

Runs against the real HTTPS edge, API container and PostgreSQL of a disposable
qualification project. It exercises search, ranged playback, play reporting,
listening statistics, session authentication, background jobs, scheduled
operations, synthetic ingestion and complete state export. It samples resources
at least once per minute and verifies sustained correctness and post-load
recovery.

This is a bounded local endurance run, **not** a 24-hour qualification.

    python3 scripts/endurance_probe.py --run q102-data1 --duration 1800

Writes ``design/evidence/data28-composed-endurance.json``.
"""

from __future__ import annotations

import argparse
import datetime as dt
import hashlib
import json
import random
import subprocess
import sys
import threading
import time
import uuid
from collections import defaultdict
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / 'scripts'))

from data_stack import DataStack  # noqa: E402
from edge_client import EdgeClient  # noqa: E402
from qualification import QualError  # noqa: E402

PREFIX = b'{"document":'
SUFFIX = b',"digest":"'
RECOVERY_BOUND_SECONDS = 180


def percentile(values: list[float], fraction: float) -> float:
    if not values:
        return 0.0
    ordered = sorted(values)
    return round(ordered[round((len(ordered) - 1) * fraction)], 2)


class Recorder:
    def __init__(self) -> None:
        self.lock = threading.Lock()
        self.latencies: dict[str, list[float]] = defaultdict(list)
        self.failures: dict[str, int] = defaultdict(int)
        self.admission_rejections: dict[str, int] = defaultdict(int)
        self.notes: list[str] = []

    def record(self, operation: str, ok: bool, milliseconds: float, note: str = '') -> None:
        with self.lock:
            if ok:
                self.latencies[operation].append(milliseconds)
            else:
                self.failures[operation] += 1
                if note and len(self.notes) < 50:
                    self.notes.append(f'{operation}: {note}')

    def summary(self) -> dict:
        with self.lock:
            operations = {}
            for name in sorted(set(self.latencies) | set(self.failures)):
                values = self.latencies.get(name, [])
                operations[name] = {
                    'requests': len(values),
                    'failures': self.failures.get(name, 0),
                    'p50Ms': percentile(values, 0.50),
                    'p95Ms': percentile(values, 0.95),
                    'maxMs': max(values) if values else 0.0,
                }
            return {'operations': operations, 'failures': sum(self.failures.values())}


def envelope(body: bytes) -> tuple[bytes, str]:
    start = len(PREFIX)
    end = body.rfind(SUFFIX)
    if not body.startswith(PREFIX) or end < 0:
        raise AssertionError('export envelope shape is invalid')
    digest = body[end + len(SUFFIX) : end + len(SUFFIX) + 64].decode('ascii')
    tail = body[end + len(SUFFIX) + 64 :]
    if tail != b'"}':
        raise AssertionError('export envelope tail is invalid')
    document = body[start:end]
    if hashlib.sha256(document).hexdigest() != digest:
        raise AssertionError('export digest does not match its document')
    return document, digest


class Endurance:
    def __init__(self, stack: DataStack, duration: int, workers: int):
        self.stack = stack
        self.duration = duration
        self.workers = workers
        self.stop = threading.Event()
        self.recorder = Recorder()
        self.samples: list[dict] = []
        self.exports: list[dict] = []
        self.ingests: list[dict] = []
        self.scheduled: list[dict] = []
        self.playback_track = ''
        self.volume_id = ''
        self.playback_lock = threading.Lock()

    # -- helpers -----------------------------------------------------------
    def new_client(self) -> EdgeClient:
        return self.stack.new_client()

    def timed(self, operation: str, function) -> bool:
        started = time.monotonic()
        try:
            ok, note = function()
        except Exception as error:  # a load generator never dies on one request
            ok, note = False, f'{type(error).__name__}: {error}'
        self.recorder.record(operation, ok, (time.monotonic() - started) * 1000, note)
        return ok

    def load_volume(self) -> None:
        client = self.new_client()
        status, body = client.json('GET', '/api/v1/admin/storage/volumes')
        if status != 200:
            raise QualError(f'storage volume listing failed: HTTP {status}')
        items = body if isinstance(body, list) else body.get('items', body.get('volumes', []))
        for item in items:
            if item.get('mountPath') == '/media/library' or item.get('mount_path') == '/media/library':
                self.volume_id = item.get('publicId') or item.get('public_id') or item.get('id')
                break
        if not self.volume_id and items:
            self.volume_id = items[0].get('publicId') or items[0].get('id')
        if not self.volume_id:
            raise QualError('no storage volume id was returned')

    def generate_album(self, round_number: int) -> Path:
        directory = self.stack.q.library / 'inbound' / 'endurance' / f'round-{round_number:03d}'
        directory.mkdir(parents=True, exist_ok=True)
        for index in (1, 2):
            target = directory / f'{index:02d} - Endurance Track {round_number}-{index}.mp3'
            subprocess.run(
                [
                    'ffmpeg',
                    '-v',
                    'error',
                    '-y',
                    '-f',
                    'lavfi',
                    '-i',
                    f'sine=frequency={320 + round_number * 7 + index * 40}:duration=2',
                    '-metadata',
                    f'title=Endurance Track {round_number}-{index}',
                    '-metadata',
                    f'artist=Endurance Artist {round_number}',
                    '-metadata',
                    f'album_artist=Endurance Artist {round_number}',
                    '-metadata',
                    f'album=Endurance Album {round_number}',
                    '-metadata',
                    'date=2024',
                    '-metadata',
                    'genre=Test',
                    '-metadata',
                    f'track={index}',
                    '-c:a',
                    'libmp3lame',
                    '-b:a',
                    '128k',
                    str(target),
                ],
                check=True,
            )
        return directory

    def ingest_round(self, round_number: int) -> None:
        started = time.monotonic()
        try:
            self.generate_album(round_number)
            client = self.new_client()
            status, body = client.json(
                'POST',
                '/api/v1/admin/jobs/ingest',
                body={
                    'volume': self.volume_id,
                    'sourcePath': f'endurance/round-{round_number:03d}',
                    'generation': 1,
                    'currentYear': 2026,
                    'mainArtistKind': 'group',
                    'creditKind': 'group',
                },
            )
            if status != 202:
                raise RuntimeError(f'ingest enqueue HTTP {status}: {body}')
            job_id = body.get('jobId') or (body.get('job') or {}).get('id')
            deadline = time.time() + 300
            state = ''
            while time.time() < deadline:
                status, snapshot = client.json('GET', f'/api/v1/admin/jobs/{job_id}')
                job = (
                    snapshot.get('job')
                    if isinstance(snapshot, dict) and isinstance(snapshot.get('job'), dict)
                    else snapshot
                )
                state = str((job or {}).get('state', '')).lower()
                if state in {'completed', 'succeeded', 'failed', 'cancelled', 'canceled'}:
                    break
                time.sleep(1)
            ok = state in {'completed', 'succeeded'}
            self.recorder.record('ingest', ok, (time.monotonic() - started) * 1000, f'state {state}')
            self.ingests.append(
                {'round': round_number, 'job': job_id, 'state': state, 'seconds': round(time.monotonic() - started, 2)}
            )
            if ok:
                track = self.stack.q.psql(
                    'SELECT t.public_id FROM track t JOIN media_asset a ON a.id = t.preferred_asset_id '
                    'ORDER BY t.id DESC LIMIT 1'
                )
                if track:
                    with self.playback_lock:
                        self.playback_track = track
        except Exception as error:
            self.recorder.record('ingest', False, (time.monotonic() - started) * 1000, str(error))
            self.ingests.append({'round': round_number, 'error': str(error)})

    # -- operations --------------------------------------------------------
    def operation(self, name: str) -> None:
        client = self.new_client()
        try:
            if name == 'search':
                self.timed(
                    name, lambda: self._status(client.json('GET', '/api/v1/search?q=Scale%20Track&limit=25'), (200,))
                )
            elif name == 'stats':

                def stats():
                    status, body = client.json('GET', '/api/v1/stats/listening?timezone=UTC&limit=25')
                    if status != 200:
                        return False, f'HTTP {status}'
                    if 'totals' not in body:
                        return False, 'missing totals'
                    return True, ''

                self.timed(name, stats)
            elif name == 'principal':
                self.timed(name, lambda: self._status(client.json('GET', '/api/v1/auth/principal'), (200,)))
            elif name == 'sessions':
                self.timed(name, lambda: self._status(client.json('GET', '/api/v1/auth/sessions'), (200,)))
            elif name == 'history':
                self.timed(name, lambda: self._status(client.json('GET', '/api/v1/history?limit=50'), (200,)))
            elif name == 'playlists':
                self.timed(name, lambda: self._status(client.json('GET', '/api/v1/playlists?limit=25'), (200,)))
            elif name == 'mql':
                self.timed(
                    name,
                    lambda: self._status(
                        client.json(
                            'POST',
                            '/api/v1/mql/execute',
                            body={'query': 'preference.favorite = true', 'limit': 50},
                        ),
                        (200,),
                    ),
                )
            elif name == 'stream':
                with self.playback_lock:
                    track = self.playback_track
                if not track:
                    return

                def stream():
                    status, payload, _ = client.request(
                        'GET',
                        f'/api/v1/tracks/{track}/stream',
                        headers={'Range': 'bytes=0-65535'},
                    )
                    return status in (200, 206) and len(payload) > 0, f'HTTP {status}'

                self.timed(name, stream)
            elif name == 'play':
                with self.playback_lock:
                    track = self.playback_track
                if not track:
                    return
                self.timed(
                    name,
                    lambda: self._status(
                        client.json(
                            'POST',
                            '/api/v1/plays',
                            body={
                                'eventId': str(uuid.uuid4()),
                                'trackId': track,
                                'playedMs': 30000,
                                'completion': 'completed',
                            },
                        ),
                        (200, 201),
                    ),
                )
        finally:
            client.close()

    @staticmethod
    def _status(result: tuple[int, object], accepted: tuple[int, ...]) -> tuple[bool, str]:
        status, body = result
        if status in accepted:
            return True, ''
        return False, f'HTTP {status}: {str(body)[:120]}'

    def worker(self) -> None:
        operations = ['search', 'stats', 'history', 'playlists', 'mql', 'stream', 'play']
        client_local = random.Random()
        while not self.stop.is_set():
            for name in operations:
                if self.stop.is_set():
                    break
                self.operation(name)
                time.sleep(0.2)
            time.sleep(client_local.uniform(0.2, 0.5))

    # -- periodic tasks ----------------------------------------------------
    def auth_loop(self) -> None:
        """Exercise session authentication below the edge's 120 r/min ceiling."""
        client = self.new_client()
        names = ['principal', 'sessions']
        index = 0
        while not self.stop.wait(2.0):
            name = names[index % len(names)]
            index += 1
            started = time.monotonic()
            path = '/api/v1/auth/principal' if name == 'principal' else '/api/v1/auth/sessions'
            try:
                status, _ = client.json('GET', path)
            except Exception as error:
                self.recorder.record(name, False, (time.monotonic() - started) * 1000, str(error))
                continue
            if status == 429:
                self.recorder.record_admission(name)
            else:
                self.recorder.record(name, status == 200, (time.monotonic() - started) * 1000)
        client.close()

    def export_loop(self) -> None:
        while not self.stop.wait(120):
            started = time.monotonic()
            try:
                client = self.new_client()
                connection, response = client.stream('/api/v1/user-state/export', timeout=180)
                body = response.read()
                connection.close()
                document, digest = envelope(body)
                self.exports.append(
                    {
                        'at': time.strftime('%Y-%m-%dT%H:%M:%SZ', time.gmtime()),
                        'status': response.status,
                        'bytes': len(body),
                        'seconds': round(time.monotonic() - started, 2),
                        'digest': digest,
                        'documentBytes': len(document),
                        'verified': response.status == 200,
                    }
                )
                self.recorder.record('export', response.status == 200, (time.monotonic() - started) * 1000)
            except Exception as error:
                self.recorder.record('export', False, (time.monotonic() - started) * 1000, str(error))
                self.exports.append({'error': str(error)})

    def schedule_loop(self) -> None:
        client = self.new_client()
        while not self.stop.wait(60):
            started = time.monotonic()
            try:
                status, body = client.json('POST', '/api/v1/admin/job-schedules/run-due')
                ok = status == 200
                self.recorder.record('scheduled_run_due', ok, (time.monotonic() - started) * 1000)
                self.scheduled.append({'status': status, 'enqueued': (body or {}).get('enqueued')})
            except Exception as error:
                self.recorder.record('scheduled_run_due', False, (time.monotonic() - started) * 1000, str(error))
        client.close()

    def ingest_loop(self, round_number: int) -> None:
        while not self.stop.wait(300):
            round_number += 1
            self.ingest_round(round_number)

    # -- run ---------------------------------------------------------------
    def run(self) -> dict:
        self.load_volume()
        self.ingest_round(1)
        baseline = [self.stack.sample() for _ in range(3)]
        for sample in baseline:
            sample['jobQueueDepth'] = int(
                self.stack.q.psql("SELECT count(*) FROM job WHERE state IN ('queued','running')")
            )
        workers = [threading.Thread(target=self.worker, daemon=True) for _ in range(self.workers)]
        for worker in workers:
            worker.start()
        export_thread = threading.Thread(target=self.export_loop, daemon=True)
        schedule_thread = threading.Thread(target=self.schedule_loop, daemon=True)
        ingest_thread = threading.Thread(target=self.ingest_loop, args=(1,), daemon=True)
        auth_thread = threading.Thread(target=self.auth_loop, daemon=True)
        export_thread.start()
        schedule_thread.start()
        ingest_thread.start()
        auth_thread.start()
        started = time.monotonic()
        deadline = started + self.duration
        while time.monotonic() < deadline:
            sample = self.stack.sample()
            sample['elapsedSeconds'] = round(time.monotonic() - started, 1)
            sample['jobQueueDepth'] = int(
                self.stack.q.psql("SELECT count(*) FROM job WHERE state IN ('queued','running')")
            )
            sample['failedJobs'] = int(self.stack.q.psql("SELECT count(*) FROM job WHERE state = 'failed'"))
            self.samples.append(sample)
            remaining = deadline - time.monotonic()
            if remaining > 0:
                time.sleep(min(60, remaining))
        self.stop.set()
        for worker in workers:
            worker.join(timeout=10)
        export_thread.join(timeout=10)
        schedule_thread.join(timeout=10)
        ingest_thread.join(timeout=10)
        auth_thread.join(timeout=10)
        loaded_seconds = round(time.monotonic() - started, 1)
        time.sleep(10)
        recovery_samples = []
        recovered_at = None
        recovery_deadline = time.monotonic() + RECOVERY_BOUND_SECONDS
        base = baseline[-1]
        while time.monotonic() < recovery_deadline:
            sample = self.stack.sample()
            sample['jobQueueDepth'] = int(
                self.stack.q.psql("SELECT count(*) FROM job WHERE state IN ('queued','running')")
            )
            recovery_samples.append(sample)
            if (
                sample['api']['fds'] <= base['api']['fds'] + 3
                and sample['api']['rssMiB'] <= base['api']['rssMiB'] + 40
                and sample['postgres']['connections'] <= base['postgres']['connections'] + 1
                and sample['postgres']['idleInTransaction'] == 0
                and sample['storage']['stagingFiles'] <= base['storage']['stagingFiles']
                and sample['jobQueueDepth'] <= base.get('jobQueueDepth', 0) + 2
            ):
                recovered_at = round(RECOVERY_BOUND_SECONDS - (recovery_deadline - time.monotonic()), 1)
                break
            time.sleep(15)
        return {
            'schema': 'melodee-data28-composed-endurance/1',
            'generatedAt': dt.datetime.now(dt.UTC).isoformat(),
            'candidate': self.stack.q.docker(
                'inspect', self.stack.api_container, '--format', '{{.Image}}'
            ).stdout.strip(),
            'project': self.stack.q.project,
            'origin': self.stack.q.origin,
            'durationSeconds': self.duration,
            'loadedSeconds': loaded_seconds,
            'workers': self.workers,
            'catalogTracksSeeded': int(self.stack.q.psql('SELECT count(*) FROM track')),
            'baseline': baseline,
            'sustainedSamples': self.samples,
            'recovery': {
                'boundSeconds': RECOVERY_BOUND_SECONDS,
                'recoveredAfterSeconds': recovered_at,
                'samples': recovery_samples,
            },
            'exports': self.exports,
            'ingests': self.ingests,
            'scheduledOperations': self.scheduled,
            'operations': self.recorder.summary(),
            'failures': self.recorder.summary()['failures'],
            'notes': self.recorder.notes,
        }


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument('--run', required=True)
    parser.add_argument('--duration', type=int, default=1800)
    parser.add_argument('--workers', type=int, default=4)
    parser.add_argument('--report', default=str(ROOT / 'design' / 'evidence' / 'data28-composed-endurance.json'))
    args = parser.parse_args()
    stack = DataStack(args.run)
    endurance = Endurance(stack, args.duration, args.workers)
    report = endurance.run()
    path = Path(args.report)
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(report, indent=2) + '\n', encoding='utf-8')
    failed_exports = [item for item in report['exports'] if not item.get('verified')]
    failed_ingests = [item for item in report['ingests'] if item.get('state') not in {'completed', 'succeeded'}]
    summary = {
        'requests': sum(item['requests'] for item in report['operations']['operations'].values()),
        'failures': report['failures'],
        'admissionRejections': report.get('admissionRejections', 0),
        'exportFailures': len(failed_exports),
        'ingestFailures': len(failed_ingests),
        'recoveredAfterSeconds': report['recovery']['recoveredAfterSeconds'],
    }
    print(json.dumps(summary))
    print(f'report: {path}')
    ok = (
        report['failures'] == 0
        and not failed_exports
        and not failed_ingests
        and report['recovery']['recoveredAfterSeconds'] is not None
    )
    return 0 if ok else 1


if __name__ == '__main__':
    try:
        sys.exit(main())
    except QualError as error:
        print(f'endurance probe: {error}', file=sys.stderr)
        sys.exit(2)
