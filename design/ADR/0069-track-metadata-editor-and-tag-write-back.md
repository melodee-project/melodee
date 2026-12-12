---
id: ADR-0069
title: "Full Track metadata editing with media tag write-back"
status: Accepted
record_kind: decision
scope: cross-component
components:
  - api
  - admin-ui
categories:
  - catalog
  - metadata
  - storage
  - contracts
summary: "A capability-gated Track editor edits canonical Track, Release-context and membership values, and writes the resulting ID3-style projection into a new immutable media asset revision."
date_recorded: "2026-12-12"
date_proposed: "2026-12-12"
date_accepted: "2026-12-12"
date_rejected: null
date_superseded: null
decision_authority: "project owner"
decision_reference: "Direct owner instruction in the 2026-12-12 working session: the Admin UI needs a full-featured Track editor for all Track database values by a platform editor, and ID3-related values such as Title and Year must be written back to the media file."
status_authority: "project owner"
status_reference: "Direct owner instruction in the 2026-12-12 working session: the Admin UI needs a full-featured Track editor for all Track database values by a platform editor, and ID3-related values such as Title and Year must be written back to the media file."
supersedes: []
superseded_by: []
amends: []
amended_by: []
refines:
  - ADR-0007
  - ADR-0009
related_adrs:
  - ADR-0008
  - ADR-0016
  - ADR-0059
legacy_ids: []
qualification: "Owner-directed decision recorded 2026-12-12. Implementation, automated verification and disposable-database qualification are tracked in section 11; production and real-library media rewriting are not qualified."
---

# ADR 0069 — Full Track metadata editing with media tag write-back

## 1. Context and problem statement

The Admin UI currently exposes a narrow canonical correction surface. A Track's
title can be corrected, and separate panels replace its structured credits,
assign canonical genres and choose a preferred media asset. A platform editor
cannot correct the remaining metadata a listener actually sees in an ID3-aware
player, and a corrected database value never reaches the media file. The result
is a catalog that disagrees with the bytes it serves.

Melodee's canonical model deliberately separates Track, Release, Release
Membership and Media Asset ([ADR-0007](0007-canonical-catalog.md)). Title is a
Track property; album, album artist and year are Release properties; track and
disc number are Release Membership properties; artist and composer are structured
Track credits; genre is the fixed canonical vocabulary; comment and BPM have no
other native owner. A "Track editor" that stores a second copy of these values on
the Track would create two sources of truth. The editor must instead present one
coherent form whose fields map to their real owners, and the media write-back must
project that canonical state into ID3-style file tags.

Rewriting an object in place is also unsafe. Media objects are content-addressed
and immutable ([ADR-0009](0009-storage-and-ingestion.md)); changing bytes in place
would silently break the stored digest, strong `ETag` and quality lineage. The
decision is necessary before the Admin UI promises that edits reach the file.

## 2. Requirements and decision drivers

| Requirement or constraint | Source/reference | Impact on this decision |
|---|---|---|
| A platform editor can edit every editable Track database value | Direct owner instruction, 2026-12-12 | The editor must cover identity, descriptive text, Release context, placement, credits, genres and preferred media |
| ID3-related values such as Title and Year reach the media file | Direct owner instruction, 2026-12-12 | A tag write-back path is mandatory, not optional presentation |
| Track, Release, membership and asset remain distinct canonical concepts | [ADR-0007](0007-canonical-catalog.md) | No duplicate Track columns for values owned by Release or membership |
| Media objects stay content-addressed, verified and immutable | [ADR-0009](0009-storage-and-ingestion.md) | Rewrite produces a new digest and a new Media Asset revision; never an in-place mutation |
| One authoritative API contract, additive changes only | [ADR-0016](0016-ecosystem-versioning.md), AGENTS.md | Extend the existing PUT and add a bounded tag-write operation; re-vendor consumers |
| No binary objects in PostgreSQL | [ADR-0008](0008-headless-services-and-storage-boundary.md) | Tag values are scalar metadata; audio bytes stay on the volume |
| Concurrent editors must not overwrite each other | Existing revision contract | Track and Release revisions are checked under one transaction |
| Editorial locks must win over automated reconciliation | [ADR-0007](0007-canonical-catalog.md), existing field locks | Every changed locked field is checked before the write |
| A failed tag rewrite must not lose the database correction | Operational recovery | Database save and media write-back are separately observable; the tag rewrite is retryable |

## 3. Alternatives considered

| Alternative | Advantages | Disadvantages and risks | Disposition |
|---|---|---|---|
| Keep the title-only correction endpoint | Smallest change | Does not satisfy the owner requirement; impossible to correct Year or placement | Rejected |
| Add a denormalized set of ID3 columns to `track` | One table, simple form | Duplicates Release and membership ownership, drifts from canonical facts, contradicts ADR-0007 | Rejected |
| Store a per-Track override table for tags only | Easy independent edits | Creates a second authority and makes player-visible values disagree with the catalog | Rejected |
| Rewrite the existing object in place and update its digest | Familiar file-editing behavior | Breaks immutability, strong `ETag`, cached stream revisions and quality lineage | Rejected |
| Edit canonical owners and project tags into a new asset revision | One source of truth; verifiable bytes; reversible | More moving parts and a new revision per rewrite | Selected |
| Write tags synchronously only, failing the whole request on tool error | Apparent atomicity | A transient `ffmpeg`/volume failure would discard a valid correction | Rejected: database edit and tag write are separately reported |

## 4. Decision

1. The Admin UI exposes a full Track editor for an account holding
   `admin_catalog`. The form presents:
   - Track fields: title, sort title, comment and BPM.
   - Release context: album title, original year, main artist and
     classification, explicitly labelled as Release-wide.
   - Placement: the selected Release Membership's disc number, position,
     display title and accepted-addition flag.
   - Existing structured credits, canonical genres and preferred media.
2. `PUT /api/v1/admin/tracks/{track_id}` is extended, without removing the
   existing title-only behavior, to accept optional Track, Release and
   membership edits under one transaction. The Track revision and, when
   supplied, the Release revision are checked before any write.
3. A new `POST /api/v1/admin/tracks/{track_id}/tags/write` projects current
   canonical metadata into ID3-style tags and writes them into the preferred
   media file:
   - The write uses `ffmpeg` stream copy, so audio frames are not re-encoded.
   - The output is fully inspected (bounded decode, duration and codec
     comparison) before publication.
   - The output bytes are published through the verified storage volume as a
     new content-addressed object with its own SHA-256 digest.
   - A new `media_asset` row and verified `asset_location` are recorded, the
     Track's `preferred_asset_id` is switched to the new revision, and the
     previous asset is retained.
   - No object is mutated in place and no binary value enters PostgreSQL.
4. The tag projection is a deterministic view of canonical state:
   `title`, `sortTitle`, `artist`, `albumArtist`, `album`, `year`,
   `trackNumber`, `discNumber`, `genre`, `composer`, `comment` and `bpm`.
   `artist` and `composer` come from structured credits, `genre` from canonical
   genres, and `album`, `albumArtist` and `year` from the Release selected as
   the tag context. The context is the membership supplied by the caller, else
   the first membership in stable order.
5. Tag write-back is an explicit retryable operation. A successful database
   correction is never rolled back because `ffmpeg`, a volume or an inspection
   step failed. The response reports `written`, `unchanged` or a typed failure,
   and the editor surfaces a retry action.
6. Out of scope: arbitrary or unknown ID3 frames, embedded artwork replacement,
   lyrics, per-file custom vocabulary, in-place file mutation, and rewriting
   files that are not the Track's preferred media asset.

Unchanged decisions: canonical identity, the storage boundary, the
no-binary-database rule, the existing separate credit/genre/preferred-media
endpoints and the optimistic revision contract.

## 5. Rationale

The owner requirement is a single editor whose corrections are visible both in
the catalog and in a player reading the file. Projecting canonical state into
tags is the only option that avoids a second metadata authority. Editing the
Release and membership from the same form is what makes `Year`, `Album` and
track/disc number editable without inventing Track columns for them; the
Release-wide effect is surfaced explicitly in the UI.

Publishing a new content-addressed revision preserves the properties the rest of
the system already relies on: immutable bytes, strong validators, pinned streams,
quality evidence keyed by asset identity, and recovery by reference rather than
by in-place repair. It also makes the rewrite idempotent from the caller's point
of view: repeating the projection reuses an identical object if the bytes match.

Separating the tag write from the database transaction is a deliberate
operational trade-off. Filesystem and PostgreSQL cannot commit atomically. A
synchronous all-or-nothing request would either discard valid corrections on a
tool failure or claim a durable media effect that did not happen. Reporting the
two outcomes independently is honest and retryable.

## 6. Binding architectural constraints and invariants

| Constraint ID | Required or prohibited behavior | Verification reference |
|---|---|---|
| ADR-0069-C01 | The editor and both mutation operations MUST require the `admin_catalog` capability; UI visibility is not enforcement. | V01 |
| ADR-0069-C02 | Track metadata edits MUST be conditional on the revision the editor read; a stale Track or Release revision MUST fail with a conflict and write nothing. | V02 |
| ADR-0069-C03 | Active field locks MUST be checked for every changed locked Track or Release field; a changed locked value MUST be rejected. | V03 |
| ADR-0069-C04 | Track, Release and membership owner fields MUST be written to their existing canonical columns/tables; duplicate ID3 columns or a second tag authority MUST NOT be introduced. | V04 |
| ADR-0069-C05 | Tag write-back MUST NOT mutate an existing media object in place. | V05 |
| ADR-0069-C06 | The rewritten file MUST be produced by a stream copy with the same codec and comparable duration, fully inspected and decode-verified before publication. | V05 |
| ADR-0069-C07 | Published bytes MUST go through the verified `Volume` boundary, carry a new SHA-256 digest, and be registered as a new verified asset revision with the Track's preferred asset switched to it. | V05 |
| ADR-0069-C08 | The previous media asset MUST remain registered; the write-back MUST NOT delete it or remove existing playback references. | V06 |
| ADR-0069-C09 | Database edits and the media tag rewrite MUST be independently reported; a failed rewrite MUST NOT be presented as success and MUST be retryable. | V07 |
| ADR-0069-C10 | The tag projection MUST be deterministic from canonical state and MUST use structured credits, canonical genres, the selected Release and the selected membership. | V08 |
| ADR-0069-C11 | Audio bytes, embedded artwork and arbitrary tag payloads MUST NOT be stored in PostgreSQL. | V04 |

## 7. Consequences and trade-offs

### Positive consequences

- One editor can correct every listener-visible Track value, including Year and
  album context, while the canonical ownership model stays intact.
- A corrected catalog and a corrected media file converge through a verifiable
  operation instead of drifting silently.
- Immutable asset revisions, stream pins and existing listeners continue to
  work; the previous revision is never destroyed.
- The rewrite is retryable and observable, and tool/volume failures do not lose
  the database correction.

### Negative consequences and risks

- Every effective rewrite creates a new stored object and a new asset row. The
  existing storage/reclaim lifecycle is responsible for the displaced object;
  this decision does not add automatic deletion.
- `ffmpeg` becomes part of an administrative mutation path. Its availability
  and bounded execution must be monitored, and the operation fails cleanly when
  it is absent.
- Release-wide edits made from a Track page change every Track on that Release.
  The UI warns explicitly and the API requires the Release revision.
- Tag projections are lossy with respect to unknown frames: only the managed
  fields are written, and unmanaged existing tags are preserved by stream copy.

### Compatibility and product behavior

The existing title-only PUT remains valid. New request fields are optional and
new response fields are additive, so `/api/v1` clients keep working
([ADR-0016](0016-ecosystem-versioning.md)). The media rewrite changes the
preferred asset identity and therefore its stream URL revision; play history,
favorites, playlist entries and Track identity are unchanged.

## 8. Security, privacy and data integrity

Authorization is the existing `admin_catalog` capability enforced by the API.
The operation accepts only bounded scalar text and numeric fields; the caller
cannot supply a path, tool argument, raw tag frame or audio bytes. The source and
destination are resolved from the database, and the storage boundary verifies
mount identity, owner epoch and containment before writing. Subprocess execution
is bounded in time and output, and the source path is an internal volume object,
not client input.

Integrity controls are the revision checks, field locks, full inspection of the
output, digest verification at publication, and the single database transaction
that registers the asset and switches the preferred reference. A failed database
commit after publication can leave an unreferenced object; reclamation treats it
as an orphan and no catalog row points at it. No credential, private library path
or binary payload is exposed in the response or stored in PostgreSQL.

## 9. Performance, memory and operational implications

A tag rewrite streams the source object to a bounded temporary file, performs a
stream copy, inspects the result and publishes it. Latency is dominated by local
file I/O and a decode verification; it is an explicit editor action, not a
request-path operation for listeners. The stored cost is a second object until
the displaced revision is reclaimed by existing policy.

Concurrent tag writes are serialized per Track by the preferred-asset
conditional check; the second request fails with a conflict. Rewriting the same
projection twice may produce identical bytes, in which case the content-addressed
publication reuses the object and the preferred asset is unchanged.

## 10. Implementation, migration and recovery

Migration `0100_track_metadata_editor` adds nullable `sort_title`, `comment` and
`bpm` columns with bounds and extends the Track field-lock vocabulary. The API
adds a transaction-scoped metadata update, a tag projection/writer, and the
tag-write operation. The Admin UI replaces the narrow curation surface with the
full editor and a media-tag panel.

Rollback is forward-only: the additive columns may remain unused, and clients
that do not call the new operation are unaffected. Recovery from a failed tag
write is a retry of the same operation after fixing the tool/volume condition.
The previous preferred asset remains playable throughout.

## 11. Verification and architectural fitness

| Verification ID | Constraint(s) | Test/check or review method | Expected result | Evidence/status |
|---|---|---|---|---|
| V01 | ADR-0069-C01 | API suite: call both mutations without the capability | 403 and no row change | Planned |
| V02 | ADR-0069-C02 | API suite: stale Track revision and stale Release revision | 409 `revision_conflict`, no field change | Planned |
| V03 | ADR-0069-C03 | API suite: locked title rejects a changed title; identical value passes | 409 `lock_conflict` | Planned |
| V04 | ADR-0069-C04 | Schema review plus API assertions on canonical columns/tables; no audio/blob column | Owner fields in Track/Release/membership; no binary column | Planned |
| V05 | ADR-0069-C05/C06/C07 | API suite with generated MP3: rewrite, inspect output, assert new digest, verified location and preferred asset | New asset revision, same codec, tags readable by `ffprobe` | Planned |
| V06 | ADR-0069-C08 | API suite: previous asset row/location still present | Previous asset retained | Planned |
| V07 | ADR-0069-C09 | API suite: missing `ffmpeg`/unavailable volume failure path and retry | Typed failure; database correction still present; retry succeeds | Planned |
| V08 | ADR-0069-C10 | Unit test of the projection from seeded canonical state | Deterministic expected tag map | Planned |

Test gaps: real network-volume behavior, real large media and container
packaging of `ffmpeg` remain operational qualification, not automated here.

## 12. Related decisions and references

| Relationship | Reference | Explanation |
|---|---|---|
| Refines | [ADR-0007](0007-canonical-catalog.md) | Keeps canonical ownership while making every owner editable through one Track editor |
| Refines | [ADR-0009](0009-storage-and-ingestion.md) | Applies the verified-volume, immutable-publication contract to an editorial rewrite |
| Related | [ADR-0008](0008-headless-services-and-storage-boundary.md) | No binary objects in PostgreSQL; metadata stays scalar |
| Related | [ADR-0016](0016-ecosystem-versioning.md) | Additive `/api/v1` contract change and re-vendored consumers |
| Related | [ADR-0059](0059-same-slot-preferred-audio-upgrade.md) | Existing preferred-asset replacement semantics and provenance expectations |
| Requirement | Direct owner instruction, 2026-12-12 | Full Track editor; write ID3-related values back to the media file |

## 13. Decision authority and lifecycle history

| Date | Event | Authority | Reference / explanation |
|---|---|---|---|
| 2026-12-12 | Proposed | Agent | Recorded from the owner's direct feature requirement |
| 2026-12-12 | Accepted | Project owner | Direct owner instruction in the working session; the specific direction (canonical editor plus media write-back) was selected by the owner |

## 14. As-built reconstruction and outstanding decisions

This is not an as-built reconstruction. Open follow-ups: whether a later decision
should add automatic reclamation of displaced tag revisions, whether embedded
artwork editing belongs in this editor, and whether additional ID3 frames
(lyrics, original date) become first-class. None blocks this decision.
