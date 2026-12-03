# Composed owner-testing rehearsal

Status: **PASS** on a disposable composed stack built from the corrected source
(run id recorded in the result JSON and `SOURCE-IDENTITY.json`). This is local
synthetic evidence, not a production or release qualification.

## What was executed

`scripts/qualification.py prepare` built four local candidate images (API, Admin
UI, Auth UI, CLI) without publishing. `scripts/qualification.py firstrun` created
a unique Compose project/network/database/storage/ports, installed from an empty
database (68 migrations through 0075), registered local storage, bootstrapped the
administrator, signed in through a real synthetic magic link, ingested six
generated Tracks, verified catalog/search/artwork/ranged streaming/duplicate
ingestion, and verified restart persistence — **40/40 checks**.

`scripts/owner_testing_rehearsal.py --run ownerblock5-20261202t1500z` then
drove the owner-facing
blocker journey over the same HTTPS edge:

1. generated a reference Track for Artist Two (to create that canonical Artist);
2. generated one MP3 with no album tag and identical bytes, copied into four
   album directories; release titles come from the directories, so the files stay
   byte-identical;
3. imported First Album → Track A (Artist One), then reassigned Track A's
   canonical primary Artist to Artist Two through the supported credits API;
4. imported the identical bytes as Second Album → explicit
   `ingest.identity_conflict` review, no catalog Track created;
5. resolved the review and re-ran the originating ingest job → approved distinct
   Track B (Artist One), two digest owners for one physical object;
6. imported Third Album → Track B reused, no review, one new membership;
7. re-imported Second Album → reused, no review, membership count unchanged;
8. favourited Tracks A and B independently; both persisted with per-Track
   listener state;
9. streamed Track B by range and in full; bytes matched the source digest;
10. paused the ingest worker, queued and cancelled a job, retried it, resumed the
    worker, and verified the retried equivalent import reused Track B rather than
    duplicating it;
11. restarted the API service, verified favourites and memberships persisted, and
    verified a further equivalent import still converged without review.

## Result

**79/79 checks passed** (exit 0) on run `ownerblock5-20261202t1500z`.

See `OWNER-TESTING-REHEARSAL-result.json` (copied from the disposable run) for the
exact per-check list, run id, Track/digest identities and shared-byte hash. The
first-run log is retained under the disposable run directory
(`dev/qualification/ownerblock5-20261202t1500z/`), which is git-ignored.

The rehearsal uses generated media and disposable services only. It does not
access an owner collection, NAS, existing database or production installation.
