#!/usr/bin/env bash
# ADR-0058 catalog-wide studio-title normalization (owner direction
# 2026-12-10: "I want the original studio name. the only thing I want from
# 'deluxe' or any re-issue/re-master is the update quality tracks and the
# additional tracks included in the re-issue/re-master appended to the
# original release.").
#
#   normalize-studio-titles.sh          dry-run: report the renames only
#   normalize-studio-titles.sh --apply  execute the renames
#
# Renames every active release whose title still carries edition decoration
# (title_key differs from its canonical key) to the stripped studio title in
# display form, preserving case. An active editorial `title` lock suppresses
# the rename and is reported instead. Every rename is audited
# (release.title_normalized) and bumps the release revision.
#
# Idempotent: a renamed release is no longer decorated, so a second run is a
# no-op. Retired releases are never touched. The whole pass runs in one
# transaction.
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

LOG=/home/melodee/normalize-titles.log
PSQL_IMAGE=docker.io/library/postgres:18-alpine
PSQL_HOST=pgsql.home.arpa
PSQL_USER=melodee_cma
PSQL_DB=melodee_cma

log() { printf '[%s] %s\n' "$(date -u +%H:%M:%S)" "$*" | tee -a "$LOG"; }

SQL="
CREATE TEMP TABLE norm_plan (
  seq int GENERATED ALWAYS AS IDENTITY,
  action text,
  release_id bigint,
  detail text
) ON COMMIT PRESERVE ROWS;

DO \$norm\$
DECLARE
    r            record;
    clean_title  text;
    locked       boolean;
BEGIN
    FOR r IN
        SELECT rel.id,
               rel.public_id,
               rel.title,
               melodee_canonical_release_key(rel.title) AS clean
          FROM release rel
         WHERE rel.retired_at IS NULL
           AND rel.title_key <> rel.canonical_title_key
         ORDER BY rel.id
    LOOP
        clean_title := r.clean;
        locked := EXISTS (
            SELECT 1 FROM release_field_lock l
             WHERE l.release_id = r.id AND l.field = 'title'
               AND l.released_at IS NULL);

        IF locked THEN
            INSERT INTO norm_plan (action, release_id, detail)
            VALUES ('SKIPPED-LOCKED', r.id,
                    format('%s (active editorial title lock)', r.title));
            CONTINUE;
        END IF;

        -- A fully decorative title keeps its key (the canonical function
        -- returns the input unchanged), so nothing is renamed.
        IF clean_title = r.title THEN
            CONTINUE;
        END IF;

        IF $APPLY = 1 THEN
            UPDATE release
               SET title = clean_title,
                   title_key = melodee_canonical_release_key(title_key),
                   revision = revision + 1,
                   updated_at = now()
             WHERE id = r.id;

            INSERT INTO operations_audit (actor, action, target, detail)
            VALUES ('system', 'release.title_normalized', r.public_id::text,
                    format('renamed %s -> %s (studio-title direction, ADR-0058)',
                           r.title, clean_title));

            INSERT INTO norm_plan (action, release_id, detail)
            VALUES ('RENAMED', r.id, format('%s -> %s', r.title, clean_title));
        ELSE
            INSERT INTO norm_plan (action, release_id, detail)
            VALUES ('WOULD-RENAME', r.id, format('%s -> %s', r.title, clean_title));
        END IF;
    END LOOP;
END;
\$norm\$;

SELECT format('%-15s %s', action, detail) FROM norm_plan ORDER BY seq;
"

log "mode: $([ "$APPLY" = 1 ] && echo APPLY || echo DRY-RUN)"

docker run --rm -e PGPASSWORD="$MeloDEE_OWNER_PW" "$PSQL_IMAGE" \
  psql -h "$PSQL_HOST" -U "$PSQL_USER" -d "$PSQL_DB" \
    -v ON_ERROR_STOP=1 -tA -c "$SQL" 2>&1 | tee -a "$LOG"

if [ "$APPLY" = 1 ]; then
  log "apply finished; re-run without --apply to verify no decorated titles remain (locks aside)"
else
  log "dry-run finished; re-run with --apply to execute"
fi