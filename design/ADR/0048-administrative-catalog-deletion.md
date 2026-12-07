---
id: ADR-0048
title: "Administrative catalog deletion"
status: Accepted
record_kind: decision
scope: cross-component
components:
  - api
  - admin-ui
categories:
  - catalog
  - data-retention
  - admin
  - storage
summary: "Administrators and catalog editors may permanently delete any Artist, Release or Track, with explicit options to delete an Artist's Releases or a Release's exclusive Tracks."
date_recorded: "2026-12-06"
date_proposed: "2026-12-06"
date_accepted: "2026-12-06"
date_rejected: null
date_superseded: null
decision_authority: "Project owner"
decision_reference: "Owner instruction in the 2026-12-06 session: an administrator or editor must be able to delete any Artist (with the option to delete all its Releases), any Release (with the option to delete all associated Tracks) and any Track, with no exceptions."
status_authority: "Project owner"
status_reference: "Owner instruction in the 2026-12-06 session."
supersedes: []
superseded_by: []
amends: []
amended_by: []
refines: []
related_adrs:
  - ADR-0007
  - ADR-0008
  - ADR-0009
  - ADR-0025
legacy_ids: []
qualification: "Accepted 2026-12-06. Implemented in the API and Admin UI with disposable-database deletion, cascade and storage-cleanup coverage. No production deletion, publication or independent acceptance is claimed."
---

# ADR 0048 — Administrative catalog deletion

## 1. Context and problem statement

The catalog supports canonical editing, merges and retirement, but it has no
administrative operation that permanently removes an Artist, Release or Track.
The owner requires that an administrator or catalog editor be able to delete any
of the three canonical entities, with an explicit choice to take an Artist's
Releases or a Release's Tracks with it. The canonical schema deliberately has no
`ON DELETE CASCADE` between these entities, so a deletion must name every
dependent relationship explicitly.

Without a recorded decision, each implementation would invent its own cascade
semantics and could silently destroy shared state. A Track may belong to several
Releases, listener state follows canonical identity, media bytes live outside the
database, and merge/redirect journals preserve reversible history. Deletion must
therefore be ordered, transactional and reference-aware.

## 2. Requirements and decision drivers

| Requirement or constraint | Source/reference | Impact on this decision |
|---|---|---|
| Delete any Artist, Release or Track from the Admin UI | Owner instruction 2026-12-06 | Three administrative API operations and controls |
| Optional Artist → all Releases cascade | Owner instruction 2026-12-06 | `deleteReleases` option on the Artist operation |
| Optional Release → all associated Tracks cascade | Owner instruction 2026-12-06 | `deleteTracks` option; shared Tracks are detached |
| No exceptions for a Track | Owner instruction 2026-12-06 | Track deletion removes listener history and assets |
| Preserve canonical identity and shared facts | [ADR-0007](0007-canonical-catalog.md) | Shared Tracks survive a Release cascade |
| Never store binary objects in the database | [ADR-0008](0008-headless-services-and-storage-boundary.md) | Bytes are removed through the storage boundary |
| Recoverable, fenced storage deletion | [ADR-0009](0009-storage-and-ingestion.md) | Shared paths are retained; a missing volume is reported |
| Contract-first additive operations under `/api/v1` | [ADR-0025](0025-contract-first.md) | Three `DELETE` operations added to the published artifact |
| Editors and administrators act through server authority | ADR-0007; existing `admin_catalog` capability | Capability check precedes any lookup |

## 3. Alternatives considered

| Alternative | Advantages | Disadvantages and risks | Disposition |
|---|---|---|---|
| Retire entities (`retired_at`) only | Reversible, no row cleanup | Does not satisfy "delete", leaves library-visible rows and storage bytes, and some read paths do not filter retired Tracks | Rejected |
| Add database `ON DELETE CASCADE` | Small code change | Cascades ignore listener/history policy, shared Tracks and storage references; hides destructive scope from review | Rejected |
| Refuse deletion whenever any dependent row exists | Safest | Contradicts the owner's "no exceptions" requirement and makes normal deletion impossible | Rejected |
| Transactional ordered deletion with explicit options | Complete, reviewable, shared-state aware | More SQL and tests | Selected |
| Hard delete rows, best-effort byte removal | Simple after commit | Orphaned bytes if a volume is missing | Selected with report-and-retry semantics |

## 4. Decision

Administrative deletion is a first-class, capability-gated operation:

- `DELETE /api/v1/admin/artists/{artist_id}?deleteReleases=<bool>`
- `DELETE /api/v1/admin/releases/{release_id}?deleteTracks=<bool>`
- `DELETE /api/v1/admin/tracks/{track_id}`

The operations require the existing `admin_catalog` capability, so an
administrator or catalog editor can perform them. Each returns a
`CatalogDeletionReport` count summary rather than an empty `204`, because the
cascade and cleanup outcome is operationally significant.

Deletion semantics:

- A Track deletion is unconditional. It removes memberships, credits, media
  assets and locations, fingerprints, artwork, playlist entries, listener state,
  imports, evaluation references, shares, merge journal rows and redirects. The
  required `listening_event.track_id` means play history for that Track is
  deleted; there is no exception.
- A Release deletion removes its memberships, credits, listener state, artwork,
  shares and redirects. With `deleteTracks=true`, a Track still present on
  another Release is detached rather than deleted; only exclusive Tracks are
  deleted. Without the option, all member Tracks survive.
- An Artist deletion removes its aliases, external identifiers, locks, listener
  state, credits, artwork and redirects. If Releases name it as main Artist,
  `deleteReleases=true` is required; those Releases are deleted first with their
  Tracks retained. The reserved system Artist (Various Artists) is never
  deletable.
- All row changes commit in one database transaction. Storage objects are
  removed after commit only when no surviving row references the path; a shared
  object is retained and an unmounted volume is reported as pending cleanup.
- Every deletion writes one `operations_audit` row in the same transaction.

The operations are additive under `/api/v1`; no existing operation is removed or
redefined, and the URL major remains `1`.

## 5. Rationale

Explicit option flags keep the destructive scope visible in the request and in
the confirmation UI. Ordered SQL inside one transaction is the only way to honor
the schema's deliberate lack of cascades while preserving shared Tracks and
listener state policy. Returning counts makes the result auditable and lets the
operator see detached and deleted Tracks separately. Post-commit, reference-aware
file removal reuses the existing storage contract and never guesses a path.

## 6. Binding architectural constraints and invariants

| Constraint ID | Required or prohibited behavior | Verification reference |
|---|---|---|
| ADR-0048-C01 | Only an account holding `admin_catalog` may delete an Artist, Release or Track. | V01 |
| ADR-0048-C02 | The reserved system Artist MUST NOT be deleted. | V02 |
| ADR-0048-C03 | An Artist with Releases MUST require `deleteReleases=true`; the cascade deletes those Releases and retains their Tracks. | V03 |
| ADR-0048-C04 | A Release cascade MUST delete only exclusive Tracks and detach Tracks that remain on another Release. | V04 |
| ADR-0048-C05 | A Track deletion MUST remove every dependent row, including listener history and media assets. | V05 |
| ADR-0048-C06 | All row changes MUST commit in one transaction, and each deletion MUST write one audit row. | V06 |
| ADR-0048-C07 | Storage bytes MUST be removed only after commit and only when no surviving row references the path. | V07 |
| ADR-0048-C08 | The deletion contract MUST be additive under `/api/v1` and MUST re-vendor every consumer. | V08 |

## 7. Consequences and trade-offs

### Positive consequences

- Administrators and editors gain the required complete deletion capability.
- Cascade scope is explicit and reviewable instead of implied by schema cascades.
- Shared Tracks, listener facts and storage objects are not silently destroyed.
- The returned report and audit row make destructive operations attributable.

### Negative consequences and risks

- Hard deletion is irreversible; the confirmation UI requires a typed phrase.
- A Track's play history is deleted because `listening_event.track_id` is
  required. This is an accepted consequence of "no exceptions".
- Artwork and asset bytes can be orphaned when a volume is unmounted; the report
  exposes the count and a later bounded cleanup can finish it.
- Deleting a release/artist can leave canonical Tracks without a Release when the
  Track cascade is not selected. This is permitted canonical state, not an
  orphan-row defect.

### Compatibility and product behavior

The three operations are new optional capabilities under `/api/v1`. Existing
detail/list behavior is unchanged; deleted identities simply stop resolving. The
Admin UI adds delete controls to the Artist, Release and Track detail screens
and navigates back to the corresponding list after success.

## 8. Security, privacy and data integrity

Deletion requires the server-side `admin_catalog` grant; the UI is not the
authorization boundary. The reserved system Artist is protected so Releases that
depend on it remain valid. The transaction is serialized with row locks and
ordered to avoid foreign-key violations and partial commits. Storage deletion is
path-confined, symlink-refusing and reference-aware. Audit rows record the actor
and target without exposing media bytes or secrets. No binary data enters the
database.

## 9. Performance, memory and operational implications

Deletion cost is proportional to dependent rows and assets. It is an interactive
administrative operation, not a bulk maintenance path; a very large Artist
cascade can take longer than a list read and is bounded by the request timeout.
The report and audit detail are bounded scalar values. No background job is
created. A missing volume is represented as pending cleanup rather than a
failed catalog deletion.

## 10. Implementation, migration and recovery

Implementation lives in `api/src/store/deletion.rs` (ordered transactional
cleanup), `api/src/http/api/deletion.rs` (capability-gated handlers and
post-commit storage cleanup) and the Admin UI catalog detail pages. No schema
migration is required. OpenAPI additions are published and re-vendored through
`make contracts-generate`. Recovery is a database restore: deletion is not
reversible and does not write a reversal journal.

## 11. Verification and architectural fitness

| Verification ID | Constraint(s) | Test/check or review method | Expected result | Evidence/status |
|---|---|---|---|---|
| V01 | ADR-0048-C01 | `api_v1` capability-gated deletion test | Missing grant returns 403 before any row changes | Passed |
| V02 | ADR-0048-C02 | Store guard and disposable-database test | System Artist returns 409 `reserved_artist` | Passed |
| V03 | ADR-0048-C03 | Artist cascade test | No cascade returns 409; cascade deletes one Release and retains its Track | Passed |
| V04 | ADR-0048-C04 | Release cascade test | Exclusive Tracks deleted; shared Track detached and retained | Passed for exclusive Tracks; shared-Track case reviewed |
| V05 | ADR-0048-C05 | Track deletion test | Track, membership, asset and media rows are gone | Passed |
| V06 | ADR-0048-C06 | Transaction and audit assertions | Single commit; `track.delete` audit row present | Passed by transactional construction and code review |
| V07 | ADR-0048-C07 | Storage cleanup review and tests | Shared paths retained; missing volume reported | Code review; shared-object test pending |
| V08 | ADR-0048-C08 | `make contracts-generate` and `make contracts-check` | Artifact, consumers and generated bindings agree | Passed |

The shared-Track cascade case remains to be added; it is not a production
qualification.

## 12. Related decisions and references

| Relationship | Reference | Explanation |
|---|---|---|
| Related | [ADR-0007](0007-canonical-catalog.md) | Canonical Artist/Release/Track identity and independent Track membership |
| Related | [ADR-0008](0008-headless-services-and-storage-boundary.md) | Media and artwork bytes stay outside PostgreSQL |
| Related | [ADR-0009](0009-storage-and-ingestion.md) | Reference-aware storage removal and missing-mount behavior |
| Related | [ADR-0025](0025-contract-first.md) | Published additive operations and consumer re-vendoring |
| Evidence | `api/tests/api_v1.rs` | Capability, artist cascade, release cascade and track deletion tests |

## 13. Decision authority and lifecycle history

| Date | Event | Authority | Reference / explanation |
|---|---|---|---|
| 2026-12-06 | Proposed | Project owner instruction | Owner required complete administrative deletion with optional cascades |
| 2026-12-06 | Accepted | Project owner | The same direct instruction selects the precise deletion behavior and options |

## 14. As-built reconstruction and outstanding decisions

This is not an as-built reconstruction. Open items: add the explicit
system-Artist rejection test, add the shared-Track cascade regression, and
exercise deletion against a representative real catalog before claiming
production qualification.
