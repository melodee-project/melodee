"""Regression tests for the gitleaks configuration (`.gitleaks.toml`).

The configuration allowlists reviewed false positives: provenance digests,
synthetic test tokens and design prose. An allowlist is only safe while it stays
narrow, so these tests prove that:

* the configuration parses and the default rule set is still extended;
* no path allowlist entry matches tracked production source (a test fixture
  directory is fine, `api/src/` is not);
* a planted credential in every component is still detected, including one on
  the same line as an exempt fixture, while the one exempt JWT fixture stays
  exempt;
* the current working tree scans clean with the configuration.

`gitleaks` itself is a tool, not a Python dependency. The tests are skipped with
an explicit reason when it is not on PATH or `GITLEAKS_BIN` is not set; the
`analysis` workflow installs it, so in CI they always run and a skip there is a
failure, not a pass.
"""

from __future__ import annotations

import json
import os
import re
import shutil
import subprocess
import tempfile
import tomllib
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
CONFIG = ROOT / '.gitleaks.toml'
GITLEAKS = os.environ.get('GITLEAKS_BIN') or shutil.which('gitleaks')
ANSI = re.compile(r'\x1b\[[0-9;]*m')

# Directories whose tracked files are production source and must never be
# covered by a path allowlist entry.
PRODUCTION_DIRS = (
    'api/src/',
    'api/scripts/',
    'api/migrations/',
    'api/fuzz/fuzz_targets/',
    'cli/src/',
    'cli/scripts/',
    'admin-ui/src/',
    'admin-ui/scripts/',
    'auth-ui/src/',
    'auth-ui/scripts/',
    'website/scripts/',
    'scripts/',
    'config/',
)
TEST_FILE = re.compile(r'(^|/)tests/|\.test\.(ts|tsx|mjs|js)$|(^|/)src/test/|_test\.py$|/test_[a-z_]+\.py$')


# The repository's own secret scanner (scripts/do-prechecks.py) and gitleaks
# both scan this file, so no contiguous credential-shaped literal may appear in
# the source. Assemble every probe secret from parts: the parts are harmless on
# their own, and the probe text written at test time is the real, contiguous
# secret that gitleaks must detect.
def _secret(*parts: str) -> str:
    return ''.join(parts)


_SENDGRID = _secret('SG.zq8VwXyZ0aBcDeFgHiJkLmNoPqRsTu_-', '1234567890abcdefghijklmnopqrstu')
_DB_PASSWORD = _secret('S3cretPa55', 'xW9zT4mN8bL6y')
_AWS_KEY = _secret('wJalrXUtnFEMI/K7MDENG/bPxRfiCYz', 'EXAMPLEKEY')
_HEX_TOKEN = _secret('9f8e7d6c5b4a39281706f5e4d3c2b1a0', '9f8e7d6c5b4a39281706f5e4d3c2b1a0')
_GITHUB_PAT = _secret('ghp_', '16C7e42F295cG8vQz7b4u3Y2x1wV0sT9r8N7mL6k')
_STRIPE_KEY = _secret('sk_live_', '4eC39HqLyjWDarjtT1zdp7dcT')
_JWT_PROD = _secret(
    'eyJhbGciOiJSUzI1NiIsImtpZCI6InByb2Qta2V5IiwidHlwIjoiSldUIn0.',
    'eyJhdWQiOiJyZWFsIn0.',
    'c2lnbmF0dXJl',
)
_JWT_TEST_WRONG_LENGTH = _secret(
    'eyJhbGciOiJSUzI1NiIsImtpZCI6InRlc3Qta2V5IiwidHlwIjoiSldUIn0.',
    'eyJhdWQiOiJyZWFsIn0.',
    'c2lnbmF0dXJl',
)
_PASSPHRASE = _secret('correct-horse-battery-', 'staple-9')
_ENV_PASSWORD = _secret('vGq7rKp2xW9zT4mN8bL6y', 'H0cJ3sD5fA')
_SAME_LINE = _secret('hip7Qp9ZtK2wLn', '4Rv')

# (relative path, text, must the repository configuration still detect it)
PROBES = [
    ('api/src/planted_probe.rs', f'SENDGRID_API_KEY = "{_SENDGRID}"\n', True),
    ('cli/src/planted.rs', f'let db_password = "{_DB_PASSWORD}";\n', True),
    ('api/tests/planted.rs', f'const AWS: &str = "{_AWS_KEY}";\n', False),
    ('api/src/planted2.rs', f'let token = "{_HEX_TOKEN}";\n', True),
    ('admin-ui/src/planted.ts', f'const token = "{_GITHUB_PAT}";\n', True),
    ('auth-ui/src/planted.ts', f'export const KEY = "{_STRIPE_KEY}";\n', True),
    # A JWT whose header is not the fixture's, or whose segment lengths differ,
    # must still be reported: the exemption is anchored to the exact fixture.
    ('api/src/planted3.rs', f'const A: &str = "{_JWT_PROD}";\n', True),
    ('api/src/planted4.rs', f'const B: &str = "{_JWT_TEST_WRONG_LENGTH}";\n', True),
    ('scripts/planted.py', f'SMTP_PASSWORD = "{_PASSPHRASE}"\n', True),
    ('config/planted.env', f'MELODEE_DB_PASSWORD={_ENV_PASSWORD}\n', True),
    # A real-looking secret next to an exempt fixture token on the same line.
    (
        'api/src/planted5.rs',
        f'let a = "0123456789abcdef0123456789abcdef01234567"; let password = "{_SAME_LINE}";\n',
        True,
    ),
]
# The single JWT fixture the configuration exempts, by file.
EXEMPT_FIXTURE = 'api/src/auth/google.rs'


def gitleaks(*arguments: str) -> tuple[int, str]:
    completed = subprocess.run([GITLEAKS, *arguments], cwd=ROOT, capture_output=True, text=True)
    return completed.returncode, completed.stdout + completed.stderr


@unittest.skipUnless(GITLEAKS, 'gitleaks is not installed; set GITLEAKS_BIN or install gitleaks')
class GitleaksConfigTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.temporary = tempfile.TemporaryDirectory()
        cls.report = Path(cls.temporary.name) / 'report.json'

    @classmethod
    def tearDownClass(cls):
        cls.temporary.cleanup()

    def findings(self, path: Path) -> list[str]:
        code, output = gitleaks(
            'dir',
            str(path),
            '--config',
            str(CONFIG),
            '--no-banner',
            '--redact',
            '--report-format',
            'json',
            '--report-path',
            str(self.report),
        )
        self.assertIn(code, (0, 1), ANSI.sub('', output))
        if not self.report.exists():
            return []
        found = [item['RuleID'] for item in json.loads(self.report.read_text())]
        self.report.unlink()
        return found

    def test_configuration_parses_and_extends_the_default_rules(self):
        config = tomllib.loads(CONFIG.read_text(encoding='utf-8'))
        self.assertTrue(config['extend']['useDefault'])
        allowlist = config['allowlist']
        self.assertIn('paths', allowlist)
        self.assertIn('regexes', allowlist)
        for pattern in allowlist['paths'] + allowlist['regexes'] + allowlist.get('stopwords', []):
            re.compile(pattern)

    def test_no_path_entry_covers_tracked_production_source(self):
        patterns = [
            re.compile(pattern) for pattern in tomllib.loads(CONFIG.read_text(encoding='utf-8'))['allowlist']['paths']
        ]
        tracked = (
            subprocess.run(['git', 'ls-files', '-z'], cwd=ROOT, check=True, capture_output=True)
            .stdout.decode()
            .split('\0')
        )
        covered = [path for path in tracked if path and any(p.match(path) for p in patterns)]
        production = [path for path in covered if path.startswith(PRODUCTION_DIRS) and not TEST_FILE.search(path)]
        self.assertEqual(production, [], 'path allowlist entries cover production source')
        # The entries must still cover the files they exist for.
        self.assertIn('api/openapi/v1/GENERATED-CONSUMERS.json', covered)

    def test_planted_credentials_are_still_detected(self):
        for name, text, expected in PROBES:
            with self.subTest(probe=name):
                path = ROOT / name
                path.write_text(text, encoding='utf-8')
                try:
                    found = self.findings(path)
                finally:
                    path.unlink()
                self.assertEqual(bool(found), expected, f'{name}: rules {found}')

    def test_the_exempt_jwt_fixture_is_exempt_and_is_the_only_one(self):
        self.assertEqual(self.findings(ROOT / EXEMPT_FIXTURE), [])
        sources = subprocess.run(
            ['git', 'grep', '-l', 'InRlc3Qta2V5Ii', '--', 'api/src', 'cli/src', 'admin-ui/src', 'auth-ui/src'],
            cwd=ROOT,
            capture_output=True,
            text=True,
        )
        self.assertEqual(sources.stdout.split(), [EXEMPT_FIXTURE])

    def test_the_working_tree_scans_clean(self):
        # Scan exactly the committed tree, materialized with `git archive` and
        # scanned from inside that directory so paths are repo-relative (the same
        # shape the CI `gitleaks git` scan and the path allowlist expect). This
        # keeps gitignored build output, node_modules and nested agent worktrees
        # out of the result.
        with tempfile.TemporaryDirectory() as workdir:
            archive = subprocess.run(['git', 'archive', 'HEAD'], cwd=ROOT, check=True, capture_output=True)
            subprocess.run(['tar', '-x', '-C', workdir], input=archive.stdout, check=True)
            completed = subprocess.run(
                [GITLEAKS, 'dir', '.', '--config', str(CONFIG), '--no-banner', '--redact'],
                cwd=workdir,
                capture_output=True,
                text=True,
            )
            self.assertEqual(completed.returncode, 0, ANSI.sub('', completed.stdout + completed.stderr)[-600:])


if __name__ == '__main__':
    unittest.main()
