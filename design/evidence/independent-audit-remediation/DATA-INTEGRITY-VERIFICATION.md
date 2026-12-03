# Data-integrity verification

## Canonical Track versus physical media identity (DATA-02)

- Migration `0075_shared_media_identity.sql` changes the asset uniqueness rule
  from global `(algorithm,digest)` to per-Track
  `(track_id,algorithm,digest)` and removes the global object-path uniqueness on
  `asset_location`. Existing asset/location rows are preserved.
- Ingestion now loads every digest owner and compares normalized title and the
  exact primary-Artist set before reusing a Track. A mismatch records an
  `ingest.identity_conflict` review; it never attaches the source to the first
  owner. If an operator resolves that review, re-ingestion creates a
  `TrackTarget::ReviewedDistinct` Track that references the same verified object.
- Reclamation and moves are reference-aware: an object referenced by another
  non-reclaimed asset is not deleted, and storage totals count distinct objects
  rather than summing per-association byte sizes.
- Regression evidence:
  - `ingest::exact_bytes_with_conflicting_semantics_review_then_share_bytes_as_distinct_tracks`
    (conflict → review → resolved distinct Track, two digest owners, same bytes).
  - `database::exact_bytes_can_back_distinct_reviewed_tracks_with_independent_state`
    (two asset rows, independent preferred assets, same digest).
  - `database::storage_locations_are_relative_shareable_and_advance_forward_only`.
- Equivalent recordings still converge: title + exact primary Artist set is the
  canonical identity. Featured-Artist differences do not split identity; live /
  remix / alternate titles differ and therefore do not collapse.

## Ingestion optimization (DATA-11)

- Production counters record discovery scans, tag probes, media probes, full
  decodes, decode skips, fingerprint captures, hash operations/bytes, existing
  object checks, publications, exact reuse and conflict reviews.
- Exact-byte reuse skips decode/publication only after the semantic check; a
  source whose cached facts no longer match is fully re-inspected. A corrupt or
  truncated source is still rejected by the media boundary.
- **Executed instrumentation:** `scripts/reimport_probe.py` runs the real
  pipeline against a disposable PostgreSQL cluster and storage volume with
  logging `ffmpeg`/`ffprobe`/`fpcalc` shims on `PATH`. Application work counters
  and actual child-process invocations agree for every scenario:

  | Scenario | Decodes | Decode skips | Probes | Fingerprints | Hashes | Publications | Exact reuse | Conflict |
  | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
  | Initial ingestion | 1 | 0 | 1 | 1 | 1 | 1 | 0 | 0 |
  | Equivalent exact-byte reimport | 0 | 1 | 1 | 0 | 1 | 0 | 1 | 0 |
  | Shared-byte conflict | 0 | 1 | 1 | 0 | 1 | 0 | 0 | 1 |
  | Approved conflict resolution | 0 | 1 | 1 | 1 | 1 | 0 | 0 | 0 |
  | Subsequent equivalent reimport | 0 | 1 | 1 | 0 | 1 | 0 | 1 | 0 |
  | Retagged media | 1 | 0 | 1 | 1 | 1 | 1 | 0 | 0 |
  | Modified media | 1 | 0 | 1 | 1 | 1 | 1 | 0 | 0 |

  Exact reimports still hash the full source (`bytesHashed` equals the file
  size) and probe metadata, skip audio decode and all `ffmpeg`/`fpcalc` calls,
  and do not republish the object. Retagged/modified bytes are fully decoded and
  published. The approved distinct recording creates its own asset row but
  reuses the verified physical object. Every referenced object was re-hashed from
  disk and matched the database digest and size; both canonical Tracks share one
  physical object. Evidence:
  [`data11-reimport-activity.json`](../data11-reimport-activity.json).

## Worker attempt fencing (DATA-08)

- `commit_track` fenced the primary catalog transaction before this change.
  `ensure_membership` is now equally fenced, and post-commit quality/genre/
  milestone writes re-check the durable fence; a stale attempt cannot add a
  membership or auxiliary effect.
- A handler that returns `Succeeded` during the cancellation grace window is
  recorded as `succeeded_deferred_cancellation`; the previous implementation
  overwrote it with a timeout/retry.
- **Idle-supervisor defect found and fixed:** with one long-running attempt and
  idle slots, `run_worker` immediately refilled empty slots after each no-work
  completion. An idle composed API committed 24,040 transactions in three
  seconds and pinned a CPU core. The supervisor now backs off before refilling a
  slot that found no work. The same measurement then showed 0.07% CPU and six
  idle PostgreSQL connections. Regression:
  `database::idle_supervisor_backs_off_while_one_slot_stays_busy`.
- **Composed lease/crash windows:** advancing the durable owner epoch during
  normalization, and crashing the API while it held the lease, produced no stale
  catalog effect; the restarted/replacement attempt committed exactly one
  verified Track and object. Evidence:
  [`data17-fault-windows.json`](../data17-fault-windows.json).
- Tests: stale membership fence; grace-window success; existing stale-attempt
  catalog test; idle-backoff regression.

## Composed filesystem failure windows (DATA-17)

`scripts/fault_windows.py` injects failures into the real composed candidate
(API container, PostgreSQL, nginx edge and host-mounted volumes), then verifies
database references, physical objects and media hashes before restoring the
environment. Executed windows: read-only object shard after staging and before
the atomic rename; a database trigger that fails the catalog commit after
publication; ownership-epoch loss during normalization; API crash and
replacement-worker publication; read-only target shard during a cross-volume
copy; read-only source shard during reclamation; a terminated database backend
during quarantine; cancellation at a per-Track boundary; removal of the storage
identity marker; and replacement of the mounted library with an empty directory.

Two genuine defects were demonstrated and corrected:

- A retired generation left by an interrupted reclamation was never reclaimed by
  a later successful move. `storage_lifecycle::reclaim_retired` now finishes
  reference-aware cleanup for every retired, unreclaimed generation, leaves
  shared or currently referenced objects in place, and marks those rows without
  unlinking.
- A retried move to the same volume reused the content-addressed object in place
  but then unlinked the old generation's path, deleting the object the new
  generation still referenced. `move_asset` now detects the same
  volume+relative-path object and marks the old generation reclaimed without
  unlinking it.

All ten windows and their recoveries pass. No referenced media was lost or
corrupted, stale attempts committed nothing, the replacement object stayed
byte-identical, and missing identity/mounts never redirected writes into an
unintended directory. Evidence:
[`data17-fault-windows.json`](../data17-fault-windows.json).

## Atomic one-time credentials (SEC-16)

- Recovery, device token, magic-link sign-in, passkey sign-in and invitation
  acceptance consume the credential, perform required revocation and issue the
  grant in one PostgreSQL transaction. Failures roll back consumption, so a
  disabled account cannot consume a credential and an ambiguous commit cannot
  mint two grants.
- Tests: rollback for recovery and device, concurrent recovery redemption
  (exactly one 200 and one 401, exactly one new family), existing purpose-binding
  and replay suites.

## Retired authentication contacts (SEC-30, SEC-31)

- Retired contacts are excluded from usable-path counts, notification selection,
  admin account summaries, invitation sign-in readiness, bootstrap readiness and
  identity-unlink/passkey-revoke safety counts.
- Last-usable-path enforcement is serialized across contact retirement, identity
  unlinking and passkey revocation with a per-account advisory lock.
- Tests: retired-contact exclusion, retired-only bootstrap, concurrent removal
  (exactly one succeeds), sole-passkey refusal.

## Whole-state export (DATA-25)

- Export streams the complete document through a bounded producer/consumer
  channel inside a repeatable-read, read-only transaction. A slow or
  disconnected client applies backpressure, the producer stops, the transaction
  rolls back and the database connection is released.
- Per-query `LIMIT 200001` bounds an individual result set and the document is
  rejected above 200,000 rows before serialization.
- **Executed composed probe** (`scripts/export_cancel_probe.py`) through the real
  HTTPS edge and API container over 200,000 synthetic Tracks: a complete export
  of 29,625,429 bytes with a verified digest; a slow client (2.8 s); three abrupt
  disconnects after 32 KiB; repeated partial exports; and a fresh complete export
  afterwards. Favorites exported during concurrent writes matched the start
  snapshot exactly, and a fresh export included the persisted write. API RSS
  stayed below 19 MiB, file descriptors at 16, PostgreSQL connections at 6, and
  idling transactions at 0; resources returned to the baseline range within
  3.4 s of a documented 60 s bound. Evidence:
  [`data25-export-cancellation.json`](../data25-export-cancellation.json).
