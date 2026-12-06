"""Recovery-point manifest invariants (no Docker, no secrets)."""
import hashlib
import json
import sys
import tempfile
import unittest
from argparse import Namespace
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / 'scripts'))
import recovery


def write_private(path: Path, data: bytes) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(data)
    path.chmod(0o600)


class RecoveryPointTests(unittest.TestCase):
    def make_point(self, root: Path, *, status: str = 'incomplete') -> None:
        write_private(root/'database.dump', b'PGDMP synthetic')
        write_private(root/'api-data.tar', b'api-state')
        write_private(root/'library.tar', b'library')
        write_private(root/'configuration/env', b'MELODEE_HOSTNAME=music.example.test\n')
        manifest = {'schema': recovery.SCHEMA, 'status': status,
                    'schemaState': {'applied': 1, 'maxVersion': 1},
                    'volumeMarker': 'volume_id=00000000-0000-4000-8000-000000000001',
                    'artifacts': []}
        (root/'manifest.json').write_text(json.dumps(manifest))
        manifest['artifacts'] = recovery.artifact_list(root)
        manifest['status'] = 'complete'
        (root/'manifest.json').write_text(json.dumps(manifest))

    def test_complete_point_verifies_and_records_checksums(self):
        with tempfile.TemporaryDirectory() as d:
            root = Path(d)
            self.make_point(root)
            manifest = recovery.verify_recovery_point(root)
            self.assertTrue(manifest['artifacts'])
            for item in manifest['artifacts']:
                self.assertEqual(hashlib.sha256((root/item['path']).read_bytes()).hexdigest(),
                                 item['sha256'])

    def test_incomplete_and_corrupt_points_are_refused(self):
        with tempfile.TemporaryDirectory() as d:
            root = Path(d)
            self.make_point(root)
            manifest = json.loads((root/'manifest.json').read_text())
            manifest['status'] = 'incomplete'
            (root/'manifest.json').write_text(json.dumps(manifest))
            with self.assertRaises(recovery.RecoveryError):
                recovery.verify_recovery_point(root)
            self.make_point(root)
            (root/'database.dump').write_bytes(b'truncated')
            with self.assertRaises(recovery.RecoveryError):
                recovery.verify_recovery_point(root)
            self.make_point(root)
            (root/'unrecorded.txt').write_text('extra')
            with self.assertRaises(recovery.RecoveryError):
                recovery.verify_recovery_point(root)

    def test_missing_required_artifact_is_refused(self):
        with tempfile.TemporaryDirectory() as d:
            root = Path(d)
            self.make_point(root)
            (root/'library.tar').unlink()
            with self.assertRaises(recovery.RecoveryError):
                recovery.verify_recovery_point(root)

    def test_external_target_parser_redacts_and_rejects_ambiguity(self):
        target = recovery.parse_target(
            'postgresql://user:p%40ss@db.example.test:6543/melodee?sslmode=verify-full'
            '&sslrootcert=/etc/melodee-db/ca.pem')
        self.assertEqual(target, {'host': 'db.example.test', 'port': 6543,
                                  'database': 'melodee', 'user': 'user',
                                  'sslrootcert': '/etc/melodee-db/ca.pem'})
        self.assertEqual(recovery.database_target(
            'postgresql://user:secret@db.example.test/melodee'), 'db.example.test:5432/melodee')
        for bad in ('', 'mysql://user@db/db', 'postgresql://db/db',
                    'postgresql://user@db/a/b'):
            with self.subTest(bad=bad), self.assertRaises(recovery.RecoveryError):
                recovery.parse_target(bad)
        with self.assertRaises(recovery.RecoveryError) as caught:
            recovery.parse_target('postgresql://user:very-secret@db.example.test:99999/db')
        self.assertNotIn('very-secret', str(caught.exception))

    def test_external_deployment_appends_overlay_and_uses_url_database(self):
        with tempfile.TemporaryDirectory() as d:
            root = Path(d)
            env = root/'restore.env'
            env.write_text('MELODEE_DATABASE_MODE=external\n'
                           'MELODEE_DB_ADMIN_URL=postgresql://admin:secret@db.example.test/melodee_x\n'
                           'MELODEE_DB_APP_URL=postgresql://app:secret@db.example.test/melodee_x\n'
                           'MELODEE_DB_CLIENT_IMAGE=docker.io/library/postgres@sha256:' + 'd'*64 + '\n')
            env.chmod(0o600)
            deployment = recovery.Deployment(
                compose_files=[recovery.ROOT/'compose.yaml'], env_file=env, project='melodee-r',
                library=root/'library', tls=root/'tls')
            self.assertEqual(deployment.mode, 'external')
            self.assertEqual(deployment.db_name, 'melodee_x')
            self.assertIn(recovery.ROOT/'compose.external.yaml', deployment.compose_files)
            self.assertEqual(deployment.database_target, 'db.example.test:5432/melodee_x')

    def test_external_restore_refuses_missing_or_same_target(self):
        args = Namespace(target_database=None, target_admin_url_env='ADMIN_URL',
                         target_app_url_env='APP_URL', target_client_image=None,
                         dest_dir='/tmp/does-not-matter', project='melodee-r',
                         compose=[str(recovery.ROOT/'compose.yaml')], library='/tmp/library',
                         inbound='/tmp/inbound', tls='/tmp/tls', api_volume=None,
                         postgres_service='postgres', api_service='api', db_user='melodee',
                         db_name='melodee', hostname=None, set_env=[], target_ca_dir=None)
        manifest = {'databaseMode': 'external', 'databaseName': 'melodee',
                    'schemaState': {'serverMajor': 17}, 'hostname': 'music.example.test',
                    'volumeMarker': 'v', 'rowCounts': {}}
        with self.assertRaises(recovery.RecoveryError):
            recovery.restore_external(args, Path('/tmp/backup'), manifest, {})
        args.target_database = 'melodee'
        with mock.patch.dict('os.environ', {'ADMIN_URL': '', 'APP_URL': ''}):
            with self.assertRaises(recovery.RecoveryError):
                recovery.restore_external(args, Path('/tmp/backup'), manifest, {})
        with mock.patch.dict('os.environ', {
                'ADMIN_URL': 'postgresql://admin:secret@db.example.test/melodee',
                'APP_URL': 'postgresql://app:secret@db.example.test/melodee'}):
            with self.assertRaises(recovery.RecoveryError) as caught:
                recovery.restore_external(args, Path('/tmp/backup'), manifest, {})
        self.assertIn('different database name', str(caught.exception))
        self.assertNotIn('secret', str(caught.exception))

    def test_external_client_environment_uses_password_and_ca_mount(self):
        with tempfile.TemporaryDirectory() as d:
            values = {'MELODEE_DB_TLS_CA_PATH': d}
            environment, mounts = recovery.client_environment(
                values, 'postgresql://app:p%40ss@db.example.test:6543/melodee'
                        '?sslmode=verify-full&sslrootcert=/etc/melodee-db/ca.pem')
        self.assertEqual(environment['PGHOST'], 'db.example.test')
        self.assertEqual(environment['PGUSER'], 'app')
        self.assertEqual(environment['PGPASSWORD'], 'p@ss')
        self.assertEqual(environment['PGSSLMODE'], 'verify-full')
        self.assertEqual(mounts, ['--add-host', 'host.docker.internal:host-gateway',
                                  '-v', f'{Path(d).resolve()}:/etc/melodee-db:ro'])

    def test_external_deployment_dump_and_restore_use_one_shot_client(self):
        with tempfile.TemporaryDirectory() as d:
            root = Path(d)
            env = root/'restore.env'
            env.write_text('MELODEE_DATABASE_MODE=external\n'
                           'MELODEE_DB_ADMIN_URL=postgresql://admin:secret@db.example.test/melodee_x\n'
                           'MELODEE_DB_APP_URL=postgresql://app:secret@db.example.test/melodee_x\n'
                           'MELODEE_DB_CLIENT_IMAGE=docker.io/library/postgres@sha256:' + 'e'*64 + '\n')
            env.chmod(0o600)
            deployment = recovery.Deployment(
                compose_files=[recovery.ROOT/'compose.yaml'], env_file=env, project='melodee-r',
                library=root/'library', tls=root/'tls')
            with mock.patch.object(recovery, 'client_run',
                                   return_value=mock.Mock(stdout=b'dump')) as client, \
                    mock.patch.object(deployment, 'compose') as compose:
                self.assertEqual(deployment.pg_dump(), b'dump')
                restore_result = mock.Mock(stdout=b'')
                client.return_value = restore_result
                deployment.pg_restore(b'dump')
            compose.assert_not_called()
            self.assertEqual(client.call_args_list[0].args[3],
                             ['pg_dump', '-Fc', '-d', 'melodee_x'])
            self.assertEqual(client.call_args_list[1].args[3],
                             ['pg_restore', '--no-owner', '--no-privileges',
                              '--exit-on-error', '-d', 'melodee_x'])
            self.assertNotIn('secret', ' '.join(client.call_args_list[0].args[3]))

    def test_external_restore_refuses_an_occupied_target(self):
        args = Namespace(target_database='melodee_restore', target_admin_url_env='ADMIN_URL',
                         target_app_url_env='APP_URL',
                         target_client_image='docker.io/library/postgres@sha256:' + 'f'*64,
                         dest_dir='/tmp/does-not-matter', project='melodee-r',
                         compose=[str(recovery.ROOT/'compose.yaml')], library='/tmp/library',
                         inbound='/tmp/inbound', tls='/tmp/tls', api_volume=None,
                         postgres_service='postgres', api_service='api', db_user='melodee',
                         db_name='melodee', hostname=None, set_env=[], target_ca_dir=None)
        manifest = {'databaseMode': 'external', 'databaseName': 'melodee_source',
                    'schemaState': {'serverMajor': 17}, 'hostname': 'music.example.test',
                    'volumeMarker': 'v', 'rowCounts': {}}
        with mock.patch.dict('os.environ', {
                'ADMIN_URL': 'postgresql://admin:secret@db.example.test/melodee_restore',
                'APP_URL': 'postgresql://app:secret@db.example.test/melodee_restore'}), \
                mock.patch.object(recovery, 'require_client_image', return_value='image'), \
                mock.patch.object(recovery, 'client_scalar', side_effect=['18', 'public.schema_migration']), \
                mock.patch.object(recovery, 'client_run',
                                  return_value=mock.Mock(stdout='pg_restore (PostgreSQL) 18.4')):
            with self.assertRaises(recovery.RecoveryError) as caught:
                recovery.restore_external(args, Path('/tmp/backup'), manifest, {})
        self.assertIn('already contains a Melodee schema', str(caught.exception))
        self.assertNotIn('secret', str(caught.exception))


if __name__ == '__main__':
    unittest.main()
