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
- `cargo run --bin melodee-api --bin ingest-benchmark` emits the `work` object for
  profile comparison. The benchmark was not re-run at scale in this session, so
  comparative before/after numbers remain part of qualification.

## Worker attempt fencing (DATA-08)

- `commit_track` fenced the primary catalog transaction before this change.
  `ensure_membership` is now equally fenced, and post-commit quality/genre/
  milestone writes re-check the durable fence; a stale attempt cannot add a
  membership or auxiliary effect.
- A handler that returns `Succeeded` during the cancellation grace window is
  recorded as `succeeded_deferred_cancellation`; the previous implementation
  overwrote it with a timeout/retry.
- Tests: stale membership fence; grace-window success; existing stale-attempt
  catalog test.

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

- Export queries now have per-query `LIMIT 200001` and reject a document above
  200,000 rows before serialization, bounding memory for oversized accounts.
- Cancellation/disconnect resource release and a genuinely streaming export were
  **not** implemented; DATA-25 remains partially qualified.
