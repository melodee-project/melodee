#!/usr/bin/env python3
"""One-time ADR-0053 backfill of source observations for legacy drop trees.

Emits SQL (stdout) that upserts `source_observation` rows for every release
directory currently on disk, linking the resolved release by normalized
title/artist/year (title+year unique fallback). It never mutates catalog rows
and never fabricates operations: unmatched directories are skipped. Apply the
output as the database owner (the migration owner role), e.g.:

    python3 scripts/backfill_source_observations.py /incoming/complete \
        | psql "$MELODEE_OWNER_URL" -v ON_ERROR_STOP=1

The live API upserts the same rows itself on every future run; this tool only
bootstraps history so the completeness report sees the migration backlog.
"""

from __future__ import annotations

import os
import re
import sys

AUDIO = (
    ".aac",
    ".aif",
    ".aifc",
    ".aiff",
    ".alac",
    ".ape",
    ".dff",
    ".dsf",
    ".flac",
    ".m4a",
    ".m4b",
    ".mka",
    ".mp3",
    ".oga",
    ".ogg",
    ".opus",
    ".wav",
    ".wma",
    ".wv",
)


def count_audio(root: str) -> int:
    total = 0
    for _, _, files in os.walk(root):
        total += sum(1 for f in files if f.lower().endswith(AUDIO))
    return total


def quote(value: str) -> str:
    return "'" + value.replace("'", "''") + "'"


def main() -> int:
    if len(sys.argv) != 2:
        print(f"usage: {sys.argv[0]} <inbound-complete-root>", file=sys.stderr)
        return 2
    root = sys.argv[1]
    candidates = 0
    statements: list[str] = []
    for base in (root, os.path.join(root, ".consumed")):
        if not os.path.isdir(base):
            continue
        for dirpath, _, files in os.walk(base):
            if not any(f.lower().endswith(AUDIO) for f in files):
                continue
            relative = os.path.relpath(dirpath, root)
            source = "/media/inbound/" + relative
            count = count_audio(dirpath)
            parts = relative.split(os.sep)
            artist_dir = parts[-2] if len(parts) >= 3 else ""
            name = parts[-1]
            year = None
            title = name
            match = re.match(r"^\[(\d{4})\]\s*(.*)$", name)
            if match:
                year = int(match.group(1))
                title = match.group(2)
            artist = re.sub(r"\s*\[\d+\]$", "", artist_dir)
            if year is None:
                continue
            candidates += 1
            primary = (
                "SELECT r.id FROM release r JOIN artist a ON a.id = r.main_artist_id "
                f"WHERE lower(r.title) = lower({quote(title)}) "
                f"AND lower(a.display_name) = lower({quote(artist)}) "
                f"AND r.original_year = {year} AND r.retired_at IS NULL"
            )
            fallback = (
                "SELECT r.id FROM release r "
                f"WHERE lower(r.title) = lower({quote(title)}) "
                f"AND r.original_year = {year} AND r.retired_at IS NULL"
            )
            statements.append(
                "INSERT INTO source_observation "
                "(public_id, source_path, release_id, observed_track_count)\n"
                f"SELECT gen_random_uuid(), {quote(source)},\n"
                f"  CASE WHEN (SELECT count(*) FROM ({primary}) a) = 1 "
                f"THEN (SELECT min(x.id) FROM ({primary}) x)\n"
                f"       WHEN (SELECT count(*) FROM ({primary}) b) = 0 "
                f"AND (SELECT count(*) FROM ({fallback}) c) = 1 "
                f"THEN (SELECT min(y.id) FROM ({fallback}) y) END, {count}\n"
                f"WHERE (SELECT count(*) FROM ({primary}) d) = 1 "
                f"OR ((SELECT count(*) FROM ({primary}) e) = 0 "
                f"AND (SELECT count(*) FROM ({fallback}) f) = 1)\n"
                "ON CONFLICT (source_path) DO UPDATE SET "
                "observed_track_count = EXCLUDED.observed_track_count, "
                "observed_at = now();"
            )
    print("\n".join(statements))
    print(f"-- {candidates} candidate directories", file=sys.stderr)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
