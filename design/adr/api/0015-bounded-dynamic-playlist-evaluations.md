# ADR 0015 — Bounded dynamic playlist evaluation sessions

Status: Proposed — 2026-12-05; owner acceptance pending.
Refines: [ADR 0005](0005-query-and-user-state.md),
[ADR 0002](0002-headless-services-and-storage-boundary.md) and
[ADR 0006](0006-operations-and-delivery.md).
Depends on: proposed [ADR 0014](0014-dynamic-playlist-definitions-and-authority.md).

## Context

The current evaluator uses title-key pagination. Re-running random SQL for every
page would repeat or omit Tracks, especially while preferences or catalog data
change. A source query with many Release memberships must not give a canonical
Track more chances to be selected. Compatibility adapters and snapshot export
also need the same server-owned evaluation policy.

The product requires stable random traversal, bounded resources, privacy and
distinct definition and snapshot exports. A broker, second database or
unbounded per-user catalog copy is unnecessary.

## Decision

1. Add a playlist application service shared by native HTTP, compatibility
   adapters and export. Authorization, query scope, exclusions and result
   policy are applied in that service. Adapters do not implement MQL.
2. Materialize an ordered, bounded evaluation in normalized PostgreSQL
   metadata rows. A header records caller, saved definition/revision or draft
   digest, policy, mode, timestamps, state and privacy epoch. Items record
   ordinal, occurrence UUID, canonical Track UUID/reference, captured title
   and duration. No audio, artwork, opaque binary payload or serialized
   uploaded document is stored.
3. Evaluate under one repeatable-read snapshot. Deduplicate canonical Tracks
   before sorting and limiting. Select at most maxTracks plus one candidate;
   retain maxTracks and expose hasMoreMatches rather than running an
   unbounded exact count. Freeze membership and order for the session.
4. For random order, generate a server-owned 128-bit seed and sort by
   PostgreSQL md5(seed || canonical Track UUID text), then Track UUID. Bind
   the seed as a value. This is a reproducible shuffle key, not a security
   primitive. Do not send a seed to clients or implement custom cryptography.
   Other sort expressions and tie-breakers are fixed in the plan.
5. Sessions have a fixed 15-minute lifetime, including build time. Retain at
   most five live sessions per account and 200 globally, each with at most
   1,000 items. Reserve capacity transactionally before expensive execution;
   release the short budget lock before evaluating. Stored headers, including
   expired ones, are hard-limited to ten per account and 400 globally.
   Expired data cannot be used; admission and the existing Cleanup handler
   reclaim it in bounded batches. Never evict an unexpired session silently.
6. Limit a candidate SQL statement to three seconds, a build to five seconds,
   and a page read to one second. Transaction rollback and lease expiry
   release failed builds. Saturation is a retryable error, never a partial
   success. Runtime cancellation must stop the database operation.
7. Recheck session ownership, effective access, active/retired state, saved
   revision, expiry and relevant privacy epoch on every page and export.
   A definition edit, inactivation or retirement invalidates its saved
   sessions. A consent withdrawal invalidates community-dependent sessions.
   Personal preference changes alone leave an existing snapshot stable.
8. Preserve unavailable or retired Track occurrences with available=false.
   If canonical correction redirects or merges selected Track identities,
   invalidate the session with evaluation_catalog_changed rather than
   introducing duplicates or silently changing the order. New evaluations
   use the corrected identities.
9. Evaluation mode is explicit or automatic. Explicit is the default,
   including compatibility playlist reads. Automatic applies existing
   dislike and genre-exclusion policy before selection, and fails explicitly
   when autoplay is disabled. Random ordering alone does not imply automatic
   exclusions. Responses describe the applied mode and policy.
10. All evaluation and export responses use private, no-store caching. No
    cross-account result cache or anonymous dynamic share is introduced.
    Deleting an evaluation is idempotent for its owner. Optional idempotency
    keys make repeated build requests reuse one session during its lifetime.
11. Source-bound operations acquire locks in privacy-epoch, saved-playlist,
    evaluation-header order; never hold a header while waiting for its source
    row. Budget reservation is a separate short transaction. This keeps
    evaluation construction compatible with definition-write invalidation.
    Draft headers retain management scope so later reads recheck authority.

## Consequences

Snapshot membership survives process restart while remaining bounded. There is
no need to retain a transaction or database snapshot between page requests.
Clients can build complete queues and explicit static exports from one session.
This proposal intentionally retains the legacy evaluation path described in
[ADR 0013](0013-mql-engine-as-built.md) for definitions that have not adopted a
result policy; that proposed reconstruction is not superseded or rewritten.

The [implementation plan](../../prompts/DYNAMIC-PLAYLIST-IMPLEMENTATION.md)
specifies tables, locking, cursors, compatibility behavior, failure codes,
performance budgets and tests for A16–A17 and A21.
