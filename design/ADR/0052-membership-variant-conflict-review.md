---
id: ADR-0052
title: "Membership slot variant conflicts enter the review queue"
status: Accepted
record_kind: decision
scope: "component"
components:
  - "api"
categories:
  - "ingestion"
  - "catalog-identity"
  - "review"
summary: "When an ingest observation's (release, disc, position) slot is already held by a different canonical Track, the observation opens an ingest.membership_variant_conflict review case instead of hard-failing the job; a resolved case subsumes the observation."
date_recorded: "2026-12-07"
date_proposed: "2026-12-07"
date_accepted: "2026-12-07"
date_rejected: null
date_superseded: null
decision_authority: "project owner"
decision_reference: "Owner instruction in the 2026-12-07 engineering session: owner approved the proposal that membership position collisions with a different Track variant open a review case carrying both variants and the digest evidence, resolving through the existing review workflow."
status_authority: "project owner"
status_reference: "Owner instruction in the 2026-12-07 engineering session (affirmative reply to the presented decision)."
supersedes: []
superseded_by: []
amends: []
amended_by:
  - ADR-0056
refines: []
related_adrs:
  - "ADR-0004"
  - "ADR-0051"
legacy_ids: []
qualification: "Implemented in api/src/ingest/pipeline.rs and api/src/store/ingest.rs with an integration test in api/tests/ingest.rs; production qualification of the 2026-12-07 incident backlog remains open."
---

# ADR 0052 — Membership slot variant conflicts enter the review queue

## 1. Context and problem statement

Automatic and manual ingestion resolve each Track's canonical identity as
normalized title plus the exact primary-Artist set, resolve byte identity by
content digest, and commit memberships under a unique
`(release, disc, position)` slot. The engine already routes semantic
duplicates into the review queue: digest owners with incompatible identity open
`ingest.identity_conflict`, multiple compatible owners open
`ingest.identity_ambiguous`, and an operator decision can accept a distinct
Track (`TrackTarget::ReviewedDistinct`).

One collision shape was not covered. When a release already holds a membership
at a position and the new observation resolves to a *different* canonical Track
for that position, `commit_track` and `ensure_membership` return
`StoreError::MembershipPositionTaken`, which previously failed the whole job
with `store.membership.position_taken` until attempts were exhausted. The 2026-12-07
incident produced 20 such albums: race-era partial runs committed memberships
under tag-derived titles while later observations of the same directories
resolved to truncated filename-derived titles, so the slot holder and the
observation were different Tracks. The job hard-failed, no review case was
opened, and the queue silently stranded the releases.

This contradicts the established product direction that ambiguous ingestion
evidence has an actionable review path (DECISIONS D18, D31, D39) and leaves
operators without the keep/merge decision surface they expect for duplicate
handling.

## 2. Requirements and decision drivers

| Requirement or constraint | Source/reference | Impact on this decision |
|---|---|---|
| Ambiguous cases have an actionable review path | [api/design/DECISIONS.md](../../api/design/DECISIONS.md) D18 | Slot conflicts must surface as review cases, not terminal job failures |
| Incomplete/ambiguous sources enter resolution/review rather than invented placeholders | DECISIONS D31 | The conflicting observation is retained for review; no silent merge or placeholder title |
| Equivalent Tracks reconcile memberships independently; ties/uncertainty retain incumbent or review | DECISIONS D39 | The incumbent membership stays authoritative until an operator decides |
| Review cases are bounded, replayable and audited | [design/ADR/0004](0004-automatic-ingest.md), [api/src/store/review.rs](../../api/src/store/review.rs) | Reuse `ingestion_review` with stable reason code and idempotent keying |
| Publication must not orphan objects for undecided cases | [ADR-0047](0047-inbound-sibling-of-volume.md) storage boundary | The conflict check runs before media publication for undecided observations |

## 3. Alternatives considered

| Alternative | Advantages | Disadvantages and risks | Disposition |
|---|---|---|---|
| Keep hard-failing with retries | No new code paths | Strands valid releases; attempts exhaust silently; violates D18 | Rejected |
| Auto-merge the variant Track into the incumbent (preferred-asset re-point or membership rewrite) | Unattended convergence | Silently rewrites canonical catalog state on inferred evidence; loses the distinct-observation record | Rejected |
| Auto-adopt the incumbent as the observation (skip the new Track entirely, no review) | Simple convergence | Hides the evidence divergence; an operator can never see that two identities claimed the slot | Rejected |
| Open a review case; unresolved observations publish nothing; a resolved case subsumes the observation | Uses the existing bounded review machinery and audit trail; incumbent stays authoritative; matches D18/D31/D39 | Requires operator action for convergence | Selected |
| Catch `MembershipPositionTaken` at the store call sites and roll back after publication | Single interception point | Published object would orphan until storage-boundary GC; conflicts with the pre-publication decision invariant | Rejected |

## 4. Decision

When an ingestion observation's membership slot `(release, disc, position)` is
already occupied by a Track different from the one the observation resolves
to (including `New` and `ReviewedDistinct` targets):

1. The observation MUST NOT fail the job with `store.membership.position_taken`
   and MUST NOT publish its object while the case is unresolved.
2. The pipeline MUST open (or replay) an `ingestion_review` case with reason
   code `ingest.membership_variant_conflict`, subject the candidate Track's
   public id, the observed source path and `track_title` as the missing-field
   evidence, and record the Track report as `Review`.
3. If a case for the same operation generation and subject with that reason is
   `resolved`, the observation is subsumed: the incumbent membership is kept,
   no Track, asset or membership row is created, and the Track report is
   `Reused` against the incumbent Track. `rejected` or an open case keeps the
   observation blocked as in (2).
4. The rest of the job continues: other Tracks publish normally and the job's
   terminal effects reflect the partial publication, exactly as the existing
   identity-conflict flow behaves.

Unchanged: Track identity, asset digest identity, `ingest.identity_conflict`
and `ingest.identity_ambiguous` behavior, the review resolution endpoint, and
the `MembershipPositionTaken` store error itself (it remains the storage-layer
guard for races between the pre-check and the commit).

## 5. Rationale

The owner expects duplicate ingestion to run a series of tests and keep or
merge with evidence. The engine already does this at the Track and asset
layers; the slot layer was the missing test. Reusing the bounded review queue
keeps the decision auditable and reversible (the incumbent membership is never
mutated implicitly), satisfies D18/D31/D39, and converts a silent stranded
backlog into an operator-visible queue. Resolved-subsume semantics keep
incumbents authoritative, matching D39's "ties/uncertainty retain incumbent or
review".

## 6. Binding architectural constraints and invariants

| Constraint ID | Required or prohibited behavior | Verification reference |
|---|---|---|
| ADR-0052-C01 | An observation whose slot is held by a different Track MUST NOT be committed, published or hard-failed while its review case is open; it MUST open/replay `ingest.membership_variant_conflict` and report `Review`. | V01 |
| ADR-0052-C02 | With a `resolved` case for the same operation generation and subject, the observation MUST be subsumed: incumbent membership kept, zero new Track/asset/membership rows, report `Reused`. | V02 |
| ADR-0052-C03 | The conflict check MUST run before media publication for unresolved cases, so no object is orphaned by the decision. | V01 |
| ADR-0052-C04 | The incumbent membership MUST NOT be mutated implicitly by this path. | V02 |
| ADR-0052-C05 | Jobs containing slot-conflict observations MUST continue processing their remaining Tracks. | V01 |

## 7. Consequences and trade-offs

### Positive consequences

- Slot conflicts become an actionable admin-UI queue item with source path,
  subject and field evidence instead of a silently stranded failed job.
- Resolved cases converge unattended on re-run (subsume), closing the backlog
  without catalog surgery.
- No new wire surface: `reason_code` is free-form text and review queues are
  already exposed generically; no contract or binding regeneration required.

### Negative consequences and risks

- Convergence for unresolved cases still requires an operator decision; this
  is deliberate and matches the identity-conflict policy.
- The pre-check can be raced by a concurrent job occupying the slot between
  check and commit; the store-level `MembershipPositionTaken` guard still
  fails that rare attempt, and the next run converts it into a review case.
  Accepted risk.
- Subsume reports reference the incumbent Track without its asset; the report
  is informational and carries the digest of the observed bytes for evidence.

### Compatibility and product behavior

Additive behavior change inside ingestion. Published `/api/v1` operations,
schemas and stored rows are unchanged; existing review tooling lists and
resolves the new reason code without modification. Rollback is a binary
rollback: the pre-check disappears and the store guard behavior of previous
releases resumes.

## 8. Security, privacy and data integrity

No new trust boundary, secret or external input. Review cases stay inside the
existing authorization model (administrative review queue). The path never
stores binary evidence and never mutates the incumbent catalog row implicitly,
preserving catalog integrity and the audit trail.

## 9. Performance, memory and operational implications

One additional indexed point-read per Track observation
(`release_membership (release_id, disc_number, position)` unique index), on a
path that already performs heavier digest and probe work. No measurable
throughput change expected. Operationally, admins see a new stable reason code
in the existing review queue; no schema migration is required.

## 10. Implementation, migration and recovery

- `api/src/store/ingest.rs`: new `membership_occupant` helper (point-read of
  the slot's Track).
- `api/src/ingest/pipeline.rs`: occupant pre-check on the exact-reuse branch
  and after target resolution, before publication; shared review/subsume
  handling; reason constant `ingest.membership_variant_conflict`.
- No migration, no configuration change. Rollback is a binary rollback.
- Production backlog (2026-12-07 incident): releases stranded by
  `store.membership.position_taken` surface as review cases on the next run
  after upgrade and are resolved or subsumed through the existing workflow.

## 11. Verification and architectural fitness

| Verification ID | Constraint(s) | Test/check or review method | Expected result | Evidence/status |
|---|---|---|---|---|
| V01 | C01, C03, C05 | `api/tests/ingest.rs` integration test: occupied slot with a different-title observation on distinct bytes | Review `ingest.membership_variant_conflict`, zero rows created, job continues | Planned (this change) |
| V02 | C02, C04 | Same test after `resolve_review`: re-run subsumes | Zero new rows, report `Reused`, incumbent membership untouched | Planned (this change) |
| V03 | all | `make -C api prechecks`, `python3 scripts/adr.py check`, `make contracts-check` | Green | Planned (this change) |

## 12. Related decisions and references

| Relationship | Reference | Explanation |
|---|---|---|
| related | [ADR-0004](0004-automatic-ingest.md) | Automatic ingestion publishes only accepted, reviewed evidence |
| related | [ADR-0051](0051-auto-ingest-quiescence-gate.md) | The gate decides when a source may be enqueued; this record decides how its slot conflicts surface |
| requirement | [api/design/DECISIONS.md](../../api/design/DECISIONS.md) D18, D31, D39 | Actionable review path for ambiguous ingestion evidence |
| evidence | 2026-12-07 production incident | 20 albums stranded by `store.membership.position_taken` |

## 13. Decision authority and lifecycle history

The owner was presented with the collision shape, the gap against the
duplicate-handling expectation, and the proposed review-case fix, and replied
with an affirmative instruction in the 2026-12-07 engineering session. That
direct instruction authorizes this precise decision; the agent authored the
record.

| Date | Event | Authority | Reference / explanation |
|---|---|---|---|
| 2026-12-07 | Proposed | engineering agent | Authored from the incident analysis and the presented proposal |
| 2026-12-07 | Accepted | project owner | Affirmative reply to the presented decision in the 2026-12-07 session |

## 14. As-built reconstruction and outstanding decisions

This is not an as-built reconstruction. Outstanding: production qualification
of the 2026-12-07 stranded backlog after the fix ships; no other unresolved
questions.