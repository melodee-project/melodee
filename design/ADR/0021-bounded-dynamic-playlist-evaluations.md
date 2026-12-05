---
id: ADR-0021
title: "Bounded dynamic playlist evaluation sessions"
status: Accepted
record_kind: decision
scope: component
components:
  - api
categories:
  - playlists
  - evaluation
  - performance
  - privacy
summary: "Defines materialized bounded evaluation sessions with stable shuffle, strict resource limits, privacy rechecks and deterministic paging."
date_recorded: "2026-12-05"
date_proposed: "2026-12-05"
date_accepted: "2026-12-05"
date_rejected: null
date_superseded: null
decision_authority: "Project owner"
decision_reference: "Owner instruction in session on 2026-12-05: proceed to make the recommended changes on the ADRs needing approval and approve the ones recommended for approval."
status_authority: "Project owner"
status_reference: "Owner instruction in session on 2026-12-05: proceed to make the recommended changes on the ADRs needing approval and approve the ones recommended for approval."
supersedes: []
superseded_by: []
amends: []
amended_by: []
refines:
  - ADR-0008
  - ADR-0011
  - ADR-0012
related_adrs:
  - ADR-0005
  - ADR-0011
  - ADR-0019
  - ADR-0020
  - ADR-0022
  - ADR-0023
legacy_ids:
  - "api/0015"
  - "design/adr/api/0015-bounded-dynamic-playlist-evaluations.md"
qualification: "Accepted on 2026-12-05 under the owner instruction. Implementation, exact tables/limits, cleanup and performance qualification remain separate and must still be completed; no production import, release or migration of the owner's library is authorized."
---

# ADR 0021 — Bounded dynamic playlist evaluation sessions

## 1. Context and problem statement

The current evaluator uses title-key pagination. Re-running random SQL for every
page would repeat or omit Tracks, especially while preferences or catalog data
change. A source query with many Release memberships must not give a canonical
Track more chances to be selected. Compatibility adapters and snapshot export also
need the same server-owned evaluation policy.

The product requires stable random traversal, bounded resources, privacy and
distinct definition and snapshot exports. A broker, second database or unbounded
per-user catalog copy is unnecessary.

The gap is between a definition and a result. [ADR-0011](0011-query-and-user-state.md)
establishes MQL as the definition and preserves intentional repetitions;
[ADR-0020](0020-dynamic-playlist-definitions-and-authority.md) proposes the
lifecycle and result policy; and [ADR-0019](0019-mql-engine-as-built.md) records
the current engine, which evaluates at read time and stores no result snapshots.
Random ordering, bounded result size and stable paging require a materialized
session that none of those records defines.

## 2. Requirements and decision drivers

| Requirement or constraint | Source/reference | Impact on this decision |
|---|---|---|
| Random traversal must be stable across pages | Recorded context in this ADR | A materialized, ordered evaluation is created once per session |
| Re-running random SQL per page repeats or omits Tracks | Recorded context in this ADR | Membership and order are frozen for the session |
| A canonical Track with many Release memberships must not gain selection weight | Recorded context in this ADR | Deduplicate canonical Tracks before sorting and limiting |
| Resources must be bounded | Recorded context and decision in this ADR; [ADR-0012](0012-operations-and-delivery.md) | Session counts, item counts, lifetimes and time budgets are fixed |
| Privacy must hold on every page | Recorded decision in this ADR; [ADR-0020](0020-dynamic-playlist-definitions-and-authority.md) | Ownership, access, state and privacy epoch are rechecked per page and export |
| Compatibility adapters and export must share one policy | Recorded context in this ADR | A shared application service applies authorization and policy |
| Definition and snapshot exports must be distinct | Recorded context in this ADR; [ADR-0023](0023-dynamic-playlist-interchange.md) | Sessions expose ordered occurrences suitable for a static snapshot |
| No broker, second database or unbounded per-user catalog copy | Recorded context in this ADR; [ADR-0008](0008-headless-services-and-storage-boundary.md) | Ordering and budgets use the existing PostgreSQL store |

## 3. Alternatives considered

| Alternative | Advantages | Disadvantages and risks | Disposition |
|---|---|---|---|
| Re-run random SQL on every page | No stored evaluation state | Pages repeat or omit Tracks as data changes; no stable traversal | Rejected |
| Store a per-user catalog copy to make traversal stable | Trivial ordering | Unbounded storage and a second copy of catalog state | Rejected |
| Add a broker or second database for evaluation | Offloads work from PostgreSQL | New operational surface, consistency problems and avoided dependencies | Rejected |
| Return an exact unbounded count with the result | Complete totals | Unbounded work on a large catalog; not compatible with strict time budgets | Rejected: `hasMoreMatches` with `maxTracks + 1` candidates |
| Store an evaluated ordered membership as the definition | Fast reads | Freezes membership and becomes the definition, which ADR-0011 rejects | Rejected: sessions are evaluation artifacts, not definitions |
| Materialized bounded evaluation sessions with frozen order, server-owned shuffle and strict budgets | Stable paging, deterministic results, bounded cost, shared policy | Requires session tables, cleanup and invalidation rules | Selected (accepted 2026-12-05) |

## 4. Decision

The accepted decision is:

1. Add a playlist application service shared by native HTTP, compatibility
   adapters and export. Authorization, query scope, exclusions and result policy
   are applied in that service. Adapters do not implement MQL.
2. Materialize an ordered, bounded evaluation in normalized PostgreSQL metadata
   rows. A header records caller, saved definition/revision or draft digest,
   policy, mode, timestamps, state and privacy epoch. Items record ordinal,
   occurrence UUID, canonical Track UUID/reference, captured title and duration.
   No audio, artwork, opaque binary payload or serialized uploaded document is
   stored.
3. Evaluate under one repeatable-read snapshot. Deduplicate canonical Tracks
   before sorting and limiting. Select at most `maxTracks` plus one candidate;
   retain `maxTracks` and expose `hasMoreMatches` rather than running an unbounded
   exact count. Freeze membership and order for the session.
4. For random order, generate a server-owned 128-bit seed and sort by PostgreSQL
   `md5(seed || canonical Track UUID text)`, then Track UUID. Bind the seed as a
   value. This is a reproducible shuffle key, not a security primitive. Do not
   send a seed to clients or implement custom cryptography. Other sort expressions
   and tie-breakers are fixed in the plan.
5. Sessions have a fixed 15-minute lifetime, including build time. Retain at most
   five live sessions per account and 200 globally, each with at most 1,000 items.
   Reserve capacity transactionally before expensive execution; release the short
   budget lock before evaluating. Stored headers, including expired ones, are
   hard-limited to ten per account and 400 globally. Expired data cannot be used;
   admission and the existing Cleanup handler reclaim it in bounded batches. Never
   evict an unexpired session silently.
6. Limit a candidate SQL statement to three seconds, a build to five seconds, and
   a page read to one second. Transaction rollback and lease expiry release failed
   builds. Saturation is a retryable error, never a partial success. Runtime
   cancellation must stop the database operation.
7. Recheck session ownership, effective access, active/retired state, saved
   revision, expiry and relevant privacy epoch on every page and export. A
   definition edit, inactivation or retirement invalidates its saved sessions. A
   consent withdrawal invalidates community-dependent sessions. Personal
   preference changes alone leave an existing snapshot stable.
8. Preserve unavailable or retired Track occurrences with `available=false`. If
   canonical correction redirects or merges selected Track identities, invalidate
   the session with `evaluation_catalog_changed` rather than introducing
   duplicates or silently changing the order. New evaluations use the corrected
   identities.
9. Evaluation mode is explicit or automatic. Explicit is the default, including
   compatibility playlist reads. Automatic applies existing dislike and
   genre-exclusion policy before selection, and fails explicitly when autoplay is
   disabled. Random ordering alone does not imply automatic exclusions. Responses
   describe the applied mode and policy.
10. All evaluation and export responses use private, no-store caching. No
    cross-account result cache or anonymous dynamic share is introduced. Deleting
    an evaluation is idempotent for its owner. Optional idempotency keys make
    repeated build requests reuse one session during its lifetime.
11. Source-bound operations acquire locks in privacy-epoch, saved-playlist,
    evaluation-header order; never hold a header while waiting for its source row.
    Budget reservation is a separate short transaction. This keeps evaluation
    construction compatible with definition-write invalidation. Draft headers
    retain management scope so later reads recheck authority.

## 5. Rationale

Recorded rationale, from the context: the current evaluator uses title-key
pagination, re-running random SQL for every page would repeat or omit Tracks while
preferences or catalog data change, a source query with many Release memberships
must not give a canonical Track more chances to be selected, and compatibility
adapters and snapshot export need the same server-owned evaluation policy. The
product requires stable random traversal, bounded resources, privacy and distinct
definition and snapshot exports, and a broker, second database or unbounded
per-user catalog copy is unnecessary.

Inferred from the recorded decision text: materializing one ordered evaluation
turns a stateful paging problem into a frozen artifact, so every page sees the same
membership and order; a server-owned seed makes the shuffle reproducible without
pretending to be cryptographic; and per-page rechecks of ownership, state and
privacy epoch are what keep a frozen artifact from outliving a revocation.

## 6. Binding architectural constraints and invariants

These constraints are binding for the accepted decision; implementation and qualification conditions remain mandatory.

| Constraint ID | Required or prohibited behavior | Verification reference |
|---|---|---|
| ADR-0021-C01 | Authorization, query scope, exclusions and result policy MUST be applied in one shared application service used by native HTTP, compatibility adapters and export; adapters MUST NOT implement MQL. | V01 |
| ADR-0021-C02 | Evaluations MUST be materialized as normalized PostgreSQL metadata rows with the recorded header and item fields, and MUST NOT store audio, artwork, opaque binary payloads or serialized uploaded documents. | V02 |
| ADR-0021-C03 | Each evaluation MUST run under one repeatable-read snapshot, deduplicate canonical Tracks before sorting and limiting, select at most `maxTracks` plus one candidate, and expose `hasMoreMatches` instead of an unbounded exact count. | V03 |
| ADR-0021-C04 | Random order MUST use a server-owned 128-bit seed with the recorded deterministic sort, bound as a value; the seed MUST NOT be sent to clients and custom cryptography MUST NOT be implemented. | V04 |
| ADR-0021-C05 | Sessions MUST expire after a fixed 15 minutes including build time, retain at most five live sessions per account and 200 globally with at most 1,000 items each, and hard-limit stored headers to ten per account and 400 globally. | V05 |
| ADR-0021-C06 | Capacity MUST be reserved transactionally before expensive execution and the short budget lock MUST be released before evaluating; an unexpired session MUST NOT be evicted silently. | V05 |
| ADR-0021-C07 | The time budgets MUST be three seconds per candidate SQL statement, five seconds per build and one second per page read; saturation MUST be a retryable error and MUST NOT be reported as partial success. | V06 |
| ADR-0021-C08 | Ownership, effective access, active/retired state, saved revision, expiry and relevant privacy epoch MUST be rechecked on every page and export; definition changes and consent withdrawal MUST invalidate affected sessions. | V07 |
| ADR-0021-C09 | Unavailable or retired Track occurrences MUST be preserved with `available=false`; a catalog redirect or merge of selected identities MUST invalidate the session with `evaluation_catalog_changed`. | V08 |
| ADR-0021-C10 | Explicit evaluation mode MUST be the default; automatic mode MUST apply existing dislike and genre-exclusion policy and MUST fail explicitly when autoplay is disabled. Responses MUST describe the applied mode and policy. | V09 |
| ADR-0021-C11 | Evaluation and export responses MUST use private, no-store caching; no cross-account result cache or anonymous dynamic share may be introduced; deletion MUST be idempotent for the owner. | V10 |
| ADR-0021-C12 | Lock acquisition MUST follow privacy-epoch, saved-playlist, evaluation-header order, and a header MUST NOT be held while waiting for its source row; budget reservation MUST be a separate short transaction. | V06 |
| ADR-0021-C13 | The legacy evaluation path of [ADR-0019](0019-mql-engine-as-built.md) MUST be retained for definitions without a result policy, and the accepted as-built record [ADR-0019](0019-mql-engine-as-built.md) MUST NOT be superseded or rewritten. | V01 |

## 7. Consequences and trade-offs

### Positive consequences

- Snapshot membership survives process restart while remaining bounded.
- There is no need to retain a transaction or database snapshot between page
  requests.
- Clients can build complete queues and explicit static exports from one session.
- Stable paging and deterministic ordering remove duplicates and omissions caused
  by re-evaluation.
- Authorization and policy are applied in one service, so compatibility adapters
  and export cannot drift.

### Negative consequences and risks

- Session state and cleanup become part of the operational surface, including
  expired-row reclamation in bounded batches.
- A frozen snapshot can become stale; the record resolves that by invalidating on
  definition change, consent withdrawal and catalog identity change, and by
  marking unavailable occurrences rather than silently reordering.
- Strict budgets make saturation a retryable failure, so clients must handle it
  rather than expect an unbounded result.
- The design intentionally retains the legacy evaluation path, so two evaluation
  paths coexist until definitions adopt a result policy.
- The accepted decision adds tables and locking rules, which is more schema surface than
  read-time evaluation.

### Compatibility and product behavior

The accepted decision intentionally retains the legacy evaluation path described in
[ADR-0019](0019-mql-engine-as-built.md) for definitions that have not adopted a
result policy; that accepted as-built record is not superseded or rewritten. New
evaluation-session operations require an explicit bounded policy under
[ADR-0020](0020-dynamic-playlist-definitions-and-authority.md). Snapshot-shaped
output supports the separate definition and snapshot interchange in
[ADR-0023](0023-dynamic-playlist-interchange.md). No anonymous dynamic share or
cross-account cache is introduced, so the privacy posture is unchanged.

## 8. Security, privacy and data integrity

Sessions are privacy-sensitive artifacts: they freeze listener-specific
membership. Every page and export rechecks ownership, effective access,
active/retired state, saved revision, expiry and the relevant privacy epoch, so a
revoked consent or a changed definition invalidates the artifact instead of
continuing to serve stale personal data. A consent withdrawal invalidates
community-dependent sessions. Responses are private and no-store, and no
cross-account result cache exists. The shuffle seed is server-owned, bound as a
value and never sent to clients; the record explicitly says it is a reproducible
shuffle key and not a security primitive, and forbids custom cryptography.
Normalized rows contain metadata only, so no audio, artwork, binary payload or
uploaded document is stored. Lock ordering protects against deadlock between
evaluation construction and definition writes.

## 9. Performance, memory and operational implications

Recorded, measurable limits are unusually specific for this repository: candidate
SQL statement 3 seconds, build 5 seconds, page read 1 second; session lifetime 15
minutes; at most five live sessions per account and 200 globally; at most 1,000
items per session; stored headers hard-limited to ten per account and 400
globally. Capacity is reserved transactionally before expensive execution, and the
budget lock is released before evaluation so other work is not serialized. Cleanup
reclaims expired rows in bounded batches. These are acceptance criteria,
not measured results; the implementation plan specifies the performance budget
tests.

## 10. Implementation, migration and recovery

The [implementation plan](../prompts/DYNAMIC-PLAYLIST-IMPLEMENTATION.md) specifies
tables, locking, cursors, compatibility behavior, failure codes, performance
budgets and tests for A16–A17 and A21. Implementation must provide the shared
application service, header and item storage, snapshot evaluation, stable shuffle,
session and item budgets, time limits, per-page rechecks, mode handling,
no-store caching, idempotent deletion and the recorded lock order.

Migration is additive: definitions without a result policy keep the legacy path,
and an old definition must be upgraded by an explicit revisioned save before using
session operations. Recovery: a failed build is released by transaction rollback
or lease expiry; an invalidated session returns the recorded failure rather than a
partial result; expired data is reclaimed, never reused. No production import or
release is authorized by this decision.

## 11. Verification and architectural fitness

| Verification ID | Constraint(s) | Test/check or review method | Expected result | Evidence/status |
|---|---|---|---|---|
| V01 | ADR-0021-C01, C13 | Review of native HTTP, compatibility adapter and export call paths | All use the shared service; adapters contain no MQL; the legacy path remains for policy-less definitions | Planned |
| V02 | ADR-0021-C02 | Schema and payload inspection of header and item rows | Only recorded metadata fields exist; no binary or uploaded document is stored | Planned; acceptance A16–A17 |
| V03 | ADR-0021-C03 | Multi-page traversal over a catalog that changes between pages; `maxTracks + 1` candidate check | Membership and order are stable; no duplicates or omissions; `hasMoreMatches` is accurate | Planned; acceptance A16–A17 |
| V04 | ADR-0021-C04 | Repeat a random build and compare order; inspect response and compiled SQL | The same seed and data produce the same order; no seed is returned; the seed is bound as a value | Planned; acceptance A21 |
| V05 | ADR-0021-C05, C06 | Session-count, item-count, expiry and eviction scenarios | Limits hold; expired rows are reclaimed; no unexpired session is evicted silently | Planned |
| V06 | ADR-0021-C07, C12 | Slow-query, slow-build and slow-page injection; lock-order review | Time limits produce a retryable error, never partial success; lock order matches the record | Planned; acceptance A21 |
| V07 | ADR-0021-C08 | Edit, deactivate, retire and withdraw consent while a session is live | The session is invalidated; pages and exports are refused | Planned; acceptance A21 |
| V08 | ADR-0021-C09 | Retire a selected Track; merge or redirect a selected identity | Occurrence shows `available=false`; a merge invalidates with `evaluation_catalog_changed` | Planned |
| V09 | ADR-0021-C10 | Explicit and automatic evaluation; autoplay disabled | Explicit is the default; automatic applies exclusions and fails explicitly when autoplay is off; responses describe mode and policy | Planned; acceptance A16 |
| V10 | ADR-0021-C11 | Cache-header inspection and cross-account access attempts; repeated delete | Private no-store; no cross-account access or anonymous share; delete is idempotent for the owner | Planned; acceptance A77 |

Acceptance criteria recorded for this decision are A16–A17, A21 and, for deletion
and privacy behavior, A77 as named by the related plan. No test has been executed
for this decision; all checks are Planned.

## 12. Related decisions and references

| Relationship | Reference | Explanation |
|---|---|---|
| Refines | [ADR-0008](0008-headless-services-and-storage-boundary.md) | Normalized metadata rows and no binary payloads follow the storage boundary |
| Refines | [ADR-0011](0011-query-and-user-state.md) | Adds bounded materialized evaluation of the MQL definitions defined there |
| Refines | [ADR-0012](0012-operations-and-delivery.md) | Session budgets and cleanup run under the existing job and resource controls |
| Related | [ADR-0005](0005-dynamic-playlist-management.md) | Admin UI management decision (still Proposed) that consumes evaluation sessions |
| Related | [ADR-0011](0011-query-and-user-state.md) | Definition and portability model that evaluation consumes |
| Related | [ADR-0019](0019-mql-engine-as-built.md) | As-built engine whose legacy evaluation path is retained |
| Related | [ADR-0020](0020-dynamic-playlist-definitions-and-authority.md) | Accepted result policy and lifecycle that sessions require |
| Related | [ADR-0022](0022-community-rating-membership.md) | Accepted community membership whose consent revocation invalidates sessions |
| Related | [ADR-0023](0023-dynamic-playlist-interchange.md) | Accepted snapshot interchange that consumes ordered evaluation output |
| Requirement | [design/prompts/DYNAMIC-PLAYLIST-IMPLEMENTATION.md](../prompts/DYNAMIC-PLAYLIST-IMPLEMENTATION.md) | Tables, locking, cursors, failure codes, budgets and tests |
| Evidence | [api/design/ACCEPTANCE.md](../../api/design/ACCEPTANCE.md) | Acceptance scenarios A16–A17, A21 and A77 |
| Evidence | [migration-metadata.json](../evidence/adr-migration/migration-metadata.json) | Authoritative migration mapping and legacy exception record |

## 13. Decision authority and lifecycle history

| Date | Event | Authority | Reference / explanation |
|---|---|---|---|
| 2026-12-05 | Proposed | Repository authoring in response to the owner's request for a complete phased implementation plan | Owner acceptance was outstanding at proposal time; the record authorized no runtime behavior at that point |
| 2026-12-05 | Migrated to the flat ADR repository | Repository migration under owner instruction of 2026-12-05 | [ADR-0006](0006-flat-adr-directory-governance.md); content normalized, Proposed status preserved |
| 2026-12-05 | Accepted | Project owner | Owner instruction in session on 2026-12-05; decision substance reviewed and approved |

The decision was accepted on 2026-12-05. It authorizes the bounded evaluation model; exact tables, limits, cleanup and performance qualification remain separate work.

## 14. As-built reconstruction and outstanding decisions

This is an accepted decision record, not an as-built reconstruction. It depends on
the accepted [ADR-0020](0020-dynamic-playlist-definitions-and-authority.md) and is
consumed by the accepted [ADR-0023](0023-dynamic-playlist-interchange.md).

Outstanding items:

- Exact tables, locking, cursors, failure codes and performance budgets remain in
  the implementation plan rather than in this record.
- Cleanup behavior integrates with the existing Cleanup handler and job controls;
  the precise batch sizes are implementation detail to be verified.
- No production import, release or migration of the owner's library is authorized.
- The legacy evaluation path of [ADR-0019](0019-mql-engine-as-built.md) remains in
  place for definitions without a result policy.
