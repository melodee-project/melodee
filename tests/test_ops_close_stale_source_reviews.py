#!/usr/bin/env python3
"""Tests for `scripts/ops/close_stale_source_reviews.py`.

Two layers:

* a fast in-process layer with a fake database, covering path classification,
  dry-run/no-write behaviour, closure + audit semantics, batch boundaries, error
  handling and option validation;
* a disposable-PostgreSQL integration layer that applies every repository
  migration, seeds a stale-set shape and runs the real `psql` adapter, proving
  dry-run writes nothing, apply writes review + audit rows atomically, and a
  re-run is a no-op.
"""

from __future__ import annotations

import importlib.util
import io
import os
import shutil
import socket
import subprocess
import sys
import tempfile
import unittest
import unittest.mock as mock
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
SCRIPT = ROOT / "scripts" / "ops" / "close_stale_source_reviews.py"
MIGRATIONS = ROOT / "api" / "migrations"


def _load_script():
    name = "melodee_ops_close_stale_source_reviews"
    spec = importlib.util.spec_from_file_location(name, SCRIPT)
    if spec is None or spec.loader is None:
        raise AssertionError(f"no import spec for {SCRIPT}")
    module = importlib.util.module_from_spec(spec)
    sys.modules[name] = module
    try:
        spec.loader.exec_module(module)
    finally:
        sys.modules.pop(name, None)
    return module


ops = _load_script()


class FakeDatabase:
    """In-memory stand-in for `ReviewDatabase` (only open rows are visible)."""

    def __init__(self, rows) -> None:
        self.open = {row.public_id: row for row in rows}
        self.audited: list[tuple[str, str, str, str]] = []
        self.close_calls = 0
        self.failures_remaining = 0

    def open_reviews(self, reasons):
        return [row for row in self.open.values() if row.reason_code in reasons]

    def close_batch(self, public_ids, *, note, actor, detail):
        self.close_calls += 1
        if self.failures_remaining:
            self.failures_remaining -= 1
            raise ops.ScriptError("synthetic batch failure")
        closed = []
        for public_id in public_ids:
            if public_id not in self.open:
                continue
            del self.open[public_id]
            self.audited.append((public_id, note, actor, detail))
            closed.append(public_id)
        return closed


def _uuid(number: int) -> str:
    return f"00000000-0000-4000-8000-{number:012d}"


PRESENT_RELATIVE = "complete/Present Band [1]/[2020] Present Album"
STALE_RELATIVE = "complete/Gone Band [2]/[1998] Gone Album"
STALE_ABSOLUTE = "/media/inbound/complete/Also Gone [3]/[2001] Gone Album"
QUARANTINE_RELATIVE = ".quarantine-variant-conflicts/complete/Gone Band [2]/[1998] Gone Album"


def _make_inbound_root(base: Path) -> Path:
    root = base / "inbound"
    (root / PRESENT_RELATIVE).mkdir(parents=True)
    (root / PRESENT_RELATIVE / "01 - One.mp3").write_bytes(b"synthetic")
    (root / QUARANTINE_RELATIVE).mkdir(parents=True)
    return root


def _rows() -> list:
    return [
        ops.ReviewRecord(_uuid(1), STALE_RELATIVE, ops.DEFAULT_REASON),
        ops.ReviewRecord(_uuid(2), PRESENT_RELATIVE, ops.DEFAULT_REASON),
        ops.ReviewRecord(_uuid(3), QUARANTINE_RELATIVE, ops.DEFAULT_REASON),
        ops.ReviewRecord(_uuid(4), STALE_ABSOLUTE, ops.DEFAULT_REASON),
        ops.ReviewRecord(
            _uuid(5), f"/media/inbound/{PRESENT_RELATIVE}", ops.DEFAULT_REASON
        ),
        ops.ReviewRecord(_uuid(6), None, ops.DEFAULT_REASON),
        ops.ReviewRecord(_uuid(7), "../../etc/passwd", ops.DEFAULT_REASON),
        # A different reason code must not be selected by the default filter.
        ops.ReviewRecord(_uuid(8), STALE_RELATIVE, "audio_invalid"),
    ]


class StaleSourceReviewToolTest(unittest.TestCase):
    def setUp(self) -> None:
        self._tmp = tempfile.TemporaryDirectory(prefix="melodee-ops-reviews-")
        self.base = Path(self._tmp.name)
        self.inbound = _make_inbound_root(self.base)

    def tearDown(self) -> None:
        self._tmp.cleanup()

    def _options(self, **overrides):
        values = {
            "inbound_root": self.inbound,
            "reasons": (ops.DEFAULT_REASON,),
            "actor": "ops:test",
            "apply": False,
            "batch_size": ops.DEFAULT_BATCH_SIZE,
            "purge_date": "2026-12-12",
            "database_url_env": ops.DEFAULT_DATABASE_URL_ENV,
            "psql": "psql",
        }
        values.update(overrides)
        return ops.Options(**values)

    def test_path_classification_covers_relative_absolute_quarantine_and_unsafe(self) -> None:
        for raw, expected in [
            (STALE_RELATIVE, ops.CLOSE),
            (PRESENT_RELATIVE, ops.PRESENT),
            (QUARANTINE_RELATIVE, ops.QUARANTINE),
            (STALE_ABSOLUTE, ops.CLOSE),
            (f"/media/inbound/{PRESENT_RELATIVE}", ops.PRESENT),
            (None, ops.NO_PATH),
            ("", ops.NO_PATH),
            ("../../etc/passwd", ops.UNSAFE),
            (STALE_RELATIVE.replace("/", "\x00"), ops.UNSAFE),
        ]:
            _path, classification = ops.resolve_source_path(raw, self.inbound)
            self.assertEqual(classification, expected, raw)

    def test_dry_run_writes_nothing_and_prints_the_summary(self) -> None:
        database = FakeDatabase(_rows())
        out = io.StringIO()
        code = ops.run(self._options(apply=False), database, out)

        self.assertEqual(code, 0)
        self.assertEqual(database.close_calls, 0, "dry-run must not call the writer")
        self.assertEqual(database.audited, [], "dry-run must write no audit rows")
        text = out.getvalue()
        self.assertIn("mode: DRY-RUN", text)
        self.assertIn("open candidates: 7", text)
        self.assertIn("missing source (closable): 2", text)
        self.assertIn("present (skipped): 2", text)
        self.assertIn("quarantine (skipped): 1", text)
        self.assertIn("no source path (skipped): 1", text)
        self.assertIn("unsafe source path (skipped): 1", text)
        self.assertIn("dry-run: no rows written; pass --apply to close the stale set", text)
        self.assertIn(
            "summary: candidates=7 closed=0 skipped-present=2 skipped-quarantine=1", text
        )
        self.assertIn("errors=0", text)

    def test_apply_closes_only_missing_cases_and_audits_each_one(self) -> None:
        database = FakeDatabase(_rows())
        out = io.StringIO()
        code = ops.run(self._options(apply=True), database, out)

        self.assertEqual(code, 0)
        self.assertEqual(
            {entry[0] for entry in database.audited}, {_uuid(1), _uuid(4)}
        )
        for public_id, note, actor, detail in database.audited:
            self.assertIn(public_id, {_uuid(1), _uuid(4)})
            self.assertEqual(actor, "ops:test")
            self.assertTrue(note.startswith("Stale-source purge (2026-12-12):"))
            self.assertIn("no longer exists", note)
            self.assertEqual(
                detail,
                "state=rejected reason=queue-delete source=stale-missing purge=2026-12-12",
            )
        self.assertIn("summary: candidates=7 closed=2", out.getvalue())
        # Nothing else was touched: present, quarantine, no-path, unsafe and the
        # other reason code stay open.
        self.assertEqual(
            set(database.open),
            {_uuid(2), _uuid(3), _uuid(5), _uuid(6), _uuid(7), _uuid(8)},
        )

    def test_re_running_apply_is_a_no_op(self) -> None:
        database = FakeDatabase(_rows())
        ops.run(self._options(apply=True), database, io.StringIO())
        database.audited.clear()
        database.close_calls = 0

        out = io.StringIO()
        code = ops.run(self._options(apply=True), database, out)

        self.assertEqual(code, 0)
        self.assertEqual(database.close_calls, 0, "no batch should be attempted")
        self.assertEqual(database.audited, [])
        self.assertIn("summary: candidates=5 closed=0", out.getvalue())

    def test_batch_size_bounds_each_transaction(self) -> None:
        database = FakeDatabase(_rows())
        out = io.StringIO()
        code = ops.run(self._options(apply=True, batch_size=1), database, out)

        self.assertEqual(code, 0)
        self.assertEqual(database.close_calls, 2)
        self.assertIn("batch 1: closed 1 of 1", out.getvalue())
        self.assertIn("batch 2: closed 1 of 1", out.getvalue())

    def test_batch_failure_is_counted_and_does_not_block_other_batches(self) -> None:
        database = FakeDatabase(_rows())
        database.failures_remaining = 1
        out = io.StringIO()
        code = ops.run(self._options(apply=True, batch_size=1), database, out)

        self.assertEqual(code, 1)
        self.assertIn("batch 1: error: synthetic batch failure", out.getvalue())
        self.assertIn("errors=1", out.getvalue())
        self.assertEqual(len(database.audited), 1, "the second batch still landed")

    def test_reason_filter_accepts_repeats_and_comma_lists(self) -> None:
        options = ops.build_options(
            [
                "--inbound-root",
                str(self.inbound),
                "--reason",
                "source.incomplete, audio_invalid",
                "--reason",
                "media.unsupported",
            ]
        )
        self.assertEqual(
            options.reasons, ("source.incomplete", "audio_invalid", "media.unsupported")
        )
        self.assertFalse(options.apply, "dry-run is the default")
        self.assertEqual(options.reasons[0], ops.DEFAULT_REASON)

    def test_invalid_options_are_rejected(self) -> None:
        with self.assertRaises(ops.ScriptError):
            ops.build_options(["--inbound-root", str(self.base / "missing")])
        with self.assertRaises(ops.ScriptError):
            ops.build_options(["--inbound-root", str(self.inbound), "--batch-size", "0"])
        with self.assertRaises(ops.ScriptError):
            ops.build_options(
                ["--inbound-root", str(self.inbound), "--batch-size", str(ops.MAX_BATCH_SIZE + 1)]
            )
        with self.assertRaises(ops.ScriptError):
            ops.build_options(["--inbound-root", str(self.inbound), "--purge-date", "12/12/2026"])
        with self.assertRaises(ops.ScriptError):
            ops.build_options(["--inbound-root", str(self.inbound), "--actor", "  "])
        with self.assertRaises(ops.ScriptError):
            ops.build_options(["--inbound-root", str(self.inbound), "--reason", ","])

    def test_main_requires_the_database_url_environment_variable(self) -> None:
        with mock.patch.dict(os.environ, {ops.DEFAULT_DATABASE_URL_ENV: ""}):
            code = ops.main(["--inbound-root", str(self.inbound)], out=io.StringIO())
        self.assertEqual(code, 2)


def _free_port() -> int:
    with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as sock:
        sock.bind(("127.0.0.1", 0))
        return int(sock.getsockname()[1])


@unittest.skipUnless(
    shutil.which("initdb") and shutil.which("pg_ctl") and shutil.which("psql"),
    "Local PostgreSQL binaries (initdb/pg_ctl/psql) required for the disposable DB test",
)
class DisposablePostgresIntegrationTest(unittest.TestCase):
    """End-to-end closure against the real schema and the real psql adapter."""

    @classmethod
    def setUpClass(cls) -> None:
        cls._tmp = tempfile.TemporaryDirectory(prefix="melodee-ops-reviews-pg-")
        base = Path(cls._tmp.name)
        cls._pgdata = base / "data"
        sockdir = base / "sock"
        sockdir.mkdir()
        cls._port = _free_port()
        cls._dsn = f"postgresql://postgres@127.0.0.1:{cls._port}/melodee_ops_test"
        cls._inbound = base / "inbound"
        (cls._inbound / PRESENT_RELATIVE).mkdir(parents=True)
        (cls._inbound / PRESENT_RELATIVE / "01 - One.mp3").write_bytes(b"synthetic")
        (cls._inbound / QUARANTINE_RELATIVE).mkdir(parents=True)

        subprocess.run(
            [
                "initdb",
                "-D",
                str(cls._pgdata),
                "-U",
                "postgres",
                "--auth=trust",
                "--no-locale",
                "-E",
                "UTF8",
            ],
            check=True,
            capture_output=True,
        )
        subprocess.run(
            [
                "pg_ctl",
                "-D",
                str(cls._pgdata),
                "-o",
                f"-p {cls._port} -k {sockdir} -c listen_addresses=127.0.0.1",
                "-l",
                str(base / "pg.log"),
                "start",
            ],
            check=True,
            capture_output=True,
        )
        subprocess.run(
            [
                "psql",
                f"postgresql://postgres@127.0.0.1:{cls._port}/postgres",
                "-c",
                "CREATE DATABASE melodee_ops_test;",
            ],
            check=True,
            capture_output=True,
        )
        for migration in sorted(MIGRATIONS.glob("*.sql")):
            completed = subprocess.run(
                ["psql", cls._dsn, "-X", "-v", "ON_ERROR_STOP=1", "-f", str(migration)],
                capture_output=True,
                text=True,
            )
            if completed.returncode != 0:
                raise RuntimeError(f"migration {migration.name} failed: {completed.stderr}")
        cls._seed()

    @classmethod
    def tearDownClass(cls) -> None:
        subprocess.run(
            ["pg_ctl", "-D", str(cls._pgdata), "-m", "immediate", "stop"], capture_output=True
        )
        cls._tmp.cleanup()

    @classmethod
    def _psql(cls, sql: str) -> str:
        completed = subprocess.run(
            ["psql", cls._dsn, "-X", "-q", "-t", "-A", "-v", "ON_ERROR_STOP=1"],
            input=sql,
            text=True,
            capture_output=True,
            check=False,
        )
        if completed.returncode != 0:
            raise AssertionError(f"psql error: {completed.stderr}")
        return completed.stdout.strip()

    @classmethod
    def _seed(cls) -> None:
        operation = _uuid(900)
        rows = [
            (_uuid(101), STALE_RELATIVE, "open"),
            (_uuid(102), PRESENT_RELATIVE, "open"),
            (_uuid(103), QUARANTINE_RELATIVE, "open"),
            (_uuid(104), STALE_ABSOLUTE, "open"),
            (_uuid(105), f"/media/inbound/{PRESENT_RELATIVE}", "open"),
            (_uuid(106), STALE_RELATIVE, "resolved"),
            (_uuid(107), STALE_RELATIVE, "rejected"),
        ]
        cls._psql(
            "INSERT INTO ingestion_operation "
            "(public_id, operation_kind, source_namespace, source_generation, discovered_at) "
            f"VALUES ('{operation}', 'ingest', 'inbound-job', 1, now());"
        )
        for public_id, source_path, state in rows:
            resolved = "now()" if state != "open" else "NULL"
            note = "'previously handled'" if state != "open" else "NULL"
            cls._psql(
                "INSERT INTO ingestion_review "
                "(public_id, operation_id, source_generation, subject, source_path, "
                " reason_code, state, resolved_at, resolution_note) "
                f"SELECT '{public_id}', id, 1, 'subject {public_id}', '{source_path}', "
                f"'source.incomplete', '{state}', {resolved}, {note} "
                f"FROM ingestion_operation WHERE public_id = '{operation}';"
            )

    def _count(self, where: str) -> int:
        return int(self._psql(f"SELECT count(*) FROM ingestion_review WHERE {where};"))

    def _audit_count(self) -> int:
        return int(self._psql("SELECT count(*) FROM operations_audit WHERE action = 'review.delete';"))

    def test_dry_run_apply_and_idempotent_re_run(self) -> None:
        environment = {ops.DEFAULT_DATABASE_URL_ENV: self._dsn}
        arguments = [
            "--inbound-root",
            str(self._inbound),
            "--purge-date",
            "2026-12-12",
            "--batch-size",
            "1",
        ]

        # 1. Dry-run writes nothing at all.
        out = io.StringIO()
        with mock.patch.dict(os.environ, environment):
            code = ops.main(arguments, out=out)
        self.assertEqual(code, 0, out.getvalue())
        text = out.getvalue()
        self.assertIn("missing source (closable): 2", text)
        self.assertIn("present (skipped): 2", text)
        self.assertIn("quarantine (skipped): 1", text)
        self.assertIn("dry-run: no rows written", text)
        self.assertEqual(self._count("state = 'open'"), 5)
        self.assertEqual(self._audit_count(), 0)

        # 2. Apply closes the three missing cases with a dated note and audit rows.
        out = io.StringIO()
        with mock.patch.dict(os.environ, environment):
            code = ops.main([*arguments, "--actor", "ops:test", "--apply"], out=out)
        self.assertEqual(code, 0, out.getvalue())
        self.assertIn("summary: candidates=5 closed=2", out.getvalue())
        self.assertEqual(
            self._count("state = 'open'"), 3, "only present/quarantine stay open"
        )
        self.assertEqual(self._count("state = 'rejected'"), 3, "the seeded rejected row remains")
        self.assertEqual(self._count("state = 'resolved'"), 1, "resolved rows are untouched")
        note = self._psql(
            "SELECT resolution_note FROM ingestion_review WHERE public_id = "
            f"'{_uuid(101)}';"
        )
        self.assertTrue(note.startswith("Stale-source purge (2026-12-12):"), note)
        self.assertIsNotNone(
            self._psql(
                "SELECT resolved_at FROM ingestion_review WHERE public_id = "
                f"'{_uuid(101)}' AND resolved_at IS NOT NULL;"
            )
        )
        self.assertEqual(self._audit_count(), 2, "one audit row per closed case")
        target = self._psql(
            "SELECT target FROM operations_audit WHERE target = "
            f"'ingestion_review:{_uuid(104)}';"
        )
        self.assertEqual(target, f"ingestion_review:{_uuid(104)}")
        detail = self._psql(
            "SELECT detail FROM operations_audit WHERE target = "
            f"'ingestion_review:{_uuid(104)}';"
        )
        self.assertEqual(
            detail,
            "state=rejected reason=queue-delete source=stale-missing purge=2026-12-12",
        )

        # 3. Re-running is a no-op: no new closes, no new audit rows.
        out = io.StringIO()
        with mock.patch.dict(os.environ, environment):
            code = ops.main([*arguments, "--actor", "ops:test", "--apply"], out=out)
        self.assertEqual(code, 0, out.getvalue())
        self.assertIn("closed=0", out.getvalue())
        self.assertEqual(self._audit_count(), 2)


if __name__ == "__main__":
    unittest.main()
