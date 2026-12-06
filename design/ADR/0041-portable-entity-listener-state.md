---
id: ADR-0041
title: "Portable Artist and Release listener state"
status: Accepted
record_kind: decision
scope: cross-component
components:
  - api
  - cli
categories:
  - listener-state
  - portability
  - migration
summary: "Extends the melodee-user-state/1 document with optional Artist and Release favorite/rating arrays, plan kinds and unresolved entity references."
date_recorded: "2026-12-06"
date_proposed: "2026-12-06"
date_accepted: "2026-12-06"
date_rejected: null
date_superseded: null
decision_authority: "Project owner"
decision_reference: "Owner approval on 2026-12-06 to complete the entity listener-state work, including portable legacy Artist/Release favorites and ratings."
status_authority: "Project owner"
status_reference: "Owner approval on 2026-12-06."
supersedes: []
superseded_by: []
amends: []
amended_by: []
refines:
  - ADR-0011
  - ADR-0039
related_adrs:
  - ADR-0011
  - ADR-0039
  - ADR-0040
legacy_ids: []
qualification: "Accepted 2026-12-06. API import/export, CLI document mirror, legacy exporter and disposable-database tests accompany this record; no release or production import is claimed."
---

# ADR 0041 — Portable Artist and Release listener state

## 1. Context and problem statement

ADR-0039 added native Artist and Release favorites/ratings, but the portable
`melodee-user-state/1` document still carried only Track favorites, ratings,
dislikes, history and playlists. The legacy C# exporter therefore reported
`UserArtists` and `UserAlbums` state as unsupported. That leaves the migration
incomplete: a listener's hearted or rated Artists/Releases cannot move between
installations, and an export/import round trip loses them.

The document is version `1` and already has external consumers (the CLI mirrors
its structs and digest, and the Admin UI import reads it). A breaking schema bump
would strand existing exports. The decision is how to carry entity facts
additively, resolve legacy references, and apply them without weakening the
preview/conflict/pending-resolution model.

## 2. Requirements and decision drivers

| Requirement or constraint | Source/reference | Impact on this decision |
|---|---|---|
| Move Artist/Release favorites and ratings with listener state | Owner approval 2026-12-06; ADR-0039 | Add document arrays and import kinds |
| Existing `melodee-user-state/1` documents keep working | CLI/Admin UI consumers | Optional fields, omitted when empty; no schema bump |
| Legacy C# rows identify Albums/Artists by ApiKey and name | Exporter | Accept `legacyRef` plus name/title hints |
| Ambiguous references stay reviewable | ADR-0011 | Persist unresolved entity refs with entity kind |
| Ratings are 1–5 and favorites/ratings independent | ADR-0039 | Validate and apply independently |
| No entity dislikes | ADR-0039 | Out of scope; Track dislikes unchanged |
| Account scope is server-injected | ADR-0011 | Import remains per target account |

## 3. Alternatives considered

| Alternative | Advantages | Disadvantages and risks | Disposition |
|---|---|---|---|
| Bump the document to `melodee-user-state/2` | Clean version signal | Breaks existing CLI/Admin UI exports and digest expectations | Rejected: unnecessary break |
| Add one polymorphic `entities` array | Smaller schema | Ambiguous typing, harder validation and UI | Rejected |
| Keep entity state out of portability | No schema change | Legacy migration remains lossy | Rejected by owner direction |
| Optional typed arrays plus plan kinds | Additive, typed, reviewable | More document fields and cases | Selected |

## 4. Decision

Extend `melodee-user-state/1` with four optional arrays:

- `artistFavorites`: `{ artist: ArtistRef, favoritedAtMillis }`
- `artistRatings`: `{ artist: ArtistRef, rating (1–5), ratedAtMillis }`
- `releaseFavorites`: `{ release: ReleaseRef, favoritedAtMillis }`
- `releaseRatings`: `{ release: ReleaseRef, rating (1–5), ratedAtMillis }`

`ArtistRef` accepts `artistId`, `legacyRef`, or both plus a `name` hint.
`ReleaseRef` accepts `releaseId`, `legacyRef`, or both plus `title` and `artist`
hints. Empty arrays are omitted so old documents canonicalize and digest
identically. Preview creates plan items of kind `artist_favorite`,
`artist_rating`, `release_favorite` and `release_rating`. Apply is additive and
idempotent, with the same newer-rating rule as Track ratings. A reference with no
explicit id is resolved by a unique normalized Artist name, or by a unique
Release title plus main Artist name; ambiguity or absence becomes an unresolved
reference with `entity_kind` `artist` or `release` and the name/title hints.

The legacy exporter maps `UserArtists`/`UserAlbums` favorites and ratings into
these arrays with the C# ApiKey as `legacyRef`. Entity dislikes and pins remain
out of scope; pins stay reported as unsupported.

## 5. Rationale

Optional arrays preserve the existing schema for every current document and for
any reader that ignores unknown fields. Typed arrays keep validation explicit and
let the Admin UI show counts per entity kind. Reusing the plan-item and
unresolved-reference machinery keeps the proven preview/apply/conflict model
rather than adding a second import path. Canonical IDs remain the strongest
reference; legacyRef + hints is the migration bridge.

## 6. Binding architectural constraints and invariants

| Constraint ID | Required or prohibited behavior | Verification reference |
|---|---|---|
| ADR-0041-C01 | The document schema MUST remain `melodee-user-state/1`; the new arrays MUST be optional. | V01 |
| ADR-0041-C02 | Empty optional arrays MUST be omitted from canonical serialization so existing digests do not change. | V02 |
| ADR-0041-C03 | Each entity reference MUST carry an explicit id or a legacyRef; malformed references MUST fail validation. | V03 |
| ADR-0041-C04 | Entity ratings MUST be 1–5 and validated before planning. | V04 |
| ADR-0041-C05 | Preview MUST distinguish apply, skipped, skip_newer, conflict and unresolved for entity facts. | V05 |
| ADR-0041-C06 | Apply MUST be additive and idempotent; it MUST NOT delete local entity state. | V06 |
| ADR-0041-C07 | Auto-resolution MUST require a unique non-retired entity; ambiguous evidence MUST stay unresolved with its entity kind and hints. | V07 |
| ADR-0041-C08 | The CLI document mirror and digest MUST match the API canonical serialization. | V08 |
| ADR-0041-C09 | Entity dislikes and pins MUST remain outside this portable schema. | V09 |

## 7. Consequences and trade-offs

### Positive consequences

- Legacy Artist/Release hearts and ratings survive migration.
- Existing documents, digests and clients remain compatible.
- Unresolved entity references remain reviewable and retryable.

### Negative consequences and risks

- The document and plan kinds grow, and the CLI/Admin UI must mirror them.
- Name/title evidence can be ambiguous; those cases require review.
- The plan statistics combine track hints and entity refs, which can overcount a
  name that appears in both groups.
- Entity dislikes and pins are still not portable.

### Compatibility and product behavior

Additive. Old documents parse unchanged; new documents are rejected by older
strict readers only if they already contain the new arrays. The API, CLI and
Admin UI are updated together. No stored state is rewritten.

## 8. Security, privacy and data integrity

The import remains account-scoped and server-authorized. References resolve only
against non-retired canonical rows. Ratings are constrained by schema and
database checks. Unresolved rows retain only name/title hints, not credentials.
No binary objects or cross-account reads are introduced.

## 9. Performance, memory and operational implications

The export adds four indexed queries; the preview adds one resolution query per
entity item and the existing bounded plan insert. Entity lists remain bounded by
the existing page limits. No new background work or cache is introduced. No
benchmark is claimed.

## 10. Implementation, migration and recovery

Migration `0084_portable_entity_state.sql` adds entity target columns to plan
items, extends the kind constraint, adds `entity_kind` and entity resolution
columns to unresolved references, and rebuilds the unique key. The API document
structs, validation, preview, apply and export are extended; the CLI mirrors the
document; the Python exporter maps `UserArtists`/`UserAlbums`. Migration is
forward-only and additive; recovery uses the normal ledger/backup path.

## 11. Verification and architectural fitness

| Verification ID | Constraint(s) | Test/check or review method | Expected result | Evidence/status |
|---|---|---|---|---|
| V01 | ADR-0041-C01 | Existing portable test document without entity arrays | Parses, exports and digests unchanged | Passed — existing round-trip test |
| V02 | ADR-0041-C02 | Export with no entity state | Arrays absent; canonical digest stable | Passed — exporter sample and CLI test |
| V03 | ADR-0041-C03 | Reference with neither id nor legacyRef | 400 validation error | Planned — validation branch |
| V04 | ADR-0041-C04 | Entity rating 0/6 | 400 before planning | Planned — validation branch |
| V05 | ADR-0041-C05 | Entity favorite/rating and already-present cases | Correct decisions in plan | Passed — portable entity integration test |
| V06 | ADR-0041-C06 | Repeat apply | No duplicates; local facts kept | Planned — upsert/idempotent design |
| V07 | ADR-0041-C07 | Missing legacy Artist/Release | Two unresolved refs with entity kinds | Passed — `portable_entity_state_imports_exports_and_keeps_unresolved_hints` |
| V08 | ADR-0041-C08 | CLI inspect of a document with entity arrays | Digest matches canonical API shape | Planned — CLI mirror; no entity fixture yet |
| V09 | ADR-0041-C09 | Schema review | No dislike/pin fields | Passed — schema review |

## 12. Related decisions and references

| Relationship | Reference | Explanation |
|---|---|---|
| Refines | [ADR-0011](0011-query-and-user-state.md) | Extends portable listener state |
| Refines | [ADR-0039](0039-entity-artist-release-listener-state.md) | Adds the portable half of entity state |
| Related | [ADR-0040](0040-mql-artist-release-listener-state.md) | MQL exposure of the same facts |
| Requirement | `api/openapi/v1/openapi.json` | Portable schema and plan statistics |

## 13. Decision authority and lifecycle history

| Date | Event | Authority | Reference / explanation |
|---|---|---|---|
| 2026-12-06 | Proposed | Project owner | Owner approval to complete entity listener state, including legacy portability |
| 2026-12-06 | Accepted | Project owner | Same approval; implementation direction recorded |

## 14. As-built reconstruction and outstanding decisions

This is not an as-built reconstruction. Outstanding: entity dislikes/pins,
manual resolution UI for entity refs, a CLI fixture covering entity arrays, and
the combined missing-statistic overcount when a name appears in both track hints
and entity refs.
