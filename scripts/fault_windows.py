#!/usr/bin/env python3
"""DATA-17/DATA-08 composed filesystem and worker failure-window injection.

Runs against the real composed candidate (API container, PostgreSQL, nginx edge,
host-mounted storage volumes) of a disposable qualification project. Faults are
injected deterministically through the same interfaces a real failure uses:

* a read-only object shard after staging but before the atomic rename;
* a database trigger that fails the catalog commit after publication;
* an ownership-epoch change and an API crash while a worker holds a lease;
* a read-only target shard during a cross-volume copy;
* a read-only source shard during reclamation;
* a terminated database backend while quarantine waits on a row lock;
* cancellation during normalization;
* removal of the storage identity marker;
* replacement of the mounted library directory with an empty one.

After every injected failure the harness checks actual database references,
physical objects and media hashes, then restores the environment and proves
recovery. No cleanup is based on object age.

    python3 scripts/fault_windows.py --run q102-data1

Writes ``design/evidence/data17-fault-windows.json``.
"""

from __future__ import annotations

import argparse
import datetime as dt
import hashlib
import json
import os
import subprocess
import sys
import time
import uuid
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / 'scripts'))

from data_stack import DataStack  # noqa: E402
from qualification import QualError  # noqa: E402


def sha256(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open('rb') as handle:
        for chunk in iter(lambda: handle.read(1024 * 1024), b''):
            digest.update(chunk)
    return digest.hexdigest()


class Faults:
    def __init__(self, stack: DataStack):
        self.stack = stack
        self.q = stack.q
        self.client = stack.new_client()
        self.results: list[dict] = []
        self.failures: list[str] = []
        self.volumes: dict[str, dict] = {}
        # Every invocation uses fresh fixture identities so a retry from an
        # earlier run can never be mistaken for this run's effect.
        self.tag = uuid.uuid4().hex[:10]

    # -- primitives --------------------------------------------------------
    def record(self, name: str, ok: bool, detail: str, evidence: dict | None = None) -> None:
        entry = {
            'scenario': name,
            'result': 'PASS' if ok else 'FAIL',
            'detail': detail,
            'evidence': evidence or {},
        }
        self.results.append(entry)
        if not ok:
            self.failures.append(f'{name}: {detail}')
        print(f'{"PASS" if ok else "FAIL"} {name}: {detail}', flush=True)

    def api(self, method: str, path: str, **kwargs):
        return self.client.request(method, path, **kwargs)

    def api_json(self, method: str, path: str, **kwargs):
        return self.client.json(method, path, **kwargs)

    def psql(self, sql: str) -> str:
        return self.q.psql(sql)

    def freshen_recent_auth(self) -> None:
        """Refresh disposable session recency for storage-administration calls.

        The API still enforces its five-minute recent-authentication window; this
        only sets the fixture session's own reauthentication timestamp, exactly as
        a real step-up would.
        """
        account = self.stack.account_id()
        self.psql(
            'UPDATE auth_session_family SET reauthenticated_at = now() '
            'WHERE account_id = (SELECT id FROM account WHERE public_id = '
            f"'{account}')"
        )

    def load_volumes(self) -> None:
        status, body = self.api_json('GET', '/api/v1/admin/storage/volumes')
        if status != 200:
            raise QualError(f'volume listing failed: HTTP {status}')
        for item in body:
            mount = item.get('mountPath') or item.get('mount_path')
            self.volumes[mount] = item

    def make_source(
        self,
        album: str,
        *,
        tracks: int = 1,
        seconds: int = 2,
        wav: bool = False,
        frequency: int = 440,
    ) -> tuple[str, Path, list[str]]:
        album = f'{album} {self.tag}'
        relative = f'faults/{album.replace(" ", "-").lower()}'
        directory = self.q.library / 'inbound' / relative
        directory.mkdir(parents=True, exist_ok=True)
        titles = []
        for index in range(1, tracks + 1):
            title = f'{album} Track {index}'
            titles.append(title)
            extension = 'wav' if wav else 'mp3'
            target = directory / f'{index:02d} - {title}.{extension}'
            command = [
                'ffmpeg',
                '-v',
                'error',
                '-y',
                '-f',
                'lavfi',
                '-i',
                f'sine=frequency={frequency + index * 20}:duration={seconds}',
                '-metadata',
                f'title={title}',
                '-metadata',
                f'artist={album} Artist',
                '-metadata',
                f'album_artist={album} Artist',
                '-metadata',
                f'album={album}',
                '-metadata',
                'date=2024',
                '-metadata',
                'genre=Test',
                '-metadata',
                f'track={index}',
            ]
            if wav:
                command += ['-c:a', 'pcm_s16le']
            else:
                command += ['-c:a', 'libmp3lame', '-b:a', '128k']
            command.append(str(target))
            subprocess.run(command, check=True)
        return relative, directory, titles

    def ingest(self, relative: str) -> str:
        volume = self.volumes['/media/library']['id']
        status, body = self.api_json(
            'POST',
            '/api/v1/admin/jobs/ingest',
            body={
                'volume': volume,
                'sourcePath': relative,
                'generation': 1,
                'currentYear': 2026,
                'mainArtistKind': 'group',
                'creditKind': 'group',
            },
        )
        if status != 202:
            raise QualError(f'ingest enqueue failed: HTTP {status} {body}')
        return body['jobId']

    def job(self, job_id: str) -> dict:
        status, body = self.api_json('GET', f'/api/v1/admin/jobs/{job_id}')
        if status != 200:
            raise QualError(f'job lookup failed: HTTP {status}')
        job = body.get('job') if isinstance(body.get('job'), dict) else body
        merged = {**(body or {}), **(job or {})}
        durable = self.psql(
            'SELECT row_to_json(t) FROM (SELECT attempts, failure_class, reason_code, '
            f"state FROM job WHERE public_id = '{job_id}') t"
        )
        if durable:
            merged.update(json.loads(durable))
        return merged

    def wait_job(self, job_id: str, states: set[str], timeout: int = 180) -> dict:
        deadline = time.time() + timeout
        last: dict = {}
        while time.time() < deadline:
            last = self.job(job_id)
            if str(last.get('state', '')).lower() in states:
                return last
            time.sleep(1)
        return last

    def wait_first_attempt(self, job_id: str, timeout: int = 120) -> dict:
        deadline = time.time() + timeout
        last: dict = {}
        while time.time() < deadline:
            last = self.job(job_id)
            if int(last.get('attempts') or 0) >= 1 and str(last.get('state', '')).lower() != 'running':
                return last
            time.sleep(0.5)
        return last

    def cancel(self, job_id: str) -> int:
        status, _ = self.api_json(
            'POST',
            f'/api/v1/admin/jobs/{job_id}/cancel',
            body={'reason': 'fault-window cancellation'},
        )
        return status

    def track_by_title(self, title: str) -> dict | None:
        value = self.psql(
            'SELECT row_to_json(t) FROM (SELECT t.public_id, t.preferred_asset_id '
            f"FROM track t WHERE t.title = '{title}' ORDER BY t.id DESC LIMIT 1) t"
        )
        return json.loads(value) if value else None

    def asset_for_track(self, track_public: str) -> dict | None:
        value = self.psql(
            'SELECT row_to_json(t) FROM ('
            'SELECT a.public_id, a.content_digest, l.relative_path, l.volume_id, '
            'l.state, l.generation FROM media_asset a '
            'JOIN track tr ON tr.preferred_asset_id = a.id '
            'JOIN asset_location l ON l.asset_id = a.id '
            f"WHERE tr.public_id = '{track_public}' "
            'ORDER BY l.generation DESC LIMIT 1) t'
        )
        return json.loads(value) if value else None

    def counts(self) -> dict:
        return {
            'tracks': int(self.psql('SELECT count(*) FROM track')),
            'assets': int(self.psql('SELECT count(*) FROM media_asset')),
            'locations': int(self.psql('SELECT count(*) FROM asset_location')),
        }

    def object_files(self, library: str = 'library') -> set[str]:
        root = self.q.library if library == 'library' else self.q.data / 'library2'
        base = root / 'objects'
        return {str(path.relative_to(root)) for path in base.rglob('*') if path.is_file()}

    def staging_files(self, library: str = 'library') -> set[str]:
        root = self.q.library if library == 'library' else self.q.data / 'library2'
        return {path.name for path in (root / '.staging').glob('*') if path.is_file()}

    def unreferenced(self) -> list[str]:
        referenced = set(
            json.loads(
                self.psql(
                    "SELECT COALESCE(json_agg(relative_path), '[]') FROM asset_location WHERE reclaimed_at IS NULL"
                )
            )
        )
        return sorted(self.object_files() - referenced)

    def prepare_shard(self, root: Path, digest: str) -> Path:
        """Create a deterministic object shard that the API container can write.

        The API runs as uid 999 with the operator group as a supplementary group,
        so host-created parents must be group-writable. Without this the shard
        injection would fail the write at directory creation instead of at the
        intended rename or reclaim boundary.
        """
        shard = root / 'objects' / 'sha256' / digest[:2] / digest[2:4]
        for path in (
            root / 'objects',
            root / 'objects' / 'sha256',
            root / 'objects' / 'sha256' / digest[:2],
            shard,
        ):
            path.mkdir(parents=True, exist_ok=True)
            os.chmod(path, 0o2775)
        return shard

    def container_chmod(self, relative: str, mode: int) -> None:
        self.q.docker(
            'exec',
            self.stack.api_container,
            'chmod',
            oct(mode)[2:],
            f'/media/library/{relative}',
        )

    def crash_api(self) -> None:
        self.q.docker('update', '--restart=no', self.stack.api_container)
        self.q.docker('kill', self.stack.api_container, check=False)
        time.sleep(2)

    def start_api(self) -> None:
        self.q.docker('update', '--restart=unless-stopped', self.stack.api_container)
        self.q.docker('start', self.stack.api_container)
        self.stack.wait_healthy(self.stack.api_container)
        deadline = time.time() + 120
        while time.time() < deadline:
            try:
                status, payload = self.api_json('GET', '/readyz')
            except Exception:
                time.sleep(1)
                continue
            if status == 200 and isinstance(payload, dict) and ((payload.get('checks') or {}).get('storage') == 'ok'):
                return
            time.sleep(2)
        raise QualError('API did not become storage-ready after restart')

    def stream_ok(self, track_public: str) -> tuple[bool, int, str]:
        status, payload, _ = self.api(
            'GET',
            f'/api/v1/tracks/{track_public}/stream',
            headers={'Range': 'bytes=0-65535'},
        )
        digest = hashlib.sha256(payload).hexdigest() if payload else ''
        return status in (200, 206) and len(payload) > 0, status, digest

    def asset_inventory(self) -> list[dict]:
        status, body = self.api_json('GET', '/api/v1/admin/storage/assets?limit=100')
        if status != 200:
            return []
        return body.get('items', body if isinstance(body, list) else [])

    # -- scenarios ---------------------------------------------------------
    def s1_staging_before_publication(self) -> None:
        album = 'Fault Staging Window'
        relative, directory, titles = self.make_source(album, seconds=3)
        source = next(directory.glob('*.mp3'))
        digest = sha256(source)
        shard = self.prepare_shard(self.q.library, digest)
        before = self.counts()
        objects_before = self.object_files()
        os.chmod(shard, 0o555)
        try:
            job_id = self.ingest(relative)
            failed = self.wait_first_attempt(job_id, timeout=120)
            self.cancel(job_id)
            after = self.counts()
            object_visible = (self.q.library / 'objects/sha256' / digest[:2] / digest[2:4] / f'{digest}.mp3').exists()
            staging = self.staging_files()
            db_clean = self.track_by_title(titles[0]) is None and after == before
            ok = (
                str(failed.get('state', '')).lower() in {'queued', 'failed', 'running', 'cancelled'}
                and db_clean
                and not object_visible
                and self.object_files() == objects_before
            )
            self.record(
                'DATA-17 staging-before-publication',
                ok,
                'a read-only object shard failed the post-staging rename; no catalog row or visible object appeared',
                {
                    'jobState': failed.get('state'),
                    'attempts': failed.get('attempts'),
                    'countsBefore': before,
                    'countsAfter': after,
                    'visibleObject': object_visible,
                    'stagingFiles': sorted(staging),
                    'sourceDigest': digest,
                },
            )
        finally:
            os.chmod(shard, 0o2775)

        # Recovery: the same bytes ingest normally and remain one physical object.
        recovery_job = self.ingest(relative)
        done = self.wait_job(recovery_job, {'succeeded', 'completed', 'failed'}, timeout=180)
        track = self.track_by_title(titles[0])
        asset = self.asset_for_track(track['public_id']) if track else None
        object_path = self.q.library / asset['relative_path'] if asset else None
        ok = (
            str(done.get('state', '')).lower() in {'succeeded', 'completed'}
            and asset is not None
            and object_path is not None
            and object_path.exists()
            and sha256(object_path) == digest
            and asset['content_digest'] == digest
        )
        self.record(
            'DATA-17 staging recovery',
            ok,
            'after restoring the shard the same source published one verified object and one canonical Track',
            {'jobState': done.get('state'), 'asset': asset},
        )

    def s2_publication_before_commit(self) -> None:
        album = 'Fault Commit Window'
        relative, directory, titles = self.make_source(album, seconds=3)
        source = next(directory.glob('*.mp3'))
        digest = sha256(source)
        # The shard must be writable by the API container; this run injects the
        # failure at the catalog commit, not at directory creation.
        self.prepare_shard(self.q.library, digest)
        before = self.counts()
        self.psql(
            'CREATE OR REPLACE FUNCTION fault_media_asset_insert() RETURNS trigger AS $$ '
            "BEGIN RAISE EXCEPTION 'injected commit failure'; END; $$ LANGUAGE plpgsql;"
        )
        self.psql(
            'DROP TRIGGER IF EXISTS fault_media_asset_insert ON media_asset; '
            'CREATE TRIGGER fault_media_asset_insert BEFORE INSERT ON media_asset '
            'FOR EACH ROW EXECUTE FUNCTION fault_media_asset_insert();'
        )
        try:
            job_id = self.ingest(relative)
            failed = self.wait_first_attempt(job_id, timeout=180)
            self.wait_job(job_id, {'failed', 'queued', 'cancelled'}, timeout=60)
            object_path = self.q.library / 'objects/sha256' / digest[:2] / digest[2:4] / f'{digest}.mp3'
            during = self.counts()
            self.cancel(job_id)
            orphan_complete = (
                object_path.exists()
                and object_path.stat().st_size == source.stat().st_size
                and sha256(object_path) == digest
            )
            db_clean = self.track_by_title(titles[0]) is None and during == before
            orphans = self.unreferenced()
            self.record(
                'DATA-17 publication-before-commit',
                db_clean
                and orphan_complete
                and str(failed.get('state', '')).lower() in {'queued', 'failed', 'cancelled'},
                'the catalog commit was rejected after publication; the complete object remained unreferenced and no catalog row was committed',
                {
                    'jobState': failed.get('state'),
                    'reason': failed.get('reason_code') or failed.get('reasonCode'),
                    'counts': during,
                    'orphanComplete': orphan_complete,
                    'orphanRelative': str(object_path.relative_to(self.q.library)),
                    'unreferencedObjects': orphans,
                },
            )
        finally:
            self.psql('DROP TRIGGER IF EXISTS fault_media_asset_insert ON media_asset;')
            self.psql('DROP FUNCTION IF EXISTS fault_media_asset_insert();')

        inode_before = object_path.stat().st_ino if object_path.exists() else None
        recovery_job = self.ingest(relative)
        done = self.wait_job(recovery_job, {'succeeded', 'completed', 'failed'}, timeout=180)
        track = self.track_by_title(titles[0])
        asset = self.asset_for_track(track['public_id']) if track else None
        inode_after = object_path.stat().st_ino if object_path.exists() else None
        ok = (
            str(done.get('state', '')).lower() in {'succeeded', 'completed'}
            and asset is not None
            and sha256(object_path) == digest
            and inode_before == inode_after
        )
        self.record(
            'DATA-17 commit recovery',
            ok,
            'retry adopted the already-published complete object (same inode, same hash) and committed the catalog reference',
            {'jobState': done.get('state'), 'inodeBefore': inode_before, 'inodeAfter': inode_after, 'asset': asset},
        )

    def s3_lease_loss(self) -> None:
        album = 'Fault Lease Loss'
        relative, directory, titles = self.make_source(album, seconds=420, wav=True, frequency=300)
        source = next(directory.glob('*.wav'))
        digest = sha256(source)
        before = self.counts()
        job_id = self.ingest(relative)
        self.psql(f"UPDATE job SET max_attempts = 1 WHERE public_id = '{job_id}'")
        # Wait until the claimed attempt is running, then take ownership away by
        # advancing the durable owner epoch. The stale handler must fail its
        # pre-commit fence.
        lost = False
        deadline = time.time() + 120
        while time.time() < deadline:
            job = self.job(job_id)
            if str(job.get('state', '')).lower() == 'running' and int(job.get('attempts') or 0) >= 1:
                self.psql(f"UPDATE job SET owner_epoch = owner_epoch + 1 WHERE public_id = '{job_id}'")
                lost = True
                break
            time.sleep(0.05)
        terminal = self.wait_job(job_id, {'failed', 'cancelled', 'queued', 'succeeded', 'completed'}, timeout=180)
        during = self.counts()
        self.cancel(job_id)
        time.sleep(1)
        committed = self.track_by_title(titles[0])
        db_clean = committed is None and during == before
        self.record(
            'DATA-08 lease-loss fence',
            lost and db_clean,
            'advancing the durable owner epoch during normalization prevented the stale attempt from committing any catalog effect',
            {
                'ownerEpochAdvanced': lost,
                'jobState': terminal.get('state'),
                'reason': terminal.get('reason_code') or terminal.get('reasonCode'),
                'attempts': terminal.get('attempts'),
                'counts': during,
                'staleCommittedTrack': committed,
                'sourceDigest': digest,
            },
        )

        recovery_job = self.ingest(relative)
        done = self.wait_job(recovery_job, {'succeeded', 'completed', 'failed'}, timeout=300)
        track = self.track_by_title(titles[0])
        asset = self.asset_for_track(track['public_id']) if track else None
        object_ok = False
        if asset:
            path = self.q.library / asset['relative_path']
            object_ok = path.exists() and sha256(path) == asset['content_digest']
        self.record(
            'DATA-08 lease-loss recovery',
            str(done.get('state', '')).lower() in {'succeeded', 'completed'} and asset is not None and object_ok,
            'a replacement attempt committed exactly one verified Track and asset',
            {'jobState': done.get('state'), 'asset': asset},
        )

    def s4_crash_replacement(self) -> None:
        album = 'Fault Replacement Worker'
        relative, directory, titles = self.make_source(album, seconds=240, wav=True, frequency=360)
        source = next(directory.glob('*.wav'))
        digest = sha256(source)
        job_id = self.ingest(relative)
        deadline = time.time() + 120
        observed = False
        while time.time() < deadline:
            job = self.job(job_id)
            if str(job.get('state', '')).lower() == 'running' and int(job.get('attempts') or 0) >= 1:
                observed = True
                self.psql(f"UPDATE job SET owner_epoch = owner_epoch + 1 WHERE public_id = '{job_id}'")
                break
            time.sleep(0.05)
        self.crash_api()
        self.start_api()
        terminal = self.wait_job(job_id, {'succeeded', 'completed', 'failed', 'cancelled'}, timeout=300)
        track = self.track_by_title(titles[0])
        asset = self.asset_for_track(track['public_id']) if track else None
        object_ok = False
        if asset:
            path = self.q.library / asset['relative_path']
            object_ok = path.exists() and sha256(path) == asset['content_digest']
        objects = [path for path in self.object_files() if asset is not None and asset['content_digest'] in path]
        self.record(
            'DATA-17 replacement-worker after crash',
            observed
            and str(terminal.get('state', '')).lower() in {'succeeded', 'completed'}
            and asset is not None
            and object_ok
            and len(objects) == 1,
            'the API crashed while the stale attempt held the lease; the restarted worker produced one valid replacement object and reference',
            {
                'observedBusy': observed,
                'jobState': terminal.get('state'),
                'attempts': terminal.get('attempts'),
                'asset': asset,
                'physicalObjectsForDigest': objects,
                'objectHashValid': object_ok,
            },
        )

    def s5_interrupted_move(self) -> None:
        album = 'Fault Move Window'
        relative, directory, titles = self.make_source(album, seconds=4)
        source = next(directory.glob('*.mp3'))
        digest = sha256(source)
        job_id = self.ingest(relative)
        done = self.wait_job(job_id, {'succeeded', 'completed', 'failed'}, timeout=120)
        if str(done.get('state', '')).lower() not in {'succeeded', 'completed'}:
            self.record('DATA-17 interrupted move', False, f'source ingest failed: {done.get("state")}')
            return
        track = self.track_by_title(titles[0])
        asset = self.asset_for_track(track['public_id'])
        target = self.volumes['/media/library2']
        target_key = int(self.psql(f"SELECT id FROM storage_volume WHERE public_id = '{target['id']}'"))
        shard = self.prepare_shard(self.q.data / 'library2', digest)
        os.chmod(shard, 0o555)
        self.freshen_recent_auth()
        try:
            status, body = self.api_json(
                'POST',
                f'/api/v1/admin/storage/assets/{asset["public_id"]}/move-jobs',
                body={'targetVolumeId': target['id']},
            )
            move_job = body['jobId'] if status == 202 else ''
            if move_job:
                self.psql(f"UPDATE job SET max_attempts = 1 WHERE public_id = '{move_job}'")
            failed = self.wait_first_attempt(move_job, timeout=120) if move_job else {}
            if move_job:
                self.cancel(move_job)
            after = self.asset_for_track(track['public_id'])
            source_path = self.q.library / asset['relative_path']
            target_path = self.q.data / 'library2' / asset['relative_path']
            source_intact = source_path.exists() and sha256(source_path) == digest
            target_visible = target_path.exists()
            still_source = after is not None and after['volume_id'] == asset['volume_id']
            self.record(
                'DATA-17 interrupted move',
                status == 202 and still_source and source_intact and not target_visible,
                'a read-only target shard failed the copy; the database kept the source location and the source object stayed intact',
                {
                    'moveJob': move_job,
                    'jobState': failed.get('state'),
                    'locationAfter': after,
                    'sourceIntact': source_intact,
                    'targetVisible': target_visible,
                },
            )
        finally:
            os.chmod(shard, 0o2775)

        # Retry the move and prove the target object is verified.
        status, body = self.api_json(
            'POST',
            f'/api/v1/admin/storage/assets/{asset["public_id"]}/move-jobs',
            body={'targetVolumeId': target['id']},
        )
        move_job = body.get('jobId') if status == 202 else ''
        done = self.wait_job(move_job, {'succeeded', 'completed', 'failed'}, timeout=180) if move_job else {}
        after = self.asset_for_track(track['public_id'])
        target_path = self.q.data / 'library2' / after['relative_path'] if after else None
        ok = (
            str(done.get('state', '')).lower() in {'succeeded', 'completed'}
            and after is not None
            and after['volume_id'] == target_key
            and target_path is not None
            and target_path.exists()
            and sha256(target_path) == digest
        )
        self.record(
            'DATA-17 move recovery',
            ok,
            'the retried move switched the reference to a byte-verified target object',
            {'jobState': done.get('state'), 'location': after},
        )

    def s6_reclamation_window(self) -> None:
        album = 'Fault Reclaim Window'
        relative, directory, titles = self.make_source(album, seconds=4, frequency=520)
        source = next(directory.glob('*.mp3'))
        digest = sha256(source)
        job_id = self.ingest(relative)
        self.wait_job(job_id, {'succeeded', 'completed', 'failed'}, timeout=120)
        track = self.track_by_title(titles[0])
        asset = self.asset_for_track(track['public_id'])
        target = self.volumes['/media/library2']
        target_key = int(self.psql(f"SELECT id FROM storage_volume WHERE public_id = '{target['id']}'"))
        # Keep the source shard unwritable so the post-switch reclaim cannot unlink.
        shard_relative = '/'.join(asset['relative_path'].split('/')[:4])
        self.container_chmod(shard_relative, 0o555)
        self.freshen_recent_auth()
        try:
            status, body = self.api_json(
                'POST',
                f'/api/v1/admin/storage/assets/{asset["public_id"]}/move-jobs',
                body={'targetVolumeId': target['id']},
            )
            move_job = body.get('jobId') if status == 202 else ''
            if move_job:
                self.psql(f"UPDATE job SET max_attempts = 1 WHERE public_id = '{move_job}'")
            failed = self.wait_first_attempt(move_job, timeout=120) if move_job else {}
            after = self.asset_for_track(track['public_id'])
            source_path = self.q.library / asset['relative_path']
            target_path = self.q.data / 'library2' / after['relative_path'] if after else None
            source_retained = source_path.exists() and sha256(source_path) == digest
            target_valid = target_path is not None and target_path.exists() and sha256(target_path) == digest
            switched = after is not None and after['volume_id'] == target_key
            self.record(
                'DATA-17 reclamation window',
                status == 202 and switched and source_retained and target_valid,
                'reclamation failed after the reference switched; the target stayed verified and the old source object was retained, not lost',
                {
                    'moveJob': move_job,
                    'jobState': failed.get('state'),
                    'location': after,
                    'sourceRetained': source_retained,
                    'targetValid': target_valid,
                },
            )
        finally:
            self.container_chmod(shard_relative, 0o775)

        # Retry finishing the reclaim.
        status, body = self.api_json(
            'POST',
            f'/api/v1/admin/storage/assets/{asset["public_id"]}/move-jobs',
            body={'targetVolumeId': target['id']},
        )
        move_job = body.get('jobId') if status == 202 else ''
        done = self.wait_job(move_job, {'succeeded', 'completed', 'failed'}, timeout=180) if move_job else {}
        after = self.asset_for_track(track['public_id'])
        source_path = self.q.library / asset['relative_path']
        target_path = self.q.data / 'library2' / after['relative_path'] if after else None
        reclaimed = not source_path.exists()
        target_valid = target_path is not None and target_path.exists() and sha256(target_path) == digest
        self.record(
            'DATA-17 reclamation recovery',
            reclaimed and target_valid,
            'after restoring write access the retried move reclaimed the old object and kept the verified target',
            {'jobState': done.get('state'), 'sourceReclaimed': reclaimed, 'targetValid': target_valid},
        )

    def s7_quarantine_failure(self) -> None:
        album = 'Fault Quarantine Window'
        relative, directory, titles = self.make_source(album, seconds=4, frequency=600)
        job_id = self.ingest(relative)
        self.wait_job(job_id, {'succeeded', 'completed', 'failed'}, timeout=120)
        track = self.track_by_title(titles[0])
        asset = self.asset_for_track(track['public_id'])
        object_path = self.q.library / asset['relative_path']
        digest = sha256(object_path)
        # Hold the asset row so the quarantine update waits, then terminate the
        # waiting API backend, simulating a database failure mid-quarantine.
        locker = subprocess.Popen(
            [
                'docker',
                'compose',
                '-f',
                str(ROOT / 'compose.dev.yaml'),
                '-f',
                str(self.q.override),
                '--env-file',
                str(self.q.env_file),
                '-p',
                self.q.project,
                'exec',
                '-T',
                'postgres',
                'psql',
                '-U',
                'melodee',
                '-d',
                'melodee',
                '-c',
                'BEGIN; SELECT id FROM media_asset WHERE public_id = '
                f"'{asset['public_id']}' FOR UPDATE; SELECT pg_sleep(20); COMMIT;",
            ],
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
        )
        self.freshen_recent_auth()
        time.sleep(2)
        killed = False
        quarantine_status = None
        try:
            import threading

            result = {}

            def call():
                client = self.stack.new_client()
                try:
                    status, _, _ = client.request(
                        'POST',
                        f'/api/v1/admin/storage/assets/{asset["public_id"]}/quarantine',
                    )
                    result['status'] = status
                finally:
                    client.close()

            thread = threading.Thread(target=call, daemon=True)
            thread.start()
            deadline = time.time() + 10
            backend = ''
            while time.time() < deadline:
                backend = self.psql(
                    'SELECT COALESCE(max(pid), 0) FROM pg_stat_activity '
                    "WHERE wait_event_type = 'Lock' AND query LIKE '%media_asset%' "
                    'AND pid <> pg_backend_pid()'
                )
                if backend and backend != '0':
                    break
                time.sleep(0.2)
            if backend and backend != '0':
                self.psql(f'SELECT pg_terminate_backend({backend})')
                killed = True
            thread.join(timeout=15)
            quarantine_status = result.get('status')
        finally:
            locker.terminate()
            try:
                locker.wait(timeout=5)
            except subprocess.TimeoutExpired:
                locker.kill()
        after = self.asset_for_track(track['public_id'])
        still_present = object_path.exists() and sha256(object_path) == digest
        is_quarantined = any(
            item['id'] == asset['public_id'] and item.get('quarantined') for item in self.asset_inventory()
        )
        playback_ok, _, _ = self.stream_ok(track['public_id'])
        self.record(
            'DATA-17 quarantine failure window',
            killed and still_present and not is_quarantined and playback_ok,
            'a terminated database backend failed the quarantine update; the asset remained available with intact bytes',
            {
                'backendTerminated': killed,
                'quarantineStatus': quarantine_status,
                'quarantined': is_quarantined,
                'objectIntact': still_present,
                'playback': playback_ok,
                'location': after,
            },
        )
        # Normal quarantine and release still work and preserve bytes.
        status, _ = self.api_json('POST', f'/api/v1/admin/storage/assets/{asset["public_id"]}/quarantine')
        status_release, _ = self.api_json(
            'POST', f'/api/v1/admin/storage/assets/{asset["public_id"]}/release-quarantine'
        )
        playback_after, _, _ = self.stream_ok(track['public_id'])
        self.record(
            'DATA-17 quarantine recovery',
            status == 204
            and status_release == 204
            and playback_after
            and object_path.exists()
            and sha256(object_path) == digest,
            'normal quarantine and release completed and playback resumed with the same bytes',
            {'quarantine': status, 'release': status_release, 'playback': playback_after},
        )

    def s8_cancellation(self) -> None:
        album = 'Fault Cancellation Window'
        relative, directory, titles = self.make_source(album, tracks=3, seconds=300, wav=True, frequency=680)
        before = self.counts()
        job_id = self.ingest(relative)
        deadline = time.time() + 120
        running = False
        while time.time() < deadline:
            job = self.job(job_id)
            if str(job.get('state', '')).lower() == 'running' and int(job.get('attempts') or 0) >= 1:
                running = True
                break
            time.sleep(0.02)
        # Cancel while the first Track is still being normalized; the per-Track
        # safe boundary must stop the remaining Tracks.
        time.sleep(0.05)
        self.cancel(job_id)
        terminal = self.wait_job(
            job_id,
            {'cancelled', 'canceled', 'failed', 'succeeded', 'completed'},
            timeout=300,
        )
        committed = []
        for title in titles:
            track = self.track_by_title(title)
            if not track:
                continue
            asset = self.asset_for_track(track['public_id'])
            path = self.q.library / asset['relative_path'] if asset else None
            committed.append(
                {
                    'title': title,
                    'track': track['public_id'],
                    'asset': asset,
                    'objectValid': bool(
                        path is not None
                        and path.exists()
                        and asset is not None
                        and sha256(path) == asset['content_digest']
                    ),
                }
            )
        orphans = self.unreferenced()
        media_orphans = [item for item in orphans if '/aux/' not in item]
        orphan_complete = all(
            (self.q.library / item).exists() and sha256(self.q.library / item) in item for item in media_orphans
        )
        ok = (
            running
            and str(terminal.get('state', '')).lower() in {'cancelled', 'canceled'}
            and 0 <= len(committed) < len(titles)
            and all(item['objectValid'] for item in committed)
            and orphan_complete
        )
        self.record(
            'DATA-17 cancellation',
            ok,
            'cancellation at the per-Track boundary stopped the remaining Tracks; committed media stayed verified',
            {
                'jobState': terminal.get('state'),
                'reason': terminal.get('reason_code') or terminal.get('reasonCode'),
                'committedTracks': len(committed),
                'committed': committed,
                'countsBefore': before,
                'countsAfter': self.counts(),
                'unreferencedObjects': orphans,
                'mediaOrphansComplete': orphan_complete,
            },
        )

        recovery_job = self.ingest(relative)
        done = self.wait_job(recovery_job, {'succeeded', 'completed', 'failed'}, timeout=300)
        recovered = []
        for title in titles:
            track = self.track_by_title(title)
            asset = self.asset_for_track(track['public_id']) if track else None
            path = self.q.library / asset['relative_path'] if asset else None
            recovered.append(
                {
                    'title': title,
                    'track': track['public_id'] if track else None,
                    'objectValid': bool(
                        path is not None
                        and path.exists()
                        and asset is not None
                        and sha256(path) == asset['content_digest']
                    ),
                }
            )
        placeholders = ','.join(f"'{title}'" for title in titles)
        memberships = int(
            self.psql(
                'SELECT count(*) FROM release_membership rm '
                'JOIN track t ON t.id = rm.track_id '
                f'WHERE t.title IN ({placeholders})'
            )
        )
        self.record(
            'DATA-17 cancellation recovery',
            str(done.get('state', '')).lower() in {'succeeded', 'completed'}
            and all(item['objectValid'] for item in recovered)
            and len([item for item in recovered if item['track']]) == len(titles)
            and memberships >= len(titles),
            're-running the cancelled source completed every Track and membership with verified objects',
            {'jobState': done.get('state'), 'tracks': recovered, 'memberships': memberships},
        )

    def s9_marker_loss(self) -> None:
        album = 'Fault Marker Loss'
        relative, directory, titles = self.make_source(album, seconds=3, frequency=740)
        job_id = self.ingest(relative)
        self.wait_job(job_id, {'succeeded', 'completed', 'failed'}, timeout=120)
        before_objects = self.object_files()
        before_counts = self.counts()
        marker = self.q.library / '.melodee-volume'
        marker_bytes = marker.read_bytes()
        marker.unlink()
        try:
            relative2, _, titles2 = self.make_source('Fault Marker Loss Two', seconds=3, frequency=760)
            job2 = self.ingest(relative2)
            failed = self.wait_first_attempt(job2, timeout=120)
            self.cancel(job2)
            after_objects = self.object_files()
            after_counts = self.counts()
            self.record(
                'DATA-17 storage marker loss',
                after_objects == before_objects
                and after_counts == before_counts
                and self.track_by_title(titles2[0]) is None,
                'publication refused a missing volume marker and created no object or catalog row',
                {
                    'jobState': failed.get('state'),
                    'reason': failed.get('reason_code') or failed.get('reasonCode'),
                    'objectsBefore': len(before_objects),
                    'objectsAfter': len(after_objects),
                    'stagingFiles': sorted(self.staging_files()),
                },
            )
        finally:
            marker.write_bytes(marker_bytes)
        # Recovery: readiness and a normal ingest.
        relative3, _, titles3 = self.make_source('Fault Marker Recovered', seconds=3, frequency=780)
        job3 = self.ingest(relative3)
        done = self.wait_job(job3, {'succeeded', 'completed', 'failed'}, timeout=180)
        track3 = self.track_by_title(titles3[0])
        asset3 = self.asset_for_track(track3['public_id']) if track3 else None
        object_ok = False
        if asset3:
            path = self.q.library / asset3['relative_path']
            object_ok = path.exists() and sha256(path) == asset3['content_digest']
        self.record(
            'DATA-17 marker recovery',
            str(done.get('state', '')).lower() in {'succeeded', 'completed'} and asset3 is not None and object_ok,
            'after restoring the marker the volume verified and ingestion published normally',
            {'jobState': done.get('state'), 'asset': asset3},
        )

    def s10_mount_identity_loss(self) -> None:
        displaced = self.q.library.with_name('library.displaced')
        if displaced.exists():
            raise QualError('displaced library already exists')
        self.q.compose('stop', 'api')
        os.rename(self.q.library, displaced)
        self.q.library.mkdir(parents=True, exist_ok=True)
        try:
            self.q.compose('up', '-d', 'api')
            time.sleep(5)
            status, payload = self.api_json('GET', '/readyz') if self._api_up() else (0, {})
            written = [path for path in self.q.library.rglob('*') if path.is_file()]
            self.record(
                'DATA-17 mount identity loss',
                len(written) == 0,
                'an empty replacement mount was refused; no marker, staging file or object was written into the unintended directory',
                {'readyzStatus': status, 'readyz': payload, 'filesWritten': [str(path) for path in written]},
            )
        finally:
            self.q.compose('stop', 'api')
            for path in sorted(self.q.library.rglob('*'), reverse=True):
                if path.is_file():
                    path.unlink()
                else:
                    path.rmdir()
            self.q.library.rmdir()
            os.rename(displaced, self.q.library)
            self.q.compose('up', '-d', 'api')
            self.stack.wait_healthy(self.stack.api_container)
            self.stack.q.wait_http('/readyz')
        # Recovery: existing playback and a fresh ingest.
        relative, _, titles = self.make_source('Fault Mount Recovered', seconds=3, frequency=800)
        job_id = self.ingest(relative)
        done = self.wait_job(job_id, {'succeeded', 'completed', 'failed'}, timeout=180)
        track = self.track_by_title(titles[0])
        asset = self.asset_for_track(track['public_id']) if track else None
        playback_ok = False
        if asset:
            playback_ok, _, _ = self.stream_ok(track['public_id'])
        self.record(
            'DATA-17 mount recovery',
            str(done.get('state', '')).lower() in {'succeeded', 'completed'} and playback_ok,
            'after restoring the mount the API verified storage, played existing media and ingested new media',
            {'jobState': done.get('state'), 'playback': playback_ok},
        )

    def _api_up(self) -> bool:
        deadline = time.time() + 60
        while time.time() < deadline:
            try:
                status, _ = self.api_json('GET', '/healthz')
                if status == 200:
                    return True
            except Exception:
                pass
            time.sleep(2)
        return False

    # -- driver ------------------------------------------------------------
    def run(self, only: set[str] | None = None) -> dict:
        self.load_volumes()
        scenarios = [
            ('S1', self.s1_staging_before_publication),
            ('S2', self.s2_publication_before_commit),
            ('S3', self.s3_lease_loss),
            ('S4', self.s4_crash_replacement),
            ('S5', self.s5_interrupted_move),
            ('S6', self.s6_reclamation_window),
            ('S7', self.s7_quarantine_failure),
            ('S8', self.s8_cancellation),
            ('S9', self.s9_marker_loss),
            ('S10', self.s10_mount_identity_loss),
        ]
        for key, function in scenarios:
            if only and key not in only:
                continue
            print(f'\n==> {key} {function.__name__}', flush=True)
            try:
                function()
            except Exception as error:  # keep the remaining windows measurable
                self.record(function.__name__, False, f'unexpected failure: {type(error).__name__}: {error}')
        return {
            'schema': 'melodee-data17-fault-windows/1',
            'generatedAt': dt.datetime.now(dt.UTC).isoformat(),
            'candidate': self.q.docker('inspect', self.stack.api_container, '--format', '{{.Image}}').stdout.strip(),
            'project': self.q.project,
            'origin': self.q.origin,
            'fixture': 'synthetic sine-tone MP3/WAV generated by this harness',
            'scenarios': self.results,
            'failures': self.failures,
            'result': 'PASS' if not self.failures else 'FAIL',
        }


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument('--run', required=True)
    parser.add_argument('--only', default='')
    parser.add_argument('--report', default=str(ROOT / 'design' / 'evidence' / 'data17-fault-windows.json'))
    args = parser.parse_args()
    stack = DataStack(args.run)
    faults = Faults(stack)
    only = {item.strip().upper() for item in args.only.split(',') if item.strip()}
    report = faults.run(only or None)
    path = Path(args.report)
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(report, indent=2) + '\n', encoding='utf-8')
    print(json.dumps({'result': report['result'], 'failures': report['failures']}))
    print(f'report: {path}')
    return 0 if report['result'] == 'PASS' else 1


if __name__ == '__main__':
    try:
        sys.exit(main())
    except QualError as error:
        print(f'fault harness: {error}', file=sys.stderr)
        sys.exit(2)
