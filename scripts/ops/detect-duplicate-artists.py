#!/usr/bin/env python3
"""Read-only duplicate Artist detector and Phase 1 diagnostic report generator.

Runs inside a single PostgreSQL `REPEATABLE READ READ ONLY` snapshot (or against
an exported JSON snapshot for offline tests) and emits all five Phase 1 reports:

  1. duplicate-artists-plan.csv
  2. duplicate-artists-summary.md
  3. related-artists-candidates.csv
  4. orphans.csv
  5. release-attribution-candidates.csv

Never mutates the database.
"""

from __future__ import annotations

import argparse
import csv
import json
import shlex
import subprocess
import sys
import time
from collections import Counter, defaultdict
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from artist_dedup_lib import (  # noqa: E402
    ACTION_KEEP_SEPARATE,
    ACTION_REVIEW,
    ENTITY_SUFFIX_PATTERNS,
    GENERIC_RELEASE_THRESHOLD,
    TIER_DISTINCT,
    TIER_HIGH,
    TIER_RELATED,
    TIER_REVIEW,
    ArtistRecord,
    ClusterPlanRow,
    DetectionContext,
    ExternalIdRecord,
    PairEvaluation,
    ReleaseRecord,
    build_constrained_clusters,
    check_alias_eligibility,
    choose_winner,
    comma_invert,
    compute_plan_sha256,
    compute_release_title_artist_counts,
    evaluate_pair,
    fold_diacritics,
    normalize_unicode_soft_key,
    propose_canonical_display_name,
    sorted_tokens_key,
    split_compound_participants,
    strip_leading_the,
    strip_trailing_disambiguation,
)

# SQL executed inside a single REPEATABLE READ READ ONLY transaction so all
# counts and rows reflect one point-in-time snapshot even while ingest runs.
SNAPSHOT_SQL = r"""
BEGIN TRANSACTION ISOLATION LEVEL REPEATABLE READ READ ONLY;
SET LOCAL statement_timeout = '30000';

WITH
  rel_c AS (
    SELECT main_artist_id AS artist_id, count(*)::bigint AS cnt
    FROM release WHERE retired_at IS NULL GROUP BY 1
  ),
  tac_c AS (
    SELECT tac.artist_id, count(*)::bigint AS cnt
    FROM track_artist_credit tac
    JOIN track t ON t.id = tac.track_id AND t.retired_at IS NULL
    GROUP BY 1
  ),
  rc_c AS (
    SELECT rc.artist_id, count(*)::bigint AS cnt
    FROM release_credit rc
    JOIN release r ON r.id = rc.release_id AND r.retired_at IS NULL
    GROUP BY 1
  ),
  al_c AS (SELECT artist_id, count(*)::bigint AS cnt FROM artist_alias GROUP BY 1),
  ext_c AS (SELECT artist_id, count(*)::bigint AS cnt FROM artist_external_identifier GROUP BY 1),
  lock_c AS (
    SELECT artist_id, count(*)::bigint AS cnt
    FROM artist_field_lock WHERE released_at IS NULL GROUP BY 1
  ),
  fav_c AS (SELECT artist_id, count(*)::bigint AS cnt FROM artist_favorite GROUP BY 1),
  rat_c AS (SELECT artist_id, count(*)::bigint AS cnt FROM artist_rating GROUP BY 1),
  dis_c AS (SELECT artist_id, count(*)::bigint AS cnt FROM artist_dislike GROUP BY 1),
  pin_c AS (SELECT artist_id, count(*)::bigint AS cnt FROM artist_pin GROUP BY 1),
  art_c AS (
    SELECT owner_public_id AS public_id, count(*)::bigint AS cnt
    FROM artwork WHERE owner_kind = 'artist' AND retired_at IS NULL GROUP BY 1
  ),
  pl_c AS (
    SELECT concert_artist_id AS artist_id, count(*)::bigint AS cnt
    FROM playlist WHERE concert_artist_id IS NOT NULL GROUP BY 1
  ),
  rin_c AS (SELECT to_artist_id AS artist_id, count(*)::bigint AS cnt FROM artist_redirect GROUP BY 1),
  rout_c AS (SELECT from_artist_id AS artist_id, count(*)::bigint AS cnt FROM artist_redirect GROUP BY 1),
  imp_c AS (
    SELECT target_artist_id AS artist_id, count(*)::bigint AS cnt
    FROM user_state_import_item WHERE target_artist_id IS NOT NULL GROUP BY 1
  ),
  unr_c AS (
    SELECT resolved_artist_id AS artist_id, count(*)::bigint AS cnt
    FROM user_state_unresolved WHERE resolved_artist_id IS NOT NULL GROUP BY 1
  ),
  drop_c AS (SELECT artist_id, count(*)::bigint AS cnt FROM track_merge_dropped_credit GROUP BY 1),
  artists_json AS (
    SELECT coalesce(json_agg(json_build_object(
      'id', a.id,
      'public_id', a.public_id::text,
      'display_name', a.display_name,
      'name_key', a.name_key,
      'kind', a.kind,
      'sort_name', a.sort_name,
      'system_key', a.system_key,
      'revision', a.revision,
      'release_count', coalesce(rel_c.cnt, 0),
      'track_credit_count', coalesce(tac_c.cnt, 0),
      'release_credit_count', coalesce(rc_c.cnt, 0),
      'alias_count', coalesce(al_c.cnt, 0),
      'external_id_count', coalesce(ext_c.cnt, 0),
      'field_lock_count', coalesce(lock_c.cnt, 0),
      'favorite_count', coalesce(fav_c.cnt, 0),
      'rating_count', coalesce(rat_c.cnt, 0),
      'dislike_count', coalesce(dis_c.cnt, 0),
      'pin_count', coalesce(pin_c.cnt, 0),
      'artwork_count', coalesce(art_c.cnt, 0),
      'playlist_count', coalesce(pl_c.cnt, 0),
      'redirect_in_count', coalesce(rin_c.cnt, 0),
      'redirect_out_count', coalesce(rout_c.cnt, 0),
      'import_item_count', coalesce(imp_c.cnt, 0),
      'unresolved_count', coalesce(unr_c.cnt, 0),
      'dropped_credit_count', coalesce(drop_c.cnt, 0)
    ) ORDER BY a.id), '[]'::json) AS data
    FROM artist a
    LEFT JOIN rel_c ON rel_c.artist_id = a.id
    LEFT JOIN tac_c ON tac_c.artist_id = a.id
    LEFT JOIN rc_c ON rc_c.artist_id = a.id
    LEFT JOIN al_c ON al_c.artist_id = a.id
    LEFT JOIN ext_c ON ext_c.artist_id = a.id
    LEFT JOIN lock_c ON lock_c.artist_id = a.id
    LEFT JOIN fav_c ON fav_c.artist_id = a.id
    LEFT JOIN rat_c ON rat_c.artist_id = a.id
    LEFT JOIN dis_c ON dis_c.artist_id = a.id
    LEFT JOIN pin_c ON pin_c.artist_id = a.id
    LEFT JOIN art_c ON art_c.public_id = a.public_id
    LEFT JOIN pl_c ON pl_c.artist_id = a.id
    LEFT JOIN rin_c ON rin_c.artist_id = a.id
    LEFT JOIN rout_c ON rout_c.artist_id = a.id
    LEFT JOIN imp_c ON imp_c.artist_id = a.id
    LEFT JOIN unr_c ON unr_c.artist_id = a.id
    LEFT JOIN drop_c ON drop_c.artist_id = a.id
    WHERE a.retired_at IS NULL
  ),
  releases_json AS (
    SELECT coalesce(json_agg(json_build_object(
      'id', r.id,
      'main_artist_id', r.main_artist_id,
      'title', r.title,
      'canonical_title_key', coalesce(r.canonical_title_key, r.title_key),
      'original_year', r.original_year,
      'release_kind', r.release_kind,
      'classification', r.classification
    ) ORDER BY r.id), '[]'::json) AS data
    FROM release r
    WHERE r.retired_at IS NULL
  ),
  ext_ids_json AS (
    SELECT coalesce(json_agg(json_build_object(
      'artist_id', e.artist_id,
      'namespace', e.namespace,
      'value', e.value
    ) ORDER BY e.id), '[]'::json) AS data
    FROM artist_external_identifier e
    WHERE e.status = 'accepted'
  ),
  aliases_json AS (
    SELECT coalesce(json_agg(json_build_object(
      'artist_id', al.artist_id,
      'name_key', al.name_key,
      'scope', al.scope
    ) ORDER BY al.id), '[]'::json) AS data
    FROM artist_alias al
    JOIN artist a ON a.id = al.artist_id AND a.retired_at IS NULL
  ),
  shared_tracks_json AS (
    -- Targeted track-title overlap ONLY for pairs of artists sharing a rare same-year release
    -- (fast hash join; never scans unrelated tracks).
    WITH rare_rel AS (
      SELECT coalesce(canonical_title_key, title_key) AS ckey, original_year
      FROM release
      WHERE retired_at IS NULL AND original_year IS NOT NULL
      GROUP BY 1, 2
      HAVING count(DISTINCT main_artist_id) BETWEEN 2 AND 4
    ),
    cand_rels AS (
      SELECT r.id AS release_id, r.main_artist_id AS artist_id,
             coalesce(r.canonical_title_key, r.title_key) AS ckey, r.original_year
      FROM release r
      JOIN rare_rel rr
        ON coalesce(r.canonical_title_key, r.title_key) = rr.ckey
       AND r.original_year = rr.original_year
      WHERE r.retired_at IS NULL
    ),
    rel_tracks AS (
      SELECT cr.artist_id, cr.ckey, cr.original_year, t.title_key
      FROM cand_rels cr
      JOIN release_membership rm ON rm.release_id = cr.release_id
      JOIN track t ON t.id = rm.track_id AND t.retired_at IS NULL
    ),
    pair_tracks AS (
      SELECT LEAST(a.artist_id, b.artist_id) AS a_id,
             GREATEST(a.artist_id, b.artist_id) AS b_id,
             count(DISTINCT a.title_key)::int AS shared_tracks
      FROM rel_tracks a
      JOIN rel_tracks b
        ON a.ckey = b.ckey
       AND a.original_year = b.original_year
       AND a.title_key = b.title_key
       AND a.artist_id < b.artist_id
      GROUP BY 1, 2
    )
    SELECT coalesce(json_agg(json_build_object(
      'a_id', a_id, 'b_id', b_id, 'shared_tracks', shared_tracks
    )), '[]'::json) AS data
    FROM pair_tracks
  )
SELECT json_build_object(
  'database', current_database(),
  'captured_at_utc', to_char(now() AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"'),
  'artists', (SELECT data FROM artists_json),
  'releases', (SELECT data FROM releases_json),
  'external_ids', (SELECT data FROM ext_ids_json),
  'aliases', (SELECT data FROM aliases_json),
  'shared_tracks', (SELECT data FROM shared_tracks_json)
)::text;

COMMIT;
"""


def run_psql_snapshot(psql_cmd: list[str]) -> dict:
    """Execute SNAPSHOT_SQL via psql and parse the single JSON object response."""
    proc = subprocess.run(
        psql_cmd,
        input=SNAPSHOT_SQL,
        text=True,
        capture_output=True,
        check=False,
    )
    if proc.returncode != 0:
        raise RuntimeError(f"psql snapshot failed (exit {proc.returncode}): {proc.stderr.strip()}")
    # Find the JSON line in stdout (ignoring BEGIN/SET/COMMIT notices if any).
    for line in proc.stdout.splitlines():
        stripped = line.strip()
        if stripped.startswith("{") and stripped.endswith("}"):
            return json.loads(stripped)
    raise RuntimeError(f"No JSON snapshot returned by psql. stderr={proc.stderr[:400]}")


def load_context_from_snapshot(snap: dict, release_artists_only: bool = False) -> DetectionContext:
    """Build DetectionContext from snapshot dict."""
    artists: dict[int, ArtistRecord] = {}
    for row in snap.get("artists", []):
        rec = ArtistRecord(
            id=int(row["id"]),
            public_id=str(row["public_id"]),
            display_name=str(row["display_name"]),
            name_key=str(row["name_key"]),
            kind=str(row["kind"]),
            sort_name=row.get("sort_name"),
            system_key=row.get("system_key"),
            revision=int(row.get("revision", 1)),
            release_count=int(row.get("release_count", 0)),
            track_credit_count=int(row.get("track_credit_count", 0)),
            release_credit_count=int(row.get("release_credit_count", 0)),
            alias_count=int(row.get("alias_count", 0)),
            external_id_count=int(row.get("external_id_count", 0)),
            field_lock_count=int(row.get("field_lock_count", 0)),
            favorite_count=int(row.get("favorite_count", 0)),
            rating_count=int(row.get("rating_count", 0)),
            dislike_count=int(row.get("dislike_count", 0)),
            pin_count=int(row.get("pin_count", 0)),
            artwork_count=int(row.get("artwork_count", 0)),
            playlist_count=int(row.get("playlist_count", 0)),
            redirect_in_count=int(row.get("redirect_in_count", 0)),
            redirect_out_count=int(row.get("redirect_out_count", 0)),
            import_item_count=int(row.get("import_item_count", 0)),
            unresolved_count=int(row.get("unresolved_count", 0)),
            dropped_credit_count=int(row.get("dropped_credit_count", 0)),
            relationship_count=int(row.get("relationship_count", 0)),
        )
        if release_artists_only and rec.release_count == 0:
            continue
        artists[rec.id] = rec

    releases_by_artist: dict[int, list[ReleaseRecord]] = defaultdict(list)
    for row in snap.get("releases", []):
        aid = int(row["main_artist_id"])
        if aid not in artists:
            continue
        releases_by_artist[aid].append(
            ReleaseRecord(
                id=int(row["id"]),
                main_artist_id=aid,
                title=str(row["title"]),
                canonical_title_key=str(row.get("canonical_title_key") or ""),
                original_year=int(row["original_year"])
                if row.get("original_year") is not None
                else None,
                release_kind=str(row.get("release_kind", "real")),
                classification=str(row.get("classification", "studio")),
            )
        )

    ext_by_artist: dict[int, list[ExternalIdRecord]] = defaultdict(list)
    for row in snap.get("external_ids", []):
        aid = int(row["artist_id"])
        if aid in artists:
            ext_by_artist[aid].append(
                ExternalIdRecord(
                    artist_id=aid,
                    namespace=str(row["namespace"]),
                    value=str(row["value"]),
                )
            )

    aliases_by_key_scope: dict[tuple[str, str], set[int]] = defaultdict(set)
    for row in snap.get("aliases", []):
        aliases_by_key_scope[(str(row["name_key"]), str(row["scope"]))].add(int(row["artist_id"]))

    verified_relationships: set[tuple[int, int]] = set()
    for row in snap.get("verified_relationships", []):
        a_id, b_id = int(row["source_artist_id"]), int(row["target_artist_id"])
        verified_relationships.add((min(a_id, b_id), max(a_id, b_id)))

    shared_tracks: dict[tuple[int, int], int] = {}
    for row in snap.get("shared_tracks", []):
        a_id, b_id = int(row["a_id"]), int(row["b_id"])
        if a_id in artists and b_id in artists:
            shared_tracks[(min(a_id, b_id), max(a_id, b_id))] = int(row["shared_tracks"])

    return DetectionContext(
        artists=artists,
        releases_by_artist=releases_by_artist,
        external_ids_by_artist=ext_by_artist,
        aliases_by_key_scope=aliases_by_key_scope,
        verified_relationships=verified_relationships,
        shared_track_counts=shared_tracks,
    )


def generate_candidate_pairs(
    ctx: DetectionContext, title_artist_counts: dict[str, int]
) -> set[tuple[int, int]]:
    """Run 5 fast blocking passes to generate candidate artist pairs without O(N^2) blowup."""
    candidates: set[tuple[int, int]] = set()
    active_non_system = [a for a in ctx.artists.values() if not a.is_system]

    def add_bucket(ids: list[int], max_bucket: int = 80) -> None:
        if len(ids) < 2 or len(ids) > max_bucket:
            return
        ids_sorted = sorted(set(ids))
        for i, u in enumerate(ids_sorted):
            for v in ids_sorted[i + 1 :]:
                candidates.add((u, v))

    # Precompute normalized keys per artist.
    soft_fold_map: dict[int, str] = {}
    buckets_exact: dict[str, list[int]] = defaultdict(list)
    buckets_nothe: dict[str, list[int]] = defaultdict(list)
    buckets_disambig: dict[str, list[int]] = defaultdict(list)
    buckets_inv: dict[str, list[int]] = defaultdict(list)
    buckets_sorted_tokens: dict[str, list[int]] = defaultdict(list)
    buckets_compound_parts: dict[str, list[int]] = defaultdict(list)
    base_lookup: dict[str, list[int]] = defaultdict(list)

    for art in active_non_system:
        soft = normalize_unicode_soft_key(art.display_name)
        fold = fold_diacritics(soft)
        if not fold:
            continue
        soft_fold_map[art.id] = fold

        # Pass 1: exact soft / diacritic-folded / leading-the / disambiguation.
        buckets_exact[fold].append(art.id)
        nothe = strip_leading_the(fold)
        buckets_nothe[nothe].append(art.id)
        base_Lookup_keys = {fold, nothe}
        for k in base_Lookup_keys:
            base_lookup[k].append(art.id)

        base_d, disambig = strip_trailing_disambiguation(art.display_name)
        if disambig is not None:
            b_fold = fold_diacritics(normalize_unicode_soft_key(base_d))
            if b_fold:
                buckets_disambig[b_fold].append(art.id)
        buckets_disambig[fold].append(art.id)

        # Pass 2: comma-inversion & token reorder & compound-format equivalence.
        inv = comma_invert(art.display_name)
        if inv is not None:
            inv_fold = fold_diacritics(normalize_unicode_soft_key(inv))
            if inv_fold:
                buckets_inv[inv_fold].append(art.id)
        buckets_inv[fold].append(art.id)

        if len(fold.split()) >= 2:
            buckets_sorted_tokens[sorted_tokens_key(fold)].append(art.id)

        parts = sorted({fold_diacritics(p) for p in split_compound_participants(art.display_name)})
        if len(parts) >= 2:
            buckets_compound_parts[" || ".join(parts)].append(art.id)

    for bdict in (
        buckets_exact,
        buckets_nothe,
        buckets_disambig,
        buckets_inv,
        buckets_sorted_tokens,
        buckets_compound_parts,
    ):
        for ids in bdict.values():
            add_bucket(ids)

    # Pass 5: Entity-distinction & compound-participant pairing (backing bands, projects,
    # and compound billing strings against their constituent single Artists).
    for art in active_non_system:
        # Backing band / project suffix -> look up base artist.
        for pattern, _ in ENTITY_SUFFIX_PATTERNS:
            m = pattern.match(art.display_name.strip())
            if m:
                extracted = fold_diacritics(normalize_unicode_soft_key(m.group("base")))
                for match_id in base_lookup.get(extracted, ()):
                    if match_id != art.id:
                        candidates.add((min(art.id, match_id), max(art.id, match_id)))
                for match_id in base_lookup.get(strip_leading_the(extracted), ()):
                    if match_id != art.id:
                        candidates.add((min(art.id, match_id), max(art.id, match_id)))
        # Compound participants -> look up each constituent artist.
        parts = split_compound_participants(art.display_name)
        if len(parts) >= 2:
            for part in parts:
                p_fold = fold_diacritics(part)
                for match_id in base_lookup.get(p_fold, ()):
                    if match_id != art.id:
                        candidates.add((min(art.id, match_id), max(art.id, match_id)))

    # Pass 4: Release-title overlap (rare & medium-frequency releases).
    rel_buckets: dict[str, list[int]] = defaultdict(list)
    for aid, rels in ctx.releases_by_artist.items():
        if aid not in ctx.artists or ctx.artists[aid].is_system:
            continue
        seen_keys: set[str] = set()
        for r in rels:
            ck = r.canonical_title_key
            if ck and ck not in seen_keys and title_artist_counts.get(ck, 0) < GENERIC_RELEASE_THRESHOLD:
                seen_keys.add(ck)
                rel_buckets[ck].append(aid)
    for ids in rel_buckets.values():
        add_bucket(ids, max_bucket=GENERIC_RELEASE_THRESHOLD)

    # Pass 3: Blocked Damerau-Levenshtein primary pass on release-owning artists +
    # comma-inverted forms (character 3-gram inverted index with frequency cap).
    trigram_index: dict[str, list[int]] = defaultdict(list)
    lev_forms: dict[int, list[str]] = {}
    for art in active_non_system:
        # Focus fuzzy edit-distance pass on release-owning artists (plus any comma-inverted artist)
        # so 20k compound track-credit strings don't drown out genuine typo detection.
        inv = comma_invert(art.display_name)
        if art.release_count == 0 and inv is None:
            continue
        forms: list[str] = []
        fold = soft_fold_map.get(art.id, "")
        if len(fold) >= 5:
            forms.append(fold)
        if inv is not None:
            inv_fold = fold_diacritics(normalize_unicode_soft_key(inv))
            if len(inv_fold) >= 5 and inv_fold not in forms:
                forms.append(inv_fold)
        if not forms:
            continue
        lev_forms[art.id] = forms
        seen_grams: set[str] = set()
        for form in forms:
            for i in range(len(form) - 2):
                gram = form[i : i + 3]
                if gram not in seen_grams:
                    seen_grams.add(gram)
                    trigram_index[gram].append(art.id)

    # Filter overly common trigrams (like "the", "and", "ing") to keep blocking O(N).
    max_gram_df = 250
    for aid, forms in lev_forms.items():
        a_len = min(len(f) for f in forms)
        overlap_counts: Counter[int] = Counter()
        for form in forms:
            grams = {form[i : i + 3] for i in range(len(form) - 2)}
            for g in grams:
                posting = trigram_index.get(g)
                if not posting or len(posting) > max_gram_df:
                    continue
                for other_id in posting:
                    if other_id > aid:
                        overlap_counts[other_id] += 1
        # Require at least 2 shared rare trigrams and compatible length (|len_a - len_b| <= 2).
        min_shared = 2 if a_len >= 6 else 1
        for other_id, shared in overlap_counts.items():
            if shared < min_shared:
                continue
            other_forms = lev_forms[other_id]
            if any(abs(len(f1) - len(f2)) <= 2 for f1 in forms for f2 in other_forms):
                candidates.add((aid, other_id))

    return candidates


def build_reports(
    ctx: DetectionContext,
    database_name: str,
    captured_at_utc: str,
    out_dir: Path,
) -> dict:
    """Evaluate candidates, build constrained clusters, and write all 5 Phase 1 reports."""
    t0 = time.perf_counter()
    title_artist_counts = compute_release_title_artist_counts(ctx.releases_by_artist)
    candidate_pairs = generate_candidate_pairs(ctx, title_artist_counts)

    evaluations: list[PairEvaluation] = []
    eval_by_pair: dict[tuple[int, int], PairEvaluation] = {}
    for a_id, b_id in sorted(candidate_pairs):
        ev = evaluate_pair(ctx.artists[a_id], ctx.artists[b_id], ctx, title_artist_counts)
        evaluations.append(ev)
        eval_by_pair[(a_id, b_id)] = ev

    clusters, blocked_transitive = build_constrained_clusters(ctx, evaluations)

    # Build duplicate-artists-plan.csv rows:
    # 1) Clustered tier1_high rows (each loser -> cluster winner)
    plan_rows: list[ClusterPlanRow] = []
    clustered_pairs: set[tuple[int, int]] = set()
    for c_idx, member_ids in enumerate(clusters, start=1):
        cluster_id = f"C{c_idx:04d}"
        members = [ctx.artists[mid] for mid in member_ids]
        winner = choose_winner(members)
        prop_name, rename_req, name_conf, name_ev = propose_canonical_display_name(winner, members)
        for loser in members:
            if loser.id == winner.id:
                continue
            pk = (min(winner.id, loser.id), max(winner.id, loser.id))
            clustered_pairs.add(pk)
            ev = eval_by_pair.get(pk) or evaluate_pair(winner, loser, ctx, title_artist_counts)
            add_alias, alias_conflict = check_alias_eligibility(winner, loser, TIER_HIGH, ctx)
            plan_rows.append(
                ClusterPlanRow(
                    action=ev.default_action,
                    tier=TIER_HIGH,
                    review_priority=ev.review_priority or "tier1_candidate",
                    cluster_id=cluster_id,
                    winner_id=winner.id,
                    winner_public_id=winner.public_id,
                    winner_name=winner.display_name,
                    proposed_display_name=prop_name,
                    rename_required=rename_req,
                    display_name_confidence=name_conf,
                    display_name_evidence=name_ev,
                    winner_revision=winner.revision,
                    winner_releases=winner.release_count,
                    winner_credits=winner.track_credit_count + winner.release_credit_count,
                    loser_id=loser.id,
                    loser_public_id=loser.public_id,
                    loser_name=loser.display_name,
                    loser_revision=loser.revision,
                    loser_releases=loser.release_count,
                    loser_credits=loser.track_credit_count + loser.release_credit_count,
                    add_alias=add_alias,
                    alias_conflict=alias_conflict,
                    ext_id_conflict=ev.ext_id_conflict,
                    risk_flags=";".join(ev.risk_flags),
                    lev_dist=ev.lev_dist,
                    lev_ratio=ev.lev_ratio,
                    shared_releases=ev.shared_releases,
                    shared_same_year=ev.shared_same_year,
                    shared_tracks=ev.shared_tracks,
                    signals=";".join(ev.signals),
                    sample_shared_titles=" | ".join(ev.sample_shared_titles),
                    review_notes=ev.notes,
                )
            )

    # 2) Unclustered tier2_review rows + transitive-blocked edges
    prio_rank = {"high_priority_review": 0, "standard_review": 1, "low_priority_review": 2, "": 3}
    review_evals = [
        ev
        for ev in evaluations
        if ev.tier == TIER_REVIEW and (ev.artist_a_id, ev.artist_b_id) not in clustered_pairs
    ] + blocked_transitive
    review_evals.sort(
        key=lambda e: (
            prio_rank.get(e.review_priority, 3),
            -e.shared_releases,
            -e.lev_ratio,
            e.artist_a_id,
            e.artist_b_id,
        )
    )
    for r_idx, ev in enumerate(review_evals, start=1):
        a = ctx.artists[ev.artist_a_id]
        b = ctx.artists[ev.artist_b_id]
        winner = choose_winner([a, b])
        loser = b if winner.id == a.id else a
        prop_name, rename_req, name_conf, name_ev = propose_canonical_display_name(winner, [a, b])
        add_alias, alias_conflict = check_alias_eligibility(winner, loser, TIER_REVIEW, ctx)
        plan_rows.append(
            ClusterPlanRow(
                action=ACTION_REVIEW,
                tier=TIER_REVIEW,
                review_priority=ev.review_priority or "standard_review",
                cluster_id=f"R{r_idx:04d}",
                winner_id=winner.id,
                winner_public_id=winner.public_id,
                winner_name=winner.display_name,
                proposed_display_name=prop_name,
                rename_required=rename_req,
                display_name_confidence=name_conf,
                display_name_evidence=name_ev,
                winner_revision=winner.revision,
                winner_releases=winner.release_count,
                winner_credits=winner.track_credit_count + winner.release_credit_count,
                loser_id=loser.id,
                loser_public_id=loser.public_id,
                loser_name=loser.display_name,
                loser_revision=loser.revision,
                loser_releases=loser.release_count,
                loser_credits=loser.track_credit_count + loser.release_credit_count,
                add_alias=add_alias,
                alias_conflict=alias_conflict,
                ext_id_conflict=ev.ext_id_conflict,
                risk_flags=";".join(ev.risk_flags),
                lev_dist=ev.lev_dist,
                lev_ratio=ev.lev_ratio,
                shared_releases=ev.shared_releases,
                shared_same_year=ev.shared_same_year,
                shared_tracks=ev.shared_tracks,
                signals=";".join(ev.signals),
                sample_shared_titles=" | ".join(ev.sample_shared_titles),
                review_notes=ev.notes,
            )
        )

    # Estimate expected post-merge release collisions for tier1_high recommended merges.
    expected_release_collisions = 0
    for c_ids in clusters:
        seen_rel_keys: set[tuple[str, str, int | None]] = set()
        for aid in c_ids:
            for r in ctx.releases_by_artist.get(aid, []):
                key = (r.canonical_title_key, r.release_kind, r.original_year)
                if key in seen_rel_keys:
                    expected_release_collisions += 1
                else:
                    seen_rel_keys.add(key)

    # Split tier3_related into:
    # - factual Artist Relationship candidates (backing bands, side projects, non-compound entities)
    # - compound Artist credit candidates (multi-artist billing strings -> separate diagnostic CSV)
    all_related_evals = [ev for ev in evaluations if ev.tier == TIER_RELATED]
    related_evals = [ev for ev in all_related_evals if not ev.is_compound_credit_candidate]
    compound_credit_evals = [ev for ev in all_related_evals if ev.is_compound_credit_candidate]
    related_evals.sort(key=lambda e: (-e.shared_releases, e.artist_a_id, e.artist_b_id))
    compound_credit_evals.sort(key=lambda e: (-e.shared_releases, e.artist_a_id, e.artist_b_id))

    # Build release-attribution-candidates.csv rows (overlapping releases across distinct tier3_related artists).
    attribution_rows: list[dict] = []
    for ev in all_related_evals:
        if ev.shared_releases == 0:
            continue
        a = ctx.artists[ev.artist_a_id]
        b = ctx.artists[ev.artist_b_id]
        a_by_ckey: dict[str, list[ReleaseRecord]] = defaultdict(list)
        for r in ctx.releases_by_artist.get(a.id, []):
            a_by_ckey[r.canonical_title_key].append(r)
        for r2 in ctx.releases_by_artist.get(b.id, []):
            for r1 in a_by_ckey.get(r2.canonical_title_key, ()):
                attribution_rows.append(
                    {
                        "artist_a_id": a.id,
                        "artist_a_name": a.display_name,
                        "release_a_id": r1.id,
                        "release_a_title": r1.title,
                        "release_a_year": r1.original_year or "",
                        "artist_b_id": b.id,
                        "artist_b_name": b.display_name,
                        "release_b_id": r2.id,
                        "release_b_title": r2.title,
                        "release_b_year": r2.original_year or "",
                        "canonical_title_key": r2.canonical_title_key,
                        "relationship_type": ev.proposed_relationship_type or "",
                        "notes": "Diagnostic only: overlapping release across distinct related Artists.",
                    }
                )

    # Build orphans.csv (0 active releases, 0 active track credits, 0 active release credits).
    orphan_artists = [
        a
        for a in ctx.artists.values()
        if not a.is_system
        and a.release_count == 0
        and a.track_credit_count == 0
        and a.release_credit_count == 0
    ]
    orphan_artists.sort(key=lambda a: (a.total_non_catalog_refs > 0, a.display_name.lower(), a.id))

    out_dir.mkdir(parents=True, exist_ok=True)

    # 1. duplicate-artists-plan.csv
    plan_path = out_dir / "duplicate-artists-plan.csv"
    with plan_path.open("w", newline="", encoding="utf-8") as fh:
        writer = csv.writer(fh)
        writer.writerow(
            [
                "action",
                "tier",
                "review_priority",
                "cluster_id",
                "winner_id",
                "winner_public_id",
                "winner_name",
                "proposed_display_name",
                "rename_required",
                "display_name_confidence",
                "display_name_evidence",
                "winner_revision",
                "winner_releases",
                "winner_credits",
                "loser_id",
                "loser_public_id",
                "loser_name",
                "loser_revision",
                "loser_releases",
                "loser_credits",
                "add_alias",
                "alias_conflict",
                "ext_id_conflict",
                "risk_flags",
                "lev_dist",
                "lev_ratio",
                "shared_releases",
                "shared_same_year",
                "shared_tracks",
                "signals",
                "sample_shared_titles",
                "review_notes",
            ]
        )
        for row in plan_rows:
            writer.writerow(
                [
                    row.action,
                    row.tier,
                    row.review_priority,
                    row.cluster_id,
                    row.winner_id,
                    row.winner_public_id,
                    row.winner_name,
                    row.proposed_display_name,
                    "true" if row.rename_required else "false",
                    row.display_name_confidence,
                    row.display_name_evidence,
                    row.winner_revision,
                    row.winner_releases,
                    row.winner_credits,
                    row.loser_id,
                    row.loser_public_id,
                    row.loser_name,
                    row.loser_revision,
                    row.loser_releases,
                    row.loser_credits,
                    "true" if row.add_alias else "false",
                    row.alias_conflict,
                    "true" if row.ext_id_conflict else "false",
                    row.risk_flags,
                    "" if row.lev_dist is None else row.lev_dist,
                    f"{row.lev_ratio:.4f}",
                    row.shared_releases,
                    row.shared_same_year,
                    row.shared_tracks,
                    row.signals,
                    row.sample_shared_titles,
                    row.review_notes,
                ]
            )
    plan_sha256 = compute_plan_sha256(plan_path)

    # 2. related-artists-candidates.csv
    related_path = out_dir / "related-artists-candidates.csv"
    with related_path.open("w", newline="", encoding="utf-8") as fh:
        writer = csv.writer(fh)
        writer.writerow(
            [
                "review_disposition",
                "source_artist_id",
                "source_public_id",
                "source_artist_name",
                "target_artist_id",
                "target_public_id",
                "target_artist_name",
                "proposed_relationship_type",
                "evidence",
                "evidence_source",
                "confidence",
                "shared_release_count",
                "sample_shared_releases",
                "verification_status",
                "review_notes",
            ]
        )
        for ev in related_evals:
            src_id = ev.relationship_source_id or ev.artist_a_id
            tgt_id = ev.relationship_target_id or ev.artist_b_id
            src = ctx.artists[src_id]
            tgt = ctx.artists[tgt_id]
            conf = "high" if ev.shared_releases >= 1 else "medium"
            writer.writerow(
                [
                    ACTION_KEEP_SEPARATE,
                    src.id,
                    src.public_id,
                    src.display_name,
                    tgt.id,
                    tgt.public_id,
                    tgt.display_name,
                    ev.proposed_relationship_type or "collaborates_with",
                    ";".join(ev.signals),
                    "phase1_catalog_diagnostic",
                    conf,
                    ev.shared_releases,
                    " | ".join(ev.sample_shared_titles),
                    "unverified_candidate",
                    ev.notes,
                ]
            )

    # 2b. compound-artist-credit-candidates.csv (diagnostic only — separate from factual relationships)
    compound_path = out_dir / "compound-artist-credit-candidates.csv"
    with compound_path.open("w", newline="", encoding="utf-8") as fh:
        writer = csv.writer(fh)
        writer.writerow(
            [
                "compound_artist_id",
                "compound_public_id",
                "compound_artist_name",
                "compound_releases",
                "compound_credits",
                "participant_artist_id",
                "participant_public_id",
                "participant_artist_name",
                "shared_release_count",
                "sample_shared_releases",
                "signals",
                "notes",
            ]
        )
        for ev in compound_credit_evals:
            a = ctx.artists[ev.artist_a_id]
            b = ctx.artists[ev.artist_b_id]
            # Longer name is the compound billing string; shorter is the constituent participant.
            comp, part = (a, b) if len(a.display_name) >= len(b.display_name) else (b, a)
            writer.writerow(
                [
                    comp.id,
                    comp.public_id,
                    comp.display_name,
                    comp.release_count,
                    comp.track_credit_count + comp.release_credit_count,
                    part.id,
                    part.public_id,
                    part.display_name,
                    ev.shared_releases,
                    " | ".join(ev.sample_shared_titles),
                    ";".join(ev.signals),
                    "Diagnostic only: suspected compound billing string (do not auto-split or auto-merge).",
                ]
            )

    # 3. orphans.csv
    orphans_path = out_dir / "orphans.csv"
    with orphans_path.open("w", newline="", encoding="utf-8") as fh:
        writer = csv.writer(fh)
        writer.writerow(
            [
                "artist_id",
                "public_id",
                "display_name",
                "kind",
                "alias_count",
                "external_id_count",
                "field_lock_count",
                "favorite_count",
                "rating_count",
                "dislike_count",
                "pin_count",
                "artwork_count",
                "playlist_count",
                "redirect_in_count",
                "redirect_out_count",
                "import_item_count",
                "unresolved_count",
                "dropped_credit_count",
                "relationship_count",
                "has_any_reference",
                "reason",
            ]
        )
        for art in orphan_artists:
            has_ref = art.total_non_catalog_refs > 0
            reason = (
                "zero_releases_and_credits_but_has_other_references"
                if has_ref
                else "zero_active_releases_credits_and_references"
            )
            writer.writerow(
                [
                    art.id,
                    art.public_id,
                    art.display_name,
                    art.kind,
                    art.alias_count,
                    art.external_id_count,
                    art.field_lock_count,
                    art.favorite_count,
                    art.rating_count,
                    art.dislike_count,
                    art.pin_count,
                    art.artwork_count,
                    art.playlist_count,
                    art.redirect_in_count,
                    art.redirect_out_count,
                    art.import_item_count,
                    art.unresolved_count,
                    art.dropped_credit_count,
                    art.relationship_count,
                    "true" if has_ref else "false",
                    reason,
                ]
            )

    # 4. release-attribution-candidates.csv
    attr_path = out_dir / "release-attribution-candidates.csv"
    with attr_path.open("w", newline="", encoding="utf-8") as fh:
        writer = csv.DictWriter(
            fh,
            fieldnames=[
                "artist_a_id",
                "artist_a_name",
                "release_a_id",
                "release_a_title",
                "release_a_year",
                "artist_b_id",
                "artist_b_name",
                "release_b_id",
                "release_b_title",
                "release_b_year",
                "canonical_title_key",
                "relationship_type",
                "notes",
            ],
        )
        writer.writeheader()
        for r in attribution_rows:
            writer.writerow(r)

    # 5. duplicate-artists-summary.md
    elapsed_s = time.perf_counter() - t0
    tier1_rows = [r for r in plan_rows if r.tier == TIER_HIGH]
    tier2_rows = [r for r in plan_rows if r.tier == TIER_REVIEW]
    ext_conflicts = [ev for ev in evaluations if ev.ext_id_conflict]
    distinct_split_ost = [
        ev for ev in evaluations if ev.tier == TIER_DISTINCT and "split_or_soundtrack_only" in ev.signals
    ]
    summary_path = out_dir / "duplicate-artists-summary.md"
    summary_lines = [
        "# Duplicate Artist Detection Summary (Read-Only Diagnostic)",
        "",
        f"- **Database**: `{database_name}`",
        f"- **Snapshot captured (UTC)**: `{captured_at_utc}`",
        f"- **Detection elapsed**: `{elapsed_s:.2f}s`",
        f"- **Plan CSV SHA-256**: `{plan_sha256}`",
        "",
        "## Overview Counts",
        "",
        "| Metric | Count |",
        "| --- | ---: |",
        f"| Active Artists examined | {len(ctx.artists)} |",
        f"| Candidate pairs evaluated | {len(candidate_pairs)} |",
        f"| `tier1_high` clusters (recommended `MERGE`) | {len(clusters)} |",
        f"| `tier1_high` Artist merges (estimated active Artist reduction) | {len(tier1_rows)} |",
        f"| `tier2_review` pairs (`REVIEW` required) | {len(tier2_rows)} |",
        f"| `tier3_related` factual Artist Relationship candidates (`KEEP_SEPARATE`) | {len(related_evals)} |",
        f"| Compound Artist credit candidates (`compound-artist-credit-candidates.csv`, protected) | {len(compound_credit_evals)} |",
        f"| `tier1_high` proposed display-name renames | {sum(1 for r in tier1_rows if r.rename_required)} |",
        f"| `tier2_review` high-priority review candidates | {sum(1 for r in tier2_rows if r.review_priority == 'high_priority_review')} |",
        f"| `tier4_distinct` split/soundtrack false positives filtered (`SKIP`) | {len(distinct_split_ost)} |",
        f"| Conflicting accepted external identifiers | {len(ext_conflicts)} |",
        f"| Blocked transitive cluster edges | {len(blocked_transitive)} |",
        f"| Expected post-merge release collisions (for separate `fold-duplicate-releases.sh`) | {expected_release_collisions} |",
        f"| Orphan Artists (`orphans.csv`, diagnostic only) | {len(orphan_artists)} |",
        f"| Release-attribution candidates (`release-attribution-candidates.csv`, diagnostic only) | {len(attribution_rows)} |",
        "",
        "## Sample `tier1_high` Recommended Merges (Top 25)",
        "",
        "| Cluster | Winner (Releases) | Loser (Releases) | Alias? | Signals | Shared Releases |",
        "| --- | --- | --- | --- | --- | --- |",
    ]
    for row in tier1_rows[:25]:
        summary_lines.append(
            f"| {row.cluster_id} | {row.winner_name} ({row.winner_releases}) | "
            f"{row.loser_name} ({row.loser_releases}) | {'yes' if row.add_alias else 'no'} | "
            f"`{row.signals}` | {row.sample_shared_titles or '—'} |"
        )
    summary_lines.extend(
        [
            "",
            "## Sample `tier3_related` Protected Distinct Entities (Top 20)",
            "",
            "| Source Artist | Target Artist | Proposed Relationship | Shared Releases | Notes |",
            "| --- | --- | --- | ---: | --- |",
        ]
    )
    for ev in related_evals[:20]:
        src = ctx.artists[ev.relationship_source_id or ev.artist_a_id]
        tgt = ctx.artists[ev.relationship_target_id or ev.artist_b_id]
        summary_lines.append(
            f"| {src.display_name} | {tgt.display_name} | "
            f"`{ev.proposed_relationship_type or 'collaborates_with'}` | "
            f"{ev.shared_releases} | {ev.notes} |"
        )
    summary_lines.append("")
    summary_path.write_text("\n".join(summary_lines), encoding="utf-8")

    return {
        "database": database_name,
        "captured_at_utc": captured_at_utc,
        "elapsed_seconds": round(elapsed_s, 3),
        "plan_sha256": plan_sha256,
        "artists_examined": len(ctx.artists),
        "candidate_pairs": len(candidate_pairs),
        "tier1_clusters": len(clusters),
        "tier1_merges": len(tier1_rows),
        "tier2_review": len(tier2_rows),
        "tier3_related": len(related_evals),
        "compound_credit_candidates": len(compound_credit_evals),
        "tier1_renames_proposed": sum(1 for r in tier1_rows if r.rename_required),
        "tier2_high_priority": sum(1 for r in tier2_rows if r.review_priority == "high_priority_review"),
        "tier4_distinct_filtered": len(distinct_split_ost),
        "ext_id_conflicts": len(ext_conflicts),
        "blocked_transitive": len(blocked_transitive),
        "expected_release_collisions": expected_release_collisions,
        "orphans": len(orphan_artists),
        "release_attribution_candidates": len(attribution_rows),
        "files": {
            "plan": str(plan_path),
            "summary": str(summary_path),
            "related": str(related_path),
            "compound_credits": str(compound_path),
            "orphans": str(orphans_path),
            "release_attribution": str(attr_path),
        },
    }


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(
        description="Read-only duplicate Artist detector and Phase 1 diagnostic report generator."
    )
    src = parser.add_mutually_exclusive_group(required=True)
    src.add_argument("--dsn", help="PostgreSQL connection URI for local psql.")
    src.add_argument(
        "--psql-cmd",
        help="Shell command string that invokes psql reading SQL from stdin (e.g. ssh/docker wrapper).",
    )
    src.add_argument(
        "--snapshot-json",
        type=Path,
        help="Offline JSON snapshot file (for testing or re-running classification).",
    )
    parser.add_argument(
        "--out-dir",
        type=Path,
        required=True,
        help="Directory where the 5 operational reports will be written.",
    )
    parser.add_argument(
        "--save-snapshot",
        type=Path,
        help="Optional path to save the raw read-only JSON snapshot for offline re-analysis.",
    )
    parser.add_argument(
        "--release-artists-only",
        action="store_true",
        help="Restrict detection to Artists that own at least one active Release.",
    )
    args = parser.parse_args(argv)

    if args.snapshot_json:
        snap = json.loads(args.snapshot_json.read_text(encoding="utf-8"))
    else:
        if args.dsn:
            psql_cmd = ["psql", args.dsn, "-X", "-q", "-t", "-A", "-v", "ON_ERROR_STOP=1"]
        else:
            psql_cmd = shlex.split(args.psql_cmd)
        snap = run_psql_snapshot(psql_cmd)
        if args.save_snapshot:
            args.save_snapshot.parent.mkdir(parents=True, exist_ok=True)
            args.save_snapshot.write_text(json.dumps(snap), encoding="utf-8")

    ctx = load_context_from_snapshot(snap, release_artists_only=args.release_artists_only)
    stats = build_reports(
        ctx=ctx,
        database_name=str(snap.get("database", "unknown")),
        captured_at_utc=str(snap.get("captured_at_utc", "unknown")),
        out_dir=args.out_dir,
    )
    print(json.dumps(stats, indent=2))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
