---
id: ADR-NNNN
title: "[Concise title of the architectural decision]"
status: Proposed
record_kind: decision
scope: "[platform | cross-component | component]"
components:
  - "[affected-component]"
categories:
  - "[category]"
summary: "[One-sentence description for the ADR index]"
date_recorded: "[YYYY-MM-DD]"
date_proposed: "[YYYY-MM-DD]"
date_accepted: null
date_rejected: null
date_superseded: null
decision_authority: null
decision_reference: null
status_authority: null
status_reference: null
supersedes: []
superseded_by: []
amends: []
amended_by: []
refines: []
related_adrs: []
legacy_ids: []
qualification: "[Pending owner decision; implementation and verification status, if relevant]"
---

# ADR NNNN — [Concise title of the architectural decision]

<!--
TEMPLATE ONLY — 0000 is reserved and this file is not an ADR.
Read README.md before use. Copy this file to design/ADR/NNNN-short-kebab-case-title.md.
Allocate the next globally available ID; never create a component subdirectory.
Replace all placeholders (including NNNN) and remove these instructions from the new record.

Metadata rules:
- Use the same ID in the filename, heading and id field (e.g., 0042 / ADR-0042).
- Status values: Proposed, Accepted, Rejected, Superseded. Default to Proposed.
- record_kind: decision or as-built. scope: platform, cross-component or component.
- components: affected repository components; component scope requires exactly one.
- categories: lower-case descriptive tags. summary: concise index description.
- Dates: quoted YYYY-MM-DD strings or null if genuinely unknown/not applicable.
  date_recorded is when the ADR was written; date_proposed is when the proposal
  was made. They need not equal the historical decision or acceptance date.
- decision_authority and decision_reference identify the actual accepting
  authority and traceable approval evidence for an Accepted decision. Preserve
  them after supersession. Do not invent historical approval evidence.
- status_authority and status_reference identify the approving authority and
  evidence for the latest Accepted, Rejected or Superseded lifecycle transition.
  For initial Proposed records, these fields can remain null. For Accepted,
  both authority/reference pairs normally identify the same acceptance event.
- Populate the applicable lifecycle date. Keep other dates null until the
  corresponding transition occurs; preserve historical dates after transitions.
- New Accepted records require verified approval provenance and acceptance date.
  A direct owner instruction is sufficient only for the decision actually made.
- All relationship arrays contain canonical ADR IDs (e.g., ADR-0041), except
  legacy_ids, which contains old component-qualified identifiers or paths when
  migrating established records. Use [] when no relationship applies.
- supersedes and superseded_by represent full replacement; amends and amended_by
  represent explicitly authorized changes to particular provisions. refines adds
  detail without overriding the upstream record. Proposed relationships do not
  change the status or binding effect of existing records until accepted.
- qualification describes implementation/review/operational qualification,
  not approval. Update it truthfully without rewriting the historical decision.
- Update the single README.md index in the same change. Add reciprocal links
  when an amendment or supersession is accepted. Do not alter existing records
  to disguise an unapproved change as compliant.
- Keep all body sections. Use Not applicable with an explanation where justified.
- Keep proposals clearly distinct from authorized decisions, and test plans
  clearly distinct from executed evidence. Link directly to real artifacts.
-->

## 1. Context and problem statement

[Describe the problem, current architecture, why a decision is necessary now, and what happens if no decision is made. Distinguish observed facts from assumptions. Identify the affected boundaries, components and stakeholders.]

## 2. Requirements and decision drivers

[Identify the approved product requirements, feature-parity expectations, specifications, security requirements, compatibility guarantees, operational requirements and architectural constraints driving the decision. Link to the authoritative sources. State measurable requirements where established. Do not invent targets or remove existing capabilities.]

| Requirement or constraint | Source/reference | Impact on this decision |
|---|---|---|
| [Requirement] | [Repository-relative link or traceable reference] | [Impact] |

## 3. Alternatives considered

[Compare credible options, including retaining the current architecture when viable. Explain trade-offs rather than presenting only the preferred option. If the owner has already selected a direction, record that fact and distinguish any subsequent analysis from the original decision rationale.]

| Alternative | Advantages | Disadvantages and risks | Disposition |
|---|---|---|---|
| [Option] | [Benefits] | [Trade-offs] | [Recommended / not recommended / selected / rejected, with reason] |

## 4. Decision

[For Proposed status, state the proposed decision and identify what still requires approval. For Accepted status, state precisely what was authorized. Describe the architectural boundaries, responsibilities, behavior and interfaces affected. Specify what remains unchanged and what is explicitly out of scope. For Rejected status, preserve the proposed decision and record the rejection separately. For Superseded status, preserve the historical decision and identify its Accepted replacement.]

## 5. Rationale

[Explain why this decision meets the requirements better than the alternatives and which trade-offs are accepted. Separate verified historical rationale from later analysis or inference. Do not claim that a coding agent's recommendation is an owner decision.]

## 6. Binding architectural constraints and invariants

[Write precise, testable requirements for implementation. Use MUST/MUST NOT for binding constraints when the ADR is Accepted; label them proposed when it is not. Include failure behavior and invariants that must survive refactoring, future releases and changes in coding agents. Avoid implementation details that are not architectural commitments.]

| Constraint ID | Required or prohibited behavior | Verification reference |
|---|---|---|
| ADR-NNNN-C01 | [Specific MUST or MUST NOT requirement] | [V01 or other verification ID] |

## 7. Consequences and trade-offs

### Positive consequences

[Benefits expected from the decision.]

### Negative consequences and risks

[Costs, technical debt, new dependencies, limitations and risks; identify mitigations and any consciously accepted risk.]

### Compatibility and product behavior

[Effects on existing users, feature parity, API contracts, stored data, clients, upgrade paths and backward compatibility. Explicitly identify any authorized behavior change, and link required specification updates.]

## 8. Security, privacy and data integrity

[Trust boundaries, authentication/authorization, least privilege, secrets, input validation, data ownership, consistency, durability, retention, failure isolation and recovery as applicable. Explain why any of these are not affected.]

## 9. Performance, memory and operational implications

[Expected performance, throughput, latency, resource use, concurrency, reliability, observability and operator implications. State known limits and measurable acceptance criteria where justified. Distinguish measured results from predictions; link benchmark evidence or define the planned measurement.]

## 10. Implementation, migration and recovery

[Describe the affected components and integration points, sequencing, data or configuration migration, rollout, backward compatibility, rollback/recovery, dependencies and implementation boundaries. Link detailed implementation plans rather than duplicating them. Identify what must be completed before claiming conformance.]

## 11. Verification and architectural fitness

[Define how each binding constraint will be independently verified. Prefer executable tests, contract checks, database constraints, static analysis, performance benchmarks or operational probes. For requirements not reasonably automatable, specify a reproducible review method and why automation is unsuitable. Link actual tests/evidence when available. An Accepted ADR is not proof of a verified implementation.]

| Verification ID | Constraint(s) | Test/check or review method | Expected result | Evidence/status |
|---|---|---|---|---|
| V01 | ADR-NNNN-C01 | [Reproducible verification] | [Observable pass condition] | [Planned / Passed / Failed / Blocked; link real evidence if available] |

[Identify test gaps, failed checks, environmental blockers and remaining qualification work. Do not mark a check Passed unless it was executed successfully.]

## 12. Related decisions and references

[Link applicable existing ADRs using relative links to their canonical files in this same directory. Explain each relationship and identify exactly which provisions are amended, refined or replaced. Add references to relevant requirements, specifications, issues, code, review reports or evidence. If no other ADR is related, state that explicitly.]

| Relationship | Reference | Explanation |
|---|---|---|
| [Supersedes / amends / refines / related / requirement / evidence] | [Actual link] | [What this relationship means] |

## 13. Decision authority and lifecycle history

[Record the precise decision-maker, authorization scope and traceable source of approval. Use a durable issue, commit, decision log or a faithful non-sensitive record of an explicit owner instruction. Do not fabricate authority, dates, citations or acceptance. If Proposed, describe the outstanding approval question. Preserve rejection or supersession rationale and reference the successor when applicable.]

| Date | Event | Authority | Reference / explanation |
|---|---|---|---|
| [YYYY-MM-DD] | Proposed | [Author or proposer] | [Proposal context] |

## 14. As-built reconstruction and outstanding decisions

[For an as-built ADR, identify the exact implementation evidence, observed behavior, inferred rationale, conflicts with existing requirements and questions awaiting owner confirmation. Keep a reconstructed decision Proposed until confirmed. For an ordinary ADR, state that this is not an as-built reconstruction and list any unresolved questions, blockers or follow-up decisions. If none, state None with a brief explanation where necessary.]
