#!/usr/bin/env bash
# ADR-0058 retro fold: resolve existing duplicate release groups (same
# canonical title key, main Artist, release kind and original year) by
# re-homing tracks into the canonical member and retiring the losers.
#
#   fold-duplicate-releases.sh          dry-run: report the plan only
#   fold-duplicate-releases.sh --apply  execute the plan
#
# Canonical member rule (owner-approved, amended 2026-12-10): the original
# studio title comes first — the member whose title is the clean studio title
# (title_key equals its canonical key) is preferred, so the surviving
# discography matches external discography references. Among members without
# a clean title, the earliest-ingested member wins unless another has
# strictly higher-quality audio on a majority of its title-matched tracks.
#
# Survivor title normalization (owner direction 2026-12-10): a canonical
# member that still carries edition decoration (the group had no clean-title
# member) is renamed to the stripped studio title in display form, preserving
# case; an active editorial title lock suppresses the rename and is reported.
# Every rename is audited (release.title_normalized). Catalog-wide
# normalization of non-duplicate decorated releases is NOT part of this pass.
#
# Other semantics:
#   - tracks the canonical release does not already have (by title key) are
#     re-homed as end additions (is_addition, position after the last one);
#   - tracks the canonical release already has are compared on audio quality
#     and reported as replace candidates, but their published assets are NOT
#     swapped here (asset replacement is an ingest-pipeline operation);
#   - losers are retired (never deleted) and every fold is audited in
#     operations_audit (ADR-0058-C02/C03).
#
# Phase 2 (reissue fold): after phase 1, remaining cross-year canonical-title
# collision groups (same canonical_title_key, main Artist and kind, but
# spanning more than one original year) are the legacy reissue pairs the
# edition fold's year guard intentionally skipped. Grouping on the canonical
# key also catches decorated reissues ("X (Deluxe Edition)") whose clean
# original ("X") is already in the catalog. Same-year groups stay under
# phase 1's jurisdiction (and its ambiguous-review path).
# They follow the pre-existing reissue contract of resolve_or_create_release
# (same title, main Artist and kind resolve to the canonical Release; the
# original year is never replaced): the earliest-year member is canonical,
# the reissues' additional tracks are appended and their rows retired, per
# the owner's 2026-12-10 merge direction ("the additional tracks included in
# the re-issue/re-master appended to the original release"). Audited as
# release.reissue_folded.
#
# Idempotent (ADR-0058-C05): retired releases and already-folded groups are
# excluded, so a second run is a no-op.
#
# The whole plan executes in one transaction: any failure rolls back every
# fold. Quality comparison uses melodee_asset_quality_score() from migration
# 0092 (ADR-0056 order: lossless tier, bitrate, sample rate).
set -euo pipefail

APPLY=0
case "${1:-}" in
  --apply) APPLY=1 ;;
  "") ;;
  *)
    printf 'usage: %s [--apply]\n' "$0" >&2
    exit 2
    ;;
esac

# shellcheck source=/dev/null
source /home/melodee/.melodee-db-credentials
: "${MeloDEE_OWNER_PW:?database credentials missing}"

LOG=/home/melodee/fold-dup.log
PSQL_IMAGE=docker.io/library/postgres:18-alpine
PSQL_HOST=pgsql.home.arpa
PSQL_USER=melodee_cma
PSQL_DB=melodee_cma

log() { printf '[%s] %s\n' "$(date -u +%H:%M:%S)" "$*" | tee -a "$LOG"; }

SQL="
CREATE TEMP TABLE fold_plan (
  seq int GENERATED ALWAYS AS IDENTITY,
  group_key text,
  action text,
  release_id bigint,
  detail text
) ON COMMIT PRESERVE ROWS;

DO \$fold\$
DECLARE
    g             record;
    member        record;
    candidate_ids bigint[];
    baseline_id   bigint;
    chosen_id     bigint;
    chosen_via    text;
    rehome_n      int;
    kept_n        int;
    repl_n        int;
    normalized_n  int;
BEGIN
    FOR g IN
        SELECT r.canonical_title_key AS ckey,
               r.main_artist_id      AS aid,
               r.release_kind        AS kind,
               r.original_year       AS oyear,
               array_agg(r.id ORDER BY r.id) AS ids
          FROM release r
         WHERE r.retired_at IS NULL
         GROUP BY r.canonical_title_key, r.main_artist_id, r.release_kind, r.original_year
        HAVING count(*) > 1
         ORDER BY r.canonical_title_key
    LOOP
        INSERT INTO fold_plan (group_key, action, release_id, detail)
        VALUES (g.ckey, 'GROUP', NULL,
                format('artist=%s | kind=%s | year=%s | members=%s',
                       g.aid, g.kind, g.oyear, array_to_string(g.ids, ',')));

        -- Owner rule 2026-12-10: the original studio title comes first.
        -- Candidate members are those whose title is already the clean
        -- studio title; when none exists, every member is a candidate.
        SELECT array_agg(id ORDER BY id) INTO candidate_ids
          FROM (SELECT r2.id
                  FROM release r2
                 WHERE r2.id = ANY(g.ids)
                   AND r2.title_key = r2.canonical_title_key) clean;
        chosen_via := 'no clean-title member; ';
        IF candidate_ids IS NOT NULL THEN
            chosen_via := 'clean studio title; ';
        ELSE
            candidate_ids := g.ids;
        END IF;
        baseline_id := candidate_ids[1];

        -- Tie-breaker among candidates: a member whose title-matched tracks
        -- are strictly higher quality on a majority of matches, with a
        -- higher aggregate score than the baseline.
        SELECT cand.id
          INTO chosen_id
          FROM (
            SELECT m.id,
                   ms.total
              FROM (SELECT unnest(candidate_ids) AS id) m
              JOIN LATERAL (
                SELECT COALESCE(SUM(melodee_asset_quality_score(a.media_format, a.bitrate_kbps, a.sample_rate_hz, a.source_lineage)), 0)::bigint AS total
                  FROM release_membership rm
                  JOIN track t ON t.id = rm.track_id
                  LEFT JOIN media_asset a ON a.id = t.preferred_asset_id
                 WHERE rm.release_id = m.id
              ) ms ON TRUE
              JOIN LATERAL (
                SELECT count(*) AS matched,
                       count(*) FILTER (
                         WHERE melodee_asset_quality_score(al.media_format, al.bitrate_kbps, al.sample_rate_hz, al.source_lineage)
                             > melodee_asset_quality_score(ac.media_format, ac.bitrate_kbps, ac.sample_rate_hz, ac.source_lineage)
                       ) AS better
                  FROM release_membership rl
                  JOIN track tl ON tl.id = rl.track_id
                  LEFT JOIN media_asset al ON al.id = tl.preferred_asset_id
                  JOIN release_membership rc ON rc.release_id = baseline_id
                  JOIN track tc ON tc.id = rc.track_id AND tc.title_key = tl.title_key
                  LEFT JOIN media_asset ac ON ac.id = tc.preferred_asset_id
                 WHERE rl.release_id = m.id
              ) cnt ON TRUE
             WHERE m.id <> baseline_id
               AND cnt.matched >= 1
               AND cnt.better * 2 > cnt.matched
               AND ms.total > (
                 SELECT COALESCE(SUM(melodee_asset_quality_score(a.media_format, a.bitrate_kbps, a.sample_rate_hz, a.source_lineage)), 0)::bigint
                   FROM release_membership rm
                   JOIN track t ON t.id = rm.track_id
                   LEFT JOIN media_asset a ON a.id = t.preferred_asset_id
                  WHERE rm.release_id = baseline_id)
             ORDER BY ms.total DESC, m.id
             LIMIT 1
          ) cand;
        IF NOT FOUND THEN
            chosen_id := baseline_id;
            chosen_via := chosen_via || 'earliest ingested';
        ELSE
            chosen_via := chosen_via || '+ majority-higher-quality challenger';
        END IF;

        INSERT INTO fold_plan (group_key, action, release_id, detail)
        VALUES (g.ckey, 'CANONICAL', chosen_id,
                format('canonical member chosen via %s', chosen_via));

        -- Survivor title normalization (owner direction 2026-12-10): the
        -- canonical still decorated means the group had no clean-title
        -- member; rename it to the stripped studio title, display form.
        IF $APPLY = 1 THEN
            UPDATE release r
               SET title = melodee_canonical_release_key(r.title),
                   title_key = melodee_canonical_release_key(r.title_key),
                   revision = r.revision + 1,
                   updated_at = now()
              WHERE r.id = chosen_id
                AND r.title_key <> r.canonical_title_key
                AND melodee_canonical_release_key(r.title) <> r.title
                AND NOT EXISTS (
                    SELECT 1 FROM release_field_lock l
                     WHERE l.release_id = r.id AND l.field = 'title'
                       AND l.released_at IS NULL);
            GET DIAGNOSTICS normalized_n = ROW_COUNT;
            IF normalized_n = 1 THEN
                INSERT INTO fold_plan (group_key, action, release_id, detail)
                VALUES (g.ckey, 'NORMALIZED', chosen_id,
                        'survivor renamed to the stripped studio title');
                INSERT INTO operations_audit (actor, action, target, detail)
                SELECT 'system',
                       'release.title_normalized',
                       cr.public_id::text,
                       format('normalized decorated title to the studio title %s (ADR-0058)', cr.title)
                  FROM release cr
                 WHERE cr.id = chosen_id;
            ELSIF EXISTS (
                SELECT 1 FROM release r2
                 WHERE r2.id = chosen_id
                   AND r2.title_key <> r2.canonical_title_key)
            THEN
                INSERT INTO fold_plan (group_key, action, release_id, detail)
                VALUES (g.ckey, 'NORMALIZE-SKIPPED', chosen_id,
                        'decorated title kept: active editorial title lock');
            END IF;
        ELSE
            IF EXISTS (
                SELECT 1 FROM release r2
                 WHERE r2.id = chosen_id
                   AND r2.title_key <> r2.canonical_title_key
                   AND melodee_canonical_release_key(r2.title) <> r2.title)
            THEN
                INSERT INTO fold_plan (group_key, action, release_id, detail)
                SELECT g.ckey, 'WOULD-NORMALIZE', chosen_id,
                       format('rename %s -> %s', r3.title, melodee_canonical_release_key(r3.title))
                  FROM release r3
                 WHERE r3.id = chosen_id;
            END IF;
        END IF;

        FOR member IN
            SELECT unnest(g.ids) AS id
        LOOP
            CONTINUE WHEN member.id = chosen_id;

            -- Re-home tracks the canonical release does not already have.
            WITH unmatched AS (
                SELECT rm.id AS mem_id,
                       rm.disc_number,
                       rm.position
                  FROM release_membership rm
                  JOIN track tl ON tl.id = rm.track_id
                 WHERE rm.release_id = member.id
                   AND NOT EXISTS (
                       SELECT 1
                         FROM release_membership rc
                         JOIN track tc ON tc.id = rc.track_id
                        WHERE rc.release_id = chosen_id
                          AND tc.title_key = tl.title_key)
            ),
            numbered AS (
                SELECT u.mem_id,
                       (SELECT COALESCE(MAX(rc.position), 0)
                          FROM release_membership rc
                         WHERE rc.release_id = chosen_id
                           AND rc.disc_number = u.disc_number)
                       + row_number() OVER (PARTITION BY u.disc_number ORDER BY u.position) AS new_pos
                  FROM unmatched u
            )
            UPDATE release_membership rm
               SET release_id = chosen_id,
                   position = n.new_pos,
                   is_addition = TRUE
              FROM numbered n
             WHERE rm.id = n.mem_id;
            GET DIAGNOSTICS rehome_n = ROW_COUNT;

            -- Report-only: matched tracks, and the ones where the loser holds
            -- strictly better audio (replace candidates for the pipeline).
            SELECT count(*),
                   count(*) FILTER (
                     WHERE melodee_asset_quality_score(al.media_format, al.bitrate_kbps, al.sample_rate_hz, al.source_lineage)
                         > melodee_asset_quality_score(ac.media_format, ac.bitrate_kbps, ac.sample_rate_hz, ac.source_lineage)
                   )
              INTO kept_n, repl_n
              FROM release_membership rl
              JOIN track tl ON tl.id = rl.track_id
              LEFT JOIN media_asset al ON al.id = tl.preferred_asset_id
              JOIN release_membership rc ON rc.release_id = chosen_id
              JOIN track tc ON tc.id = rc.track_id AND tc.title_key = tl.title_key
              LEFT JOIN media_asset ac ON ac.id = tc.preferred_asset_id
             WHERE rl.release_id = member.id;

            INSERT INTO fold_plan (group_key, action, release_id, detail)
            VALUES (g.ckey, 'PLAN', member.id,
                    format('rehome=%s kept_matched=%s replace_candidates=%s',
                           rehome_n, kept_n, repl_n));

            -- F-07(b): the loser's better audio must not disappear into a
            -- retired release. This report cannot re-parent a media asset
            -- across Tracks (PREFERRED_ASSET_SAME_TRACK; that is the Track
            -- merge/correction service's job), so emit one machine-readable
            -- action row per replacement candidate in addition to the count.
            INSERT INTO fold_plan (group_key, action, release_id, detail)
            SELECT g.ckey,
                   'REPLACE-CANDIDATE',
                   member.id,
                   format('canonical_track=%s loser_track=%s loser_asset=%s canonical_asset=%s loser_quality=%s canonical_quality=%s',
                          tc.public_id,
                          tl.public_id,
                          coalesce(al.public_id::text, 'none'),
                          coalesce(ac.public_id::text, 'none'),
                          melodee_asset_quality_score(al.media_format, al.bitrate_kbps, al.sample_rate_hz, al.source_lineage),
                          melodee_asset_quality_score(ac.media_format, ac.bitrate_kbps, ac.sample_rate_hz, ac.source_lineage))
              FROM release_membership rl
              JOIN track tl ON tl.id = rl.track_id
              LEFT JOIN media_asset al ON al.id = tl.preferred_asset_id
              JOIN release_membership rc ON rc.release_id = chosen_id
              JOIN track tc ON tc.id = rc.track_id AND tc.title_key = tl.title_key
              LEFT JOIN media_asset ac ON ac.id = tc.preferred_asset_id
             WHERE rl.release_id = member.id
               AND al.id IS NOT NULL
               AND melodee_asset_quality_score(al.media_format, al.bitrate_kbps, al.sample_rate_hz, al.source_lineage)
                   > melodee_asset_quality_score(ac.media_format, ac.bitrate_kbps, ac.sample_rate_hz, ac.source_lineage);

            IF $APPLY = 1 THEN
                -- Retire the loser (never delete) and audit the fold.
                UPDATE release
                   SET retired_at = now(), updated_at = now()
                 WHERE id = member.id AND retired_at IS NULL;

                INSERT INTO operations_audit (actor, action, target, detail)
                SELECT 'system',
                       'release.folded',
                       cr.public_id::text,
                       format('folded release %s (id %s, year %s) into canonical %s (id %s): %s tracks re-homed, %s matched kept, %s replace candidates (see REPLACE-CANDIDATE plan rows; execute preferred-audio correction via the Track merge/correction API)',
                              mr.title, mr.id, mr.original_year, cr.title, cr.id,
                              rehome_n, kept_n, repl_n)
                  FROM release mr, release cr
                 WHERE mr.id = member.id AND cr.id = chosen_id;
            END IF;

            INSERT INTO fold_plan (group_key, action, release_id, detail)
            VALUES (g.ckey,
                    CASE WHEN $APPLY = 1 THEN 'RETIRED' ELSE 'WOULD-RETIRE' END,
                    member.id, format('loser release %s', member.id));
        END LOOP;
    END LOOP;
END;
\$fold\$;

DO \$reissue\$
DECLARE
    g           record;
    member      record;
    canonical_id bigint;
    rehome_n    int;
    kept_n      int;
    repl_n      int;
BEGIN
    FOR g IN
        SELECT r.canonical_title_key AS tkey,
               r.main_artist_id AS aid,
               r.release_kind AS kind,
               (array_agg(r.id ORDER BY r.original_year, r.id))[1] AS canon
          FROM release r
         WHERE r.retired_at IS NULL
         GROUP BY r.canonical_title_key, r.main_artist_id, r.release_kind
        HAVING count(*) > 1 AND count(DISTINCT r.original_year) > 1
         ORDER BY r.canonical_title_key
    LOOP
        canonical_id := g.canon;
        INSERT INTO fold_plan (group_key, action, release_id, detail)
        VALUES (g.tkey, 'REISSUE-GROUP', NULL,
                format('artist=%s | kind=%s | canonical=%s (earliest original year)',
                       g.aid, g.kind, canonical_id));

        FOR member IN
            SELECT r2.id
              FROM release r2
             WHERE r2.retired_at IS NULL
               AND r2.canonical_title_key = g.tkey
               AND r2.main_artist_id = g.aid
               AND r2.release_kind = g.kind
             ORDER BY r2.original_year, r2.id
        LOOP
            CONTINUE WHEN member.id = canonical_id;

            -- Append the reissue's tracks the canonical does not already have.
            WITH unmatched AS (
                SELECT rm.id AS mem_id,
                       rm.disc_number,
                       rm.position
                  FROM release_membership rm
                  JOIN track tl ON tl.id = rm.track_id
                 WHERE rm.release_id = member.id
                   AND NOT EXISTS (
                       SELECT 1
                         FROM release_membership rc
                         JOIN track tc ON tc.id = rc.track_id
                        WHERE rc.release_id = canonical_id
                          AND tc.title_key = tl.title_key)
            ),
            numbered AS (
                SELECT u.mem_id,
                       (SELECT COALESCE(MAX(rc.position), 0)
                          FROM release_membership rc
                         WHERE rc.release_id = canonical_id
                           AND rc.disc_number = u.disc_number)
                       + row_number() OVER (PARTITION BY u.disc_number ORDER BY u.position) AS new_pos
                  FROM unmatched u
            )
            UPDATE release_membership rm
               SET release_id = canonical_id,
                   position = n.new_pos,
                   is_addition = TRUE
              FROM numbered n
             WHERE rm.id = n.mem_id;
            GET DIAGNOSTICS rehome_n = ROW_COUNT;

            SELECT count(*),
                   count(*) FILTER (
                     WHERE melodee_asset_quality_score(al.media_format, al.bitrate_kbps, al.sample_rate_hz, al.source_lineage)
                         > melodee_asset_quality_score(ac.media_format, ac.bitrate_kbps, ac.sample_rate_hz, ac.source_lineage)
                   )
              INTO kept_n, repl_n
              FROM release_membership rl
              JOIN track tl ON tl.id = rl.track_id
              LEFT JOIN media_asset al ON al.id = tl.preferred_asset_id
              JOIN release_membership rc ON rc.release_id = canonical_id
              JOIN track tc ON tc.id = rc.track_id AND tc.title_key = tl.title_key
              LEFT JOIN media_asset ac ON ac.id = tc.preferred_asset_id
             WHERE rl.release_id = member.id;

            INSERT INTO fold_plan (group_key, action, release_id, detail)
            VALUES (g.tkey, 'PLAN', member.id,
                    format('rehome=%s kept_matched=%s replace_candidates=%s',
                           rehome_n, kept_n, repl_n));

            -- F-07(b): the loser's better audio must not disappear into a
            -- retired release. This report cannot re-parent a media asset
            -- across Tracks (PREFERRED_ASSET_SAME_TRACK; that is the Track
            -- merge/correction service's job), so emit one machine-readable
            -- action row per replacement candidate in addition to the count.
            INSERT INTO fold_plan (group_key, action, release_id, detail)
            SELECT g.tkey,
                   'REPLACE-CANDIDATE',
                   member.id,
                   format('canonical_track=%s loser_track=%s loser_asset=%s canonical_asset=%s loser_quality=%s canonical_quality=%s',
                          tc.public_id,
                          tl.public_id,
                          coalesce(al.public_id::text, 'none'),
                          coalesce(ac.public_id::text, 'none'),
                          melodee_asset_quality_score(al.media_format, al.bitrate_kbps, al.sample_rate_hz, al.source_lineage),
                          melodee_asset_quality_score(ac.media_format, ac.bitrate_kbps, ac.sample_rate_hz, ac.source_lineage))
              FROM release_membership rl
              JOIN track tl ON tl.id = rl.track_id
              LEFT JOIN media_asset al ON al.id = tl.preferred_asset_id
              JOIN release_membership rc ON rc.release_id = canonical_id
              JOIN track tc ON tc.id = rc.track_id AND tc.title_key = tl.title_key
              LEFT JOIN media_asset ac ON ac.id = tc.preferred_asset_id
             WHERE rl.release_id = member.id
               AND al.id IS NOT NULL
               AND melodee_asset_quality_score(al.media_format, al.bitrate_kbps, al.sample_rate_hz, al.source_lineage)
                   > melodee_asset_quality_score(ac.media_format, ac.bitrate_kbps, ac.sample_rate_hz, ac.source_lineage);

            IF $APPLY = 1 THEN
                UPDATE release
                   SET retired_at = now(), updated_at = now()
                 WHERE id = member.id AND retired_at IS NULL;

                INSERT INTO operations_audit (actor, action, target, detail)
                SELECT 'system',
                       'release.reissue_folded',
                       cr.public_id::text,
                       format('folded reissue %s (id %s, year %s) into original %s (id %s, year %s): %s tracks appended, %s matched kept, %s replace candidates (see REPLACE-CANDIDATE plan rows; execute preferred-audio correction via the Track merge/correction API)',
                              mr.title, mr.id, mr.original_year, cr.title, cr.id, cr.original_year,
                              rehome_n, kept_n, repl_n)
                  FROM release mr, release cr
                 WHERE mr.id = member.id AND cr.id = canonical_id;
            END IF;

            INSERT INTO fold_plan (group_key, action, release_id, detail)
            VALUES (g.tkey,
                    CASE WHEN $APPLY = 1 THEN 'RETIRED' ELSE 'WOULD-RETIRE' END,
                    member.id, format('reissue release %s', member.id));
        END LOOP;
    END LOOP;
END;
\$reissue\$;

SELECT format('%-18s %-28s %s', action, coalesce(group_key, ''), coalesce(detail, ''))
FROM fold_plan
ORDER BY seq;
"

log "mode: $([ "$APPLY" = 1 ] && echo APPLY || echo DRY-RUN)"

docker run --rm -e PGPASSWORD="$MeloDEE_OWNER_PW" "$PSQL_IMAGE" \
  psql -h "$PSQL_HOST" -U "$PSQL_USER" -d "$PSQL_DB" \
    -v ON_ERROR_STOP=1 -tA -c "$SQL" 2>&1 | tee -a "$LOG"

if [ "$APPLY" = 1 ]; then
  log "apply finished; re-run without --apply to verify the catalog is now fold-free"
else
  log "dry-run finished; re-run with --apply to execute"
fi