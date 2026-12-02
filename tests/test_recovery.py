"""Recovery-point manifest invariants (no Docker, no secrets)."""
import hashlib
import json
import sys
import tempfile
import unittest
from pathlib import Path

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


if __name__ == '__main__':
    unittest.main()
