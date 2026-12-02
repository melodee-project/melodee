import copy
import io
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import unittest
from contextlib import redirect_stdout
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / 'scripts'))
import system


def docker_compose_available() -> bool:
    if not shutil.which('docker'):
        return False
    return subprocess.run(['docker', 'compose', 'version'], capture_output=True).returncode == 0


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

    def compose_config(self):
        if not docker_compose_available():
            self.skipTest('Docker Compose is unavailable')
        env = system.clean_environment()
        env.update(self.values)
        for repo, key in system.KEYS.values():
            env[key] = repo + '@sha256:' + '0'*64
        out = subprocess.run(['docker', 'compose', '--env-file', '/dev/null', '-f', str(system.ROOT/'compose.yaml'),
                              '--profile', 'tools', 'config', '--format', 'json'],
                             cwd=system.ROOT, env=env, check=True, capture_output=True, text=True)
        return json.loads(out.stdout)

    def location_blocks(self, text):
        blocks = {}
        lines = text.splitlines()
        i = 0
        while i < len(lines):
            match = re.match(r'\s*location\s+(.+?)\s*\{(.*)$', lines[i])
            if not match:
                i += 1
                continue
            spec = match.group(1).strip()
            body = [match.group(2)]
            depth = 1 + body[0].count('{') - body[0].count('}')
            i += 1
            while i < len(lines) and depth > 0:
                body.append(lines[i].strip())
                depth += lines[i].count('{') - lines[i].count('}')
                i += 1
            blocks[spec] = '\n'.join(body)
        return blocks

    def test_starter_is_blocked_even_with_candidate_flag(self):
        lock = copy.deepcopy(self.lock)
        lock['status'] = 'starter'
        for item in lock['components'].values():
            item['image'] = None
        with self.assertRaises(system.Failure):
            system.check_pins(self.values, lock, True)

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

    def test_lock_rejects_schema_status_version_platform_and_inventory(self):
        cases = {
            'schema': lambda lock: lock.update(schema=2),
            'status': lambda lock: lock.update(status='released'),
            'version': lambda lock: lock.update(distribution_version='9.9.9'),
            'platforms': lambda lock: lock.update(platforms=['linux/amd64']),
            'inventory': lambda lock: lock['components'].pop('cli'),
        }
        for name, mutate in cases.items():
            with self.subTest(name=name):
                lock = copy.deepcopy(self.lock)
                mutate(lock)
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

    def test_env_example_matches_validated_keys(self):
        example = (system.ROOT/'.env.example').read_text()
        keys = {line.split('=', 1)[0] for line in example.splitlines()
                if '=' in line and not line.lstrip().startswith('#')}
        self.assertEqual(keys, system.ENV_KEYS)

    def test_compose_references_are_validated_by_system_py(self):
        compose = (system.ROOT/'compose.yaml').read_text()
        refs = set(re.findall(r'\$\{(MELODEE_[A-Z0-9_]+)', compose))
        self.assertLessEqual(refs, system.ENV_KEYS)

    def test_only_proxy_publishes_ports_and_database_is_internal(self):
        compose = (system.ROOT/'compose.yaml').read_text()
        self.assertEqual(compose.count('\n    ports:'), 1)
        self.assertIn('profiles: [tools]', compose)
        self.assertNotIn('privileged:', compose)
        self.assertNotIn('docker.sock', compose)
        self.assertNotIn('build:', compose)
        self.assertIn('migrate, --check, --require-current', compose)
        cfg = self.compose_config()
        published = [name for name, svc in cfg['services'].items() if svc.get('ports')]
        self.assertEqual(published, ['proxy'])
        self.assertTrue(cfg['networks']['database']['internal'])
        self.assertNotIn('ports', cfg['services']['postgres'])

    def test_schema_check_gets_no_media_binds(self):
        cfg = self.compose_config()
        targets = [mount.get('target') for mount in cfg['services']['schema-check'].get('volumes', [])
                   if mount.get('type') == 'bind']
        self.assertEqual(targets, [])
        self.assertIn('/var/lib/melodee',
                      [mount.get('target') for mount in cfg['services']['schema-check'].get('volumes', [])])
        self.assertEqual(cfg['services']['schema-check'].get('restart'), 'no')
        self.assertEqual(set(cfg['services']['schema-check']['networks']), {'database'})
        self.assertEqual(set(cfg['services']['api']['networks']), {'front', 'database'})

    def test_long_running_services_have_init(self):
        cfg = self.compose_config()
        for name in ('api', 'auth-ui', 'admin-ui', 'proxy'):
            with self.subTest(service=name):
                self.assertTrue(cfg['services'][name].get('init'))
        self.assertIn('|| wget', ' '.join(cfg['services']['api']['healthcheck']['test']))

    def test_edge_route_table_and_streaming_split(self):
        edge = (system.ROOT/'config/nginx/default.conf.template').read_text()
        locations = self.location_blocks(edge)
        self.assertIn('return 302 /admin/;', locations['= /'])
        self.assertIn('return 308 /admin/;', locations['= /admin'])
        self.assertIn('return 308 /auth/login;', locations['= /auth'])
        self.assertIn('proxy_pass $admin;', locations['^~ /admin/'])
        self.assertIn('proxy_pass $auth;', locations['^~ /auth/'])
        self.assertIn('proxy_pass $auth;', locations['^~ /assets/'])
        self.assertIn('proxy_pass $auth;', locations['= /version.json'])
        self.assertIn('proxy_pass $api;', locations['^~ /api/'])
        self.assertIn('proxy_pass $api;', locations['= /healthz'])
        self.assertIn('proxy_pass $api;', locations['= /readyz'])
        self.assertIn('return 404;', locations['/'])
        self.assertIn('client_max_body_size 16m;', locations['^~ /api/'])
        self.assertIn('limit_req zone=melodee_shares', locations['^~ /api/v1/public/shares/'])
        streaming_locations = [spec for spec, body in locations.items() if 'melodee-streaming.inc' in body]
        self.assertEqual(len(streaming_locations), 4)
        for spec in streaming_locations:
            self.assertIn('proxy_pass $api;', locations[spec])
        self.assertNotIn('melodee-streaming.inc', locations['^~ /admin/'])
        compatibility = [spec for spec in locations if spec.startswith('~')]
        self.assertEqual(len(compatibility), 1)
        self.assertIn('proxy_pass $api;', locations[compatibility[0]])
        self.assertIn('access_log /dev/stdout melodee_safe if=$melodee_loggable;', edge)
        self.assertNotIn('access_log off;', edge)
        self.assertNotIn('proxy_buffering', edge)
        self.assertIn('limit_req zone=melodee_auth', locations['^~ /api/v1/auth/'])

    def test_proxy_and_streaming_includes_are_split(self):
        proxy = (system.ROOT/'config/nginx/proxy.inc').read_text()
        streaming = (system.ROOT/'config/nginx/streaming.inc').read_text()
        self.assertNotIn('proxy_buffering', proxy)
        self.assertIn('proxy_buffering off;', streaming)
        self.assertIn('proxy_read_timeout 3600s;', streaming)
        self.assertIn('proxy_set_header Origin $http_origin;', proxy)
        self.assertIn('proxy_set_header Sec-Fetch-Site $http_sec_fetch_site;', proxy)
        self.assertIn('proxy_set_header X-Forwarded-Port $server_port;', proxy)
        self.assertNotIn('X-Forwarded-Port 443', proxy)
        self.assertIn('proxy_set_header X-Request-Id $request_id;', proxy)

    def test_auth_ui_uses_vendored_security_headers(self):
        auth = (system.ROOT/'config/auth-ui/default.conf.template').read_text()
        self.assertIn('/etc/nginx/melodee-security-headers.conf', auth)
        self.assertNotIn('/etc/nginx/snippets/security-headers.conf', auth)
        headers = (system.ROOT/'config/auth-ui/security-headers.conf').read_text()
        self.assertIn('X-Frame-Options', headers)
        self.assertIn('X-Content-Type-Options', headers)
        self.assertNotIn('publickey-credentials-get=', headers)

    def test_status_and_stop_do_not_require_a_qualified_lock(self):
        with mock.patch.object(system, 'docker_output', return_value='') as output, \
                redirect_stdout(io.StringIO()):
            system.status(self.values)
            output.assert_called_once()
        rows = 'abc\tproxy\ndef\tpostgres\n'
        with mock.patch.object(system, 'docker_output', return_value=rows), \
                mock.patch.object(system.subprocess, 'run') as run, \
                redirect_stdout(io.StringIO()):
            system.stop(self.values)
            args = run.call_args.args[0]
            self.assertEqual(args[:4], ['docker', 'stop', '-t', '45'])
            self.assertEqual(args[4:], ['abc', 'def'])

    def test_install_refuses_existing_project_but_resume_continues(self):
        resources = {'containers': ['melodee-api-1'], 'volumes': [], 'networks': []}
        with mock.patch.object(system, 'project_resources', return_value=resources), \
                redirect_stdout(io.StringIO()):
            with self.assertRaises(system.Failure):
                system.install(self.values)
        with mock.patch.object(system, 'project_resources', return_value=resources), \
                mock.patch.object(system, 'compose') as compose, \
                redirect_stdout(io.StringIO()):
            system.install(self.values, resume=True)
            commands = [call.args[1:] for call in compose.call_args_list]
            self.assertIn(('run', '--rm', '--no-deps', '-T', 'api', 'migrate'), commands)
            self.assertEqual(commands[-1], ('up', '-d'))

    def test_install_warns_when_other_project_owns_a_database(self):
        empty = {'containers': [], 'volumes': [], 'networks': []}
        with mock.patch.object(system, 'project_resources', return_value=empty), \
                mock.patch.object(system, 'other_installations', return_value=['melodee-old']), \
                mock.patch.object(system, 'compose'), \
                redirect_stdout(io.StringIO()), \
                mock.patch.object(sys, 'stderr', new_callable=io.StringIO) as stderr:
            system.install(self.values)
        self.assertIn('melodee-old', stderr.getvalue())

    def make_storage_tree(self, root: Path) -> dict[str, str]:
        library, inbound, tls, cli = (root/'library', root/'inbound', root/'tls', root/'cli')
        for path in (library, inbound, tls, cli):
            path.mkdir(mode=0o700)
        for name in ('fullchain.pem', 'privkey.pem'):
            (tls/name).write_text('placeholder')
        (tls/'privkey.pem').chmod(0o600)
        return self.values | {'MELODEE_LIBRARY_PATH': str(library), 'MELODEE_INBOUND_PATH': str(inbound),
                              'MELODEE_TLS_PATH': str(tls), 'MELODEE_CLI_PATH': str(cli)}

    def test_validate_paths_rejects_overlap_and_unsafe_permissions(self):
        with tempfile.TemporaryDirectory() as d:
            root = Path(d)
            values = self.make_storage_tree(root)
            with mock.patch.object(system, 'ROOT', root):
                system.validate_paths(values)
                with self.assertRaises(system.Failure):
                    system.validate_paths(values | {'MELODEE_INBOUND_PATH': values['MELODEE_LIBRARY_PATH']})
                (root/'tls'/'privkey.pem').chmod(0o644)
                with self.assertRaises(system.Failure):
                    system.validate_paths(values)
                (root/'tls'/'privkey.pem').chmod(0o600)
                (root/'cli').chmod(0o755)
                with self.assertRaises(system.Failure):
                    system.validate_paths(values)
                (root/'cli').chmod(0o700)
                if os.geteuid() != 0:
                    (root/'library').chmod(0o500)
                    with self.assertRaises(system.Failure):
                        system.validate_paths(values)

    def test_validate_paths_allowlists_optional_provider_file(self):
        with tempfile.TemporaryDirectory() as d:
            root = Path(d)
            values = self.make_storage_tree(root)
            (root/'config').mkdir()
            provider = root/'config'/'api.env'
            provider.write_text('MELODEE_DB_PASSWORD=not-allowed\n')
            provider.chmod(0o600)
            with mock.patch.object(system, 'ROOT', root):
                with self.assertRaises(system.Failure):
                    system.validate_paths(values)
                provider.write_text('MELODEE_SMTP_HOST=smtp.example.test\n')
                system.validate_paths(values)
                provider.chmod(0o644)
                with self.assertRaises(system.Failure):
                    system.validate_paths(values)


if __name__ == '__main__':
    unittest.main()
