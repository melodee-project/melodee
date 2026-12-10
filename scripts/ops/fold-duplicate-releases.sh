#!/usr/bin/env bash
# ADR-0058 retro fold: resolve existing duplicate release groups (same
# canonical title key, main Artist, release kind and original year) by
# re-homing tracks into the canonical member and retiring the losers.
#
#   fold-duplicate-releases.sh          dry-run: report the plan only
#   fold-duplicate-releases.sh --apply  execute the plan
#
# Canonical member rule (owner-approved): the earliest-ingested member wins
# unless another member has strictly higher-quality audio on a majority of its
# title-matched tracks and a higher aggregate quality score.
#
# Scope of this first version:
#   - tracks the canonical release does not already have (by title key) are
#     re-homed as end additions (is_addition, position after the last one);
#   - tracks the canonical release already has are compared on audio quality
#     and reported as replace candidates, but their published assets are NOT
#     swapped here (asset replacement is an ingest-pipeline operation);
#   - losers are retired (never deleted) and every fold is audited in
#     operations_audit (ADR-0058-C02/C03).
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
    g           record;
    member      record;
    baseline_id bigint;
    chosen_id   bigint;
    chosen_via  text;
    rehome_n    int;
    kept_n      int;
    repl_n      int;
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

        -- Earliest-ingested member is the baseline (owner-approved rule).
        baseline_id := g.ids[1];
        chosen_id := baseline_id;
        chosen_via := 'earliest ingested';

        -- Challenger: a member whose title-matched tracks are strictly
        -- higher quality on a majority of matches, with a higher aggregate
        -- score than the baseline.
        SELECT cand.id
          INTO chosen_id
          FROM (
            SELECT m.id,
                   ms.total
              FROM (SELECT unnest(g.ids) AS id) m
              JOIN LATERAL (
                SELECT COALESCE(SUM(melodee_asset_quality_score(
                          a.media_format, a.bitrate_kbps, a.sample_rate_hz)), 0)::bigint AS total
                  FROM release_membership rm
                  JOIN track t ON t.id = rm.track_id
                  LEFT JOIN media_asset a ON a.id = t.preferred_asset_id
                 WHERE rm.release_id = m.id
              ) ms ON TRUE
              JOIN LATERAL (
                SELECT count(*) AS matched,
                       count(*) FILTER (
                         WHERE melodee_asset_quality_score(al.media_format, al.bitrate_kbps, al.sample_rate_hz)
                             > melodee_asset_quality_score(ac.media_format, ac.bitrate_kbps, ac.sample_rate_hz)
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
                 SELECT COALESCE(SUM(melodee_asset_quality_score(
                          a.media_format, a.bitrate_kbps, a.sample_rate_hz)), 0)::bigint
                   FROM release_membership rm
                   JOIN track t ON t.id = rm.track_id
                   LEFT JOIN media_asset a ON a.id = t.preferred_asset_id
                  WHERE rm.release_id = baseline_id)
             ORDER BY ms.total DESC, m.id
             LIMIT 1
          ) cand;
        IF NOT FOUND THEN
            chosen_id := baseline_id;
            chosen_via := 'earliest ingested';
        ELSE
            chosen_via := 'majority-higher-quality challenger';
        END IF;

        INSERT INTO fold_plan (group_key, action, release_id, detail)
        VALUES (g.ckey, 'CANONICAL', chosen_id,
                format('canonical member chosen via %s', chosen_via));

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
                       + row_number() OVER (ORDER BY u.disc_number, u.position) AS new_pos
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
                     WHERE melodee_asset_quality_score(al.media_format, al.bitrate_kbps, al.sample_rate_hz)
                         > melodee_asset_quality_score(ac.media_format, ac.bitrate_kbps, ac.sample_rate_hz)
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

            IF $APPLY = 1 THEN
                -- Retire the loser (never delete) and audit the fold.
                UPDATE release
                   SET retired_at = now(), updated_at = now()
                 WHERE id = member.id AND retired_at IS NULL;

                INSERT INTO operations_audit (actor, action, target, detail)
                SELECT 'system',
                       'release.folded',
                       cr.public_id::text,
                       format('folded release %s (id %s, year %s) into canonical %s (id %s): %s tracks re-homed, %s matched kept, %s replace candidates',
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

SELECT format('%-13s %-28s %s', action, coalesce(group_key, ''), coalesce(detail, ''))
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