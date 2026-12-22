---
id: ADR-0087
title: "Featured-artist extraction from Track titles"
status: Accepted
record_kind: decision
scope: component
components:
  - api
categories:
  - catalog
  - ingestion
  - identity
summary: "Explicit trailing feature clauses are removed from Track titles and credited as featured artists, with ambiguous titles deferred and locked or edited records protected during repair."
date_recorded: "2026-12-14"
date_proposed: "2026-12-14"
date_accepted: "2026-12-14"
date_rejected: null
date_superseded: null
decision_authority: "Project owner"
decision_reference: "Owner-approved implementation plan for the 2026-12-14 request: titles such as 'Diamonds (feat. Charli XCX' must become 'Diamonds' with a featured-artist credit; feat., ft. and feat. variants must be handled."
status_authority: "Project owner"
status_reference: "Owner approval of the stated implementation plan on 2026-12-14."
supersedes: []
superseded_by: []
amends: []
amended_by:
  - ADR-0102
refines: []
related_adrs:
  - ADR-0007
  - ADR-0016
  - ADR-0061
  - ADR-0062
legacy_ids: []
qualification: "Accepted and implemented in the current change; verification is recorded in the work report."
---

# ADR 0087 — Featured-artist extraction from Track titles

## 1. Context and problem statement

Some sources place an explicit feature clause only in the Track title, sometimes with a missing closing parenthesis. The clause is not a title decoration owned by the canonical Track and must not remain as text or create a second Track identity.

## 2. Requirements and decision drivers

| Requirement or constraint | Source/reference | Impact on this decision |
|---|---|---|
| Handle feat., ft. and featuring variants | Owner request | Shared marker vocabulary |
| Remove the clause from the title | Owner request | Title becomes the canonical base title |
| Create a featured-artist credit | Owner request | Credits use the featured role |
| Do not guess ambiguous names | ADR-0007 | Ambiguous records are skipped |

## 3. Alternatives considered

| Alternative | Advantages | Disadvantages and risks | Disposition |
|---|---|---|---|
| Strip every feature-like parenthesis | Broad coverage | Edits unrelated annotations and mid-title text | Rejected |
| Split every delimiter into names | Simple | Manufactures composite artist names | Rejected |
| Leave the title and add only a credit | Safer | Title identity still splits | Rejected |
| Conservative trailing-clause parser | Predictable | Some annotated clauses need manual repair | Selected |

## 4. Decision

The domain parser accepts a trailing feature clause enclosed by a matching opening delimiter, or introduced by a separator, and removes only that clause. A missing closing delimiter is accepted if the clause ends the title. It splits featured names with the existing approved billing rules. Ingestion runs this before canonical Track identity and adds `featured_artist` credits for names that are not already credited. A Release-scoped repair operation applies the same rules to existing Tracks. Ambiguous artists, active Track locks, concurrent edits and collisions are skipped and reported; no Track is automatically merged by repair.

## 5. Rationale

The feature marker is strong evidence about performance attribution. A conservative suffix rule fixes the reported shape without changing titles where the same words may be part of the work.

## 6. Binding architectural constraints and invariants

| Constraint ID | Required or prohibited behavior | Verification reference |
|---|---|---|
| ADR-0087-C01 | Only a trailing explicit feature clause MAY be removed. | V01 |
| ADR-0087-C02 | Extraction MUST produce a featured credit without duplicating an existing credit. | V02 |
| ADR-0087-C03 | Ambiguous names and locked or concurrently edited Tracks MUST be skipped. | V03 |
| ADR-0087-C04 | Repair MUST NOT merge Tracks. | V04 |

## 7. Consequences and trade-offs

### Positive consequences

Canonical titles are more reusable and feature contributions become visible credits.

### Negative consequences and risks

Some annotated clauses remain unchanged and need manual Curation. A repair may skip editorially protected records.

### Compatibility and product behavior

Adds optional request/response fields and new administrative operations; existing catalogue behavior outside the explicit suffix rule is unchanged.

## 8. Security, privacy and data integrity

The repair requires `admin_catalog` and recent authentication. It skips active locks and reported concurrent changes. Every changed Track is audited.

## 9. Performance, memory and operational implications

Repair is bounded to one Release and processes Tracks individually with an explicit report.

## 10. Implementation, migration and recovery

The parser is shared by ingestion and repair. No automatic migration is run. An administrator runs the Release-scoped repair when ready; counters and audit rows record what changed.

## 11. Verification and architectural fitness

| Verification ID | Constraint(s) | Test/check or review method | Expected result | Evidence/status |
|---|---|---|---|---|
| V01 | C01 | Domain credit tests | Mid-title and annotated markers are refused | Passed for parser |
| V02 | C02 | Domain feature tests and review | Extracted names become featured credits once | Pending integration evidence |
| V03 | C03 | Repair review and API checks | Locked and changed Tracks are skipped | Pending integration evidence |
| V04 | C04 | Merge and repair review | No Track merge is introduced by repair | Pending review |

## 12. Related decisions and references

| Relationship | Reference | Explanation |
|---|---|---|
| Related | [ADR-0007](0007-canonical-catalog.md) | Canonical catalogue identity |
| Related | [ADR-0016](0016-ecosystem-versioning.md) | Additive API contract |
| Related | [ADR-0061](0061-track-edition-suffix-folding.md) | Existing title-folding rules |
| Related | [ADR-0062](0062-extended-release-edition-folding.md) | Extended title normalization |

## 13. Decision authority and lifecycle history

| Date | Event | Authority | Reference / explanation |
|---|---|---|---|
| 2026-12-14 | Accepted | Project owner | Approved implementation plan for this request |

## 14. As-built reconstruction and outstanding decisions

Not an as-built reconstruction. A future library-wide backfill requires separate operational approval.
