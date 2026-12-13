#!/usr/bin/env python3
"""Close open ingestion-review cases whose source directory no longer exists.

The Admin UI review queue accumulated `source.incomplete` cases for drop
directories that were deleted, moved or only partially copied, so the case can
never be ingested and would otherwise stay open forever. This operations tool
closes exactly that stale subset and leaves every other case untouched.

Safety model
------------
* **Dry-run is the default.** `--apply` is required to write anything.
* The inbound root must be an existing directory, so a wrong `--inbound-root`
  cannot make the whole queue look stale.
* Only `state = 'open'` rows are selected and re-checked in the closing SQL;
  `resolved` and `rejected` rows are never selected or modified.
* A case is closed only when its resolved source path does **not** exist.
* Source paths inside a `.quarantine-*` tree are skipped and counted separately:
  they are parked evidence, not ingestable sources, but the owner needs to see
  how many of them there are before deciding what to do with them.
* Each batch is one PostgreSQL transaction, so a failure rolls the batch back
  completely and a re-run retries it. Re-running after success is a no-op
  because closed cases are no longer selected.
* Closure mirrors `api/src/store/review.rs::close_deleted_audited`: state
  `rejected`, `resolved_at = now()`, a dated `resolution_note`, and one
  `operations_audit` row per closed case (`review.delete`,
  `ingestion_review:<public id>`) written in the same transaction.

Why direct database access
--------------------------
`POST /api/v1/admin/reviews/{id}/resolve` resolves one case per call and has no
bulk form; adding a bulk endpoint would be an OpenAPI contract change, which this
task forbids. The tool therefore connects with `psql` using a connection string
from the environment (never a hardcoded credential). The per-review API remains
the alternative for a handful of cases; this tool exists for the thousands that
have no remaining evidence and no Track to act on.

Path handling
-------------
`source.incomplete` rows carry paths relative to the inbound root
(`complete/V/VA/...`). Other reason codes can store API-absolute paths
(`/media/inbound/...`); that prefix is mapped onto `--inbound-root`, so the same
tool works when an operator broadens `--reason`. A path that leaves the root
(`..`), a NUL byte, or an unparseable path is never closed and is reported as
unsafe. Absolute paths outside `/media/inbound/` are checked as stored.

Runbook (prod host)
-------------------
The running API container mounts the inbound root at `/media/inbound`; on the
host it is `/incoming`. Export the same `MELODEE_DATABASE_URL` the API uses,
from the deployment environment or secret store (never type it into shell
history, a ticket or a screenshot):

    read -rs MELODEE_DATABASE_URL && export MELODEE_DATABASE_URL

Then, from the repository checkout:

    # 1. Dry-run against the host inbound root. Writes nothing.
    python3 scripts/ops/close_stale_source_reviews.py \\
        --inbound-root /incoming --reason source.incomplete

    # 2. Review the summary (candidates/missing/present/quarantine) and compare
    #    it with the queue counts before writing anything.

    # 3. Apply the same command with --apply. Safe to re-run.
    python3 scripts/ops/close_stale_source_reviews.py \\
        --inbound-root /incoming --reason source.incomplete \\
        --actor "ops:$(whoami)" --apply

    # 4. Verify in the Admin UI review queue; the closed rows are `rejected`
    #    with a `resolution_note` starting "Stale-source purge".

If the host cannot reach PostgreSQL, run the identical command inside a
container that has `psql` and the checkout mounted, with
`--inbound-root /media/inbound` (the container path). The script needs only
Python 3.11+ and `psql`.

The stale set is scoped automatically: a case is a candidate only when its
resolved source directory is missing. The tool deliberately does not inspect
`ingestion_review_field` to guess whether a case is year-only, so broadening
`--reason` still only closes cases whose source is gone. Use `--reason a,b` to
process several exact reason codes in one run.

Required environment
--------------------
`MELODEE_DATABASE_URL` (override the variable name with `--database-url-env`).
The value is passed to `psql` and is never printed by this tool.
"""

from __future__ import annotations

import argparse
import json
import os
import subprocess
import sys
import uuid
from dataclasses import dataclass
from datetime import date, datetime
from pathlib import Path, PurePosixPath
from typing import IO, Protocol, Sequence

DEFAULT_INBOUND_ROOT = "/media/inbound"
DEFAULT_REASON = "source.incomplete"
DEFAULT_ACTOR = "ops.close-stale-source-reviews"
DEFAULT_DATABASE_URL_ENV = "MELODEE_DATABASE_URL"
DEFAULT_BATCH_SIZE = 200
MAX_BATCH_SIZE = 1_000
API_INBOUND_PREFIX = "/media/inbound/"
QUARANTINE_MARKER = ".quarantine-"
MAX_REASON_CODES = 20
MAX_REASON_CHARS = 100

# Classification of one open review case against the inbound tree.
CLOSE = "missing"
PRESENT = "present"
QUARANTINE = "quarantine"
NO_PATH = "no-path"
UNSAFE = "unsafe"


class ScriptError(RuntimeError):
    """A configuration, database or SQL failure that aborts the run."""


@dataclass(frozen=True)
class ReviewRecord:
    """One open review row, as needed to decide closure."""

    public_id: str
    source_path: str | None
    reason_code: str


@dataclass(frozen=True)
class Options:
    """Validated run configuration."""

    inbound_root: Path
    reasons: tuple[str, ...]
    actor: str
    apply: bool
    batch_size: int
    purge_date: str
    database_url_env: str
    psql: str


@dataclass
class Summary:
    """Outcome counters printed in both modes."""

    candidates: int = 0
    missing: int = 0
    present: int = 0
    quarantine: int = 0
    no_path: int = 0
    unsafe: int = 0
    closed: int = 0
    already_closed: int = 0
    errors: int = 0
    batches: int = 0

    def render(self) -> str:
        return (
            f"summary: candidates={self.candidates} closed={self.closed} "
            f"skipped-present={self.present} skipped-quarantine={self.quarantine} "
            f"skipped-no-path={self.no_path} skipped-unsafe={self.unsafe} "
            f"already-closed={self.already_closed} errors={self.errors} "
            f"batches={self.batches} missing={self.missing}"
        )


class ReviewDatabase(Protocol):
    """The two database operations this tool needs."""

    def open_reviews(self, reasons: Sequence[str]) -> list[ReviewRecord]:
        """Open review rows for the exact reason codes, oldest first."""

    def close_batch(
        self,
        public_ids: Sequence[str],
        *,
        note: str,
        actor: str,
        detail: str,
    ) -> list[str]:
        """Reject the still-open ids and audit them in one transaction."""


def _quote_sql(value: str) -> str:
    if "\x00" in value:
        raise ScriptError("refusing to interpolate a NUL byte into SQL")
    return "'" + value.replace("'", "''") + "'"


def _uuid_literals(public_ids: Sequence[str]) -> str:
    literals: list[str] = []
    for value in public_ids:
        try:
            parsed = str(uuid.UUID(value))
        except (ValueError, AttributeError) as error:
            raise ScriptError(f"not a review public id: {value!r}") from error
        literals.append(f"{_quote_sql(parsed)}::uuid")
    return ", ".join(literals)


class PsqlDatabase:
    """`ReviewDatabase` backed by the `psql` client (no Python driver needed)."""

    def __init__(self, connection: str, psql: str = "psql") -> None:
        if not connection.strip():
            raise ScriptError("the database connection string is empty")
        self._connection = connection
        self._psql = psql

    def _execute(self, sql: str) -> str:
        environment = dict(os.environ)
        environment.setdefault("PGAPPNAME", "melodee-ops-close-stale-source-reviews")
        try:
            completed = subprocess.run(
                [
                    self._psql,
                    self._connection,
                    "-X",
                    "-q",
                    "-t",
                    "-A",
                    "-v",
                    "ON_ERROR_STOP=1",
                    "--single-transaction",
                ],
                input=sql,
                text=True,
                capture_output=True,
                check=False,
                env=environment,
            )
        except FileNotFoundError as error:
            raise ScriptError("psql is not installed or not on PATH") from error
        if completed.returncode != 0:
            message = (completed.stderr or completed.stdout).strip().splitlines()
            detail = message[-1] if message else "no output"
            raise ScriptError(f"psql failed: {detail[:500]}")
        return completed.stdout

    def open_reviews(self, reasons: Sequence[str]) -> list[ReviewRecord]:
        codes = ", ".join(_quote_sql(reason) for reason in reasons)
        sql = (
            "SELECT COALESCE(json_agg(row), '[]'::json) FROM (\n"
            "  SELECT json_build_object(\n"
            "    'public_id', public_id::text,\n"
            "    'source_path', source_path,\n"
            "    'reason_code', reason_code\n"
            "  ) AS row\n"
            "  FROM ingestion_review\n"
            "  WHERE state = 'open' AND reason_code IN (" + codes + ")\n"
            "  ORDER BY id\n"
            ") rows;\n"
        )
        parsed = json.loads(self._execute(sql) or "[]")
        rows: list[ReviewRecord] = []
        for entry in parsed:
            rows.append(
                ReviewRecord(
                    public_id=str(entry["public_id"]),
                    source_path=entry["source_path"],
                    reason_code=entry["reason_code"],
                )
            )
        return rows

    def close_batch(
        self,
        public_ids: Sequence[str],
        *,
        note: str,
        actor: str,
        detail: str,
    ) -> list[str]:
        if not public_ids:
            return []
        # One statement: the UPDATE's closing rows feed the audit INSERT, so the
        # database commits the pair or nothing. `state = 'open'` makes a
        # concurrent close a no-op instead of an overwrite.
        sql = (
            "WITH closed AS (\n"
            "  UPDATE ingestion_review\n"
            "     SET state = 'rejected', resolved_at = now(), resolution_note = "
            + _quote_sql(note)
            + "\n"
            "   WHERE public_id IN (" + _uuid_literals(public_ids) + ")\n"
            "     AND state = 'open'\n"
            "  RETURNING public_id\n"
            ")\n"
            "INSERT INTO operations_audit (actor, action, target, detail)\n"
            "SELECT " + _quote_sql(actor) + ", 'review.delete',\n"
            "       'ingestion_review:' || public_id::text, " + _quote_sql(detail) + "\n"
            "  FROM closed\n"
            "RETURNING target;\n"
        )
        closed: list[str] = []
        for line in self._execute(sql).splitlines():
            target = line.strip()
            if not target:
                continue
            if not target.startswith("ingestion_review:"):
                raise ScriptError(f"unexpected audit target: {target!r}")
            closed.append(target.removeprefix("ingestion_review:"))
        return closed


def _relative_parts(raw: str) -> PurePosixPath | None:
    """Normalize a DB path to a relative posix path, or `None` if unsafe."""
    if "\x00" in raw:
        return None
    text = raw.strip()
    if not text:
        return None
    path = PurePosixPath(text)
    if any(part == ".." for part in path.parts):
        return None
    return path


def resolve_source_path(raw: str | None, inbound_root: Path) -> tuple[Path | None, str]:
    """Map a stored review path to a filesystem path and classify it.

    Returns `(path, classification)` where classification is one of
    `CLOSE`, `PRESENT`, `QUARANTINE`, `NO_PATH` or `UNSAFE`.
    """
    if raw is None or not raw.strip():
        return None, NO_PATH
    relative = _relative_parts(raw)
    if relative is None:
        return None, UNSAFE
    text = raw.strip()
    if text == API_INBOUND_PREFIX.rstrip("/") or text.startswith(API_INBOUND_PREFIX):
        mapped = PurePosixPath(text[len(API_INBOUND_PREFIX) :])
        resolved = inbound_root.joinpath(*mapped.parts)
    elif text.startswith("/"):
        resolved = Path(text)
    else:
        resolved = inbound_root.joinpath(*relative.parts)
    try:
        inside = resolved.relative_to(inbound_root)
    except ValueError:
        inside = resolved
    if any(part.startswith(QUARANTINE_MARKER) for part in inside.parts):
        return resolved, QUARANTINE
    if resolved.exists():
        return resolved, PRESENT
    return resolved, CLOSE


def resolution_note(purge_date: str) -> str:
    """The dated note stored on every closed case."""
    return (
        f"Stale-source purge ({purge_date}): the source directory no longer exists "
        "under the configured inbound root, so the case can never be ingested; "
        "closed as rejected by scripts/ops/close_stale_source_reviews.py."
    )


def audit_detail(purge_date: str) -> str:
    """Audit detail mirroring `close_deleted_audited`."""
    return f"state=rejected reason=queue-delete source=stale-missing purge={purge_date}"


def _chunks(values: Sequence[str], size: int) -> list[list[str]]:
    return [list(values[index : index + size]) for index in range(0, len(values), size)]


def run(options: Options, database: ReviewDatabase, out: IO[str] = sys.stdout) -> int:
    """Classify open cases, then dry-run or close the stale batches."""
    note = resolution_note(options.purge_date)
    detail = audit_detail(options.purge_date)
    summary = Summary()

    rows = database.open_reviews(options.reasons)
    summary.candidates = len(rows)
    stale: list[str] = []
    for review in rows:
        _path, classification = resolve_source_path(review.source_path, options.inbound_root)
        if classification == CLOSE:
            summary.missing += 1
            stale.append(review.public_id)
        elif classification == PRESENT:
            summary.present += 1
        elif classification == QUARANTINE:
            summary.quarantine += 1
        elif classification == NO_PATH:
            summary.no_path += 1
        else:
            summary.unsafe += 1

    print(f"inbound root: {options.inbound_root}", file=out)
    print(f"reasons: {', '.join(options.reasons)}", file=out)
    print(f"mode: {'APPLY' if options.apply else 'DRY-RUN'}", file=out)
    print(f"open candidates: {summary.candidates}", file=out)
    print(f"missing source (closable): {summary.missing}", file=out)
    print(f"present (skipped): {summary.present}", file=out)
    print(f"quarantine (skipped): {summary.quarantine}", file=out)
    print(f"no source path (skipped): {summary.no_path}", file=out)
    print(f"unsafe source path (skipped): {summary.unsafe}", file=out)

    batches = _chunks(stale, options.batch_size)
    if not options.apply:
        for index, batch in enumerate(batches, start=1):
            print(f"batch {index}: would close {len(batch)}", file=out)
            summary.batches += 1
        print("dry-run: no rows written; pass --apply to close the stale set", file=out)
    else:
        for index, batch in enumerate(batches, start=1):
            summary.batches += 1
            try:
                closed = database.close_batch(batch, note=note, actor=options.actor, detail=detail)
            except ScriptError as error:
                summary.errors += 1
                print(f"batch {index}: error: {error}", file=out)
                continue
            summary.closed += len(closed)
            summary.already_closed += len(batch) - len(closed)
            print(f"batch {index}: closed {len(closed)} of {len(batch)}", file=out)

    print(summary.render(), file=out)
    return 1 if summary.errors else 0


def build_options(argv: Sequence[str] | None, today: date | None = None) -> Options:
    """Parse and validate command-line options."""
    parser = argparse.ArgumentParser(
        prog="close_stale_source_reviews.py",
        description="Close open ingestion reviews whose source directory no longer exists.",
    )
    parser.add_argument(
        "--inbound-root",
        default=DEFAULT_INBOUND_ROOT,
        help=f"inbound drop root (default {DEFAULT_INBOUND_ROOT}; prod host uses /incoming)",
    )
    parser.add_argument(
        "--reason",
        action="append",
        dest="reasons",
        default=None,
        help=f"exact reason code; repeat or comma-separate (default {DEFAULT_REASON})",
    )
    parser.add_argument(
        "--apply",
        action="store_true",
        help="write the closure rows; without it the run is a dry-run",
    )
    parser.add_argument(
        "--batch-size",
        type=int,
        default=DEFAULT_BATCH_SIZE,
        help=f"reviews per transactional batch (default {DEFAULT_BATCH_SIZE}, max {MAX_BATCH_SIZE})",
    )
    parser.add_argument(
        "--actor",
        default=os.environ.get("MELODEE_OPS_ACTOR", DEFAULT_ACTOR),
        help="operations_audit actor recorded for every closed case",
    )
    parser.add_argument(
        "--purge-date",
        default=(today or date.today()).isoformat(),
        help="ISO date named in resolution_note and the audit detail",
    )
    parser.add_argument(
        "--database-url-env",
        default=DEFAULT_DATABASE_URL_ENV,
        help=f"environment variable holding the database URL (default {DEFAULT_DATABASE_URL_ENV})",
    )
    parser.add_argument("--psql", default="psql", help="psql executable (default: psql)")
    arguments = parser.parse_args(argv)

    reasons: list[str] = []
    for value in arguments.reasons or [DEFAULT_REASON]:
        reasons.extend(part.strip() for part in value.split(",") if part.strip())
    reasons = list(dict.fromkeys(reasons))
    if not reasons:
        raise ScriptError("at least one --reason is required")
    if len(reasons) > MAX_REASON_CODES:
        raise ScriptError(f"at most {MAX_REASON_CODES} reason codes are accepted")
    for reason in reasons:
        if len(reason) > MAX_REASON_CHARS:
            raise ScriptError(f"reason code longer than {MAX_REASON_CHARS} characters: {reason!r}")

    if not 1 <= arguments.batch_size <= MAX_BATCH_SIZE:
        raise ScriptError(f"--batch-size must be between 1 and {MAX_BATCH_SIZE}")
    if not arguments.actor or not arguments.actor.strip() or len(arguments.actor) > 200:
        raise ScriptError("--actor must be 1-200 non-blank characters")
    try:
        datetime.strptime(arguments.purge_date, "%Y-%m-%d")
    except ValueError as error:
        raise ScriptError(f"--purge-date must be an ISO date: {arguments.purge_date!r}") from error

    inbound_root = Path(arguments.inbound_root).expanduser()
    if not inbound_root.is_dir():
        raise ScriptError(f"inbound root is not an existing directory: {inbound_root}")
    return Options(
        inbound_root=inbound_root,
        reasons=tuple(reasons),
        actor=arguments.actor.strip(),
        apply=arguments.apply,
        batch_size=arguments.batch_size,
        purge_date=arguments.purge_date,
        database_url_env=arguments.database_url_env,
        psql=arguments.psql,
    )


def main(argv: Sequence[str] | None = None, *, out: IO[str] = sys.stdout) -> int:
    """Command-line entry point."""
    try:
        options = build_options(argv)
        database_url = os.environ.get(options.database_url_env, "").strip()
        if not database_url:
            raise ScriptError(
                f"{options.database_url_env} is not set; export the database URL first"
            )
        database = PsqlDatabase(database_url, psql=options.psql)
        return run(options, database, out)
    except ScriptError as error:
        print(f"error: {error}", file=sys.stderr)
        return 2


if __name__ == "__main__":
    raise SystemExit(main())
