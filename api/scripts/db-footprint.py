#!/usr/bin/env python3
"""Measure the S0-02 schema footprint and representative query plans.

Runs only against an explicitly disposable database: the target name must start
with ``melodee_test`` or the script refuses to touch it. It creates a small
synthetic fixture (no real media, no private data), then prints:

* table/index/TOAST sizes per relation and in total,
* ``EXPLAIN (ANALYZE, BUFFERS)`` for the representative read paths,
* the PostgreSQL version and the fixture cardinalities.

Usage (through the harness, which also starts and stops the server):

    scripts/dev-db.sh evidence
    scripts/dev-db.sh evidence --seed-scale 50000

This is measurement evidence, not a performance guarantee. The fixture is
homogeneous synthetic data, not a representative 40,000/600,000-Track corpus.
"""

from __future__ import annotations

import argparse
import os
import shutil
import subprocess
import sys
from pathlib import Path
from typing import NoReturn

REPO_ROOT = Path(__file__).resolve().parent.parent


def fail(message: str) -> NoReturn:
    print(f"db-footprint: {message}", file=sys.stderr)
    raise SystemExit(2)


def psql(url: str, args: list[str], stdin: str | None = None) -> str:
    command = ["psql", url, "-v", "ON_ERROR_STOP=1", "--no-psqlrc", *args]
    result = subprocess.run(
        command,
        input=stdin,
        text=True,
        capture_output=True,
        check=False,
    )
    if result.returncode != 0:
        print(result.stdout, file=sys.stderr)
        print(result.stderr, file=sys.stderr)
        fail(f"psql failed: {' '.join(command[:3])}")
    return result.stdout


def strip_prefix(line: str, prefix: str) -> str:
    return line[len(prefix):] if line.startswith(prefix) else line


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--seed-scale", type=int, default=20_000,
                        help="synthetic Artists/Tracks to insert (default 20000)")
    args = parser.parse_args()

    url = os.environ.get("MELODEE_TEST_DATABASE_URL")
    if not url:
        fail("MELODEE_TEST_DATABASE_URL is not set; run `scripts/dev-db.sh evidence`")
    database = url.split("?", 1)[0].rsplit("/", 1)[-1]
    if not database.startswith("melodee_test"):
        fail(f"refusing to measure {database!r}; the disposable fence requires `melodee_test`")

    for tool in ("psql",):
        if shutil.which(tool) is None:
            fail(f"{tool} is not installed")

    scale = args.seed_scale
    print("# S0-02 database footprint and query plans\n")
    print("Disposable fixture, synthetic rows only. No real media or private data.\n")

    version = psql(url, ["-At", "-c", "SELECT version()"]).strip()
    print(f"- server: {version}")
    print(f"- artists/tracks seeded: {scale}")
    print(f"- database: {database}\n")

    migrations = sorted((REPO_ROOT / "migrations").glob("*.sql"))
    for path in migrations:
        psql(url, ["-q", "-f", str(path)])
    print(
        "- migrations applied: "
        + ", ".join(path.stem for path in migrations)
        + "\n"
    )

    seed = f"""
INSERT INTO artist (public_id, kind, display_name, name_key)
SELECT gen_random_uuid(), 'person', 'Artist ' || g, 'artist ' || g
FROM generate_series(1, {scale}) AS g;

INSERT INTO track (public_id, title, title_key)
SELECT gen_random_uuid(), 'Track ' || g, 'track ' || g
FROM generate_series(1, {scale}) AS g;

INSERT INTO release (public_id, title, title_key, release_kind, classification,
                     main_artist_id, original_year)
SELECT gen_random_uuid(), 'Release ' || g, 'release ' || g, 'real', 'studio',
       (SELECT id FROM artist WHERE name_key = 'artist ' || g), 1970 + (g % 50)
FROM generate_series(1, {scale // 4}) AS g;

INSERT INTO release_membership (public_id, release_id, track_id, disc_number, position)
SELECT gen_random_uuid(), 1 + ((g - 1) / 12), 1 + (g % {scale}), 1, 1 + ((g - 1) % 12)
FROM generate_series(1, {scale * 2}) AS g
ON CONFLICT DO NOTHING;

INSERT INTO artist_external_identifier (artist_id, namespace, value, status, evidence_ref)
SELECT id, 'musicbrainz', 'mb-' || id, 'accepted', 'fixture'
FROM artist WHERE id <= {scale // 2};

ANALYZE;
"""
    print("Seeding synthetic fixture...")
    psql(url, ["-q"], stdin=seed)

    print("\n## Row counts\n")
    counts = psql(url, ["-F", " | ", "-A", "-c", """
SELECT 'artist', count(*) FROM artist
UNION ALL SELECT 'track', count(*) FROM track
UNION ALL SELECT 'release', count(*) FROM release
UNION ALL SELECT 'release_membership', count(*) FROM release_membership
UNION ALL SELECT 'artist_external_identifier', count(*) FROM artist_external_identifier
ORDER BY 1;
"""])
    print("```text")
    print(counts.strip())
    print("```\n")

    print("## Relation footprint\n")
    print("Table and index bytes are reported separately; TOAST is reported")
    print("separately so a padded or oversized row is visible. WAL and backups are")
    print("not part of these numbers. Reporting capture tables are empty here, so")
    print("only their fixed overhead appears.\n")
    sizes = psql(url, ["-F", " | ", "-A", "-c", """
SELECT c.relname AS relation,
       pg_size_pretty(pg_table_size(c.oid)) AS table_size,
       pg_size_pretty(pg_indexes_size(c.oid)) AS index_size,
       pg_size_pretty(COALESCE(pg_total_relation_size(c.reltoastrelid), 0)) AS toast_size,
       pg_size_pretty(pg_total_relation_size(c.oid)) AS total_size
FROM pg_class c
JOIN pg_namespace n ON n.oid = c.relnamespace
WHERE n.nspname = 'public' AND c.relkind = 'r'
ORDER BY pg_total_relation_size(c.oid) DESC;
"""])
    print("```text")
    print(sizes.strip())
    print("```\n")

    plans = [
        ("Artist candidate lookup by normalized name",
         "SELECT id FROM artist WHERE name_key = 'artist 4242' AND retired_at IS NULL"),
        ("Track candidate lookup by normalized title",
         "SELECT id FROM track WHERE title_key = 'track 4242' AND retired_at IS NULL"),
        ("Accepted external identity lookup",
         "SELECT artist_id FROM artist_external_identifier "
         "WHERE namespace = 'musicbrainz' AND value = 'mb-42' AND status = 'accepted'"),
        ("Ordered Release membership read",
         "SELECT track_id FROM release_membership "
         "WHERE release_id = 42 AND disc_number = 1 ORDER BY position"),
        ("Memberships of one Track (shared Track across Releases)",
         "SELECT release_id FROM release_membership WHERE track_id = 999"),
    ]
    print("## Representative query plans\n")
    for title, query in plans:
        print(f"### {title}\n")
        print("```sql")
        print(query + ";")
        print("```\n")
        output = psql(url, ["-c", f"EXPLAIN (ANALYZE, BUFFERS) {query}"])
        print("```text")
        print(output.strip())
        print("```\n")

    database_bytes = int(
        psql(url, ["-At", "-c", "SELECT pg_database_size(current_database())"]).strip()
    )
    print("## Database size\n")
    print(f"- total database bytes: {database_bytes}")
    print(f"- bytes per seeded Track: {database_bytes // max(scale, 1)}\n")

    return 0


if __name__ == "__main__":
    raise SystemExit(main())
