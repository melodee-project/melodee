# Real-library migration and cutover runbook (owner-operated)

**Status:** preparation only. S6-04 (applying a real historical import) and S6-05
(production cutover) remain **HOLD** and require separate explicit owner
authorization. This runbook does not authorize those operations.

Automated synthetic evidence already exists: the S4 vertical proof
(`tests/api_v1.rs::s4_vertical_proof_preserves_listener_state_across_releases_import_and_replacement`),
the portability tests, the genre/logic drift tests, the disposable backup/restore
rehearsal (`scripts/backup_restore_test.py`, 29 compared rows) and the migration
preflight command. The steps below exercise the same behavior on a **copy** of a real
library; they do not replace the external qualification ledger.

## 1. Prepare

1. Take an off-host PostgreSQL backup and snapshot every Storage Volume; record
   digests and restore keys. Do not proceed without a tested restore.
2. Provision an isolated target (host/VM) with the candidate image, empty
   PostgreSQL, and copies of the media volumes. Never point at production.
3. Verify `/readyz`, `melodee-api migrate --check --require-current`, and the
   schema preflight report.
4. Bootstrap the installation (`melodee-api bootstrap`), complete the challenge and
   enroll at least two administrator authentication paths.

## 2. Source inventory

1. Record source namespace/instance, schema/version, content digest and counts for
   favorites, ratings, dislikes, summaries, playlists, listening history and account
   mappings.
2. Export using the accepted `melodee-user-state/1` document or a supported
   historical equivalent. Keep the export out of the repository and logs.
3. Validate the document; a digest or schema mismatch stops the run.

## 3. Canonical reconciliation

1. Ingest the media copy and let duplicate review finish.
2. Preview the user-state import (`POST /api/v1/user-state/import/preview`); archive
   the preview digest and per-item decisions.
3. Review every unresolved reference and conflict. Resolve legacy duplicate
   identities before apply; do not force a merge from title/score alone.
4. Confirm local newer ratings/unlikes/playlist edits are never overwritten.
5. Run the backup/restore rehearsal against this catalog and verify ranged playback.

## 4. Apply (authorization required)

Apply only with explicit S6-04 authorization, in bounded batches, resuming after an
interruption via the `ImportState` job. Verify:

* favorites/ratings/dislikes match the reviewed plan;
* static/concert playlist occurrences (including repeats) survive;
* dated listening events remain distinct from historical summaries;
* unresolved records remain reviewable and idempotent replays create no duplicates.

## 5. Verify and cut over (authorization required)

1. Compare reports/charts and spot-check representative Tracks across multiple
   Releases and remasters.
2. Verify native, OpenSubsonic and Jellyfin playback, favorites, ratings, scrobble
   and playlist behavior on the target.
3. Record every unresolved item and the exact rollback point. Keep the legacy source
   read-only until the owner signs off.
4. Only then plan S6-05; a binary rollback does not roll back the database schema, so
   the documented restore point is the rollback mechanism.

## Stop conditions

Any of the following stops the run and preserves evidence: unverified backup, schema
or digest mismatch, unresolved merge that would destroy identity, missing volume,
unbounded apply, duplicated events, overwritten newer local state, or any request to
skip the preflight or bypass review.
