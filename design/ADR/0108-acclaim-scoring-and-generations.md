---
id: ADR-0108
title: "Acclaim scoring, competition ranking and atomic score generations"
status: Accepted
record_kind: decision
scope: component
components:
  - api
categories:
  - scoring
  - reporting
  - persistence
  - performance
summary: "Acclaim uses exact pure-Rust 256-bit integer arithmetic into BIGINT micro-points, competition ranking, atomic generations and explainable count/cohort Accolades."
date_recorded: "2026-12-24"
date_proposed: "2026-12-24"
date_accepted: "2026-12-24"
date_rejected: null
date_superseded: null
decision_authority: "Project owner"
decision_reference: "Direct owner instruction in the 2026-12-24 session authorizing Stage S1 of design/curations/AGENT-IMPLEMENTATION-PLAN.md after approving the ratified design/curations/ architecture at commit ab832af."
status_authority: "Project owner"
status_reference: "The same direct owner instruction in the 2026-12-24 session."
supersedes: []
superseded_by: []
amends: []
amended_by: []
refines:
  - ADR-0014
related_adrs:
  - ADR-0007
  - ADR-0039
  - ADR-0043
  - ADR-0106
legacy_ids: []
qualification: "Accepted 2026-12-24. Implementation and verification are tracked by stages S2, S3, S6 and S9; the formula is a reviewable profile v1 and calibration evidence remains separate."
---

# ADR 0108 — Acclaim scoring, competition ranking and atomic score generations

## 1. Context and problem statement

Acclaim measures recognition in a selected corpus of Curations. It is not a
probability, a percentage, a quality score or a statement about ownership. A
Release can be acclaimed even when missing, and ownership or Wanted state must
never change its points. The score must be deterministic and explainable, including
for a selected subset of sources, repeated imports and tied published ranks.

Floating-point square roots and decimal database arithmetic can produce
platform-dependent rounding and make exact historical comparisons difficult. The
feature also needs to rebuild scores when weights, exclusions, editions or the
profile change without exposing a half-built ranking, and without losing the
previous generation when a rebuild fails.

## 2. Requirements and decision drivers

| Requirement or constraint | Source/reference | Impact on this decision |
|---|---|---|
| Score is based only on eligible recognition evidence | [ACCLAIM](../../design/curations/ACCLAIM.md), [PRD](../../design/curations/PRD.md) | Ownership, Wanted, plays and rating are filters only |
| Positive rank uses `10 + 90 / sqrt(r)`, weighted by source and Curation | [ACCLAIM](../../design/curations/ACCLAIM.md) | Formula is protocol for exact arithmetic |
| No floating-point `sqrt` and no database binary data | [ACCLAIM](../../design/curations/ACCLAIM.md), ADR-0008 | Use a pure-Rust 256-bit integer implementation |
| Scores and ranks must be reproducible and explainable | [ACCLAIM](../../design/curations/ACCLAIM.md) | Persist profile/input versions and generation identity |
| Selected scope recomputes; filters happen after ranking | [ACCLAIM](../../design/curations/ACCLAIM.md) | Store per-contribution exact points and aggregate by chosen scope |
| Rebuilds must not expose mixed generations | [SPEC](../../design/curations/SPEC.md) | Atomic active-generation switch and retained rollback generation |
| Reports and exports must agree at one snapshot | [REPORTS](../../design/curations/REPORTS.md) | Rank, totals and explanations share the same input snapshot |

## 3. Alternatives considered

| Alternative | Advantages | Disadvantages and risks | Disposition |
|---|---|---|---|
| Floating-point computation in API or UI | Simple | Platform-dependent rounding and non-reproducible six-decimal evidence | Rejected |
| PostgreSQL `NUMERIC` formula or extension | Central SQL computation | Different arithmetic path, portability and SQL injection of scoring policy | Rejected for scoring |
| Precompute only global totals | Fast global report | Cannot recompute arbitrary selected scopes or explain newer evidence | Rejected |
| Pure integer micro-points with per-Curation contributions and generations | Exact, explainable, rebuildable | More storage and generation lifecycle work | Selected |
| Display a rank for tracking-only or unscored membership | Looks complete | Fabricates recognition | Prohibited |

## 4. Decision

1. **Scoring profile v1.** For each eligible pair of reference and distinct
   Curation, use the designated active edition. Let `W = sourceWeight ×
   curationWeight`, each in `[0, 10]` with at most four decimal places. A positive
   published rank `r` contributes `W × (10 + 90 / sqrt(r))`. A confirmed unranked
   inclusion or a named tier without an exact ordinal contributes `W × 10`. No
   confirmed membership contributes zero. Missing, Partial, Wanted and Ignored do
   not alter points.
2. **Exact arithmetic.** Weights are parsed as fixed-point integers and the
   square-root expression is evaluated with a pure-Rust, `#![forbid(unsafe_code)]`
   256-bit unsigned integer implementation using Newton–Raphson `isqrt`. The
   intermediate precision is at least 28–30 significant decimal digits; the
   contribution is rounded half-up to six decimal places and stored as
   `BIGINT` micro-points (`10^-6` point units). No `f64`/`f32` square root or
   floating-point formula path is permitted. Display formatting uses two decimal
   places, half-up; exact six-place values remain available in explanations.
3. **Evidence and deduplication.** A reference contributes at most once per
   Curation. Repeated entries collapse to the best valid exact rank, else one
   inclusion; source rows stay available and discarded repeats are explained.
   Shared ranks apply to each distinct Release. A combined multi-Release placement
   requires reviewed splitting before each reference earns the shared rank.
   Distinct publisher count is separate from Curation count. Aggregate sources and
   narrow/short-list imports are default tracking-only or warned unless explicitly
   reviewed; `scoringSuggested: false` is persisted and enforced.
4. **Scopes and ranking.** Global uses all authorized contributing Curations.
   Selected recomputes from the chosen subset's contributions. Competition ranking
   uses exact total micro-points descending, for example `1, 2, 2, 4`; peers are
   ordered by contributing Curation count, best known rank (null last), then stable
   public reference ID. Ties remain visible. Top-N returns at most N rows with an
   explicit boundary-tie notice; an include-all-ties option returns all positions.
   A Curation's Top 10 means published rank `<= 10`, not a truncated result set.
   Filtering by ownership, Artist, year or appearances happens after scoring and
   scope rank; a missing cohort retains its scope rank.
5. **Generations.** Contributions, summaries, profile/input versions, ranks and
   Accolades belong to an immutable generation. Rebuilds prepare a non-visible
   generation, validate affected totals and switch the active generation
   atomically; a failed or cancelled build leaves the previous generation usable
   for rollback. Reads and exports identify their generation, snapshot and profile
   so results cannot combine old and new inputs. Recalculation does not mutate
   historical reports or ownership.
6. **Accolades.** Count-based facts include first places, Top 10 placements and
   total distinct active memberships, with “Featured in” and “Scored by” kept
   separate. Co-issued/cohort distinctions require a labelled cohort, denominator,
   date and rank; tiny cohorts are suppressed. Proposed Top 1% qualification
   requires at least 100 scored Releases and rank `<= floor(N/100)`. An unscored
   Release is unranked and never receives a fabricated rank of zero.
7. **Storage and query shape.** Contribution rows carry generation, Curation,
   reference, chosen entry, eligible rank, edition target count, source and weights
   and inclusion/exclusion reason, with at most one effective row per generation,
   Curation and reference. Add the covering index
   `(generation_id, curation_id, reference_id) INCLUDE (score_micros, eligible_rank, source_id)`
   for selected-scope aggregate access. Explanations include profile, generation,
   input snapshot, raw memberships, counts, rank evidence, weights, contribution,
   exclusions and links. Selected/global totals use exact integer aggregation with
   range checks; no float conversion is introduced at a boundary.

## 5. Rationale

Integer micro-points make the six-decimal value a stable fact rather than a
platform-dependent rendering. Storing one contribution per Curation allows global
and arbitrary selected scopes to share one calculation while retaining explanation
and boundary ties. Generations isolate expensive or failed rebuilds and make
rollback explicit. The formula deliberately uses absolute rank rather than list
length, so list length and scope are retained for later calibration instead of
being silently folded into the score.

## 6. Binding architectural constraints and invariants

| Constraint ID | Required or prohibited behavior | Verification reference |
|---|---|---|
| ADR-0108-C01 | The scoring formula MUST use the pure integer `U256`/`isqrt` path and MUST NOT use floating-point `sqrt` or floating-point scoring arithmetic. | V01 |
| ADR-0108-C02 | Contributions/totals MUST be stored and compared as exact integer micro-points, with half-up six-place rounding and deterministic two-place display formatting. | V02 |
| ADR-0108-C03 | A reference MUST contribute at most once per Curation per generation; repeated evidence MUST be collapsed and explained, and no membership may receive a fabricated rank. | V03 |
| ADR-0108-C04 | Global and selected scopes MUST use the defined contribution evidence; filtering MUST occur after scoring/ranking and MUST preserve scope rank. | V04 |
| ADR-0108-C05 | Competition ranks, boundary ties and peer ordering MUST follow the specified deterministic rules, including tie-visible Top-N options. | V05 |
| ADR-0108-C06 | Score rebuilds MUST create immutable generations and switch atomically; failed, cancelled or stale builds MUST NOT expose partial results or destroy the prior usable generation. | V06 |
| ADR-0108-C07 | Ownership, preferences, playback, ratings and MQS MUST NOT change Acclaim; tracking-only evidence MUST be visibly distinct from scoring evidence. | V07 |
| ADR-0108-C08 | Count and cohort Accolades MUST require the stated evidence, cohort and denominator; small or unlabeled cohorts MUST NOT be presented as ranked distinctions. | V08 |
| ADR-0108-C09 | Contribution and summary schemas MUST include the required covering index and MUST remain free of binary database columns. | V09 |

## 7. Consequences and trade-offs

### Positive consequences

- Exact, testable scores with reproducible tie and rounding behavior.
- One contribution model supports global, selected, cohort and explanation paths.
- Rebuild/rollback is independent of ownership and historical reporting.

### Negative consequences and risks

- Generation storage and cleanup add operational state.
- The proposed formula treats first place in a short list like first in a long
  list at equal weight; calibration is required before freezing future defaults.
- Selected-scope queries require careful indexing and snapshot handling at scale.

### Compatibility and product behavior

This is additive API reporting behavior under `/api/v1`; existing ownership and
reporting APIs are unchanged. It is not a content score, quality authority or
deletion signal. The initial profile is proposed v1, and parameter changes are
previewable, versioned, audited and never silently restated against historical
snapshots. Product/component versions and contract versioning follow ADR-0016;
this record does not create a release.

## 8. Security, privacy and data integrity

Authorization is checked before scores, ranks, counts, explanations or exports are
computed. Scope cannot expose private memberships or another actor's data. Stored
formula inputs and generation metadata are server-owned; clients cannot supply
computed totals or override server ranks. Imported weights are suggestions and
scoring toggles require authorized review. Explanations expose only sanitized
evidence and linked authorised resources. No result caches are shared across
authorization scopes, and no score ever authorizes catalog deletion or identity
merging.

## 9. Performance, memory and operational implications

Global common totals are precomputed; selected scopes use the covering index and
bounded pages, with exact aggregation rather than a client calculation. Rank
computation and input-version checks are measured for the 20-Curation selected
scope and the 500k-entry workload. Generation builds are bounded, cancellable and
restartable, and queue/lag/generation-age metrics are observable. A read may serve
the previous coherent generation with a clear stale/recalculation indicator while
the replacement builds; it must not mix contributions from generations. Measured
targets and any misses are recorded in T20 evidence rather than asserted here.

## 10. Implementation, migration and recovery

Additive migrations after `0123` create contribution, generation, summary and
supporting indexes; every migration is manually registered and contains no
binary columns. The pure arithmetic lives in a domain module with no I/O. Store
code builds generations transactionally or through a durable worker using the
existing job infrastructure, records profile and input versions, and switches only
after validation. A failed activation leaves the previous generation and edition
usable. Repair can rebuild derived generations from stored facts without changing
media, ownership or historical reports. The detailed arithmetic, schema and
sequence are in the implementation plan and the Acclaim specification.

## 11. Verification and architectural fitness

| Verification ID | Constraint(s) | Test/check or review method | Expected result | Evidence/status |
|---|---|---|---|---|
| V01 | ADR-0108-C01 | Domain source guard plus arithmetic property/vector tests | No floating-point sqrt; exact integer results across edge ranges | Planned |
| V02 | ADR-0108-C02 | Golden vectors from `expected-acclaim.csv`, rounding and formatter tests | All ten exact totals and deterministic display/explanation strings | Planned |
| V03 | ADR-0108-C03 | Repeated rows, ties, combined entries and rescore tests | One contribution per pair; complete evidence and no fabricated rank | Planned |
| V04 | ADR-0108-C04 | Global/selected/filtered cohort tests | Correct recomputation versus post-rank filtering | Planned |
| V05 | ADR-0108-C05 | Competition, boundary-tie and ordering tests | `1,2,2,4`, visible boundary ties and stable peer order | Planned |
| V06 | ADR-0108-C06 | Build failure, cancellation, retry and rollback tests | Prior generation remains usable; no mixed snapshot | Planned |
| V07 | ADR-0108-C07 | Ownership/preference/playback change tests | Acclaim unchanged; tracking-only visibly excluded from score | Planned |
| V08 | ADR-0108-C08 | Count/cohort Accolade fixtures | Correct counts and requirements; small cohorts suppressed | Planned |
| V09 | ADR-0108-C09 | Migration/schema and query-plan checks | Covering index present; no binary column | Planned |

Implementation and qualification are not yet claimed. The initial profile is
reviewable calibration until measured source-mix evidence supports a later change.

## 12. Related decisions and references

| Relationship | Reference | Explanation |
|---|---|---|
| Refines | [ADR-0014](0014-reporting-by-design.md) | Adds Curation recognition as a source-captured report fact |
| Related | [ADR-0007](0007-canonical-catalog.md) | References target canonical Releases without creating phantom rows |
| Related | [ADR-0039](0039-entity-artist-release-listener-state.md) | Keeps recognition independent of listener state |
| Related | [ADR-0043](0043-instance-wide-statistics-surface.md) | Shares reporting authorization and qualification discipline |
| Related | [ADR-0106](0106-curation-reference-and-collection-model.md) | Collection evidence is separate from scoring evidence |
| Requirement | [ACCLAIM](../../design/curations/ACCLAIM.md), [REPORTS](../../design/curations/REPORTS.md), [SPEC](../../design/curations/SPEC.md) | Formula, scope, report and generation requirements |

## 13. Decision authority and lifecycle history

| Date | Event | Authority | Reference / explanation |
|---|---|---|---|
| 2026-12-24 | Proposed and accepted | Project owner | Direct owner instruction authorizing Stage S1 for the ratified architecture at `ab832af`; additive record |

## 14. As-built reconstruction and outstanding decisions

This is not an as-built reconstruction. It is the owner-authorized scoring
direction. Exact internal function names, generation table names and index
maintenance details remain implementation choices within these constraints.
Profile calibration, source-mix bias and production performance are separate
qualification work; tests and benchmark evidence must not be inferred from this
accepted record.
