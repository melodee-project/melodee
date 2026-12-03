#!/usr/bin/env python3
"""Disposable composed-stack controller used by the DATA-25/27/28/17 evidence runs.

A run is created by ``scripts/qualification.py prepare --run <id>`` (which builds
the four immutable local candidate images and a unique Compose project). This
module starts that stack, registers storage volumes, consumes the operator
bootstrap challenge over the real HTTPS edge, seeds a synthetic catalog and
samples container/database resources.

    python3 scripts/data_stack.py up --run q102-data1
    python3 scripts/data_stack.py seed --run q102-data1 --tracks 200000
    python3 scripts/data_stack.py status --run q102-data1

It never touches an owner installation: every path is under
``dev/qualification/<run>`` and every container is in that run's project.
"""

from __future__ import annotations

import argparse
import json
import re
import subprocess
import sys
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / 'scripts'))

from edge_client import EdgeClient, SessionKeeper  # noqa: E402
from qualification import Qual, QualError  # noqa: E402

LIBRARY_MOUNT = '/media/library'
LIBRARY2_MOUNT = '/media/library2'


def out(message: str = '') -> None:
    print(message, flush=True)


class DataStack:
    def __init__(self, run_id: str):
        self.qual = Qual(run_id)
        self.q = self.qual
        self.api_container = f'{self.q.project}-api-1'
        self.postgres_container = f'{self.q.project}-postgres-1'
        self._keeper: SessionKeeper | None = None

    # -- lifecycle ---------------------------------------------------------
    def wait_healthy(self, container: str, timeout: int = 180) -> None:
        deadline = time.time() + timeout
        while time.time() < deadline:
            result = self.q.docker('inspect', container, '--format', '{{json .State}}')
            state = json.loads(result.stdout)
            if state.get('Health', {}).get('Status') == 'healthy' or (
                state.get('Running') and state.get('Health') is None
            ):
                return
            time.sleep(2)
        raise QualError(f'{container} did not become healthy')

    def up(self) -> None:
        self.q.compose('up', '-d', 'postgres')
        self.wait_healthy(self.postgres_container)
        self.q.compose('run', '--rm', 'migrate')
        self.ensure_volume('Qualification library', LIBRARY_MOUNT)
        self.ensure_volume('Qualification library two', LIBRARY2_MOUNT)
        self.q.compose('up', '-d')
        self.q.wait_http('/readyz')
        self.wait_healthy(self.api_container)
        out(f'PASS stack ready at {self.q.origin} (project {self.q.project})')

    def ensure_volume(self, name: str, mount: str) -> None:
        count = self.q.psql(f"SELECT count(*) FROM storage_volume WHERE mount_path = '{mount}'")
        if count == '0':
            result = self.q.compose(
                'run',
                '--rm',
                '-e',
                f'MELODEE_DATABASE_URL={self.q.admin_url()}',
                'api',
                'storage',
                'init',
                '--name',
                name,
                '--kind',
                'local',
                '--mount',
                mount,
            )
            out((result.stdout or '').strip())

    def down(self) -> None:
        self.q.compose('down', '-v', '--remove-orphans', check=False)

    # -- authentication ---------------------------------------------------
    def bootstrap(self) -> str:
        token_file = self.q.cli_work / 'admin-token'
        account_file = self.q.cli_work / 'admin-account'
        if token_file.is_file() and account_file.is_file():
            return token_file.read_text(encoding='utf-8').strip()
        result = self.q.compose(
            'run',
            '--rm',
            '-e',
            f'MELODEE_DATABASE_URL={self.q.admin_url()}',
            'api',
            'bootstrap',
            '--name',
            'Data Qualification Administrator',
        )
        text = (result.stdout or '') + (result.stderr or '')
        match = re.search(r'\b([0-9a-f]{64})\b', text)
        if not match:
            raise QualError('bootstrap challenge was not printed')
        status, payload, _ = self.q.curl(
            '/api/v1/auth/bootstrap',
            method='POST',
            body=json.dumps({'code': match.group(1)}).encode(),
            content_type='application/json',
        )
        if status != 200:
            raise QualError(f'bootstrap failed: HTTP {status} {payload[:300]!r}')
        document = json.loads(payload)
        token = document.get('token')
        if not token:
            raise QualError('bootstrap response has no token')
        write = token_file
        write.parent.mkdir(parents=True, exist_ok=True)
        write.write_text(token + '\n', encoding='utf-8')
        write.chmod(0o600)
        account = self.q.psql('SELECT public_id FROM account ORDER BY id LIMIT 1')
        account_file.write_text(account + '\n', encoding='utf-8')
        return token

    def token(self) -> str:
        return (self.q.cli_work / 'admin-token').read_text(encoding='utf-8').strip()

    def keeper(self) -> SessionKeeper:
        if self._keeper is None:
            self._keeper = SessionKeeper(
                self.q.host,
                self.q.edge_port,
                str(self.q.ca),
                self.token(),
                self.q.cli_work / 'admin-token',
            )
        return self._keeper

    def new_client(self) -> EdgeClient:
        return EdgeClient(self.q.host, self.q.edge_port, str(self.q.ca), keeper=self.keeper())

    def account_id(self) -> str:
        return (self.q.cli_work / 'admin-account').read_text(encoding='utf-8').strip()

    # -- HTTP --------------------------------------------------------------
    def api(
        self,
        path: str,
        *,
        method: str = 'GET',
        body: dict | bytes | None = None,
        token: str | None = None,
        timeout: int = 120,
        headers: dict[str, str] | None = None,
    ) -> tuple[int, bytes, dict[str, str]]:
        payload = None
        content_type = None
        if isinstance(body, dict):
            payload = json.dumps(body).encode()
            content_type = 'application/json'
        elif isinstance(body, bytes):
            payload = body
            content_type = 'application/json'
        return self.q.curl(
            path,
            method=method,
            token=token if token is not None else self.token(),
            body=payload,
            content_type=content_type,
            headers=headers,
            timeout=timeout,
        )

    def api_json(self, path: str, **kwargs) -> tuple[int, object]:
        status, payload, _ = self.api(path, **kwargs)
        try:
            return status, json.loads(payload or b'null')
        except json.JSONDecodeError:
            return status, {'_raw': payload[:300].decode('latin-1', 'replace')}

    # -- seed --------------------------------------------------------------
    def seed_catalog(self, tracks: int) -> None:
        account = self.account_id()
        releases = max(1, tracks // 5000)
        artists = max(1, releases // 4)
        self.q.psql(
            f"""
            INSERT INTO artist (public_id, kind, display_name, name_key)
            SELECT gen_random_uuid(), 'group', 'Scale Artist ' || g, 'scale artist ' || g
            FROM generate_series(1, {artists}) g
            ON CONFLICT DO NOTHING;
            INSERT INTO release
            (public_id, title, title_key, release_kind, classification, main_artist_id,
             original_year, year_precision)
            SELECT gen_random_uuid(), 'Scale Release ' || g, 'scale release ' || g,
                   'real', 'studio', ((g - 1) % {artists}) + 1, 2024, 'year'
            FROM generate_series(1, {releases}) g;
            INSERT INTO track (public_id, title, title_key)
            SELECT gen_random_uuid(), 'Scale Track ' || g, 'scale track ' || g
            FROM generate_series(1, {tracks}) g;
            WITH t AS (SELECT id, row_number() OVER (ORDER BY id) rn FROM track),
                 r AS (SELECT id, row_number() OVER (ORDER BY id) rn FROM release)
            INSERT INTO release_membership (public_id, release_id, track_id, disc_number, position)
            SELECT gen_random_uuid(), r.id, t.id, 1, ((t.rn - 1) % 5000)::smallint + 1
            FROM t JOIN r ON r.rn = ((t.rn - 1) / 5000) + 1;
            INSERT INTO track_favorite (account_id, track_id, source)
            SELECT a.id, t.id, 'scale' FROM account a,
              (SELECT id, row_number() OVER (ORDER BY id) rn FROM track) t
            WHERE a.public_id = '{account}' AND t.rn % 10 = 1;
            INSERT INTO track_rating (account_id, track_id, rating, source)
            SELECT a.id, t.id, 2 + (t.rn % 4)::smallint, 'scale' FROM account a,
              (SELECT id, row_number() OVER (ORDER BY id) rn FROM track) t
            WHERE a.public_id = '{account}' AND t.rn % 20 = 1;
            INSERT INTO listening_event
            (public_id, listener_namespace, listener_id, event_namespace, event_value,
             track_id, occurred_at, played_ms, playback_source, completion_status,
             qualification, policy_revision)
            SELECT gen_random_uuid(), 'account', '{account}', 'scale', 'event-' || t.rn,
                   t.id, now() - make_interval(days => (t.rn % 90)::int), 30000,
                   'native_api', 'completed', 'qualified', 1
            FROM (SELECT id, row_number() OVER (ORDER BY id) rn FROM track) t
            WHERE t.rn % 2 = 0;
            """
        )
        self.q.psql('ANALYZE')
        out(f'PASS seeded {tracks} synthetic Tracks for account {account}')

    # -- observations ------------------------------------------------------
    def _docker_stats(self, container: str) -> dict:
        result = subprocess.run(
            ['docker', 'stats', '--no-stream', '--format', '{{json .}}', container],
            capture_output=True,
            text=True,
            check=False,
        )
        if result.returncode != 0 or not result.stdout.strip():
            return {}
        return json.loads(result.stdout.strip())

    @staticmethod
    def _mib(text: str) -> float:
        if not text:
            return 0.0
        match = re.match(r'\s*([0-9.]+)\s*([A-Za-z]+)', text)
        if not match:
            return 0.0
        value = float(match.group(1))
        unit = match.group(2)
        factors = {'B': 1 / (1024 * 1024), 'KiB': 1 / 1024, 'MiB': 1, 'GiB': 1024}
        return round(value * factors.get(unit, 1), 1)

    def _api_proc(self, field: str) -> int:
        result = subprocess.run(
            [
                'docker',
                'exec',
                self.api_container,
                'sh',
                '-c',
                'for d in /proc/[0-9]*; do '
                'c=$(cat "$d/comm" 2>/dev/null); '
                'if [ "$c" = "melodee-api" ]; then '
                f'awk "/{field}/{{print \\$2}}" "$d/status" 2>/dev/null; '
                'fi; done',
            ],
            capture_output=True,
            text=True,
            check=False,
        )
        for line in result.stdout.splitlines():
            if line.strip().isdigit():
                return int(line.strip())
        return 0

    def _api_fds(self) -> int:
        result = subprocess.run(
            [
                'docker',
                'exec',
                self.api_container,
                'sh',
                '-c',
                'for d in /proc/[0-9]*; do '
                'c=$(cat "$d/comm" 2>/dev/null); '
                'if [ "$c" = "melodee-api" ]; then ls "$d/fd" | wc -l; fi; done',
            ],
            capture_output=True,
            text=True,
            check=False,
        )
        for line in result.stdout.splitlines():
            if line.strip().isdigit():
                return int(line.strip())
        return 0

    def _child_processes(self) -> int:
        result = subprocess.run(
            ['docker', 'top', self.api_container, '-o', 'pid,ppid,comm'],
            capture_output=True,
            text=True,
            check=False,
        )
        lines = [line for line in result.stdout.splitlines()[1:] if line.strip()]
        return max(0, len(lines) - 1)  # exclude the API process itself

    def sample(self, include_pg: bool = True) -> dict:
        api_stats = self._docker_stats(self.api_container)
        pg_stats = self._docker_stats(self.postgres_container)
        sample: dict = {
            'at': time.strftime('%Y-%m-%dT%H:%M:%SZ', time.gmtime()),
            'api': {
                'containerMemoryMiB': self._mib(api_stats.get('MemUsage', '').split('/')[0]),
                'cpuPercent': float(str(api_stats.get('CPUPerc', '0%')).rstrip('%') or 0),
                'pids': int(str(api_stats.get('PIDs', '0')) or 0),
                'rssMiB': round(self._api_proc('VmRSS:') / 1024, 1),
                'fds': self._api_fds(),
                'childProcesses': self._child_processes(),
            },
            'postgres': {
                'containerMemoryMiB': self._mib(pg_stats.get('MemUsage', '').split('/')[0]),
                'cpuPercent': float(str(pg_stats.get('CPUPerc', '0%')).rstrip('%') or 0),
            },
        }
        if include_pg:
            stats = self.q.psql(
                'SELECT json_build_object('
                "'connections', (SELECT count(*) FROM pg_stat_activity WHERE datname='melodee' AND pid <> pg_backend_pid()),"
                "'active', (SELECT count(*) FROM pg_stat_activity WHERE datname='melodee' AND state='active' AND pid <> pg_backend_pid()),"
                "'idleInTransaction', (SELECT count(*) FROM pg_stat_activity WHERE datname='melodee' AND state LIKE 'idle in transaction%' AND pid <> pg_backend_pid()),"
                "'databaseBytes', (SELECT pg_database_size('melodee')),"
                "'tempFiles', (SELECT temp_files FROM pg_stat_database WHERE datname='melodee'),"
                "'tempBytes', (SELECT temp_bytes FROM pg_stat_database WHERE datname='melodee'))"
            )
            sample['postgres'].update(json.loads(stats))
        library = self.q.library
        objects = sum(1 for path in (library / 'objects').rglob('*') if path.is_file())
        staging = sum(1 for path in (library / '.staging').glob('*') if path.is_file())
        sample['storage'] = {
            'libraryBytes': sum(path.stat().st_size for path in library.rglob('*') if path.is_file()),
            'objectFiles': objects,
            'stagingFiles': staging,
        }
        tmp = subprocess.run(
            ['docker', 'exec', self.api_container, 'sh', '-c', 'du -sb /tmp 2>/dev/null | cut -f1'],
            capture_output=True,
            text=True,
            check=False,
        )
        try:
            sample['api']['tmpBytes'] = int(tmp.stdout.strip() or 0)
        except ValueError:
            sample['api']['tmpBytes'] = 0
        return sample

    def wait_job(self, job_id: str, timeout: int = 600) -> dict:
        deadline = time.time() + timeout
        last: dict = {}
        while time.time() < deadline:
            status, body = self.api_json(f'/api/v1/admin/jobs/{job_id}')
            if status != 200 or not isinstance(body, dict):
                raise QualError(f'job {job_id} lookup failed: HTTP {status}')
            job = body.get('job') if isinstance(body.get('job'), dict) else body
            last = {**body, **job}
            state = str(last.get('state', '')).lower()
            if state in {'completed', 'succeeded', 'failed', 'cancelled', 'canceled'}:
                return last
            time.sleep(1)
        raise QualError(f'job {job_id} did not finish (last state {last.get("state")})')


def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument('command', choices=['up', 'down', 'bootstrap', 'seed', 'status'])
    parser.add_argument('--run', required=True)
    parser.add_argument('--tracks', type=int, default=200_000)
    args = parser.parse_args(argv)
    stack = DataStack(args.run)
    if args.command == 'up':
        stack.up()
    elif args.command == 'down':
        stack.down()
    elif args.command == 'bootstrap':
        stack.bootstrap()
        out('PASS administrator bootstrap consumed; token stored with mode 0600')
    elif args.command == 'seed':
        stack.seed_catalog(args.tracks)
    elif args.command == 'status':
        print(json.dumps(stack.sample(), indent=2))
    return 0


if __name__ == '__main__':
    try:
        sys.exit(main(sys.argv[1:]))
    except QualError as error:
        print(f'data-stack: {error}', file=sys.stderr)
        sys.exit(2)
