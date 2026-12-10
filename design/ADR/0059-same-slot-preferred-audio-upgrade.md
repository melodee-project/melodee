---
id: ADR-0059
title: "Same-slot preferred-audio quality upgrade"
status: Accepted
record_kind: decision
scope: component
components:
  - api
categories:
  - ingestion
  - catalog
  - quality
summary: "A strictly higher-quality re-ingest of an existing canonical Track must upgrade its preferred_asset_id through the same fenced, audited, quality-recorded path regardless of whether the arrival slot matched the Track or collided with another Track."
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
amends:
  - ADR-0018
  - ADR-0056
amended_by: []
refines: []
related_adrs:
  - ADR-0009
  - ADR-0013
  - ADR-0018
  - ADR-0052
  - ADR-0056
legacy_ids: []
qualification: "Accepted by the owner 2026-12-09. Implemented and verified by the API prechecks on 2026-12-09: same-slot upgrade, fenced swap, MQS/fingerprint/audit and editorial asset-lock suppression. See section 11."
---

# ADR 0059 — Same-slot preferred-audio quality upgrade

## 1. Context and problem statement

ADR-0056 authorizes automatic replacement of a Track's audio when a higher-quality
duplicate collides with a membership slot held by a **different** canonical Track.
The ingestion pipeline implements that comparison in
`api/src/ingest/pipeline.rs` (`quality_of` versus
`ingest_store::track_asset_quality`) and applies the replacement through
`ingest_store::swap_preferred_asset`.

The comparison is skipped when the incoming observation resolves to the **same**
canonical Track that already occupies its own slot
(`slot_occupant.filter(|occ| target_track != Some(*occ))`). The commit then relies
on `commit_track(..., adopt_if_unset: true)`, whose `COALESCE(preferred_asset_id,
$1)` keeps the incumbent. As a result, re-ingesting an album in higher quality
with the same track order never upgrades the preferred asset. This contradicts
the owner's 2026-12-08 direction that "better audio replaces" and the 2026-12-10
re-issue direction that a re-issue/re-master contributes better-quality tracks
(ADR-0058 section 4).

ADR-0018-C04 records the as-built rule "preferred-audio upgrades MUST NOT be
automatic; the reference policy keeps the incumbent until V23 calibration." That
as-built constraint was written before the owner's ADR-0056 direction and is now
inconsistent with it. Resolving the contradiction requires an explicit decision,
not a silent code change; this record proposes the resolution and identifies the
precise provisions it intends to amend.

## 2. Requirements and decision drivers

| Requirement or constraint | Source/reference | Impact on this decision |
|---|---|---|
| Better audio replaces incumbent audio | Owner instruction 2026-12-08, recorded in [ADR-0056](0056-auto-variant-conflict-resolution.md) | Same-slot arrivals must be compared, not skipped |
| "Better" means lossless > lossy > unknown, then bitrate, then sample rate | [ADR-0056](0056-auto-variant-conflict-resolution.md) section 2 | Reuse one quality tuple for every arrival path |
| A preferred-audio upgrade is a governed catalog effect | [ADR-0013](0013-quality-assessment.md) | Record the MQS assessment for the new asset |
| Every automatic decision is audited and reversible | [ADR-0056](0056-auto-variant-conflict-resolution.md) C03 | Audit old/new quality and asset ids |
| Losers are quarantined, never deleted | [ADR-0056](0056-auto-variant-conflict-resolution.md) C04 | Keep the displaced source policy consistent |
| No `/api/v1` wire change | [ADR-0016](0016-ecosystem-versioning.md) | Internal catalog behavior only |
| Attempt fencing protects every catalog write | [ADR-0018](0018-ingestion-pipeline-as-built.md) C05–C07 | The upgrade path must be fenced |

## 3. Alternatives considered

| Alternative | Advantages | Disadvantages and risks | Disposition |
|---|---|---|---|
| Keep the incumbent on same-slot re-ingest (status quo) | No change; no new upgrade path | Contradicts the owner's "better audio replaces" direction; a library re-imported at higher quality never improves; re-issue quality contribution is lost | Rejected |
| Upgrade `preferred_asset_id` on same-slot re-ingest through the fenced, audited ADR-0056 quality path | One consistent rule for every arrival; existing replace primitive reused; source of better audio is preserved; observable via audit | A same-slot arrival now performs a catalog write and a quality/fingerprint record; needs fencing and tests | Recommended |
| Always store the new bytes as a non-preferred asset and defer upgrade to a separate V23 calibration job | No ingest-time write | Wastes disk and FFmpeg CPU during a library migration; playback keeps inferior audio indefinitely; splits one policy across two systems | Not recommended |

## 4. Decision

Accepted by the owner on 2026-12-09 as proposed:

1. When an observation resolves to `TrackTarget::Existing(id)` and there is no
   slot conflict with a different Track (`slot_occupant` is `None` or
   `Some(id)`), the pipeline compares the incoming audio against the Track's
   current preferred asset using the lineage-aware quality tuple from ADR-0056
   (tier, effective bitrate, sample rate; see [ADR-0060](0060-source-digest-exact-byte-reuse.md)
   for the pre-normalization digest companion).
2. If the incoming audio is **strictly** higher quality, the pipeline publishes
   the verified bytes, calls the fenced `swap_preferred_asset`, records the MQS
   quality assessment and best-effort fingerprint evidence for the new asset,
   writes an `operations_audit` decision, and reports the Track as reused with a
   newly created asset.
3. If the incoming audio is equal or lower quality, the pipeline keeps the
   incumbent, does not publish a redundant asset object, ensures the membership
   when the slot was empty, and reports `TrackAction::Reused`.
4. The same comparison and swap path applies when an ADR-0056 collision
   resolves to `replace`; this record does not change the ADR-0056 routing
   table, only the same-slot entry condition and the shared post-swap effects.

Out of scope: cross-Track acoustic matching (ADI/F-12), changes to the
`/api/v1` wire contract, removal of the manual V23 calibration surface, and any
change to Track canonical identity or membership position.

## 5. Rationale

The owner's quality direction and the re-issue folding direction both require
that the best available audio becomes the Track's preferred audio. A special
case that silently disables the comparison for the common "same album, same
order, better rip" path makes the policy depend on an accident of slot
assignment. Reusing the existing ADR-0056 tuple, fence, quarantine and audit
machinery keeps one quality policy, one audit vocabulary and one
reversibility story. Deferring to a future calibration job would separate the
decision from the ingest evidence and delay observable playback improvement
during the migration the policy exists to serve.

## 6. Binding architectural constraints and invariants

These constraints are proposed and do not bind until the owner accepts this
record.

| Constraint ID | Required or prohibited behavior | Verification reference |
|---|---|---|
| ADR-0059-C01 | Strictly higher-quality audio for an existing Track MUST upgrade `preferred_asset_id` atomically under `AttemptFence`, regardless of whether the arrival slot matched the Track or collided with a different Track. | V01, V02 |
| ADR-0059-C02 | Equal or lower-quality audio for an existing Track MUST NOT downgrade `preferred_asset_id` and MUST NOT publish a redundant asset object; the incumbent is reused and the source is quarantined or skipped per the drop policy. | V03 |
| ADR-0059-C03 | Every automatic preferred-asset upgrade MUST write an `operations_audit` entry naming the Track, the old and new quality scores and the asset ids, and MUST record MQS quality assessment plus best-effort fingerprint evidence for the new asset. | V01, V04 |
| ADR-0059-C04 | Upgrades MUST respect an active editorial audio/asset lock where the implementation has one, and MUST never alter canonical Track identity, Track title or membership position. | V05 |

## 7. Consequences and trade-offs

### Positive consequences

- One quality rule covers collisions and same-slot re-ingests.
- Higher-quality re-imports and re-issues improve playback without manual
  intervention.
- Every upgrade is auditable and quality-recorded.

### Negative consequences and risks

- A same-slot higher-quality arrival now performs additional publication and
  post-commit records; a failure between publication and commit is covered by
  the existing orphan-object recovery path.
- Repeated lossless imports that tie on the capped tuple must not churn; the
  incumbent-wins-on-tie rule is mandatory (ADR-0056 stability rule and
  [ADR-0060](0060-source-digest-exact-byte-reuse.md)).
- The as-built ADR-0018-C04 wording becomes stale and must be amended on
  acceptance.

### Compatibility and product behavior

No `/api/v1` wire schema or operation changes. Stored catalog state changes only
by selecting a better existing published asset. Existing clients observe the
same Track, title and membership.

## 8. Security, privacy and data integrity

The upgrade path uses only catalog-owned scalar facts and already-published
bytes; it adds no new trust boundary and stores no binary data in PostgreSQL.
The fenced transaction preserves the attempt-ownership invariant: a superseded
worker cannot select a preferred asset. Lossers remain in quarantine inside the
inbound root, consistent with ADR-0056-C04.

## 9. Performance, memory and operational implications

The comparison adds one indexed point read of the preferred asset per same-slot
track. Strictly worse arrivals skip decode/FFmpeg publication, which is a net
CPU saving during duplicate-heavy migrations. Higher-quality arrivals perform
the same publication work as a first ingest. The audit row and quality records
are bounded per upgrade; no per-request unbounded labels are introduced.

## 10. Implementation, migration and recovery

Implementation is confined to `api/src/ingest/pipeline.rs`, the fenced
`swap_preferred_asset`/store helpers and their tests. No schema migration is
required for the upgrade itself; the lineage-aware quality function added under
ADR-0056 remediation is a prerequisite. Rollout is gated on owner acceptance of
this record and on the Track A bug-fix baseline. Recovery uses the existing
orphan-object reclamation and attempt-fencing behavior; a failed upgrade leaves
the incumbent preferred asset in place.

## 11. Verification and architectural fitness

| Verification ID | Constraint(s) | Test/check or review method | Expected result | Evidence/status |
|---|---|---|---|---|
| V01 | ADR-0059-C01, C03 | `api/tests/ingest.rs::adr_0059_same_slot_higher_quality_upgrades_the_preferred_asset` | `preferred_asset_id` changes, a current quality row names the new asset, `ingest.audio_upgraded` audit names the scores and asset ids | Passed 2026-12-09 |
| V02 | ADR-0059-C01 | `api/tests/ingest.rs::swap_preferred_asset_refuses_a_stale_attempt` (shared fenced primitive) | Commit/swap refused with `StaleAttempt`; incumbent unchanged | Passed 2026-12-09 |
| V03 | ADR-0059-C02 | `api/tests/ingest.rs::adr_0059_same_slot_equal_or_lower_quality_keeps_the_incumbent` | Incumbent kept for a lossy arrival and for a different lossless rip; no new asset published | Passed 2026-12-09 |
| V04 | ADR-0059-C03 | Assertions inside `adr_0059_same_slot_higher_quality_upgrades_the_preferred_asset` | One `ingest.audio_upgraded` row and one current `quality_assessment` per upgrade | Passed 2026-12-09 |
| V05 | ADR-0059-C04 | `api/tests/ingest.rs::adr_0059_active_asset_lock_suppresses_the_same_slot_upgrade` (and the replace-branch lock guard) | Upgrade suppressed and audited; incumbent and membership unchanged | Passed 2026-12-09 |

## 12. Related decisions and references

| Relationship | Reference | Explanation |
|---|---|---|
| Amends | [ADR-0018](0018-ingestion-pipeline-as-built.md) | Accepted amendment of C04 ("preferred-audio upgrades MUST NOT be automatic"); the reciprocal `amended_by` link is recorded on ADR-0018. |
| Amends | [ADR-0056](0056-auto-variant-conflict-resolution.md) | Accepted extension of the replace/same-slot quality rule and the post-swap MQS/fingerprint effects; the reciprocal `amended_by` link is recorded on ADR-0056. |
| Related | [ADR-0009](0009-storage-and-ingestion.md) | Physical publication and recoverable ingestion boundary reused by the upgrade path. |
| Related | [ADR-0013](0013-quality-assessment.md) | MQS assessment recorded for the new preferred asset. |
| Related | [ADR-0052](0052-membership-variant-conflict-review.md) | Slot conflict routing precedes any quality decision. |
| Related | [ADR-0060](0060-source-digest-exact-byte-reuse.md) | Companion proposal that makes exact-byte reuse independent of the incumbent format. |
| Evidence | `api/src/ingest/pipeline.rs` | Observed same-slot filter and `adopt_if_unset: true` behavior (defect F-08). |

## 13. Decision authority and lifecycle history

| Date | Event | Authority | Reference / explanation |
|---|---|---|---|
| 2026-12-09 | Proposed | Coding agent (remediation plan DR-00) | Authored from the 2026-12-09 ingestion duplication detection review |
| 2026-12-09 | Accepted | Owner (Steven) | Owner instruction: 'proposals are accepted. proceed.' |

Accepted by the owner on 2026-12-09. Implementation and verification remain
tracked in section 11.

## 14. As-built reconstruction and outstanding decisions

This is not an as-built reconstruction. The owner accepted it on 2026-12-09 and
implementation landed the same day. The same-slot upgrade, fenced swap,
post-swap MQS/fingerprint/audit and asset-lock suppression are covered by the
tests in section 11 and passed the API prechecks. The V23 calibration surface
remains available as a manual override.
