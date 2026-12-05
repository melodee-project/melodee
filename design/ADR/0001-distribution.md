---
id: ADR-0001
title: "Single official distribution across four separate repositories"
status: Superseded
record_kind: decision
scope: platform
components:
  - distribution
  - repository
categories:
  - distribution
  - repository-topology
summary: "Historical distribution model in which four independent component repositories were assembled by a distribution repository; superseded by ADR-0003."
date_recorded: "2026-12-01"
date_proposed: null
date_accepted: null
date_rejected: null
date_superseded: "2026-12-01"
decision_authority: null
decision_reference: null
status_authority: "Project owner"
status_reference: "Owner acceptance of ADR-0003 on 2026-12-01, recorded in the pre-migration root ADR 0003."
supersedes: []
superseded_by:
  - ADR-0003
amends: []
amended_by: []
refines: []
related_adrs:
  - ADR-0003
legacy_ids:
  - "design/adr/0001-distribution.md"
qualification: "Legacy historical record. Its original acceptance date and authority were not recorded before migration; tracked as exception LEGACY-APPROVAL-0001. It is superseded and MUST NOT be used as current architecture guidance."
---

# ADR 0001 — Single official distribution across four separate repositories

## 1. Context and problem statement

Before consolidation, the product was assembled by a distribution repository that
pinned tested versions of four independently developed components. The legacy C#
implementation was `melodee-net`, the old `melodee` GHCR namespace was not a
component image source, and Android/Android Auto and desktop clients were
independent. A distribution model was needed that could ship one install and a
coherent lifecycle across those separately released components.

## 2. Requirements and decision drivers

| Requirement or constraint | Source/reference | Impact on this decision |
|---|---|---|
| One installable product with a coherent lifecycle | Pre-migration ADR 0001 | A distribution repository pins tested component combinations |
| Independent component release cycles | Pre-migration ADR 0001 | Components remain separate source repositories |
| No application code or source builds in the distribution | Pre-migration ADR 0001 | The distribution repository holds deployment material only |
| Docker Compose as the initial self-hosted delivery mechanism | Pre-migration ADR 0001 | The distribution composes independently built images |

## 3. Alternatives considered

| Alternative | Advantages | Disadvantages and risks | Disposition |
|---|---|---|---|
| Four separate repositories plus a distribution repository | Independent release cadence; small repositories | More cross-project release coordination; not atomic; later superseded | Selected at the time; superseded by [ADR-0003](0003-single-repository-consolidation.md) |
| A monorepo | Atomic cross-component changes | Was not the agreed distribution boundary at the time | Considered and not selected; later adopted by ADR-0003 |
| A custom all-in-one image | Single artifact to run | Couples component lifecycles and weakens independently deployable components | Rejected |
| Separately documented manual installs | No distribution repository | Higher operator error and no coherent lifecycle | Rejected |

## 4. Decision

The new primary repository `melodee-project/melodee` assembles four independent
Melodee components with supporting infrastructure. Product versions pin tested
component combinations. Docker Compose is the initial self-hosted delivery
mechanism; the CLI is standard but on demand. No application code or source builds
live in the distribution.

This decision is superseded by [ADR-0003](0003-single-repository-consolidation.md)
and is preserved as a historical record only.

## 5. Rationale

The distribution repository could pin tested component combinations and present
one install despite independent component release cycles. The recorded trade-off
was more cross-project release coordination in exchange for a single install and a
coherent lifecycle. The rationale for replacing it is recorded in ADR-0003.

## 6. Binding architectural constraints and invariants

This record is superseded and no longer imposes binding constraints. Its historical
constraints are preserved here for traceability:

| Constraint ID | Required or prohibited behavior | Verification reference |
|---|---|---|
| ADR-0001-C01 (historical) | The distribution repository MUST hold deployment material only, not application source or source builds. | V01 |
| ADR-0001-C02 (historical) | Product versions MUST pin tested component combinations. | V01 |
| ADR-0001-C03 (historical) | Docker Compose MUST be the initial self-hosted delivery mechanism. | V01 |

Current binding constraints are in [ADR-0003](0003-single-repository-consolidation.md).

## 7. Consequences and trade-offs

### Positive consequences

- One install and a coherent product lifecycle across independently released
  components.
- Tested component combinations were explicit in the distribution.

### Negative consequences and risks

- More cross-project release coordination.
- Cross-component contract and documentation changes were not atomic.

### Compatibility and product behavior

This record described a distribution topology, not an application wire contract.
Replacing it with ADR-0003 changed repository topology, not runtime behavior.

## 8. Security, privacy and data integrity

The distribution model did not own identity or data. No authentication, storage or
data-integrity property was changed by the historical decision. The superseding
decision preserves the API as the authority for identity and data.

## 9. Performance, memory and operational implications

The model added cross-project release coordination but no runtime overhead beyond
the composed containers. Operational behavior is now governed by ADR-0003 and the
current deployment guidance.

## 10. Implementation, migration and recovery

The four components and the distribution repository were later consolidated into
one repository under [ADR-0003](0003-single-repository-consolidation.md). This
record is retained in place and linked reciprocally; no data migration is
associated with it.

## 11. Verification and architectural fitness

| Verification ID | Constraint(s) | Test/check or review method | Expected result | Evidence/status |
|---|---|---|---|---|
| V01 | Historical topology | Supersession link review | ADR-0001 links to ADR-0003 and ADR-0003 supersedes ADR-0001 | Passed by the ADR validator |
| V02 | Historical guidance | Reviewer check of current deployment guidance | Current guidance no longer cites ADR-0001 as authoritative | Review |

## 12. Related decisions and references

| Relationship | Reference | Explanation |
|---|---|---|
| Superseded by | [ADR-0003](0003-single-repository-consolidation.md) | Replaces this distribution model with one repository |
| Evidence | [design/STATUS.md](../STATUS.md) | Records the consolidation history |

## 13. Decision authority and lifecycle history

| Date | Event | Authority | Reference / explanation |
|---|---|---|---|
| Not recorded | Accepted (historical) | Not recorded | Original acceptance evidence was not preserved before migration; tracked exception LEGACY-APPROVAL-0001 |
| 2026-12-01 | Superseded | Project owner | Owner acceptance of [ADR-0003](0003-single-repository-consolidation.md) |

## 14. As-built reconstruction and outstanding decisions

This is not an as-built reconstruction. It preserves the historical decision and
its supersession. The only outstanding item is the migration exception for
unrecorded original approval provenance; resolving it requires the project owner
to supply or confirm the historical approval evidence.
