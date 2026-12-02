"""Source-identity regression tests (PROD-24 / NEW-01).

`candidate.py` and `provenance.py` must hash the same Docker build context with
the same component-relative algorithm. The earlier implementations hashed
repo-relative and component-relative paths respectively, so both strict verifiers
failed on every component.
"""

import sys
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / 'scripts'))

import candidate  # noqa: E402
import provenance  # noqa: E402


class SourceIdentityTests(unittest.TestCase):
    def test_candidate_snapshot_and_provenance_agree_for_every_component(self):
        for component in provenance.COMPONENTS:
            with self.subTest(component=component):
                repo = provenance.source_identity(component)
                with tempfile.TemporaryDirectory() as directory:
                    destination = Path(directory) / component
                    candidate.copy_snapshot(component, destination)
                    snapshot = candidate.snapshot_identity(
                        destination,
                        revision=repo['revision'],
                        dirty=repo['dirty'],
                        repo_dirty_files=repo['dirtyFiles'],
                    )
                self.assertEqual(repo['sha256'], snapshot['sha256'])
                self.assertEqual(repo['fileCount'], snapshot['fileCount'])

    def test_build_context_uses_component_relative_paths_and_dockerignore(self):
        for component, info in provenance.COMPONENTS.items():
            files = provenance.component_files(component)
            self.assertTrue(files, component)
            self.assertTrue(all(not path.startswith(info['path'] + '/') for path in files))
            self.assertFalse(any('/node_modules/' in '/' + path for path in files))
            self.assertFalse(any(path.startswith('target/') for path in files))
        # The admin-ui Docker context excludes design evidence, so refreshing a
        # screenshot cannot change the image source identity.
        admin = provenance.component_files('admin-ui')
        self.assertFalse(any(path.startswith('design/') for path in admin))
        self.assertFalse(any(path.endswith('.png') and 'design/' in path for path in admin))
        api = provenance.component_files('api')
        self.assertFalse(any(path.startswith(('docs/', 'design/', 'tests/', 'scripts/')) for path in api))

    def test_included_source_tampering_changes_the_digest(self):
        component = 'cli'
        repo = provenance.source_identity(component)
        with tempfile.TemporaryDirectory() as directory:
            destination = Path(directory) / component
            candidate.copy_snapshot(component, destination)
            self.assertEqual(
                provenance.directory_content_identity(destination)['sha256'],
                repo['sha256'],
            )
            # Modify a file that is actually inside the build context.
            target = next(
                path for path in sorted(destination.rglob('*.rs'))
            )
            target.write_bytes(target.read_bytes() + b'\n// tampered\n')
            changed = provenance.directory_content_identity(destination)['sha256']
            self.assertNotEqual(changed, repo['sha256'])


if __name__ == '__main__':
    unittest.main()
