#!/usr/bin/env python3
"""DATA-27 synthetic scale matrix at 40K, 150K and 550K Tracks.

Runs the repository's existing benchmark binaries against a disposable
PostgreSQL 17.6 container. Ordinary search/playback, expensive reporting and
whole-state export are reported as separate scenario groups, with database size,
API process memory, PostgreSQL container memory and live connection usage.

This is synthetic-catalog measurement only. It is not real-media, NAS or
production capacity qualification.

    python3 scripts/scale_matrix.py

Writes ``design/evidence/data27-scale-matrix.json``.
"""

from __future__ import annotations

import argparse
import datetime as dt
import json
import socket
import subprocess
import sys
import threading
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
API = ROOT / 'api'
POSTGRES_IMAGE = 'postgres:17.6-bookworm@sha256:f3bd19c606e442c3d7bdfa8002e03fe260a1023351e0ea4598032022b68dd6e3'
SIZES = (40_000, 150_000, 550_000)
BENCHMARKS = (
    ('listener_benchmark', 'S4/S5/S6 mixed listener, playback, reporting and export'),
    ('search_benchmark', 'published search endpoint'),
)
SEARCH_GROUP = {
    'subsonic_search3',
    'search',
    'search_tracks',
}
PLAYBACK_GROUP = {'subsonic_random_songs', 'subsonic_random_albums', 'randomSample'}
REPORTING_GROUP = {'charts_2d', 'charts_30d', 'charts_365d', 'history', 'mql_favorite', 'mql_artist'}
EXPORT_GROUP = {'user_state_export', 'exportResource'}


def free_port() -> int:
    with socket.socket() as sock:
        sock.bind(('127.0.0.1', 0))
        return sock.getsockname()[1]


def docker(*args: str, check: bool = True) -> subprocess.CompletedProcess:
    return subprocess.run(['docker', *args], capture_output=True, text=True, check=check)


def psql(port: int, sql: str) -> str:
    result = docker(
        'exec',
        f'melodee-scale-{port}',
        'psql',
        '-U',
        'melodee',
        '-d',
        'melodee_test_scale',
        '-tAc',
        sql,
    )
    return result.stdout.strip()


def process_rss_mib(pid: int) -> float:
    try:
        text = Path(f'/proc/{pid}/status').read_text(encoding='utf-8')
    except OSError:
        return 0.0
    for line in text.splitlines():
        if line.startswith('VmRSS:'):
            return round(int(line.split()[1]) / 1024, 1)
    return 0.0


def container_memory_mib(port: int) -> float:
    try:
        result = subprocess.run(
            ['docker', 'stats', '--no-stream', '--format', '{{.MemUsage}}', f'melodee-scale-{port}'],
            capture_output=True,
            text=True,
            check=False,
        )
        amount = result.stdout.split('/')[0].strip()
        value = float(''.join(ch for ch in amount if ch.isdigit() or ch == '.'))
        unit = ''.join(ch for ch in amount if ch.isalpha())
        return round(value * {'B': 1 / 1048576, 'KiB': 1 / 1024, 'MiB': 1, 'GiB': 1024}.get(unit, 1), 1)
    except (ValueError, IndexError):
        return 0.0


def connections(port: int) -> int:
    try:
        return int(psql(port, 'SELECT count(*) FROM pg_stat_activity WHERE datname IS NOT NULL'))
    except Exception:
        return 0


class Sampler(threading.Thread):
    def __init__(self, port: int, pid_holder: dict):
        super().__init__(daemon=True)
        self.port = port
        self.pid_holder = pid_holder
        self.stop = threading.Event()
        self.api_peak = 0.0
        self.pg_peak = 0.0
        self.max_connections = 0

    def run(self) -> None:
        while not self.stop.is_set():
            pid = self.pid_holder.get('pid')
            if pid:
                self.api_peak = max(self.api_peak, process_rss_mib(pid))
            self.pg_peak = max(self.pg_peak, container_memory_mib(self.port))
            self.max_connections = max(self.max_connections, connections(self.port))
            self.stop.wait(1.0)


def parse_json(stdout: str) -> dict:
    for line in stdout.splitlines():
        if line.startswith('{'):
            try:
                return json.loads(line)
            except json.JSONDecodeError:
                continue
    raise ValueError('benchmark produced no JSON document')


def classify(scenarios: list[dict]) -> dict:
    groups: dict[str, list[dict]] = {'search': [], 'playback': [], 'reporting': [], 'export': [], 'other': []}
    for scenario in scenarios:
        label = scenario.get('label', '')
        if label in EXPORT_GROUP or 'export' in label:
            groups['export'].append(scenario)
        elif label in REPORTING_GROUP or 'chart' in label:
            groups['reporting'].append(scenario)
        elif label in PLAYBACK_GROUP or 'random' in label or 'stream' in label:
            groups['playback'].append(scenario)
        elif label in SEARCH_GROUP or 'search' in label:
            groups['search'].append(scenario)
        else:
            groups['other'].append(scenario)
    return groups


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument('--report', default=str(ROOT / 'design' / 'evidence' / 'data27-scale-matrix.json'))
    parser.add_argument('--keep-container', action='store_true')
    args = parser.parse_args()
    port = free_port()
    name = f'melodee-scale-{port}'
    docker('rm', '-f', name, check=False)
    docker(
        'run',
        '-d',
        '--name',
        name,
        '-e',
        'POSTGRES_USER=melodee',
        '-e',
        'POSTGRES_HOST_AUTH_METHOD=trust',
        '-e',
        'POSTGRES_DB=melodee_test_scale',
        '-p',
        f'127.0.0.1:{port}:5432',
        POSTGRES_IMAGE,
    )
    try:
        deadline = time.time() + 60
        while time.time() < deadline:
            if (
                docker(
                    'exec',
                    name,
                    'pg_isready',
                    '-U',
                    'melodee',
                    '-d',
                    'melodee_test_scale',
                    check=False,
                ).returncode
                == 0
            ):
                break
            time.sleep(1)
        else:
            raise RuntimeError('disposable PostgreSQL did not become ready')
        database_url = f'postgres://melodee@127.0.0.1:{port}/melodee_test_scale'
        rebuild = subprocess.run(
            [
                'cargo',
                'build',
                '--release',
                '--locked',
                '--bin',
                'listener_benchmark',
                '--bin',
                'search_benchmark',
            ],
            cwd=str(API),
            capture_output=True,
            text=True,
        )
        if rebuild.returncode != 0:
            print((rebuild.stderr or '')[-4000:], file=sys.stderr)
            raise RuntimeError('benchmark build failed')
        runs = []
        for benchmark, description in BENCHMARKS:
            for tracks in SIZES:
                iterations = 20 if tracks < 550_000 else 10
                environment = {
                    'MELODEE_TEST_DATABASE_URL': database_url,
                    'MELODEE_ALLOW_BENCH': '1',
                    'MELODEE_BENCH_TRACKS': str(tracks),
                    'MELODEE_BENCH_ITERATIONS': str(iterations),
                    'MELODEE_BENCH_KEEP': '1',
                    'PATH': f'{Path.home()}/.cargo/bin:/usr/local/bin:/usr/bin:/bin',
                }
                holder: dict = {}
                sampler = Sampler(port, holder)
                sampler.start()
                started = time.monotonic()
                process = subprocess.Popen(
                    ['cargo', 'run', '--quiet', '--release', '--bin', benchmark],
                    cwd=str(API),
                    env=environment,
                    stdout=subprocess.PIPE,
                    stderr=subprocess.PIPE,
                    text=True,
                )
                holder['pid'] = process.pid
                stdout, stderr = process.communicate(timeout=1800)
                elapsed = round(time.monotonic() - started, 1)
                sampler.stop.set()
                sampler.join(timeout=5)
                if process.returncode != 0:
                    print(stderr[-4000:], file=sys.stderr)
                    raise RuntimeError(f'{benchmark} at {tracks} failed')
                document = parse_json(stdout)
                document['_benchmark'] = benchmark
                document['_description'] = description
                document['_tracks'] = tracks
                document['_iterations'] = iterations
                document['_elapsedSeconds'] = elapsed
                document['_resources'] = {
                    'apiRssPeakMiB': sampler.api_peak,
                    'postgresMemoryPeakMiB': sampler.pg_peak,
                    'postgresConnectionsMax': sampler.max_connections,
                }
                benchmark_database = document.get('database')
                document['_databaseBytes'] = int(document.get('databaseBytes') or 0)
                if not document['_databaseBytes'] and benchmark_database:
                    document['_databaseBytes'] = int(
                        psql(port, f"SELECT pg_database_size('{benchmark_database}')") or 0
                    )
                if benchmark_database:
                    psql(port, f'DROP DATABASE IF EXISTS "{benchmark_database}" WITH (FORCE)')
                if isinstance(document.get('scenarios'), list):
                    document['_groups'] = classify(document['scenarios'])
                runs.append(document)
                print(
                    f'{benchmark} {tracks:>7} tracks: {elapsed}s '
                    f'api={sampler.api_peak}MiB pg={sampler.pg_peak}MiB '
                    f'conns={sampler.max_connections} db={document["_databaseBytes"]}',
                    flush=True,
                )
        report = {
            'schema': 'melodee-data27-scale-matrix/1',
            'generatedAt': dt.datetime.now(dt.UTC).isoformat(),
            'candidate': subprocess.run(
                ['git', '-C', str(ROOT), 'rev-parse', 'HEAD'],
                capture_output=True,
                text=True,
                check=True,
            ).stdout.strip(),
            'applicationSourceCommit': subprocess.run(
                ['git', '-C', str(ROOT), 'log', '-1', '--format=%H', '--', 'api'],
                capture_output=True,
                text=True,
                check=True,
            ).stdout.strip(),
            'scope': 'synthetic_catalog_only',
            'postgres': {
                'image': POSTGRES_IMAGE,
                'container': name,
            },
            'sizes': list(SIZES),
            'benchmarks': [item[0] for item in BENCHMARKS],
            'runs': runs,
            'notes': [
                'Synthetic metadata and generated sine media; not real-media or NAS qualification.',
                'Latency is measured over loopback HTTP with the benchmark API in-process.',
                'Ordinary search/playback, reporting and export scenarios are grouped separately.',
            ],
        }
        path = Path(args.report)
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(json.dumps(report, indent=2) + '\n', encoding='utf-8')
        print(json.dumps({'runs': len(runs), 'sizes': list(SIZES)}))
        print(f'report: {path}')
        return 0
    finally:
        if not args.keep_container:
            docker('rm', '-f', name, check=False)


if __name__ == '__main__':
    try:
        sys.exit(main())
    except Exception as error:
        print(f'scale matrix: {type(error).__name__}: {error}', file=sys.stderr)
        sys.exit(2)
