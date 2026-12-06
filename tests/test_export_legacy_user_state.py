#!/usr/bin/env python3
"""Unit coverage for the portable half of the legacy user-state exporter."""

from __future__ import annotations

import importlib.util
import sys
import unittest
import unittest.mock as mock
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
SCRIPT = ROOT / 'scripts/export_legacy_user_state.py'


def _load() -> object:
    name = 'melodee_export_legacy'
    spec = importlib.util.spec_from_file_location(name, SCRIPT)
    if spec is None or spec.loader is None:
        raise AssertionError('no import spec for the exporter')
    module = importlib.util.module_from_spec(spec)
    # Register before executing: dataclasses resolves the exporter's string
    # annotations through sys.modules[cls.__module__].
    sys.modules[name] = module
    try:
        with mock.patch.object(sys, 'argv', [str(SCRIPT)]):
            spec.loader.exec_module(module)
        return module
    finally:
        sys.modules.pop(name, None)


class PortableExportTest(unittest.TestCase):
    def setUp(self) -> None:
        self.module = _load()

    def test_source_instance_is_stable_and_hides_the_connection(self) -> None:
        first = self.module.source_instance_id('postgres://user:secret@pgsql.example:5432/melodee_prod?sslmode=disable')
        second = self.module.source_instance_id(
            'postgres://other:rotated@pgsql.example:5432/melodee_prod?sslmode=disable'
        )
        other = self.module.source_instance_id('postgres://user:secret@pgsql.example:5432/other_db')
        self.assertEqual(first, second)
        self.assertNotEqual(first, other)
        self.assertEqual(len(first), 16)
        self.assertNotIn('pgsql', first)
        self.assertNotIn('melodee_prod', first)

        conninfo = self.module.source_instance_id(
            'host=pgsql.example Port=5432 Database=melodee_prod Username=melodee Password=secret'
        )
        rotated = self.module.source_instance_id(
            'host=pgsql.example Port=5432 Database=melodee_prod Username=melodee Password=rotated'
        )
        self.assertEqual(conninfo, rotated)

    def test_track_reference_carries_hints_and_omits_empty_values(self) -> None:
        reference = self.module.portable_track(
            '001523f2-b361-4b2d-9705-f9d86eeb38f6',
            'Isolation',
            'Coldplay',
            'Parachutes',
            '254380.4',
        )
        self.assertEqual(reference['legacyRef'], '001523f2-b361-4b2d-9705-f9d86eeb38f6')
        self.assertEqual(reference['title'], 'Isolation')
        self.assertEqual(reference['artist'], 'Coldplay')
        self.assertEqual(reference['release'], 'Parachutes')
        self.assertEqual(reference['durationMs'], 254380)

        minimal = self.module.portable_track('key', None, '  ', ' ', '0')
        self.assertEqual(minimal, {'legacyRef': 'key'})

    def test_epoch_millis_requires_a_timestamp(self) -> None:
        self.assertIsNone(self.module.epoch_millis(None, 'field'))
        self.assertEqual(self.module.epoch_millis('2026-01-01T00:00:00Z', 'field'), 1767225600000)

    def test_oversized_state_is_split_into_bounded_parts(self) -> None:
        sections = {
            'favorites': [{'n': n} for n in range(7)],
            'ratings': [{'n': n} for n in range(5)],
            'dislikes': [],
            'events': [{'n': n} for n in range(4)],
            'summaries': [],
        }
        with mock.patch.object(self.module, 'PORTABLE_ITEM_LIMIT', 8):
            parts = self.module.portioned_sections(sections)
        self.assertGreater(len(parts), 1)
        for part in parts:
            self.assertLessEqual(sum(len(rows) for rows in part.values()), 8)
        self.assertEqual(sum(len(part['favorites']) for part in parts), 7)
        self.assertEqual(sum(len(part['events']) for part in parts), 4)


if __name__ == '__main__':
    unittest.main()
