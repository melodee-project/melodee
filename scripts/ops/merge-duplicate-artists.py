#!/usr/bin/env python3
"""Approval-bound, transactional, idempotent duplicate Artist merge executor.

Dry-run by default. To apply mutations:
  1. Pause ingestion / schedule a maintenance window (no `--allow-live-ingest` bypass).
  2. Pass `--apply`, `--actor <name>`, and `--approved-plan-sha256 <sha256>` matching
     the exact reviewed `duplicate-artists-plan.csv`.

Safety guarantees:
  - Dynamic `information_schema` discovery of every FK referencing `artist(id)` and
    every column on `artist` (aborts on any unknown FK or unhandled metadata column).
  - Independent re-execution of `artist_dedup_lib` entity-distinction and full-cluster
    cannot-merge guards against live DB state (editing CSV cannot bypass protection).
  - Full stale-plan revalidation (revisions, names, release/credit counts, locks,
    external IDs, alias conflicts).
  - Survivor-wins-untouched listener-state reconciliation (matching `correction.rs`)
    with conflicting loser values journaled into `operations_audit`.
  - Lossless artwork transfer (`primary` -> `primary` if winner has none, else demoted
    to `additional`; `additional` -> `additional`).
  - Advisory locks matching `ARTIST_RESOLUTION_LOCK_CLASS` (1000001) in sorted order.
  - Single PostgreSQL transaction: any failure rolls back completely.
  - Idempotent: already-retired losers with an existing redirect to the same winner
    are skipped cleanly.
"""

from __future__ import annotations

import argparse
import csv
import json
import shlex
import subprocess
import sys
from collections import defaultdict
from dataclasses import dataclass
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from artist_dedup_lib import (  # noqa: E402
    ACTION_MERGE,
    ArtistRecord,
    DetectionContext,
    ExternalIdRecord,
    compute_plan_sha256,
    is_compound_billing,
    validate_merge_set_constraints,
)

# Exact set of FK (table_name, column_name) referencing `artist(id)` handled below.
# Dynamic schema discovery aborts immediately if any other FK exists.
KNOWN_ARTIST_FKS: frozenset[tuple[str, str]] = frozenset(
    {
        ("artist_alias", "artist_id"),
        ("artist_merge", "target_artist_id"),
        ("artist_dislike", "artist_id"),
        ("artist_external_identifier", "artist_id"),
        ("artist_favorite", "artist_id"),
        ("artist_field_lock", "artist_id"),
        ("artist_pin", "artist_id"),
        ("artist_rating", "artist_id"),
        ("artist_redirect", "from_artist_id"),
        ("artist_redirect", "to_artist_id"),
        ("artist_relationship", "source_artist_id"),
        ("artist_relationship", "target_artist_id"),
        ("curation_reference", "canonical_artist_id"),
        ("playlist", "concert_artist_id"),
        ("release", "main_artist_id"),
        ("release_credit", "artist_id"),
        ("track_artist_credit", "artist_id"),
        ("track_merge_dropped_credit", "artist_id"),
        ("user_state_import_item", "target_artist_id"),
        ("user_state_unresolved", "resolved_artist_id"),
    }
)

# Exact set of columns on `artist` accounted for by this executor.
KNOWN_ARTIST_COLUMNS: frozenset[str] = frozenset(
    {
        "id",
        "public_id",
        "kind",
        "display_name",
        "name_key",
        "sort_name",
        "system_key",
        "created_at",
        "updated_at",
        "retired_at",
        "revision",
    }
)

# Matches `api/src/store/catalog.rs::ARTIST_RESOLUTION_LOCK_CLASS`.
ARTIST_RESOLUTION_LOCK_CLASS = 1_000_001


@dataclass(frozen=True)
class PlannedMerge:
    cluster_id: str
    tier: str
    winner_id: int
    winner_public_id: str
    winner_name: str
    proposed_display_name: str
    rename_required: bool
    winner_revision: int
    winner_releases: int
    winner_credits: int
    loser_id: int
    loser_public_id: str
    loser_name: str
    loser_revision: int
    loser_releases: int
    loser_credits: int
    add_alias: bool
    signals: str


def parse_plan_csv(plan_path: Path) -> list[PlannedMerge]:
    """Read only rows with action == MERGE from the reviewed plan CSV."""
    merges: list[PlannedMerge] = []
    with plan_path.open("r", newline="", encoding="utf-8") as fh:
        reader = csv.DictReader(fh)
        for row in reader:
            action = (row.get("action") or "").strip().upper()
            if action != ACTION_MERGE:
                continue
            merges.append(
                PlannedMerge(
                    cluster_id=(row.get("cluster_id") or "").strip(),
                    tier=(row.get("tier") or "").strip(),
                    winner_id=int(row["winner_id"]),
                    winner_public_id=(row.get("winner_public_id") or "").strip(),
                    winner_name=row["winner_name"],
                    proposed_display_name=(row.get("proposed_display_name") or row["winner_name"]).strip(),
                    rename_required=(row.get("rename_required") or "").strip().lower() == "true",
                    winner_revision=int(row["winner_revision"]),
                    winner_releases=int(row["winner_releases"]),
                    winner_credits=int(row["winner_credits"]),
                    loser_id=int(row["loser_id"]),
                    loser_public_id=(row.get("loser_public_id") or "").strip(),
                    loser_name=row["loser_name"],
                    loser_revision=int(row["loser_revision"]),
                    loser_releases=int(row["loser_releases"]),
                    loser_credits=int(row["loser_credits"]),
                    add_alias=(row.get("add_alias") or "").strip().lower() == "true",
                    signals=(row.get("signals") or "").strip(),
                )
            )
    return merges


def run_psql(psql_cmd: list[str], sql: str) -> str:
    """Run SQL via psql with ON_ERROR_STOP and return stdout."""
    proc = subprocess.run(psql_cmd, input=sql, text=True, capture_output=True, check=False)
    if proc.returncode != 0:
        raise RuntimeError(f"psql failed (exit {proc.returncode}): {proc.stderr.strip()}")
    return proc.stdout


def parse_single_json(stdout: str) -> dict:
    for line in stdout.splitlines():
        s = line.strip()
        if s.startswith("{") and s.endswith("}"):
            return json.loads(s)
    raise RuntimeError(f"Expected JSON output from psql, got: {stdout[:400]}")


def sql_quote(value: str) -> str:
    return "'" + value.replace("'", "''") + "'"


def build_preflight_sql(artist_ids: list[int]) -> str:
    ids_csv = ",".join(str(i) for i in sorted(set(artist_ids)))
    return f"""
BEGIN TRANSACTION ISOLATION LEVEL REPEATABLE READ READ ONLY;
SET LOCAL statement_timeout = '30000';

WITH
  fks AS (
    SELECT coalesce(json_agg(json_build_object(
      'table_name', tc.table_name,
      'column_name', kcu.column_name
    ) ORDER BY tc.table_name, kcu.column_name), '[]'::json) AS data
    FROM information_schema.table_constraints tc
    JOIN information_schema.key_column_usage kcu
      ON tc.constraint_name = kcu.constraint_name AND tc.table_schema = kcu.table_schema
    JOIN information_schema.constraint_column_usage ccu
      ON ccu.constraint_name = tc.constraint_name AND ccu.table_schema = tc.table_schema
    WHERE tc.constraint_type = 'FOREIGN KEY'
      AND tc.table_schema = current_schema()
      AND ccu.table_name = 'artist'
  ),
  cols AS (
    SELECT coalesce(json_agg(column_name ORDER BY ordinal_position), '[]'::json) AS data
    FROM information_schema.columns
    WHERE table_schema = current_schema() AND table_name = 'artist'
  ),
  running_jobs AS (
    SELECT count(*)::bigint AS cnt
    FROM job
    WHERE state = 'running'
      AND kind IN ('ingest', 'normalize', 'reconcile', 'publish', 'import_state')
  ),
  running_attempts AS (
    SELECT count(*)::bigint AS cnt
    FROM job_attempt ja
    JOIN job j ON j.id = ja.job_id
    WHERE ja.finished_at IS NULL
      AND j.kind IN ('ingest', 'normalize', 'reconcile', 'publish', 'import_state')
  ),
  target_artists AS (
    SELECT coalesce(json_agg(json_build_object(
      'id', a.id,
      'public_id', a.public_id::text,
      'display_name', a.display_name,
      'name_key', a.name_key,
      'kind', a.kind,
      'sort_name', a.sort_name,
      'system_key', a.system_key,
      'revision', a.revision,
      'retired_at', a.retired_at,
      'release_count', (SELECT count(*)::bigint FROM release r WHERE r.main_artist_id = a.id AND r.retired_at IS NULL),
      'track_credit_count', (SELECT count(*)::bigint FROM track_artist_credit tac JOIN track t ON t.id = tac.track_id WHERE tac.artist_id = a.id AND t.retired_at IS NULL),
      'release_credit_count', (SELECT count(*)::bigint FROM release_credit rc JOIN release r ON r.id = rc.release_id WHERE rc.artist_id = a.id AND r.retired_at IS NULL),
      'redirect_to', (SELECT to_artist_id FROM artist_redirect ar WHERE ar.from_artist_id = a.id)
    ) ORDER BY a.id), '[]'::json) AS data
    FROM artist a
    WHERE a.id IN ({ids_csv})
  ),
  ext_ids AS (
    SELECT coalesce(json_agg(json_build_object(
      'artist_id', artist_id,
      'namespace', namespace,
      'value', value
    )), '[]'::json) AS data
    FROM artist_external_identifier
    WHERE status = 'accepted' AND artist_id IN ({ids_csv})
  ),
  active_locks AS (
    SELECT coalesce(json_agg(json_build_object(
      'artist_id', artist_id,
      'field', field,
      'locked_value', locked_value
    )), '[]'::json) AS data
    FROM artist_field_lock
    WHERE released_at IS NULL AND artist_id IN ({ids_csv})
  ),
  ingestion_aliases AS (
    SELECT coalesce(json_agg(json_build_object(
      'artist_id', al.artist_id,
      'name_key', al.name_key,
      'scope', al.scope
    )), '[]'::json) AS data
    FROM artist_alias al
    JOIN artist a ON a.id = al.artist_id AND a.retired_at IS NULL
    WHERE al.scope = 'ingestion'
      AND al.name_key IN (SELECT name_key FROM artist WHERE id IN ({ids_csv}))
  ),
  live_name_collisions AS (
    SELECT coalesce(json_agg(json_build_object(
      'id', a.id,
      'name_key', a.name_key
    )), '[]'::json) AS data
    FROM artist a
    WHERE a.retired_at IS NULL
      AND a.name_key IN (SELECT name_key FROM artist WHERE id IN ({ids_csv}))
  ),
  counts AS (
    SELECT json_build_object(
      'active_artists', (SELECT count(*)::bigint FROM artist WHERE retired_at IS NULL),
      'retired_artists', (SELECT count(*)::bigint FROM artist WHERE retired_at IS NOT NULL),
      'active_releases', (SELECT count(*)::bigint FROM release WHERE retired_at IS NULL),
      'artist_aliases', (SELECT count(*)::bigint FROM artist_alias),
      'artist_redirects', (SELECT count(*)::bigint FROM artist_redirect)
    ) AS data
  )
SELECT json_build_object(
  'database', current_database(),
  'fks', (SELECT data FROM fks),
  'columns', (SELECT data FROM cols),
  'running_jobs', (SELECT cnt FROM running_jobs),
  'running_attempts', (SELECT cnt FROM running_attempts),
  'artists', (SELECT data FROM target_artists),
  'external_ids', (SELECT data FROM ext_ids),
  'active_locks', (SELECT data FROM active_locks),
  'ingestion_aliases', (SELECT data FROM ingestion_aliases),
  'live_name_collisions', (SELECT data FROM live_name_collisions),
  'counts', (SELECT data FROM counts)
)::text;

COMMIT;
"""


def validate_preflight(
    merges: list[PlannedMerge],
    pre: dict,
    apply: bool,
) -> tuple[list[PlannedMerge], list[PlannedMerge], list[str]]:
    """Validate schema, concurrency, stale plans, alias/lock conflicts, and entity guards.

    Returns `(executable_merges, already_done_skips, errors)`.
    """
    errors: list[str] = []

    # 1. Dynamic schema discovery guard (FKs and artist columns).
    live_fks = {(r["table_name"], r["column_name"]) for r in pre["fks"]}
    unknown_fks = live_fks - KNOWN_ARTIST_FKS
    if unknown_fks:
        errors.append(
            f"Unhandled foreign key(s) referencing artist(id): {sorted(unknown_fks)}. "
            "Update KNOWN_ARTIST_FKS and merge SQL before proceeding."
        )
    live_cols = set(pre["columns"])
    unknown_cols = live_cols - KNOWN_ARTIST_COLUMNS
    if unknown_cols:
        errors.append(
            f"Unhandled column(s) on artist table: {sorted(unknown_cols)}. "
            "Update KNOWN_ARTIST_COLUMNS and metadata reconciliation before proceeding."
        )

    # 2. Maintenance window / active ingest guard (no bypass flag!).
    if apply and (int(pre["running_jobs"]) > 0 or int(pre["running_attempts"]) > 0):
        errors.append(
            f"Active catalog-mutating job(s) detected (running_jobs={pre['running_jobs']}, "
            f"running_attempts={pre['running_attempts']}). Pause ingestion before --apply."
        )

    live_by_id: dict[int, dict] = {int(a["id"]): a for a in pre["artists"]}
    locks_by_artist: dict[int, dict[str, str]] = defaultdict(dict)
    for lk in pre["active_locks"]:
        locks_by_artist[int(lk["artist_id"])][str(lk["field"])] = str(lk["locked_value"])

    alias_owners: dict[str, set[int]] = defaultdict(set)
    for al in pre["ingestion_aliases"]:
        alias_owners[str(al["name_key"])].add(int(al["artist_id"]))

    live_name_owners: dict[str, set[int]] = defaultdict(set)
    for row in pre["live_name_collisions"]:
        live_name_owners[str(row["name_key"])].add(int(row["id"]))

    executable: list[PlannedMerge] = []
    already_done: list[PlannedMerge] = []

    for m in merges:
        w = live_by_id.get(m.winner_id)
        l_row = live_by_id.get(m.loser_id)
        if w is None:
            errors.append(f"Winner artist {m.winner_id} ({m.winner_name}) not found in database.")
            continue
        if l_row is None:
            errors.append(f"Loser artist {m.loser_id} ({m.loser_name}) not found in database.")
            continue

        # Idempotent skip: loser already retired and redirected to this exact winner.
        if l_row["retired_at"] is not None and l_row["redirect_to"] == m.winner_id:
            if w["retired_at"] is not None:
                errors.append(
                    f"Winner {m.winner_id} is retired even though loser {m.loser_id} redirects to it."
                )
            else:
                already_done.append(m)
            continue

        if l_row["retired_at"] is not None:
            errors.append(
                f"Loser {m.loser_id} ({m.loser_name}) is already retired with redirect_to={l_row['redirect_to']}."
            )
            continue
        if w["retired_at"] is not None:
            errors.append(f"Winner {m.winner_id} ({m.winner_name}) is retired.")
            continue

        # Full stale-plan revalidation (revisions, names, release & credit counts).
        if int(w["revision"]) != m.winner_revision or int(l_row["revision"]) != m.loser_revision:
            errors.append(
                f"Stale plan for {m.loser_id}->{m.winner_id}: revision changed "
                f"(plan w={m.winner_revision}/l={m.loser_revision}, "
                f"live w={w['revision']}/l={l_row['revision']}). Re-run detector."
            )
            continue
        if w["display_name"] != m.winner_name or l_row["display_name"] != m.loser_name:
            errors.append(
                f"Stale plan for {m.loser_id}->{m.winner_id}: display_name changed."
            )
            continue
        live_w_credits = int(w["track_credit_count"]) + int(w["release_credit_count"])
        live_l_credits = int(l_row["track_credit_count"]) + int(l_row["release_credit_count"])
        if (
            int(w["release_count"]) != m.winner_releases
            or int(l_row["release_count"]) != m.loser_releases
            or live_w_credits != m.winner_credits
            or live_l_credits != m.loser_credits
        ):
            errors.append(
                f"Stale plan for {m.loser_id}->{m.winner_id}: catalog references changed "
                f"(releases plan {m.winner_releases}/{m.loser_releases} vs live "
                f"{w['release_count']}/{l_row['release_count']}; credits plan "
                f"{m.winner_credits}/{m.loser_credits} vs live {live_w_credits}/{live_l_credits})."
            )
            continue

        # Active field-lock conflict check (never silently drop a conflicting lock).
        w_locks = locks_by_artist.get(m.winner_id, {})
        l_locks = locks_by_artist.get(m.loser_id, {})
        for field_name, l_val in l_locks.items():
            if field_name in w_locks and w_locks[field_name] != l_val:
                errors.append(
                    f"Conflicting active artist_field_lock on '{field_name}' for "
                    f"{m.loser_id}->{m.winner_id}: loser='{l_val}' vs winner='{w_locks[field_name]}'."
                )

        # Ingestion alias conflict validation (never silently ignore conflicts).
        if m.add_alias:
            if is_compound_billing(l_row["display_name"]):
                errors.append(
                    f"Refusing ingestion alias for compound billing '{l_row['display_name']}' ({m.loser_id})."
                )
            l_key = str(l_row["name_key"])
            conflicting_alias_owners = alias_owners.get(l_key, set()) - {m.winner_id, m.loser_id}
            if conflicting_alias_owners:
                errors.append(
                    f"Ingestion alias conflict for '{l_key}': already owned by active artist(s) "
                    f"{sorted(conflicting_alias_owners)}."
                )
            conflicting_live = live_name_owners.get(l_key, set()) - {m.winner_id, m.loser_id}
            if conflicting_live:
                errors.append(
                    f"Ingestion alias conflict for '{l_key}': matches live artist(s) "
                    f"{sorted(conflicting_live)}."
                )

        executable.append(m)

    # 3. Independent full-cluster entity-distinction & cannot-merge validation
    #    using the exact same `artist_dedup_lib` logic (CSV edits cannot bypass!).
    active_artists: dict[int, ArtistRecord] = {}
    for aid, row in live_by_id.items():
        if row["retired_at"] is not None:
            continue
        active_artists[aid] = ArtistRecord(
            id=aid,
            public_id=str(row["public_id"]),
            display_name=str(row["display_name"]),
            name_key=str(row["name_key"]),
            kind=str(row["kind"]),
            sort_name=row["sort_name"],
            system_key=row["system_key"],
            revision=int(row["revision"]),
            release_count=int(row["release_count"]),
            track_credit_count=int(row["track_credit_count"]),
            release_credit_count=int(row["release_credit_count"]),
        )
    ext_by_artist: dict[int, list[ExternalIdRecord]] = defaultdict(list)
    for e in pre["external_ids"]:
        ext_by_artist[int(e["artist_id"])].append(
            ExternalIdRecord(
                artist_id=int(e["artist_id"]),
                namespace=str(e["namespace"]),
                value=str(e["value"]),
            )
        )
    ctx = DetectionContext(artists=active_artists, external_ids_by_artist=ext_by_artist)
    errors.extend(
        validate_merge_set_constraints([(m.loser_id, m.winner_id) for m in executable], ctx)
    )

    return executable, already_done, errors


def build_apply_sql(
    merges: list[PlannedMerge],
    live_by_id: dict[int, dict],
    actor: str,
    plan_sha256: str,
) -> str:
    """Generate one atomic PostgreSQL transaction applying all validated merges."""
    # Acquire advisory locks in deterministic sorted name_key order to prevent deadlocks
    # with concurrent resolution calls (ARTIST_RESOLUTION_LOCK_CLASS = 1000001).
    lock_keys = sorted(
        {str(live_by_id[m.winner_id]["name_key"]) for m in merges}
        | {str(live_by_id[m.loser_id]["name_key"]) for m in merges}
    )

    stmts: list[str] = [
        "BEGIN;",
        "SET LOCAL statement_timeout = '120000';",
        "CREATE TEMP TABLE _merge_report (loser_id bigint, winner_id bigint, detail jsonb) ON COMMIT DROP;",
    ]
    for k in lock_keys:
        stmts.append(f"SELECT pg_advisory_xact_lock({ARTIST_RESOLUTION_LOCK_CLASS}, hashtext({sql_quote(k)}));")

    for m in merges:
        w = live_by_id[m.winner_id]
        l_row = live_by_id[m.loser_id]
        reason = f"Phase 1 duplicate artist merge ({m.tier}, plan={plan_sha256[:12]})"
        w_id = m.winner_id
        l_id = m.loser_id
        w_pub = sql_quote(str(w["public_id"]))
        l_pub = sql_quote(str(l_row["public_id"]))
        add_alias_sql = "TRUE" if m.add_alias else "FALSE"

        prop_name_key = " ".join(m.proposed_display_name.strip().lower().split())
        if m.rename_required and m.proposed_display_name and m.proposed_display_name != m.winner_name:
            rename_sql = (
                f"INSERT INTO artist_alias (artist_id, name, name_key, scope)\n"
                f"    SELECT {w_id}, w.display_name, w.name_key, 'ingestion'\n"
                f"      FROM artist w\n"
                f"     WHERE w.id = {w_id} AND w.display_name <> {sql_quote(m.proposed_display_name)}\n"
                f"    ON CONFLICT (artist_id, name_key, scope) DO NOTHING;\n"
                f"    UPDATE artist\n"
                f"       SET display_name = {sql_quote(m.proposed_display_name)},\n"
                f"           name_key = {sql_quote(prop_name_key)},\n"
                f"           updated_at = now(),\n"
                f"           revision = revision + 1\n"
                f"     WHERE id = {w_id} AND display_name <> {sql_quote(m.proposed_display_name)};"
            )
        else:
            rename_sql = f"UPDATE artist SET updated_at = now(), revision = revision + 1 WHERE id = {w_id};"

        stmts.append(
            f"""
DO $merge_{l_id}$
DECLARE
    v_rel_moved       bigint := 0;
    v_tac_moved       bigint := 0;
    v_tac_deduped     bigint := 0;
    v_rc_moved        bigint := 0;
    v_rc_deduped      bigint := 0;
    v_fav_moved       bigint := 0;
    v_fav_conflicts   jsonb  := '[]'::jsonb;
    v_rat_moved       bigint := 0;
    v_rat_conflicts   jsonb  := '[]'::jsonb;
    v_dis_moved       bigint := 0;
    v_dis_conflicts   jsonb  := '[]'::jsonb;
    v_pin_moved       bigint := 0;
    v_pin_conflicts   jsonb  := '[]'::jsonb;
    v_art_moved       bigint := 0;
    v_alias_added     boolean := FALSE;
    v_has_primary_art boolean := FALSE;
    v_detail          text;
    v_rec             record;
    v_next_pos        smallint;
BEGIN
    -- 1. Preserve sort_name if winner lacks one.
    UPDATE artist w
       SET sort_name = l.sort_name, updated_at = now()
      FROM artist l
     WHERE w.id = {w_id} AND l.id = {l_id}
       AND w.sort_name IS NULL AND l.sort_name IS NOT NULL;

    -- 2. Re-home releases.
    UPDATE release SET main_artist_id = {w_id}, updated_at = now() WHERE main_artist_id = {l_id};
    GET DIAGNOSTICS v_rel_moved = ROW_COUNT;

    -- 3. Re-home track_artist_credit (preserve billing_text on conflict; handle position slots).
    UPDATE track_artist_credit w
       SET billing_text = COALESCE(w.billing_text, l.billing_text)
      FROM track_artist_credit l
     WHERE w.artist_id = {w_id} AND l.artist_id = {l_id}
       AND w.track_id = l.track_id AND w.role = l.role;
    DELETE FROM track_artist_credit l
     WHERE l.artist_id = {l_id}
       AND EXISTS (
         SELECT 1 FROM track_artist_credit w
          WHERE w.artist_id = {w_id} AND w.track_id = l.track_id AND w.role = l.role
       );
    GET DIAGNOSTICS v_tac_deduped = ROW_COUNT;
    FOR v_rec IN SELECT id, track_id, role, position FROM track_artist_credit WHERE artist_id = {l_id} ORDER BY id LOOP
        IF EXISTS (
            SELECT 1 FROM track_artist_credit
             WHERE track_id = v_rec.track_id AND role = v_rec.role AND position = v_rec.position AND id <> v_rec.id
        ) THEN
            SELECT COALESCE(max(position), 0) + 1 INTO v_next_pos
              FROM track_artist_credit WHERE track_id = v_rec.track_id AND role = v_rec.role;
            UPDATE track_artist_credit SET artist_id = {w_id}, position = v_next_pos WHERE id = v_rec.id;
        ELSE
            UPDATE track_artist_credit SET artist_id = {w_id} WHERE id = v_rec.id;
        END IF;
        v_tac_moved := v_tac_moved + 1;
    END LOOP;

    -- 4. Re-home release_credit.
    DELETE FROM release_credit l
     WHERE l.artist_id = {l_id}
       AND EXISTS (
         SELECT 1 FROM release_credit w
          WHERE w.artist_id = {w_id} AND w.release_id = l.release_id AND w.role = l.role
       );
    GET DIAGNOSTICS v_rc_deduped = ROW_COUNT;
    FOR v_rec IN SELECT id, release_id, role, position FROM release_credit WHERE artist_id = {l_id} ORDER BY id LOOP
        IF EXISTS (
            SELECT 1 FROM release_credit
             WHERE release_id = v_rec.release_id AND role = v_rec.role AND position = v_rec.position AND id <> v_rec.id
        ) THEN
            SELECT COALESCE(max(position), 0) + 1 INTO v_next_pos
              FROM release_credit WHERE release_id = v_rec.release_id AND role = v_rec.role;
            UPDATE release_credit SET artist_id = {w_id}, position = v_next_pos WHERE id = v_rec.id;
        ELSE
            UPDATE release_credit SET artist_id = {w_id} WHERE id = v_rec.id;
        END IF;
        v_rc_moved := v_rc_moved + 1;
    END LOOP;

    -- 5. Listener state: survivor-wins-untouched (matching api/src/store/correction.rs),
    --    journaling every conflicting loser row in operations_audit.
    SELECT COALESCE(jsonb_agg(jsonb_build_object('account_id', l.account_id, 'favorited_at', l.favorited_at)), '[]'::jsonb)
      INTO v_fav_conflicts
      FROM artist_favorite l
     WHERE l.artist_id = {l_id}
       AND EXISTS (SELECT 1 FROM artist_favorite w WHERE w.account_id = l.account_id AND w.artist_id = {w_id});
    DELETE FROM artist_favorite l
     WHERE l.artist_id = {l_id}
       AND EXISTS (SELECT 1 FROM artist_favorite w WHERE w.account_id = l.account_id AND w.artist_id = {w_id});
    UPDATE artist_favorite SET artist_id = {w_id} WHERE artist_id = {l_id};
    GET DIAGNOSTICS v_fav_moved = ROW_COUNT;

    SELECT COALESCE(jsonb_agg(jsonb_build_object('account_id', l.account_id, 'rating', l.rating, 'rated_at', l.rated_at)), '[]'::jsonb)
      INTO v_rat_conflicts
      FROM artist_rating l
     WHERE l.artist_id = {l_id}
       AND EXISTS (SELECT 1 FROM artist_rating w WHERE w.account_id = l.account_id AND w.artist_id = {w_id});
    DELETE FROM artist_rating l
     WHERE l.artist_id = {l_id}
       AND EXISTS (SELECT 1 FROM artist_rating w WHERE w.account_id = l.account_id AND w.artist_id = {w_id});
    UPDATE artist_rating SET artist_id = {w_id} WHERE artist_id = {l_id};
    GET DIAGNOSTICS v_rat_moved = ROW_COUNT;

    SELECT COALESCE(jsonb_agg(jsonb_build_object('account_id', l.account_id, 'disliked_at', l.disliked_at)), '[]'::jsonb)
      INTO v_dis_conflicts
      FROM artist_dislike l
     WHERE l.artist_id = {l_id}
       AND EXISTS (SELECT 1 FROM artist_dislike w WHERE w.account_id = l.account_id AND w.artist_id = {w_id});
    DELETE FROM artist_dislike l
     WHERE l.artist_id = {l_id}
       AND EXISTS (SELECT 1 FROM artist_dislike w WHERE w.account_id = l.account_id AND w.artist_id = {w_id});
    UPDATE artist_dislike SET artist_id = {w_id} WHERE artist_id = {l_id};
    GET DIAGNOSTICS v_dis_moved = ROW_COUNT;

    SELECT COALESCE(jsonb_agg(jsonb_build_object('account_id', l.account_id, 'sort_order', l.sort_order, 'pinned_at', l.pinned_at)), '[]'::jsonb)
      INTO v_pin_conflicts
      FROM artist_pin l
     WHERE l.artist_id = {l_id}
       AND EXISTS (SELECT 1 FROM artist_pin w WHERE w.account_id = l.account_id AND w.artist_id = {w_id});
    DELETE FROM artist_pin l
     WHERE l.artist_id = {l_id}
       AND EXISTS (SELECT 1 FROM artist_pin w WHERE w.account_id = l.account_id AND w.artist_id = {w_id});
    UPDATE artist_pin SET artist_id = {w_id} WHERE artist_id = {l_id};
    GET DIAGNOSTICS v_pin_moved = ROW_COUNT;

    -- 6. Artwork (lossless: respect artwork_owner_revision_unique and artwork_current_owner_idx).
    SELECT EXISTS (
        SELECT 1 FROM artwork
         WHERE owner_kind = 'artist' AND owner_public_id = {w_pub}::uuid
           AND retired_at IS NULL
    ) INTO v_has_primary_art;
    FOR v_rec IN
        SELECT id, role, retired_at
          FROM artwork
         WHERE owner_kind = 'artist' AND owner_public_id = {l_pub}::uuid
         ORDER BY revision, id
    LOOP
        SELECT COALESCE(max(revision), 0) + 1 INTO v_next_pos
          FROM artwork
         WHERE owner_kind = 'artist' AND owner_public_id = {w_pub}::uuid;
        IF v_has_primary_art THEN
            UPDATE artwork
               SET owner_public_id = {w_pub}::uuid,
                   revision = v_next_pos,
                   role = 'additional',
                   retired_at = COALESCE(retired_at, now())
             WHERE id = v_rec.id;
        ELSE
            UPDATE artwork
               SET owner_public_id = {w_pub}::uuid,
                   revision = v_next_pos
             WHERE id = v_rec.id;
            IF v_rec.retired_at IS NULL THEN
                v_has_primary_art := TRUE;
            END IF;
        END IF;
        v_art_moved := v_art_moved + 1;
    END LOOP;

    -- 7. Field locks (non-conflicting active locks transferred; identical active locks deduped).
    DELETE FROM artist_field_lock l
     WHERE l.artist_id = {l_id} AND l.released_at IS NULL
       AND EXISTS (
         SELECT 1 FROM artist_field_lock w
          WHERE w.artist_id = {w_id} AND w.field = l.field AND w.released_at IS NULL
       );
    UPDATE artist_field_lock SET artist_id = {w_id} WHERE artist_id = {l_id};

    -- 8. External identifiers (conflicts already rejected in preflight).
    DELETE FROM artist_external_identifier l
     WHERE l.artist_id = {l_id}
       AND EXISTS (
         SELECT 1 FROM artist_external_identifier w
          WHERE w.artist_id = {w_id} AND w.namespace = l.namespace AND w.value = l.value AND w.status = l.status
       );
    UPDATE artist_external_identifier SET artist_id = {w_id} WHERE artist_id = {l_id};

    -- 9. Existing aliases + optional ingestion alias for loser's display_name/name_key.
    DELETE FROM artist_alias l
     WHERE l.artist_id = {l_id}
       AND EXISTS (
         SELECT 1 FROM artist_alias w
          WHERE w.artist_id = {w_id} AND w.name_key = l.name_key AND w.scope = l.scope
       );
    UPDATE artist_alias SET artist_id = {w_id} WHERE artist_id = {l_id};
    IF {add_alias_sql} THEN
        INSERT INTO artist_alias (artist_id, name, name_key, scope)
        SELECT {w_id}, l.display_name, l.name_key, 'ingestion'
          FROM artist l
         WHERE l.id = {l_id}
        ON CONFLICT (artist_id, name_key, scope) DO NOTHING;
        v_alias_added := TRUE;
    END IF;

    -- 10. Remaining FK references (including artist_relationship when 0097 is applied).
    UPDATE playlist SET concert_artist_id = {w_id} WHERE concert_artist_id = {l_id};
    UPDATE track_merge_dropped_credit SET artist_id = {w_id} WHERE artist_id = {l_id};
    UPDATE user_state_import_item SET target_artist_id = {w_id} WHERE target_artist_id = {l_id};
    UPDATE user_state_unresolved SET resolved_artist_id = {w_id} WHERE resolved_artist_id = {l_id};
    IF to_regclass('curation_reference') IS NOT NULL THEN
        UPDATE curation_reference SET canonical_artist_id = {w_id} WHERE canonical_artist_id = {l_id};
    END IF;
    IF to_regclass('artist_relationship') IS NOT NULL THEN
        IF EXISTS (
            SELECT 1 FROM artist_relationship
             WHERE verification_status = 'verified'
               AND ((source_artist_id = {l_id} AND target_artist_id = {w_id})
                    OR (source_artist_id = {w_id} AND target_artist_id = {l_id}))
        ) THEN
            RAISE EXCEPTION 'ADR-0063-C05: verified Artist Relationship blocks merging % into %', {l_id}, {w_id};
        END IF;
        UPDATE artist_relationship
           SET source_artist_id = CASE
                   WHEN relationship_type = 'collaborates_with' AND {w_id} > target_artist_id THEN target_artist_id
                   ELSE {w_id}
               END,
               target_artist_id = CASE
                   WHEN relationship_type = 'collaborates_with' AND {w_id} > target_artist_id THEN {w_id}
                   ELSE target_artist_id
               END,
               updated_at = now()
         WHERE source_artist_id = {l_id} AND target_artist_id <> {w_id};
        UPDATE artist_relationship
           SET source_artist_id = CASE
                   WHEN relationship_type = 'collaborates_with' AND source_artist_id > {w_id} THEN {w_id}
                   ELSE source_artist_id
               END,
               target_artist_id = CASE
                   WHEN relationship_type = 'collaborates_with' AND source_artist_id > {w_id} THEN source_artist_id
                   ELSE {w_id}
               END,
               updated_at = now()
         WHERE target_artist_id = {l_id} AND source_artist_id <> {w_id};
    END IF;

    -- 11. Flatten existing redirects and record durable redirect loser -> winner.
    UPDATE artist_redirect SET to_artist_id = {w_id} WHERE to_artist_id = {l_id};
    INSERT INTO artist_redirect (from_artist_id, to_artist_id, reason)
    VALUES ({l_id}, {w_id}, {sql_quote(reason)});

    -- 12. Retire loser (never hard-delete; bump winner revision).
    --     If an approved canonical display-name rename was requested on the survivor,
    --     preserve the survivor's previous display_name/name_key as an 'ingestion' alias first.
    UPDATE artist SET retired_at = now(), updated_at = now(), revision = revision + 1 WHERE id = {l_id};
    {rename_sql}

    -- 13. Operations audit (bounded <= 2000 chars).
    v_detail := left(jsonb_build_object(
        'cluster', {sql_quote(m.cluster_id)},
        'tier', {sql_quote(m.tier)},
        'plan_sha256', {sql_quote(plan_sha256[:16])},
        'loser_id', {l_id},
        'loser_name', {sql_quote(m.loser_name)},
        'winner_id', {w_id},
        'winner_name', {sql_quote(m.winner_name)},
        'releases_moved', v_rel_moved,
        'track_credits_moved', v_tac_moved,
        'track_credits_deduped', v_tac_deduped,
        'release_credits_moved', v_rc_moved,
        'favorites_moved', v_fav_moved,
        'ratings_moved', v_rat_moved,
        'dislikes_moved', v_dis_moved,
        'pins_moved', v_pin_moved,
        'artwork_moved', v_art_moved,
        'ingestion_alias_added', v_alias_added,
        'listener_conflicts', jsonb_build_object(
            'favorites', v_fav_conflicts,
            'ratings', v_rat_conflicts,
            'dislikes', v_dis_conflicts,
            'pins', v_pin_conflicts
        )
    )::text, 1990);

    INSERT INTO operations_audit (actor, action, target, detail)
    VALUES ({sql_quote(actor)}, 'artist.merged', {sql_quote(f"artist:{l_id}->artist:{w_id}")}, v_detail);

    INSERT INTO _merge_report (loser_id, winner_id, detail)
    VALUES ({l_id}, {w_id}, v_detail::jsonb);
END $merge_{l_id}$;
"""
        )

    stmts.append(
        """
SELECT json_build_object(
  'applied', (SELECT count(*) FROM _merge_report),
  'post_counts', json_build_object(
    'active_artists', (SELECT count(*)::bigint FROM artist WHERE retired_at IS NULL),
    'retired_artists', (SELECT count(*)::bigint FROM artist WHERE retired_at IS NOT NULL),
    'active_releases', (SELECT count(*)::bigint FROM release WHERE retired_at IS NULL),
    'artist_aliases', (SELECT count(*)::bigint FROM artist_alias),
    'artist_redirects', (SELECT count(*)::bigint FROM artist_redirect)
  ),
  'release_collision_groups', (
    SELECT count(*)::bigint FROM (
      SELECT coalesce(canonical_title_key, title_key), main_artist_id, release_kind, original_year
      FROM release WHERE retired_at IS NULL
      GROUP BY 1, 2, 3, 4 HAVING count(*) > 1
    ) c
  ),
  'merges', (SELECT coalesce(json_agg(detail ORDER BY loser_id), '[]'::json) FROM _merge_report)
)::text;
COMMIT;
"""
    )
    return "\n".join(stmts)


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(
        description="Approval-bound, transactional duplicate Artist merge executor (dry-run by default)."
    )
    conn = parser.add_mutually_exclusive_group(required=True)
    conn.add_argument("--dsn", help="PostgreSQL connection URI for local psql.")
    conn.add_argument(
        "--psql-cmd",
        help="Shell command string that invokes psql reading SQL from stdin.",
    )
    parser.add_argument(
        "--plan",
        type=Path,
        required=True,
        help="Path to the reviewed duplicate-artists-plan.csv.",
    )
    parser.add_argument(
        "--apply",
        action="store_true",
        help="Execute validated MERGE rows transactionally (default is dry-run).",
    )
    parser.add_argument(
        "--approved-plan-sha256",
        help="Exact SHA-256 hex digest of the approved plan CSV (required with --apply).",
    )
    parser.add_argument(
        "--actor",
        default="operator",
        help="Audit actor recorded in operations_audit (required non-blank with --apply).",
    )
    args = parser.parse_args(argv)

    if not args.plan.is_file():
        print(f"ERROR: plan file not found: {args.plan}", file=sys.stderr)
        return 2

    actual_sha = compute_plan_sha256(args.plan)
    if args.apply:
        if not args.approved_plan_sha256:
            print(
                f"ERROR: --apply requires --approved-plan-sha256 {actual_sha}",
                file=sys.stderr,
            )
            return 2
        if args.approved_plan_sha256.strip().lower() != actual_sha.lower():
            print(
                f"ERROR: plan SHA-256 mismatch! approved={args.approved_plan_sha256} "
                f"actual={actual_sha}. Approval is invalidated; re-review plan.",
                file=sys.stderr,
            )
            return 2
        if not args.actor.strip():
            print("ERROR: --actor must not be blank.", file=sys.stderr)
            return 2

    merges = parse_plan_csv(args.plan)
    if not merges:
        print(
            json.dumps(
                {
                    "mode": "apply" if args.apply else "dry_run",
                    "plan_sha256": actual_sha,
                    "planned_merges": 0,
                    "status": "no_op",
                },
                indent=2,
            )
        )
        return 0

    psql_cmd = (
        ["psql", args.dsn, "-X", "-q", "-t", "-A", "-v", "ON_ERROR_STOP=1"]
        if args.dsn
        else shlex.split(args.psql_cmd)
    )

    all_ids = sorted({m.winner_id for m in merges} | {m.loser_id for m in merges})
    pre = parse_single_json(run_psql(psql_cmd, build_preflight_sql(all_ids)))
    executable, already_done, errors = validate_preflight(merges, pre, apply=args.apply)

    if errors:
        print(
            json.dumps(
                {
                    "mode": "apply" if args.apply else "dry_run",
                    "database": pre["database"],
                    "plan_sha256": actual_sha,
                    "status": "rejected",
                    "errors": errors,
                },
                indent=2,
            ),
            file=sys.stderr,
        )
        return 1

    if not args.apply:
        print(
            json.dumps(
                {
                    "mode": "dry_run",
                    "database": pre["database"],
                    "plan_sha256": actual_sha,
                    "pre_counts": pre["counts"],
                    "executable_merges": len(executable),
                    "already_merged_skips": len(already_done),
                    "status": "valid_ready_for_approval",
                },
                indent=2,
            )
        )
        return 0

    if not executable:
        print(
            json.dumps(
                {
                    "mode": "apply",
                    "database": pre["database"],
                    "plan_sha256": actual_sha,
                    "pre_counts": pre["counts"],
                    "applied": 0,
                    "already_merged_skips": len(already_done),
                    "status": "idempotent_no_op",
                },
                indent=2,
            )
        )
        return 0

    live_by_id = {int(a["id"]): a for a in pre["artists"]}
    apply_sql = build_apply_sql(executable, live_by_id, args.actor.strip(), actual_sha)
    result = parse_single_json(run_psql(psql_cmd, apply_sql))
    result.update(
        {
            "mode": "apply",
            "database": pre["database"],
            "plan_sha256": actual_sha,
            "pre_counts": pre["counts"],
            "already_merged_skips": len(already_done),
            "status": "committed",
            "next_step": (
                "Review newly colliding releases and run scripts/ops/fold-duplicate-releases.sh "
                "(dry-run first) if release_collision_groups > 0."
            ),
        }
    )
    print(json.dumps(result, indent=2))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
