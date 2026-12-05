---
id: ADR-0028
title: "Legacy schema-1 verification by observed evidence"
status: Accepted
record_kind: decision
scope: component
components:
  - cli
categories:
  - cli
  - legacy
  - verification
  - security
summary: "Read-only schema-1 verification derives only from the authoritative observed package, verifies hashes and counts, and fails closed on unobserved non-empty members."
date_recorded: "2026-12-05"
date_proposed: null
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
refines:
  - ADR-0024
  - ADR-0026
related_adrs:
  - ADR-0024
  - ADR-0026
legacy_ids:
  - cli/0005
  - design/adr/cli/0005-legacy-schema-verification.md
qualification: "Legacy record migrated into the flat ADR repository on 2026-12-05. date_recorded is the date the record was committed to this repository; the original creation date, approval date, authority and reference were not preserved. Tracked as exception LEGACY-APPROVAL-0028. Historical status is preserved."
---

# ADR 0028 — Legacy schema-1 verification by observed evidence

## 1. Context and problem statement

The authoritative legacy export is a schema-version-1 ZIP containing a manifest,
twelve NDJSON members and a single root directory. Upstream design records
aggregate counts but does not publish a row-level producer specification. Seven
members are empty in the authoritative sample, so their row schemas cannot be
observed.

The CLI needs a C2B capability that can tell a trustworthy legacy package from a
corrupt or contradictory one without pretending to know schemas nobody has
observed. The legacy record decides that verification derives only from the
authoritative package whose SHA-256 matches upstream reference evidence, that all
declared hashes and counts are verified, that exact row schemas are verified for
the five observed members, and that a non-empty member with no observed schema
fails closed. The command is read-only and cannot perform migration, canonical
resolution or apply.

## 2. Requirements and decision drivers

| Requirement or constraint | Source/reference | Impact on this decision |
|---|---|---|
| The authoritative legacy export is a schema-version-1 ZIP with a manifest, twelve NDJSON members and a single root directory. | Legacy CLI record 0005 (`cli/0005`) | Defines the package shape that is verified |
| Upstream design records aggregate counts but no row-level producer specification. | Legacy CLI record 0005 (`cli/0005`) | Verification cannot rely on a published per-row spec |
| Seven members are empty in the authoritative sample. | Legacy CLI record 0005 (`cli/0005`) | Their row schemas are unobservable and must not be invented |
| Derive the manifest and row schemas only from the authoritative package whose SHA-256 matches upstream reference evidence. | Legacy CLI record 0005 (`cli/0005`) | Anchors all schema knowledge to observed provenance |
| Record the redacted shape in the CLI `LEGACY-SCHEMA-1` dossier. | Legacy CLI record 0005 (`cli/0005`) | Durable evidence for the observed schemas |
| Verify every declared SHA-256 and row count. | Legacy CLI record 0005 (`cli/0005`) | Detects corruption and contradiction |
| Verify exact row schemas for the five observed members. | Legacy CLI record 0005 (`cli/0005`) | Prevents schema drift in observed members |
| Verify evidence relationships. | Legacy CLI record 0005 (`cli/0005`) | Confirms the package's internal evidence is coherent |
| Fail closed on a non-empty member with no observed schema. | Legacy CLI record 0005 (`cli/0005`) | Refuses unsupported future members rather than guessing |
| Do not infer a schema from aggregate counts or the C# field inventory. | Legacy CLI record 0005 (`cli/0005`) | Non-authoritative sources cannot establish a schema |
| Keep the command read-only: no canonical resolution, account mapping, apply or mutation. | Legacy CLI record 0005 (`cli/0005`) | C2B is preparation, not migration |
| Never emit credentials, roles, titles, identifiers, usernames or emails. | Legacy CLI record 0005 (`cli/0005`) | Output privacy is a hard constraint |
| State that the manifest is unsigned. | Legacy CLI record 0005 (`cli/0005`) | Integrity proves agreement with the manifest, not authenticity |
| C5 apply remains server-authoritative and requires a published portability contract. | Legacy CLI record 0005 (`cli/0005`) | This record cannot authorize apply |

## 3. Alternatives considered

| Alternative | Advantages | Disadvantages and risks | Disposition |
|---|---|---|---|
| Derive manifest and row schemas only from the authoritative SHA-256-matching package | Schema knowledge is anchored to observed provenance, and corrupt or contradictory packages are rejected | Seven empty members remain unobservable and unsupported future members must fail closed | Selected by the legacy record |
| Infer schemas from aggregate counts or the C# field inventory | Not recorded in the legacy record | Not authoritative; explicitly prohibited because counts and a field inventory are not observed row schemas | Rejected |
| Infer a schema for a non-empty unobserved member | Not recorded in the legacy record | Risks accepting data against an invented schema; the record requires fail-closed behavior | Rejected |
| Treat the manifest as proof of authenticity | Not recorded in the legacy record | The manifest is unsigned; integrity proves agreement with the manifest, not authenticity | Rejected claim; unsigned status must be stated |
| Perform canonical resolution, account mapping, apply or mutation during C2B | Not recorded in the legacy record | Not authorized and contrary to the read-only constraint; C5 apply is server-authoritative | Rejected |
| Emit row contents to aid diagnosis | Not recorded in the legacy record | Violates the prohibition on credentials, roles, titles, identifiers, usernames and emails | Rejected |

## 4. Decision

The manifest and row schemas are derived only from the authoritative package
whose SHA-256 matches upstream reference evidence, and the redacted shape is
recorded in the CLI `LEGACY-SCHEMA-1` dossier. The command verifies every
declared SHA-256 and row count, the exact row schemas for the five observed
members and the evidence relationships. It fails closed on a non-empty member
with no observed schema and does not infer a schema from aggregate counts or from
the C# field inventory.

The command is read-only: it performs no canonical resolution, account mapping,
apply or mutation. It never emits credentials, roles, titles, identifiers,
usernames or emails; user rows are parsed only to validate shape and quarantine
credential material. The output states that the manifest is unsigned, because
integrity proves agreement with the manifest rather than authenticity.

As a consequence, C2B is useful preparation and rejects corrupt or contradictory
packages, but it is not a migration and cannot accept unsupported future members.
C5 apply remains server-authoritative and requires a published portability
contract; a future non-empty member can be supported only after an authoritative
specimen is inspected and this ADR or its dossier is updated.

## 5. Rationale

Recorded rationale: the upstream design publishes aggregate counts but no
row-level producer specification, and seven members are empty in the authoritative
sample, so their row schemas cannot be observed. The record therefore anchors
derivation to the SHA-256-matching authoritative package, verifies what is
observable, and fails closed rather than inventing a schema from counts or the C#
field inventory. Integrity is explicitly distinguished from authenticity because
the manifest is unsigned.

Inferred from the recorded decision text: choosing "reject and wait for a
specimen" over "guess and continue" keeps the verifier's positive result
meaningful — a pass cannot depend on a schema that was never observed. This
inference is not attributed to the record's author or approver.

## 6. Binding architectural constraints and invariants

| Constraint ID | Required or prohibited behavior | Verification reference |
|---|---|---|
| ADR-0028-C01 | The manifest and row schemas MUST be derived only from the authoritative package whose SHA-256 matches upstream reference evidence. | V01 |
| ADR-0028-C02 | The redacted observed shape MUST be recorded in the CLI `LEGACY-SCHEMA-1` dossier. | V02 |
| ADR-0028-C03 | Every declared SHA-256 and row count MUST be verified. | V03 |
| ADR-0028-C04 | Exact row schemas MUST be verified for the five observed members. | V04 |
| ADR-0028-C05 | Evidence relationships MUST be verified. | V05 |
| ADR-0028-C06 | A non-empty member with no observed schema MUST fail closed. | V06 |
| ADR-0028-C07 | Schemas MUST NOT be inferred from aggregate counts or the C# field inventory. | V07 |
| ADR-0028-C08 | The command MUST remain read-only: no canonical resolution, account mapping, apply or mutation. | V08 |
| ADR-0028-C09 | The command MUST NOT emit credentials, roles, titles, identifiers, usernames or emails; user rows MUST be parsed only to validate shape and quarantine credential material. | V09 |
| ADR-0028-C10 | The output MUST state that the manifest is unsigned and MUST NOT claim authenticity. | V10 |

## 7. Consequences and trade-offs

### Positive consequences

- Verification results rest only on observed, provenance-anchored evidence.
- Corrupt or contradictory packages are rejected before any migration work.
- Unsupported future members fail closed instead of entering the system under an
  invented schema.
- The dossier provides a durable, redacted record of the observed shapes.

### Negative consequences and risks

- C2B cannot accept a non-empty member whose schema has not been observed, so
  future package variants will require an update to this record or its dossier.
- The seven empty members remain unverifiable at row-schema level.
- C2B is not a migration; apply remains server-authoritative and depends on a
  published portability contract.
- The manifest is unsigned, so verification cannot establish authenticity.

### Compatibility and product behavior

The command is read-only and does not change server or CLI product behavior. It
adds no migration path: C5 apply remains external and server-authoritative. The
ADR migration changes no runtime behavior.

## 8. Security, privacy and data integrity

The verifier treats the package as untrusted. It parses user rows only to validate
shape and quarantine credential material, and it never emits credentials, roles,
titles, identifiers, usernames or emails. Read-only operation prevents the tool
from becoming an unauthorized mutation path. The unsigned manifest is explicitly
reported, so integrity claims are limited to agreement with the manifest and are
not presented as authenticity. These controls protect privacy and keep the tool
from becoming a covert import channel.

## 9. Performance, memory and operational implications

No performance or memory measurement is recorded in the legacy record. The
verification works over an observed package and checks declared hashes, counts
and schemas; no throughput target, latency budget or resource limit is stated.
The read-only bounded approach keeps the tool suitable for local preparation, and
no operational deployment or scheduling behavior is defined by this record.

## 10. Implementation, migration and recovery

Implemented as a read-only C2B verifier that derives schemas only from the
authoritative SHA-256-matching package, verifies declared hashes and counts, the
five observed member schemas and evidence relationships, and fails closed on
unobserved non-empty members. The redacted shape is recorded in the CLI
`LEGACY-SCHEMA-1` dossier. C5 apply remains server-authoritative and requires a
published portability contract. The record migrated from
`design/adr/cli/0005-legacy-schema-verification.md` to the canonical flat
directory on 2026-12-05; pre-migration recovery is a Git operation on the
migration change.

## 11. Verification and architectural fitness

| Verification ID | Constraint(s) | Test/check or review method | Expected result | Evidence/status |
|---|---|---|---|---|
| V01 | ADR-0028-C01 | Test with the authoritative package and with a package whose SHA-256 does not match | Only the SHA-256-matching authoritative package supplies manifest and schemas | Planned — no execution evidence recorded in the legacy record |
| V02 | ADR-0028-C02 | Review of the CLI `LEGACY-SCHEMA-1` dossier against observed member shapes | Redacted observed shape is recorded and matches | Planned — no execution evidence recorded |
| V03 | ADR-0028-C03 | Test with altered member content that breaks a declared SHA-256 or row count | Mismatched hash or count is rejected | Planned — no execution evidence recorded |
| V04 | ADR-0028-C04 | Schema checks against the five observed members | Exact observed row schemas are enforced | Planned — no execution evidence recorded |
| V05 | ADR-0028-C05 | Evidence-relationship checks within the package | Broken or contradictory evidence relationships are rejected | Planned — no execution evidence recorded |
| V06 | ADR-0028-C06 | Test with a non-empty member that has no observed schema | Verification fails closed with an explicit unsupported-member result | Planned — no execution evidence recorded |
| V07 | ADR-0028-C07 | Code review for fallback derivation from counts or the C# field inventory | No non-authoritative schema inference exists | Planned — no execution evidence recorded |
| V08 | ADR-0028-C08 | Review and filesystem checks that the command performs no write or apply | Command remains read-only with no mutation | Planned — no execution evidence recorded |
| V09 | ADR-0028-C09 | Output and log review with user-row fixtures containing sensitive values | No credentials, roles, titles, identifiers, usernames or emails are emitted | Planned — no execution evidence recorded |
| V10 | ADR-0028-C10 | Review of the reported manifest status | Output states the manifest is unsigned and claims no authenticity | Planned — no execution evidence recorded |

The legacy record contains no test output or review report. The behavior may be
implemented, but this record cannot cite executed evidence, so no check is claimed
as Passed.

## 12. Related decisions and references

| Relationship | Reference | Explanation |
|---|---|---|
| Refines | [ADR-0024](0024-api-only.md) | Keeps C2B read-only within the API-only boundary |
| Refines | [ADR-0026](0026-security-and-portability.md) | Adds the observed-evidence, fail-closed detail to the read-only inspection constraint |
| Related | [ADR-0024](0024-api-only.md) | The client boundary that precludes local migration |
| Related | [ADR-0026](0026-security-and-portability.md) | The broader secure-portability constraints this verification serves |
| Evidence | [LEGACY-SCHEMA-1.md](../../cli/design/evidence/LEGACY-SCHEMA-1.md) | Redacted observed schema-1 shape recorded by this decision |
| Evidence | [migration-metadata.json](../evidence/adr-migration/migration-metadata.json) | Records the old path, legacy identifiers and preserved metadata for this migration |

## 13. Decision authority and lifecycle history

| Date | Event | Authority | Reference / explanation |
|---|---|---|---|
| 2026-12-05 | Recorded and migrated | Migration under the project-owner instruction of 2026-12-05 | `date_recorded` is the date the record was committed to this repository; see [OWNER-DECISION.md](../evidence/adr-migration/OWNER-DECISION.md) |
| Not recorded | Recorded legacy status: accepted for C2B | Not recorded | The original creation date, approval date, authority and reference were not preserved; tracked as exception LEGACY-APPROVAL-0028 |
| Not recorded | Accepted (historical status preserved) | Not recorded | Historical status is preserved and is not reapproved or automatically demoted by the migration |

## 14. As-built reconstruction and outstanding decisions

This is not an as-built reconstruction. It normalizes a recorded legacy decision;
the observed-evidence rule and the fail-closed behavior are preserved as decided.

Outstanding items:

- The original approval authority, reference and dates were not preserved
  (exception LEGACY-APPROVAL-0028). Resolving that gap requires a separate owner
  confirmation or durable approval artifact.
- The seven empty members cannot be verified at row-schema level from the
  authoritative sample.
- A future non-empty member requires an authoritative specimen and an update to
  this record or its dossier before it can be supported.
- C5 apply remains server-authoritative and requires a published portability
  contract.
- No test output is cited; verification is Planned, not Passed.
