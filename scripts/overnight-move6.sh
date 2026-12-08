#!/bin/bash
# Overnight full-library migration v6: MOVE the remaining music-old releases
# (bucket/artist/release) into the watcher drop in batches with a drain guard,
# canonicalising legacy artwork names per release. Repeat until drained.
set -u
SRC=/storage/media/music-old
DST=/incoming/complete
WORK=/home/melodee/overnight-batches
LOG=/home/melodee/overnight-move.log
source /home/melodee/.melodee-db-credentials
: "${MeloDEE_OWNER_PW:?database credentials missing}"

psql_q() {
  docker run --rm -e PGPASSWORD="$MeloDEE_OWNER_PW" \
    docker.io/library/postgres@sha256:64c8b0d31e4ab6ea665e8426ea406a94bf52de3c05b3a4a8bf713704eefa9328 \
    psql -h pgsql.home.arpa -U melodee_cma -d melodee_cma -tA -c "$1" 2>>"$LOG"
}
log() { echo "[$(date -u +%H:%M:%S)] $*" | tee -a "$LOG"; }

rename_dir() { # canonicalise legacy artwork names inside one release dir
  local d="$1"
  if [ -e "$d/i-01-Front.jpg" ] && [ ! -e "$d/cover.jpg" ]; then
    mv "$d/i-01-Front.jpg" "$d/cover.jpg" >>"$LOG" 2>&1
  fi
  if [ -e "$d/i-01-Artist.jpg" ] && [ ! -e "$d/artist.jpg" ]; then
    mv "$d/i-01-Artist.jpg" "$d/artist.jpg" >>"$LOG" 2>&1
  fi
}

rename_legacy() { # catch-up pass over everything already in the drop
  local n=0 f d b t
  while IFS= read -r f; do
    d=$(dirname "$f"); b=$(basename "$f")
    case "$b" in
      i-01-Front.jpg) t="$d/cover.jpg" ;;
      i-01-Artist.jpg) t="$d/artist.jpg" ;;
      *) continue ;;
    esac
    if [ ! -e "$t" ]; then
      if mv "$f" "$t" >>"$LOG" 2>&1; then n=$((n+1)); fi
    fi
  done < <(find "$DST" -type f \( -name 'i-01-Front.jpg' -o -name 'i-01-Artist.jpg' \) 2>/dev/null)
  log "rename_legacy: $n renamed"
}

mkdir -p "$WORK"
find "$SRC" -mindepth 3 -maxdepth 3 -type d | sed "s|^$SRC/||" | sort > "$WORK/all-releases.txt"
TOTAL=$(wc -l < "$WORK/all-releases.txt")
rm -f "$WORK"/chunk_*
split -l 500 "$WORK/all-releases.txt" "$WORK/chunk_"
log "v6 starting: $TOTAL releases, $(ls "$WORK"/chunk_* | wc -l) batches of <=500 (music-old tree)"

for chunk in "$WORK"/chunk_*; do
  b=$(basename "$chunk")
  moved=0; skipped=0
  while read -r rel; do
    if [ ! -e "$DST/$rel" ]; then
      stage="$DST/.moving-$(printf '%s' "$rel" | tr '/' '_')"
      if mv "$SRC/$rel" "$stage" >>"$LOG" 2>&1; then
        mkdir -p "$DST/$(dirname "$rel")"
        if mv "$stage" "$DST/$rel" >>"$LOG" 2>&1; then
          moved=$((moved+1))
          rename_dir "$DST/$rel"
        else
          skipped=$((skipped+1)); log "publish FAILED $rel"
        fi
      else
        skipped=$((skipped+1))
      fi
    else
      skipped=$((skipped+1))
    fi
  done < "$chunk"
  log "batch $b moved=$moved skipped=$skipped; draining"
  poll_fails=0
  for _ in $(seq 1 120); do
    q=$(psql_q "select count(*) from job where state in ('queued','running')")
    if ! [[ "$q" =~ ^[0-9]+$ ]]; then
      poll_fails=$((poll_fails+1))
      if [ "$poll_fails" -ge 20 ]; then log "DB polls failing repeatedly; aborting"; exit 1; fi
      sleep 30
      continue
    fi
    if [ "$q" = "0" ]; then
      sleep 60
      q2=$(psql_q "select count(*) from job where state in ('queued','running')")
      [[ "$q2" =~ ^[0-9]+$ ]] && [ "$q2" = "0" ] && break
    else
      sleep 30
    fi
  done
  t=$(psql_q "select (select count(*) from track) || ' tracks / ' || (select count(*) from \"release\") || ' releases'")
  log "batch $b drained; drop=$(ls "$DST" | wc -l); catalog=$t"
  rename_legacy
done
log "ALL BATCHES COMPLETE; drop=$(ls "$DST" | wc -l)"