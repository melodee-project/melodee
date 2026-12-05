---
id: ADR-0006
title: "Single flat ADR directory and mandatory ADR governance"
status: Accepted
record_kind: decision
scope: platform
components:
  - repository
  - api
  - admin-ui
  - auth-ui
  - cli
  - distribution
categories:
  - governance
  - documentation
  - adr-policy
summary: "All Melodee ADRs live directly in the case-sensitive design/ADR/ directory under one global numbering sequence, one index and a mandatory validation gate."
date_recorded: "2026-12-05"
date_proposed: "2026-12-05"
date_accepted: "2026-12-05"
date_rejected: null
date_superseded: null
decision_authority: "Project owner"
decision_reference: "Owner instruction for the architectural governance remediation on 2026-12-05, recorded in design/evidence/adr-migration/OWNER-DECISION.md."
status_authority: "Project owner"
status_reference: "Owner instruction for the architectural governance remediation on 2026-12-05, recorded in design/evidence/adr-migration/OWNER-DECISION.md."
supersedes: []
superseded_by: []
amends: []
amended_by: []
refines: []
related_adrs:
  - ADR-0003
legacy_ids: []
qualification: "Accepted and implemented with the 2026-12-05 migration. The ADR validator and its tests are integrated into the root quality gate; semantic correctness of individual decisions still requires owner and independent review."
---

# ADR 0006 — Single flat ADR directory and mandatory ADR governance

## 1. Context and problem statement

The repository previously recorded ADRs in `design/adr/` with component
subdirectories (`api/`, `cli/`, `auth-ui/`). Each component kept its own index and
its own number sequence, which produced duplicate identifiers such as separate
`0001` and `0008` records, ambiguous references and competing governance text in
the root and component `AGENTS.md` files. The policy artifacts
[README.md](README.md) and [0000-template.md](0000-template.md) now define a
single canonical structure, but a policy artifact is not itself a decision record
and does not implement enforcement. A recorded owner decision is required to
establish the flat directory as the authoritative architecture and to bind future
work to it.

## 2. Requirements and decision drivers

| Requirement or constraint | Source/reference | Impact on this decision |
|---|---|---|
| One authoritative, flat ADR repository for the whole monorepo | [README.md](README.md) section 1 | Prohibits component and alternative ADR directories |
| Case-sensitive uppercase `design/ADR/` | [README.md](README.md) section 1 | Lowercase `design/adr/` is nonconforming |
| One global numbering sequence with no reused IDs | [README.md](README.md) section 5 | Resolves the component collisions permanently |
| Complete single index | [README.md](README.md) sections 5 and 10 | Every real ADR appears exactly once |
| Mandatory ADR validation in the repository quality gate | [README.md](README.md) section 9 | Enforcement is automated locally and in CI |
| Component instructions inherit and never weaken the policy | [README.md](README.md) introduction; [AGENTS.md](../../AGENTS.md) | Every component `AGENTS.md` must be aligned |

## 3. Alternatives considered

| Alternative | Advantages | Disadvantages and risks | Disposition |
|---|---|---|---|
| One flat `design/ADR/` directory with a global sequence | One identity space, one index, unambiguous references, simple validation | Large directory; scope is expressed in metadata rather than paths | Selected by the owner |
| Keep `design/adr/` with component subdirectories and per-component indexes | Familiar local grouping | Duplicate IDs, multiple indexes, ambiguous references, competing policy | Rejected by the owner |
| Hybrid: root index plus component directories with qualified IDs | Some grouping with global resolution | Still permits collisions, nested paths and parallel numbering; contradicts the policy | Rejected |
| One directory per status (`accepted/`, `proposed/`) | Status is visible in the path | Moves records on transition and creates more noncanonical paths | Rejected |

## 4. Decision

The project owner explicitly decides that:

1. All Melodee ADRs live as Markdown files directly in the case-sensitive
   repository directory `design/ADR/`. Subdirectories, symlinks, component ADR
   directories and lowercase `design/adr/` are prohibited.
2. There is one global numbering sequence. Real ADRs use four-digit identifiers
   beginning at `0001`; `0000` is reserved permanently for the template. Numbers
   are never reused after rejection or supersession, and old gaps are not filled.
3. Scope, affected components, categories and relationships are recorded in ADR
   metadata, not in filesystem paths.
4. `design/ADR/README.md` is the policy and the single complete index. Component
   ADR indexes are removed.
5. The root `AGENTS.md` requires compliance with the policy; every component
   `AGENTS.md` inherits it and may add stricter local rules but may not weaken it
   or introduce a competing ADR policy.
6. The `README.md` and `0000-template.md` are authoritative policy artifacts.
   They do not replace individual decision records.
7. Existing records are migrated once, preserving decision substance, historical
   status, recorded dates and approval provenance. Missing legacy metadata is
   recorded as unknown and tracked as an explicit migration exception; it is not
   fabricated, and historical status is not automatically altered.
8. The migration mapping is preserved in
   `design/evidence/adr-migration/CROSSWALK.md` (and its machine-readable
   companion), and legacy approval gaps are tracked in
   `design/evidence/adr-migration/legacy-exceptions.json`.
9. Automated ADR validation is a mandatory repository quality gate, implemented
   locally and in CI through the existing root gate. It validates canonical
   location and case, flat layout, identifiers, schema and sections, approval and
   lifecycle, historical integrity against a baseline, relationships, the index
   and the tracked migration exceptions.
10. Governance changes, validator changes and allowlists receive equivalent
    review; the gate must not be bypassed or silently weakened.

## 5. Rationale

A single flat directory with a global sequence makes every identifier unique and
every reference unambiguous. Expressing scope in metadata keeps the decision
record complete and reviewable without turning the filesystem into a second,
partially overlapping classification scheme. One index and one validator make
omissions and drift detectable. The one-time migration cost is accepted in exchange
for durable navigability and enforceable governance across components and coding
agents.

## 6. Binding architectural constraints and invariants

| Constraint ID | Required or prohibited behavior | Verification reference |
|---|---|---|
| ADR-0006-C01 | Every ADR MUST be a direct child of the case-sensitive `design/ADR/` directory. | V01 |
| ADR-0006-C02 | `design/ADR/` MUST NOT contain subdirectories or symlinks, and no component or alternative ADR directory may exist elsewhere. | V01 |
| ADR-0006-C03 | Real ADRs MUST use a unique four-digit global identifier; `0000` is reserved for the template and identifiers MUST NOT be reused. | V02 |
| ADR-0006-C04 | `design/ADR/README.md` MUST contain every real ADR exactly once, ordered numerically, with matching metadata. | V03 |
| ADR-0006-C05 | Every ADR MUST follow `0000-template.md`, including YAML front matter and all template body sections. | V04 |
| ADR-0006-C06 | Accepted ADRs MUST record approval authority and date, except explicitly tracked legacy migration exceptions. | V05 |
| ADR-0006-C07 | The root quality gate and CI MUST run the ADR validator; a validator failure MUST fail the gate. | V06 |
| ADR-0006-C08 | The root and every component `AGENTS.md` MUST require the canonical policy and MUST NOT define a competing ADR structure. | V07 |

## 7. Consequences and trade-offs

### Positive consequences

- One identity space removes duplicate identifiers and ambiguous references.
- One complete index makes the decision inventory discoverable.
- Metadata records scope and affected components without filesystem duplication.
- Automated validation prevents nested directories, casing drift, stale indexes
  and missing approval evidence from merging unnoticed.

### Negative consequences and risks

- A large flat directory relies on the index and filename prefixes rather than
  subdirectories for navigation.
- Legacy approval provenance is incomplete for many migrated records; this is
  visible and tracked rather than silently guessed.
- The validator cannot establish semantic correctness, the truth of a claimed
  approval or the quality of a decision; owner and independent review remain
  required.

### Compatibility and product behavior

This is a documentation and governance decision. It changes no runtime behavior,
API contract, stored data or deployment. Historical statuses are preserved; no
legacy decision is reapproved or automatically demoted by the migration.

## 8. Security, privacy and data integrity

The decision strengthens governance integrity: a single authoritative record set,
no hidden component indices and no agent-created exceptions. The validator must
not permit self-approved exceptions, must fail on missing approval evidence other
than enumerated legacy gaps, and must receive equivalent review when its own rules
or allowlists change. It records no credentials or private review material.

## 9. Performance, memory and operational implications

The validator is a dependency-light deterministic script over repository files.
It adds a short step to the root quality gate and does not affect runtime
performance. Scanning is bounded to ADR documents, the tracked path inventory and
an optional Git baseline. It performs no network access.

## 10. Implementation, migration and recovery

The migration moved the former root records to `design/ADR/`, renumbered the
component records into the global sequence, normalized every record to the
template, populated this index, updated all references, removed the obsolete
directories and integrated validation into the root gate. The old-to-new mapping,
baseline content hashes and authorization reference are preserved in
`design/evidence/adr-migration/CROSSWALK.md` and
`design/evidence/adr-migration/crosswalk.json`. Recovery of the pre-migration
state is a Git operation on the migration commit; this ADR is the durable record.

## 11. Verification and architectural fitness

| Verification ID | Constraint(s) | Test/check or review method | Expected result | Evidence/status |
|---|---|---|---|---|
| V01 | ADR-0006-C01, C02 | `python3 scripts/adr.py check` canonical-location and flat-layout rules; tests cover nested, lowercase and external directories | Noncanonical layouts fail | Passed by `tests/test_adr.py` |
| V02 | ADR-0006-C03 | Validator identifier rules; tests cover duplicate, malformed and reserved IDs, and baseline integrity rejects removal or renaming of established identities | Invalid identifiers or unauthorized identity reuse fail | Passed by `tests/test_adr.py` |
| V03 | ADR-0006-C04 | Validator index rules; tests cover missing, duplicate, stale and broken entries | Stale or incorrect index fails | Passed by `tests/test_adr.py` |
| V04 | ADR-0006-C05 | Validator schema, front-matter and section rules | Missing fields or sections fail | Passed by `tests/test_adr.py` |
| V05 | ADR-0006-C06 | Validator approval and lifecycle rules plus legacy exception register | Missing approval fails unless explicitly excepted | Passed by `tests/test_adr.py` |
| V06 | ADR-0006-C07 | Root gate and CI workflow review; `scripts/do-prechecks.py` invokes the validator | Validator failure fails the gate | Root gate |
| V07 | ADR-0006-C08 | Repository-wide `AGENTS.md` review by the validator's governance check | Every relevant `AGENTS.md` requires the canonical policy | Validator governance check |

## 12. Related decisions and references

| Relationship | Reference | Explanation |
|---|---|---|
| Related | [ADR-0003](0003-single-repository-consolidation.md) | The single repository makes one repository-wide ADR policy meaningful |
| Policy | [README.md](README.md) | Authoritative ADR governance policy |
| Template | [0000-template.md](0000-template.md) | Mandatory record format |
| Evidence | [CROSSWALK.md](../evidence/adr-migration/CROSSWALK.md) | Old-to-new identifier mapping and authorization |
| Evidence | [legacy-exceptions.json](../evidence/adr-migration/legacy-exceptions.json) | Tracked legacy approval metadata gaps |

## 13. Decision authority and lifecycle history

| Date | Event | Authority | Reference / explanation |
|---|---|---|---|
| 2026-12-05 | Proposed and Accepted | Project owner | Owner instruction for the architectural governance remediation; recorded in `design/evidence/adr-migration/OWNER-DECISION.md` |

## 14. As-built reconstruction and outstanding decisions

This is not an as-built reconstruction; it is the owner-authorized governance
decision. Outstanding items: legacy approval provenance gaps remain tracked in the
exception register for owner resolution. The validator establishes structure and
consistency, not the semantic correctness of decisions or the authenticity of
claimed approvals; independent review remains required for those matters.
