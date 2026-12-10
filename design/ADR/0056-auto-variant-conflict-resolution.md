---
id: ADR-0056
title: "Auto-resolution of membership variant conflicts"
status: Accepted
record_kind: decision
scope: component
components:
  - api
categories:
  - ingestion
  - catalog
summary: "Membership slot variant conflicts resolve automatically by identity-first routing (replace on better audio, merge as end addition, or quarantine the loser) instead of entering the human review queue by default."
date_recorded: "2026-12-08"
date_proposed: "2026-12-08"
date_accepted: "2026-12-08"
date_rejected: null
date_superseded: null
decision_authority: owner
decision_reference: "Owner approval in project conversation, 2026-12-08 ('ADR-0056 approved')"
status_authority: owner
status_reference: "Owner approval in project conversation, 2026-12-08"
supersedes: []
superseded_by: []
amends:
  - ADR-0052
amended_by:
  - ADR-0059
refines: []
related_adrs:
  - ADR-0009
legacy_ids: []
qualification: "Owner-directed 2026-12-08 during the full-library migration: the owner selected the three-way outcome space (merge at end, replace slot, or remove the conflict) and defined 'better' as higher-quality audio; implementation shipped in API 1.4.9; accepted by the owner on 2026-12-08."
---

# ADR 0056 — Auto-resolution of membership variant conflicts

## 1. Context and problem statement

ADR-0052 routes a membership slot variant conflict — an observation's
`(release, disc, position)` slot held by a different canonical Track — into
the human review queue. During the 2026-12-07/08 full-library migration the
old library proved to contain many second editions of albums already in the
catalog. Both drops resolve to the same canonical release, and the second
edition's tracklist collides position-by-position, generating 4,473 review
cases across 311 release directories within hours. Human review at that rate
is not a resolution strategy; the queue buries the cases that need judgment
(artist membership variants) behind edition bookkeeping.

The owner directed the correction on 2026-12-08: conflicts should resolve
automatically with exactly three outcomes — merge the conflicting track at
the end of the release, replace the track in place when the incoming audio is
better, or remove (quarantine) the incoming file — with "better" defined as
higher-quality audio, and every decision logged.

## 2. Requirements and decision drivers

| Requirement or constraint | Source/reference | Impact on this decision |
|---|---|---|
| Human review reserved for genuine ambiguity | Owner observation 2026-12-08 | Auto-resolve the routable majority |
| Three outcomes only: merge-end, replace-slot, remove | Owner instruction 2026-12-08 | Routing table is closed |
| "Better" = higher-quality audio | Owner instruction 2026-12-08 | Lossless > lossy > unknown, then bitrate, then sample rate |
| Never duplicate a song inside a release | ADR-0052 slot invariant | Identity test routes before slot comparison |
| Decisions must be logged and reversible | Owner instruction 2026-12-08 | `operations_audit` row per decision; losers quarantined, not deleted |

## 3. Alternatives considered

| Alternative | Advantages | Disadvantages and risks | Disposition |
|---|---|---|---|
| Keep ADR-0052 human review | Maximum caution | Queue grows unbounded during migration; judgment cases buried | Rejected |
| Release editions model (release group, per-edition tracklists) | Edition-pure | Catalog-model change, new ADR, far larger scope | Not now |
| Identity-first auto-routing with quality tiebreak | Zero-touch majority; coherent releases; small change | Hybrid tracklists possible when a genuinely different edition merges | Recommended |

## 4. Decision

Accepted (owner-directed; accepted 2026-12-08):

1. On a membership variant conflict the pipeline routes by track identity
   (normalized title + exact primary-artist set) before any slot comparison:
   - **Same song committed to this release**: compare audio quality. Incoming
     strictly better → publish the incoming bytes and swap the incumbent
     Track's preferred asset (slot replacement; displaced asset is reclaimed
     by the orphan-object path). Otherwise → quarantine the incoming file.
   - **Same song committed to another release**: merge — add an end-of-disc
     addition membership reusing the canonical Track; quarantine nothing.
   - **Byte-identical owner already committed to this release**: quarantine
     the redundant placement (identical quality, no reason to displace).
   - **Byte-identical owner not committed here**: merge as an end addition.
   - **Genuinely new song**: append as an end-of-disc addition
     (`is_addition`) and publish normally.
2. Quality score is `(tier, bitrate_kbps, sample_rate_hz)` with tier
   lossless=2, lossy=1, unknown=0; ties go to the incumbent (stability).
3. Every auto-decision writes an `operations_audit` row
   (`ingest.variant_resolved`) naming the outcome and the compared scores,
   and closes open variant reviews for the source path.
4. Losers are moved to a sibling `.quarantine-variant-conflicts` directory
   under the inbound root (same filesystem, skipped by scans), never deleted.
5. Ambiguous evidence (multiple compatible candidates, identity ambiguity)
   keeps the ADR-0052 human-review path unchanged.

## 5. Rationale

Identity-first routing makes the common migration cases (second rips, second
editions, redundant placements) zero-touch while preserving the two invariants
that matter: no song twice in a release, and the best available audio per
slot. Quality comparison only ever runs between same-identity candidates, so
"replace" can never swap in a different song. Editions-purity is explicitly
out of scope; the logged audit makes every automatic decision reversible.

## 6. Binding architectural constraints and invariants

| Constraint ID | Required or prohibited behavior | Verification reference |
|---|---|---|
| ADR-0056-C01 | A conflict MUST NOT enter review when routing is unambiguous | V01, V02 |
| ADR-0056-C02 | Replace MUST publish verified bytes and swap preferred asset; membership MUST NOT be written at the arrival slot | V01 |
| ADR-0056-C03 | Every auto-decision MUST be audited and MUST close open reviews for the source | V01 |
| ADR-0056-C04 | Losers MUST be quarantined within the inbound root, not deleted | V01 |

## 7. Consequences and trade-offs

### Positive consequences

- The variant-conflict review queue stops growing during migration; the 4,473
  existing cases drain on re-ingest.
- Releases converge on the best audio per song without operator work.

### Negative consequences and risks

- A genuinely different edition becomes a union (incumbent tracklist +
  appended extras) rather than a replacement; accepted by the owner for this
  product.
- Hybrid tracklists are possible where identity matches but ordering differs;
  ordering is never rewritten, only additions and asset swaps.

### Compatibility and product behavior

No wire contract change. Review queue volume drops; catalog membership for
affected releases changes per the routing table; audit log records each
change.

## 8. Security, privacy and data integrity

Quarantine preserves the original bytes outside the watched tree, so
automatic decisions remain recoverable. Publication keeps digest verification
and attempt fencing; swaps happen in one transaction.

## 9. Performance, memory and operational implications

No new jobs or schedules. Replacement publishes one extra object per winning
conflict; orphan reclaim disposes displaced objects. Operators inspect
`operations_audit` action `ingest.variant_resolved` for the decision trail.

## 10. Implementation, migration and recovery

`api/src/ingest/pipeline.rs` (routing at both conflict sites), store helpers
in `api/src/store/{ingest,review,operations}.rs`. Shipped in API 1.4.9. The
existing case backlog drains by resetting `auto_ingest_album_state` for the
affected release directories so the watcher re-ingests them under the new
routing. Recovery: quarantine directories retain all losers; audit rows name
every change; rollback is reverting the commit.

## 11. Verification and architectural fitness

| Verification ID | Constraint(s) | Test/check or review method | Expected result | Evidence/status |
|---|---|---|---|---|
| V01 | C01–C04 | Production batch re-ingest of 311 affected releases | Reviews drain; audit rows written; quarantine populated | Planned post-deploy |
| V02 | C01 | Auto-ingest suite (disposable cluster) | No regression | Passed (3/3) |
| V03 | C02, C03 | Code review of routing | Replace writes no membership; audit per decision | Passed (review) |

## 12. Related decisions and references

| Relationship | Reference | Explanation |
|---|---|---|
| amends | [ADR-0052](0052-membership-variant-conflict-review.md) | Replaces human-review default with auto-routing; keeps review for ambiguity |
| related | [ADR-0009](0009-storage-and-ingestion.md) | Storage and ingestion boundaries |
| requirement | Owner instruction 2026-12-08 | Three outcomes; "better" = higher-quality audio; logged decisions |

## 13. Decision authority and lifecycle history

| Date | Event | Authority | Reference / explanation |
|---|---|---|---|
| 2026-12-08 | Proposed | Coding agent on owner instruction | Owner selected the outcome space and quality definition during the migration; record presented for acceptance |
| 2026-12-08 | Accepted | Owner | Owner approved the record in project conversation ("ADR-0056 approved") |

## 14. As-built reconstruction and outstanding decisions

Not an as-built reconstruction. Outstanding: owner acceptance; possible future
release-editions model if union tracklists ever prove unsatisfactory.