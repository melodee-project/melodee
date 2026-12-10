---
id: ADR-0060
title: "Pre-normalization source digest tracking for exact-byte reuse"
status: Accepted
record_kind: decision
scope: component
components:
  - api
categories:
  - ingestion
  - storage
  - catalog
summary: "Record the verified pre-normalization source digest against the committed media asset so re-importing identical non-MP3 bytes can reuse the existing asset instead of decoding and transcoding again."
date_recorded: "2026-12-09"
date_proposed: "2026-12-09"
date_accepted: "2026-12-09"
date_rejected: null
date_superseded: null
decision_authority: "owner (Steven)"
decision_reference: "Owner acceptance in the 2026-12-09 project conversation: 'proposals are accepted. proceed.'"
status_authority: "owner (Steven)"
status_reference: "Owner acceptance in the 2026-12-09 project conversation: 'proposals are accepted. proceed.'"
supersedes: []
superseded_by: []
amends: []
amended_by: []
refines:
  - ADR-0009
  - ADR-0018
related_adrs:
  - ADR-0056
  - ADR-0059
legacy_ids: []
qualification: "Accepted by the owner 2026-12-09. Implemented and verified by the API prechecks on 2026-12-09: migration 0094, source-digest lookup, semantic compatibility and exact-byte reuse. See section 11."
---

# ADR 0060 — Pre-normalization source digest tracking for exact-byte reuse

## 1. Context and problem statement

ADR-0018-C08 requires that re-importing identical bytes reuses verified asset
facts instead of re-inspecting and re-converting. The concrete fast path is
`catalog::digest_owners`, which looks up `media_asset.content_digest` before
publication.

For non-MP3 sources the pipeline normalizes audio to Melodee's target profile
(MP3 320 kbps CBR at 48 kHz, per the storage policy). `media_asset.content_digest`
therefore stores the SHA-256 of the **published MP3 bytes**, while the inbound
source digest (`source_digest`) is the hash of the pre-normalization FLAC, WAV,
M4A, OGG or OPUS file. On a re-import `source_digest != content_digest`, so
`digest_owners` always misses, and the pipeline repeats decode verification and
FFmpeg transcoding for identical source bytes. The reuse fast path works only for
preserved MP3 inputs.

The owner's 2026-12-10 direction to fold re-issues and append additional tracks
(ADR-0058) makes repeated imports of the same non-MP3 sources common during a
library migration. Re-decoding identical files is measurable waste and delays
the migration.

## 2. Requirements and decision drivers

| Requirement or constraint | Source/reference | Impact on this decision |
|---|---|---|
| Identical bytes MUST reuse verified facts | [ADR-0018](0018-ingestion-pipeline-as-built.md) C08 | The lookup must see the digested source, not only the published object |
| Never store binary objects in PostgreSQL | Root `AGENTS.md`; [ADR-0009](0009-storage-and-ingestion.md) | Persist digest text and scalar metadata only |
| Semantic identity still gates reuse | [ADR-0056](0056-auto-variant-conflict-resolution.md); [ADR-0007](0007-canonical-catalog.md) | A digest match is byte evidence, not Track identity |
| Published asset rows remain immutable facts | `api/src/store/ingest.rs` `commit_track` | Prefer a separate lookup relation over mutating immutable rows |
| Deletion must remain complete | `api/src/store/deletion.rs`; [ADR-0048](0048-administrative-catalog-deletion.md) | The new relation must cascade on asset deletion |
| No `/api/v1` wire change | [ADR-0016](0016-ecosystem-versioning.md) | Internal storage only |

## 3. Alternatives considered

| Alternative | Advantages | Disadvantages and risks | Disposition |
|---|---|---|---|
| Status quo: published digest only | No change; fast for preserved MP3s | Re-decodes and re-transcodes every identical non-MP3 re-import | Rejected |
| Add a `media_asset_source_digest` lookup relation (algorithm, source digest, asset id) | Keeps asset rows immutable; supports several distinct source files mapping to one normalized asset; indexed digest lookup; cascades on delete; no binary data | One new table and an extra insert inside the commit transaction; lookup must union two sources | Recommended |
| Add a nullable `source_digest` column and index on `media_asset` | Simpler join | Mutates the asset fact row; only one source digest per asset even when distinct sources normalize identically; changes an established immutable table | Not recommended |
| Cache transcoded bytes in a temporary scratch store | Could skip work across releases | Fragile across restarts; duplicates a storage responsibility; violates single-source-of-truth storage boundary | Rejected |

## 4. Decision

Accepted by the owner on 2026-12-09 as proposed:

1. Add a normalized lookup relation
   `media_asset_source_digest (id, media_asset_id, digest_algorithm, source_digest, created_at)`
   with a unique constraint on `(media_asset_id, digest_algorithm, source_digest)`
   and an index on `(digest_algorithm, source_digest)`. No binary content is
   stored.
2. Inside the same transaction that commits the asset, when the verified
   pre-normalization `source_digest` differs from the published
   `content_digest`, insert the `(asset id, "sha256", source_digest)` row. Apply
   the same recording to `swap_preferred_asset`.
3. `catalog::digest_owners` and `catalog::asset_facts_by_digest` match both
   `media_asset.content_digest` and `media_asset_source_digest.source_digest`
   for non-retired Tracks. Semantic compatibility (`title_key` plus the exact
   sorted primary-Artist set) is still required before reuse.
4. A unique compatible owner matched on `source_digest` reuses the existing
   `media_asset_id` through `ensure_membership`, skipping decode verification,
   FFmpeg normalization and re-publication.

Out of scope: changes to normalization profiles, changes to the published
`content_digest`, acoustic fingerprint matching (F-12), and any wire contract
change.

## 5. Rationale

Recording the source digest is the only way to make ADR-0018-C08 true for the
formats that dominate a lossless library. A join table keeps `media_asset` as
an immutable published-object fact, supports several distinct inbound sources
that normalize to the same object, and gives the lookup an independent index.
Requiring semantic compatibility afterwards preserves the ADR-0007/ADR-0056
identity boundary: the digest proves bytes, not the Track.

## 6. Binding architectural constraints and invariants

These constraints are proposed and do not bind until the owner accepts this
record.

| Constraint ID | Required or prohibited behavior | Verification reference |
|---|---|---|
| ADR-0060-C01 | When a non-MP3 source is normalized and committed, its verified pre-normalization `(digest_algorithm, source_digest)` MUST be recorded against the committed `media_asset_id` in the same transaction. | V01 |
| ADR-0060-C02 | `digest_owners` MUST match both published `content_digest` and recorded `source_digest` for non-retired Tracks; semantic compatibility (`title_key` + exact `primary_artist_ids`) MUST still be verified before reuse. | V02 |
| ADR-0060-C03 | A unique compatible owner match on `source_digest` MUST skip full decode, FFmpeg normalization and disk re-publication, reusing the existing `media_asset_id` via `ensure_membership`. | V03 |
| ADR-0060-C04 | No binary data is stored in PostgreSQL; only digest text and scalar source metadata. The lookup row MUST cascade when its asset is deleted. | V04 |

## 7. Consequences and trade-offs

### Positive consequences

- Identical FLAC/WAV/M4A/OGG/OPUS re-imports become catalog-only membership
  operations instead of full decode and transcode jobs.
- The reuse fast path becomes consistent across formats.
- The published asset row remains immutable.

### Negative consequences and risks

- One additional insert per normalized commit inside an already-transactional
  boundary.
- The digest union may return more candidate owners; the existing semantic
  filter still decides reuse, so a source-digest hit under a different semantic
  identity enters review rather than being reused.
- A deleted or reclaimed asset must not leave a dangling lookup row; the
  cascade is mandatory.

### Compatibility and product behavior

No `/api/v1` change. The only observable difference is faster repeated imports
and the same `TrackAction::Reused`/effect accounting expected from exact-byte
reuse. Stored data gains one internal relation that is never exposed on the
wire.

## 8. Security, privacy and data integrity

The relation stores only a content digest and an algorithm name, which are
already stored for published assets. It introduces no new external input path:
the source digest is computed by the verified media probe. Foreign keys and
cascade protect referential integrity; the digest uniqueness constraint
prevents duplicate associations. No new authorization surface is added.

## 9. Performance, memory and operational implications

The lookup index makes the fast path a single indexed read over two relations.
Skipping decode and transcode removes the dominant CPU cost of a duplicate
non-MP3 import. The extra row is small and bounded by the number of distinct
source files. Deletion pays one cascaded delete per asset. Operators gain no
new required action; the migration is forward-only and reversible by dropping
the relation if the decision is reversed before data depends on it.

## 10. Implementation, migration and recovery

Implementation requires a forward migration after the current highest migration
(allocation is re-verified at implementation time), changes to
`catalog::digest_owners`, `catalog::asset_facts_by_digest`, `commit_track` and
`swap_preferred_asset`, plus ingest tests with a synthetic non-MP3 fixture.
Rollout is gated on owner acceptance and on the Track A baseline. Recovery: the
relation is derived evidence; if it is lost, normal ingestion re-records it on
the next normalized commit. No published object is deleted by rolling back.

## 11. Verification and architectural fitness

| Verification ID | Constraint(s) | Test/check or review method | Expected result | Evidence/status |
|---|---|---|---|---|
| V01 | ADR-0060-C01 | `api/tests/ingest.rs::adr_0060_identical_non_mp3_source_reuses_the_committed_asset` | Exactly one `(asset, sha256, source_digest)` row committed with the published asset | Passed 2026-12-09 |
| V02 | ADR-0060-C02 | Same test plus the pre-existing `ingest.identity_conflict` tests | No reuse or silent attachment; incompatible semantic identity enters review | Passed 2026-12-09 |
| V03 | ADR-0060-C03 | `adr_0060_identical_non_mp3_source_reuses_the_committed_asset` | Source-digest hit, `TrackAction::Reused`, no new asset, membership added | Passed 2026-12-09 |
| V04 | ADR-0060-C04 | Migration schema review; `ON DELETE CASCADE` foreign key; no binary column | Lookup rows cascade with the asset; only digest text stored | Passed by schema review 2026-12-09 (runtime deletion not separately exercised) |

## 12. Related decisions and references

| Relationship | Reference | Explanation |
|---|---|---|
| Refines | [ADR-0009](0009-storage-and-ingestion.md) | Adds derived source-digest evidence to the storage/ingestion boundary without changing media storage. |
| Refines | [ADR-0018](0018-ingestion-pipeline-as-built.md) | Makes the as-built C08 exact-byte reuse invariant true for normalized non-MP3 sources. |
| Related | [ADR-0056](0056-auto-variant-conflict-resolution.md) | Reuse still requires the ADR-0056/ADR-0007 semantic identity check. |
| Related | [ADR-0059](0059-same-slot-preferred-audio-upgrade.md) | Companion proposal for same-slot quality upgrades. |
| Evidence | `api/src/store/catalog.rs` (`digest_owners`, `asset_facts_by_digest`), `api/src/store/ingest.rs` (`commit_track`) | Observed post-normalization digest storage and pre-normalization lookup miss (defect F-09). |
| Evidence | `api/src/media/mod.rs` (`MediaStep.source`, `MediaStep.digest`) | Observed distinction between source digest and published digest. |

## 13. Decision authority and lifecycle history

| Date | Event | Authority | Reference / explanation |
|---|---|---|---|
| 2026-12-09 | Proposed | Coding agent (remediation plan DR-00) | Authored from the 2026-12-09 ingestion duplication detection review |
| 2026-12-09 | Accepted | Owner (Steven) | Owner instruction: 'proposals are accepted. proceed.' |

Accepted by the owner on 2026-12-09. Implementation and verification remain
tracked in section 11.

## 14. As-built reconstruction and outstanding decisions

This is not an as-built reconstruction. The owner accepted it on 2026-12-09 and
implementation landed the same day as migration 0094 plus the lookup and reuse
changes covered by section 11. The API prechecks passed.
