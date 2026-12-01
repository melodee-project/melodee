import copy
import json
import os
from pathlib import Path
import sys
import tempfile
import unittest
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / 'scripts'))
import system


class SystemTests(unittest.TestCase):
    def setUp(self):
        self.lock = system.read_lock()
        self.values = dict(COMPOSE_PROJECT_NAME='melodee', MELODEE_HOSTNAME='music.example.test',
                           MELODEE_BIND_IP='127.0.0.1', MELODEE_DB_PASSWORD='a'*64,
                           MELODEE_LIBRARY_PATH='./data/library', MELODEE_INBOUND_PATH='./data/inbound',
                           MELODEE_TLS_PATH='./secrets/tls', MELODEE_CLI_PATH='./cli-work')
        self.values.update({key: '' for _, key in system.KEYS.values()})

    def lockfile(self, data):
        with tempfile.TemporaryDirectory() as d:
            p = Path(d)/'lock.json'
            p.write_text(json.dumps(data))
            return system.read_lock(p)

    def candidate(self):
        lock = copy.deepcopy(self.lock)
        lock['status'] = 'candidate'
        for item in lock['components'].values():
            item['image'] = item['repository'] + '@sha256:' + 'f'*64
            self.values[item['env']] = item['image']
        return lock

    def test_starter_is_blocked(self):
        if self.lock['status'] == 'starter':
            with self.assertRaises(system.Failure):
                system.check_pins(self.values, self.lock, True)

    def test_candidate_requires_opt_in(self):
        lock = self.candidate()
        system.check_pins(self.values, self.lockfile(lock), True)
        with self.assertRaises(system.Failure):
            system.check_pins(self.values, lock, False)

    def test_qualified_pin_mismatch(self):
        lock = self.candidate()
        lock['status'] = 'qualified'
        system.check_pins(self.values, lock, False)
        self.values['MELODEE_API_IMAGE'] = 'ghcr.io/melodee-project/melodee:latest'
        with self.assertRaises(system.Failure):
            system.check_pins(self.values, lock, False)

    def test_legacy_image_rejected(self):
        lock = self.candidate()
        lock['components']['api']['image'] = 'ghcr.io/melodee-project/melodee@sha256:'+'f'*64
        with self.assertRaises(system.Failure):
            self.lockfile(lock)

    def test_latest_rejected(self):
        lock = self.candidate()
        lock['components']['api']['image'] = system.KEYS['api'][0]+':latest@sha256:'+'a'*64
        with self.assertRaises(system.Failure):
            self.lockfile(lock)

    def test_unpinned_candidate_rejected(self):
        lock = self.candidate()
        lock['components']['cli']['image'] = None
        with self.assertRaises(system.Failure):
            self.lockfile(lock)

    def test_valid_settings(self):
        system.validate_settings(self.values)

    def test_unsafe_settings(self):
        for key, bad in [('MELODEE_HOSTNAME', 'https://bad.test'), ('MELODEE_HOSTNAME', 'a.test;{}'),
                         ('MELODEE_BIND_IP', '::'), ('MELODEE_DB_PASSWORD', 'pass@word'),
                         ('MELODEE_LIBRARY_PATH', '/'), ('MELODEE_LIBRARY_PATH', '../music'),
                         ('COMPOSE_PROJECT_NAME', '-a')]:
            with self.subTest(key=key, bad=bad):
                with self.assertRaises(system.Failure):
                    system.validate_settings(self.values | {key: bad})

    def test_env_permissions_and_duplicate(self):
        with tempfile.TemporaryDirectory() as d:
            p = Path(d)/'.env'
            content = ''.join(f'{k}={v}\n' for k,v in self.values.items())
            system.private_write(p, content)
            self.assertEqual(system.read_env(p), self.values)
            with self.assertRaises(FileExistsError):
                system.private_write(p, 'no overwrite')
            p.chmod(0o644)
            with self.assertRaises(system.Failure):
                system.read_env(p)
            p.chmod(0o600)
            p.write_text(content+'MELODEE_HOSTNAME=bad.test\n')
            with self.assertRaises(system.Failure):
                system.read_env(p)

    def test_compose_environment_scrubbed(self):
        with mock.patch.dict(os.environ, {'MELODEE_DB_PASSWORD':'bad','COMPOSE_FILE':'bad','DOCKER_CONTEXT':'keep'}):
            env = system.clean_environment()
            self.assertNotIn('MELODEE_DB_PASSWORD', env)
            self.assertNotIn('COMPOSE_FILE', env)
            self.assertEqual(env['DOCKER_CONTEXT'], 'keep')

    def test_command_passes_args_verbatim(self):
        cmd = system.compose_cmd(self.values, 'run', 'cli', '--out', 'file with space')
        self.assertEqual(cmd[-1], 'file with space')
        self.assertIn('--env-file', cmd)
        self.assertIn('-f', cmd)

    def test_only_proxy_publishes_ports(self):
        # This small textual assertion is not a YAML parser or Docker check.
        compose = (system.ROOT/'compose.yaml').read_text()
        self.assertEqual(compose.count('\n    ports:'), 1)
        self.assertIn('profiles: [tools]', compose)
        self.assertNotIn('privileged:', compose)
        self.assertNotIn('docker.sock', compose)
        self.assertNotIn('build:', compose)
        self.assertIn('migrate, --check, --require-current', compose)

    def test_route_separation(self):
        conf = (system.ROOT/'config/nginx/default.conf.template').read_text()
        for path in ('/auth/', '/admin/', '/api/', '/assets/', '/readyz', '/api/v1/public/shares/'):
            self.assertIn(path, conf)
        self.assertIn('access_log off;', conf)
        self.assertIn('location / { return 404; }', conf)
        inc = (system.ROOT/'config/nginx/proxy.inc').read_text()
        self.assertIn('proxy_set_header Origin $http_origin;', inc)
        self.assertIn('proxy_set_header Sec-Fetch-Site $http_sec_fetch_site;', inc)


if __name__ == '__main__':
    unittest.main()
