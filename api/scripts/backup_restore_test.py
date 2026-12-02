#!/usr/bin/env python3
"""Disposable PostgreSQL + storage backup/restore rehearsal.

Creates a synthetic Catalog/asset fixture, dumps the database, restores it into a
different database, copies the storage volume, and compares canonical identities
and asset references. Never runs against a non-`melodee_test*` database.
"""

from __future__ import annotations

import hashlib
import json
import os
import shutil
import socket
import subprocess
import sys
import tempfile
import time
import urllib.error
import urllib.request
import uuid
from pathlib import Path
from urllib.parse import urlsplit, urlunsplit

ROOT = Path(__file__).resolve().parent.parent


def fail(message: str) -> None:
    print(f"backup-restore: {message}", file=sys.stderr)
    raise SystemExit(2)


def psql(url: str, sql: str, *, quiet: bool = False) -> str:
    command = ["psql", url, "-v", "ON_ERROR_STOP=1", "--no-psqlrc", "-At", "-c", sql]
    result = subprocess.run(command, text=True, capture_output=True, check=False)
    if result.returncode != 0:
        print(result.stdout, file=sys.stderr)
        print(result.stderr, file=sys.stderr)
        fail("psql failed")
    if not quiet:
        return result.stdout.strip()
    return ""


def database_url(base: str, name: str) -> str:
    parts = urlsplit(base)
    return urlunsplit((parts.scheme, parts.netloc, f"/{name}", parts.query, ""))


def main() -> None:
    base = os.environ.get("MELODEE_TEST_DATABASE_URL")
    if not base:
        fail("MELODEE_TEST_DATABASE_URL is not set")
    base_name = urlsplit(base).path.lstrip("/")
    if not base_name.startswith("melodee_test"):
        fail("refusing a non-melodee_test database")
    for tool in ("psql", "pg_dump", "pg_restore", "createdb"):
        if shutil.which(tool) is None:
            fail(f"{tool} is not installed")

    suffix = f"{os.getpid()}_{hashlib.sha256(os.urandom(8)).hexdigest()[:8]}"
    source_name = f"melodee_test_backup_src_{suffix}"
    target_name = f"melodee_test_backup_dst_{suffix}"
    source_url = database_url(base, source_name)
    target_url = database_url(base, target_name)
    admin_url = database_url(base, "postgres")
    root = Path(tempfile.mkdtemp(prefix="melodee-backup-"))
    source_volume = root / "source-volume"
    target_volume = root / "target-volume"
    source_volume2 = root / "source-volume-2"
    target_volume2 = root / "target-volume-2"
    volume_public = str(uuid.uuid4())
    volume_public2 = str(uuid.uuid4())
    for path, marker in ((source_volume, volume_public), (source_volume2, volume_public2)):
        path.mkdir()
        (path / "objects").mkdir()
        (path / ".melodee-volume").write_text(f"volume_id={marker}\n")
    object_path = source_volume / "objects/sha256/backup.mp3"
    object_path.parent.mkdir(parents=True)
    subprocess.run(
        [
            "ffmpeg",
            "-v",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=440:duration=1",
            str(object_path),
        ],
        check=True,
        capture_output=True,
    )
    payload = object_path.read_bytes()
    digest = hashlib.sha256(payload).hexdigest()
    artwork_path = source_volume / "artwork/backup.jpg"
    artwork_path.parent.mkdir(parents=True)
    subprocess.run(
        [
            "ffmpeg",
            "-v",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
            "color=c=blue:s=100x100:d=1",
            "-frames:v",
            "1",
            str(artwork_path),
        ],
        check=True,
        capture_output=True,
    )
    artwork = artwork_path.read_bytes()
    artwork_digest = hashlib.sha256(artwork).hexdigest()
    raw_token = os.urandom(32).hex()
    token_digest = hashlib.sha256(raw_token.encode()).hexdigest()
    object_path2 = source_volume2 / "objects/sha256/backup2.mp3"
    object_path2.parent.mkdir(parents=True)
    subprocess.run(
        [
            "ffmpeg",
            "-v",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=660:duration=1",
            str(object_path2),
        ],
        check=True,
        capture_output=True,
    )
    payload2 = object_path2.read_bytes()
    digest2 = hashlib.sha256(payload2).hexdigest()
    try:
        psql(admin_url, f'CREATE DATABASE "{source_name}"')
        psql(admin_url, f'CREATE DATABASE "{target_name}"')
        for migration in sorted((ROOT / "migrations").glob("*.sql")):
            subprocess.run(
                [
                    "psql",
                    source_url,
                    "-v",
                    "ON_ERROR_STOP=1",
                    "--no-psqlrc",
                    "-q",
                    "-f",
                    str(migration),
                ],
                check=True,
                capture_output=True,
            )
        fixture = f"""
        INSERT INTO artist (public_id, kind, display_name, name_key)
        VALUES (gen_random_uuid(), 'group', 'Backup Artist', 'backup artist');
        INSERT INTO release
        (public_id, title, title_key, release_kind, classification, main_artist_id,
         original_year, year_precision)
        VALUES (gen_random_uuid(), 'Backup Album', 'backup album', 'real', 'studio',
                (SELECT id FROM artist WHERE name_key = 'backup artist'), 2024, 'year');
        INSERT INTO track (public_id, title, title_key)
        VALUES (gen_random_uuid(), 'Backup Track', 'backup track');
        INSERT INTO release_membership (public_id, release_id, track_id, position)
        VALUES (gen_random_uuid(), (SELECT id FROM release WHERE title_key = 'backup album'),
                (SELECT id FROM track WHERE title_key = 'backup track'), 1);
        INSERT INTO storage_volume
        (public_id, name, kind, mount_path, identity_marker)
        VALUES ('{volume_public}', 'backup-volume', 'local', '{source_volume}', '.melodee-volume');
        INSERT INTO media_asset
        (public_id, track_id, digest_algorithm, content_digest, byte_size, media_format,
         sample_rate_hz, channel_count, duration_ms)
        VALUES (gen_random_uuid(), (SELECT id FROM track WHERE title_key = 'backup track'),
                'sha256', '{digest}', {len(payload)}, 'mp3', 44100, 2, 1000);
        INSERT INTO asset_location
        (asset_id, volume_id, relative_path, byte_size, state, generation, owner_epoch,
         published_at, verified_at)
        VALUES ((SELECT id FROM media_asset WHERE content_digest = '{digest}'),
                (SELECT id FROM storage_volume WHERE name = 'backup-volume'),
                'objects/sha256/backup.mp3', {len(payload)}, 'verified', 1, 1, now(), now());
        UPDATE track SET preferred_asset_id =
          (SELECT id FROM media_asset WHERE content_digest = '{digest}')
          WHERE title_key = 'backup track';
        INSERT INTO storage_volume
        (public_id, name, kind, mount_path, identity_marker)
        VALUES ('{volume_public2}', 'backup-volume-2', 'local',
                '{source_volume2}', '.melodee-volume');
        INSERT INTO media_asset
        (public_id, track_id, digest_algorithm, content_digest, byte_size, media_format,
         sample_rate_hz, channel_count, duration_ms, lifecycle_state, quarantined_at)
        VALUES (gen_random_uuid(), (SELECT id FROM track WHERE title_key = 'backup track'),
                'sha256', '{digest2}', {len(payload2)}, 'mp3', 44100, 2, 1000,
                'quarantined', now());
        INSERT INTO asset_location
        (asset_id, volume_id, relative_path, byte_size, state, generation, owner_epoch,
         published_at, verified_at)
        VALUES ((SELECT id FROM media_asset WHERE content_digest = '{digest2}'),
                (SELECT id FROM storage_volume WHERE name = 'backup-volume-2'),
                'objects/sha256/backup2.mp3', {len(payload2)}, 'verified', 1, 1, now(), now());
        INSERT INTO job
        (public_id, kind, state, attempts, max_attempts, failure_class, reason_code)
        VALUES (gen_random_uuid(), 'cleanup', 'failed', 1, 3, 'permanent', 'backup_fixture');
        INSERT INTO job_schedule
        (public_id, kind, interval_ms, next_run_at, updated_by)
        VALUES (gen_random_uuid(), 'cleanup', 60000, now(), 'backup-fixture');
        INSERT INTO job_schedule_occurrence (schedule_id, occurrence_at, job_id)
        VALUES ((SELECT id FROM job_schedule WHERE updated_by = 'backup-fixture'),
                now(), (SELECT id FROM job WHERE reason_code = 'backup_fixture'));
        INSERT INTO artwork
        (public_id, owner_kind, owner_public_id, revision, source_kind, content_digest,
         width, height, media_type, storage_volume_id, relative_path, byte_size)
        VALUES (gen_random_uuid(), 'release',
                (SELECT public_id FROM release WHERE title_key = 'backup album'),
                1, 'upload', '{artwork_digest}', 100, 100, 'image/jpeg',
                (SELECT id FROM storage_volume WHERE name = 'backup-volume'),
                'artwork/backup.jpg', {len(artwork)});
        INSERT INTO ingestion_operation
        (public_id, operation_kind, source_namespace, source_generation, discovered_at)
        VALUES (gen_random_uuid(), 'ingest', 'backup', 1, now());
        INSERT INTO ingestion_review
        (public_id, operation_id, source_generation, subject, reason_code, state)
        VALUES (gen_random_uuid(),
                (SELECT id FROM ingestion_operation WHERE source_namespace = 'backup'),
                1, 'backup review', 'required_field_missing', 'open');
        INSERT INTO account (public_id, display_name)
        VALUES (gen_random_uuid(), 'Backup Account');
        INSERT INTO auth_session_family
        (public_id, account_id, method, created_at, absolute_expiry)
        VALUES (gen_random_uuid(),
                (SELECT id FROM account WHERE display_name = 'Backup Account'),
                'magic_link', now(), now() + interval '30 days');
        INSERT INTO auth_session
        (public_id, family_id, account_id, token_digest, generation, state,
         issued_at, rotate_at, absolute_expiry, state_changed_at, method)
        VALUES (gen_random_uuid(),
                (SELECT id FROM auth_session_family LIMIT 1),
                (SELECT id FROM account WHERE display_name = 'Backup Account'),
                '{token_digest}', 0, 'active', now(), now() + interval '15 minutes',
                now() + interval '30 days', now(), 'magic_link');
        INSERT INTO track_favorite (account_id, track_id, source)
        VALUES ((SELECT id FROM account WHERE display_name = 'Backup Account'),
                (SELECT id FROM track WHERE title_key = 'backup track'), 'backup');
        INSERT INTO track_rating (account_id, track_id, rating, source)
        VALUES ((SELECT id FROM account WHERE display_name = 'Backup Account'),
                (SELECT id FROM track WHERE title_key = 'backup track'), 5, 'backup');
        INSERT INTO track_dislike (account_id, track_id, source)
        VALUES ((SELECT id FROM account WHERE display_name = 'Backup Account'),
                (SELECT id FROM track WHERE title_key = 'backup track'), 'backup');
        INSERT INTO playlist
        (public_id, account_id, title, title_key, kind, visibility, revision)
        VALUES (gen_random_uuid(),
                (SELECT id FROM account WHERE display_name = 'Backup Account'),
                'Backup Playlist', 'backup playlist', 'static', 'private', 2);
        INSERT INTO playlist_entry (public_id, playlist_id, track_id, position, section, note)
        VALUES (gen_random_uuid(),
                (SELECT id FROM playlist WHERE title_key = 'backup playlist'),
                (SELECT id FROM track WHERE title_key = 'backup track'), 1, 'Set 1', NULL),
               (gen_random_uuid(),
                (SELECT id FROM playlist WHERE title_key = 'backup playlist'),
                (SELECT id FROM track WHERE title_key = 'backup track'), 2, 'Encore', 'repeat');
        INSERT INTO listening_event
        (public_id, listener_namespace, listener_id, event_namespace, event_value,
         track_id, occurred_at, played_ms, playback_source, completion_status,
         qualification, policy_revision)
        VALUES (gen_random_uuid(), 'account',
                (SELECT public_id::text FROM account WHERE display_name = 'Backup Account'),
                'backup', 'event-1',
                (SELECT id FROM track WHERE title_key = 'backup track'), now(), 1000,
                'import', 'unknown', 'unknown_coverage', 1);
        INSERT INTO historical_play_summary
        (account_id, track_id, source_namespace, source_instance, play_count, played_ms)
        VALUES ((SELECT id FROM account WHERE display_name = 'Backup Account'),
                (SELECT id FROM track WHERE title_key = 'backup track'),
                'backup', 'instance', 42, 42000);
        INSERT INTO auth_contact
        (public_id, account_id, kind, address, verified_at)
        VALUES (gen_random_uuid(),
                (SELECT id FROM account WHERE display_name = 'Backup Account'),
                'email', 'backup@example.test', now());
        INSERT INTO auth_protected_object
        (public_id, account_id, purpose, content_digest, storage_volume_id,
         relative_path, byte_size, created_at)
        VALUES (gen_random_uuid(),
                (SELECT id FROM account WHERE display_name = 'Backup Account'),
                'passkey', '{artwork_digest}',
                (SELECT id FROM storage_volume WHERE name = 'backup-volume'),
                'artwork/backup.jpg', {len(artwork)}, now());
        INSERT INTO auth_passkey_credential
        (public_id, account_id, credential_id, public_key_object_id, sign_count,
         transports, backed_up, created_at)
        VALUES (gen_random_uuid(),
                (SELECT id FROM account WHERE display_name = 'Backup Account'),
                'backup-credential-0001',
                (SELECT id FROM auth_protected_object
                  WHERE account_id = (SELECT id FROM account
                                      WHERE display_name = 'Backup Account')),
                0, 'internal', false, now());
        INSERT INTO public_share
        (public_id, account_id, target_kind, target_public_id, token_digest,
         expires_at, max_uses, created_at)
        VALUES (gen_random_uuid(),
                (SELECT id FROM account WHERE display_name = 'Backup Account'),
                'playlist',
                (SELECT public_id FROM playlist WHERE title_key = 'backup playlist'),
                repeat('a', 64), now() + interval '30 days', 10, now());
        INSERT INTO user_state_import
        (public_id, account_id, created_by, source_namespace, source_instance,
         schema_version, content_digest, status, item_count)
        VALUES (gen_random_uuid(),
                (SELECT id FROM account WHERE display_name = 'Backup Account'),
                'backup', 'backup', 'instance', 'melodee-user-state/1',
                repeat('b', 64), 'preview', 0);
        """
        psql(source_url, fixture)
        dump = root / "catalog.dump"
        subprocess.run(
            ["pg_dump", source_url, "--format=custom", "--file", str(dump)],
            check=True,
            capture_output=True,
        )
        restore = subprocess.run(
            ["pg_restore", "--dbname", target_url, "--no-owner", "--no-privileges", str(dump)],
            check=False,
            capture_output=True,
            text=True,
        )
        if restore.returncode != 0:
            print(restore.stderr, file=sys.stderr)
            fail("pg_restore failed")
        shutil.copytree(source_volume, target_volume)
        shutil.copytree(source_volume2, target_volume2)
        psql(
            target_url,
            f"UPDATE storage_volume SET mount_path = '{target_volume}' "
            "WHERE name = 'backup-volume'",
        )
        psql(
            target_url,
            f"UPDATE storage_volume SET mount_path = '{target_volume2}' "
            "WHERE name = 'backup-volume-2'",
        )
        query = """
        SELECT 'artist', public_id::text, display_name FROM artist
        UNION ALL SELECT 'release', public_id::text, title FROM release
        UNION ALL SELECT 'track', public_id::text, title FROM track
        UNION ALL SELECT 'asset', public_id::text, content_digest FROM media_asset
        UNION ALL SELECT 'location', asset_id::text, relative_path FROM asset_location
        UNION ALL SELECT 'membership', public_id::text, is_addition::text FROM release_membership
        UNION ALL SELECT 'job', public_id::text, state FROM job
        UNION ALL SELECT 'schedule', public_id::text, kind FROM job_schedule
        UNION ALL SELECT 'review', public_id::text, state FROM ingestion_review
        UNION ALL SELECT 'account', public_id::text, status FROM account
        UNION ALL SELECT 'auth_family', public_id::text, method FROM auth_session_family
        UNION ALL SELECT 'auth_session', public_id::text, state FROM auth_session
        UNION ALL SELECT 'artwork', public_id::text, content_digest FROM artwork
        UNION ALL SELECT 'favorite', track_id::text, account_id::text FROM track_favorite
        UNION ALL SELECT 'rating', track_id::text, rating::text FROM track_rating
        UNION ALL SELECT 'dislike', track_id::text, account_id::text FROM track_dislike
        UNION ALL SELECT 'playlist', public_id::text, title FROM playlist
        UNION ALL SELECT 'playlist_entry', public_id::text, section FROM playlist_entry
        UNION ALL SELECT 'listening_event', public_id::text, qualification FROM listening_event
        UNION ALL SELECT 'play_summary', track_id::text, play_count::text
            FROM historical_play_summary
        UNION ALL SELECT 'contact', public_id::text, address FROM auth_contact
        UNION ALL SELECT 'passkey', public_id::text, credential_id
            FROM auth_passkey_credential
        UNION ALL SELECT 'protected_object', public_id::text, relative_path
            FROM auth_protected_object
        UNION ALL SELECT 'share', public_id::text, target_kind FROM public_share
        UNION ALL SELECT 'user_state_import', public_id::text, status
            FROM user_state_import
        ORDER BY 1, 2;
        """
        source_rows = psql(source_url, query).splitlines()
        target_rows = psql(target_url, query).splitlines()
        if source_rows != target_rows:
            fail("canonical/asset rows differ after restore")
        restored = target_volume / "objects/sha256/backup.mp3"
        if not restored.exists() or hashlib.sha256(restored.read_bytes()).hexdigest() != digest:
            fail("restored media bytes do not match the recorded digest")
        restored2 = target_volume2 / "objects/sha256/backup2.mp3"
        if not restored2.exists() or hashlib.sha256(restored2.read_bytes()).hexdigest() != digest2:
            fail("restored second-volume bytes do not match the recorded digest")
        restored_artwork = target_volume / "artwork/backup.jpg"
        if (
            not restored_artwork.exists()
            or hashlib.sha256(restored_artwork.read_bytes()).hexdigest() != artwork_digest
        ):
            fail("restored artwork bytes do not match the recorded digest")
        for media in (restored, restored2, restored_artwork):
            probe = subprocess.run(
                ["ffprobe", "-v", "error", "-show_entries", "format=duration", str(media)],
                check=False,
                capture_output=True,
                text=True,
            )
            if probe.returncode != 0:
                fail(f"restored media is not probeable: {media}")
        searchable = psql(
            target_url,
            "SELECT count(*) FROM track WHERE title_key LIKE 'backup track%'",
        )
        if searchable != "1":
            fail("restored catalog is not searchable")
        binary = ROOT / "target/debug/melodee-api"
        if not binary.exists():
            fail("target/debug/melodee-api is missing; run cargo build before this rehearsal")
        with socket.socket() as probe:
            probe.bind(("127.0.0.1", 0))
            port = probe.getsockname()[1]
        env = dict(os.environ)
        env.update(
            {
                "MELODEE_DATABASE_URL": target_url,
                "MELODEE_HTTP_BIND": f"127.0.0.1:{port}",
                "MELODEE_PUBLIC_BASE_URL": f"http://127.0.0.1:{port}",
                "MELODEE_LOG_FILTER": "warn",
            }
        )
        server = subprocess.Popen(
            [str(binary)],
            env=env,
            stdout=subprocess.DEVNULL,
            stderr=subprocess.PIPE,
            text=True,
        )
        try:
            base = f"http://127.0.0.1:{port}"
            ready = False
            for _ in range(60):
                try:
                    with urllib.request.urlopen(f"{base}/readyz", timeout=1) as response:
                        ready = response.status == 200
                except (urllib.error.URLError, TimeoutError):
                    time.sleep(0.5)
                if ready:
                    break
            if not ready:
                server.terminate()
                try:
                    server.wait(timeout=5)
                except subprocess.TimeoutExpired:
                    server.kill()
                if server.stderr is not None:
                    print(server.stderr.read(), file=sys.stderr)
                fail("restored API did not become ready")
            track_id = psql(
                target_url,
                "SELECT public_id FROM track WHERE title_key = 'backup track'",
            )
            request = urllib.request.Request(
                f"{base}/api/v1/search?q=Backup%20Track&type=tracks",
                headers={"authorization": f"Bearer {raw_token}"},
            )
            with urllib.request.urlopen(request, timeout=5) as response:
                search_payload = json.loads(response.read())
            if not search_payload["tracks"]:
                fail("restored search returned no Tracks")
            request = urllib.request.Request(
                f"{base}/api/v1/tracks/{track_id}/stream",
                headers={"authorization": f"Bearer {raw_token}", "range": "bytes=0-1023"},
            )
            with urllib.request.urlopen(request, timeout=5) as response:
                if response.status != 206 or not response.read():
                    fail("restored ranged playback failed")
        finally:
            server.terminate()
            try:
                server.wait(timeout=5)
            except subprocess.TimeoutExpired:
                server.kill()
                server.wait(timeout=5)
        print(
            json.dumps(
                {
                    "scope": "disposable_backup_restore",
                    "database": source_name,
                    "restoredDatabase": target_name,
                    "rows": len(source_rows),
                    "assetDigest": digest,
                    "mediaBytes": len(payload),
                    "volume": str(target_volume),
                },
                indent=2,
            )
        )
    finally:
        psql(admin_url, f'DROP DATABASE IF EXISTS "{source_name}" WITH (FORCE)', quiet=True)
        psql(admin_url, f'DROP DATABASE IF EXISTS "{target_name}" WITH (FORCE)', quiet=True)
        shutil.rmtree(root, ignore_errors=True)


if __name__ == "__main__":
    main()
