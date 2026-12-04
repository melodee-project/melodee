"""Regression tests for the dev launcher's drop-directory handling.

The auto-ingest watcher watches inbound/incoming. When the API container
creates that folder first it owns a 0755 directory and the host operator
cannot drop releases into it; the launcher must pre-create it, keep it
group-writable, and refuse loudly when the drop box is not writable.
"""

import os
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

ROOT = Path(__file__).resolve().parents[1]


def import_dev():
    sys.path.insert(0, str(ROOT / "scripts"))
    try:
        import dev  # type: ignore[import-not-found]

        return dev
    finally:
        sys.path.pop(0)


class DevDropDirectoryTests(unittest.TestCase):
    def setUp(self):
        self.dev = import_dev()

    def test_creates_the_drop_directory_group_writable(self):
        with tempfile.TemporaryDirectory() as directory:
            with mock.patch.object(self.dev, "DEV", Path(directory)):
                self.dev.ensure_drop_directory()
                drop = Path(directory) / "data/library/inbound/incoming"
                self.assertTrue(drop.is_dir())
                self.assertEqual(drop.stat().st_mode & 0o7777, 0o2775)

    def test_repairs_a_group_unwritable_drop_directory(self):
        with tempfile.TemporaryDirectory() as directory:
            drop = Path(directory) / "data/library/inbound/incoming"
            drop.mkdir(parents=True)
            os.chmod(drop, 0o755)  # e.g. an earlier container-created layout
            with mock.patch.object(self.dev, "DEV", Path(directory)):
                self.dev.ensure_drop_directory()
            self.assertEqual(drop.stat().st_mode & 0o7777, 0o2775)

    def test_grants_group_write_to_already_dropped_release_trees(self):
        with tempfile.TemporaryDirectory() as directory:
            drop = Path(directory) / "data/library/inbound/incoming"
            disc = drop / "Artist - Album" / "Disc 1"
            disc.mkdir(parents=True)
            track = disc / "01.mp3"
            track.write_bytes(b"audio")
            os.chmod(drop, 0o2775)
            for path in (drop / "Artist - Album", disc):
                os.chmod(path, 0o755)
            os.chmod(track, 0o644)
            with mock.patch.object(self.dev, "DEV", Path(directory)):
                self.dev.ensure_drop_directory()
            self.assertEqual(
                (drop / "Artist - Album").stat().st_mode & 0o070,
                0o070,
                "the watcher needs write access to rename a consumed release",
            )
            self.assertEqual(disc.stat().st_mode & 0o070, 0o070)
            self.assertEqual(track.stat().st_mode & 0o060, 0o060)

    def test_refuses_a_drop_directory_the_operator_cannot_write(self):
        with tempfile.TemporaryDirectory() as directory:
            drop = Path(directory) / "data/library/inbound/incoming"
            drop.mkdir(parents=True)
            os.chmod(drop, 0o555)  # owner cannot write; repair requires root
            with mock.patch.object(self.dev, "DEV", Path(directory)):
                with self.assertRaises(SystemExit):
                    self.dev.ensure_drop_directory()


if __name__ == "__main__":
    unittest.main()
